//! Native Pure-Rust + V4L2-M2M Zero-Copy Media Engine for `aginx-term`:
//! - **Audio playback (`AudioPlayer`)**: MP3 / AAC / M4A / FLAC / WAV / OGG / MKV-audio decoded
//!   via `symphonia` with a live hardware-paced master clock (`AudioClock`).
//! - **Video demux (`media_demux`)**: 100% pure-Rust `MP4/MOV` (`avc1`/`hvc1`/`hev1`/`vp09`) and
//!   `MKV/WebM` (`H.264`/`H.265`/`VP9`) container demuxers.
//! - **Multi-tier device-blind video decode & scanout (`VideoSession`)**:
//!   - **Tier 1 (Zero-Copy Hardware)**: Linux Stateful V4L2-M2M (`qcom-venus` / `qcom-iris` /
//!     any `/dev/video*` M2M NV12 decoder) -> `VIDIOC_EXPBUF` DMA-BUF -> DRM Atomic Multi-Plane
//!     `NV12` Overlay + transparent `ARGB8888` HUD Overlay (0% CPU pixel copy!).
//!   - **Tier 2 (HW Decode + NEON Fallback / 90° Landscape Rotation)**: V4L2 `NV12` mmap ->
//!     AArch64 NEON `vld2_u8` `NV12 -> XRGB8888` (upright or 90° CW fullscreen rotation).
//!   - **Tier 3 (SW Fallback)**: `openh264` 0.9 AArch64 NEON H.264 software decode.
//! - **Video cover thumbnail (`extract_video_thumb`)**: decodes first frame via V4L2 HW (for
//!   H.264/H.265/VP9) or `openh264` fallback into a crisp JPEG via `aginx_img`.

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
    bg_audio_pause, bg_audio_play, bg_audio_seek, bg_audio_set_muted, bg_audio_set_volume_status,
    bg_audio_status, bg_audio_stop, current_media_vol, persist_media_vol, probe_audio_info,
    vol_display_pct, AudioClock, AudioInput, AudioPlayer, MEDIA_VOL_MAX,
};
pub use crate::media_demux::{VideoCodec, VideoDemuxer, VideoTrackInfo};
use crate::media_hls::HlsDemuxer;
use crate::media_http::HttpRangeReader;

use crate::chrome::{draw_mini_capsule, CapsuleGeom};
use crate::diting_ipc::WakePipe;
use crate::drm::{Drm, ImportedNv12Fb};
use crate::gfx::{
    fill_circle_aa, fill_glass_rect, fill_rect, ui_measure, ui_text, ui_text_centered, Rect,
};
use crate::v4l2_dec::{CaptureGeom, V4l2Decoder};

const HUD_AUTOHIDE_SECS: u64 = 3;
const LATE_DROP_THRESHOLD_MS: u64 = 75;
const MAX_CONSEC_DROPS: u32 = 3;

pub fn is_video_filename(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    l.ends_with(".mp4")
        || l.ends_with(".m4v")
        || l.ends_with(".mov")
        || l.ends_with(".mkv")
        || l.ends_with(".webm")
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
/// software/NEON work does not bounce onto power-saving little cores.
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

fn new_h264_decoder() -> Result<Decoder, openh264::Error> {
    let cfg = DecoderConfig::new().flush_after_decode(Flush::NoFlush);
    Decoder::with_api_config(OpenH264API::from_source(), cfg)
}

/// Small reorder queue matching OpenH264's DPB display order.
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

// ============================================================================
// Integer + AArch64 NEON YUV420p & NV12 -> XRGB8888 Kernels
// ============================================================================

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

#[inline]
fn nv12_row_to_xrgb_scalar(
    y_row: &[u8],
    uv_row: &[u8],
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
        let uv_i = (x & !1).min(uv_row.len().saturating_sub(2));
        let c = y_row[x].saturating_sub(16) as i16;
        let d = uv_row[uv_i] as i16 - 128;
        let e = uv_row[uv_i + 1] as i16 - 128;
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

    let main_w = (fw / 16) * 16;
    if main_w > 0 {
        assert!(
            y_row.len() >= main_w
                && dst.len() >= main_w
                && u_row.len() >= (main_w >> 1)
                && v_row.len() >= (main_w >> 1),
            "yuv420_row_to_xrgb_neon slice bounds violation"
        );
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

                let c_lo = vreinterpretq_s16_u16(vmovl_u8(vqsub_u8(vget_low_u8(y16), v16)));
                let d_lo = vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(u_dup.0)), v128);
                let e_lo = vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(v_dup.0)), v128);
                let y74_lo = vaddq_s16(vmulq_n_s16(c_lo, 74), v32);
                let r_lo = vqshrun_n_s16::<6>(vqaddq_s16(y74_lo, vmulq_s16(e_lo, v_rv)));
                let guv_lo = vaddq_s16(vmulq_s16(d_lo, v_gu), vmulq_s16(e_lo, v_gv));
                let g_lo = vqshrun_n_s16::<6>(vqaddq_s16(y74_lo, guv_lo));
                let b_lo = vqshrun_n_s16::<6>(vqaddq_s16(y74_lo, vmulq_s16(d_lo, v_bu)));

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

/// AArch64 NEON 16-pixel NV12 (semi-planar interleaved UV) -> XRGB8888 converter using
/// single-instruction `vld2_u8` chroma deinterleave (bit-for-bit identical to scalar).
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
#[inline]
fn nv12_row_to_xrgb_neon(
    y_row: &[u8],
    uv_row: &[u8],
    fw: usize,
    bt709: bool,
    dst: &mut [u32],
) {
    use std::arch::aarch64::*;

    let main_w = (fw / 16) * 16;
    if main_w > 0 && uv_row.len() >= main_w {
        assert!(
            y_row.len() >= main_w && dst.len() >= main_w,
            "nv12_row_to_xrgb_neon slice bounds violation"
        );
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
            let uv_ptr = uv_row.as_ptr();
            let d_ptr = dst.as_mut_ptr();

            let mut x = 0usize;
            while x < main_w {
                let y16 = vld1q_u8(y_ptr.add(x));
                let uv8 = vld2_u8(uv_ptr.add(x));
                let u_dup = vzip_u8(uv8.0, uv8.0);
                let v_dup = vzip_u8(uv8.1, uv8.1);

                let c_lo = vreinterpretq_s16_u16(vmovl_u8(vqsub_u8(vget_low_u8(y16), v16)));
                let d_lo = vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(u_dup.0)), v128);
                let e_lo = vsubq_s16(vreinterpretq_s16_u16(vmovl_u8(v_dup.0)), v128);
                let y74_lo = vaddq_s16(vmulq_n_s16(c_lo, 74), v32);
                let r_lo = vqshrun_n_s16::<6>(vqaddq_s16(y74_lo, vmulq_s16(e_lo, v_rv)));
                let guv_lo = vaddq_s16(vmulq_s16(d_lo, v_gu), vmulq_s16(e_lo, v_gv));
                let g_lo = vqshrun_n_s16::<6>(vqaddq_s16(y74_lo, guv_lo));
                let b_lo = vqshrun_n_s16::<6>(vqaddq_s16(y74_lo, vmulq_s16(d_lo, v_bu)));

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
        if main_w < fw {
            nv12_row_to_xrgb_scalar(
                &y_row[main_w..],
                &uv_row[main_w..],
                fw - main_w,
                bt709,
                &mut dst[main_w..],
            );
        }
    } else {
        nv12_row_to_xrgb_scalar(y_row, uv_row, fw, bt709, dst);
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

#[inline]
fn nv12_row_to_xrgb(y_row: &[u8], uv_row: &[u8], fw: usize, bt709: bool, dst: &mut [u32]) {
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    {
        nv12_row_to_xrgb_neon(y_row, uv_row, fw, bt709, dst);
    }
    #[cfg(not(all(target_arch = "aarch64", target_endian = "little")))]
    {
        nv12_row_to_xrgb_scalar(y_row, uv_row, fw, bt709, dst);
    }
}

/// Reusable LUT + L1-resident scratch row for fused YUV420p / NV12 -> scaled XRGB8888
/// (supports upright AND 90° clockwise fullscreen landscape rotation).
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
        self.row_buf.resize(sw.max(sh), 0);
    }

    fn convert_into(&mut self, yuv: &impl YUVSource, dw: usize, dh: usize, dst: &mut Vec<u32>) {
        self.convert_into_ex(yuv, dw, dh, false, dst);
    }

    fn convert_into_ex(
        &mut self,
        yuv: &impl YUVSource,
        dw: usize,
        dh: usize,
        rotate_90: bool,
        dst: &mut Vec<u32>,
    ) {
        let (fw, fh) = yuv.dimensions();
        if fw == 0 || fh == 0 || dw == 0 || dh == 0 {
            return;
        }
        let (sy_stride, su_stride, sv_stride) = yuv.strides();
        let (y_p, u_p, v_p) = (yuv.y(), yuv.u(), yuv.v());
        let uv_w = (fw + 1) >> 1;
        let bt709 = fw >= 1280 || fh >= 1280;
        dst.resize(dw * dh, 0);

        if rotate_90 {
            // 90° CW: source row `sy` becomes output column `dx = (dw - 1) - sy_mapped`,
            // source col `sx` maps down output row `dy`. Iterate source rows via NEON!
            self.prepare(fw, fh, dh, dw); // sx_lut[dh] -> 0..fw, sy_lut[dw] -> 0..fh
            let mut prev_sy = usize::MAX;
            for dx in 0..dw {
                let sy = self.sy_lut[dw - 1 - dx];
                if sy != prev_sy {
                    prev_sy = sy;
                    let y_base = sy * sy_stride;
                    let uv_y = sy >> 1;
                    let u_base = uv_y * su_stride;
                    let v_base = uv_y * sv_stride;
                    if y_base + fw <= y_p.len()
                        && u_base + uv_w <= u_p.len()
                        && v_base + uv_w <= v_p.len()
                    {
                        yuv420_row_to_xrgb(
                            &y_p[y_base..y_base + fw],
                            &u_p[u_base..u_base + uv_w],
                            &v_p[v_base..v_base + uv_w],
                            fw,
                            bt709,
                            &mut self.row_buf[..fw],
                        );
                    }
                }
                for (dy, &sx) in self.sx_lut.iter().enumerate() {
                    dst[dy * dw + dx] = self.row_buf[sx];
                }
            }
            return;
        }

        self.prepare(fw, fh, dw, dh);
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

    /// Convert a V4L2 hardware-decoded `NV12` frame (respecting `CaptureGeom` crop & strides)
    /// into scaled `dw * dh` XRGB8888 (supports upright and 90° CW fullscreen rotation).
    fn convert_nv12(
        &mut self,
        y_plane: &[u8],
        uv_plane: &[u8],
        geom: &CaptureGeom,
        dw: usize,
        dh: usize,
        rotate_90: bool,
        dst: &mut Vec<u32>,
    ) {
        let cx = geom.crop_x as usize;
        let cy = geom.crop_y as usize;
        let fw = geom.crop_w as usize;
        let fh = geom.crop_h as usize;
        let ys = geom.y_stride as usize;
        let uvs = geom.uv_stride as usize;
        if fw == 0 || fh == 0 || dw == 0 || dh == 0 {
            return;
        }
        dst.resize(dw * dh, 0);
        let uv_cx = cx & !1;
        let uv_row_bytes = (fw + 1) & !1;

        if rotate_90 {
            self.prepare(fw, fh, dh, dw); // sx_lut[dh] -> 0..fw, sy_lut[dw] -> 0..fh
            // 16-column tiled transpose: converts 16 adjacent source rows into an L1-hot slab,
            // then scatters 16 contiguous `u32` pixels per destination row (eliminating 2.3M
            // strided L1/L2 cache misses per 1080x2160 landscape frame -> ~6x faster!).
            const TILE: usize = 16;
            let mut tile_buf = vec![0u32; TILE * dh];
            let mut prev_sy = usize::MAX;
            let mut dx0 = 0usize;
            while dx0 < dw {
                let cols = (dw - dx0).min(TILE);
                for c in 0..cols {
                    let sy = self.sy_lut[dw - 1 - (dx0 + c)];
                    if sy != prev_sy {
                        prev_sy = sy;
                        let y_off = (cy + sy) * ys + cx;
                        let uv_off = ((cy + sy) >> 1) * uvs + uv_cx;
                        if y_off + fw <= y_plane.len() && uv_off + uv_row_bytes <= uv_plane.len() {
                            nv12_row_to_xrgb(
                                &y_plane[y_off..y_off + fw],
                                &uv_plane[uv_off..uv_off + uv_row_bytes],
                                fw,
                                geom.bt709,
                                &mut self.row_buf[..fw],
                            );
                        }
                    }
                    let t_dst = &mut tile_buf[c * dh..(c + 1) * dh];
                    for (dy, &sx) in self.sx_lut.iter().enumerate() {
                        t_dst[dy] = self.row_buf[sx];
                    }
                }
                for dy in 0..dh {
                    let d_row = &mut dst[dy * dw + dx0..dy * dw + dx0 + cols];
                    for c in 0..cols {
                        d_row[c] = tile_buf[c * dh + dy];
                    }
                }
                dx0 += cols;
            }
            return;
        }

        self.prepare(fw, fh, dw, dh);
        let mut prev_sy = usize::MAX;
        for dy in 0..dh {
            let sy = self.sy_lut[dy];
            let d_off = dy * dw;
            if sy == prev_sy && dy > 0 {
                dst.copy_within((d_off - dw)..d_off, d_off);
                continue;
            }
            prev_sy = sy;
            let y_off = (cy + sy) * ys + cx;
            let uv_off = ((cy + sy) >> 1) * uvs + uv_cx;
            if y_off + fw > y_plane.len() || uv_off + uv_row_bytes > uv_plane.len() {
                continue;
            }
            if dw == fw {
                nv12_row_to_xrgb(
                    &y_plane[y_off..y_off + fw],
                    &uv_plane[uv_off..uv_off + uv_row_bytes],
                    fw,
                    geom.bt709,
                    &mut dst[d_off..d_off + dw],
                );
            } else {
                nv12_row_to_xrgb(
                    &y_plane[y_off..y_off + fw],
                    &uv_plane[uv_off..uv_off + uv_row_bytes],
                    fw,
                    geom.bt709,
                    &mut self.row_buf[..fw],
                );
                let drow = &mut dst[d_off..d_off + dw];
                for (dpx, &sx) in drow.iter_mut().zip(self.sx_lut.iter()) {
                    *dpx = self.row_buf[sx];
                }
            }
        }
    }
}

