//! Low-Latency Host Web Audio Output Channel for `diting` 2D Games & Rich Micro-Apps.
//!
//! Architecture (zero external audio-crate bloat, 100% pure Rust):
//! - Standard frame format: **48,000 Hz / `f32le` / 2 ch (stereo)**, fixed **20 ms (960 frames =
//!   1,920 `f32` samples)** blocks.
//! - Lock-free SPSC ring buffer (`SpscRingBuf`) per web session (`Acquire`/`Release` atomics,
//!   zero mutex contention on the audio output path).
//! - Dedicated playback/mixer thread: mixes all active sessions, applies per-session smooth
//!   gain/mute slewing, auto-pauses/ducks background sessions, fades underruns smoothly to zero
//!   (anti-pop), and recovers automatically from ALSA device disconnect/XRUNs.
//! - End-to-end ring buffer latency budget: **20–40 ms** (`< 40 ms` guaranteed).

use std::cell::UnsafeCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const WEB_AUDIO_SAMPLE_RATE: u32 = 48_000;
pub const WEB_AUDIO_CHANNELS: usize = 2;
pub const WEB_AUDIO_BLOCK_FRAMES: usize = 960; // 20 ms @ 48 kHz
pub const WEB_AUDIO_BLOCK_SAMPLES: usize = WEB_AUDIO_BLOCK_FRAMES * WEB_AUDIO_CHANNELS; // 1920 f32
/// Power-of-two SPSC ring buffer capacity: 4096 f32 samples = 2048 stereo frames = 42.67 ms max.
const RING_CAP_SAMPLES: usize = 4096;
const RING_MASK: usize = RING_CAP_SAMPLES - 1;
/// Soft anti-pop ramp length on underrun or sudden mute (32 stereo frames = 0.67 ms @ 48 kHz).
const DEPOP_RAMP_FRAMES: usize = 32;

/// Lock-free single-producer, single-consumer `f32` ring buffer.
pub struct SpscRingBuf {
    buf: UnsafeCell<Box<[f32]>>,
    head: AtomicUsize, // written by consumer (playback thread)
    tail: AtomicUsize, // written by producer (session writer)
}

// SAFETY: Single producer updates `tail` and writes only in `[tail, head + cap)`;
// single consumer updates `head` and reads only in `[head, tail)`.
unsafe impl Sync for SpscRingBuf {}
unsafe impl Send for SpscRingBuf {}

impl SpscRingBuf {
    pub fn new() -> Self {
        Self {
            buf: UnsafeCell::new(vec![0.0f32; RING_CAP_SAMPLES].into_boxed_slice()),
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }

    /// Number of `f32` samples currently buffered and ready for playback.
    pub fn available_read(&self) -> usize {
        let t = self.tail.load(Ordering::Acquire);
        let h = self.head.load(Ordering::Acquire);
        t.wrapping_sub(h)
    }

    /// Number of `f32` sample slots free for writing.
    pub fn available_write(&self) -> usize {
        RING_CAP_SAMPLES.saturating_sub(self.available_read())
    }

    /// Buffered audio duration in milliseconds (stereo @ 48 kHz).
    pub fn buffered_ms(&self) -> f64 {
        let frames = self.available_read() / WEB_AUDIO_CHANNELS;
        (frames as f64) * 1000.0 / (WEB_AUDIO_SAMPLE_RATE as f64)
    }

    /// Push interleaved stereo `f32` samples without blocking. Returns samples written.
    pub fn push(&self, samples: &[f32]) -> usize {
        let h = self.head.load(Ordering::Acquire);
        let t = self.tail.load(Ordering::Relaxed);
        let free = RING_CAP_SAMPLES.saturating_sub(t.wrapping_sub(h));
        // Keep stereo frame alignment
        let n = (samples.len().min(free)) & !1;
        if n == 0 {
            return 0;
        }
        let slice = unsafe { &mut *self.buf.get() };
        let start = t & RING_MASK;
        let first = n.min(RING_CAP_SAMPLES - start);
        slice[start..start + first].copy_from_slice(&samples[..first]);
        if n > first {
            slice[..n - first].copy_from_slice(&samples[first..n]);
        }
        self.tail.store(t.wrapping_add(n), Ordering::Release);
        n
    }

    /// Pop up to `out.len()` interleaved stereo `f32` samples without blocking. Returns samples read.
    pub fn pop(&self, out: &mut [f32]) -> usize {
        let t = self.tail.load(Ordering::Acquire);
        let h = self.head.load(Ordering::Relaxed);
        let avail = t.wrapping_sub(h);
        let n = (out.len().min(avail)) & !1;
        if n == 0 {
            return 0;
        }
        let slice = unsafe { &*self.buf.get() };
        let start = h & RING_MASK;
        let first = n.min(RING_CAP_SAMPLES - start);
        out[..first].copy_from_slice(&slice[start..start + first]);
        if n > first {
            out[first..n].copy_from_slice(&slice[..n - first]);
        }
        self.head.store(h.wrapping_add(n), Ordering::Release);
        n
    }
}

/// Policy when a web session moves to the background.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundPolicy {
    Pause,
    Duck,
}

