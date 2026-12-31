//! Native Pure-Rust Streaming Audio Engine (`symphonia` -> `/bin/snd-play -`)
//! and Global Background Music Controller (`bg_audio_*`) for `aginx-term`.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphError;
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, StandardTagKey};
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

/// Lightweight audio track metadata extracted via `symphonia` (tags + codec + duration).
#[derive(Debug, Clone, Default)]
pub struct AudioMeta {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub codec: String,
    pub dur_ms: u64,
    pub sample_rate: u32,
    pub channels: u32,
}

/// Probe an audio file's duration, codec label, sample rate, channels, and ID3/MP4/Vorbis/FLAC tags.
pub fn probe_audio_info(path: &Path) -> AudioMeta {
    let mut meta = AudioMeta::default();
    let Ok(file) = File::open(path) else {
        return meta;
    };
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
        meta.codec = ext.to_ascii_uppercase();
    }
    let Ok(mut probed) = symphonia::default::get_probe().format(
        &hint,
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    ) else {
        return meta;
    };

    // Extract standard tags from container or probe-level ID3 metadata
    let mut read_tags = |rev: &symphonia::core::meta::MetadataRevision| {
        for tag in rev.tags() {
            let val = tag.value.to_string();
            let trimmed = val.trim();
            if trimmed.is_empty() {
                continue;
            }
            match tag.std_key {
                Some(StandardTagKey::TrackTitle) if meta.title.is_empty() => {
                    meta.title = trimmed.to_string();
                }
                Some(StandardTagKey::Artist) | Some(StandardTagKey::AlbumArtist)
                    if meta.artist.is_empty() =>
                {
                    meta.artist = trimmed.to_string();
                }
                Some(StandardTagKey::Album) if meta.album.is_empty() => {
                    meta.album = trimmed.to_string();
                }
                _ => {}
            }
        }
    };
    if let Some(rev) = probed.format.metadata().current() {
        read_tags(rev);
    }
    if let Some(m) = probed.metadata.get()
        && let Some(rev) = m.current()
    {
        read_tags(rev);
    }

    for t in probed.format.tracks() {
        if t.codec_params.codec == symphonia::core::codecs::CODEC_TYPE_NULL {
            continue;
        }
        if let Some(sr) = t.codec_params.sample_rate {
            meta.sample_rate = sr;
        }
        if let Some(ch) = t.codec_params.channels {
            meta.channels = ch.count() as u32;
        }
        if let (Some(n_frames), Some(tb)) = (t.codec_params.n_frames, t.codec_params.time_base) {
            let secs = tb.calc_time(n_frames);
            meta.dur_ms = secs.seconds * 1000 + (secs.frac * 1000.0) as u64;
        }
        break;
    }
    meta
}

// ============================================================================
// Pure-Rust Streaming Audio Playback (`symphonia` -> `/bin/snd-play -`)
// ============================================================================

struct AudioShared {
    playing: bool,
    paused: bool,
    finished: bool,
    has_audio_track: bool,
    path: String,
    title: String,
    pos_ms: u64,
    dur_ms: u64,
    clock_base_ms: u64,
    clock_updated_at: Instant,
}

/// Shareable read-only handle to the active audio stream's master playback clock
/// (used by `VideoSession` to lock video PTS to hardware audio within ±15ms).
#[derive(Clone)]
pub struct AudioClock {
    shared: Arc<Mutex<AudioShared>>,
}

impl AudioClock {
    /// Returns the estimated live speaker playback timestamp in ms, or `None` if no
    /// audio track is active (silent video -> falls back cleanly to wall clock).
    pub fn clock_ms(&self) -> Option<u64> {
        let st = self.shared.lock().ok()?;
        if !st.has_audio_track || !st.playing {
            return None;
        }
        if st.paused {
            return Some(st.clock_base_ms);
        }
        let dt = st.clock_updated_at.elapsed().as_millis().min(400) as u64;
        Some(st.clock_base_ms.saturating_add(dt))
    }
}

/// Lightweight background audio player supporting standalone music (MP3/AAC/M4A/FLAC/WAV/OGG)
/// as well as the synchronized audio track of an `.mp4`/`.mkv` video.
pub struct AudioPlayer {
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    muted_flag: Arc<AtomicBool>,
    volume_pct: Arc<AtomicU8>,
    seek_target_ms: Arc<AtomicU64>,
    shared: Arc<Mutex<AudioShared>>,
    handle: Option<JoinHandle<()>>,
}