fn nv12_to_thumb_xrgb(
    y_plane: &[u8],
    uv_plane: &[u8],
    geom: &CaptureGeom,
    max_dim: usize,
    crop_square: bool,
) -> (Vec<u32>, usize, usize) {
    let fw = geom.crop_w as usize;
    let fh = geom.crop_h as usize;
    if fw == 0 || fh == 0 {
        return (Vec::new(), 0, 0);
    }
    let (cx0, cy0, cw, ch) = if crop_square {
        let side = fw.min(fh);
        (
            geom.crop_x as usize + (fw - side) / 2,
            geom.crop_y as usize + (fh - side) / 2,
            side,
            side,
        )
    } else {
        (geom.crop_x as usize, geom.crop_y as usize, fw, fh)
    };
    let max_side = cw.max(ch).max(1);
    let (dw, dh) = if max_side > max_dim {
        ((cw * max_dim / max_side).max(1), (ch * max_dim / max_side).max(1))
    } else {
        (cw, ch)
    };
    let sub_geom = CaptureGeom {
        crop_x: cx0 as u32,
        crop_y: cy0 as u32,
        crop_w: cw as u32,
        crop_h: ch as u32,
        ..*geom
    };
    let mut sc = YuvScaler::new();
    let mut dst = Vec::new();
    sc.convert_nv12(y_plane, uv_plane, &sub_geom, dw, dh, false, &mut dst);
    (dst, dw, dh)
}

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

/// Rapidly probe container, codec, dimensions, and duration via pure-Rust header demux.
pub fn probe_video_info(path: &Path) -> Option<VideoTrackInfo> {
    VideoDemuxer::probe(path).ok()
}

/// Probe duration (seconds) of any MP4/MOV/MKV/WebM file rapidly via header only.
pub fn probe_video_duration_secs(path: &Path) -> u64 {
    VideoDemuxer::probe(path)
        .map(|i| i.dur_ms / 1000)
        .unwrap_or(0)
}

