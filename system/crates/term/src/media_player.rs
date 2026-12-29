//! Native Pure-Rust Media Engine for `aginx-term`:
//! - **Audio playback (`AudioPlayer`)**: MP3 / AAC / M4A / FLAC / WAV / OGG decoded via
//!   `symphonia`, linearly resampled to device PCM rate (48kHz stereo S16_LE), streamed
//!   directly into `/bin/snd-play <playback_pcm> - 48000 2 <vol>` stdin (zero temp files).
//! - **Video playback (`VideoSession`)**: MP4 container demux via `mp4`, H.264 decode via
//!   `openh264` (0.9 with AArch64 NEON assembly and `Flush::NoFlush` for B-frame DPB integrity),
//!   fused AArch64 NEON YUV420p -> aspect-fit XRGB8888 conversion into triple-buffered RAM
//!   frames, `WakePipe`-driven instant DRM direct blit with RAM-composited auto-hiding HUD,
//!   and synchronized MP4 AAC audio playback.
//! - **Video cover thumbnail (`extract_video_thumb`)**: decodes first H.264 keyframe of any
//!   `.mp4`/`.m4v`/`.mov` file and encodes a crisp JPEG via `aginx_img` for `相册`.

use std::fs::File;
use std::io::BufReader;
use std::os::unix::io::RawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use openh264::decoder::{Decoder, DecoderConfig, Flush};
use openh264::formats::YUVSource;
use openh264::OpenH264API;

pub use crate::media_audio::{
    bg_audio_pause, bg_audio_play, bg_audio_status, bg_audio_stop, AudioPlayer,
};

use crate::chrome::{draw_mini_capsule, CapsuleGeom};
use crate::diting_ipc::WakePipe;
use crate::gfx::{
    fill_circle_aa, fill_glass_rect, fill_rect, ui_measure, ui_text, ui_text_centered, Rect,
};

const HUD_AUTOHIDE_SECS: u64 = 3;
const LATE_DROP_THRESHOLD_MS: u64 = 45;
const MAX_CONSEC_DROPS: u32 = 3;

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

/// Pin the current video decode thread onto D14 `hwd.affinity.big_cores` when configured so
/// H.264 decoding does not bounce onto power-saving little cores.
#[cfg(target_os = "linux")]
fn pin_video_decode_affinity() {
    let Ok(dev) = hwd::from_path(&hwd::default_path()) else {
        return;
    };
    if dev.affinity.big_cores.is_empty() {
        return;
    }
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        for &c in &dev.affinity.big_cores {
            libc::CPU_SET(c as usize, &mut set);
        }
        libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &set);
    }
}

#[cfg(not(target_os = "linux"))]
fn pin_video_decode_affinity() {}

/// Create an OpenH264 decoder configured with `Flush::NoFlush` so High/Main profile streams
/// with B-frames preserve DPB reference order without prematurely flushing out-of-order frames.
fn new_h264_decoder() -> Result<Decoder, openh264::Error> {
    let cfg = DecoderConfig::new().flush_after_decode(Flush::NoFlush);
    Decoder::with_api_config(OpenH264API::from_source(), cfg)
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
        && !sps.is_empty()
    {
        hdr.extend_from_slice(&[0, 0, 0, 1]);
        hdr.extend_from_slice(sps);
    }
    if let Ok(pps) = track.picture_parameter_set()
        && !pps.is_empty()
    {
        hdr.extend_from_slice(&[0, 0, 0, 1]);
        hdr.extend_from_slice(pps);
    }
    hdr
}

/// Small reorder queue matching OpenH264's DPB display order: push each sample's presentation
/// timestamp (`DTS + rendering_offset`) when fed to the decoder, pop the smallest PTS whenever
/// the decoder emits a display-ordered frame.
struct PendingPts {
    buf: Vec<u64>,
}

impl PendingPts {
    fn new() -> Self {
        Self {
            buf: Vec::with_capacity(8),
        }
    }

    fn clear(&mut self) {
        self.buf.clear();
    }

    fn push(&mut self, pts_ms: u64) {
        if self.buf.len() >= 16 {
            let _ = self.pop_min();
        }
        self.buf.push(pts_ms);
    }

    fn pop_min(&mut self) -> Option<u64> {
        let (idx, &val) = self.buf.iter().enumerate().min_by_key(|&(_, &v)| v)?;
        self.buf.swap_remove(idx);
        Some(val)
    }
}

/// Compute aspect-fit destination `(dw, dh, ox, oy)` for a source `(fw, fh)` inside `(w, h)`.
fn aspect_fit(fw: usize, fh: usize, w: usize, h: usize) -> (usize, usize, usize, usize) {
    if fw == 0 || fh == 0 || w == 0 || h == 0 {
        return (0, 0, 0, 0);
    }
    let scale = (w as f32 / fw as f32).min(h as f32 / fh as f32);
    let dw = ((fw as f32 * scale).round() as usize).clamp(1, w);
    let dh = ((fh as f32 * scale).round() as usize).clamp(1, h);
    let ox = w.saturating_sub(dw) / 2;
    let oy = h.saturating_sub(dh) / 2;
    (dw, dh, ox, oy)
}

/// Fixed-point integer YUV420p -> XRGB8888 (TV-range BT.601 / BT.709, scale 64).
/// Exact bit-for-bit reference for the AArch64 NEON kernel below.
#[inline]
fn yuv420_row_to_xrgb_scalar(
    y_row: &[u8],
    u_row: &[u8],
    v_row: &[u8],
    fw: usize,
    bt709: bool,
    dst: &mut [u32],
) {
    let (rv, gu, gv, bu): (i16, i16, i16, i16) = if bt709 {
        (115, -14, -34, 135)
    } else {
        (102, -25, -52, 129)
    };
    for x in 0..fw {
        let c = y_row[x].saturating_sub(16) as i16;
        let d = u_row[x >> 1] as i16 - 128;
        let e = v_row[x >> 1] as i16 - 128;
        let y74 = c * 74 + 32;
        let r16 = y74.saturating_add(rv * e);
        let g16 = y74.saturating_add(gu * d + gv * e);
        let b16 = y74.saturating_add(bu * d);
        let r = (r16.max(0) >> 6).min(255) as u32;
        let g = (g16.max(0) >> 6).min(255) as u32;
        let b = (b16.max(0) >> 6).min(255) as u32;
        dst[x] = (r << 16) | (g << 8) | b;
    }
}