impl AudioPlayer {
    pub fn start(path: &Path, title: &str, vol_pct: u8) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let paused_flag = Arc::new(AtomicBool::new(false));
        let muted_flag = Arc::new(AtomicBool::new(false));
        let volume_pct = Arc::new(AtomicU8::new(resolve_media_vol(vol_pct)));
        let seek_target_ms = Arc::new(AtomicU64::new(u64::MAX));
        let shared = Arc::new(Mutex::new(AudioShared {
            playing: true,
            paused: false,
            finished: false,
            has_audio_track: false,
            path: path.to_string_lossy().to_string(),
            title: title.to_string(),
            pos_ms: 0,
            dur_ms: 0,
            clock_base_ms: 0,
            clock_updated_at: Instant::now(),
        }));

        let p_owned = path.to_path_buf();
        let stop_c = Arc::clone(&stop_flag);
        let pause_c = Arc::clone(&paused_flag);
        let mute_c = Arc::clone(&muted_flag);
        let vol_c = Arc::clone(&volume_pct);
        let seek_c = Arc::clone(&seek_target_ms);
        let shared_c = Arc::clone(&shared);

        let handle = std::thread::Builder::new()
            .name("baize-audio".into())
            .spawn(move || {
                run_audio_thread(
                    &p_owned, &vol_c, &stop_c, &pause_c, &mute_c, &seek_c, &shared_c,
                );
            })
            .ok();

