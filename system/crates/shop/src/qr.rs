//! Pure-Rust QR code → crisp PNG data URL encoder (`data:image/png;base64,...`).
//!
//! Uses `qrcodegen` (zero transitive dependencies) + a minimal RFC 1950/2083
//! stored-block grayscale PNG encoder so `aginx-shop` renders exact, scannable
//! QR codes directly from session-bound URLs (e.g. `https://qr.m.jd.com/p?k=...`)
//! without re-requesting single-use server QR endpoints.

use anyhow::{Context, Result};
use qrcodegen::{QrCode, QrCodeEcc};

/// Encode `payload` as a crisp monochrome PNG data URL (`data:image/png;base64,...`).
pub fn encode_qr_png_data_url(payload: &str) -> Result<String> {
    let png = encode_qr_png_bytes(payload)?;
    Ok(format!("data:image/png;base64,{}", base64_encode(&png)))
}

/// Encode `payload` as a crisp 8-bit grayscale PNG (`6 px/module`, 4-module white border).
pub fn encode_qr_png_bytes(payload: &str) -> Result<Vec<u8>> {
    let qr = QrCode::encode_text(payload, QrCodeEcc::Medium)
        .with_context(|| "生成二维码失败（内容过长或编码异常）")?;
    let modules = qr.size();
    let border = 4i32;
    let scale = 6i32;
    let total_mods = modules + border * 2;
    let width = (total_mods * scale) as u32;
    let height = width;

    // Build raw PNG scanlines: each row = filter byte (0 = None) + width grayscale bytes.
    let stride = 1 + width as usize;
    let mut raw = vec![255u8; stride * height as usize];
    for py in 0..height as usize {
        raw[py * stride] = 0; // PNG filter type 0 (None)
        let my = (py as i32) / scale - border;
        if my < 0 || my >= modules {
            continue;
        }
        let row_start = py * stride + 1;
        for mx in 0..modules {
            if qr.get_module(mx, my) {
                let x0 = ((mx + border) * scale) as usize;
                for dx in 0..scale as usize {
                    raw[row_start + x0 + dx] = 0; // pure black module
                }
            }
        }
    }

    Ok(encode_grayscale_png(width, height, &raw))
}

fn encode_grayscale_png(width: u32, height: u32, raw_scanlines: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw_scanlines.len() + 128);
    // PNG signature
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);

    // IHDR: width(4), height(4), bit_depth=8, color_type=0 (Grayscale), comp=0, filter=0, interlace=0
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // 8-bit depth
    ihdr[9] = 0; // grayscale
    push_png_chunk(&mut out, b"IHDR", &ihdr);

    // IDAT: zlib stream with uncompressed stored deflate blocks (valid RFC 1950 + RFC 1951)
    let zlib = zlib_stored(raw_scanlines);
    push_png_chunk(&mut out, b"IDAT", &zlib);

    // IEND
    push_png_chunk(&mut out, b"IEND", &[]);
    out
}

fn push_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = crc32_update(0xFFFF_FFFF, kind);
    crc = crc32_update(crc, data);
    out.extend_from_slice(&(!crc).to_be_bytes());
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let chunk_cap = 65_535usize;
    let num_blocks = data.len().div_ceil(chunk_cap).max(1);
    let mut z = Vec::with_capacity(2 + data.len() + num_blocks * 5 + 4);
    // zlib header: CMF=0x78 (deflate, 32K window), FLG=0x01 (check bits: (0x78*256+1)%31 == 0)
    z.push(0x78);
    z.push(0x01);

    if data.is_empty() {
        z.push(0x01); // BFINAL=1, BTYPE=00 (stored)
        z.extend_from_slice(&0u16.to_le_bytes());
        z.extend_from_slice(&0xFFFFu16.to_le_bytes());
    } else {
        let mut offset = 0usize;
        while offset < data.len() {
            let end = (offset + chunk_cap).min(data.len());
            let slice = &data[offset..end];
            let is_final = end == data.len();
            let len = slice.len() as u16;
            let nlen = !len;
            z.push(if is_final { 0x01 } else { 0x00 });
            z.extend_from_slice(&len.to_le_bytes());
            z.extend_from_slice(&nlen.to_le_bytes());
            z.extend_from_slice(slice);
            offset = end;
        }
    }

    z.extend_from_slice(&adler32(data).to_be_bytes());
    z
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for &b in data {
        s1 = (s1 + u32::from(b)) % MOD;
        s2 = (s2 + s1) % MOD;
    }
    (s2 << 16) | s1
}

fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    crc
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0usize;
    while i + 3 <= input.len() {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8) | (input[i + 2] as u32);
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        out.push(TABLE[(n & 0x3F) as usize] as char);
        i += 3;
    }
    let rem = input.len() - i;
    if rem == 1 {
        let n = (input[i] as u32) << 16;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rem == 2 {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8);
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        out.push('=');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_jd_qr_into_valid_png_data_url() {
        let payload = "https://qr.m.jd.com/p?k=AAEAIIwhw_NgUZIDMZyO0H_y--xWNI3-KH-Hi21QNjcjWf6W&appid=133";
        let png = encode_qr_png_bytes(payload).expect("encode png");
        assert_eq!(&png[0..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(&png[12..16], b"IHDR");
        let w = u32::from_be_bytes(png[16..20].try_into().unwrap());
        let h = u32::from_be_bytes(png[20..24].try_into().unwrap());
        assert_eq!(w, h);
        assert!(w >= 180 && w <= 400, "unexpected QR png width {w}");
        // Must end with IEND chunk
        let n = png.len();
        assert_eq!(&png[n - 8..n - 4], b"IEND");

        let data_url = encode_qr_png_data_url(payload).expect("data url");
        assert!(data_url.starts_with("data:image/png;base64,iVBORw0KGgo"));
    }
}
