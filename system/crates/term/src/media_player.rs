//! Native Pure-Rust Media Engine for `aginx-term`:
//! - **Audio playback (`AudioPlayer`)**: MP3 / AAC / M4A / FLAC / WAV / OGG decoded via
//!   `symphonia`, linearly resampled to device PCM rate (48kHz stereo S16_LE), streamed
//!   directly into `/bin/snd-play <playback_pcm> - 48000 2 <vol>` stdin (zero temp files).
//! - **Video playback (`VideoSession`)**: MP4 container demux via `mp4`, H.264 decode via
//!   `openh264`, real-time YUV420p -> XRGB8888 fullscreen DRM rendering synchronized with the
//!   MP4's AAC audio track, plus WeChat-style top-right close capsule and bottom transport HUD.
//! - **Video cover thumbnail (`extract_video_thumb`)**: decodes first H.264 keyframe of any
//!   `.mp4`/`.m4v`/`.mov` file and encodes a crisp JPEG via `aginx_img` for `相册`.

use std::fs::File;
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use openh264::formats::YUVSource;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::diting_host::{draw_mini_capsule, CapsuleGeom};
use crate::fill_rect;
use crate::phone_ui::{
    fill_circle_aa, fill_glass_rect, ui_measure, ui_text, ui_text_centered, Rect,
};

pub fn is_video_filename(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.ends_with(".mp4") || l.ends_with(".m4v") || l.ends_with(".mov")
}

pub fn is_audio_filename(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.ends_with(".mp3")
        || l.ends_with(".m4a")
        || l.ends_with(".aac")
        || l.ends_with(".flac")
        || l.ends_with(".wav")
        || l.ends_with(".ogg")
}

/// Convert AVCC length-prefixed H.264 sample bytes (`4-byte BE length + NAL`) into Annex-B
/// (`00 00 00 01 + NAL`) for OpenH264.
fn avcc_to_annexb(sample: &[u8], out: &mut Vec<u8>) {
    let mut off = 0usize;
    while off + 4 <= sample.len() {
        let n = u32::from_be_bytes([
            sample[off],
            sample[off + 1],
            sample[off + 2],
            sample[off + 3],
        ]) as usize;
        off += 4;
        if n == 0 || off + n > sample.len() {
            break;
        }
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(&sample[off..off + n]);
        off += n;
    }
}

/// Build Annex-B SPS + PPS parameter sets from an `mp4::Mp4Track`.
fn build_sps_pps_annexb(track: &mp4::Mp4Track) -> Vec<u8> {
    let mut hdr = Vec::new();
    if let Ok(sps) = track.sequence_parameter_set() {
        if !sps.is_empty() {
            hdr.extend_from_slice(&[0, 0, 0, 1]);
            hdr.extend_from_slice(sps);
        }
    }
    if let Ok(pps) = track.picture_parameter_set() {
        if !pps.is_empty() {
            hdr.extend_from_slice(&[0, 0, 0, 1]);
            hdr.extend_from_slice(pps);
        }
    }
    hdr
}

/// Convert interleaved RGB8 bytes into XRGB8888 `Vec<u32>`.
fn rgb8_to_xrgb(rgb: &[u8], w: usize, h: usize) -> Vec<u32> {
    let mut out = vec![0u32; w * h];
    for i in 0..out.len() {
        let base = i * 3;
        if base + 2 < rgb.len() {
            out[i] = ((rgb[base] as u32) << 16)
                | ((rgb[base + 1] as u32) << 8)
                | (rgb[base + 2] as u32);
        }
    }
    out
}

/// Fast nearest/box resize + optional center-square crop of an XRGB8888 frame.
fn resize_xrgb(
    src: &[u32],
    sw: usize,
    sh: usize,
    max_dim: usize,
    crop_square: bool,
) -> (Vec<u32>, usize, usize) {
    if sw == 0 || sh == 0 {
        return (Vec::new(), 0, 0);
    }
    let (cx0, cy0, cw, ch) = if crop_square {
        let side = sw.min(sh);
        ((sw - side) / 2, (sh - side) / 2, side, side)
    } else {
        (0, 0, sw, sh)
    };
    let max_side = cw.max(ch).max(1);
    let (dw, dh) = if max_side > max_dim {
        let dw = (cw * max_dim / max_side).max(1);
        let dh = (ch * max_dim / max_side).max(1);
        (dw, dh)
    } else {
        (cw, ch)
    };
    let mut dst = vec![0u32; dw * dh];
    for y in 0..dh {
        let sy = cy0 + (y * ch / dh).min(ch - 1);
        let srow = sy * sw;
        let drow = y * dw;
        for x in 0..dw {
            let sx = cx0 + (x * cw / dw).min(cw - 1);
            dst[drow + x] = src[srow + sx];
        }
    }
    (dst, dw, dh)
}