        Self {
            stop_flag,
            paused_flag,
            muted_flag,
            volume_pct,
            seek_target_ms,
            shared,
            handle,
        }
    }

    pub fn clock_handle(&self) -> AudioClock {
        AudioClock {
            shared: Arc::clone(&self.shared),
        }
    }

    pub fn seek(&self, target_ms: u64) {
        self.seek_target_ms.store(target_ms, Ordering::Release);
        if let Ok(mut st) = self.shared.lock() {
            let clamped = if st.dur_ms > 0 {
                target_ms.min(st.dur_ms)
            } else {
                target_ms
            };
            st.pos_ms = clamped;
            st.clock_base_ms = clamped;
            st.clock_updated_at = Instant::now();
            st.finished = false;
        }
    }

    pub fn set_paused(&self, p: bool) {
        self.paused_flag.store(p, Ordering::Relaxed);
        if let Ok(mut st) = self.shared.lock() {
            if p && !st.paused {
                let dt = st.clock_updated_at.elapsed().as_millis().min(400) as u64;
                st.clock_base_ms = st.clock_base_ms.saturating_add(dt);
            }
            st.clock_updated_at = Instant::now();
            st.paused = p;
        }
    }

    pub fn set_muted(&self, m: bool) {
        self.muted_flag.store(m, Ordering::Relaxed);
    }

    pub fn is_muted(&self) -> bool {
        self.muted_flag.load(Ordering::Relaxed)
    }

    /// Dynamically adjust live playback volume (`0..=72`) with smooth de-pop gain slewing
    /// and zero ALSA restart. Unmutes automatically when raising/stepping volume.
    pub fn set_volume(&self, vol: u8) {
        self.volume_pct.store(vol.min(72), Ordering::Relaxed);
        if vol > 0 {
            self.muted_flag.store(false, Ordering::Relaxed);
        }
    }

    pub fn volume(&self) -> u8 {
        self.volume_pct.load(Ordering::Relaxed)
    }

    pub fn status_json(&self) -> serde_json::Value {
        if let Ok(st) = self.shared.lock() {
            serde_json::json!({
                "playing": st.playing,
                "paused": st.paused,
                "finished": st.finished,
                "path": st.path,
                "title": st.title,
                "pos_ms": st.pos_ms,
                "dur_ms": st.dur_ms,
                "volume": self.volume_pct.load(Ordering::Relaxed),
                "muted": self.muted_flag.load(Ordering::Relaxed),
            })
        } else {
            serde_json::json!({ "playing": false, "finished": false })
        }
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Perceptual quadratic gain curve mapping safe hardware volume (`0..=72`) to PCM scale
/// (`0.0..=0.72`). Keeps peak safely below speaker amp distortion while making each ±6 key
/// press an unmistakable ~2.5 dB loudness step down to whisper-quiet night listening.
pub(crate) fn vol_pct_to_gain(vol: u8) -> f32 {
    if vol == 0 {
        return 0.0;
    }
    let norm = (vol.min(72) as f32) / 72.0;
    0.72 * norm * norm
}

/// Resolve playback volume (respects `/var/lib/aginx/voice/vol` when set; defaults to 56 to
/// stay safely below Pixel 5 CS35L41 amp overdrive distortion at vol >= 75).
fn resolve_media_vol(requested: u8) -> u8 {
    let min_v = hwd::from_path(&hwd::default_path())
        .ok()
        .map(|d| d.audio.volume_min as u8)
        .unwrap_or(20)
        .clamp(10, 40);
    if let Ok(raw) = std::fs::read_to_string("/var/lib/aginx/voice/vol")
        && let Ok(v) = raw.trim().parse::<u8>() {
            return v.clamp(min_v, 72);
        }
    requested.clamp(min_v, 72)
}

/// Stateful continuous audio resampler + de-pop gain slewer across packet boundaries.
struct PcmStreamAdapter {
    dst_rate: u32,
    dst_ch: usize,
    mono_mix: bool,
    phase: f64,
    prev_l: f32,
    prev_r: f32,
    has_prev: bool,
    gain: f32,
    slew_step: f32,
}

impl PcmStreamAdapter {
    fn new(dst_rate: u32, dst_ch: usize, mono_mix: bool) -> Self {
        let ramp_frames = (dst_rate as f32 * 0.015).max(1.0); // 15ms de-pop ramp
        Self {
            dst_rate: dst_rate.max(8_000),
            dst_ch: dst_ch.max(1),
            mono_mix,
            phase: 0.0,
            prev_l: 0.0,
            prev_r: 0.0,
            has_prev: false,
            gain: 0.0, // start at 0 -> smooth 15ms fade-in prevents speaker click
            slew_step: 1.0 / ramp_frames,
        }
    }

    fn push_frame(&mut self, l_in: f32, r_in: f32, target_gain: f32, out: &mut Vec<u8>) {
        if self.gain < target_gain {
            self.gain = (self.gain + self.slew_step).min(target_gain);
        } else if self.gain > target_gain {
            self.gain = (self.gain - self.slew_step).max(target_gain);
        }
        let (l_sig, r_sig) = if self.mono_mix {
            let m = (l_in + r_in) * 0.5;
            (m, m)
        } else {
            (l_in, r_in)
        };
        let l = (l_sig * self.gain).clamp(-32768.0, 32767.0).round() as i16;
        let r = (r_sig * self.gain).clamp(-32768.0, 32767.0).round() as i16;
        out.extend_from_slice(&l.to_le_bytes());
        if self.dst_ch >= 2 {
            out.extend_from_slice(&r.to_le_bytes());
            for _ in 2..self.dst_ch {
                out.extend_from_slice(&l.to_le_bytes());
            }
        }
    }

    /// Convert an interleaved `i16` decoded packet (`ch` channels, `in_rate` Hz) into
    /// `dst_rate` Hz / `dst_ch` channels S16_LE bytes with seamless phase continuity.
    /// Returns the number of output frames emitted.
    fn process_packet(
        &mut self,
        samples: &[i16],
        ch: usize,
        in_rate: u32,
        muted: bool,
        target_scale: f32,
        out: &mut Vec<u8>,
    ) -> usize {
        let ch = ch.max(1);
        let in_rate = in_rate.max(8_000);
        let in_frames = samples.len() / ch;
        if in_frames == 0 {
            return 0;
        }
        let target_gain = if muted {
            0.0
        } else {
            target_scale.clamp(0.0, 1.0)
        };
        let r_off = if ch >= 2 { 1 } else { 0 };
        let sample_lr = |idx: usize| -> (f32, f32) {
            let base = idx * ch;
            (samples[base] as f32, samples[base + r_off] as f32)
        };

        out.clear();
        let mut emitted = 0usize;
        if in_rate == self.dst_rate {
            for i in 0..in_frames {
                let (l, r) = sample_lr(i);
                self.push_frame(l, r, target_gain, out);
                emitted += 1;
            }
            let (last_l, last_r) = sample_lr(in_frames - 1);
            self.prev_l = last_l;
            self.prev_r = last_r;
            self.has_prev = true;
            self.phase = 0.0;
            return emitted;
        }

        let step = in_rate as f64 / self.dst_rate as f64;
        if !self.has_prev {
            let (l0, r0) = sample_lr(0);
            self.prev_l = l0;
            self.prev_r = r0;
            self.has_prev = true;
        }
        let limit = (in_frames - 1) as f64;
        while self.phase <= limit {
            let (l, r) = if self.phase < 0.0 {
                let frac = (self.phase + 1.0) as f32;
                let (n_l, n_r) = sample_lr(0);
                (
                    self.prev_l + (n_l - self.prev_l) * frac,
                    self.prev_r + (n_r - self.prev_r) * frac,
                )
            } else {
                let i0 = (self.phase as usize).min(in_frames - 1);
                let i1 = (i0 + 1).min(in_frames - 1);
                let frac = (self.phase - i0 as f64) as f32;
                let (l0, r0) = sample_lr(i0);
                let (l1, r1) = sample_lr(i1);
                (l0 + (l1 - l0) * frac, r0 + (r1 - r0) * frac)
            };
            self.push_frame(l, r, target_gain, out);
            emitted += 1;
            self.phase += step;
        }
        self.phase -= in_frames as f64;
        let (last_l, last_r) = sample_lr(in_frames - 1);
        self.prev_l = last_l;
        self.prev_r = last_r;
        emitted
    }
}

/// Probe and stream decoded PCM to `/bin/snd-play <dev> - 48000 2 100` (unity passthrough;
/// dynamic perceptual volume & de-pop slewing happen live inside `PcmStreamAdapter`).
fn run_audio_thread(
    path: &Path,
    volume_pct: &AtomicU8,
    stop_flag: &AtomicBool,
    paused_flag: &AtomicBool,
    muted_flag: &AtomicBool,
    seek_target_ms: &AtomicU64,
    shared: &Mutex<AudioShared>,
) {
    let finish = |natural_eof: bool| {
        if let Ok(mut st) = shared.lock() {
            st.playing = false;
            if natural_eof {
                st.finished = true;
                if st.dur_ms > 0 {
                    st.pos_ms = st.dur_ms;
                }
            }
        }
    };

    let Ok(file) = File::open(path) else {
        finish(false);
        return;
    };
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let Ok(probed) = symphonia::default::get_probe().format(
        &hint,
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    ) else {
        eprintln!("aginx-term: audio probe failed for {}", path.display());
        finish(false);
        return;
    };

    let mut format = probed.format;
    let mut selected = None;
    for t in format.tracks() {
        if t.codec_params.codec == symphonia::core::codecs::CODEC_TYPE_NULL {
            continue;
        }
        if let Ok(dec) =
            symphonia::default::get_codecs().make(&t.codec_params, &DecoderOptions::default())
        {
            selected = Some((t.clone(), dec));
            break;
        }
    }
    let Some((track, mut decoder)) = selected else {
        eprintln!("aginx-term: no decodable audio track in {}", path.display());
        finish(false);
        return;
    };
    let track_id = track.id;
    let mut dur_ms_known = 0u64;
    if let (Some(n_frames), Some(tb)) = (track.codec_params.n_frames, track.codec_params.time_base) {
        let secs = tb.calc_time(n_frames);
        dur_ms_known = secs.seconds * 1000 + (secs.frac * 1000.0) as u64;
    }
    if let Ok(mut st) = shared.lock() {
        st.dur_ms = dur_ms_known;
        st.has_audio_track = true;
        st.clock_updated_at = Instant::now();
    }

    // Resolve ALSA playback params from D14 device.toml (no-op on macOS host)
    let (pcm_dev, dst_rate, dst_ch, mono_mix, has_snd_play) = if Path::new("/bin/snd-play").is_file() {
        let dev = hwd::from_path(&hwd::default_path()).ok();
        let pcm = dev
            .as_ref()
            .map(|d| d.audio.playback_pcm.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/dev/snd/pcmC0D0p".into());
        let rate = dev.as_ref().map(|d| d.audio.rate.max(16_000)).unwrap_or(48_000);
        let ch = dev
            .as_ref()
            .map(|d| d.audio.playback_channels.max(1))
            .unwrap_or(2);
        let mm = dev.as_ref().map(|d| d.quirks.playback_dup_mono).unwrap_or(false);
        (pcm, rate, ch as usize, mm, true)
    } else {
        (String::new(), 48_000, 2, false, false)
    };
    // Spawn `/bin/snd-play` at unity gain (100) with EBUSY teardown retry; live volume scaling
    // is applied smoothly in `PcmStreamAdapter` so physical Vol+/Vol- keys work immediately.
    let spawn_snd = || -> Option<Child> {
        if !has_snd_play {
            return None;
        }
        for attempt in 0..5 {
            let mut c = match Command::new("/bin/snd-play")
                .args([
                    pcm_dev.as_str(),
                    "-",
                    &dst_rate.to_string(),
                    &dst_ch.to_string(),
                    "100",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::inherit())
                .spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("aginx-term: snd-play spawn failed: {e}");
                    return None;
                }
            };
            // Wait 35ms to ensure open/HW_PARAMS didn't bounce immediately with EBUSY
            std::thread::sleep(Duration::from_millis(35));
            match c.try_wait() {
                Ok(None) => return Some(c),
                Ok(Some(st)) => {
                    eprintln!(
                        "aginx-term: snd-play exited early ({st}) on attempt {}, retrying",
                        attempt + 1
                    );
                    std::thread::sleep(Duration::from_millis(120));
                }
                Err(_) => return Some(c),
            }
        }
        None
    };

    let mut child = spawn_snd();
    let mut adapter = PcmStreamAdapter::new(dst_rate, dst_ch, mono_mix);
    let mut pcm_bytes = Vec::with_capacity(32 * 1024);
    let mut out_frames_total = 0u64;
    let silence_chunk = vec![0u8; (dst_rate as usize / 50) * dst_ch * 2]; // 20ms silence
    let mut paused_since: Option<Instant> = None;
    let mut pace_origin = Instant::now();
    let mut pace_frames_base = 0u64;
    const AUDIO_LEAD_CAP_MS: u64 = 420;

    let mut natural_eof = false;

    while !stop_flag.load(Ordering::Relaxed) {
        // Apply any pending seek immediately (even while paused) and flush ALSA ring
        let req_seek = seek_target_ms.swap(u64::MAX, Ordering::AcqRel);
        if req_seek != u64::MAX {
            let clamped_ms = if dur_ms_known > 0 {
                req_seek.min(dur_ms_known.saturating_sub(50))
            } else {
                req_seek
            };
            let seek_to = SeekTo::Time {
                time: Time::new(clamped_ms / 1000, (clamped_ms % 1000) as f64 / 1000.0),
                track_id: Some(track_id),
            };
            if format.seek(SeekMode::Coarse, seek_to).is_ok() {
                decoder.reset();
                adapter.phase = 0.0;
                adapter.has_prev = false;
                adapter.gain = 0.0;
                out_frames_total = clamped_ms.saturating_mul(dst_rate as u64) / 1000;
                pace_origin = Instant::now();
                pace_frames_base = out_frames_total;
                if let Some(mut c) = child.take() {
                    drop(c.stdin.take());
                    let _ = c.kill();
                    let _ = c.wait();
                }
                if !paused_flag.load(Ordering::Relaxed) && has_snd_play {
                    child = spawn_snd();
                }
                if let Ok(mut st) = shared.lock() {
                    st.pos_ms = clamped_ms;
                    st.clock_base_ms = clamped_ms;
                    st.clock_updated_at = Instant::now();
                    st.finished = false;
                }
            }
        }

        if paused_flag.load(Ordering::Relaxed) {
            let since = *paused_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= Duration::from_secs(4) {
                // Release ALSA device cleanly after 4s paused to save speaker amp power
                if let Some(mut c) = child.take() {
                    drop(c.stdin.take());
                    let _ = c.kill();
                    let _ = c.wait();
                }
                std::thread::sleep(Duration::from_millis(40));
            } else if let Some(ref mut c) = child {
                // Feed silent frames briefly so quick pause/resume never drops buffered audio or pops
                if let Some(ref mut stdin) = c.stdin
                    && stdin.write_all(&silence_chunk).is_err() {
                        let _ = c.kill();
                        let _ = c.wait();
                        child = None;
                    }
            } else {
                std::thread::sleep(Duration::from_millis(35));
            }
            continue;
        }
        if paused_since.take().is_some() {
            // Smooth 15ms fade-in back from pause and reset lead pacer
            adapter.gain = 0.0;
            pace_origin = Instant::now();
            pace_frames_base = out_frames_total;
        }
        if has_snd_play && child.is_none() {
            child = spawn_snd();
            adapter.gain = 0.0;
            pace_origin = Instant::now();
            pace_frames_base = out_frames_total;
        }

        // Keep at most ~420ms buffered ahead in pipe + ALSA ring (above 250ms start_threshold
        // for zero underruns, yet tight enough that Vol+/Vol- changes are heard in ~0.35s).
        if has_snd_play {
            let emitted_since_ms =
                out_frames_total.saturating_sub(pace_frames_base) * 1000 / dst_rate as u64;
            while !stop_flag.load(Ordering::Relaxed) && !paused_flag.load(Ordering::Relaxed) {
                let elapsed_ms = pace_origin.elapsed().as_millis() as u64;
                if emitted_since_ms <= elapsed_ms + AUDIO_LEAD_CAP_MS {
                    break;
                }
                let wait = (emitted_since_ms - elapsed_ms - AUDIO_LEAD_CAP_MS).min(25);
                std::thread::sleep(Duration::from_millis(wait.max(5)));
            }
            if stop_flag.load(Ordering::Relaxed) || paused_flag.load(Ordering::Relaxed) {
                continue;
            }
        }

        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphError::IoError(_)) | Err(SymphError::ResetRequired) => {
                natural_eof = true;
                break;
            }
            Err(_) => continue,
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(_) => continue,
        };

        let spec = *decoded.spec();
        let ch = spec.channels.count().max(1);
        let in_rate = spec.rate.max(8_000);
        let mut sbuf = SampleBuffer::<i16>::new(decoded.capacity() as u64, spec);
        sbuf.copy_interleaved_ref(decoded);
        let target_scale = vol_pct_to_gain(volume_pct.load(Ordering::Relaxed));
        let out_frames = adapter.process_packet(
            sbuf.samples(),
            ch,
            in_rate,
            muted_flag.load(Ordering::Relaxed),
            target_scale,
            &mut pcm_bytes,
        );
        if out_frames == 0 {
            continue;
        }

        if let Some(ref mut c) = child {
            let mut write_failed = false;
            if let Some(ref mut stdin) = c.stdin
                && stdin.write_all(&pcm_bytes).is_err() {
                    write_failed = true;
                }
            if write_failed {
                let _ = c.kill();
                let _ = c.wait();
                child = spawn_snd();
                if let Some(ref mut c2) = child {
                    if let Some(ref mut stdin) = c2.stdin
                        && stdin.write_all(&pcm_bytes).is_err() {
                            let _ = c2.kill();
                            let _ = c2.wait();
                            child = None;
                            break;
                        }
                } else {
                    break;
                }
            }
        }
        out_frames_total += out_frames as u64;
        let emitted_ms = out_frames_total * 1000 / dst_rate as u64;
        let heard_ms = if has_snd_play {
            let paced = (pace_frames_base * 1000 / dst_rate as u64)
                .saturating_add(pace_origin.elapsed().as_millis() as u64);
            // Subtract ~120ms ALSA hardware ring latency once audio has filled past startup
            paced.min(emitted_ms).saturating_sub(if emitted_ms > 180 { 120 } else { 0 })
        } else {
            emitted_ms
        };
        if let Ok(mut st) = shared.lock() {
            st.pos_ms = heard_ms;
            st.clock_base_ms = heard_ms;
            st.clock_updated_at = Instant::now();
        }
    }

    if let Some(mut c) = child {
        drop(c.stdin.take());
        if stop_flag.load(Ordering::Relaxed) {
            let _ = c.kill();
        }
        let _ = c.wait();
    }
    finish(natural_eof && !stop_flag.load(Ordering::Relaxed));
}

