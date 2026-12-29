// aginx-img — JPEG decode for aginx-term's photo viewer (M39).
//
// SM7250 has no hardware JPEG *decoder* (camss cam_jpeg is camera-pipeline
// encode-only, Venus has no JPEG capability — probed from the vendor module
// inventory 2026-09-03), and stock Android on this very device decodes
// photos on the CPU too. So this is libjpeg-turbo — NEON intrinsics, the
// same library normal phones use — vendored at ../vendor and built by
// build.rs. The decode side is what a photo-open needs; capture-side
// hardware JPEG encode (camss cam_jpeg) is separate M19-line work.
//
// Layout: all jpeglib struct knowledge stays in C (img_shim.c); the FFI
// boundary is one function returning malloc'd XRGB pixels. DCT-scaled
// decompression picks the largest 1/N scale fitting the caller's box, so a
// 12MP shot decodes straight to screen size instead of decoding full and
// downscaling after.

use std::io::Cursor;
use std::os::raw::{c_uchar, c_uint, c_ulong, c_void};

unsafe extern "C" {
    fn aginx_img_decode(
        data: *const c_uchar,
        len: c_ulong,
        max_w: c_uint,
        max_h: c_uint,
        out_w: *mut c_uint,
        out_h: *mut c_uint,
    ) -> *mut c_uint;
    fn aginx_img_encode_jpeg(
        pix: *const c_uint,
        w: c_uint,
        h: c_uint,
        quality: std::os::raw::c_int,
        out_len: *mut c_ulong,
    ) -> *mut c_uchar;
    fn free(p: *mut c_void);
}

/// Decoded image: XRGB8888 pixels (0x00RRGGBB), row-major, `w*h` entries —
/// the exact layout of aginx-term's DRM dumb-buffer framebuffers, so the viewer
/// blits without conversion.
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    pub pix: Vec<u32>,
}

/// Decode `bytes` (JPEG or PNG — sniffed by magic, not by file name),
/// requesting the largest decoder scale whose output fits in `max_w`×`max_h`
/// (aspect preserved — the bitmap may be smaller than the box; center it).
/// Returns None on corrupt input or decoder error.
pub fn decode_scaled(bytes: &[u8], max_w: u32, max_h: u32) -> Option<Bitmap> {
    // aginxbrowser session 截图只出 PNG（engine "Always png for now"）——
    // result.img 的Content 就是它；JPEG 路径保持 libjpeg-turbo 原样。
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return decode_png_scaled(bytes, max_w, max_h);
    }
    let (mut w, mut h) = (0u32, 0u32);
    let p = unsafe {
        aginx_img_decode(
            bytes.as_ptr(),
            bytes.len() as c_ulong,
            max_w,
            max_h,
            &mut w,
            &mut h,
        )
    };
    if p.is_null() || w == 0 || h == 0 {
        return None;
    }
    let n = w as usize * h as usize;
    let pix = unsafe { std::slice::from_raw_parts(p, n) }.to_vec();
    unsafe { free(p.cast()) };
    Some(Bitmap { w, h, pix })
}