/// Probe duration (seconds) of an MP4 file rapidly via header only (zero frame decode).
pub fn probe_video_duration_secs(path: &Path) -> u64 {
    let Ok(f) = File::open(path) else {
        return 0;
    };
    let Ok(size) = f.metadata().map(|m| m.len()) else {
        return 0;
    };
    let reader = BufReader::new(f);
    let Ok(mp4) = mp4::Mp4Reader::read_header(reader, size) else {
        return 0;
    };
    mp4.duration().as_secs()
}

/// Decode the first keyframe of an MP4 H.264 video into a JPEG thumbnail plus metadata
/// `(jpeg_bytes, width, height, duration_secs)`.
pub fn extract_video_thumb(
    path: &Path,
    max_dim: u32,
    crop_square: bool,
) -> Result<(Vec<u8>, u32, u32, u64), String> {
    let f = File::open(path).map_err(|e| format!("打开视频失败：{e}"))?;
    let size = f
        .metadata()
        .map_err(|e| format!("读取视频元数据失败：{e}"))?
        .len();
    let mut mp4 = mp4::Mp4Reader::read_header(BufReader::new(f), size)
        .map_err(|e| format!("解析 MP4 头失败：{e}"))?;
    let duration_secs = mp4.duration().as_secs();

    let mut vid_id = None;
    let mut sps_pps = Vec::new();
    for (&tid, trk) in mp4.tracks() {
        if matches!(trk.track_type(), Ok(mp4::TrackType::Video)) {
            vid_id = Some(tid);
            sps_pps = build_sps_pps_annexb(trk);
            break;
        }
    }
    let tid = vid_id.ok_or_else(|| "MP4 中未找到 H.264 视频轨".to_string())?;
    let sample_cnt = mp4.sample_count(tid).unwrap_or(0);
    if sample_cnt == 0 {
        return Err("视频不含可解码帧".into());
    }

    let mut dec = openh264::decoder::Decoder::new().map_err(|e| format!("初始化 H.264 解码器失败：{e}"))?;
    if !sps_pps.is_empty() {
        let _ = dec.decode(&sps_pps);
    }

    let mut annexb = Vec::with_capacity(64 * 1024);
    let mut rgb = Vec::new();
    let probe_limit = sample_cnt.min(20);
    for sid in 1..=probe_limit {
        let Ok(Some(sample)) = mp4.read_sample(tid, sid) else {
            continue;
        };
        annexb.clear();
        if sample.is_sync && !sps_pps.is_empty() {
            annexb.extend_from_slice(&sps_pps);
        }
        avcc_to_annexb(&sample.bytes, &mut annexb);
        if annexb.is_empty() {
            continue;
        }
        if let Ok(Some(yuv)) = dec.decode(&annexb) {
            let (fw, fh) = yuv.dimensions();
            if fw == 0 || fh == 0 {
                continue;
            }
            rgb.resize(fw * fh * 3, 0);
            yuv.write_rgb8(&mut rgb);
            let xrgb = rgb8_to_xrgb(&rgb, fw, fh);
            let (scaled, dw, dh) = resize_xrgb(&xrgb, fw, fh, max_dim.clamp(120, 1080) as usize, crop_square);
            let jpg = aginx_img::encode_xrgb_jpeg(&scaled, dw as u32, dh as u32, dw, 82)
                .ok_or_else(|| "视频封面 JPEG 编码失败".to_string())?;
            return Ok((jpg, dw as u32, dh as u32, duration_secs));
        }
    }
    Err("未能从视频前 20 帧解出有效画面".into())
}

// ============================================================================
// Pure-Rust Streaming Audio Playback (`symphonia` -> `/bin/snd-play -`)
// ============================================================================

struct AudioShared {
    playing: bool,
    paused: bool,
    path: String,
    title: String,
    pos_ms: u64,
    dur_ms: u64,
}

/// Lightweight background audio player supporting standalone music (MP3/AAC/M4A/FLAC/WAV/OGG)
/// as well as the synchronized audio track of an `.mp4` video.
pub struct AudioPlayer {
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    muted_flag: Arc<AtomicBool>,
    shared: Arc<Mutex<AudioShared>>,
    handle: Option<JoinHandle<()>>,
}