// ============================================================================
// Global Background Music Controller (for `audio_play` / `audio_stop` RPCs)
// ============================================================================

static BG_AUDIO: Mutex<Option<AudioPlayer>> = Mutex::new(None);
static LAST_BG_VOL: AtomicU8 = AtomicU8::new(0);

fn effective_bg_vol() -> u8 {
    let saved = LAST_BG_VOL.load(Ordering::Relaxed);
    if saved > 0 {
        saved.min(72)
    } else {
        resolve_media_vol(52)
    }
}

pub fn bg_audio_play(path: &Path, title: &str) -> serde_json::Value {
    bg_audio_stop();
    let vol = effective_bg_vol();
    let player = AudioPlayer::start(path, title, vol);
    player.set_volume(vol);
    let st = player.status_json();
    if let Ok(mut guard) = BG_AUDIO.lock() {
        *guard = Some(player);
    }
    st
}

pub fn bg_audio_pause(paused: bool) -> serde_json::Value {
    let restart_info = if let Ok(guard) = BG_AUDIO.lock()
        && let Some(ref p) = *guard
    {
        let st = p.status_json();
        if !paused && st["playing"].as_bool() == Some(false) {
            Some((
                st["path"].as_str().unwrap_or("").to_string(),
                st["title"].as_str().unwrap_or("").to_string(),
                p.volume(),
            ))
        } else {
            p.set_paused(paused);
            return p.status_json();
        }
    } else {
        return serde_json::json!({ "playing": false, "finished": false });
    };
    if let Some((path, title, vol)) = restart_info
        && !path.is_empty()
    {
        LAST_BG_VOL.store(vol.min(72), Ordering::Relaxed);
        return bg_audio_play(Path::new(&path), &title);
    }
    serde_json::json!({ "playing": false, "finished": false })
}