/// Re-encoded JPEG thumbnail with its exact pixel dimensions.
pub struct EncodedThumb {
    pub bytes: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

fn bilinear_sample_xrgb(src: &[u32], sw: u32, sh: u32, fx: f32, fy: f32) -> u32 {
    let x0 = (fx.floor() as i32).clamp(0, sw as i32 - 1) as u32;
    let y0 = (fy.floor() as i32).clamp(0, sh as i32 - 1) as u32;
    let x1 = (x0 + 1).min(sw - 1);
    let y1 = (y0 + 1).min(sh - 1);
    let wx = (fx - x0 as f32).clamp(0.0, 1.0);
    let wy = (fy - y0 as f32).clamp(0.0, 1.0);
    let p00 = src[(y0 * sw + x0) as usize];
    let p10 = src[(y0 * sw + x1) as usize];
    let p01 = src[(y1 * sw + x0) as usize];
    let p11 = src[(y1 * sw + x1) as usize];
    let interp = |shift: u32| -> u32 {
        let c00 = ((p00 >> shift) & 0xFF) as f32;
        let c10 = ((p10 >> shift) & 0xFF) as f32;
        let c01 = ((p01 >> shift) & 0xFF) as f32;
        let c11 = ((p11 >> shift) & 0xFF) as f32;
        let top = c00 + (c10 - c00) * wx;
        let bot = c01 + (c11 - c01) * wx;
        (top + (bot - top) * wy + 0.5).clamp(0.0, 255.0) as u32
    };
    0xFF00_0000 | (interp(16) << 16) | (interp(8) << 8) | interp(0)
}

/// Fast NEON DCT-scaled decode + bilinear resize (+ optional center 1:1 square crop)
/// into a crisp JPEG fitting `max_w`×`max_h`, returning bytes and exact dimensions.
pub fn encode_jpeg_thumb_sized(
    bytes: &[u8],
    max_w: u32,
    max_h: u32,
    quality: i32,
    crop_square: bool,
) -> Option<EncodedThumb> {
    let mw = max_w.max(32);
    let mh = max_h.max(32);
    // Give libjpeg-turbo 2x headroom so DCT k/8 scaling never undershoots the target box
    // (e.g. 1136x1514 fitting full-HD portrait decodes at 1/1 -> bilinear to exact target size
    // instead of stepping down to 5/8 = 710x946).
    let bm = decode_scaled(bytes, mw.saturating_mul(2), mh.saturating_mul(2))?;
    let (crop_x0, crop_y0, crop_w, crop_h) = if crop_square {
        let side = bm.w.min(bm.h);
        ((bm.w - side) / 2, (bm.h - side) / 2, side, side)
    } else {
        (0, 0, bm.w, bm.h)
    };
    let (nw, nh) = if crop_square {
        let side = mw.min(mh).min(crop_w).max(1);
        (side, side)
    } else if crop_w > mw || crop_h > mh {
        let sx = mw as f32 / crop_w as f32;
        let sy = mh as f32 / crop_h as f32;
        let scale = sx.min(sy).min(1.0);
        (
            ((crop_w as f32 * scale).round() as u32).max(1),
            ((crop_h as f32 * scale).round() as u32).max(1),
        )
    } else {
        (crop_w, crop_h)
    };

    let resized: Vec<u32> = if !crop_square && nw == bm.w && nh == bm.h {
        bm.pix
    } else {
        let mut dst = Vec::with_capacity(nw as usize * nh as usize);
        let x_ratio = crop_w as f32 / nw as f32;
        let y_ratio = crop_h as f32 / nh as f32;
        for y in 0..nh {
            let fy = crop_y0 as f32 + (y as f32 + 0.5) * y_ratio - 0.5;
            for x in 0..nw {
                let fx = crop_x0 as f32 + (x as f32 + 0.5) * x_ratio - 0.5;
                dst.push(bilinear_sample_xrgb(&bm.pix, bm.w, bm.h, fx, fy));
            }
        }
        dst
    };

    let mut out_len: c_ulong = 0;
    let p = unsafe {
        aginx_img_encode_jpeg(
            resized.as_ptr(),
            nw,
            nh,
            quality.clamp(30, 95),
            &mut out_len,
        )
    };
    if p.is_null() || out_len == 0 {
        return None;
    }
    let out = unsafe { std::slice::from_raw_parts(p, out_len as usize) }.to_vec();
    unsafe { free(p.cast()) };
    Some(EncodedThumb {
        bytes: out,
        w: nw,
        h: nh,
    })
}

/// Fast NEON DCT-scaled decode + JPEG thumbnail re-encode fitting inside `max_w`×`max_h`.
/// Shrinks 300KB+ retina screenshots to ~15–25KB thumbnails so V8 UI layers paint in <5ms
/// without hitting synchronous decode watchdogs.
pub fn encode_jpeg_thumb(bytes: &[u8], max_w: u32, max_h: u32, quality: i32) -> Option<Vec<u8>> {
    encode_jpeg_thumb_sized(bytes, max_w, max_h, quality, false).map(|t| t.bytes)
}

/// Encode an XRGB8888 (`0x00RRGGBB`) framebuffer slice directly to JPEG using NEON libjpeg-turbo.
/// Handles row `pitch >= w` safely (zero-copy when `pitch == w`).
pub fn encode_xrgb_jpeg(
    pix: &[u32],
    w: u32,
    h: u32,
    pitch: usize,
    quality: i32,
) -> Option<Vec<u8>> {
    let wu = w as usize;
    let hu = h as usize;
    if wu == 0 || hu == 0 || pitch < wu {
        return None;
    }
    let needed = (hu - 1).checked_mul(pitch)?.checked_add(wu)?;
    if pix.len() < needed {
        return None;
    }
    let packed: Vec<u32>;
    let ptr = if pitch == wu {
        pix.as_ptr()
    } else {
        packed = (0..hu)
            .flat_map(|y| pix[y * pitch..y * pitch + wu].iter().copied())
            .collect();
        packed.as_ptr()
    };
    let mut out_len: c_ulong = 0;
    let p = unsafe { aginx_img_encode_jpeg(ptr, w, h, quality.clamp(30, 95), &mut out_len) };
    if p.is_null() || out_len == 0 {
        return None;
    }
    let out = unsafe { std::slice::from_raw_parts(p, out_len as usize) }.to_vec();
    unsafe { free(p.cast()) };
    Some(out)
}

/// PNG 路径（纯 Rust png crate）：全尺寸解码 → 与 JPEG 路同合同（不超箱、
/// 保比、可小于箱由调用方居中）。引擎全尺寸截图进同尺寸面板 = n=1 原样，
/// 缩放只为兜底。
fn decode_png_scaled(bytes: &[u8], max_w: u32, max_h: u32) -> Option<Bitmap> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    // EXPAND：调色板/灰度都抬到 RGB(A)8，下面的 match 才只有两形
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let buf_size = reader.output_buffer_size();
    let mut frame = vec![0u8; buf_size];
    let out = reader.next_frame(&mut frame).ok()?;
    let info = reader.info();
    let (w, h) = (info.width, info.height);
    let written = out.buffer_size();
    let pix: Vec<u32> = match (info.color_type, info.bit_depth) {
        (png::ColorType::Rgb, png::BitDepth::Eight) => frame[..written]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[r, g, b]| 0xFF000000 | (r as u32) << 16 | (g as u32) << 8 | b as u32)
            .collect(),
        (png::ColorType::Rgba, png::BitDepth::Eight) => frame[..written]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[r, g, b, _]| 0xFF000000 | (r as u32) << 16 | (g as u32) << 8 | b as u32)
            .collect(),
        (png::ColorType::Grayscale, png::BitDepth::Eight) => frame[..written]
            .iter()
            .map(|g| 0xFF000000 | (*g as u32) << 16 | (*g as u32) << 8 | *g as u32)
            .collect(),
        _ => return None,
    };
    // 最小整数 n 使 1/n 缩放装进箱（n=1 = 原样；同 JPEG「装进箱的最大
    // 输出」精神）。引擎截图进同尺寸面板永远 n=1，缩放只为兜底。
    let mut n = 1u32;
    while (w / n > max_w || h / n > max_h) && (w / n > 1 || h / n > 1) {
        n += 1;
    }
    if n == 1 {
        return Some(Bitmap { w, h, pix });
    }
    let (nw, nh) = (w / n, h / n);
    let mut out_pix = Vec::with_capacity(nw as usize * nh as usize);
    for y in 0..nh {
        for x in 0..nw {
            out_pix.push(pix[(y * n) as usize * w as usize + (x * n) as usize]);
        }
    }
    Some(Bitmap {
        w: nw,
        h: nh,
        pix: out_pix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIX: &[u8] = include_bytes!("../tests/fixtures/grad.jpg");

    #[test]
    fn full_size_decode() {
        let b = decode_scaled(FIX, 64, 48).expect("decode");
        assert_eq!((b.w, b.h), (64, 48));
        assert_eq!(b.pix.len(), 64 * 48);
    }

    #[test]
    fn dct_scaled_decode() {
        // 64x48 through a 16x12 box = exactly the 1/4 DCT scale
        let b = decode_scaled(FIX, 16, 16).expect("decode");
        assert_eq!((b.w, b.h), (16, 12));
    }

    #[test]
    fn gradient_survives_round_trip() {
        // fixture is a horizontal blue→red gradient; JPEG is lossy, so the
        // ends only need to land in the right quarter of the cube. (The X
        // byte of JCS_EXT_BGRX is undefined — 0xff here — and DRM XRGB8888
        // scanout ignores it, so we only ever mask RGB out of the u32.)
        let b = decode_scaled(FIX, 64, 48).expect("decode");
        let px = |x: u32, y: u32| b.pix[y as usize * b.w as usize + x as usize];
        let (l, r) = (px(2, 24), px(61, 24));
        assert!(l & 0xFF > 180, "left should be blue-ish: {l:08x}");
        assert!((l >> 16) & 0xFF < 80, "left should not be red: {l:08x}");
        assert!((r >> 16) & 0xFF > 180, "right should be red-ish: {r:08x}");
        assert!(r & 0xFF < 80, "right should not be blue: {r:08x}");
    }

    #[test]
    fn garbage_returns_none() {
        assert!(decode_scaled(b"not a jpeg at all, really", 100, 100).is_none());
        assert!(decode_scaled(&[], 100, 100).is_none());
    }

    fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(rgba).unwrap();
        out
    }

    #[test]
    fn png_round_trip_full_size() {
        // 2x2: 左红右绿
        let png = encode_png(
            2,
            2,
            &[0xFF, 0, 0, 0xFF, 0, 0xFF, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0, 0xFF, 0, 0xFF],
        );
        let b = decode_scaled(&png, 2, 2).expect("png decode");
        assert_eq!((b.w, b.h), (2, 2));
        assert_eq!(b.pix[0], 0xFFFF0000);
        assert_eq!(b.pix[1], 0xFF00FF00);
    }

    #[test]
    fn png_identity_at_panel_size() {
        // 引擎场景：等宽截图进等宽箱 = 原样不缩（尺寸中性——同合同
        // 与面板无关，n=1 恒等路径的覆盖）
        let w = 960u32;
        let h = 8u32;
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for x in 0..w {
            for _ in 0..h {
                rgba.extend_from_slice(&[x as u8, 0, 0, 0xFF]);
            }
        }
        let png = encode_png(w, h, &rgba);
        let b = decode_scaled(&png, w, h * 2).expect("png decode");
        assert_eq!((b.w, b.h), (w, h));
        assert_eq!(b.pix.len(), (w * h) as usize);
    }

    #[test]
    fn png_downscales_to_fit_box() {
        // 100x100 进 50x50 箱 = 1/2 采样
        let mut rgba = vec![0u8; 100 * 100 * 4];
        for y in 0..100usize {
            for x in 0..100usize {
                let i = (y * 100 + x) * 4;
                rgba[i] = 0x11;
                rgba[i + 3] = 0xFF;
            }
        }
        let png = encode_png(100, 100, &rgba);
        let b = decode_scaled(&png, 50, 50).expect("png decode");
        assert_eq!((b.w, b.h), (50, 50));
        assert_eq!(b.pix.len(), 50 * 50);
        assert_eq!(b.pix[0], 0xFF110000);
    }

    #[test]
    fn png_garbage_returns_none() {
        // PNG magic 开头但内容坏 → 不落 JPEG 路，PNG 路自己返回 None
        assert!(decode_scaled(b"\x89PNG\r\n\x1a\n broken body", 100, 100).is_none());
    }

    #[test]
    fn encode_jpeg_thumb_downscales_and_emits_valid_jpeg() {
        let thumb = encode_jpeg_thumb(FIX, 32, 32, 75).expect("thumb");
        assert!(thumb.starts_with(&[0xFF, 0xD8]));
        let decoded = decode_scaled(&thumb, 64, 64).expect("decode thumb");
        assert!(decoded.w <= 32 && decoded.h <= 32);
    }

    #[test]
    fn encode_jpeg_thumb_sized_square_crops_and_preserves_aspect() {
        // FIX is 64x48 (4:3 landscape). Square crop -> exact 32x32!
        let sq = encode_jpeg_thumb_sized(FIX, 32, 32, 80, true).expect("sq thumb");
        assert_eq!((sq.w, sq.h), (32, 32));
        let dec_sq = decode_scaled(&sq.bytes, 64, 64).expect("decode sq");
        assert_eq!((dec_sq.w, dec_sq.h), (32, 32));

        // Portrait 120x160 PNG fitting 100x160 box preserves exact 3:4 aspect (100x133)
        let png = encode_png(120, 160, &vec![0x80; 120 * 160 * 4]);
        let fit = encode_jpeg_thumb_sized(&png, 100, 160, 82, false).expect("fit thumb");
        assert_eq!((fit.w, fit.h), (100, 133));
    }

    #[test]
    fn encode_xrgb_jpeg_roundtrip_and_bounds() {
        // Positive: padded pitch (w=16, h=12, pitch=20) encodes and decodes back to 16x12
        let (w, h, pitch) = (16usize, 12usize, 20usize);
        let mut fb = vec![0x0011_2233u32; pitch * h];
        for y in 0..h {
            for x in 0..w {
                fb[y * pitch + x] = 0x0020_80D0;
            }
        }
        let jpg = encode_xrgb_jpeg(&fb, w as u32, h as u32, pitch, 88).expect("encode xrgb");
        assert!(jpg.starts_with(&[0xFF, 0xD8]));
        let dec = decode_scaled(&jpg, 64, 64).expect("decode xrgb");
        assert_eq!((dec.w, dec.h), (16, 12));

        // Negative: invalid dimensions, pitch < w, or truncated slice must return None
        assert!(encode_xrgb_jpeg(&fb, 0, 12, 20, 88).is_none());
        assert!(encode_xrgb_jpeg(&fb, 16, 12, 12, 88).is_none());
        assert!(encode_xrgb_jpeg(&fb[..10], 16, 12, 16, 88).is_none());
    }
}