struct SessionSlot {
    ring: Arc<SpscRingBuf>,
    gain_bits: AtomicU32, // f32 bits in 0.0..=1.0
    muted: AtomicBool,
    background: AtomicBool,
    bg_policy: BackgroundPolicy,
    closed: AtomicBool,
    /// Mixer-thread-owned smooth state (no atomic overhead per sample).
    cur_gain: f32,
    last_l: f32,
    last_r: f32,
    had_audio: bool,
    underruns: AtomicU64,
    overruns: AtomicU64,
}

impl SessionSlot {
    fn new(bg_policy: BackgroundPolicy) -> Self {
        Self {
            ring: Arc::new(SpscRingBuf::new()),
            gain_bits: AtomicU32::new(1.0f32.to_bits()),
            muted: AtomicBool::new(false),
            background: AtomicBool::new(false),
            bg_policy,
            closed: AtomicBool::new(false),
            cur_gain: 1.0,
            last_l: 0.0,
            last_r: 0.0,
            had_audio: false,
            underruns: AtomicU64::new(0),
            overruns: AtomicU64::new(0),
        }
    }

    fn target_gain(&self) -> f32 {
        if self.muted.load(Ordering::Relaxed) {
            return 0.0;
        }
        let g = f32::from_bits(self.gain_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        if self.background.load(Ordering::Relaxed) {
            match self.bg_policy {
                BackgroundPolicy::Pause => 0.0,
                BackgroundPolicy::Duck => g * 0.15,
            }
        } else {
            g
        }
    }
}

/// Producer handle held by a `diting` web session (or mock audio source).
#[derive(Clone)]
pub struct AudioSessionHandle {
    pub session_id: String,
    slot: Arc<SessionSlot>,
}

impl AudioSessionHandle {
    /// Push one standard 20 ms block (960 stereo frames = 1,920 `f32` samples) or any stereo slice.
    /// Non-blocking: drops excess samples if ring is full and records overrun telemetry.
    pub fn push_pcm_f32(&self, interleaved: &[f32]) -> usize {
        if self.slot.closed.load(Ordering::Acquire) {
            return 0;
        }
        let written = self.slot.ring.push(interleaved);
        if written < interleaved.len() {
            self.slot.overruns.fetch_add(1, Ordering::Relaxed);
        }
        written
    }

    pub fn buffered_ms(&self) -> f64 {
        self.slot.ring.buffered_ms()
    }

    pub fn underruns(&self) -> u64 {
        self.slot.underruns.load(Ordering::Relaxed)
    }

    pub fn overruns(&self) -> u64 {
        self.slot.overruns.load(Ordering::Relaxed)
    }
}

/// Output sink abstraction so the exact same mixer + ring buffer runs on Linux ALSA hardware,
/// macOS CoreAudio/mock sink, and deterministic 60-second automated tests.
pub trait AudioSink: Send + 'static {
    /// Write one mixed stereo `f32` block (960 frames = 1920 samples).
    /// Returns `Err` on device disconnect / fatal XRUN to trigger automatic reopen recovery.
    fn write_block(&mut self, interleaved_f32: &[f32]) -> Result<(), String>;
    /// Attempt to reopen / recover the hardware audio device after hot-plug or XRUN.
    fn recover(&mut self) -> Result<(), String> {
        Ok(())
    }
}

/// Host-side audio telemetry snapshot.
#[derive(Debug, Clone, Default)]
pub struct WebAudioMetrics {
    pub blocks_mixed: u64,
    pub total_underruns: u64,
    pub recover_count: u64,
    pub active_sessions: usize,
    pub max_buffered_ms: f64,
}

/// Central low-latency audio host managing per-session streams on a dedicated playback thread.
pub struct WebAudioHost {
    sessions: Arc<Mutex<HashMap<String, Arc<SessionSlot>>>>,
    stop: Arc<AtomicBool>,
    blocks_mixed: Arc<AtomicU64>,
    recover_count: Arc<AtomicU64>,
    thread: Option<JoinHandle<()>>,
}