pub fn bg_audio_seek(pos_ms: u64) -> serde_json::Value {
    let restart_info = if let Ok(guard) = BG_AUDIO.lock()
        && let Some(ref p) = *guard
    {
        let st = p.status_json();
        if st["playing"].as_bool() == Some(false) {
            Some((
                st["path"].as_str().unwrap_or("").to_string(),
                st["title"].as_str().unwrap_or("").to_string(),
                p.volume(),
            ))
        } else {
            p.seek(pos_ms);
            return p.status_json();
        }
    } else {
        return serde_json::json!({ "playing": false, "finished": false });
    };
    if let Some((path, title, vol)) = restart_info
        && !path.is_empty()
    {
        bg_audio_stop();
        let player = AudioPlayer::start(Path::new(&path), &title, vol);
        player.set_volume(vol);
        player.seek(pos_ms);
        let st = player.status_json();
        if let Ok(mut guard) = BG_AUDIO.lock() {
            *guard = Some(player);
        }
        return st;
    }
    serde_json::json!({ "playing": false, "finished": false })
}

pub fn bg_audio_stop() {
    if let Ok(mut guard) = BG_AUDIO.lock()
        && let Some(mut p) = guard.take() {
            p.stop();
        }
}

pub fn bg_audio_set_volume(vol: u8) {
    let clamped = vol.min(72);
    LAST_BG_VOL.store(clamped, Ordering::Relaxed);
    if Path::new("/var/lib/aginx/voice").is_dir() {
        let _ = std::fs::write("/var/lib/aginx/voice/vol", clamped.to_string());
    }
    if let Ok(guard) = BG_AUDIO.lock()
        && let Some(ref p) = *guard
    {
        p.set_volume(clamped);
    }
}