impl AudioPlayer {
    pub fn start(path: &Path, title: &str, vol_pct: u8) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let paused_flag = Arc::new(AtomicBool::new(false));
        let muted_flag = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(AudioShared {
            playing: true,
            paused: false,
            path: path.to_string_lossy().to_string(),
            title: title.to_string(),
            pos_ms: 0,
            dur_ms: 0,
        }));

        let p_owned = path.to_path_buf();
        let stop_c = Arc::clone(&stop_flag);
        let pause_c = Arc::clone(&paused_flag);
        let mute_c = Arc::clone(&muted_flag);
        let shared_c = Arc::clone(&shared);

        let handle = std::thread::Builder::new()
            .name("baize-audio".into())
            .spawn(move || {
                run_audio_thread(&p_owned, vol_pct, &stop_c, &pause_c, &mute_c, &shared_c);
            })
            .ok();

        Self {
            stop_flag,
            paused_flag,
            muted_flag,
            shared,
            handle,
        }
    }

    pub fn set_paused(&self, p: bool) {
        self.paused_flag.store(p, Ordering::Relaxed);
        if let Ok(mut st) = self.shared.lock() {
            st.paused = p;
        }
    }

    pub fn set_muted(&self, m: bool) {
        self.muted_flag.store(m, Ordering::Relaxed);
    }

    pub fn is_muted(&self) -> bool {
        self.muted_flag.load(Ordering::Relaxed)
    }

    pub fn status_json(&self) -> serde_json::Value {
        if let Ok(st) = self.shared.lock() {
            serde_json::json!({
                "playing": st.playing,
                "paused": st.paused,
                "path": st.path,
                "title": st.title,
                "pos_ms": st.pos_ms,
                "dur_ms": st.dur_ms,
            })
        } else {
            serde_json::json!({ "playing": false })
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

/// Resolve playback volume (respects `/var/lib/aginx/voice/vol` when set; defaults to 56 to
/// stay safely below Pixel 5 CS35L41 amp overdrive distortion at vol >= 75).
fn resolve_media_vol(requested: u8) -> u8 {
    let min_v = hwd::from_path(&hwd::default_path())
        .ok()
        .map(|d| d.audio.volume_min as u8)
        .unwrap_or(20)
        .clamp(10, 40);
    if let Ok(raw) = std::fs::read_to_string("/var/lib/aginx/voice/vol") {
        if let Ok(v) = raw.trim().parse::<u8>() {
            return v.clamp(min_v, 72);
        }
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
        out: &mut Vec<u8>,
    ) -> usize {
        let ch = ch.max(1);
        let in_rate = in_rate.max(8_000);
        let in_frames = samples.len() / ch;
        if in_frames == 0 {
            return 0;
        }
        let target_gain = if muted { 0.0 } else { 1.0 };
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

/// Probe and stream decoded PCM to `/bin/snd-play <dev> - 48000 2 <vol>`.
fn run_audio_thread(
    path: &Path,
    vol_pct: u8,
    stop_flag: &AtomicBool,
    paused_flag: &AtomicBool,
    muted_flag: &AtomicBool,
    shared: &Mutex<AudioShared>,
) {
    let finish = || {
        if let Ok(mut st) = shared.lock() {
            st.playing = false;
        }
    };

    let Ok(file) = File::open(path) else {
        finish();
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
        finish();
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
        finish();
        return;
    };
    let track_id = track.id;
    if let (Some(n_frames), Some(tb)) = (track.codec_params.n_frames, track.codec_params.time_base) {
        let secs = tb.calc_time(n_frames);
        let dur_ms = secs.seconds * 1000 + (secs.frac * 1000.0) as u64;
        if let Ok(mut st) = shared.lock() {
            st.dur_ms = dur_ms;
        }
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
    let safe_vol = resolve_media_vol(vol_pct);

    // Spawn `/bin/snd-play` with EBUSY teardown retry (matches `aginx-voice` hardware receipt)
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
                    &safe_vol.to_string(),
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

    while !stop_flag.load(Ordering::Relaxed) {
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
                if let Some(ref mut stdin) = c.stdin {
                    if stdin.write_all(&silence_chunk).is_err() {
                        let _ = c.kill();
                        let _ = c.wait();
                        child = None;
                    }
                }
            } else {
                std::thread::sleep(Duration::from_millis(35));
            }
            continue;
        }
        if paused_since.take().is_some() {
            // Smooth 15ms fade-in back from pause
            adapter.gain = 0.0;
        }
        if has_snd_play && child.is_none() {
            child = spawn_snd();
            adapter.gain = 0.0;
        }

        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymphError::IoError(_)) | Err(SymphError::ResetRequired) => break,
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
        let out_frames = adapter.process_packet(
            sbuf.samples(),
            ch,
            in_rate,
            muted_flag.load(Ordering::Relaxed),
            &mut pcm_bytes,
        );
        if out_frames == 0 {
            continue;
        }

        if let Some(ref mut c) = child {
            let mut write_failed = false;
            if let Some(ref mut stdin) = c.stdin {
                if stdin.write_all(&pcm_bytes).is_err() {
                    write_failed = true;
                }
            }
            if write_failed {
                let _ = c.kill();
                let _ = c.wait();
                child = spawn_snd();
                if let Some(ref mut c2) = child {
                    if let Some(ref mut stdin) = c2.stdin {
                        if stdin.write_all(&pcm_bytes).is_err() {
                            let _ = c2.kill();
                            let _ = c2.wait();
                            child = None;
                            break;
                        }
                    }
                } else {
                    break;
                }
            }
        }
        out_frames_total += out_frames as u64;
        if let Ok(mut st) = shared.lock() {
            st.pos_ms = out_frames_total * 1000 / dst_rate as u64;
        }
    }

    if let Some(mut c) = child {
        drop(c.stdin.take());
        if stop_flag.load(Ordering::Relaxed) {
            let _ = c.kill();
        }
        let _ = c.wait();
    }
    finish();
}

// ============================================================================
// Global Background Music Controller (for `audio_play` / `audio_stop` RPCs)
// ============================================================================

static BG_AUDIO: Mutex<Option<AudioPlayer>> = Mutex::new(None);

pub fn bg_audio_play(path: &Path, title: &str) -> serde_json::Value {
    bg_audio_stop();
    let player = AudioPlayer::start(path, title, 48);
    let st = player.status_json();
    if let Ok(mut guard) = BG_AUDIO.lock() {
        *guard = Some(player);
    }
    st
}

pub fn bg_audio_pause(paused: bool) -> serde_json::Value {
    if let Ok(guard) = BG_AUDIO.lock() {
        if let Some(ref p) = *guard {
            p.set_paused(paused);
            return p.status_json();
        }
    }
    serde_json::json!({ "playing": false })
}

pub fn bg_audio_stop() {
    if let Ok(mut guard) = BG_AUDIO.lock() {
        if let Some(mut p) = guard.take() {
            p.stop();
        }
    }
}

pub fn bg_audio_status() -> serde_json::Value {
    if let Ok(guard) = BG_AUDIO.lock() {
        if let Some(ref p) = *guard {
            return p.status_json();
        }
    }
    serde_json::json!({ "playing": false })
}

// ============================================================================
// Fullscreen Native DRM Video Player (`Mode::VideoPlayer(VideoSession)`)
// ============================================================================

struct VideoFrameState {
    width: usize,
    height: usize,
    pixels: Vec<u32>,
    pos_ms: u64,
    dur_ms: u64,
    ended: bool,
    error: Option<String>,
    dirty: bool,
}

pub enum VideoTouchOutcome {
    Redraw,
    Close,
}

/// Interactive fullscreen MP4 H.264 + AAC player rendered directly onto `aginx-term`'s DRM surface.
pub struct VideoSession {
    pub path: PathBuf,
    pub title: String,
    pub return_app: Option<(String, String)>,
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    restart_seq: Arc<AtomicU64>,
    state: Arc<Mutex<VideoFrameState>>,
    audio: Option<AudioPlayer>,
    handle: Option<JoinHandle<()>>,
    hud_visible: bool,
    capsule: CapsuleGeom,
    play_rect: Rect,
    mute_rect: Rect,
}

impl VideoSession {
    pub fn open(
        path: PathBuf,
        title: String,
        return_app: Option<(String, String)>,
    ) -> Result<Self, String> {
        bg_audio_stop();
        if !path.is_file() {
            return Err(format!("视频不存在：{}", path.display()));
        }
        let dur_ms = probe_video_duration_secs(&path) * 1000;
        let stop_flag = Arc::new(AtomicBool::new(false));
        let paused_flag = Arc::new(AtomicBool::new(false));
        let restart_seq = Arc::new(AtomicU64::new(0));
        let state = Arc::new(Mutex::new(VideoFrameState {
            width: 0,
            height: 0,
            pixels: Vec::new(),
            pos_ms: 0,
            dur_ms,
            ended: false,
            error: None,
            dirty: true,
        }));

        let p_c = path.clone();
        let stop_c = Arc::clone(&stop_flag);
        let pause_c = Arc::clone(&paused_flag);
        let restart_c = Arc::clone(&restart_seq);
        let st_c = Arc::clone(&state);

        let handle = std::thread::Builder::new()
            .name("baize-video".into())
            .spawn(move || {
                run_video_decode_thread(&p_c, &stop_c, &pause_c, &restart_c, &st_c);
            })
            .map_err(|e| format!("启动视频解码线程失败：{e}"))?;

        let audio = Some(AudioPlayer::start(&path, &title, 48));

        Ok(Self {
            path,
            title,
            return_app,
            stop_flag,
            paused_flag,
            restart_seq,
            state,
            audio,
            handle: Some(handle),
            hud_visible: true,
            capsule: CapsuleGeom::default(),
            play_rect: Rect::default(),
            mute_rect: Rect::default(),
        })
    }

    pub fn take_dirty(&self) -> bool {
        if let Ok(mut st) = self.state.lock() {
            let d = st.dirty;
            st.dirty = false;
            d
        } else {
            false
        }
    }

    pub fn toggle_pause(&mut self) {
        let ended = self.state.lock().map(|s| s.ended).unwrap_or(false);
        if ended {
            self.restart();
            return;
        }
        let next = !self.paused_flag.load(Ordering::Relaxed);
        self.paused_flag.store(next, Ordering::Relaxed);
        if let Some(ref a) = self.audio {
            a.set_paused(next);
        }
        if let Ok(mut st) = self.state.lock() {
            st.dirty = true;
        }
    }

    pub fn restart(&mut self) {
        self.paused_flag.store(false, Ordering::Relaxed);
        if let Some(mut old) = self.audio.take() {
            old.stop();
        }
        self.audio = Some(AudioPlayer::start(&self.path, &self.title, 48));
        self.restart_seq.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut st) = self.state.lock() {
            st.ended = false;
            st.pos_ms = 0;
            st.dirty = true;
        }
    }

    pub fn handle_tap(&mut self, x: usize, y: usize) -> VideoTouchOutcome {
        if self.capsule.hit_close(x, y) {
            return VideoTouchOutcome::Close;
        }
        if self.capsule.hit_menu(x, y) {
            self.hud_visible = !self.hud_visible;
            return VideoTouchOutcome::Redraw;
        }
        if self.hud_visible && self.play_rect.contains(x, y) {
            self.toggle_pause();
            return VideoTouchOutcome::Redraw;
        }
        if self.hud_visible && self.mute_rect.contains(x, y) {
            if let Some(ref a) = self.audio {
                a.set_muted(!a.is_muted());
            }
            return VideoTouchOutcome::Redraw;
        }
        self.toggle_pause();
        self.hud_visible = true;
        VideoTouchOutcome::Redraw
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        pix: &mut [u32],
        pitch: usize,
        w: usize,
        h: usize,
        font: &[[u8; 8]; 128],
    ) {
        // Pure OLED black backdrop
        fill_rect(pix, pitch, w, h, 0, 0, w as i32, h as i32, 0x0000_0000);
        let sf = (w as f32 / 1080.0).clamp(0.62, 1.25);

        let (pos_ms, dur_ms, ended, err_msg) = if let Ok(st) = self.state.lock() {
            if st.width > 0 && st.height > 0 && st.pixels.len() >= st.width * st.height {
                // Aspect-fit video frame onto `(w, h)` with crisp nearest/bilinear blit
                let scale = (w as f32 / st.width as f32).min(h as f32 / st.height as f32);
                let dw = ((st.width as f32 * scale).round() as usize).clamp(1, w);
                let dh = ((st.height as f32 * scale).round() as usize).clamp(1, h);
                let ox = (w.saturating_sub(dw)) / 2;
                let oy = (h.saturating_sub(dh)) / 2;
                for dy in 0..dh {
                    let sy = (dy * st.height / dh).min(st.height - 1);
                    let srow = sy * st.width;
                    let drow = (oy + dy) * pitch + ox;
                    for dx in 0..dw {
                        let sx = (dx * st.width / dw).min(st.width - 1);
                        if drow + dx < pix.len() {
                            pix[drow + dx] = st.pixels[srow + sx];
                        }
                    }
                }
            }
            (st.pos_ms, st.dur_ms, st.ended, st.error.clone())
        } else {
            (0, 0, false, None)
        };

        if let Some(err) = err_msg {
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                w as i32 / 2,
                h as i32 / 2,
                &err,
                28.0 * sf,
                0,
                true,
                0x00FF_6B6B,
            );
        }

        // Top-right WeChat Mini-Program Capsule (`• ● • | ◉`) — always accessible!
        let bar_h = crate::diting_host::top_bar_height(h);
        self.capsule = draw_mini_capsule(pix, pitch, w, h, bar_h, sf, true);

        if self.hud_visible {
            // Subtle bottom frosted transport dock
            let dock_w = w.saturating_sub((64.0 * sf) as usize);
            let dock_h = (156.0 * sf).round() as usize;
            let dock_r = Rect {
                x: (32.0 * sf) as usize,
                y: h.saturating_sub(dock_h + (48.0 * sf) as usize),
                w: dock_w,
                h: dock_h,
            };
            fill_glass_rect(
                pix,
                pitch,
                w,
                h,
                dock_r,
                (34.0 * sf) as usize,
                0x0016_181D,
                0x0011_1318,
                0x003A_3D46,
                0x002B_2E36,
                225,
                None,
            );

            // Title + elapsed/duration on top row of dock
            let pad = (28.0 * sf) as usize;
            let time_s = format!("{} / {}", fmt_mmss(pos_ms), fmt_mmss(dur_ms));
            let tw = ui_measure(&time_s, 23.0 * sf, 0) as usize;
            ui_text(
                pix,
                pitch,
                w,
                h,
                font,
                (dock_r.x + pad) as i32,
                (dock_r.y + (22.0 * sf) as usize) as i32,
                &self.title,
                25.0 * sf,
                0,
                true,
                0x00F5_F7FA,
            );
            ui_text(
                pix,
                pitch,
                w,
                h,
                font,
                (dock_r.x + dock_r.w).saturating_sub(pad + tw) as i32,
                (dock_r.y + (24.0 * sf) as usize) as i32,
                &time_s,
                23.0 * sf,
                0,
                false,
                0x00AE_AEB2,
            );

            // Progress bar track
            let bar_y = dock_r.y + (66.0 * sf) as usize;
            let bar_w = dock_r.w.saturating_sub(pad * 2);
            let bar_rect = Rect {
                x: dock_r.x + pad,
                y: bar_y,
                w: bar_w,
                h: (10.0 * sf).round().max(6.0) as usize,
            };
            fill_glass_rect(
                pix,
                pitch,
                w,
                h,
                bar_rect,
                bar_rect.h / 2,
                0x003A_3D46,
                0x003A_3D46,
                0x003A_3D46,
                0x003A_3D46,
                255,
                None,
            );
            let ratio = if dur_ms > 0 {
                (pos_ms as f32 / dur_ms as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let fill_w = ((bar_w as f32) * ratio).round() as usize;
            if fill_w > 4 {
                let fill_r = Rect {
                    x: bar_rect.x,
                    y: bar_rect.y,
                    w: fill_w,
                    h: bar_rect.h,
                };
                fill_glass_rect(
                    pix,
                    pitch,
                    w,
                    h,
                    fill_r,
                    bar_rect.h / 2,
                    0x0038_BDF8,
                    0x0034_D399,
                    0x0038_BDF8,
                    0x0034_D399,
                    255,
                    None,
                );
            }
            fill_circle_aa(
                pix,
                pitch,
                w,
                h,
                (bar_rect.x + fill_w) as f32,
                (bar_rect.y + bar_rect.h / 2) as f32,
                8.0 * sf,
                0x00FF_FFFF,
                255,
            );

            // Play/Pause button + Mute toggle
            let btn_y = dock_r.y + (92.0 * sf) as usize;
            let btn_h = (50.0 * sf) as usize;
            let play_w = (188.0 * sf) as usize;
            self.play_rect = Rect {
                x: dock_r.x + pad,
                y: btn_y,
                w: play_w,
                h: btn_h,
            };
            let paused = self.paused_flag.load(Ordering::Relaxed);
            let play_lbl = if ended {
                "重播"
            } else if paused {
                "继续播放"
            } else {
                "暂停"
            };
            fill_glass_rect(
                pix,
                pitch,
                w,
                h,
                self.play_rect,
                btn_h / 2,
                0x0007_C160,
                0x0006_AD56,
                0x0007_C160,
                0x0006_AD56,
                255,
                None,
            );
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                (self.play_rect.x + self.play_rect.w / 2) as i32,
                (self.play_rect.y as f32 + (btn_h as f32 - 24.0 * sf) * 0.42) as i32,
                play_lbl,
                24.0 * sf,
                0,
                true,
                0x00FF_FFFF,
            );

            let mute_w = (156.0 * sf) as usize;
            self.mute_rect = Rect {
                x: (dock_r.x + dock_r.w).saturating_sub(pad + mute_w),
                y: btn_y,
                w: mute_w,
                h: btn_h,
            };
            let muted = self.audio.as_ref().map(|a| a.is_muted()).unwrap_or(false);
            fill_glass_rect(
                pix,
                pitch,
                w,
                h,
                self.mute_rect,
                btn_h / 2,
                0x002C_2F38,
                0x0025_2830,
                0x0045_4954,
                0x0045_4954,
                255,
                None,
            );
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                (self.mute_rect.x + self.mute_rect.w / 2) as i32,
                (self.mute_rect.y as f32 + (btn_h as f32 - 24.0 * sf) * 0.42) as i32,
                if muted { "已静音" } else { "声音开" },
                24.0 * sf,
                0,
                true,
                0x00F5_F7FA,
            );
        }
    }

    pub fn close(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(mut a) = self.audio.take() {
            a.stop();
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for VideoSession {
    fn drop(&mut self) {
        self.close();
    }
}

fn fmt_mmss(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

fn run_video_decode_thread(
    path: &Path,
    stop_flag: &AtomicBool,
    paused_flag: &AtomicBool,
    restart_seq: &AtomicU64,
    state: &Mutex<VideoFrameState>,
) {
    let mut cur_seq = restart_seq.load(Ordering::Relaxed);
    while !stop_flag.load(Ordering::Relaxed) {
        let f = match File::open(path) {
            Ok(f) => f,
            Err(e) => {
                if let Ok(mut st) = state.lock() {
                    st.error = Some(format!("打开视频失败：{e}"));
                    st.dirty = true;
                }
                return;
            }
        };
        let size = f.metadata().map(|m| m.len()).unwrap_or(0);
        let mut mp4 = match mp4::Mp4Reader::read_header(BufReader::new(f), size) {
            Ok(m) => m,
            Err(e) => {
                if let Ok(mut st) = state.lock() {
                    st.error = Some(format!("不支持的视频格式：{e}"));
                    st.dirty = true;
                }
                return;
            }
        };
        let dur_ms = mp4.duration().as_millis() as u64;
        let mut vid_id = None;
        let mut timescale = 30_000u64;
        let mut sps_pps = Vec::new();
        for (&tid, trk) in mp4.tracks() {
            if matches!(trk.track_type(), Ok(mp4::TrackType::Video)) {
                vid_id = Some(tid);
                timescale = trk.timescale().max(1) as u64;
                sps_pps = build_sps_pps_annexb(trk);
                break;
            }
        }
        let Some(tid) = vid_id else {
            if let Ok(mut st) = state.lock() {
                st.error = Some("视频中未找到 H.264 画面轨".into());
                st.dirty = true;
            }
            return;
        };
        let sample_cnt = mp4.sample_count(tid).unwrap_or(0);
        let Ok(mut dec) = openh264::decoder::Decoder::new() else {
            if let Ok(mut st) = state.lock() {
                st.error = Some("H.264 解码器初始化失败".into());
                st.dirty = true;
            }
            return;
        };
        if !sps_pps.is_empty() {
            let _ = dec.decode(&sps_pps);
        }

        if let Ok(mut st) = state.lock() {
            st.dur_ms = dur_ms;
            st.ended = false;
            st.error = None;
        }

        let mut annexb = Vec::with_capacity(96 * 1024);
        let mut rgb = Vec::new();
        let mut play_origin = Instant::now();
        let mut paused_total = Duration::ZERO;

        for sid in 1..=sample_cnt {
            if stop_flag.load(Ordering::Relaxed) {
                return;
            }
            if restart_seq.load(Ordering::Relaxed) != cur_seq {
                break;
            }
            if paused_flag.load(Ordering::Relaxed) {
                let p_start = Instant::now();
                while paused_flag.load(Ordering::Relaxed)
                    && !stop_flag.load(Ordering::Relaxed)
                    && restart_seq.load(Ordering::Relaxed) == cur_seq
                {
                    std::thread::sleep(Duration::from_millis(25));
                }
                paused_total += p_start.elapsed();
                if stop_flag.load(Ordering::Relaxed)
                    || restart_seq.load(Ordering::Relaxed) != cur_seq
                {
                    break;
                }
            }

            let Ok(Some(sample)) = mp4.read_sample(tid, sid) else {
                continue;
            };
            let pts_ms = sample.start_time.saturating_mul(1000) / timescale;

            // Pace against wall clock (skip frame rendering only if lagging way behind)
            let target = Duration::from_millis(pts_ms);
            let elapsed = play_origin.elapsed().saturating_sub(paused_total);
            if target > elapsed {
                let mut wait = target - elapsed;
                while !wait.is_zero()
                    && !stop_flag.load(Ordering::Relaxed)
                    && !paused_flag.load(Ordering::Relaxed)
                    && restart_seq.load(Ordering::Relaxed) == cur_seq
                {
                    let step = wait.min(Duration::from_millis(12));
                    std::thread::sleep(step);
                    wait = wait.saturating_sub(step);
                }
            } else if sid == 1 {
                play_origin = Instant::now();
            }

            annexb.clear();
            if sample.is_sync && !sps_pps.is_empty() {
                annexb.extend_from_slice(&sps_pps);
            }
            avcc_to_annexb(&sample.bytes, &mut annexb);
            if annexb.is_empty() {
                continue;
            }
            if let Ok(Some(yuv)) = dec.decode(&annexb) {
                let (fw, fh) = yuv.dimensions();
                if fw > 0 && fh > 0 {
                    rgb.resize(fw * fh * 3, 0);
                    yuv.write_rgb8(&mut rgb);
                    let xrgb = rgb8_to_xrgb(&rgb, fw, fh);
                    if let Ok(mut st) = state.lock() {
                        st.width = fw;
                        st.height = fh;
                        st.pixels = xrgb;
                        st.pos_ms = pts_ms;
                        st.dirty = true;
                    }
                }
            }
        }

        if stop_flag.load(Ordering::Relaxed) {
            return;
        }
        let next_seq = restart_seq.load(Ordering::Relaxed);
        if next_seq != cur_seq {
            cur_seq = next_seq;
            continue;
        }

        if let Ok(mut st) = state.lock() {
            st.ended = true;
            st.pos_ms = st.dur_ms;
            st.dirty = true;
        }
        while !stop_flag.load(Ordering::Relaxed) && restart_seq.load(Ordering::Relaxed) == cur_seq {
            std::thread::sleep(Duration::from_millis(40));
        }
        cur_seq = restart_seq.load(Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_and_audio_extensions_and_corrupt_rejection() {
        assert!(is_video_filename("clip.mp4"));
        assert!(is_video_filename("CLIP.MOV"));
        assert!(!is_video_filename("photo.jpg"));
        assert!(is_audio_filename("song.mp3"));
        assert!(is_audio_filename("voice.m4a"));
        assert!(!is_audio_filename("notes.md"));

        // Negative: corrupt file MUST return clean Err without panicking
        let bad = std::env::temp_dir().join(format!("baize-bad-vid-{}.mp4", std::process::id()));
        std::fs::write(&bad, b"not-a-valid-mp4-stream").unwrap();
        assert!(extract_video_thumb(&bad, 360, true).is_err());
        assert_eq!(probe_video_duration_secs(&bad), 0);
        let _ = std::fs::remove_file(&bad);
    }

    #[test]
    fn avcc_to_annexb_converts_length_prefixed_nals() {
        let mut out = Vec::new();
        let sample = [0, 0, 0, 3, 0x65, 0x88, 0x84, 0, 0, 0, 2, 0x41, 0x9A];
        avcc_to_annexb(&sample, &mut out);
        assert_eq!(out, vec![0, 0, 0, 1, 0x65, 0x88, 0x84, 0, 0, 0, 1, 0x41, 0x9A]);
    }

    #[test]
    fn real_mp4_decode_when_fixture_provided() {
        let Ok(p) = std::env::var("BAIZE_TEST_MP4") else {
            return;
        };
        let path = Path::new(&p);
        assert!(probe_video_duration_secs(path) >= 5);
        let (jpg, w, h, dur) = extract_video_thumb(path, 360, true).expect("H.264 thumb decode");
        assert!(jpg.len() > 2000 && jpg.starts_with(&[0xFF, 0xD8]), "valid JPEG");
        assert_eq!(w, 360);
        assert_eq!(h, 360);
        assert!(dur >= 5);

        // Probe & decode audio track with symphonia and print exact diagnostics
        let file = File::open(path).unwrap();
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        hint.with_extension("mp4");
        let probed = symphonia::default::get_probe()
            .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
            .expect("symphonia probe");
        for t in probed.format.tracks() {
            eprintln!(
                "TRACK id={} codec={:?} sr={:?} ch={:?} frames={:?}",
                t.id, t.codec_params.codec, t.codec_params.sample_rate, t.codec_params.channels, t.codec_params.n_frames
            );
        }
        let mut format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_NULL)
            .cloned()
            .expect("audio track");
        let tid = track.id;
        let mut dec = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())
            .expect("audio decoder");
        let mut pkts = 0usize;
        let mut errs = 0usize;
        let mut total_samps = 0usize;
        let mut max_abs = 0i32;
        let mut sum_sq = 0.0f64;
        let mut raw_out: Vec<u8> = Vec::new();
        while let Ok(pkt) = format.next_packet() {
            if pkt.track_id() != tid {
                continue;
            }
            match dec.decode(&pkt) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    if pkts == 0 {
                        eprintln!(
                            "FIRST DECODED: rate={} ch={} cap={} frames={}",
                            spec.rate,
                            spec.channels.count(),
                            decoded.capacity(),
                            decoded.frames()
                        );
                    }
                    let mut sbuf = SampleBuffer::<i16>::new(decoded.capacity() as u64, spec);
                    sbuf.copy_interleaved_ref(decoded);
                    for &s in sbuf.samples() {
                        max_abs = max_abs.max((s as i32).abs());
                        sum_sq += (s as f64) * (s as f64);
                        raw_out.extend_from_slice(&s.to_le_bytes());
                    }
                    total_samps += sbuf.samples().len();
                    pkts += 1;
                }
                Err(e) => {
                    if errs < 5 {
                        eprintln!("DECODE ERR #{errs}: {e}");
                    }
                    errs += 1;
                }
            }
        }
        let rms = if total_samps > 0 { (sum_sq / total_samps as f64).sqrt() } else { 0.0 };
        eprintln!(
            "SYMPHONIA DONE: pkts={pkts} errs={errs} total_samps={total_samps} ({:.2}s @48k st) max_abs={max_abs} rms={rms:.1}",
            total_samps as f64 / (48000.0 * 2.0)
        );
        if let Ok(out_p) = std::env::var("BAIZE_TEST_OUT_PCM") {
            std::fs::write(out_p, &raw_out).unwrap();
        }
        assert!(pkts > 100, "decoded AAC packets");
    }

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
            let n = ad.process_packet(&mono, 1, 24_000, false, &mut buf);
            assert!(n >= 1023 && n <= 1025, "expected ~1024 frames, got {n}");
            for frame in buf.chunks_exact(4) {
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
            emitted_total += ad2.process_packet(&st, 2, 44_100, false, &mut buf);
        }
        let expected = (10_240.0 * 48_000.0 / 44_100.0) as usize;
        assert!(
            emitted_total.abs_diff(expected) <= 4,
            "44.1k->48k frame count drift: got {emitted_total}, expected ~{expected}"
        );

        // Negative: muting smoothly ramps output all the way to digital zero
        let loud = vec![20_000i16; 2048 * 2];
        ad2.process_packet(&loud, 2, 48_000, true, &mut buf);
        let tail_max = buf[buf.len() - 400..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]).abs())
            .max()
            .unwrap_or(1);
        assert_eq!(tail_max, 0, "muted tail must settle to exact silence");

        // Positive 3: `mono_mix = true` sums hard-panned L+R stereo evenly onto both slots (for single-speaker devices)
        let mut ad3 = PcmStreamAdapter::new(48_000, 2, true);
        ad3.gain = 1.0;
        let hard_left = [20_000i16, 0, 20_000, 0];
        ad3.process_packet(&hard_left, 2, 48_000, false, &mut buf);
        let l0 = i16::from_le_bytes([buf[0], buf[1]]);
        let r0 = i16::from_le_bytes([buf[2], buf[3]]);
        assert_eq!(l0, 10_000);
        assert_eq!(r0, 10_000);
    }
}