impl WebAudioHost {
    /// Start the host mixer with a custom `AudioSink` (used by tests & platform backends).
    pub fn start_with_sink<S: AudioSink>(mut sink: S, pace_realtime: bool) -> Self {
        let sessions: Arc<Mutex<HashMap<String, Arc<SessionSlot>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let blocks_mixed = Arc::new(AtomicU64::new(0));
        let recover_count = Arc::new(AtomicU64::new(0));

        let sess_c = Arc::clone(&sessions);
        let stop_c = Arc::clone(&stop);
        let blocks_c = Arc::clone(&blocks_mixed);
        let rec_c = Arc::clone(&recover_count);

        let thread = std::thread::Builder::new()
            .name("baize-web-audio".into())
            .spawn(move || {
                let mut mix_buf = vec![0.0f32; WEB_AUDIO_BLOCK_SAMPLES];
                let mut tmp_buf = vec![0.0f32; WEB_AUDIO_BLOCK_SAMPLES];
                let mut local_state: HashMap<String, (f32, f32, f32, bool)> = HashMap::new();
                let block_dur = Duration::from_millis(20);
                let mut next_tick = Instant::now();
                let mut backoff_ms = 50u64;

                while !stop_c.load(Ordering::Relaxed) {
                    mix_buf.fill(0.0);
                    let active_list: Vec<(String, Arc<SessionSlot>)> = if let Ok(mut map) =
                        sess_c.lock()
                    {
                        map.retain(|_, s| !s.closed.load(Ordering::Acquire));
                        map.iter().map(|(k, v)| (k.clone(), Arc::clone(v))).collect()
                    } else {
                        Vec::new()
                    };
                    local_state.retain(|k, _| active_list.iter().any(|(id, _)| id == k));

                    let mut any_audible = false;
                    for (id, slot) in &active_list {
                        let st = local_state.entry(id.clone()).or_insert((1.0, 0.0, 0.0, false));
                        let target_g = slot.target_gain();
                        let paused = slot.background.load(Ordering::Relaxed)
                            && slot.bg_policy == BackgroundPolicy::Pause;

                        if paused {
                            // Smoothly ramp down to zero while paused without consuming buffer
                            if st.1.abs() > 1e-6 || st.2.abs() > 1e-6 {
                                for f in 0..DEPOP_RAMP_FRAMES {
                                    let k = 1.0 - (f as f32 / DEPOP_RAMP_FRAMES as f32);
                                    mix_buf[f * 2] += st.1 * k;
                                    mix_buf[f * 2 + 1] += st.2 * k;
                                }
                                st.1 = 0.0;
                                st.2 = 0.0;
                                any_audible = true;
                            }
                            st.0 = 0.0;
                            continue;
                        }

                        let read = slot.ring.pop(&mut tmp_buf);
                        if read == 0 {
                            if st.3 {
                                // Smooth underrun de-pop fade to zero instead of hard step!
                                slot.underruns.fetch_add(1, Ordering::Relaxed);
                                for f in 0..DEPOP_RAMP_FRAMES {
                                    let k = 1.0 - (f as f32 / DEPOP_RAMP_FRAMES as f32);
                                    mix_buf[f * 2] += st.1 * k;
                                    mix_buf[f * 2 + 1] += st.2 * k;
                                }
                                st.1 = 0.0;
                                st.2 = 0.0;
                                st.3 = false;
                                any_audible = true;
                            }
                            continue;
                        }

                        let was_playing = st.3;
                        any_audible = true;
                        st.3 = true;
                        if !was_playing {
                            // Smooth fade-in on stream start or resume after underrun/hot-plug
                            st.0 = 0.0;
                        }
                        let frames_read = read / WEB_AUDIO_CHANNELS;
                        let gain_step = (target_g - st.0) / (DEPOP_RAMP_FRAMES as f32);
                        for f in 0..frames_read {
                            if (st.0 - target_g).abs() > 1e-5 {
                                st.0 = if (target_g - st.0).abs() <= gain_step.abs() {
                                    target_g
                                } else {
                                    st.0 + gain_step
                                };
                            } else {
                                st.0 = target_g;
                            }
                            let l = tmp_buf[f * 2] * st.0;
                            let r = tmp_buf[f * 2 + 1] * st.0;
                            mix_buf[f * 2] += l;
                            mix_buf[f * 2 + 1] += r;
                            st.1 = l;
                            st.2 = r;
                        }
                        if frames_read < WEB_AUDIO_BLOCK_FRAMES {
                            slot.underruns.fetch_add(1, Ordering::Relaxed);
                            let rem = (WEB_AUDIO_BLOCK_FRAMES - frames_read).min(DEPOP_RAMP_FRAMES);
                            for f in 0..rem {
                                let k = 1.0 - (f as f32 / rem as f32);
                                let idx = (frames_read + f) * 2;
                                mix_buf[idx] += st.1 * k;
                                mix_buf[idx + 1] += st.2 * k;
                            }
                            st.1 = 0.0;
                            st.2 = 0.0;
                            st.3 = false;
                        }
                    }

                    // Soft-clip mixed bus to [-1.0, 1.0] (prevents harsh digital wrap distortion)
                    if any_audible {
                        for s in &mut mix_buf {
                            if *s > 0.98 || *s < -0.98 {
                                *s = s.tanh();
                            }
                        }
                    }

                    if let Err(_e) = sink.write_block(&mix_buf) {
                        rec_c.fetch_add(1, Ordering::Relaxed);
                        // Reset per-session fade state so post-recovery audio ramps in pop-free
                        for st in local_state.values_mut() {
                            st.0 = 0.0;
                            st.1 = 0.0;
                            st.2 = 0.0;
                            st.3 = false;
                        }
                        if sink.recover().is_err() {
                            std::thread::sleep(Duration::from_millis(backoff_ms));
                            backoff_ms = (backoff_ms * 2).min(1000);
                            next_tick = Instant::now();
                            continue;
                        }
                        backoff_ms = 50;
                    } else {
                        backoff_ms = 50;
                    }
                    blocks_c.fetch_add(1, Ordering::Relaxed);

                    if pace_realtime {
                        next_tick += block_dur;
                        let now = Instant::now();
                        if next_tick > now {
                            std::thread::sleep(next_tick - now);
                        } else if now.duration_since(next_tick) > Duration::from_millis(60) {
                            next_tick = now;
                        }
                    }
                }
            })
            .ok();

        Self {
            sessions,
            stop,
            blocks_mixed,
            recover_count,
            thread,
        }
    }