pub fn bg_audio_set_volume_status(vol: u8) -> serde_json::Value {
    bg_audio_set_volume(vol);
    if let Ok(guard) = BG_AUDIO.lock()
        && let Some(ref p) = *guard
    {
        return p.status_json();
    }
    serde_json::json!({ "playing": false, "volume": vol.min(72), "finished": false })
}

pub fn bg_audio_set_muted(muted: bool) -> serde_json::Value {
    if let Ok(guard) = BG_AUDIO.lock()
        && let Some(ref p) = *guard
    {
        p.set_muted(muted);
        return p.status_json();
    }
    serde_json::json!({ "playing": false, "muted": muted, "finished": false })
}

pub fn bg_audio_status() -> serde_json::Value {
    if let Ok(guard) = BG_AUDIO.lock()
        && let Some(ref p) = *guard {
            return p.status_json();
        }
    serde_json::json!({ "playing": false, "finished": false })
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_stream_adapter_handles_mono_upsample_and_44k1_continuously_without_clicks() {
        // Positive 1: 24 kHz mono sine across 6 packets -> 48 kHz stereo (exact 2x frames, L==R, zero jumps)
        let mut ad = PcmStreamAdapter::new(48_000, 2, false);
        let mut all_l = Vec::new();
        let mut buf = Vec::new();
        for pkt in 0..6 {
            let mut mono = Vec::with_capacity(512);
            for i in 0..512 {
                let t = (pkt * 512 + i) as f64 / 24_000.0;
                mono.push((16000.0 * (2.0 * std::f64::consts::PI * 440.0 * t).sin()) as i16);
            }
            let n = ad.process_packet(&mono, 1, 24_000, false, 1.0, &mut buf);
            assert!((1023..=1025).contains(&n), "expected ~1024 frames, got {n}");
            for frame in buf.as_chunks::<4>().0 {
                let l = i16::from_le_bytes([frame[0], frame[1]]);
                let r = i16::from_le_bytes([frame[2], frame[3]]);
                assert_eq!(l, r, "mono input must duplicate L==R cleanly");
                all_l.push(l);
            }
        }
        // After 15ms (720 frames) fade-in, max adjacent sample delta for 440Hz @48kHz is ~920; verify zero spikes!
        let max_step = all_l[1000..]
            .windows(2)
            .map(|w| (w[1] as i32 - w[0] as i32).abs())
            .max()
            .unwrap_or(0);
        assert!(max_step < 1400, "unexpected discontinuity spike: {max_step}");

        // Positive 2: 44.1 kHz stereo across 10 packets -> smooth 48 kHz stereo
        let mut ad2 = PcmStreamAdapter::new(48_000, 2, false);
        let mut emitted_total = 0usize;
        for pkt in 0..10 {
            let mut st = Vec::with_capacity(1024 * 2);
            for i in 0..1024 {
                let t = (pkt * 1024 + i) as f64 / 44_100.0;
                let v = (12000.0 * (2.0 * std::f64::consts::PI * 660.0 * t).sin()) as i16;
                st.push(v);
                st.push(-v);
            }
            emitted_total += ad2.process_packet(&st, 2, 44_100, false, 1.0, &mut buf);
        }
        let expected = (10_240.0 * 48_000.0 / 44_100.0) as usize;
        assert!(
            emitted_total.abs_diff(expected) <= 4,
            "44.1k->48k frame count drift: got {emitted_total}, expected ~{expected}"
        );

        // Negative: muting smoothly ramps output all the way to digital zero
        let loud = vec![20_000i16; 2048 * 2];
        ad2.process_packet(&loud, 2, 48_000, true, 1.0, &mut buf);
        let tail_max = buf[buf.len() - 400..]
            .as_chunks::<2>().0.iter()
            .map(|c| i16::from_le_bytes([c[0], c[1]]).abs())
            .max()
            .unwrap_or(1);
        assert_eq!(tail_max, 0, "muted tail must settle to exact silence");

        // Positive 3: `mono_mix = true` sums hard-panned L+R stereo evenly onto both slots (for single-speaker devices)
        let mut ad3 = PcmStreamAdapter::new(48_000, 2, true);
        ad3.gain = 1.0;
        let hard_left = [20_000i16, 0, 20_000, 0];
        ad3.process_packet(&hard_left, 2, 48_000, false, 1.0, &mut buf);
        let l0 = i16::from_le_bytes([buf[0], buf[1]]);
        let r0 = i16::from_le_bytes([buf[2], buf[3]]);
        assert_eq!(l0, 10_000);
        assert_eq!(r0, 10_000);

        // Positive 4: live perceptual volume scaling is strictly monotonic and safe at ceiling
        assert_eq!(vol_pct_to_gain(0), 0.0);
        assert!(vol_pct_to_gain(20) > 0.04 && vol_pct_to_gain(20) < 0.08);
        assert!(vol_pct_to_gain(56) > vol_pct_to_gain(38));
        assert!((vol_pct_to_gain(72) - 0.72).abs() < 0.001);
        assert_eq!(vol_pct_to_gain(100), vol_pct_to_gain(72));

        let mut ad4 = PcmStreamAdapter::new(48_000, 2, false);
        let tone = vec![20_000i16; 2048 * 2];
        ad4.process_packet(&tone, 2, 48_000, false, vol_pct_to_gain(20), &mut buf);
        let amp_lo = i16::from_le_bytes([buf[buf.len() - 4], buf[buf.len() - 3]]).abs();
        ad4.process_packet(&tone, 2, 48_000, false, vol_pct_to_gain(72), &mut buf);
        let amp_hi = i16::from_le_bytes([buf[buf.len() - 4], buf[buf.len() - 3]]).abs();
        assert!(amp_lo > 800 && amp_lo < 1500, "unexpected low-vol amp: {amp_lo}");
        assert!(amp_hi > 14_000 && amp_hi <= 14_500, "unexpected high-vol amp: {amp_hi}");
    }

    fn write_test_wav(path: &Path, sample_rate: u32, channels: u16, dur_ms: u32) {
        let frames = (sample_rate as u64 * dur_ms as u64 / 1000) as usize;
        let data_bytes = (frames * channels as usize * 2) as u32;
        let mut buf = Vec::with_capacity(44 + data_bytes as usize);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        buf.extend_from_slice(b"WAVE");
        buf.extend_from_slice(b"fmt ");
        buf.extend_from_slice(&16u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
        buf.extend_from_slice(&channels.to_le_bytes());
        buf.extend_from_slice(&sample_rate.to_le_bytes());
        let byte_rate = sample_rate * channels as u32 * 2;
        buf.extend_from_slice(&byte_rate.to_le_bytes());
        let block_align = channels * 2;
        buf.extend_from_slice(&block_align.to_le_bytes());
        buf.extend_from_slice(&16u16.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..frames {
            let t = i as f64 / sample_rate as f64;
            let s = (10000.0 * (2.0 * std::f64::consts::PI * 440.0 * t).sin()) as i16;
            for _ in 0..channels {
                buf.extend_from_slice(&s.to_le_bytes());
            }
        }
        std::fs::write(path, &buf).unwrap();
    }

    #[test]
    fn probe_audio_info_and_player_seek_volume_eof() {
        let tmp = std::env::temp_dir().join(format!("baize-audio-test-{}.wav", std::process::id()));
        write_test_wav(&tmp, 48_000, 2, 1200);

        // Positive: valid WAV probe
        let meta = probe_audio_info(&tmp);
        assert_eq!(meta.codec, "WAV");
        assert_eq!(meta.sample_rate, 48_000);
        assert_eq!(meta.channels, 2);
        assert!(
            (1180..=1220).contains(&meta.dur_ms),
            "expected ~1200ms WAV duration, got {}",
            meta.dur_ms
        );

        // Negative: corrupt & nonexistent files return zeroed metadata without panicking
        let bad = std::env::temp_dir().join(format!("baize-audio-bad-{}.mp3", std::process::id()));
        std::fs::write(&bad, b"not-valid-audio-bytes").unwrap();
        let bad_meta = probe_audio_info(&bad);
        assert_eq!(bad_meta.dur_ms, 0);
        assert_eq!(bad_meta.sample_rate, 0);
        let missing_meta = probe_audio_info(Path::new("/nonexistent/baize-missing.flac"));
        assert_eq!(missing_meta.dur_ms, 0);

        // Positive: AudioPlayer volume, mute, seek, and natural EOF (`finished = true`)
        let mut p = AudioPlayer::start(&tmp, "Test Tone", 44);
        p.set_paused(true);
        p.set_volume(36);
        assert_eq!(p.volume(), 36);
        p.set_volume(99);
        assert_eq!(p.volume(), 72, "volume must clamp to hardware safe ceiling 72");
        p.set_muted(true);
        assert!(p.is_muted());
        p.set_volume(40);
        assert!(!p.is_muted(), "raising volume must unmute automatically");
        p.seek(600);
        let st_mid = p.status_json();
        assert_eq!(st_mid["volume"], 40);
        assert_eq!(st_mid["muted"], false);
        assert!(st_mid["pos_ms"].as_u64().unwrap() >= 600);

        // Resume and wait for decode to reach natural EOF (fast when /bin/snd-play is absent on host)
        p.set_paused(false);
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut final_st = p.status_json();
        while Instant::now() < deadline {
            final_st = p.status_json();
            if final_st["finished"].as_bool() == Some(true) {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(final_st["finished"], true, "natural EOF must set finished=true: {final_st}");
        assert_eq!(final_st["playing"], false);
        p.stop();

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(&bad);
    }
}