/// AArch64 NEON 16-pixel YUV420p -> XRGB8888 row converter (bit-for-bit identical to
/// `yuv420_row_to_xrgb_scalar`). Processes 16 pixels per iteration and writes 64 bytes of
/// little-endian `[B, G, R, 0]` XRGB8888 in a single `vst4q_u8` store.
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
#[inline]
fn yuv420_row_to_xrgb_neon(
    y_row: &[u8],
    u_row: &[u8],
    v_row: &[u8],
    fw: usize,
    bt709: bool,
    dst: &mut [u32],
) {
    use std::arch::aarch64::*;

    let chunks = fw / 16;
    let main_w = chunks * 16;
    if main_w > 0 {
        debug_assert!(y_row.len() >= main_w);
        debug_assert!(u_row.len() >= main_w / 2);
        debug_assert!(v_row.len() >= main_w / 2);
        debug_assert!(dst.len() >= main_w);

        let (rv_c, gu_c, gv_c, bu_c): (i16, i16, i16, i16) = if bt709 {
            (115, -14, -34, 135)
        } else {
            (102, -25, -52, 129)
        };
        unsafe {
            let v16 = vdup_n_u8(16);
            let v128 = vdupq_n_s16(128);
            let v32 = vdupq_n_s16(32);
            let v_zero = vdupq_n_u8(0);
            let v_rv = vdupq_n_s16(rv_c);
            let v_gu = vdupq_n_s16(gu_c);
            let v_gv = vdupq_n_s16(gv_c);
            let v_bu = vdupq_n_s16(bu_c);

            let y_ptr = y_row.as_ptr();
            let u_ptr = u_row.as_ptr();
            let v_ptr = v_row.as_ptr();
            let d_ptr = dst.as_mut_ptr();

            let mut x = 0usize;
            while x < main_w {
                let y16 = vld1q_u8(y_ptr.add(x));
                let u8h = vld1_u8(u_ptr.add(x >> 1));
                let v8h = vld1_u8(v_ptr.add(x >> 1));
                let u_dup = vzip_u8(u8h, u8h);
                let v_dup = vzip_u8(v8h, v8h);

                // Low 8 pixels
                let c_lo = vreinterpretq_s16_u16(vmovl_u8(vqsub_u8(vget_low_u8(y16), v16)));
                let d_lo = vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(u_dup.0)), v128);
                let e_lo = vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(v_dup.0)), v128);
                let y74_lo = vaddq_s16(vmulq_n_s16(c_lo, 74), v32);
                let r_lo = vqshrun_n_s16::<6>(vqaddq_s16(y74_lo, vmulq_s16(e_lo, v_rv)));
                let guv_lo = vaddq_s16(vmulq_s16(d_lo, v_gu), vmulq_s16(e_lo, v_gv));
                let g_lo = vqshrun_n_s16::<6>(vqaddq_s16(y74_lo, guv_lo));
                let b_lo = vqshrun_n_s16::<6>(vqaddq_s16(y74_lo, vmulq_s16(d_lo, v_bu)));

                // High 8 pixels
                let c_hi = vreinterpretq_s16_u16(vmovl_u8(vqsub_u8(vget_high_u8(y16), v16)));
                let d_hi = vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(u_dup.1)), v128);
                let e_hi = vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(v_dup.1)), v128);
                let y74_hi = vaddq_s16(vmulq_n_s16(c_hi, 74), v32);
                let r_hi = vqshrun_n_s16::<6>(vqaddq_s16(y74_hi, vmulq_s16(e_hi, v_rv)));
                let guv_hi = vaddq_s16(vmulq_s16(d_hi, v_gu), vmulq_s16(e_hi, v_gv));
                let g_hi = vqshrun_n_s16::<6>(vqaddq_s16(y74_hi, guv_hi));
                let b_hi = vqshrun_n_s16::<6>(vqaddq_s16(y74_hi, vmulq_s16(d_hi, v_bu)));

                let rgba = uint8x16x4_t(
                    vcombine_u8(b_lo, b_hi),
                    vcombine_u8(g_lo, g_hi),
                    vcombine_u8(r_lo, r_hi),
                    v_zero,
                );
                vst4q_u8(d_ptr.add(x) as *mut u8, rgba);
                x += 16;
            }
        }
    }
    if main_w < fw {
        let uv_off = main_w >> 1;
        yuv420_row_to_xrgb_scalar(
            &y_row[main_w..],
            &u_row[uv_off..],
            &v_row[uv_off..],
            fw - main_w,
            bt709,
            &mut dst[main_w..],
        );
    }
}

#[inline]
fn yuv420_row_to_xrgb(
    y_row: &[u8],
    u_row: &[u8],
    v_row: &[u8],
    fw: usize,
    bt709: bool,
    dst: &mut [u32],
) {
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    {
        yuv420_row_to_xrgb_neon(y_row, u_row, v_row, fw, bt709, dst);
    }
    #[cfg(not(all(target_arch = "aarch64", target_endian = "little")))]
    {
        yuv420_row_to_xrgb_scalar(y_row, u_row, v_row, fw, bt709, dst);
    }
}

/// Reusable LUT + L1-resident scratch row for fused YUV420p -> scaled XRGB8888 conversion.
struct YuvScaler {
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
    sx_lut: Vec<usize>,
    sy_lut: Vec<usize>,
    row_buf: Vec<u32>,
}

impl YuvScaler {
    fn new() -> Self {
        Self {
            src_w: 0,
            src_h: 0,
            dst_w: 0,
            dst_h: 0,
            sx_lut: Vec::new(),
            sy_lut: Vec::new(),
            row_buf: Vec::new(),
        }
    }

    fn prepare(&mut self, sw: usize, sh: usize, dw: usize, dh: usize) {
        if self.src_w == sw && self.src_h == sh && self.dst_w == dw && self.dst_h == dh {
            return;
        }
        self.src_w = sw;
        self.src_h = sh;
        self.dst_w = dw;
        self.dst_h = dh;
        self.sx_lut.resize(dw, 0);
        for (dx, slot) in self.sx_lut.iter_mut().enumerate() {
            *slot = (dx * sw / dw.max(1)).min(sw.saturating_sub(1));
        }
        self.sy_lut.resize(dh, 0);
        for (dy, slot) in self.sy_lut.iter_mut().enumerate() {
            *slot = (dy * sh / dh.max(1)).min(sh.saturating_sub(1));
        }
        self.row_buf.resize(sw, 0);
    }

    /// Convert a `YUVSource` directly into a pre-sized `dw * dh` XRGB8888 buffer:
    /// - Converts ONLY the unique source rows referenced by `sy_lut` (skips unused rows on
    ///   full-HD downscale and copies duplicate rows verbatim on 720p->full-HD upscale).
    /// - Keeps the single converted source row hot in L1 cache (~3–7 KB), running 16-pixel
    ///   AArch64 NEON YUV->XRGB and fast horizontal scaling with zero intermediate RGB8 buffer
    ///   and zero per-frame allocations.
    fn convert_into(&mut self, yuv: &impl YUVSource, dw: usize, dh: usize, dst: &mut Vec<u32>) {
        let (fw, fh) = yuv.dimensions();
        if fw == 0 || fh == 0 || dw == 0 || dh == 0 {
            return;
        }
        self.prepare(fw, fh, dw, dh);
        dst.resize(dw * dh, 0);

        let (sy_stride, su_stride, sv_stride) = yuv.strides();
        let (y_p, u_p, v_p) = (yuv.y(), yuv.u(), yuv.v());
        let uv_w = (fw + 1) >> 1;
        let bt709 = fw >= 1280 || fh >= 1280;
        let is_1_5x = dw * 2 == fw * 3 && fw.is_multiple_of(2);

        let mut prev_sy = usize::MAX;
        for dy in 0..dh {
            let sy = self.sy_lut[dy];
            let d_off = dy * dw;
            if sy == prev_sy && dy > 0 {
                dst.copy_within((d_off - dw)..d_off, d_off);
                continue;
            }
            prev_sy = sy;
            let y_base = sy * sy_stride;
            let uv_y = sy >> 1;
            let u_base = uv_y * su_stride;
            let v_base = uv_y * sv_stride;
            if y_base + fw > y_p.len() || u_base + uv_w > u_p.len() || v_base + uv_w > v_p.len() {
                continue;
            }
            let y_row = &y_p[y_base..y_base + fw];
            let u_row = &u_p[u_base..u_base + uv_w];
            let v_row = &v_p[v_base..v_base + uv_w];

            if dw == fw {
                yuv420_row_to_xrgb(y_row, u_row, v_row, fw, bt709, &mut dst[d_off..d_off + dw]);
            } else {
                yuv420_row_to_xrgb(y_row, u_row, v_row, fw, bt709, &mut self.row_buf[..fw]);
                let drow = &mut dst[d_off..d_off + dw];
                if is_1_5x {
                    let pairs = fw / 2;
                    for i in 0..pairs {
                        let p0 = self.row_buf[i * 2];
                        let p1 = self.row_buf[i * 2 + 1];
                        let o = i * 3;
                        drow[o] = p0;
                        drow[o + 1] = p0;
                        drow[o + 2] = p1;
                    }
                } else {
                    for (dpx, &sx) in drow.iter_mut().zip(self.sx_lut.iter()) {
                        *dpx = self.row_buf[sx];
                    }
                }
            }
        }
    }
}