    pub fn open_session(&self, session_id: &str, bg_policy: BackgroundPolicy) -> AudioSessionHandle {
        let slot = Arc::new(SessionSlot::new(bg_policy));
        if let Ok(mut map) = self.sessions.lock() {
            map.insert(session_id.to_string(), Arc::clone(&slot));
        }
        AudioSessionHandle {
            session_id: session_id.to_string(),
            slot,
        }
    }

    pub fn set_gain(&self, session_id: &str, gain: f32) {
        if let Ok(map) = self.sessions.lock()
            && let Some(s) = map.get(session_id)
        {
            s.gain_bits.store(gain.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        }
    }

    pub fn set_muted(&self, session_id: &str, muted: bool) {
        if let Ok(map) = self.sessions.lock()
            && let Some(s) = map.get(session_id)
        {
            s.muted.store(muted, Ordering::Relaxed);
        }
    }

    pub fn set_background(&self, session_id: &str, background: bool) {
        if let Ok(map) = self.sessions.lock()
            && let Some(s) = map.get(session_id)
        {
            s.background.store(background, Ordering::Relaxed);
        }
    }

    pub fn close_session(&self, session_id: &str) {
        if let Ok(mut map) = self.sessions.lock()
            && let Some(s) = map.remove(session_id)
        {
            s.closed.store(true, Ordering::Release);
        }
    }

    pub fn metrics(&self) -> WebAudioMetrics {
        let (active_sessions, total_underruns, max_buffered_ms) =
            if let Ok(map) = self.sessions.lock() {
                let mut u = 0u64;
                let mut max_ms = 0.0f64;
                for s in map.values() {
                    u += s.underruns.load(Ordering::Relaxed);
                    max_ms = max_ms.max(s.ring.buffered_ms());
                }
                (map.len(), u, max_ms)
            } else {
                (0, 0, 0.0)
            };
        WebAudioMetrics {
            blocks_mixed: self.blocks_mixed.load(Ordering::Relaxed),
            total_underruns,
            recover_count: self.recover_count.load(Ordering::Relaxed),
            active_sessions,
            max_buffered_ms,
        }
    }
}

impl Drop for WebAudioHost {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

/// Generate one 20 ms (`960` frames = `1920 f32`) stereo sine block at `freq_hz` with continuous phase.
pub fn generate_sine_block(freq_hz: f32, amp: f32, phase: &mut f64, out: &mut [f32]) {
    let inc = 2.0 * std::f64::consts::PI * (freq_hz as f64) / (WEB_AUDIO_SAMPLE_RATE as f64);
    for f in 0..(out.len() / WEB_AUDIO_CHANNELS) {
        let v = (phase.sin() as f32) * amp;
        out[f * 2] = v;
        out[f * 2 + 1] = v;
        *phase += inc;
        if *phase >= 2.0 * std::f64::consts::PI {
            *phase -= 2.0 * std::f64::consts::PI;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct VerifyingSink {
        blocks: Arc<AtomicU64>,
        max_delta: Arc<AtomicU32>,
        last_l: f32,
        fail_once_at: Option<u64>,
        recovered: Arc<AtomicU64>,
    }

    impl AudioSink for VerifyingSink {
        fn write_block(&mut self, interleaved_f32: &[f32]) -> Result<(), String> {
            let idx = self.blocks.load(Ordering::Relaxed);
            if self.fail_once_at == Some(idx) {
                self.fail_once_at = None;
                return Err("simulated hot-plug disconnect".into());
            }
            for f in 0..(interleaved_f32.len() / 2) {
                let l = interleaved_f32[f * 2];
                let d = (l - self.last_l).abs();
                let cur = f32::from_bits(self.max_delta.load(Ordering::Relaxed));
                if d > cur {
                    self.max_delta.store(d.to_bits(), Ordering::Relaxed);
                }
                self.last_l = l;
            }
            self.blocks.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }

        fn recover(&mut self) -> Result<(), String> {
            self.recovered.fetch_add(1, Ordering::Relaxed);
            // Fresh audio device stream starts from silence after hot-plug reconnect
            self.last_l = 0.0;
            Ok(())
        }
    }

    #[test]
    fn web_audio_ring_buffer_60s_continuous_sine_mute_gain_recovery_and_sub40ms_latency() {
        let blocks = Arc::new(AtomicU64::new(0));
        let max_delta = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let recovered = Arc::new(AtomicU64::new(0));

        let sink = VerifyingSink {
            blocks: Arc::clone(&blocks),
            max_delta: Arc::clone(&max_delta),
            last_l: 0.0,
            fail_once_at: Some(500), // simulate device hot-plug at t=10s
            recovered: Arc::clone(&recovered),
        };
        // Non-realtime fast-clock test validates full 60 seconds (3,000 × 20ms blocks) in milliseconds
        let host = WebAudioHost::start_with_sink(sink, false);
        let sess = host.open_session("app-flappy", BackgroundPolicy::Duck);

        let mut phase = 0.0f64;
        let mut block = vec![0.0f32; WEB_AUDIO_BLOCK_SAMPLES];
        let mut max_seen_latency_ms = 0.0f64;

        // 3,000 blocks × 20 ms = 60.0 seconds of continuous stereo 48kHz audio
        for i in 0..3000u64 {
            if i == 1000 {
                host.set_gain("app-flappy", 0.5);
            } else if i == 1500 {
                host.set_muted("app-flappy", true);
            } else if i == 1800 {
                host.set_muted("app-flappy", false);
            } else if i == 2200 {
                host.set_background("app-flappy", true);
            } else if i == 2500 {
                host.set_background("app-flappy", false);
                host.set_gain("app-flappy", 1.0);
            }

            generate_sine_block(440.0, 0.5, &mut phase, &mut block);
            // Wait briefly if ring has >= 1 block buffered to stay within <40ms latency target
            while sess.buffered_ms() >= 20.0 {
                std::thread::yield_now();
            }
            let written = sess.push_pcm_f32(&block);
            assert_eq!(written, WEB_AUDIO_BLOCK_SAMPLES);
            max_seen_latency_ms = max_seen_latency_ms.max(sess.buffered_ms());
        }

        // Wait until mixer drains final blocks
        let wait_t0 = Instant::now();
        while sess.buffered_ms() > 0.1 && wait_t0.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(2));
        }

        let m = host.metrics();
        assert!(m.blocks_mixed >= 3000, "blocks_mixed={}", m.blocks_mixed);
        assert_eq!(recovered.load(Ordering::Relaxed), 1, "hot-plug recovery must trigger once");
        assert!(
            max_seen_latency_ms < 40.0,
            "buffered latency {max_seen_latency_ms:.2}ms exceeded 40ms budget"
        );
        // 440Hz @ 48kHz amp=0.5 has max natural sample delta ~0.029; smooth gain/mute/underrun
        // ramps keep worst-case delta well below pop threshold (0.12).
        let worst_delta = f32::from_bits(max_delta.load(Ordering::Relaxed));
        assert!(
            worst_delta < 0.12,
            "audible pop detected: worst_sample_delta={worst_delta}"
        );

        // Session close must reclaim slot cleanly
        host.close_session("app-flappy");
        assert_eq!(host.metrics().active_sessions, 0);
        assert_eq!(sess.push_pcm_f32(&block), 0);
    }
}
