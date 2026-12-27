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
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use openh264::formats::YUVSource;

pub use crate::media_audio::{
    bg_audio_pause, bg_audio_play, bg_audio_status, bg_audio_stop, AudioPlayer,
};

use crate::chrome::{draw_mini_capsule, CapsuleGeom};
use crate::gfx::{
    fill_circle_aa, fill_glass_rect, fill_rect, ui_measure, ui_text, ui_text_centered, Rect,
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
    if let Ok(sps) = track.sequence_parameter_set()
        && !sps.is_empty() {
            hdr.extend_from_slice(&[0, 0, 0, 1]);
            hdr.extend_from_slice(sps);
        }
    if let Ok(pps) = track.picture_parameter_set()
        && !pps.is_empty() {
            hdr.extend_from_slice(&[0, 0, 0, 1]);
            hdr.extend_from_slice(pps);
        }
    hdr
}

/// Convert interleaved RGB8 bytes into XRGB8888 `Vec<u32>`.
fn rgb8_to_xrgb(rgb: &[u8], w: usize, h: usize) -> Vec<u32> {
    let mut out = vec![0u32; w * h];
    for (dst, &[r, g, b]) in out.iter_mut().zip(rgb.as_chunks::<3>().0) {
        *dst = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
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
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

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

}