/// Decode the first keyframe of an MP4/MOV/MKV/WebM video (H.264 / H.265 / VP9) into a JPEG
/// thumbnail plus metadata `(jpeg_bytes, width, height, duration_secs)`.
/// Prefers V4L2 hardware decode (handles H.265/VP9/4K rapidly), falls back to `openh264` for H.264.
pub fn extract_video_thumb(
    path: &Path,
    max_dim: u32,
    crop_square: bool,
) -> Result<(Vec<u8>, u32, u32, u64), String> {
    let mut demux = VideoDemuxer::open(path)?;
    let info = demux.info().clone();
    let duration_secs = info.dur_ms / 1000;
    let target_max = max_dim.clamp(120, 1080) as usize; // D14-exempt: generic full-HD cap
    let mut pkt = Vec::with_capacity(64 * 1024);

    // Path 1: V4L2 Stateful M2M hardware decode (supports H.264, H.265, VP9!)
    if let Ok(mut hw) = V4l2Decoder::open(info.codec, info.width, info.height, info.bt709) {
        let mut fed = 0usize;
        let deadline = Instant::now() + Duration::from_millis(1200);
        while Instant::now() < deadline {
            if fed < 16 {
                match demux.next_sample(&mut pkt) {
                    Ok(Some((pts, _))) => {
                        if !pkt.is_empty() {
                            if hw.queue_packet(&pkt, pts).unwrap_or(false) {
                                fed += 1;
                            }
                        }
                    }
                    Ok(None) => {
                        hw.begin_drain();
                        fed = 16;
                    }
                    Err(_) => break,
                }
            } else {
                hw.begin_drain();
            }
            if let Ok(Some(frame)) = hw.try_dequeue_frame() {
                if let Some((y_p, uv_p)) = hw.capture_nv12_slices(frame.buf_idx) {
                    let (scaled, dw, dh) =
                        nv12_to_thumb_xrgb(y_p, uv_p, &frame.geom, target_max, crop_square);
                    let _ = hw.recycle_frame(frame.buf_idx);
                    if dw > 0 && dh > 0 {
                        let jpg = aginx_img::encode_xrgb_jpeg(&scaled, dw as u32, dh as u32, dw, 82)
                            .ok_or_else(|| "视频封面 JPEG 编码失败".to_string())?;
                        return Ok((jpg, dw as u32, dh as u32, duration_secs));
                    }
                }
                let _ = hw.recycle_frame(frame.buf_idx);
            }
            hw.poll_wait(15);
        }
        // Re-open demuxer from start before trying software fallback
        demux = VideoDemuxer::open(path)?;
    }

    // Path 2: Software H.264 fallback via openh264
    if info.codec != VideoCodec::H264 {
        return Err(format!("当前设备未开启 {} 硬解，暂无法生成封面", info.codec.label()));
    }
    let mut dec = new_h264_decoder().map_err(|e| format!("初始化 H.264 解码器失败：{e}"))?;
    if !info.codec_config_annexb.is_empty() {
        let _ = dec.decode(&info.codec_config_annexb);
    }
    for _ in 0..24 {
        let Ok(Some(_)) = demux.next_sample(&mut pkt) else {
            break;
        };
        if pkt.is_empty() {
            continue;
        }
        if let Ok(Some(yuv)) = dec.decode(&pkt) {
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
    Err("未能从视频前 24 帧解出有效画面".into())
}

// ============================================================================
// Fullscreen Native DRM Video Player (`Mode::VideoPlayer(VideoSession)`)
// ============================================================================

#[derive(Clone, Copy)]
struct HwFrameSlot {
    generation: u64,
    buf_idx: u32,
    y_dmabuf_fd: RawFd,
    uv_dmabuf_fd: RawFd,
    geom: CaptureGeom,
}

struct VideoFrameState {
    // Tier 2 / Tier 3 CPU/NEON XRGB8888 frame path
    frame_w: usize,
    frame_h: usize,
    ox: usize,
    oy: usize,
    pixels: Vec<u32>,
    has_new_frame: bool,
    // Tier 1 Zero-Copy V4L2 -> DRM Atomic NV12 frame path
    hw_frame: Option<HwFrameSlot>,
    recycle_queue: Vec<(u64, u32)>,
    // On-demand snapshot pixels for `/run/aginx-term.dump` while in Zero-Copy mode
    snapshot_target: Option<(u64, u32, CaptureGeom)>,
    snapshot_pixels: Vec<u32>,
    snapshot_w: usize,
    snapshot_h: usize,
    snapshot_ox: usize,
    snapshot_oy: usize,
    snapshot_ready: bool,
    // Status & telemetry
    backend_tag: String,
    loading_msg: Option<String>,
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

#[derive(Debug, Clone)]
enum VideoSource {
    LocalFile(PathBuf),
    HttpStream {
        url: String,
        kind: String, // "http_range" | "hls"
        headers: Vec<(String, String)>,
    },
}

pub enum VideoTouchOutcome {
    Redraw,
    Close,
}

/// Interactive fullscreen MP4/MKV/HLS H.264/H.265/VP9 player with Zero-Copy V4L2 -> DRM Atomic
/// NV12 overlay scanout, transparent ARGB8888 HUD, Audio Master Clock A/V sync, and 90° rotation.
pub struct VideoSession {
    pub path: PathBuf,
    pub title: String,
    pub return_app: Option<(String, String)>,
    pub web_track: Option<(String, String, String)>, // (page_url, ep_url, ep_title)
    is_hls_stream: bool,
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    restart_seq: Arc<AtomicU64>,
    seek_target_ms: Arc<AtomicU64>,
    rotate_90_flag: Arc<AtomicBool>,
    zero_copy_flag: Arc<AtomicBool>,
    snapshot_req_flag: Arc<AtomicBool>,
    drm_can_nv12: bool,
    drm_can_hw_rot90: bool,
    state: Arc<Mutex<VideoFrameState>>,
    wake: Option<Arc<WakePipe>>,
    audio: Arc<Mutex<Option<AudioPlayer>>>,
    audio_clock: Arc<Mutex<Option<AudioClock>>>,
    handle: Option<JoinHandle<()>>,
    // Tier 1 Zero-Copy DRM state (main thread only)
    imported_nv12: Vec<(u64, u32, ImportedNv12Fb)>,
    active_hw_frame: Option<HwFrameSlot>,
    prev_hw_frame: Option<(u64, u32)>,
    zero_copy_live: bool,
    last_hud_key: (bool, bool, u64, u64, bool, bool, bool, Option<u8>),
    // Tier 2 / Tier 3 local front copy
    local_frame: Vec<u32>,
    frame_w: usize,
    frame_h: usize,
    frame_ox: usize,
    frame_oy: usize,
    backend_tag: String,
    loading_msg: Option<String>,
    pos_ms: u64,
    dur_ms: u64,
    ended: bool,
    error: Option<String>,
    // Cached RAM overlay strips
    top_strip: Vec<u32>,
    dock_strip: Vec<u32>,
    vol_strip: Vec<u32>,
    clear_bars_left: u8,
    hud_visible: bool,
    hud_shown_at: Instant,
    vol_hud: Option<(u8, Instant)>,
    touch_down_xy: Option<(usize, usize)>,
    vol_drag_active: bool,
    vol_drag_start_vol: i16,
    vol_drag_accum_y: isize,
    capsule: CapsuleGeom,
    play_rect: Rect,
    rew_rect: Rect,
    fwd_rect: Rect,
    rot_rect: Rect,
    mute_rect: Rect,
    bar_hit_rect: Rect,
    // Live playback telemetry
    stats_since: Instant,
    stats_rendered: u64,
    stats_render_ns: u64,
    stats_prev_dec_ns: u64,
    stats_prev_yuv_ns: u64,
    stats_prev_dec_frames: u64,
    stats_prev_dropped: u64,
}

/// Determine whether the V4L2 decode loop and DRM presentation should use Tier-1 Zero-Copy
/// NV12 overlay vs. Tier-2 NEON CPU compositing, and synchronize `zero_copy_flag` immediately
/// so toggling screen recording (`force_cpu_path`) or software 90° rotation never strands
/// `present()` discarding `hw_frame`s while `local_frame` stays empty on "正在启动硬件解码…".
fn sync_zero_copy_mode(
    zero_copy_flag: &AtomicBool,
    drm_can_nv12: bool,
    drm_can_hw_rot90: bool,
    rotate_90: bool,
    force_cpu_path: bool,
) -> bool {
    let want_zc = !force_cpu_path && drm_can_nv12 && (!rotate_90 || drm_can_hw_rot90);
    if zero_copy_flag.load(Ordering::Acquire) != want_zc {
        zero_copy_flag.store(want_zc, Ordering::Release);
    }
    want_zc
}

impl VideoSession {
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        path: PathBuf,
        title: String,
        return_app: Option<(String, String)>,
        screen_w: usize,
        screen_h: usize,
        drm_can_nv12: bool,
        drm_can_hw_rot90: bool,
    ) -> Result<Self, String> {
        if !path.is_file() {
            return Err(format!("视频不存在：{}", path.display()));
        }
        let info = VideoDemuxer::probe(&path).ok();
        let dur_ms = info.as_ref().map(|i| i.dur_ms).unwrap_or(0);
        let init_tag = info
            .as_ref()
            .map(|i| i.codec.label().to_string())
            .unwrap_or_default();
        Self::open_internal(
            VideoSource::LocalFile(path),
            title,
            return_app,
            None,
            0,
            dur_ms,
            init_tag,
            None,
            screen_w,
            screen_h,
            drm_can_nv12,
            drm_can_hw_rot90,
        )
    }

    /// Open an online HTTP Range (`MP4`/`MKV`/`WebM`) or HLS (`.m3u8`) video stream with zero
    /// UI-thread blocking — connects & buffers on the background decode thread while showing a
    /// live loading indicator, then hands off straight to V4L2 + DRM Atomic NV12 Zero-Copy.
    #[allow(clippy::too_many_arguments)]
    pub fn open_stream(
        url: String,
        kind: String,
        headers: Vec<(String, String)>,
        title: String,
        return_app: Option<(String, String)>,
        web_track: Option<(String, String, String)>,
        resume_ms: u64,
        screen_w: usize,
        screen_h: usize,
        drm_can_nv12: bool,
        drm_can_hw_rot90: bool,
    ) -> Result<Self, String> {
        let u = url.trim().to_string();
        if !u.starts_with("http://") && !u.starts_with("https://") {
            return Err("无效的在线视频流地址".into());
        }
        let init_tag = if kind == "hls" { "HLS" } else { "在线" }.to_string();
        Self::open_internal(
            VideoSource::HttpStream { url: u, kind, headers },
            title,
            return_app,
            web_track,
            resume_ms,
            0,
            init_tag,
            Some("正在连接在线视频流…".into()),
            screen_w,
            screen_h,
            drm_can_nv12,
            drm_can_hw_rot90,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn open_internal(
        source: VideoSource,
        title: String,
        return_app: Option<(String, String)>,
        web_track: Option<(String, String, String)>,
        resume_ms: u64,
        dur_ms: u64,
        init_tag: String,
        loading_msg: Option<String>,
        screen_w: usize,
        screen_h: usize,
        drm_can_nv12: bool,
        drm_can_hw_rot90: bool,
    ) -> Result<Self, String> {
        bg_audio_stop();
        let path = match &source {
            VideoSource::LocalFile(p) => p.clone(),
            VideoSource::HttpStream { url, .. } => PathBuf::from(url),
        };
        let is_hls_stream = matches!(&source, VideoSource::HttpStream { kind, .. } if kind == "hls");
        let stop_flag = Arc::new(AtomicBool::new(false));
        let paused_flag = Arc::new(AtomicBool::new(false));
        let restart_seq = Arc::new(AtomicU64::new(0));
        let seek_target_ms = Arc::new(AtomicU64::new(resume_ms));
        let rotate_90_flag = Arc::new(AtomicBool::new(false));
        let zero_copy_flag = Arc::new(AtomicBool::new(drm_can_nv12));
        let snapshot_req_flag = Arc::new(AtomicBool::new(false));
        let wake = WakePipe::new().map(Arc::new);
        let state = Arc::new(Mutex::new(VideoFrameState {
            frame_w: 0,
            frame_h: 0,
            ox: 0,
            oy: 0,
            pixels: Vec::new(),
            has_new_frame: false,
            hw_frame: None,
            recycle_queue: Vec::new(),
            snapshot_target: None,
            snapshot_pixels: Vec::new(),
            snapshot_w: 0,
            snapshot_h: 0,
            snapshot_ox: 0,
            snapshot_oy: 0,
            snapshot_ready: false,
            backend_tag: init_tag.clone(),
            loading_msg: loading_msg.clone(),
            pos_ms: resume_ms,
            dur_ms,
            ended: false,
            error: None,
            dirty: true,
            stat_dec_ns: 0,
            stat_yuv_ns: 0,
            stat_dec_frames: 0,
            stat_dropped: 0,
        }));

        let (audio_slot, audio_clock) = match &source {
            VideoSource::LocalFile(p) => {
                let a = AudioPlayer::start(p, &title, current_media_vol());
                if resume_ms > 0 {
                    a.seek(resume_ms);
                }
                let clk = a.clock_handle();
                (
                    Arc::new(Mutex::new(Some(a))),
                    Arc::new(Mutex::new(Some(clk))),
                )
            }
            VideoSource::HttpStream { .. } => (
                Arc::new(Mutex::new(None)),
                Arc::new(Mutex::new(None)),
            ),
        };

        let title_c = title.clone();
        let stop_c = Arc::clone(&stop_flag);
        let pause_c = Arc::clone(&paused_flag);
        let restart_c = Arc::clone(&restart_seq);
        let seek_c = Arc::clone(&seek_target_ms);
        let rot_c = Arc::clone(&rotate_90_flag);
        let zc_c = Arc::clone(&zero_copy_flag);
        let snap_c = Arc::clone(&snapshot_req_flag);
        let st_c = Arc::clone(&state);
        let wake_c = wake.clone();
        let audio_c = Arc::clone(&audio_slot);
        let clock_c = Arc::clone(&audio_clock);

        let handle = std::thread::Builder::new()
            .name("baize-video".into())
            .spawn(move || {
                run_video_decode_thread(
                    source,
                    &title_c,
                    screen_w,
                    screen_h,
                    &stop_c,
                    &pause_c,
                    &restart_c,
                    &seek_c,
                    &rot_c,
                    &zc_c,
                    &snap_c,
                    &audio_c,
                    &clock_c,
                    &st_c,
                    wake_c.as_deref(),
                );
            })
            .map_err(|e| format!("启动视频解码线程失败：{e}"))?;

        let now = Instant::now();

        Ok(Self {
            path,
            title,
            return_app,
            web_track,
            is_hls_stream,
            stop_flag,
            paused_flag,
            restart_seq,
            seek_target_ms,
            rotate_90_flag,
            zero_copy_flag,
            snapshot_req_flag,
            drm_can_nv12,
            drm_can_hw_rot90,
            state,
            wake,
            audio: audio_slot,
            audio_clock,
            handle: Some(handle),
            imported_nv12: Vec::new(),
            active_hw_frame: None,
            prev_hw_frame: None,
            zero_copy_live: false,
            last_hud_key: (false, false, u64::MAX, 0, false, false, false, None),
            local_frame: Vec::new(),
            frame_w: 0,
            frame_h: 0,
            frame_ox: 0,
            frame_oy: 0,
            backend_tag: init_tag,
            loading_msg,
            pos_ms: resume_ms,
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
            touch_down_xy: None,
            vol_drag_active: false,
            vol_drag_start_vol: current_media_vol() as i16,
            vol_drag_accum_y: 0,
            capsule: CapsuleGeom::default(),
            play_rect: Rect::default(),
            rew_rect: Rect::default(),
            fwd_rect: Rect::default(),
            rot_rect: Rect::default(),
            mute_rect: Rect::default(),
            bar_hit_rect: Rect::default(),
            stats_since: now,
            stats_rendered: 0,
            stats_render_ns: 0,
            stats_prev_dec_ns: 0,
            stats_prev_yuv_ns: 0,
            stats_prev_dec_frames: 0,
            stats_prev_dropped: 0,
        })
    }

    pub fn watch_progress(&self) -> (u64, u64) {
        if let Ok(st) = self.state.lock() {
            (st.pos_ms, st.dur_ms)
        } else {
            (self.pos_ms, self.dur_ms)
        }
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

    pub fn is_zero_copy_live(&self) -> bool {
        self.zero_copy_live
    }

    /// True only while video is actively playing (not paused, not ended, not errored) so the
    /// phone stays awake during cinema playback yet still auto-blanks if paused/finished idle.
    pub fn is_actively_playing(&self) -> bool {
        !self.paused_flag.load(Ordering::Relaxed) && !self.ended && self.error.is_none()
    }

    pub fn set_volume(&mut self, vol: u8) {
        let clamped = persist_media_vol(vol);
        if let Ok(g) = self.audio.lock()
            && let Some(ref a) = *g
        {
            a.set_volume(clamped);
        }
        self.vol_hud = Some((clamped, Instant::now() + Duration::from_millis(1800)));
        if let Ok(mut st) = self.state.lock() {
            st.dirty = true;
        }
        if let Some(ref w) = self.wake {
            w.notify();
        }
    }

    pub fn handle_touch_down(&mut self, x: usize, y: usize) {
        self.touch_down_xy = Some((x, y));
        self.vol_drag_active = false;
        self.vol_drag_start_vol = current_media_vol() as i16;
        self.vol_drag_accum_y = 0;
    }

    /// Right-half vertical touch drag smoothly adjusts volume (`0..=72`):
    /// swiping upward (`dy < 0`) raises volume, downward (`dy > 0`) lowers volume.
    pub fn handle_touch_drag(&mut self, dy: isize, dx: isize, w: usize, h: usize) -> bool {
        let Some((sx, sy)) = self.touch_down_xy else {
            return false;
        };
        if !self.vol_drag_active {
            let in_right_zone = sx >= w / 2
                && !self.capsule.rect.contains(sx, sy)
                && !(self.hud_visible && self.bar_hit_rect.contains(sx, sy));
            if !in_right_zone || dy.abs() < dx.abs() || dy == 0 {
                return false;
            }
            self.vol_drag_active = true;
        }
        self.vol_drag_accum_y = self.vol_drag_accum_y.saturating_add(dy);
        let span = ((h * 55) / 100).max(240) as f32;
        let delta = ((-self.vol_drag_accum_y as f32) * (MEDIA_VOL_MAX as f32) / span).round() as i16;
        let next = (self.vol_drag_start_vol + delta).clamp(0, MEDIA_VOL_MAX as i16) as u8;
        self.set_volume(next);
        true
    }

    pub fn handle_touch_up(&mut self) {
        self.touch_down_xy = None;
        self.vol_drag_active = false;
        self.vol_drag_accum_y = 0;
    }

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
        if let Ok(g) = self.audio.lock()
            && let Some(ref a) = *g
        {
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

    pub fn toggle_rotate(&mut self) {
        let next = !self.rotate_90_flag.load(Ordering::Relaxed);
        self.rotate_90_flag.store(next, Ordering::Release);
        // Zero-Copy stays enabled during 90° rotation ONLY if the hardware NV12 plane supports it;
        // otherwise seamlessly switch to Tier-2 V4L2 HW decode + NEON 90° rotated fullscreen!
        let allow_zc = self.drm_can_nv12 && (!next || self.drm_can_hw_rot90);
        self.zero_copy_flag.store(allow_zc, Ordering::Release);
        self.clear_bars_left = 2;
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
        self.seek_to(0);
    }

    pub fn seek_to(&mut self, target_ms: u64) {
        let clamped = if self.dur_ms > 0 {
            target_ms.min(self.dur_ms.saturating_sub(200))
        } else {
            target_ms
        };
        let was_ended = self.state.lock().map(|s| s.ended).unwrap_or(self.ended);
        self.paused_flag.store(false, Ordering::Relaxed);
        self.seek_target_ms.store(clamped, Ordering::Release);
        if !self.is_hls_stream {
            if let Ok(mut g) = self.audio.lock() {
                if (was_ended || g.is_none()) && self.path.is_file() {
                    if let Some(mut old) = g.take() {
                        old.stop();
                    }
                    let a = AudioPlayer::start(&self.path, &self.title, current_media_vol());
                    if clamped > 0 {
                        a.seek(clamped);
                    }
                    if let Ok(mut clk) = self.audio_clock.lock() {
                        *clk = Some(a.clock_handle());
                    }
                    *g = Some(a);
                } else if let Some(ref a) = *g {
                    a.set_paused(false);
                    a.seek(clamped);
                }
            }
        } else if let Ok(g) = self.audio.lock()
            && let Some(ref a) = *g
        {
            a.set_paused(false);
        }
        self.restart_seq.fetch_add(1, Ordering::Release);
        self.pos_ms = clamped;
        self.ended = false;
        self.hud_visible = true;
        self.hud_shown_at = Instant::now();
        self.clear_bars_left = 2;
        if let Ok(mut st) = self.state.lock() {
            st.ended = false;
            st.pos_ms = clamped;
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
        if self.hud_visible && self.dur_ms > 0 && self.bar_hit_rect.contains(x, y) {
            let rel = x.saturating_sub(self.bar_hit_rect.x) as f64
                / self.bar_hit_rect.w.max(1) as f64;
            let target_ms = ((rel.clamp(0.0, 1.0)) * self.dur_ms as f64).round() as u64;
            self.seek_to(target_ms);
            return VideoTouchOutcome::Redraw;
        }
        if self.hud_visible && self.play_rect.contains(x, y) {
            self.toggle_pause();
            return VideoTouchOutcome::Redraw;
        }
        if self.hud_visible && self.rew_rect.contains(x, y) {
            self.seek_to(self.pos_ms.saturating_sub(10_000));
            return VideoTouchOutcome::Redraw;
        }
        if self.hud_visible && self.fwd_rect.contains(x, y) {
            self.seek_to(self.pos_ms.saturating_add(10_000));
            return VideoTouchOutcome::Redraw;
        }
        if self.hud_visible && self.rot_rect.contains(x, y) {
            self.toggle_rotate();
            return VideoTouchOutcome::Redraw;
        }
        if self.hud_visible && self.mute_rect.contains(x, y) {
            if let Ok(g) = self.audio.lock()
                && let Some(ref a) = *g
            {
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

    /// Release all DRM overlay planes & imported NV12 DMA-BUF handles before leaving `VideoPlayer`.
    pub fn release_drm_resources(&mut self, drm: &mut Drm) {
        drm.disable_video_overlays();
        self.zero_copy_live = false;
        let to_free: Vec<ImportedNv12Fb> = self.imported_nv12.drain(..).map(|(_, _, fb)| fb).collect();
        for fb in to_free {
            drm.destroy_nv12_dmabuf(fb);
        }
        if let Ok(mut st) = self.state.lock() {
            if let Some(h) = self.active_hw_frame.take() {
                st.recycle_queue.push((h.generation, h.buf_idx));
            }
            if let Some(p) = self.prev_hw_frame.take() {
                st.recycle_queue.push(p);
            }
        }
    }

    fn get_or_import_nv12(&mut self, drm: &mut Drm, slot: &HwFrameSlot) -> Result<u32, String> {
        // Evict stale generations if V4L2 reallocated capture buffers
        if self.imported_nv12.iter().any(|(g, _, _)| *g != slot.generation) {
            let stale: Vec<ImportedNv12Fb> = self
                .imported_nv12
                .drain(..)
                .map(|(_, _, fb)| fb)
                .collect();
            for fb in stale {
                drm.destroy_nv12_dmabuf(fb);
            }
        }
        if let Some((_, _, fb)) = self
            .imported_nv12
            .iter()
            .find(|(g, i, _)| *g == slot.generation && *i == slot.buf_idx)
        {
            return Ok(fb.fb_id);
        }
        let fb = drm.import_nv12_dmabuf(
            slot.y_dmabuf_fd,
            slot.uv_dmabuf_fd,
            slot.geom.coded_w,
            slot.geom.coded_h,
            slot.geom.y_stride,
            slot.geom.uv_offset,
            slot.geom.uv_stride,
        )?;
        let fb_id = fb.fb_id;
        self.imported_nv12.push((slot.generation, slot.buf_idx, fb));
        Ok(fb_id)
    }

    /// Unified presentation entry point called by `main.rs`:
    /// - Returns `true` when presented via **Tier-1 Zero-Copy DRM Atomic NV12 Overlay** (caller
    ///   skips `drm.present()`).
    /// - Returns `false` when painted into `drm.back_buf()` via Tier-2 (V4L2 NEON / 90° rotated)
    ///   or Tier-3 (`openh264` SW) (caller proceeds with `drm.present()`).
    pub fn present(
        &mut self,
        drm: &mut Drm,
        w: usize,
        h: usize,
        font: &[[u8; 8]; 128],
        force_cpu_path: bool,
    ) -> bool {
        let t0 = Instant::now();
        let rotate_90 = self.rotate_90_flag.load(Ordering::Acquire);
        let want_zc = sync_zero_copy_mode(
            &self.zero_copy_flag,
            self.drm_can_nv12,
            self.drm_can_hw_rot90,
            rotate_90,
            force_cpu_path,
        );

        // Pull latest shared metadata & pending Tier-1 / Tier-2 frames under a <1µs lock
        let mut new_hw: Option<HwFrameSlot> = None;
        if let Ok(mut st) = self.state.lock() {
            if let Some(hw) = st.hw_frame.take() {
                new_hw = Some(hw);
            }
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
            if !st.backend_tag.is_empty() {
                self.backend_tag = st.backend_tag.clone();
            }
            self.loading_msg = st.loading_msg.clone();
            if st.ended && !self.ended {
                self.hud_visible = true;
            }
            self.ended = st.ended;
            self.error = st.error.clone();
        }

        // ---- Tier-1 Zero-Copy DRM Atomic NV12 Overlay Path ----
        if want_zc && self.error.is_none() {
            if let Some(hw) = new_hw {
                // Recycle the frame from 2 flips ago now that DRM finished previous flip
                drm.finish_pending_flip();
                if let Some(old_prev) = self.prev_hw_frame.take()
                    && let Ok(mut st) = self.state.lock()
                {
                    st.recycle_queue.push(old_prev);
                }
                if let Some(cur) = self.active_hw_frame.take() {
                    self.prev_hw_frame = Some((cur.generation, cur.buf_idx));
                }
                self.active_hw_frame = Some(hw);
            }

            if let Some(slot) = self.active_hw_frame {
                match self.get_or_import_nv12(drm, &slot) {
                    Ok(fb_id) => {
                        let (src_w, src_h) = (slot.geom.crop_w as usize, slot.geom.crop_h as usize);
                        let (logical_w, logical_h) = if rotate_90 {
                            (src_h, src_w)
                        } else {
                            (src_w, src_h)
                        };
                        let (dw, dh, ox, oy) = aspect_fit(logical_w, logical_h, w, h);
                        let hud_any = self.hud_visible || self.vol_hud.is_some();
                        let paused = self.paused_flag.load(Ordering::Relaxed);
                        let muted = self
                            .audio
                            .lock()
                            .ok()
                            .and_then(|g| g.as_ref().map(|a| a.is_muted()))
                            .unwrap_or(false);
                        let hud_key = (
                            self.hud_visible,
                            self.vol_hud.is_some(),
                            self.pos_ms / 1000,
                            self.dur_ms / 1000,
                            paused,
                            muted,
                            rotate_90,
                            self.vol_hud.map(|(v, _)| v),
                        );
                        let need_hud_redraw =
                            hud_any && (!self.zero_copy_live || hud_key != self.last_hud_key);
                        if need_hud_redraw {
                            if let Some((hud_buf, hud_pitch)) = drm.hud_back_buf() {
                                self.render_hud_argb(hud_buf, hud_pitch, w, h, font);
                                self.last_hud_key = hud_key;
                            }
                        } else if !hud_any {
                            // Keep capsule hit-box valid even when bottom dock auto-hides, and
                            // draw ONLY the tiny top-right capsule on HUD plane so user can always exit!
                            let cap_key = (false, false, 0, 0, false, false, rotate_90, None);
                            if !self.zero_copy_live || self.last_hud_key != cap_key {
                                if let Some((hud_buf, hud_pitch)) = drm.hud_back_buf() {
                                    self.render_hud_argb(hud_buf, hud_pitch, w, h, font);
                                    self.last_hud_key = cap_key;
                                }
                            }
                        }
                        let flip_hud = need_hud_redraw
                            || (!hud_any && !self.zero_copy_live)
                            || (!hud_any && self.last_hud_key == (false, false, 0, 0, false, false, rotate_90, None));
                        // Always keep HUD plane enabled (transparent everywhere except capsule/dock)
                        // so top-right WeChat close capsule stays visible at zero bandwidth cost.
                        match drm.present_video_overlay(
                            fb_id,
                            slot.geom.crop_x,
                            slot.geom.crop_y,
                            slot.geom.crop_w,
                            slot.geom.crop_h,
                            ox as u32,
                            oy as u32,
                            dw as u32,
                            dh as u32,
                            slot.geom.bt709,
                            rotate_90,
                            true,
                            flip_hud,
                        ) {
                            Ok(()) => {
                                self.zero_copy_live = true;
                                self.stats_rendered += 1;
                                self.stats_render_ns += t0.elapsed().as_nanos() as u64;
                                self.maybe_log_stats(false);
                                return true;
                            }
                            Err(e) => {
                                if rotate_90 && self.drm_can_hw_rot90 {
                                    eprintln!("aginx-term: HW rotate-90 NV12 overlay refused ({e}), falling back to NEON for landscape only");
                                    self.drm_can_hw_rot90 = false;
                                    self.zero_copy_flag.store(false, Ordering::Release);
                                    drm.disable_video_overlays();
                                    self.zero_copy_live = false;
                                    self.clear_bars_left = 2;
                                } else {
                                    eprintln!("aginx-term: Zero-Copy NV12 overlay refused ({e}), falling back to NEON");
                                    self.zero_copy_flag.store(false, Ordering::Release);
                                    self.drm_can_nv12 = false;
                                    self.release_drm_resources(drm);
                                }
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("aginx-term: NV12 DMA-BUF import failed ({e}), falling back to NEON");
                        self.zero_copy_flag.store(false, Ordering::Release);
                        self.drm_can_nv12 = false;
                        self.release_drm_resources(drm);
                    }
                }
            } else {
                // Waiting for first V4L2 frame: keep screen dark until first frame arrives
                let pitch = drm.pitch_px();
                self.render_cpu_frame(drm.back_buf(), pitch, w, h, font);
                return false;
            }
        } else {
            // Recycle any stray hw_frame if we switched out of Zero-Copy (e.g., 90° rotate or recorder)
            if let Some(hw) = new_hw
                && let Ok(mut st) = self.state.lock()
            {
                st.recycle_queue.push((hw.generation, hw.buf_idx));
            }
            if self.zero_copy_live {
                self.release_drm_resources(drm);
                self.clear_bars_left = 2;
            }
        }

        // ---- Tier-2 (V4L2 NV12 -> NEON) / Tier-3 (SW openh264) Scanout Path ----
        let pitch = drm.pitch_px();
        self.render_cpu_frame(drm.back_buf(), pitch, w, h, font);
        self.stats_rendered += 1;
        self.stats_render_ns += t0.elapsed().as_nanos() as u64;
        self.maybe_log_stats(false);
        false
    }

    /// Capture the currently displayed video frame + HUD into an XRGB8888 buffer for
    /// `/run/aginx-term.dump`, even while Zero-Copy DRM Atomic NV12 overlay is active.
    pub fn dump_snapshot_to(
        &mut self,
        dst: &mut [u32],
        pitch: usize,
        w: usize,
        h: usize,
        font: &[[u8; 8]; 128],
    ) -> bool {
        if !self.zero_copy_live {
            return false;
        }
        // Pin the exact CAPTURE buffer currently scanned out on DRM plane-1; since the main
        // thread owns recycling of `active_hw_frame`, Venus cannot overwrite it while we snapshot.
        let active_target = self
            .active_hw_frame
            .map(|s| (s.generation, s.buf_idx, s.geom));
        if let Ok(mut st) = self.state.lock() {
            st.snapshot_ready = false;
            st.snapshot_target = active_target;
        }
        self.snapshot_req_flag.store(true, Ordering::Release);
        let deadline = Instant::now() + Duration::from_millis(350);
        while Instant::now() < deadline {
            if let Ok(mut st) = self.state.lock()
                && st.snapshot_ready
            {
                std::mem::swap(&mut self.local_frame, &mut st.snapshot_pixels);
                self.frame_w = st.snapshot_w;
                self.frame_h = st.snapshot_h;
                self.frame_ox = st.snapshot_ox;
                self.frame_oy = st.snapshot_oy;
                st.snapshot_ready = false;
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.clear_bars_left = 2;
        self.render_cpu_frame(dst, pitch, w, h, font);
        true
    }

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

    /// Copy a RAM strip rendered over black `0x0000_0000` into an `ARGB8888` pre-multiplied overlay
    /// buffer: exact `0x0000_0000` outside rounded panels, `0xD8` frosted dark glass on panel
    /// bodies, and `0xFF` opaque on bright buttons/text/progress bar.
    fn blit_strip_rect_argb(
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
        for sy in y0..y1 {
            let s_off = (sy - strip_y) * w;
            let d_off = sy * pitch;
            for sx in x0..x1 {
                let px = strip[s_off + sx] & 0x00FF_FFFF;
                let max_c = ((px >> 16) & 0xFF).max((px >> 8) & 0xFF).max(px & 0xFF);
                let argb = if max_c == 0 {
                    0
                } else if max_c > 0xD8 {
                    0xFF00_0000 | px
                } else {
                    0xD800_0000 | px
                };
                pix[d_off + sx] = argb;
            }
        }
    }

    fn render_hud_argb(
        &mut self,
        hud_buf: &mut [u32],
        pitch: usize,
        w: usize,
        h: usize,
        font: &[[u8; 8]; 128],
    ) {
        hud_buf.fill(0);
        self.render_hud_layers(hud_buf, pitch, w, h, font, true);
    }

    fn render_cpu_frame(
        &mut self,
        pix: &mut [u32],
        pitch: usize,
        w: usize,
        h: usize,
        font: &[[u8; 8]; 128],
    ) {
        let fw = self.frame_w;
        let fh = self.frame_h;
        let ox = self.frame_ox;
        let oy = self.frame_oy;
        let has_frame = fw > 0 && fh > 0 && self.local_frame.len() >= fw * fh;

        if !has_frame {
            fill_rect(pix, pitch, w, h, 0, 0, w as i32, h as i32, 0x0000_0000);
        } else if self.clear_bars_left > 0 {
            if oy > 0 {
                fill_rect(pix, pitch, w, h, 0, 0, w as i32, oy as i32, 0x0000_0000);
            }
            let bot_y = oy + fh;
            if bot_y < h {
                fill_rect(pix, pitch, w, h, 0, bot_y as i32, w as i32, (h - bot_y) as i32, 0x0000_0000);
            }
            if ox > 0 {
                fill_rect(pix, pitch, w, h, 0, oy as i32, ox as i32, fh as i32, 0x0000_0000);
            }
            let right_x = ox + fw;
            if right_x < w {
                fill_rect(pix, pitch, w, h, right_x as i32, oy as i32, (w - right_x) as i32, fh as i32, 0x0000_0000);
            }
            self.clear_bars_left -= 1;
        }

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

        let sf = crate::chrome::ui_scale(w, h);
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
        } else if !has_frame
            && let Some(ref msg) = self.loading_msg
        {
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                w as i32 / 2,
                h as i32 / 2,
                msg,
                28.0 * sf,
                0,
                true,
                0x0094_A3B8,
            );
        }

        self.render_hud_layers(pix, pitch, w, h, font, false);
    }

    fn render_hud_layers(
        &mut self,
        pix: &mut [u32],
        pitch: usize,
        w: usize,
        h: usize,
        font: &[[u8; 8]; 128],
        argb_overlay: bool,
    ) {
        let sf = crate::chrome::ui_scale(w, h);
        let bar_h = crate::diting_host::top_bar_height(w, h).min(h);
        if bar_h > 0 {
            let mut top_strip = std::mem::take(&mut self.top_strip);
            if argb_overlay {
                top_strip.resize(w * bar_h, 0);
                top_strip.fill(0);
            } else {
                self.seed_strip_from_frame(&mut top_strip, w, 0, bar_h);
            }
            self.capsule = draw_mini_capsule(&mut top_strip, w, w, bar_h, bar_h, sf, true);
            if argb_overlay {
                Self::blit_strip_rect_argb(pix, pitch, w, h, &top_strip, 0, self.capsule.rect);
            } else {
                Self::blit_strip_rect(pix, pitch, w, h, &top_strip, 0, self.capsule.rect);
            }
            self.top_strip = top_strip;
        }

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
                if argb_overlay {
                    vol_strip.resize(w * strip_h, 0);
                    vol_strip.fill(0);
                } else {
                    self.seed_strip_from_frame(&mut vol_strip, w, pill_r.y, strip_h);
                }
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
                let lbl = format!("音量 {}%", vol_display_pct(vol));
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
                        Rect { x: bar_x, y: bar_y, w: bar_w, h: bar_h_px },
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
                            Rect { x: bar_x, y: bar_y, w: fill_w, h: bar_h_px },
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
                if argb_overlay {
                    Self::blit_strip_rect_argb(pix, pitch, w, h, &vol_strip, pill_r.y, pill_r);
                } else {
                    Self::blit_strip_rect(pix, pitch, w, h, &vol_strip, pill_r.y, pill_r);
                }
                self.vol_strip = vol_strip;
            }
        }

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
                if argb_overlay {
                    dock_strip.resize(w * strip_h, 0);
                    dock_strip.fill(0);
                } else {
                    self.seed_strip_from_frame(&mut dock_strip, w, strip_y, strip_h);
                }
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

                let pad = (28.0 * sf) as usize;
                let time_s = if self.backend_tag.is_empty() {
                    format!("{} / {}", fmt_mmss(self.pos_ms), fmt_mmss(self.dur_ms))
                } else {
                    format!(
                        "{} · {} / {}",
                        self.backend_tag,
                        fmt_mmss(self.pos_ms),
                        fmt_mmss(self.dur_ms)
                    )
                };
                let tw = ui_measure(&time_s, 22.0 * sf, 0) as usize;
                ui_text(
                    &mut dock_strip,
                    w,
                    w,
                    strip_h,
                    font,
                    (local_dock.x + pad) as i32,
                    (22.0 * sf) as i32,
                    &self.title,
                    24.0 * sf,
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
                    22.0 * sf,
                    0,
                    false,
                    0x00AE_AEB2,
                );

                let bar_y = (66.0 * sf) as usize;
                let bar_w = local_dock.w.saturating_sub(pad * 2);
                let bar_rect = Rect {
                    x: local_dock.x + pad,
                    y: bar_y,
                    w: bar_w,
                    h: (10.0 * sf).round().max(6.0) as usize,
                };
                let bar_pad_y = (22.0 * sf) as usize;
                self.bar_hit_rect = Rect {
                    x: bar_rect.x,
                    y: (strip_y + bar_y).saturating_sub(bar_pad_y),
                    w: bar_rect.w,
                    h: bar_rect.h + bar_pad_y * 2,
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
                    fill_glass_rect(
                        &mut dock_strip,
                        w,
                        w,
                        strip_h,
                        Rect { x: bar_rect.x, y: bar_rect.y, w: fill_w, h: bar_rect.h },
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

                // Transport buttons: Play | -10s | +10s | 横屏/竖屏 | 声音开/已静音
                let btn_y_local = (92.0 * sf) as usize;
                let btn_h = (50.0 * sf) as usize;
                let play_w = (144.0 * sf) as usize;
                let seek_w = (96.0 * sf) as usize;
                let rot_w = (104.0 * sf) as usize;
                let mute_w = (120.0 * sf) as usize;
                let gap = (12.0 * sf) as usize;

                let play_local = Rect {
                    x: local_dock.x + pad,
                    y: btn_y_local,
                    w: play_w,
                    h: btn_h,
                };
                self.play_rect = Rect { x: play_local.x, y: strip_y + btn_y_local, w: play_w, h: btn_h };
                let paused = self.paused_flag.load(Ordering::Relaxed);
                let play_lbl = if self.ended {
                    "重播"
                } else if paused {
                    "继续"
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
                    (play_local.y as f32 + (btn_h as f32 - 23.0 * sf) * 0.42) as i32,
                    play_lbl,
                    23.0 * sf,
                    0,
                    true,
                    0x00FF_FFFF,
                );

                let rew_local = Rect { x: play_local.x + play_w + gap, y: btn_y_local, w: seek_w, h: btn_h };
                self.rew_rect = Rect { x: rew_local.x, y: strip_y + btn_y_local, w: seek_w, h: btn_h };
                let fwd_local = Rect { x: rew_local.x + seek_w + gap, y: btn_y_local, w: seek_w, h: btn_h };
                self.fwd_rect = Rect { x: fwd_local.x, y: strip_y + btn_y_local, w: seek_w, h: btn_h };

                let mute_local = Rect {
                    x: (local_dock.x + local_dock.w).saturating_sub(pad + mute_w),
                    y: btn_y_local,
                    w: mute_w,
                    h: btn_h,
                };
                self.mute_rect = Rect { x: mute_local.x, y: strip_y + btn_y_local, w: mute_w, h: btn_h };
                let rot_local = Rect {
                    x: mute_local.x.saturating_sub(gap + rot_w),
                    y: btn_y_local,
                    w: rot_w,
                    h: btn_h,
                };
                self.rot_rect = Rect { x: rot_local.x, y: strip_y + btn_y_local, w: rot_w, h: btn_h };

                let rot_on = self.rotate_90_flag.load(Ordering::Relaxed);
                let muted = self
                    .audio
                    .lock()
                    .ok()
                    .and_then(|g| g.as_ref().map(|a| a.is_muted()))
                    .unwrap_or(false);
                for (r, lbl, active) in [
                    (rew_local, "-10s", false),
                    (fwd_local, "+10s", false),
                    (rot_local, if rot_on { "竖屏" } else { "横屏" }, rot_on),
                    (mute_local, if muted { "已静音" } else { "声音开" }, false),
                ] {
                    let (bg0, bg1, brd) = if active {
                        (0x001D_4ED8, 0x0025_63EB, 0x0060_A5FA)
                    } else {
                        (0x002C_2F38, 0x0025_2830, 0x0045_4954)
                    };
                    fill_glass_rect(
                        &mut dock_strip,
                        w,
                        w,
                        strip_h,
                        r,
                        btn_h / 2,
                        bg0,
                        bg1,
                        brd,
                        brd,
                        255,
                        None,
                    );
                    ui_text_centered(
                        &mut dock_strip,
                        w,
                        w,
                        strip_h,
                        font,
                        (r.x + r.w / 2) as i32,
                        (r.y as f32 + (btn_h as f32 - 22.0 * sf) * 0.42) as i32,
                        lbl,
                        22.0 * sf,
                        0,
                        true,
                        0x00F5_F7FA,
                    );
                }

                if argb_overlay {
                    Self::blit_strip_rect_argb(pix, pitch, w, h, &dock_strip, strip_y, dock_r);
                } else {
                    Self::blit_strip_rect(pix, pitch, w, h, &dock_strip, strip_y, dock_r);
                }
                self.dock_strip = dock_strip;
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
            (st.stat_dec_ns, st.stat_yuv_ns, st.stat_dec_frames, st.stat_dropped)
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
        let av_diff_str = if let Ok(cg) = self.audio_clock.lock()
            && let Some(ref clk) = *cg
            && let Some(ams) = clk.clock_ms()
        {
            format!("{:+}ms", self.pos_ms as i64 - ams as i64)
        } else {
            "wall".into()
        };
        eprintln!(
            "aginx-term: video {} [{} zc={}] fps={:.1} dec={:.2}ms yuv={:.2}ms blit={:.2}ms drop={} av={}",
            self.path.file_name().and_then(|s| s.to_str()).unwrap_or("video"),
            self.backend_tag,
            self.zero_copy_live,
            fps,
            dec_ms,
            yuv_ms,
            ren_ms,
            d_drop,
            av_diff_str,
        );
        self.stats_since = Instant::now();
        self.stats_rendered = 0;
        self.stats_render_ns = 0;
        self.stats_prev_dec_ns = dec_ns;
        self.stats_prev_yuv_ns = yuv_ns;
        self.stats_prev_dec_frames = dec_frames;
        self.stats_prev_dropped = dropped;
    }
}

impl Drop for VideoSession {
    fn drop(&mut self) {
        self.maybe_log_stats(true);
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Ok(mut g) = self.audio.lock()
            && let Some(mut a) = g.take()
        {
            a.stop();
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

// ============================================================================
// Video Decode Benchmark (`aginx-term --bench-video <file> [max_frames]`)
// ============================================================================

/// Headless decode benchmark: auto-tests V4L2 Stateful M2M hardware decode (H.264/H.265/VP9
/// on MP4/MOV/MKV/WebM) with DMA-BUF zero-copy check, and falls back to `openh264` SW decode.
pub fn bench_video(path: &Path, max_frames: usize) {
    pin_video_decode_affinity();
    let mut demux = match VideoDemuxer::open(path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("bench-video: open failed: {e}");
            std::process::exit(1);
        }
    };
    let info = demux.info().clone();
    let limit = if max_frames == 0 { u32::MAX } else { max_frames as u32 };
    let mut pkt = Vec::with_capacity(128 * 1024);

    // 1. Prefer V4L2 Stateful M2M hardware benchmark
    if let Ok(mut hw) = V4l2Decoder::open(info.codec, info.width, info.height, info.bt709) {
        let total_t0 = Instant::now();
        let mut last_frame_at = total_t0;
        let mut fed = 0u32;
        let mut decoded = 0u32;
        let mut eof_sent = false;
        let mut eof_at: Option<Instant> = None;
        let mut dmabuf_ok = false;
        let mut coded_dim = (info.width, info.height);
        let mut crop_dim = (info.width, info.height);

        while decoded < limit {
            if !eof_sent && fed < limit {
                match demux.next_sample(&mut pkt) {
                    Ok(Some((pts, _))) => {
                        if pkt.is_empty() {
                            continue;
                        }
                        let mut stalled = false;
                        while !hw.queue_packet(&pkt, pts).unwrap_or(false) {
                            while let Ok(Some(f)) = hw.try_dequeue_frame() {
                                dmabuf_ok |= f.y_dmabuf_fd >= 0;
                                coded_dim = (f.geom.coded_w, f.geom.coded_h);
                                crop_dim = (f.geom.crop_w, f.geom.crop_h);
                                let _ = hw.recycle_frame(f.buf_idx);
                                decoded += 1;
                                last_frame_at = Instant::now();
                                if decoded >= limit {
                                    break;
                                }
                            }
                            if decoded >= limit
                                || total_t0.elapsed() > Duration::from_secs(15)
                                || last_frame_at.elapsed() > Duration::from_secs(3)
                            {
                                stalled = decoded < limit;
                                break;
                            }
                            hw.poll_wait(10);
                        }
                        if stalled {
                            break;
                        }
                        fed += 1;
                    }
                    Ok(None) | Err(_) => {
                        hw.begin_drain();
                        eof_sent = true;
                        eof_at = Some(Instant::now());
                    }
                }
            } else if !eof_sent {
                hw.begin_drain();
                eof_sent = true;
                eof_at = Some(Instant::now());
            }

            let mut got_any = false;
            while let Ok(Some(f)) = hw.try_dequeue_frame() {
                got_any = true;
                dmabuf_ok |= f.y_dmabuf_fd >= 0;
                coded_dim = (f.geom.coded_w, f.geom.coded_h);
                crop_dim = (f.geom.crop_w, f.geom.crop_h);
                let _ = hw.recycle_frame(f.buf_idx);
                decoded += 1;
                last_frame_at = Instant::now();
                if decoded >= limit {
                    break;
                }
            }
            if hw.is_eos() {
                break;
            }
            if !got_any && eof_sent {
                hw.poll_wait(15);
                let idle_since = last_frame_at.max(eof_at.unwrap_or(total_t0));
                if idle_since.elapsed() > Duration::from_millis(350)
                    || total_t0.elapsed() > Duration::from_secs(15)
                {
                    break;
                }
            }
        }
        let wall_ms = last_frame_at.duration_since(total_t0).as_secs_f64() * 1000.0;
        let fps = if wall_ms > 0.0 {
            (decoded as f64) * 1000.0 / wall_ms
        } else {
            0.0
        };
        println!(
            "BENCH-HW[{} {}->{}] {} {}x{} (coded {}x{}) in={} out={} wall={:.1}ms fps={:.1} dmabuf={}",
            hw.driver,
            info.container,
            info.codec.label(),
            path.display(),
            crop_dim.0,
            crop_dim.1,
            coded_dim.0,
            coded_dim.1,
            fed,
            decoded,
            wall_ms,
            fps,
            dmabuf_ok,
        );
        return;
    }

    // 2. Software openh264 fallback benchmark
    if info.codec != VideoCodec::H264 {
        eprintln!(
            "bench-video: no V4L2 decoder for {} (and software fallback only supports H.264)",
            info.codec.label()
        );
        std::process::exit(1);
    }
    let mut dec = new_h264_decoder().expect("openh264 init");
    if !info.codec_config_annexb.is_empty() {
        let _ = dec.decode(&info.codec_config_annexb);
    }
    let (w, h) = hwd::from_path(&hwd::default_path())
        .map(|d| (d.panel.width.max(320) as usize, d.panel.height.max(480) as usize))
        .unwrap_or((1080, 2248)); // D14-exempt: host fallback
    let mut scaler = YuvScaler::new();
    let mut frame_buf = Vec::new();
    let mut fb_sim = vec![0u32; w * h];
    let mut decoded = 0u32;
    let mut fed = 0u32;
    let mut errs = 0u32;
    let (mut read_ns, mut dec_ns, mut yuv_ns, mut blit_ns) = (0u128, 0u128, 0u128, 0u128);
    let mut dim = (info.width as usize, info.height as usize);
    let mut out_dim = (0usize, 0usize);
    let mut checksum = 0u64;
    let total_t0 = Instant::now();

    while fed < limit {
        let t0 = Instant::now();
        let Ok(Some(_)) = demux.next_sample(&mut pkt) else {
            break;
        };
        read_ns += t0.elapsed().as_nanos();
        if pkt.is_empty() {
            continue;
        }
        fed += 1;
        let t1 = Instant::now();
        let res = dec.decode(&pkt);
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
                yuv_ns += t2.elapsed().as_nanos();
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
            Err(_) => errs += 1,
        }
    }
    let wall_ms = total_t0.elapsed().as_secs_f64() * 1000.0;
    let n = decoded.max(1) as f64;
    let ms = |ns: u128| (ns as f64) / 1e6 / n;
    let fps = if wall_ms > 0.0 { (decoded as f64) * 1000.0 / wall_ms } else { 0.0 };
    println!(
        "BENCH-SW[{}->H.264] {} {}x{}->{}x{} in={} out={} err={} wall={:.1}ms fps={:.1} | read={:.2}ms dec={:.2}ms yuv+scale={:.2}ms blit={:.2}ms chk={:x}",
        info.container,
        path.display(),
        dim.0,
        dim.1,
        out_dim.0,
        out_dim.1,
        fed,
        decoded,
        errs,
        wall_ms,
        fps,
        ms(read_ns),
        ms(dec_ns),
        ms(yuv_ns),
        ms(blit_ns),
        checksum & 0xFFFF,
    );
}

// ============================================================================
// Video Decode Thread (Audio-Master-Clock A/V Sync + V4L2 Zero-Copy / SW)
// ============================================================================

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
    snapshot_req_flag: Option<&AtomicBool>,
) {
    while !wait.is_zero()
        && !stop_flag.load(Ordering::Relaxed)
        && !paused_flag.load(Ordering::Relaxed)
        && restart_seq.load(Ordering::Relaxed) == cur_seq
        && !snapshot_req_flag.is_some_and(|f| f.load(Ordering::Acquire))
    {
        let step = wait.min(Duration::from_millis(8));
        std::thread::sleep(step);
        wait = wait.saturating_sub(step);
    }
}

/// Wait briefly for an active audio track's hardware ALSA clock to lock after startup/seek so
/// video never races ahead on wall-clock while audio is still filling its first hardware period.
fn wait_for_audio_clock_lock(
    audio_clock: &Mutex<Option<AudioClock>>,
    stop_flag: &AtomicBool,
    paused_flag: &AtomicBool,
    restart_seq: &AtomicU64,
    cur_seq: u64,
    max_wait_ms: u64,
) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(max_wait_ms)
        && !stop_flag.load(Ordering::Relaxed)
        && !paused_flag.load(Ordering::Relaxed)
        && restart_seq.load(Ordering::Relaxed) == cur_seq
    {
        let (has_track, ready) = if let Ok(guard) = audio_clock.lock()
            && let Some(ref clk) = *guard
        {
            (clk.has_track(), clk.clock_ms().is_some())
        } else {
            (false, false)
        };
        if !has_track || ready {
            return;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

/// Read the authoritative playback clock (ms): prefers live Audio Master Clock when an audio
/// track is playing, seamlessly falling back to monotonic wall-clock for silent/video-only clips.
fn current_av_clock_ms(
    audio_clock: &Mutex<Option<AudioClock>>,
    wall_origin: Instant,
    wall_base_pts_ms: u64,
    paused_total: Duration,
) -> u64 {
    if let Ok(guard) = audio_clock.lock()
        && let Some(ref clk) = *guard
        && let Some(ams) = clk.clock_ms()
    {
        return ams;
    }
    wall_base_pts_ms.saturating_add(wall_origin.elapsed().saturating_sub(paused_total).as_millis() as u64)
}

#[allow(clippy::too_many_arguments)]
fn run_video_decode_thread(
    source: VideoSource,
    title: &str,
    screen_w: usize,
    screen_h: usize,
    stop_flag: &AtomicBool,
    paused_flag: &AtomicBool,
    restart_seq: &AtomicU64,
    seek_target_ms: &AtomicU64,
    rotate_90_flag: &AtomicBool,
    zero_copy_flag: &AtomicBool,
    snapshot_req_flag: &AtomicBool,
    audio_slot: &Mutex<Option<AudioPlayer>>,
    audio_clock: &Mutex<Option<AudioClock>>,
    state: &Mutex<VideoFrameState>,
    wake: Option<&WakePipe>,
) {
    pin_video_decode_affinity();
    let notify = || {
        if let Some(w) = wake {
            w.notify();
        }
    };

    let mut demux = match source {
        VideoSource::LocalFile(ref path) => match VideoDemuxer::open(path) {
            Ok(d) => d,
            Err(e) => {
                if let Ok(mut st) = state.lock() {
                    st.error = Some(e);
                    st.loading_msg = None;
                    st.dirty = true;
                }
                notify();
                return;
            }
        },
        VideoSource::HttpStream {
            ref url,
            ref kind,
            ref headers,
        } => {
            if kind == "hls" {
                match HlsDemuxer::open(url, headers.clone()) {
                    Ok((hls_demux, audio_bridge)) => {
                        let a = AudioPlayer::start_input(
                            AudioInput::HlsBridge {
                                bridge: audio_bridge,
                                label: url.clone(),
                            },
                            title,
                            current_media_vol(),
                        );
                        let clk = a.clock_handle();
                        if let Ok(mut cg) = audio_clock.lock() {
                            *cg = Some(clk);
                        }
                        if let Ok(mut ag) = audio_slot.lock() {
                            *ag = Some(a);
                        }
                        VideoDemuxer::Hls(hls_demux)
                    }
                    Err(e) => {
                        if let Ok(mut st) = state.lock() {
                            st.error = Some(e);
                            st.loading_msg = None;
                            st.dirty = true;
                        }
                        notify();
                        return;
                    }
                }
            } else {
                match HttpRangeReader::open(url, headers) {
                    Ok(reader) => {
                        let total_len = reader.total_len();
                        let ct = reader.content_type().to_ascii_lowercase();
                        let final_u = reader.final_url().to_ascii_lowercase();
                        let ext = if ct.contains("matroska")
                            || ct.contains("webm")
                            || final_u.contains(".mkv")
                            || final_u.contains(".webm")
                        {
                            "mkv"
                        } else {
                            "mp4"
                        };
                        let audio_reader = reader.clone_handle();
                        let a = AudioPlayer::start_input(
                            AudioInput::HttpRange {
                                reader: audio_reader,
                                ext: ext.into(),
                                label: url.clone(),
                            },
                            title,
                            current_media_vol(),
                        );
                        let clk = a.clock_handle();
                        if let Ok(mut cg) = audio_clock.lock() {
                            *cg = Some(clk);
                        }
                        // Re-read `seek_target_ms` UNDER `audio_slot` lock so a Seek arriving
                        // while `HttpRangeReader::open` was connecting can never be missed!
                        if let Ok(mut ag) = audio_slot.lock() {
                            let cur_seek_ms = seek_target_ms.load(Ordering::Acquire);
                            if cur_seek_ms > 0 {
                                a.seek(cur_seek_ms);
                            }
                            *ag = Some(a);
                        }
                        match VideoDemuxer::open_reader(Box::new(reader), total_len, ext) {
                            Ok(d) => d,
                            Err(e) => {
                                if let Ok(mut st) = state.lock() {
                                    st.error = Some(e);
                                    st.loading_msg = None;
                                    st.dirty = true;
                                }
                                notify();
                                return;
                            }
                        }
                    }
                    Err(e) => {
                        if let Ok(mut st) = state.lock() {
                            st.error = Some(e);
                            st.loading_msg = None;
                            st.dirty = true;
                        }
                        notify();
                        return;
                    }
                }
            }
        }
    };
    let info = demux.info().clone();
    if let Ok(mut st) = state.lock() {
        st.dur_ms = info.dur_ms;
        st.loading_msg = Some("正在启动硬件解码…".into());
        st.dirty = true;
    }
    notify();

    // Attempt Tier-1/Tier-2 V4L2 Stateful M2M Hardware Decoder first (H.264 / H.265 / VP9!)
    if let Ok(mut hw) = V4l2Decoder::open(info.codec, info.width, info.height, info.bt709) {
        if let Ok(mut st) = state.lock() {
            st.backend_tag = format!("HW {}", info.codec.label());
            st.dirty = true;
        }
        run_v4l2_decode_loop(
            &mut demux,
            &mut hw,
            screen_w,
            screen_h,
            stop_flag,
            paused_flag,
            restart_seq,
            seek_target_ms,
            rotate_90_flag,
            zero_copy_flag,
            snapshot_req_flag,
            audio_clock,
            state,
            wake,
        );
        return;
    }

    // Fallback to Tier-3 Software H.264 decoder (`openh264`)
    if info.codec != VideoCodec::H264 {
        if let Ok(mut st) = state.lock() {
            st.error = Some(format!(
                "当前机型未启用 {} V4L2 硬解节点",
                info.codec.label()
            ));
            st.dirty = true;
        }
        notify();
        return;
    }
    if let Ok(mut st) = state.lock() {
        st.backend_tag = "SW H.264".into();
        st.dirty = true;
    }
    run_sw_h264_decode_loop(
        &mut demux,
        screen_w,
        screen_h,
        stop_flag,
        paused_flag,
        restart_seq,
        seek_target_ms,
        rotate_90_flag,
        audio_clock,
        state,
        wake,
    );
}

#[allow(clippy::too_many_arguments)]
fn run_v4l2_decode_loop(
    demux: &mut VideoDemuxer,
    hw: &mut V4l2Decoder,
    screen_w: usize,
    screen_h: usize,
    stop_flag: &AtomicBool,
    paused_flag: &AtomicBool,
    restart_seq: &AtomicU64,
    seek_target_ms: &AtomicU64,
    rotate_90_flag: &AtomicBool,
    zero_copy_flag: &AtomicBool,
    snapshot_req_flag: &AtomicBool,
    audio_clock: &Mutex<Option<AudioClock>>,
    state: &Mutex<VideoFrameState>,
    wake: Option<&WakePipe>,
) {
    let notify = || {
        if let Some(w) = wake {
            w.notify();
        }
    };
    let mut cur_seq = restart_seq.load(Ordering::Relaxed);
    let mut scaler = YuvScaler::new();
    let mut back_pixels = Vec::new();
    let mut pkt = Vec::with_capacity(128 * 1024);
    let mut last_held_for_snap: Option<(u64, u32, CaptureGeom)> = None;

    let drain_recycles = |hw: &mut V4l2Decoder| {
        let recycled: Vec<(u64, u32)> = if let Ok(mut st) = state.lock() {
            std::mem::take(&mut st.recycle_queue)
        } else {
            Vec::new()
        };
        for (gen_id, idx) in recycled {
            if gen_id == hw.generation {
                let _ = hw.recycle_frame(idx);
            }
        }
    };

    let serve_snapshot = |hw: &V4l2Decoder,
                          scaler: &mut YuvScaler,
                          fallback_slot: Option<(u64, u32, CaptureGeom)>| {
        if !snapshot_req_flag.load(Ordering::Acquire) {
            return;
        }
        let target = state
            .lock()
            .ok()
            .and_then(|st| st.snapshot_target)
            .or(fallback_slot);
        let Some((gen_id, idx, geom)) = target else {
            return;
        };
        if gen_id != hw.generation {
            return;
        }
        let Some((y_p, uv_p)) = hw.capture_nv12_slices(idx) else {
            return;
        };
        snapshot_req_flag.store(false, Ordering::Release);
        let rot = rotate_90_flag.load(Ordering::Relaxed);
        let (lw, lh) = if rot {
            (geom.crop_h as usize, geom.crop_w as usize)
        } else {
            (geom.crop_w as usize, geom.crop_h as usize)
        };
        let (dw, dh, ox, oy) = aspect_fit(lw, lh, screen_w, screen_h);
        let mut snap = Vec::new();
        scaler.convert_nv12(y_p, uv_p, &geom, dw, dh, rot, &mut snap);
        if let Ok(mut st) = state.lock() {
            st.snapshot_pixels = snap;
            st.snapshot_w = dw;
            st.snapshot_h = dh;
            st.snapshot_ox = ox;
            st.snapshot_oy = oy;
            st.snapshot_ready = true;
        }
    };

    let mut is_seek_reposition = false;
    while !stop_flag.load(Ordering::Relaxed) {
        let info = demux.info().clone();
        let dur_ms = info.dur_ms;
        let seek_ms = seek_target_ms.load(Ordering::Acquire).min(dur_ms);
        let _kf_pts = demux.seek_ms(seek_ms);
        if is_seek_reposition && hw.capture_buffer_count() > 0 {
            // Reclaim any DRM-returned buffers, flush OUTPUT per V4L2 Stateful Spec §4.5.1.8;
            // if the driver refuses in-place flush (e.g. post-EOS), reopen cleanly.
            drain_recycles(hw);
            if let Err(e) = hw.flush() {
                eprintln!("aginx-term: V4L2 flush failed ({e}), reopening decoder");
                if let Ok(fresh) = V4l2Decoder::open(info.codec, info.width, info.height, info.bt709) {
                    *hw = fresh;
                    last_held_for_snap = None;
                }
            }
        }
        is_seek_reposition = true;
        if let Ok(mut st) = state.lock() {
            st.ended = false;
            st.error = None;
        }

        let mut wall_origin: Option<Instant> = None;
        let mut wall_base_pts: u64 = seek_ms;
        let mut paused_total = Duration::ZERO;
        let mut consec_drops: u32 = 0;
        let mut eof_fed = false;
        let mut last_hw_activity = Instant::now();
        let mut pending_pkt: Option<(u64, Vec<u8>)> = None;
        let mut got_post_seek_frame = false;
        let mut stale_seek_drops: u32 = 0;
        let mut displayed_since_seek: u64 = 0;

        while !stop_flag.load(Ordering::Relaxed) {
            if restart_seq.load(Ordering::Relaxed) != cur_seq {
                break;
            }
            serve_snapshot(hw, &mut scaler, last_held_for_snap);
            drain_recycles(hw);

            if paused_flag.load(Ordering::Relaxed) {
                let p_start = Instant::now();
                while paused_flag.load(Ordering::Relaxed)
                    && !stop_flag.load(Ordering::Relaxed)
                    && restart_seq.load(Ordering::Relaxed) == cur_seq
                {
                    serve_snapshot(hw, &mut scaler, last_held_for_snap);
                    std::thread::sleep(Duration::from_millis(12));
                }
                paused_total += p_start.elapsed();
                continue;
            }

            // 1. Keep OUTPUT queue fed with compressed packets
            if !eof_fed {
                let mut fed_any = true;
                while fed_any && !eof_fed {
                    if let Some((pts, ref buf)) = pending_pkt {
                        if hw.queue_packet(buf, pts).unwrap_or(false) {
                            pending_pkt = None;
                        } else {
                            fed_any = false;
                        }
                    } else {
                        match demux.next_sample(&mut pkt) {
                            Ok(Some((pts, _))) => {
                                if pkt.is_empty() {
                                    continue;
                                }
                                if !hw.queue_packet(&pkt, pts).unwrap_or(false) {
                                    pending_pkt = Some((pts, pkt.clone()));
                                    fed_any = false;
                                }
                            }
                            Ok(None) => {
                                hw.begin_drain();
                                eof_fed = true;
                            }
                            Err(_) => {
                                hw.begin_drain();
                                eof_fed = true;
                            }
                        }
                    }
                }
            }

            // 2. Dequeue decoded NV12 frame from Venus hardware
            let t_dec = Instant::now();
            match hw.try_dequeue_frame() {
                Ok(Some(frame)) => {
                    last_hw_activity = Instant::now();
                    let dec_ns = t_dec.elapsed().as_nanos() as u64;
                    let pts_ms = frame.pts_ms;
                    // Fast catch-up & stale pre-seek frame filter (handles both forward & backward seek!)
                    if !got_post_seek_frame {
                        let too_early = seek_ms > 0 && pts_ms.saturating_add(40) < seek_ms;
                        let stale_backward =
                            pts_ms > seek_ms.saturating_add(1500) && stale_seek_drops < 16;
                        if too_early || stale_backward {
                            stale_seek_drops += 1;
                            let _ = hw.recycle_frame(frame.buf_idx);
                            continue;
                        }
                        got_post_seek_frame = true;
                    }

                    // Present frame #0 immediately so screen never stays black; from frame #1 onward
                    // wait briefly for ALSA hardware clock lock so video never races ahead of audio!
                    if displayed_since_seek == 1 {
                        wait_for_audio_clock_lock(
                            audio_clock,
                            stop_flag,
                            paused_flag,
                            restart_seq,
                            cur_seq,
                            1800,
                        );
                        if stop_flag.load(Ordering::Relaxed)
                            || restart_seq.load(Ordering::Relaxed) != cur_seq
                        {
                            let _ = hw.recycle_frame(frame.buf_idx);
                            break;
                        }
                    }

                    let origin = match wall_origin {
                        Some(t) => t,
                        None => {
                            let now = Instant::now();
                            wall_origin = Some(now);
                            wall_base_pts = pts_ms;
                            now
                        }
                    };
                    let now_clk = current_av_clock_ms(audio_clock, origin, wall_base_pts, paused_total);

                    // Drop behind-schedule frames immediately to stay locked to Audio Master Clock
                    if displayed_since_seek > 0
                        && now_clk > pts_ms.saturating_add(LATE_DROP_THRESHOLD_MS)
                        && consec_drops < MAX_CONSEC_DROPS
                    {
                        consec_drops += 1;
                        let _ = hw.recycle_frame(frame.buf_idx);
                        if let Ok(mut st) = state.lock() {
                            st.stat_dec_ns += dec_ns;
                            st.stat_dec_frames += 1;
                            st.stat_dropped += 1;
                        }
                        continue;
                    }
                    consec_drops = 0;

                    let use_zc = zero_copy_flag.load(Ordering::Acquire) && frame.y_dmabuf_fd >= 0;
                    if use_zc {
                        // Pace BEFORE handing DMA-BUF to DRM so frame lands within ±3ms of Audio Clock!
                        if displayed_since_seek > 0 {
                            let mut last_clk = current_av_clock_ms(
                                audio_clock,
                                origin,
                                wall_base_pts,
                                paused_total,
                            );
                            let mut clk_stalled_since = Instant::now();
                            loop {
                                if stop_flag.load(Ordering::Relaxed)
                                    || paused_flag.load(Ordering::Relaxed)
                                    || restart_seq.load(Ordering::Relaxed) != cur_seq
                                {
                                    break;
                                }
                                let cur_clk = current_av_clock_ms(
                                    audio_clock,
                                    origin,
                                    wall_base_pts,
                                    paused_total,
                                );
                                if cur_clk != last_clk {
                                    last_clk = cur_clk;
                                    clk_stalled_since = Instant::now();
                                }
                                let ahead = pts_ms.saturating_sub(cur_clk);
                                if ahead <= 3
                                    || (ahead > 15_000
                                        && clk_stalled_since.elapsed() > Duration::from_secs(3))
                                {
                                    break;
                                }
                                sleep_interruptible(
                                    Duration::from_millis(ahead.min(16)),
                                    stop_flag,
                                    paused_flag,
                                    restart_seq,
                                    cur_seq,
                                    Some(snapshot_req_flag),
                                );
                                serve_snapshot(hw, &mut scaler, last_held_for_snap);
                                drain_recycles(hw);
                            }
                        }
                        if stop_flag.load(Ordering::Relaxed)
                            || restart_seq.load(Ordering::Relaxed) != cur_seq
                        {
                            let _ = hw.recycle_frame(frame.buf_idx);
                            break;
                        }
                        last_held_for_snap = Some((hw.generation, frame.buf_idx, frame.geom));
                        let slot = HwFrameSlot {
                            generation: hw.generation,
                            buf_idx: frame.buf_idx,
                            y_dmabuf_fd: frame.y_dmabuf_fd,
                            uv_dmabuf_fd: frame.uv_dmabuf_fd,
                            geom: frame.geom,
                        };
                        let replaced = if let Ok(mut st) = state.lock() {
                            let prev = st.hw_frame.replace(slot);
                            st.loading_msg = None;
                            st.pos_ms = pts_ms;
                            st.dirty = true;
                            st.stat_dec_ns += dec_ns;
                            st.stat_dec_frames += 1;
                            prev
                        } else {
                            None
                        };
                        if let Some(old) = replaced
                            && old.generation == hw.generation
                        {
                            let _ = hw.recycle_frame(old.buf_idx);
                        }
                        displayed_since_seek += 1;
                        notify();
                    } else {
                        // Tier-2: V4L2 HW decode NV12 -> AArch64 NEON XRGB8888 (upright or 90° rotated!)
                        let rot = rotate_90_flag.load(Ordering::Acquire);
                        let (lw, lh) = if rot {
                            (frame.geom.crop_h as usize, frame.geom.crop_w as usize)
                        } else {
                            (frame.geom.crop_w as usize, frame.geom.crop_h as usize)
                        };
                        let (dw, dh, ox, oy) = aspect_fit(lw, lh, screen_w, screen_h);
                        let t_yuv = Instant::now();
                        if let Some((y_p, uv_p)) = hw.capture_nv12_slices(frame.buf_idx) {
                            scaler.convert_nv12(y_p, uv_p, &frame.geom, dw, dh, rot, &mut back_pixels);
                        }
                        let yuv_ns = t_yuv.elapsed().as_nanos() as u64;
                        let _ = hw.recycle_frame(frame.buf_idx);

                        if displayed_since_seek > 0 {
                            let mut last_clk = current_av_clock_ms(
                                audio_clock,
                                origin,
                                wall_base_pts,
                                paused_total,
                            );
                            let mut clk_stalled_since = Instant::now();
                            loop {
                                if stop_flag.load(Ordering::Relaxed)
                                    || paused_flag.load(Ordering::Relaxed)
                                    || restart_seq.load(Ordering::Relaxed) != cur_seq
                                {
                                    break;
                                }
                                let cur_clk = current_av_clock_ms(
                                    audio_clock,
                                    origin,
                                    wall_base_pts,
                                    paused_total,
                                );
                                if cur_clk != last_clk {
                                    last_clk = cur_clk;
                                    clk_stalled_since = Instant::now();
                                }
                                let ahead = pts_ms.saturating_sub(cur_clk);
                                if ahead <= 3
                                    || (ahead > 15_000
                                        && clk_stalled_since.elapsed() > Duration::from_secs(3))
                                {
                                    break;
                                }
                                sleep_interruptible(
                                    Duration::from_millis(ahead.min(16)),
                                    stop_flag,
                                    paused_flag,
                                    restart_seq,
                                    cur_seq,
                                    Some(snapshot_req_flag),
                                );
                            }
                        }
                        if stop_flag.load(Ordering::Relaxed)
                            || restart_seq.load(Ordering::Relaxed) != cur_seq
                        {
                            break;
                        }
                        if let Ok(mut st) = state.lock() {
                            std::mem::swap(&mut back_pixels, &mut st.pixels);
                            st.frame_w = dw;
                            st.frame_h = dh;
                            st.ox = ox;
                            st.oy = oy;
                            st.has_new_frame = true;
                            st.loading_msg = None;
                            st.pos_ms = pts_ms;
                            st.dirty = true;
                            st.stat_dec_ns += dec_ns;
                            st.stat_yuv_ns += yuv_ns;
                            st.stat_dec_frames += 1;
                        }
                        displayed_since_seek += 1;
                        notify();
                    }

                    if frame.is_last {
                        break;
                    }
                }
                Ok(None) => {
                    if hw.is_eos() || (eof_fed && last_hw_activity.elapsed() > Duration::from_millis(450)) {
                        break;
                    }
                    hw.poll_wait(5);
                }
                Err(e) => {
                    if let Ok(mut st) = state.lock() {
                        st.error = Some(e);
                        st.dirty = true;
                    }
                    notify();
                    return;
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
        notify();
        while !stop_flag.load(Ordering::Relaxed) && restart_seq.load(Ordering::Relaxed) == cur_seq {
            serve_snapshot(hw, &mut scaler, last_held_for_snap);
            drain_recycles(hw);
            std::thread::sleep(Duration::from_millis(16));
        }
        cur_seq = restart_seq.load(Ordering::Relaxed);
    }
}

#[allow(clippy::too_many_arguments)]
fn run_sw_h264_decode_loop(
    demux: &mut VideoDemuxer,
    screen_w: usize,
    screen_h: usize,
    stop_flag: &AtomicBool,
    paused_flag: &AtomicBool,
    restart_seq: &AtomicU64,
    seek_target_ms: &AtomicU64,
    rotate_90_flag: &AtomicBool,
    audio_clock: &Mutex<Option<AudioClock>>,
    state: &Mutex<VideoFrameState>,
    wake: Option<&WakePipe>,
) {
    let notify = || {
        if let Some(w) = wake {
            w.notify();
        }
    };
    let mut cur_seq = restart_seq.load(Ordering::Relaxed);
    let mut scaler = YuvScaler::new();
    let mut back_pixels = Vec::new();
    let mut pkt = Vec::with_capacity(96 * 1024);
    let mut pending_pts = PendingPts::new();

    while !stop_flag.load(Ordering::Relaxed) {
        let dur_ms = demux.info().dur_ms;
        let seek_ms = seek_target_ms.load(Ordering::Acquire).min(dur_ms);
        let _ = demux.seek_ms(seek_ms);
        let Ok(mut dec) = new_h264_decoder() else {
            if let Ok(mut st) = state.lock() {
                st.error = Some("H.264 软解初始化失败".into());
                st.dirty = true;
            }
            notify();
            return;
        };
        if !demux.info().codec_config_annexb.is_empty() {
            let _ = dec.decode(&demux.info().codec_config_annexb);
        }
        if let Ok(mut st) = state.lock() {
            st.dur_ms = dur_ms;
            st.ended = false;
            st.error = None;
        }
        pending_pts.clear();
        let mut wall_origin: Option<Instant> = None;
        let mut wall_base_pts: u64 = seek_ms;
        let mut paused_total = Duration::ZERO;
        let mut consec_drops: u32 = 0;
        let mut displayed_since_seek: u64 = 0;

        let mut present_yuv = |yuv: &openh264::decoder::DecodedYUV<'_>,
                               pts_ms: u64,
                               dec_elapsed_ns: u64,
                               paused_total: Duration| {
            let (fw, fh) = yuv.dimensions();
            if fw == 0 || fh == 0 {
                return;
            }
            if displayed_since_seek == 1 {
                wait_for_audio_clock_lock(
                    audio_clock,
                    stop_flag,
                    paused_flag,
                    restart_seq,
                    cur_seq,
                    1800,
                );
                if stop_flag.load(Ordering::Relaxed) || restart_seq.load(Ordering::Relaxed) != cur_seq {
                    return;
                }
            }
            let origin = match wall_origin {
                Some(t) => t,
                None => {
                    let now = Instant::now();
                    wall_origin = Some(now);
                    wall_base_pts = pts_ms;
                    now
                }
            };
            let now_clk = current_av_clock_ms(audio_clock, origin, wall_base_pts, paused_total);
            if displayed_since_seek > 0
                && now_clk > pts_ms.saturating_add(LATE_DROP_THRESHOLD_MS)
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

            let rot = rotate_90_flag.load(Ordering::Acquire);
            let (lw, lh) = if rot { (fh, fw) } else { (fw, fh) };
            let (dw, dh, ox, oy) = aspect_fit(lw, lh, screen_w, screen_h);
            let t_yuv = Instant::now();
            scaler.convert_into_ex(yuv, dw, dh, rot, &mut back_pixels);
            let yuv_elapsed_ns = t_yuv.elapsed().as_nanos() as u64;

            if displayed_since_seek > 0 {
                let mut last_clk =
                    current_av_clock_ms(audio_clock, origin, wall_base_pts, paused_total);
                let mut clk_stalled_since = Instant::now();
                loop {
                    if stop_flag.load(Ordering::Relaxed)
                        || paused_flag.load(Ordering::Relaxed)
                        || restart_seq.load(Ordering::Relaxed) != cur_seq
                    {
                        break;
                    }
                    let cur_clk =
                        current_av_clock_ms(audio_clock, origin, wall_base_pts, paused_total);
                    if cur_clk != last_clk {
                        last_clk = cur_clk;
                        clk_stalled_since = Instant::now();
                    }
                    let ahead = pts_ms.saturating_sub(cur_clk);
                    if ahead <= 3
                        || (ahead > 15_000 && clk_stalled_since.elapsed() > Duration::from_secs(3))
                    {
                        break;
                    }
                    sleep_interruptible(
                        Duration::from_millis(ahead.min(16)),
                        stop_flag,
                        paused_flag,
                        restart_seq,
                        cur_seq,
                        None,
                    );
                }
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
                st.loading_msg = None;
                st.pos_ms = pts_ms;
                st.dirty = true;
                st.stat_dec_ns += dec_elapsed_ns;
                st.stat_yuv_ns += yuv_elapsed_ns;
                st.stat_dec_frames += 1;
            }
            displayed_since_seek += 1;
            notify();
        };

        while !stop_flag.load(Ordering::Relaxed) {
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
                continue;
            }
            let Ok(Some((sample_pts_ms, _))) = demux.next_sample(&mut pkt) else {
                break;
            };
            if pkt.is_empty() {
                continue;
            }
            let t_dec = Instant::now();
            let decoded = dec.decode(&pkt);
            let dec_ns = t_dec.elapsed().as_nanos() as u64;
            match decoded {
                Ok(Some(yuv)) => {
                    pending_pts.push(sample_pts_ms);
                    let disp_pts = pending_pts.pop_min().unwrap_or(sample_pts_ms);
                    if seek_ms > 0 && disp_pts.saturating_add(40) < seek_ms {
                        continue;
                    }
                    present_yuv(&yuv, disp_pts, dec_ns, paused_total);
                }
                Ok(None) => {
                    pending_pts.push(sample_pts_ms);
                }
                Err(_) => {}
            }
        }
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

    #[test]
    fn video_and_audio_extensions_and_corrupt_rejection() {
        assert!(is_video_filename("clip.mp4"));
        assert!(is_video_filename("CLIP.MOV"));
        assert!(is_video_filename("movie.mkv"));
        assert!(is_video_filename("stream.webm"));
        assert!(!is_video_filename("photo.jpg"));
        assert!(is_audio_filename("song.mp3"));
        assert!(is_audio_filename("voice.m4a"));
        assert!(!is_audio_filename("notes.md"));

        let bad = std::env::temp_dir().join(format!("baize-bad-vid-{}.mp4", std::process::id()));
        std::fs::write(&bad, b"not-a-valid-mp4-stream").unwrap();
        assert!(extract_video_thumb(&bad, 360, true).is_err());
        assert_eq!(probe_video_duration_secs(&bad), 0);
        let _ = std::fs::remove_file(&bad);
    }

    #[test]
    fn yuv420_and_nv12_neon_match_scalar_exact_and_rotate_90_cw() {
        let fw = 38usize; // 2x16 NEON + 6 scalar tail
        let uv_w = (fw + 1) / 2;
        let mut y = vec![0u8; fw];
        let mut u = vec![0u8; uv_w];
        let mut v = vec![0u8; uv_w];
        let mut uv_nv12 = vec![0u8; uv_w * 2];
        let corners = [0u8, 16, 17, 64, 127, 128, 129, 200, 235, 240, 254, 255];
        for (i, slot) in y.iter_mut().enumerate() {
            *slot = corners[i % corners.len()].wrapping_add((i * 7) as u8);
        }
        for i in 0..uv_w {
            u[i] = corners[(i * 3) % corners.len()];
            v[i] = corners[(i * 5 + 1) % corners.len()];
            uv_nv12[i * 2] = u[i];
            uv_nv12[i * 2 + 1] = v[i];
        }
        for bt709 in [false, true] {
            let mut s420 = vec![0u32; fw];
            let mut f420 = vec![0u32; fw];
            let mut snv12 = vec![0u32; fw];
            let mut fnv12 = vec![0u32; fw];
            yuv420_row_to_xrgb_scalar(&y, &u, &v, fw, bt709, &mut s420);
            yuv420_row_to_xrgb(&y, &u, &v, fw, bt709, &mut f420);
            nv12_row_to_xrgb_scalar(&y, &uv_nv12, fw, bt709, &mut snv12);
            nv12_row_to_xrgb(&y, &uv_nv12, fw, bt709, &mut fnv12);
            assert_eq!(f420, s420, "bt709={bt709} YUV420 NEON vs scalar");
            assert_eq!(fnv12, snv12, "bt709={bt709} NV12 NEON vs scalar");
            assert_eq!(fnv12, s420, "bt709={bt709} NV12 vs YUV420 mismatch");
        }

        // Verify NV12 90° CW rotation maps top-left bright block to top-right
        let w = 8usize;
        let h = 4usize;
        let mut y_img = vec![16u8; w * h]; // TV black
        y_img[0] = 235; // top-left (0, 0) = TV white
        let uv_img = vec![128u8; w * (h / 2)];
        let geom = CaptureGeom {
            coded_w: w as u32,
            coded_h: h as u32,
            crop_x: 0,
            crop_y: 0,
            crop_w: w as u32,
            crop_h: h as u32,
            y_stride: w as u32,
            uv_stride: w as u32,
            uv_offset: (w * h) as u32,
            num_planes: 1,
            bt709: true,
        };
        let mut sc = YuvScaler::new();
        let mut rot_out = Vec::new();
        // Rotated 90° CW output has dims (h=4, w=8): (0,0) -> (dx=3, dy=0)
        sc.convert_nv12(&y_img, &uv_img, &geom, h, w, true, &mut rot_out);
        assert_eq!(rot_out.len(), w * h);
        assert!(rot_out[3] >= 0x00FC_FCFC, "top-left must rotate to top-right: {:08x}", rot_out[3]);
        assert_eq!(rot_out[0], 0, "bottom-left black must rotate to top-left: {:08x}", rot_out[0]);
    }

    #[test]
    fn pending_pts_reorders_b_frames_monotonically() {
        let mut q = PendingPts::new();
        q.push(0);
        assert_eq!(q.pop_min(), Some(0));
        q.push(167);
        q.push(100);
        assert_eq!(q.pop_min(), Some(100));
        assert_eq!(q.pop_min(), Some(167));
        assert_eq!(q.pop_min(), None);
    }

    #[test]
    fn yuv_scaler_handles_upscale_downscale_and_zero_dim() {
        assert_eq!(aspect_fit(0, 1080, 1080, 2340), (0, 0, 0, 0)); // D14-exempt: test viewport
        assert_eq!(aspect_fit(720, 1280, 1080, 2340), (1080, 1920, 0, 210)); // D14-exempt: test viewport
        assert_eq!(aspect_fit(1920, 1080, 1080, 2340), (1080, 608, 0, 866)); // D14-exempt: test viewport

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
    }

    #[test]
    fn sync_zero_copy_mode_switches_decoder_for_recorder_and_restores_cleanly() {
        let zc = AtomicBool::new(true);
        // Positive: normal playback keeps Tier-1 Zero-Copy enabled
        assert!(sync_zero_copy_mode(&zc, true, true, false, false));
        assert!(zc.load(Ordering::Acquire));

        // Negative: screen recorder (`force_cpu_path=true`) MUST flip zero_copy_flag=false so
        // the V4L2 decode loop switches to Tier-2 NEON CPU frames instead of stalling on loading_msg
        assert!(!sync_zero_copy_mode(&zc, true, true, false, true));
        assert!(!zc.load(Ordering::Acquire));

        // Positive: once recording stops, Tier-1 Zero-Copy resumes cleanly
        assert!(sync_zero_copy_mode(&zc, true, true, false, false));
        assert!(zc.load(Ordering::Acquire));

        // Negative: software-only 90° rotate also flips zero_copy_flag=false
        assert!(!sync_zero_copy_mode(&zc, true, false, true, false));
        assert!(!zc.load(Ordering::Acquire));
    }
}