/// Convert a `YUVSource` into a cropped/resized XRGB8888 thumbnail buffer.
fn yuv_to_thumb_xrgb(
    yuv: &impl YUVSource,
    max_dim: usize,
    crop_square: bool,
) -> (Vec<u32>, usize, usize) {
    let (fw, fh) = yuv.dimensions();
    if fw == 0 || fh == 0 {
        return (Vec::new(), 0, 0);
    }
    let (cx0, cy0, cw, ch) = if crop_square {
        let side = fw.min(fh);
        ((fw - side) / 2, (fh - side) / 2, side, side)
    } else {
        (0, 0, fw, fh)
    };
    let max_side = cw.max(ch).max(1);
    let (dw, dh) = if max_side > max_dim {
        ((cw * max_dim / max_side).max(1), (ch * max_dim / max_side).max(1))
    } else {
        (cw, ch)
    };

    let (sy_stride, su_stride, sv_stride) = yuv.strides();
    let (y_p, u_p, v_p) = (yuv.y(), yuv.u(), yuv.v());
    let uv_w = (fw + 1) >> 1;
    let bt709 = fw >= 1280 || fh >= 1280;
    let mut row_buf = vec![0u32; fw];
    let mut dst = vec![0u32; dw * dh];
    let mut prev_sy = usize::MAX;
    for y in 0..dh {
        let sy = cy0 + (y * ch / dh).min(ch - 1);
        let d_off = y * dw;
        if sy == prev_sy && y > 0 {
            dst.copy_within((d_off - dw)..d_off, d_off);
            continue;
        }
        prev_sy = sy;
        let y_base = sy * sy_stride;
        let uv_y = sy >> 1;
        let u_base = uv_y * su_stride;
        let v_base = uv_y * sv_stride;
        if y_base + fw > y_p.len() || u_base + uv_w > u_p.len() || v_base + uv_w > v_p.len() {
            continue;
        }
        yuv420_row_to_xrgb(
            &y_p[y_base..y_base + fw],
            &u_p[u_base..u_base + uv_w],
            &v_p[v_base..v_base + uv_w],
            fw,
            bt709,
            &mut row_buf,
        );
        let drow = &mut dst[d_off..d_off + dw];
        for (x, dpx) in drow.iter_mut().enumerate() {
            let sx = cx0 + (x * cw / dw).min(cw - 1);
            *dpx = row_buf[sx];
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

    let mut dec =
        new_h264_decoder().map_err(|e| format!("初始化 H.264 解码器失败：{e}"))?;
    if !sps_pps.is_empty() {
        let _ = dec.decode(&sps_pps);
    }

    let target_max = max_dim.clamp(120, 1080) as usize; // D14-exempt: generic full-HD cap
    let mut annexb = Vec::with_capacity(64 * 1024);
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
            let (scaled, dw, dh) = yuv_to_thumb_xrgb(&yuv, target_max, crop_square);
            let jpg = aginx_img::encode_xrgb_jpeg(&scaled, dw as u32, dh as u32, dw, 82)
                .ok_or_else(|| "视频封面 JPEG 编码失败".to_string())?;
            return Ok((jpg, dw as u32, dh as u32, duration_secs));
        }
    }
    if let Ok(rem) = dec.flush_remaining()
        && let Some(yuv) = rem.into_iter().next()
    {
        let (fw, fh) = yuv.dimensions();
        if fw > 0 && fh > 0 {
            let (scaled, dw, dh) = yuv_to_thumb_xrgb(&yuv, target_max, crop_square);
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
    frame_w: usize,
    frame_h: usize,
    ox: usize,
    oy: usize,
    pixels: Vec<u32>,
    has_new_frame: bool,
    pos_ms: u64,
    dur_ms: u64,
    ended: bool,
    error: Option<String>,
    dirty: bool,
    stat_dec_ns: u64,
    stat_yuv_ns: u64,
    stat_dec_frames: u64,
    stat_dropped: u64,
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
    wake: Option<Arc<WakePipe>>,
    audio: Option<AudioPlayer>,
    handle: Option<JoinHandle<()>>,
    // Triple-buffered local front copy (swapped under lock in ~1µs, never stalls decoder)
    local_frame: Vec<u32>,
    frame_w: usize,
    frame_h: usize,
    frame_ox: usize,
    frame_oy: usize,
    pos_ms: u64,
    dur_ms: u64,
    ended: bool,
    error: Option<String>,
    // Cached RAM overlay strips (avoid slow read-modify-write on uncached DRM mmap)
    top_strip: Vec<u32>,
    dock_strip: Vec<u32>,
    vol_strip: Vec<u32>,
    clear_bars_left: u8,
    hud_visible: bool,
    hud_shown_at: Instant,
    vol_hud: Option<(u8, Instant)>,
    capsule: CapsuleGeom,
    play_rect: Rect,
    mute_rect: Rect,
    // Live playback telemetry (logged every 3s & on close)
    stats_since: Instant,
    stats_rendered: u64,
    stats_render_ns: u64,
    stats_prev_dec_ns: u64,
    stats_prev_yuv_ns: u64,
    stats_prev_dec_frames: u64,
    stats_prev_dropped: u64,
}

impl VideoSession {
    pub fn open(
        path: PathBuf,
        title: String,
        return_app: Option<(String, String)>,
        screen_w: usize,
        screen_h: usize,
    ) -> Result<Self, String> {
        bg_audio_stop();
        if !path.is_file() {
            return Err(format!("视频不存在：{}", path.display()));
        }
        let dur_ms = probe_video_duration_secs(&path) * 1000;
        let stop_flag = Arc::new(AtomicBool::new(false));
        let paused_flag = Arc::new(AtomicBool::new(false));
        let restart_seq = Arc::new(AtomicU64::new(0));
        let wake = WakePipe::new().map(Arc::new);
        let state = Arc::new(Mutex::new(VideoFrameState {
            frame_w: 0,
            frame_h: 0,
            ox: 0,
            oy: 0,
            pixels: Vec::new(),
            has_new_frame: false,
            pos_ms: 0,
            dur_ms,
            ended: false,
            error: None,
            dirty: true,
            stat_dec_ns: 0,
            stat_yuv_ns: 0,
            stat_dec_frames: 0,
            stat_dropped: 0,
        }));

        let p_c = path.clone();
        let stop_c = Arc::clone(&stop_flag);
        let pause_c = Arc::clone(&paused_flag);
        let restart_c = Arc::clone(&restart_seq);
        let st_c = Arc::clone(&state);
        let wake_c = wake.clone();

        let handle = std::thread::Builder::new()
            .name("baize-video".into())
            .spawn(move || {
                run_video_decode_thread(
                    &p_c,
                    screen_w,
                    screen_h,
                    &stop_c,
                    &pause_c,
                    &restart_c,
                    &st_c,
                    wake_c.as_deref(),
                );
            })
            .map_err(|e| format!("启动视频解码线程失败：{e}"))?;

        let audio = Some(AudioPlayer::start(&path, &title, 48));
        let now = Instant::now();

        Ok(Self {
            path,
            title,
            return_app,
            stop_flag,
            paused_flag,
            restart_seq,
            state,
            wake,
            audio,
            handle: Some(handle),
            local_frame: Vec::new(),
            frame_w: 0,
            frame_h: 0,
            frame_ox: 0,
            frame_oy: 0,
            pos_ms: 0,
            dur_ms,
            ended: false,
            error: None,
            top_strip: Vec::new(),
            dock_strip: Vec::new(),
            vol_strip: Vec::new(),
            clear_bars_left: 2,
            hud_visible: true,
            hud_shown_at: now,
            vol_hud: None,
            capsule: CapsuleGeom::default(),
            play_rect: Rect::default(),
            mute_rect: Rect::default(),
            stats_since: now,
            stats_rendered: 0,
            stats_render_ns: 0,
            stats_prev_dec_ns: 0,
            stats_prev_yuv_ns: 0,
            stats_prev_dec_frames: 0,
            stats_prev_dropped: 0,
        })
    }

    pub fn wake_fd(&self) -> Option<RawFd> {
        self.wake.as_ref().map(|w| w.read_fd())
    }

    pub fn drain_wake(&self) {
        if let Some(ref w) = self.wake {
            w.drain();
        }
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

    /// Apply live hardware volume step (`0..=72`) to the video's active audio stream and
    /// display a translucent volume pill overlay on the video surface.
    pub fn set_volume(&mut self, vol: u8) {
        if let Some(ref a) = self.audio {
            a.set_volume(vol);
        }
        self.vol_hud = Some((vol.min(72), Instant::now() + Duration::from_millis(1800)));
        if let Ok(mut st) = self.state.lock() {
            st.dirty = true;
        }
        if let Some(ref w) = self.wake {
            w.notify();
        }
    }

    /// Auto-hide bottom transport HUD after `HUD_AUTOHIDE_SECS` of uninterrupted playback,
    /// and clear the volume overlay once its brief display timer expires.
    pub fn check_hud_autohide(&mut self) -> bool {
        let mut changed = false;
        if self.hud_visible
            && !self.ended
            && !self.paused_flag.load(Ordering::Relaxed)
            && self.error.is_none()
            && self.hud_shown_at.elapsed() >= Duration::from_secs(HUD_AUTOHIDE_SECS)
        {
            self.hud_visible = false;
            self.clear_bars_left = 2;
            changed = true;
        }
        if let Some((_, until)) = self.vol_hud
            && Instant::now() >= until
        {
            self.vol_hud = None;
            self.clear_bars_left = 2;
            changed = true;
        }
        changed
    }

    pub fn toggle_pause(&mut self) {
        let ended = self.state.lock().map(|s| s.ended).unwrap_or(self.ended);
        if ended {
            self.restart();
            return;
        }
        let next = !self.paused_flag.load(Ordering::Relaxed);
        self.paused_flag.store(next, Ordering::Relaxed);
        if let Some(ref a) = self.audio {
            a.set_paused(next);
        }
        self.hud_visible = true;
        self.hud_shown_at = Instant::now();
        if let Ok(mut st) = self.state.lock() {
            st.dirty = true;
        }
        if let Some(ref w) = self.wake {
            w.notify();
        }
    }

    pub fn restart(&mut self) {
        self.paused_flag.store(false, Ordering::Relaxed);
        if let Some(mut old) = self.audio.take() {
            old.stop();
        }
        self.audio = Some(AudioPlayer::start(&self.path, &self.title, 48));
        self.restart_seq.fetch_add(1, Ordering::Relaxed);
        self.hud_visible = true;
        self.hud_shown_at = Instant::now();
        self.clear_bars_left = 2;
        if let Ok(mut st) = self.state.lock() {
            st.ended = false;
            st.pos_ms = 0;
            st.dirty = true;
        }
        if let Some(ref w) = self.wake {
            w.notify();
        }
    }

    pub fn handle_tap(&mut self, x: usize, y: usize) -> VideoTouchOutcome {
        if self.capsule.hit_close(x, y) {
            return VideoTouchOutcome::Close;
        }
        if self.capsule.hit_menu(x, y) {
            self.hud_visible = !self.hud_visible;
            self.hud_shown_at = Instant::now();
            self.clear_bars_left = 2;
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
            self.hud_shown_at = Instant::now();
            return VideoTouchOutcome::Redraw;
        }
        if !self.hud_visible {
            self.hud_visible = true;
            self.hud_shown_at = Instant::now();
            return VideoTouchOutcome::Redraw;
        }
        self.toggle_pause();
        VideoTouchOutcome::Redraw
    }

    /// Fill a cached RAM strip `[strip_y .. strip_y + strip_h)` of width `w` with the
    /// underlying video frame (or pure OLED black in letterbox margins) so translucent overlays
    /// blend strictly in fast cached RAM rather than reading from uncached DRM mmap.
    fn seed_strip_from_frame(&self, strip: &mut Vec<u32>, w: usize, strip_y: usize, strip_h: usize) {
        let total = w * strip_h;
        strip.resize(total, 0);
        strip.fill(0);
        let fw = self.frame_w;
        let fh = self.frame_h;
        if fw == 0 || fh == 0 || self.local_frame.len() < fw * fh {
            return;
        }
        let oy = self.frame_oy;
        let ox = self.frame_ox;
        let y_start = strip_y.max(oy);
        let y_end = (strip_y + strip_h).min(oy + fh);
        let copy_w = fw.min(w.saturating_sub(ox));
        if copy_w == 0 || y_start >= y_end {
            return;
        }
        for sy in y_start..y_end {
            let src_off = (sy - oy) * fw;
            let dst_off = (sy - strip_y) * w + ox;
            strip[dst_off..dst_off + copy_w]
                .copy_from_slice(&self.local_frame[src_off..src_off + copy_w]);
        }
    }

    /// Copy a screen rectangle `r` from a cached RAM strip (`strip_y`, stride `w`) into DRM
    /// `pix` using strictly sequential writes.
    fn blit_strip_rect(
        pix: &mut [u32],
        pitch: usize,
        w: usize,
        h: usize,
        strip: &[u32],
        strip_y: usize,
        r: Rect,
    ) {
        let x0 = r.x.min(w);
        let x1 = (r.x + r.w).min(w);
        let y0 = r.y.max(strip_y).min(h);
        let y1 = (r.y + r.h).min(h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let rw = x1 - x0;
        for sy in y0..y1 {
            let s_off = (sy - strip_y) * w + x0;
            let d_off = sy * pitch + x0;
            if s_off + rw <= strip.len() && d_off + rw <= pix.len() {
                pix[d_off..d_off + rw].copy_from_slice(&strip[s_off..s_off + rw]);
            }
        }
    }

    fn maybe_log_stats(&mut self, force: bool) {
        let elapsed = self.stats_since.elapsed();
        if !force && elapsed < Duration::from_secs(3) {
            return;
        }
        if self.stats_rendered == 0 {
            self.stats_since = Instant::now();
            return;
        }
        let (dec_ns, yuv_ns, dec_frames, dropped) = if let Ok(st) = self.state.lock() {
            (
                st.stat_dec_ns,
                st.stat_yuv_ns,
                st.stat_dec_frames,
                st.stat_dropped,
            )
        } else {
            (
                self.stats_prev_dec_ns,
                self.stats_prev_yuv_ns,
                self.stats_prev_dec_frames,
                self.stats_prev_dropped,
            )
        };
        let d_dec_ns = dec_ns.saturating_sub(self.stats_prev_dec_ns);
        let d_yuv_ns = yuv_ns.saturating_sub(self.stats_prev_yuv_ns);
        let d_dec_f = dec_frames.saturating_sub(self.stats_prev_dec_frames).max(1);
        let d_drop = dropped.saturating_sub(self.stats_prev_dropped);
        let secs = elapsed.as_secs_f64().max(0.001);
        let fps = self.stats_rendered as f64 / secs;
        let dec_ms = (d_dec_ns as f64) / 1e6 / d_dec_f as f64;
        let yuv_ms = (d_yuv_ns as f64) / 1e6 / d_dec_f as f64;
        let ren_ms = (self.stats_render_ns as f64) / 1e6 / self.stats_rendered as f64;
        eprintln!(
            "aginx-term: video {} fps={:.1} dec={:.2}ms yuv={:.2}ms blit={:.2}ms drop={}",
            self.path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("video"),
            fps,
            dec_ms,
            yuv_ms,
            ren_ms,
            d_drop,
        );
        self.stats_since = Instant::now();
        self.stats_rendered = 0;
        self.stats_render_ns = 0;
        self.stats_prev_dec_ns = dec_ns;
        self.stats_prev_yuv_ns = yuv_ns;
        self.stats_prev_dec_frames = dec_frames;
        self.stats_prev_dropped = dropped;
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
        let t0 = Instant::now();

        // 1. Swap latest pre-scaled frame out of shared state (< 1µs lock hold, zero alloc)
        if let Ok(mut st) = self.state.lock() {
            if st.has_new_frame && st.frame_w > 0 && st.frame_h > 0 {
                if st.frame_w != self.frame_w
                    || st.frame_h != self.frame_h
                    || st.ox != self.frame_ox
                    || st.oy != self.frame_oy
                {
                    self.clear_bars_left = 2;
                }
                std::mem::swap(&mut self.local_frame, &mut st.pixels);
                self.frame_w = st.frame_w;
                self.frame_h = st.frame_h;
                self.frame_ox = st.ox;
                self.frame_oy = st.oy;
                st.has_new_frame = false;
            }
            self.pos_ms = st.pos_ms;
            self.dur_ms = st.dur_ms;
            if st.ended && !self.ended {
                self.hud_visible = true;
            }
            self.ended = st.ended;
            self.error = st.error.clone();
        }

        let fw = self.frame_w;
        let fh = self.frame_h;
        let ox = self.frame_ox;
        let oy = self.frame_oy;
        let has_frame = fw > 0 && fh > 0 && self.local_frame.len() >= fw * fh;

        // 2. Clear only letterbox bars when needed (2 frames after open / resize / HUD hide)
        if !has_frame {
            fill_rect(pix, pitch, w, h, 0, 0, w as i32, h as i32, 0x0000_0000);
        } else if self.clear_bars_left > 0 {
            if oy > 0 {
                fill_rect(pix, pitch, w, h, 0, 0, w as i32, oy as i32, 0x0000_0000);
            }
            let bot_y = oy + fh;
            if bot_y < h {
                fill_rect(
                    pix,
                    pitch,
                    w,
                    h,
                    0,
                    bot_y as i32,
                    w as i32,
                    (h - bot_y) as i32,
                    0x0000_0000,
                );
            }
            if ox > 0 {
                fill_rect(
                    pix,
                    pitch,
                    w,
                    h,
                    0,
                    oy as i32,
                    ox as i32,
                    fh as i32,
                    0x0000_0000,
                );
            }
            let right_x = ox + fw;
            if right_x < w {
                fill_rect(
                    pix,
                    pitch,
                    w,
                    h,
                    right_x as i32,
                    oy as i32,
                    (w - right_x) as i32,
                    fh as i32,
                    0x0000_0000,
                );
            }
            self.clear_bars_left -= 1;
        }

        // 3. Sequential write-only blit of pre-scaled frame directly into DRM back_buf
        if has_frame {
            if ox == 0 && fw == w && pitch == w && (oy + fh) * pitch <= pix.len() {
                let d_start = oy * pitch;
                pix[d_start..d_start + fw * fh].copy_from_slice(&self.local_frame[..fw * fh]);
            } else {
                let copy_w = fw.min(w.saturating_sub(ox));
                let copy_h = fh.min(h.saturating_sub(oy));
                for dy in 0..copy_h {
                    let s_off = dy * fw;
                    let d_off = (oy + dy) * pitch + ox;
                    if d_off + copy_w <= pix.len() {
                        pix[d_off..d_off + copy_w]
                            .copy_from_slice(&self.local_frame[s_off..s_off + copy_w]);
                    }
                }
            }
        }

        let sf = (w as f32 / 1080.0).clamp(0.62, 1.25); // D14-exempt: reference scale basis

        if let Some(ref err) = self.error {
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                w as i32 / 2,
                h as i32 / 2,
                err,
                28.0 * sf,
                0,
                true,
                0x00FF_6B6B,
            );
        }

        // 4. Top-right WeChat Mini-Program Capsule (`• ● • | ◉`) — composited in cached RAM
        let bar_h = crate::diting_host::top_bar_height(h).min(h);
        if bar_h > 0 {
            let mut top_strip = std::mem::take(&mut self.top_strip);
            self.seed_strip_from_frame(&mut top_strip, w, 0, bar_h);
            self.capsule = draw_mini_capsule(&mut top_strip, w, w, bar_h, bar_h, sf, true);
            Self::blit_strip_rect(pix, pitch, w, h, &top_strip, 0, self.capsule.rect);
            self.top_strip = top_strip;
        }

        // 4b. Hardware volume OSD pill (centered below top bar, composited in cached RAM)
        if let Some((vol, _)) = self.vol_hud {
            let pill_w = (w * 52 / 100).clamp(320, 560);
            let pill_h = (84.0 * sf).round() as usize;
            let pill_y = bar_h + (28.0 * sf) as usize;
            let pill_r = Rect {
                x: (w.saturating_sub(pill_w)) / 2,
                y: pill_y,
                w: pill_w,
                h: pill_h,
            };
            let strip_h = pill_r.h.min(h.saturating_sub(pill_r.y));
            if strip_h > 0 {
                let mut vol_strip = std::mem::take(&mut self.vol_strip);
                self.seed_strip_from_frame(&mut vol_strip, w, pill_r.y, strip_h);
                let local_r = Rect {
                    x: pill_r.x,
                    y: 0,
                    w: pill_r.w,
                    h: strip_h,
                };
                fill_glass_rect(
                    &mut vol_strip,
                    w,
                    w,
                    strip_h,
                    local_r,
                    strip_h / 2,
                    0x0016_181D,
                    0x0011_1318,
                    0x003A_3D46,
                    0x002B_2E36,
                    232,
                    None,
                );
                let lbl = format!("音量 {vol}%");
                let pad_x = (28.0 * sf) as usize;
                ui_text(
                    &mut vol_strip,
                    w,
                    w,
                    strip_h,
                    font,
                    (local_r.x + pad_x) as i32,
                    ((strip_h as f32 - 24.0 * sf) * 0.44) as i32,
                    &lbl,
                    24.0 * sf,
                    0,
                    true,
                    0x00F5_F7FA,
                );
                let lbl_w = ui_measure(&lbl, 24.0 * sf, 0) as usize;
                let bar_x = local_r.x + pad_x + lbl_w + (20.0 * sf) as usize;
                let bar_w = (local_r.x + local_r.w).saturating_sub(bar_x + pad_x);
                let bar_h_px = (10.0 * sf).round().max(6.0) as usize;
                let bar_y = strip_h.saturating_sub(bar_h_px) / 2;
                if bar_w > 24 {
                    fill_glass_rect(
                        &mut vol_strip,
                        w,
                        w,
                        strip_h,
                        Rect {
                            x: bar_x,
                            y: bar_y,
                            w: bar_w,
                            h: bar_h_px,
                        },
                        bar_h_px / 2,
                        0x003A_3D46,
                        0x003A_3D46,
                        0x003A_3D46,
                        0x003A_3D46,
                        255,
                        None,
                    );
                    let fill_w = ((bar_w as f32) * (vol.min(72) as f32 / 72.0)).round() as usize;
                    if fill_w > 4 {
                        fill_glass_rect(
                            &mut vol_strip,
                            w,
                            w,
                            strip_h,
                            Rect {
                                x: bar_x,
                                y: bar_y,
                                w: fill_w,
                                h: bar_h_px,
                            },
                            bar_h_px / 2,
                            0x0038_BDF8,
                            0x0034_D399,
                            0x0038_BDF8,
                            0x0034_D399,
                            255,
                            None,
                        );
                    }
                }
                Self::blit_strip_rect(pix, pitch, w, h, &vol_strip, pill_r.y, pill_r);
                self.vol_strip = vol_strip;
            }
        }

        // 5. Bottom frosted transport dock (auto-hides after 3s; composited in cached RAM)
        if self.hud_visible {
            let dock_w = w.saturating_sub((64.0 * sf) as usize);
            let dock_h = (156.0 * sf).round() as usize;
            let dock_r = Rect {
                x: (32.0 * sf) as usize,
                y: h.saturating_sub(dock_h + (48.0 * sf) as usize),
                w: dock_w,
                h: dock_h,
            };
            let strip_y = dock_r.y;
            let strip_h = dock_r.h.min(h.saturating_sub(strip_y));
            if strip_h > 0 {
                let mut dock_strip = std::mem::take(&mut self.dock_strip);
                self.seed_strip_from_frame(&mut dock_strip, w, strip_y, strip_h);
                let local_dock = Rect {
                    x: dock_r.x,
                    y: 0,
                    w: dock_r.w,
                    h: strip_h,
                };
                fill_glass_rect(
                    &mut dock_strip,
                    w,
                    w,
                    strip_h,
                    local_dock,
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
                let time_s = format!("{} / {}", fmt_mmss(self.pos_ms), fmt_mmss(self.dur_ms));
                let tw = ui_measure(&time_s, 23.0 * sf, 0) as usize;
                ui_text(
                    &mut dock_strip,
                    w,
                    w,
                    strip_h,
                    font,
                    (local_dock.x + pad) as i32,
                    (22.0 * sf) as i32,
                    &self.title,
                    25.0 * sf,
                    0,
                    true,
                    0x00F5_F7FA,
                );
                ui_text(
                    &mut dock_strip,
                    w,
                    w,
                    strip_h,
                    font,
                    (local_dock.x + local_dock.w).saturating_sub(pad + tw) as i32,
                    (24.0 * sf) as i32,
                    &time_s,
                    23.0 * sf,
                    0,
                    false,
                    0x00AE_AEB2,
                );

                // Progress bar track
                let bar_y = (66.0 * sf) as usize;
                let bar_w = local_dock.w.saturating_sub(pad * 2);
                let bar_rect = Rect {
                    x: local_dock.x + pad,
                    y: bar_y,
                    w: bar_w,
                    h: (10.0 * sf).round().max(6.0) as usize,
                };
                fill_glass_rect(
                    &mut dock_strip,
                    w,
                    w,
                    strip_h,
                    bar_rect,
                    bar_rect.h / 2,
                    0x003A_3D46,
                    0x003A_3D46,
                    0x003A_3D46,
                    0x003A_3D46,
                    255,
                    None,
                );
                let ratio = if self.dur_ms > 0 {
                    (self.pos_ms as f32 / self.dur_ms as f32).clamp(0.0, 1.0)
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
                        &mut dock_strip,
                        w,
                        w,
                        strip_h,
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
                    &mut dock_strip,
                    w,
                    w,
                    strip_h,
                    (bar_rect.x + fill_w) as f32,
                    (bar_rect.y + bar_rect.h / 2) as f32,
                    8.0 * sf,
                    0x00FF_FFFF,
                    255,
                );

                // Play/Pause button + Mute toggle
                let btn_y_local = (92.0 * sf) as usize;
                let btn_h = (50.0 * sf) as usize;
                let play_w = (188.0 * sf) as usize;
                let play_local = Rect {
                    x: local_dock.x + pad,
                    y: btn_y_local,
                    w: play_w,
                    h: btn_h,
                };
                self.play_rect = Rect {
                    x: play_local.x,
                    y: strip_y + btn_y_local,
                    w: play_w,
                    h: btn_h,
                };
                let paused = self.paused_flag.load(Ordering::Relaxed);
                let play_lbl = if self.ended {
                    "重播"
                } else if paused {
                    "继续播放"
                } else {
                    "暂停"
                };
                fill_glass_rect(
                    &mut dock_strip,
                    w,
                    w,
                    strip_h,
                    play_local,
                    btn_h / 2,
                    0x0007_C160,
                    0x0006_AD56,
                    0x0007_C160,
                    0x0006_AD56,
                    255,
                    None,
                );
                ui_text_centered(
                    &mut dock_strip,
                    w,
                    w,
                    strip_h,
                    font,
                    (play_local.x + play_local.w / 2) as i32,
                    (play_local.y as f32 + (btn_h as f32 - 24.0 * sf) * 0.42) as i32,
                    play_lbl,
                    24.0 * sf,
                    0,
                    true,
                    0x00FF_FFFF,
                );

                let mute_w = (156.0 * sf) as usize;
                let mute_local = Rect {
                    x: (local_dock.x + local_dock.w).saturating_sub(pad + mute_w),
                    y: btn_y_local,
                    w: mute_w,
                    h: btn_h,
                };
                self.mute_rect = Rect {
                    x: mute_local.x,
                    y: strip_y + btn_y_local,
                    w: mute_w,
                    h: btn_h,
                };
                let muted = self.audio.as_ref().map(|a| a.is_muted()).unwrap_or(false);
                fill_glass_rect(
                    &mut dock_strip,
                    w,
                    w,
                    strip_h,
                    mute_local,
                    btn_h / 2,
                    0x002C_2F38,
                    0x0025_2830,
                    0x0045_4954,
                    0x0045_4954,
                    255,
                    None,
                );
                ui_text_centered(
                    &mut dock_strip,
                    w,
                    w,
                    strip_h,
                    font,
                    (mute_local.x + mute_local.w / 2) as i32,
                    (mute_local.y as f32 + (btn_h as f32 - 24.0 * sf) * 0.42) as i32,
                    if muted { "已静音" } else { "声音开" },
                    24.0 * sf,
                    0,
                    true,
                    0x00F5_F7FA,
                );

                Self::blit_strip_rect(pix, pitch, w, h, &dock_strip, strip_y, dock_r);
                self.dock_strip = dock_strip;
            }
        }

        self.stats_rendered += 1;
        self.stats_render_ns += t0.elapsed().as_nanos() as u64;
        self.maybe_log_stats(false);
    }

    pub fn close(&mut self) {
        self.maybe_log_stats(true);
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

/// CLI benchmark (`aginx-term --bench-video <path> [max_frames]`) measuring per-stage ms of the
/// real production decode + fused NEON YUV420p->scaled XRGB8888 pipeline without DRM.
pub fn bench_video(path: &Path, max_frames: usize) {
    pin_video_decode_affinity();
    let f = match File::open(path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("bench-video: open failed: {e}");
            return;
        }
    };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut mp4 = match mp4::Mp4Reader::read_header(BufReader::new(f), size) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("bench-video: mp4 header failed: {e}");
            return;
        }
    };
    let mut vid_id = None;
    let mut sps_pps = Vec::new();
    for (&tid, trk) in mp4.tracks() {
        if matches!(trk.track_type(), Ok(mp4::TrackType::Video)) {
            vid_id = Some(tid);
            sps_pps = build_sps_pps_annexb(trk);
            break;
        }
    }
    let Some(tid) = vid_id else {
        eprintln!("bench-video: no video track");
        return;
    };
    let sample_cnt = mp4.sample_count(tid).unwrap_or(0).min(max_frames as u32);
    let mut dec = match new_h264_decoder() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("bench-video: decoder init failed: {e}");
            return;
        }
    };
    if !sps_pps.is_empty() {
        let _ = dec.decode(&sps_pps);
    }

    let (w, h) = (1080usize, 2340usize); // D14-exempt: benchmark viewport basis
    let mut scaler = YuvScaler::new();
    let mut frame_buf: Vec<u32> = Vec::new();
    let mut fb_sim = vec![0u32; w * h];
    let mut annexb = Vec::with_capacity(96 * 1024);

    let mut read_ns = 0u128;
    let mut dec_ns = 0u128;
    let mut yuv_scale_ns = 0u128;
    let mut blit_ns = 0u128;
    let mut decoded = 0usize;
    let mut errs = 0usize;
    let mut dim = (0usize, 0usize);
    let mut out_dim = (0usize, 0usize);
    let mut checksum = 0u64;

    let total_t0 = Instant::now();
    for sid in 1..=sample_cnt {
        let t0 = Instant::now();
        let Ok(Some(sample)) = mp4.read_sample(tid, sid) else {
            continue;
        };
        annexb.clear();
        if sample.is_sync && !sps_pps.is_empty() {
            annexb.extend_from_slice(&sps_pps);
        }
        avcc_to_annexb(&sample.bytes, &mut annexb);
        read_ns += t0.elapsed().as_nanos();
        if annexb.is_empty() {
            continue;
        }

        let t1 = Instant::now();
        let res = dec.decode(&annexb);
        dec_ns += t1.elapsed().as_nanos();
        match res {
            Ok(Some(yuv)) => {
                let (fw, fh) = yuv.dimensions();
                if fw == 0 || fh == 0 {
                    continue;
                }
                dim = (fw, fh);
                let (dw, dh, _ox, oy) = aspect_fit(fw, fh, w, h);
                out_dim = (dw, dh);
                let t2 = Instant::now();
                scaler.convert_into(&yuv, dw, dh, &mut frame_buf);
                yuv_scale_ns += t2.elapsed().as_nanos();

                let t3 = Instant::now();
                let start = oy * w;
                if dw == w && start + dw * dh <= fb_sim.len() {
                    fb_sim[start..start + dw * dh].copy_from_slice(&frame_buf[..dw * dh]);
                }
                checksum = checksum.wrapping_add(fb_sim[start + (dw * dh / 2)] as u64);
                blit_ns += t3.elapsed().as_nanos();
                decoded += 1;
            }
            Ok(None) => {}
            Err(e) => {
                if errs < 5 {
                    eprintln!("bench-video: sid={sid} err={e}");
                }
                errs += 1;
            }
        }
    }
    if let Ok(rem) = dec.flush_remaining() {
        for yuv in rem {
            let (fw, fh) = yuv.dimensions();
            if fw == 0 || fh == 0 {
                continue;
            }
            let (dw, dh, _ox, oy) = aspect_fit(fw, fh, w, h);
            let t2 = Instant::now();
            scaler.convert_into(&yuv, dw, dh, &mut frame_buf);
            yuv_scale_ns += t2.elapsed().as_nanos();
            let t3 = Instant::now();
            let start = oy * w;
            if dw == w && start + dw * dh <= fb_sim.len() {
                fb_sim[start..start + dw * dh].copy_from_slice(&frame_buf[..dw * dh]);
            }
            checksum = checksum.wrapping_add(fb_sim[start + (dw * dh / 2)] as u64);
            blit_ns += t3.elapsed().as_nanos();
            decoded += 1;
        }
    }
    let wall_ms = total_t0.elapsed().as_secs_f64() * 1000.0;
    let n = decoded.max(1) as f64;
    let ms = |ns: u128| (ns as f64) / 1e6 / n;
    let fps = if wall_ms > 0.0 {
        (decoded as f64) * 1000.0 / wall_ms
    } else {
        0.0
    };
    println!(
        "BENCH {} {}x{}->{}x{} in={} out={} err={} wall={:.1}ms fps={:.1} | read={:.2}ms dec={:.2}ms yuv+scale={:.2}ms blit={:.2}ms sum={:.2}ms chk={:x}",
        path.display(),
        dim.0,
        dim.1,
        out_dim.0,
        out_dim.1,
        sample_cnt,
        decoded,
        errs,
        wall_ms,
        fps,
        ms(read_ns),
        ms(dec_ns),
        ms(yuv_scale_ns),
        ms(blit_ns),
        ms(read_ns + dec_ns + yuv_scale_ns + blit_ns),
        checksum & 0xFFFF,
    );
}

fn fmt_mmss(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

fn sleep_interruptible(
    mut wait: Duration,
    stop_flag: &AtomicBool,
    paused_flag: &AtomicBool,
    restart_seq: &AtomicU64,
    cur_seq: u64,
) {
    while !wait.is_zero()
        && !stop_flag.load(Ordering::Relaxed)
        && !paused_flag.load(Ordering::Relaxed)
        && restart_seq.load(Ordering::Relaxed) == cur_seq
    {
        let step = wait.min(Duration::from_millis(8));
        std::thread::sleep(step);
        wait = wait.saturating_sub(step);
    }
}

#[allow(clippy::too_many_arguments)]
fn run_video_decode_thread(
    path: &Path,
    screen_w: usize,
    screen_h: usize,
    stop_flag: &AtomicBool,
    paused_flag: &AtomicBool,
    restart_seq: &AtomicU64,
    state: &Mutex<VideoFrameState>,
    wake: Option<&WakePipe>,
) {
    pin_video_decode_affinity();

    let notify = || {
        if let Some(w) = wake {
            w.notify();
        }
    };

    let mut cur_seq = restart_seq.load(Ordering::Relaxed);
    let mut scaler = YuvScaler::new();
    let mut back_pixels: Vec<u32> = Vec::new();
    let mut annexb = Vec::with_capacity(96 * 1024);
    let mut pending_pts = PendingPts::new();

    while !stop_flag.load(Ordering::Relaxed) {
        let f = match File::open(path) {
            Ok(f) => f,
            Err(e) => {
                if let Ok(mut st) = state.lock() {
                    st.error = Some(format!("打开视频失败：{e}"));
                    st.dirty = true;
                }
                notify();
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
                notify();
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
            notify();
            return;
        };
        let sample_cnt = mp4.sample_count(tid).unwrap_or(0);
        let Ok(mut dec) = new_h264_decoder() else {
            if let Ok(mut st) = state.lock() {
                st.error = Some("H.264 解码器初始化失败".into());
                st.dirty = true;
            }
            notify();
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

        pending_pts.clear();
        let mut play_origin: Option<Instant> = None;
        let mut first_pts_ms: u64 = 0;
        let mut paused_total = Duration::ZERO;
        let mut consec_drops: u32 = 0;

        // Publish helper: pace to frame PTS, drop conversion if far behind, swap into shared state.
        let mut present_yuv = |yuv: &openh264::decoder::DecodedYUV<'_>,
                               pts_ms: u64,
                               dec_elapsed_ns: u64,
                               paused_total: Duration| {
            let (fw, fh) = yuv.dimensions();
            if fw == 0 || fh == 0 {
                return;
            }
            let origin = match play_origin {
                Some(t) => t,
                None => {
                    let now = Instant::now();
                    play_origin = Some(now);
                    first_pts_ms = pts_ms;
                    now
                }
            };
            let rel_pts_ms = pts_ms.saturating_sub(first_pts_ms);
            let elapsed_ms = origin.elapsed().saturating_sub(paused_total).as_millis() as u64;

            // Catch-up drop: H.264 decode already updated DPB refs, skip YUV+blit if lagging
            if elapsed_ms > rel_pts_ms.saturating_add(LATE_DROP_THRESHOLD_MS)
                && consec_drops < MAX_CONSEC_DROPS
            {
                consec_drops += 1;
                if let Ok(mut st) = state.lock() {
                    st.stat_dec_ns += dec_elapsed_ns;
                    st.stat_dec_frames += 1;
                    st.stat_dropped += 1;
                }
                return;
            }
            consec_drops = 0;

            let (dw, dh, ox, oy) = aspect_fit(fw, fh, screen_w, screen_h);
            let t_yuv = Instant::now();
            scaler.convert_into(yuv, dw, dh, &mut back_pixels);
            let yuv_elapsed_ns = t_yuv.elapsed().as_nanos() as u64;

            // Pace precisely AFTER decode + YUV conversion so the frame lands right on its PTS
            let now_ms = origin.elapsed().saturating_sub(paused_total).as_millis() as u64;
            if rel_pts_ms > now_ms {
                sleep_interruptible(
                    Duration::from_millis(rel_pts_ms - now_ms),
                    stop_flag,
                    paused_flag,
                    restart_seq,
                    cur_seq,
                );
            }
            if stop_flag.load(Ordering::Relaxed) || restart_seq.load(Ordering::Relaxed) != cur_seq {
                return;
            }

            if let Ok(mut st) = state.lock() {
                std::mem::swap(&mut back_pixels, &mut st.pixels);
                st.frame_w = dw;
                st.frame_h = dh;
                st.ox = ox;
                st.oy = oy;
                st.has_new_frame = true;
                st.pos_ms = pts_ms;
                st.dirty = true;
                st.stat_dec_ns += dec_elapsed_ns;
                st.stat_yuv_ns += yuv_elapsed_ns;
                st.stat_dec_frames += 1;
            }
            notify();
        };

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
                    std::thread::sleep(Duration::from_millis(20));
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
            let pts_ticks =
                (sample.start_time as i64).saturating_add(sample.rendering_offset as i64).max(0)
                    as u64;
            let sample_pts_ms = pts_ticks.saturating_mul(1000) / timescale;

            annexb.clear();
            if sample.is_sync && !sps_pps.is_empty() {
                annexb.extend_from_slice(&sps_pps);
            }
            avcc_to_annexb(&sample.bytes, &mut annexb);
            if annexb.is_empty() {
                continue;
            }
            pending_pts.push(sample_pts_ms);

            let t_dec = Instant::now();
            let decoded = dec.decode(&annexb);
            let dec_ns = t_dec.elapsed().as_nanos() as u64;
            if let Ok(Some(yuv)) = decoded {
                let disp_pts = pending_pts.pop_min().unwrap_or(sample_pts_ms);
                present_yuv(&yuv, disp_pts, dec_ns, paused_total);
            }
        }

        // Flush remaining B-frame-buffered pictures cleanly at end of stream
        if !stop_flag.load(Ordering::Relaxed)
            && restart_seq.load(Ordering::Relaxed) == cur_seq
            && let Ok(rem) = dec.flush_remaining()
        {
            for yuv in rem {
                if stop_flag.load(Ordering::Relaxed)
                    || restart_seq.load(Ordering::Relaxed) != cur_seq
                {
                    break;
                }
                let disp_pts = pending_pts.pop_min().unwrap_or(dur_ms);
                present_yuv(&yuv, disp_pts, 0, paused_total);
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
        notify();
        while !stop_flag.load(Ordering::Relaxed) && restart_seq.load(Ordering::Relaxed) == cur_seq {
            std::thread::sleep(Duration::from_millis(40));
        }
        cur_seq = restart_seq.load(Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openh264::formats::YUVSlices;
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
    fn yuv420_neon_matches_scalar_exact_and_clamps_corners() {
        // Test width=37 (2 full 16-pixel NEON vectors + 5 scalar tail pixels)
        let fw = 37usize;
        let uv_w = (fw + 1) / 2;
        let mut y = vec![0u8; fw];
        let mut u = vec![0u8; uv_w];
        let mut v = vec![0u8; uv_w];
        // Populate extreme corners (0, 16, 128, 235, 255) + pseudo-random sweep
        let corners = [0u8, 16, 17, 64, 127, 128, 129, 200, 235, 240, 254, 255];
        for (i, slot) in y.iter_mut().enumerate() {
            *slot = corners[i % corners.len()].wrapping_add((i * 7) as u8);
        }
        for i in 0..uv_w {
            u[i] = corners[(i * 3) % corners.len()];
            v[i] = corners[(i * 5 + 1) % corners.len()];
        }
        for bt709 in [false, true] {
            let mut scalar = vec![0u32; fw];
            let mut fast = vec![0u32; fw];
            yuv420_row_to_xrgb_scalar(&y, &u, &v, fw, bt709, &mut scalar);
            yuv420_row_to_xrgb(&y, &u, &v, fw, bt709, &mut fast);
            assert_eq!(fast, scalar, "bt709={bt709} NEON vs scalar mismatch");
        }
        // Pure TV-range black (Y=16, U=128, V=128) MUST map to 0x0000_0000 (true OLED black)
        let y_blk = [16u8; 16];
        let uv_mid = [128u8; 8];
        let mut out_blk = [0xFFFF_FFFFu32; 16];
        yuv420_row_to_xrgb(&y_blk, &uv_mid, &uv_mid, 16, true, &mut out_blk);
        assert!(out_blk.iter().all(|&p| p == 0), "TV black must be pure 0");
        // Pure TV-range white (Y=235, U=128, V=128) MUST map near 0x00FF_FFFF
        let y_wht = [235u8; 16];
        let mut out_wht = [0u32; 16];
        yuv420_row_to_xrgb(&y_wht, &uv_mid, &uv_mid, 16, true, &mut out_wht);
        assert!(
            out_wht.iter().all(|&p| p == 0x00FD_FDFD || p == 0x00FE_FEFE || p == 0x00FF_FFFF),
            "TV white unexpected: {:08x}",
            out_wht[0]
        );
    }

    #[test]
    fn pending_pts_reorders_b_frames_monotonically() {
        // Real Douyin B-pyramid feed order: I(0), P(33), I(67), P(167), B(100), B(133), P(300)
        let mut q = PendingPts::new();
        q.push(0);
        assert_eq!(q.pop_min(), Some(0));
        q.push(33);
        assert_eq!(q.pop_min(), Some(33));
        q.push(67);
        assert_eq!(q.pop_min(), Some(67));
        q.push(167); // buffered in DPB
        q.push(100);
        assert_eq!(q.pop_min(), Some(100));
        q.push(133);
        assert_eq!(q.pop_min(), Some(133));
        q.push(300);
        assert_eq!(q.pop_min(), Some(167));
        assert_eq!(q.pop_min(), Some(300));
        assert_eq!(q.pop_min(), None);
    }

    #[test]
    fn yuv_scaler_handles_upscale_downscale_and_zero_dim() {
        // Negative / zero-dim guard
        assert_eq!(aspect_fit(0, 1080, 1080, 2340), (0, 0, 0, 0)); // D14-exempt: test viewport
        // 720x1280 portrait -> full-HD centered on tall portrait viewport
        assert_eq!(aspect_fit(720, 1280, 1080, 2340), (1080, 1920, 0, 210)); // D14-exempt: test viewport
        // 16:9 landscape -> full-HD centered on tall portrait viewport
        assert_eq!(aspect_fit(1920, 1080, 1080, 2340), (1080, 608, 0, 866)); // D14-exempt: test viewport

        // 32x32 synthetic green frame scaled 1.5x to 48x48 and downscaled to 16x16
        let y = vec![145u8; 32 * 32];
        let u = vec![54u8; 16 * 16];
        let v = vec![34u8; 16 * 16];
        let slices = YUVSlices::new((&y, &u, &v), (32, 32), (32, 16, 16));
        let mut scaler = YuvScaler::new();
        let mut dst = Vec::new();
        scaler.convert_into(&slices, 48, 48, &mut dst);
        assert_eq!(dst.len(), 48 * 48);
        let px = dst[0];
        let (r, g, b) = ((px >> 16) & 0xFF, (px >> 8) & 0xFF, px & 0xFF);
        assert!(g > 200 && r < 40 && b < 40, "expected green, got ({r},{g},{b})");
        scaler.convert_into(&slices, 16, 16, &mut dst);
        assert_eq!(dst.len(), 16 * 16);
        assert_eq!(dst[0], px);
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
