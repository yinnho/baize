//! Pure-Rust Zero-Dependency HLS (`.m3u8`) + MPEG-TS (`.ts`) Demuxer (`media_hls.rs`).
//!
//! Features:
//! - Master Playlist (`#EXT-X-STREAM-INF`) variant auto-selection + Media Playlist (`#EXTINF`)
//! - Pure-Rust FIPS-197 AES-128-CBC segment decryption (`#EXT-X-KEY:METHOD=AES-128`)
//! - 188-byte MPEG-TS PAT/PMT/PES parser emitting Annex-B H.264 / H.265 video access units
//!   (with SPS/PPS/VPS tracking) + raw AAC-ADTS / MP3 audio frames into a shared `HlsAudioBridge`
//! - Exact segment-level Seek (`seek_ms`) + 1-segment background prefetch (zero duplicate download)

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use crate::media_demux::{VideoCodec, VideoTrackInfo};
use crate::media_http::{fetch_url_bytes, resolve_relative_url};

const MAX_PLAYLIST_BYTES: usize = 4 * 1024 * 1024;
const MAX_SEGMENT_BYTES: usize = 48 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HlsAudioCodec {
    AacAdts,
    Mp3,
}

#[derive(Debug, Clone)]
pub struct HlsAudioPacket {
    pub codec: HlsAudioCodec,
    pub pts_ms: u64,
    pub data: Vec<u8>,
}

struct HlsAudioPipeInner {
    queue: VecDeque<HlsAudioPacket>,
    generation: u64,
    eof: bool,
    closed: bool,
}

/// Lock-free-style bounded audio packet pipe shared between `HlsDemuxer` (producer) and
/// `AudioPlayer` (consumer) so each `.ts` segment is downloaded & demuxed only ONCE.
pub struct HlsAudioBridge {
    inner: Mutex<HlsAudioPipeInner>,
    cv: Condvar,
    dur_ms: AtomicU64,
}

impl HlsAudioBridge {
    pub fn new(dur_ms: u64) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(HlsAudioPipeInner {
                queue: VecDeque::with_capacity(256),
                generation: 0,
                eof: false,
                closed: false,
            }),
            cv: Condvar::new(),
            dur_ms: AtomicU64::new(dur_ms),
        })
    }

    pub fn dur_ms(&self) -> u64 {
        self.dur_ms.load(Ordering::Relaxed)
    }

    pub fn reset_for_seek(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.queue.clear();
            g.generation = g.generation.wrapping_add(1);
            g.eof = false;
            self.cv.notify_all();
        }
    }

    pub fn push(&self, pkt: HlsAudioPacket) {
        if let Ok(mut g) = self.inner.lock() {
            if g.closed {
                return;
            }
            if g.queue.len() >= 1024 {
                g.queue.pop_front();
            }
            g.queue.push_back(pkt);
            self.cv.notify_one();
        }
    }

    pub fn mark_eof(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.eof = true;
            self.cv.notify_all();
        }
    }

    pub fn close(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.closed = true;
            g.queue.clear();
            self.cv.notify_all();
        }
    }

    /// Pop the next audio packet, waiting up to `timeout_ms` if empty. Returns
    /// `(Some((pkt, generation)), false)` on packet, `(None, true)` on clean EOF/closed,
    /// `(None, false)` on timeout.
    pub fn pop_wait(&self, timeout_ms: u64) -> (Option<(HlsAudioPacket, u64)>, bool) {
        let Ok(mut g) = self.inner.lock() else {
            return (None, true);
        };
        if let Some(pkt) = g.queue.pop_front() {
            return (Some((pkt, g.generation)), false);
        }
        if g.closed || g.eof {
            return (None, true);
        }
        let Ok((mut g2, _)) = self
            .cv
            .wait_timeout(g, std::time::Duration::from_millis(timeout_ms))
        else {
            return (None, true);
        };
        if let Some(pkt) = g2.queue.pop_front() {
            return (Some((pkt, g2.generation)), false);
        }
        (None, g2.closed || g2.eof)
    }
}

// ============================================================================
// Pure-Rust M3U8 Playlist Parser (Master + Media + AES-128 Key Metadata)
// ============================================================================

#[derive(Debug, Clone)]
pub struct HlsKeySpec {
    pub uri: String,
    pub iv: Option<[u8; 16]>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct HlsSegment {
    pub url: String,
    pub start_ms: u64,
    pub dur_ms: u64,
    pub media_seq: u64,
    pub key: Option<HlsKeySpec>,
    pub discontinuity: bool,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum ParsedM3u8 {
    Master(Vec<(u64, u32, u32, String)>), // (bandwidth, width, height, resolved_url)
    Media {
        segments: Vec<HlsSegment>,
        total_dur_ms: u64,
        has_endlist: bool,
        has_fmp4_map: bool,
    },
}

fn parse_attr_str(line: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=");
    let idx = line.find(&needle)?;
    let rest = &line[idx + needle.len()..];
    if let Some(stripped) = rest.strip_prefix('"') {
        let end = stripped.find('"')?;
        Some(stripped[..end].to_string())
    } else {
        let end = rest.find(',').unwrap_or(rest.len());
        Some(rest[..end].trim().to_string())
    }
}

fn parse_hex_iv(raw: &str) -> Option<[u8; 16]> {
    let h = raw
        .trim()
        .strip_prefix("0x")
        .or_else(|| raw.trim().strip_prefix("0X"))
        .unwrap_or(raw.trim());
    if h.is_empty() || h.len() > 32 {
        return None;
    }
    let padded = format!("{h:0>32}");
    let bytes = hex::decode(padded).ok()?;
    if bytes.len() != 16 {
        return None;
    }
    let mut out = [0u8; 16];
    out.copy_from_slice(&bytes);
    Some(out)
}

pub fn parse_m3u8(text: &str, base_url: &str) -> Result<ParsedM3u8, String> {
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if !trimmed.starts_with("#EXTM3U") {
        return Err("无效 M3U8：缺少 #EXTM3U 文件头".into());
    }

    let lines: Vec<&str> = trimmed
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    // 1. Check Master Playlist (`#EXT-X-STREAM-INF`)
    let mut variants = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        if line.starts_with("#EXT-X-STREAM-INF:") {
            let bw = parse_attr_str(line, "BANDWIDTH")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let (mut w, mut h) = (0u32, 0u32);
            if let Some(res) = parse_attr_str(line, "RESOLUTION")
                && let Some((ws, hs)) = res.split_once('x').or_else(|| res.split_once('X'))
            {
                w = ws.parse().unwrap_or(0);
                h = hs.parse().unwrap_or(0);
            }
            // Next non-comment line is the variant URI
            let mut j = i + 1;
            while j < lines.len() && lines[j].starts_with('#') {
                j += 1;
            }
            if j < lines.len() {
                variants.push((bw, w, h, resolve_relative_url(base_url, lines[j])));
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    if !variants.is_empty() {
        return Ok(ParsedM3u8::Master(variants));
    }

    // 2. Parse Media Playlist (`#EXTINF`)
    let mut media_seq: u64 = 0;
    let mut cur_key: Option<HlsKeySpec> = None;
    let mut cur_dur_ms: Option<u64> = None;
    let mut pending_discont = false;
    let mut has_endlist = false;
    let mut has_fmp4_map = false;
    let mut cursor_ms: u64 = 0;
    let mut segments = Vec::new();

    for line in lines {
        if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            media_seq = rest.trim().parse().unwrap_or(0);
        } else if line.starts_with("#EXT-X-MAP:") {
            has_fmp4_map = true;
        } else if line == "#EXT-X-DISCONTINUITY" {
            pending_discont = true;
        } else if line == "#EXT-X-ENDLIST" {
            has_endlist = true;
        } else if line.starts_with("#EXT-X-KEY:") {
            let method = parse_attr_str(line, "METHOD")
                .unwrap_or_else(|| "NONE".into())
                .to_ascii_uppercase();
            if method == "NONE" {
                cur_key = None;
            } else if method == "AES-128" {
                if let Some(uri) = parse_attr_str(line, "URI") {
                    let iv = parse_attr_str(line, "IV").and_then(|s| parse_hex_iv(&s));
                    cur_key = Some(HlsKeySpec {
                        uri: resolve_relative_url(base_url, &uri),
                        iv,
                    });
                }
            } else {
                return Err(format!("暂不支持的 HLS 加密方式：{method}"));
            }
        } else if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let num_s = rest.split(',').next().unwrap_or("0").trim();
            let secs = num_s.parse::<f64>().unwrap_or(0.0).max(0.0);
            cur_dur_ms = Some((secs * 1000.0).round() as u64);
        } else if !line.starts_with('#') {
            if let Some(dur_ms) = cur_dur_ms.take() {
                let seq = media_seq + segments.len() as u64;
                segments.push(HlsSegment {
                    url: resolve_relative_url(base_url, line),
                    start_ms: cursor_ms,
                    dur_ms,
                    media_seq: seq,
                    key: cur_key.clone(),
                    discontinuity: pending_discont,
                });
                cursor_ms = cursor_ms.saturating_add(dur_ms);
                pending_discont = false;
            }
        }
    }

    if segments.is_empty() {
        return Err("M3U8 播放列表内未找到任何视频切片".into());
    }
    Ok(ParsedM3u8::Media {
        segments,
        total_dur_ms: if has_endlist { cursor_ms } else { 0 },
        has_endlist,
        has_fmp4_map,
    })
}

// ============================================================================
// Pure-Rust FIPS-197 AES-128-CBC Decryptor (Zero Extra Dependencies)
// ============================================================================

const AES_SBOX: [u8; 256] = [
    0x63,0x7c,0x77,0x7b,0xf2,0x6b,0x6f,0xc5,0x30,0x01,0x67,0x2b,0xfe,0xd7,0xab,0x76,
    0xca,0x82,0xc9,0x7d,0xfa,0x59,0x47,0xf0,0xad,0xd4,0xa2,0xaf,0x9c,0xa4,0x72,0xc0,
    0xb7,0xfd,0x93,0x26,0x36,0x3f,0xf7,0xcc,0x34,0xa5,0xe5,0xf1,0x71,0xd8,0x31,0x15,
    0x04,0xc7,0x23,0xc3,0x18,0x96,0x05,0x9a,0x07,0x12,0x80,0xe2,0xeb,0x27,0xb2,0x75,
    0x09,0x83,0x2c,0x1a,0x1b,0x6e,0x5a,0xa0,0x52,0x3b,0xd6,0xb3,0x29,0xe3,0x2f,0x84,
    0x53,0xd1,0x00,0xed,0x20,0xfc,0xb1,0x5b,0x6a,0xcb,0xbe,0x39,0x4a,0x4c,0x58,0xcf,
    0xd0,0xef,0xaa,0xfb,0x43,0x4d,0x33,0x85,0x45,0xf9,0x02,0x7f,0x50,0x3c,0x9f,0xa8,
    0x51,0xa3,0x40,0x8f,0x92,0x9d,0x38,0xf5,0xbc,0xb6,0xda,0x21,0x10,0xff,0xf3,0xd2,
    0xcd,0x0c,0x13,0xec,0x5f,0x97,0x44,0x17,0xc4,0xa7,0x7e,0x3d,0x64,0x5d,0x19,0x73,
    0x60,0x81,0x4f,0xdc,0x22,0x2a,0x90,0x88,0x46,0xee,0xb8,0x14,0xde,0x5e,0x0b,0xdb,
    0xe0,0x32,0x3a,0x0a,0x49,0x06,0x24,0x5c,0xc2,0xd3,0xac,0x62,0x91,0x95,0xe4,0x79,
    0xe7,0xc8,0x37,0x6d,0x8d,0xd5,0x4e,0xa9,0x6c,0x56,0xf4,0xea,0x65,0x7a,0xae,0x08,
    0xba,0x78,0x25,0x2e,0x1c,0xa6,0xb4,0xc6,0xe8,0xdd,0x74,0x1f,0x4b,0xbd,0x8b,0x8a,
    0x70,0x3e,0xb5,0x66,0x48,0x03,0xf6,0x0e,0x61,0x35,0x57,0xb9,0x86,0xc1,0x1d,0x9e,
    0xe1,0xf8,0x98,0x11,0x69,0xd9,0x8e,0x94,0x9b,0x1e,0x87,0xe9,0xce,0x55,0x28,0xdf,
    0x8c,0xa1,0x89,0x0d,0xbf,0xe6,0x42,0x68,0x41,0x99,0x2d,0x0f,0xb0,0x54,0xbb,0x16,
];

const AES_INV_SBOX: [u8; 256] = [
    0x52,0x09,0x6a,0xd5,0x30,0x36,0xa5,0x38,0xbf,0x40,0xa3,0x9e,0x81,0xf3,0xd7,0xfb,
    0x7c,0xe3,0x39,0x82,0x9b,0x2f,0xff,0x87,0x34,0x8e,0x43,0x44,0xc4,0xde,0xe9,0xcb,
    0x54,0x7b,0x94,0x32,0xa6,0xc2,0x23,0x3d,0xee,0x4c,0x95,0x0b,0x42,0xfa,0xc3,0x4e,
    0x08,0x2e,0xa1,0x66,0x28,0xd9,0x24,0xb2,0x76,0x5b,0xa2,0x49,0x6d,0x8b,0xd1,0x25,
    0x72,0xf8,0xf6,0x64,0x86,0x68,0x98,0x16,0xd4,0xa4,0x5c,0xcc,0x5d,0x65,0xb6,0x92,
    0x6c,0x70,0x48,0x50,0xfd,0xed,0xb9,0xda,0x5e,0x15,0x46,0x57,0xa7,0x8d,0x9d,0x84,
    0x90,0xd8,0xab,0x00,0x8c,0xbc,0xd3,0x0a,0xf7,0xe4,0x58,0x05,0xb8,0xb3,0x45,0x06,
    0xd0,0x2c,0x1e,0x8f,0xca,0x3f,0x0f,0x02,0xc1,0xaf,0xbd,0x03,0x01,0x13,0x8a,0x6b,
    0x3a,0x91,0x11,0x41,0x4f,0x67,0xdc,0xea,0x97,0xf2,0xcf,0xce,0xf0,0xb4,0xe6,0x73,
    0x96,0xac,0x74,0x22,0xe7,0xad,0x35,0x85,0xe2,0xf9,0x37,0xe8,0x1c,0x75,0xdf,0x6e,
    0x47,0xf1,0x1a,0x71,0x1d,0x29,0xc5,0x89,0x6f,0xb7,0x62,0x0e,0xaa,0x18,0xbe,0x1b,
    0xfc,0x56,0x3e,0x4b,0xc6,0xd2,0x79,0x20,0x9a,0xdb,0xc0,0xfe,0x78,0xcd,0x5a,0xf4,
    0x1f,0xdd,0xa8,0x33,0x88,0x07,0xc7,0x31,0xb1,0x12,0x10,0x59,0x27,0x80,0xec,0x5f,
    0x60,0x51,0x7f,0xa9,0x19,0xb5,0x4a,0x0d,0x2d,0xe5,0x7a,0x9f,0x93,0xc9,0x9c,0xef,
    0xa0,0xe0,0x3b,0x4d,0xae,0x2a,0xf5,0xb0,0xc8,0xeb,0xbb,0x3c,0x83,0x53,0x99,0x61,
    0x17,0x2b,0x04,0x7e,0xba,0x77,0xd6,0x26,0xe1,0x69,0x14,0x63,0x55,0x21,0x0c,0x7d,
];

const AES_RCON: [u8; 10] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x1b, 0x36];

#[inline]
fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            p ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1b;
        }
        b >>= 1;
    }
    p
}

fn aes128_expand_key(key: &[u8; 16]) -> [[u8; 16]; 11] {
    let mut rk = [[0u8; 16]; 11];
    rk[0] = *key;
    for r in 1..=10 {
        let prev = rk[r - 1];
        let mut t = [prev[13], prev[14], prev[15], prev[12]];
        for b in &mut t {
            *b = AES_SBOX[*b as usize];
        }
        t[0] ^= AES_RCON[r - 1];
        for i in 0..4 {
            rk[r][i] = prev[i] ^ t[i];
        }
        for i in 4..16 {
            rk[r][i] = rk[r][i - 4] ^ prev[i];
        }
    }
    rk
}

fn aes128_decrypt_block(rk: &[[u8; 16]; 11], input: &[u8; 16]) -> [u8; 16] {
    let mut s = *input;
    for i in 0..16 {
        s[i] ^= rk[10][i];
    }
    for round in (1..10).rev() {
        // InvShiftRows
        let mut t = s;
        t[1] = s[13]; t[5] = s[1]; t[9] = s[5]; t[13] = s[9];
        t[2] = s[10]; t[6] = s[14]; t[10] = s[2]; t[14] = s[6];
        t[3] = s[7]; t[7] = s[11]; t[11] = s[15]; t[15] = s[3];
        // InvSubBytes + AddRoundKey
        for i in 0..16 {
            s[i] = AES_INV_SBOX[t[i] as usize] ^ rk[round][i];
        }
        // InvMixColumns
        for c in 0..4 {
            let b = c * 4;
            let (s0, s1, s2, s3) = (s[b], s[b + 1], s[b + 2], s[b + 3]);
            s[b] = gf_mul(s0, 14) ^ gf_mul(s1, 11) ^ gf_mul(s2, 13) ^ gf_mul(s3, 9);
            s[b + 1] = gf_mul(s0, 9) ^ gf_mul(s1, 14) ^ gf_mul(s2, 11) ^ gf_mul(s3, 13);
            s[b + 2] = gf_mul(s0, 13) ^ gf_mul(s1, 9) ^ gf_mul(s2, 14) ^ gf_mul(s3, 11);
            s[b + 3] = gf_mul(s0, 11) ^ gf_mul(s1, 13) ^ gf_mul(s2, 9) ^ gf_mul(s3, 14);
        }
    }
    // Final round (no InvMixColumns)
    let mut t = s;
    t[1] = s[13]; t[5] = s[1]; t[9] = s[5]; t[13] = s[9];
    t[2] = s[10]; t[6] = s[14]; t[10] = s[2]; t[14] = s[6];
    t[3] = s[7]; t[7] = s[11]; t[11] = s[15]; t[15] = s[3];
    for i in 0..16 {
        s[i] = AES_INV_SBOX[t[i] as usize] ^ rk[0][i];
    }
    s
}

/// Decrypt an HLS AES-128-CBC encrypted segment in place and strip PKCS#7 padding.
pub fn aes128_cbc_decrypt(key: &[u8; 16], iv: &[u8; 16], data: &[u8]) -> Result<Vec<u8>, String> {
    if data.is_empty() || !data.len().is_multiple_of(16) {
        return Err(format!("AES-128 密文长度非法（{} 字节）", data.len()));
    }
    let rk = aes128_expand_key(key);
    let mut out = Vec::with_capacity(data.len());
    let mut prev = *iv;
    for chunk in data.chunks_exact(16) {
        let mut blk = [0u8; 16];
        blk.copy_from_slice(chunk);
        let mut dec = aes128_decrypt_block(&rk, &blk);
        for i in 0..16 {
            dec[i] ^= prev[i];
        }
        out.extend_from_slice(&dec);
        prev = blk;
    }
    if let Some(&pad) = out.last() {
        let p = pad as usize;
        if p >= 1 && p <= 16 && p <= out.len() && out[out.len() - p..].iter().all(|&b| b == pad) {
            out.truncate(out.len() - p);
        }
    }
    Ok(out)
}

// ============================================================================
// Pure-Rust 188-byte MPEG-TS Demuxer (PAT/PMT + Video H.264/HEVC + Audio AAC/MP3)
// ============================================================================

struct DemuxedTsSegment {
    video_codec: Option<VideoCodec>,
    video_frames: Vec<(u64, bool, Vec<u8>)>, // (pts_ms, is_keyframe, annexb_bytes)
    audio_packets: Vec<HlsAudioPacket>,
}

fn parse_pes_pts_90khz(buf: &[u8]) -> Option<u64> {
    if buf.len() < 5 {
        return None;
    }
    let p0 = ((buf[0] as u64 >> 1) & 0x07) << 30;
    let p1 = (buf[1] as u64) << 22;
    let p2 = ((buf[2] as u64 >> 1) & 0x7F) << 15;
    let p3 = (buf[3] as u64) << 7;
    let p4 = (buf[4] as u64 >> 1) & 0x7F;
    Some(p0 | p1 | p2 | p3 | p4)
}

fn detect_annexb_keyframe(codec: VideoCodec, data: &[u8]) -> bool {
    let mut i = 0usize;
    while i + 4 < data.len() {
        let sc = if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            3
        } else if i + 4 < data.len()
            && data[i] == 0
            && data[i + 1] == 0
            && data[i + 2] == 0
            && data[i + 3] == 1
        {
            4
        } else {
            i += 1;
            continue;
        };
        let hdr = data[i + sc];
        match codec {
            VideoCodec::H264 => {
                let nt = hdr & 0x1F;
                if nt == 5 || nt == 7 {
                    return true;
                }
            }
            VideoCodec::Hevc => {
                let nt = (hdr >> 1) & 0x3F;
                if matches!(nt, 19..=21 | 32 | 33) {
                    return true;
                }
            }
            VideoCodec::Vp9 => return true,
        }
        i += sc + 1;
    }
    false
}

/// Extract the first SPS/PPS/VPS Annex-B NALs from a keyframe (for `VideoTrackInfo` metadata).
fn extract_param_sets_annexb(codec: VideoCodec, data: &[u8]) -> Vec<u8> {
    let mut starts = Vec::new();
    let mut i = 0usize;
    while i + 3 < data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push((i, 3usize));
            i += 3;
        } else if i + 4 < data.len()
            && data[i] == 0
            && data[i + 1] == 0
            && data[i + 2] == 0
            && data[i + 3] == 1
        {
            starts.push((i, 4usize));
            i += 4;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::new();
    for (idx, &(pos, sc)) in starts.iter().enumerate() {
        let end = starts.get(idx + 1).map(|&(p, _)| p).unwrap_or(data.len());
        if pos + sc >= end {
            continue;
        }
        let hdr = data[pos + sc];
        let keep = match codec {
            VideoCodec::H264 => matches!(hdr & 0x1F, 7 | 8),
            VideoCodec::Hevc => matches!((hdr >> 1) & 0x3F, 32..=34),
            VideoCodec::Vp9 => false,
        };
        if keep {
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(&data[pos + sc..end]);
        }
    }
    out
}

fn flush_pes(
    pes: &[u8],
    is_video: bool,
    video_codec: VideoCodec,
    audio_codec: HlsAudioCodec,
    seg_base_ms: u64,
    first_pts_90k: &mut Option<u64>,
    video_frames: &mut Vec<(u64, bool, Vec<u8>)>,
    audio_packets: &mut Vec<HlsAudioPacket>,
) {
    if pes.len() < 9 || pes[0] != 0 || pes[1] != 0 || pes[2] != 1 {
        return;
    }
    let pes_packet_len = u16::from_be_bytes([pes[4], pes[5]]) as usize;
    let pes_end = if pes_packet_len > 0 {
        (6 + pes_packet_len).min(pes.len())
    } else {
        pes.len()
    };
    let flags = pes[7];
    let hdr_data_len = pes[8] as usize;
    let payload_off = 9 + hdr_data_len;
    if payload_off >= pes_end {
        return;
    }
    let pts_ms = if (flags & 0x80) != 0 && pes_end >= 14 {
        if let Some(p90) = parse_pes_pts_90khz(&pes[9..14]) {
            let base = *first_pts_90k.get_or_insert(p90);
            let rel = p90.wrapping_sub(base) & ((1u64 << 33) - 1);
            // Guard against B-frame PTS slightly before first_pts_90k
            let rel_ms = if rel > (1u64 << 32) { 0 } else { rel / 90 };
            seg_base_ms.saturating_add(rel_ms)
        } else {
            seg_base_ms
        }
    } else {
        seg_base_ms
    };
    let payload = &pes[payload_off..pes_end];
    if payload.is_empty() {
        return;
    }
    if is_video {
        let kf = detect_annexb_keyframe(video_codec, payload);
        video_frames.push((pts_ms, kf, payload.to_vec()));
    } else {
        audio_packets.push(HlsAudioPacket {
            codec: audio_codec,
            pts_ms,
            data: payload.to_vec(),
        });
    }
}

/// Demux a single decrypted 188-byte MPEG-TS segment into video Annex-B frames + audio packets.
fn demux_mpegts_segment(raw: &[u8], seg_base_ms: u64) -> DemuxedTsSegment {
    // Some CDNs prepend fake PNG/GIF header bytes before the first 0x47 TS sync byte!
    let mut start = 0usize;
    while start + 188 * 2 < raw.len() {
        if raw[start] == 0x47 && raw[start + 188] == 0x47 {
            break;
        }
        start += 1;
    }
    let data = if start + 188 <= raw.len() && raw[start] == 0x47 {
        &raw[start..]
    } else {
        raw
    };

    let mut pmt_pid: Option<u16> = None;
    let mut video_pid: Option<u16> = None;
    let mut video_codec: Option<VideoCodec> = None;
    let mut audio_pid: Option<u16> = None;
    let mut audio_codec: HlsAudioCodec = HlsAudioCodec::AacAdts;

    let mut vid_pes: Vec<u8> = Vec::new();
    let mut aud_pes: Vec<u8> = Vec::new();
    let mut first_pts_90k: Option<u64> = None;
    let mut video_frames = Vec::new();
    let mut audio_packets = Vec::new();

    for pkt in data.chunks_exact(188) {
        if pkt[0] != 0x47 {
            continue;
        }
        let pusi = (pkt[1] & 0x40) != 0;
        let pid = (((pkt[1] & 0x1F) as u16) << 8) | pkt[2] as u16;
        let afc = (pkt[3] >> 4) & 0x03;
        if afc == 0 || afc == 2 {
            continue; // no payload
        }
        let mut off = 4usize;
        if afc == 3 {
            let af_len = pkt[4] as usize;
            off = 5 + af_len;
            if off >= 188 {
                continue;
            }
        }
        let payload = &pkt[off..188];

        // PAT (PID 0x0000) -> discover PMT PID
        if pid == 0x0000 && pusi && payload.len() >= 13 {
            let ptr = payload[0] as usize;
            let s = 1 + ptr;
            if s + 12 <= payload.len() && payload[s] == 0x00 {
                let sec_len = ((((payload[s + 1] & 0x0F) as usize) << 8) | payload[s + 2] as usize)
                    .min(payload.len().saturating_sub(s + 3));
                let mut p = s + 8;
                let end = (s + 3 + sec_len).saturating_sub(4).min(payload.len());
                while p + 4 <= end {
                    let prog_num = ((payload[p] as u16) << 8) | payload[p + 1] as u16;
                    let found_pid = (((payload[p + 2] & 0x1F) as u16) << 8) | payload[p + 3] as u16;
                    if prog_num != 0 {
                        pmt_pid = Some(found_pid);
                        break;
                    }
                    p += 4;
                }
            }
            continue;
        }

        // PMT -> discover Video & Audio elementary stream PIDs and codecs
        if Some(pid) == pmt_pid && pusi && payload.len() >= 16 {
            let ptr = payload[0] as usize;
            let s = 1 + ptr;
            if s + 12 <= payload.len() && payload[s] == 0x02 {
                let sec_len = ((((payload[s + 1] & 0x0F) as usize) << 8) | payload[s + 2] as usize)
                    .min(payload.len().saturating_sub(s + 3));
                let prog_info_len = (((payload[s + 10] & 0x0F) as usize) << 8) | payload[s + 11] as usize;
                let mut p = s + 12 + prog_info_len;
                let end = (s + 3 + sec_len).saturating_sub(4).min(payload.len());
                while p + 5 <= end {
                    let stype = payload[p];
                    let epid = (((payload[p + 1] & 0x1F) as u16) << 8) | payload[p + 2] as u16;
                    let es_info_len = (((payload[p + 3] & 0x0F) as usize) << 8) | payload[p + 4] as usize;
                    match stype {
                        0x1B if video_pid.is_none() => {
                            video_pid = Some(epid);
                            video_codec = Some(VideoCodec::H264);
                        }
                        0x24 if video_pid.is_none() => {
                            video_pid = Some(epid);
                            video_codec = Some(VideoCodec::Hevc);
                        }
                        0x0F if audio_pid.is_none() => {
                            audio_pid = Some(epid);
                            audio_codec = HlsAudioCodec::AacAdts;
                        }
                        0x03 | 0x04 if audio_pid.is_none() => {
                            audio_pid = Some(epid);
                            audio_codec = HlsAudioCodec::Mp3;
                        }
                        _ => {}
                    }
                    p += 5 + es_info_len;
                }
            }
            continue;
        }

        if Some(pid) == video_pid {
            if pusi && !vid_pes.is_empty() {
                flush_pes(
                    &vid_pes,
                    true,
                    video_codec.unwrap_or(VideoCodec::H264),
                    audio_codec,
                    seg_base_ms,
                    &mut first_pts_90k,
                    &mut video_frames,
                    &mut audio_packets,
                );
                vid_pes.clear();
            }
            vid_pes.extend_from_slice(payload);
        } else if Some(pid) == audio_pid {
            if pusi && !aud_pes.is_empty() {
                flush_pes(
                    &aud_pes,
                    false,
                    video_codec.unwrap_or(VideoCodec::H264),
                    audio_codec,
                    seg_base_ms,
                    &mut first_pts_90k,
                    &mut video_frames,
                    &mut audio_packets,
                );
                aud_pes.clear();
            }
            aud_pes.extend_from_slice(payload);
        }
    }

    if !vid_pes.is_empty() {
        flush_pes(
            &vid_pes,
            true,
            video_codec.unwrap_or(VideoCodec::H264),
            audio_codec,
            seg_base_ms,
            &mut first_pts_90k,
            &mut video_frames,
            &mut audio_packets,
        );
    }
    if !aud_pes.is_empty() {
        flush_pes(
            &aud_pes,
            false,
            video_codec.unwrap_or(VideoCodec::H264),
            audio_codec,
            seg_base_ms,
            &mut first_pts_90k,
            &mut video_frames,
            &mut audio_packets,
        );
    }

    DemuxedTsSegment {
        video_codec,
        video_frames,
        audio_packets,
    }
}

// ============================================================================
// Streaming HLS Demuxer (`HlsDemuxer` — plugs directly into `VideoDemuxer`)
// ============================================================================

pub struct HlsDemuxer {
    pub info: VideoTrackInfo,
    headers: Vec<(String, String)>,
    segments: Vec<HlsSegment>,
    next_seg_idx: usize,
    pending_video: VecDeque<(u64, bool, Vec<u8>)>,
    key_cache: HashMap<String, [u8; 16]>,
    audio_bridge: Arc<HlsAudioBridge>,
    prefetch_slot: Arc<Mutex<Option<(usize, Result<Vec<u8>, String>)>>>,
    prefetch_cancel: Arc<AtomicBool>,
}

impl HlsDemuxer {
    /// Fetch and resolve an HLS `.m3u8` URL (automatically picking the best variant if Master),
    /// probe the first `.ts` segment to detect exact video codec + SPS/PPS, and return both
    /// `(HlsDemuxer, Arc<HlsAudioBridge>)`.
    pub fn open(
        url: &str,
        headers: Vec<(String, String)>,
    ) -> Result<(Self, Arc<HlsAudioBridge>), String> {
        let mut cur_url = url.to_string();
        let mut hint_w = 1920u32;
        let mut hint_h = 1080u32; // D14-exempt: standard 1080p video height hint
        let mut media_segments: Option<(Vec<HlsSegment>, u64)> = None;

        for _depth in 0..3 {
            let (raw, final_url, _) = fetch_url_bytes(&cur_url, &headers, 20, MAX_PLAYLIST_BYTES)?;
            let text = String::from_utf8_lossy(&raw);
            match parse_m3u8(&text, &final_url)? {
                ParsedM3u8::Master(mut variants) => {
                    // Prefer 1080p/highest bandwidth stream
                    variants.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
                    let (_, vw, vh, best_url) = variants.remove(0);
                    if vw > 0 && vh > 0 {
                        hint_w = vw;
                        hint_h = vh;
                    }
                    cur_url = best_url;
                }
                ParsedM3u8::Media {
                    segments,
                    total_dur_ms,
                    has_fmp4_map,
                    ..
                } => {
                    if has_fmp4_map {
                        return Err("暂不支持 fMP4/CMAF 切片 HLS（请切换线路）".into());
                    }
                    media_segments = Some((segments, total_dur_ms));
                    break;
                }
            }
        }

        let (segments, total_dur_ms) =
            media_segments.ok_or_else(|| "HLS 播放列表嵌套过深，未找到媒体切片".to_string())?;
        let audio_bridge = HlsAudioBridge::new(total_dur_ms);

        let mut demux = Self {
            info: VideoTrackInfo {
                codec: VideoCodec::H264,
                container: "HLS",
                width: hint_w,
                height: hint_h,
                dur_ms: total_dur_ms,
                bt709: hint_w >= 1280 || hint_h >= 720,
                nal_len_size: 4,
                codec_config_annexb: Vec::new(),
            },
            headers,
            segments,
            next_seg_idx: 0,
            pending_video: VecDeque::new(),
            key_cache: HashMap::new(),
            audio_bridge: Arc::clone(&audio_bridge),
            prefetch_slot: Arc::new(Mutex::new(None)),
            prefetch_cancel: Arc::new(AtomicBool::new(false)),
        };

        // Load segment 0 immediately to confirm actual codec (H.264 vs H.265) & warm audio pipe
        demux.load_next_segment()?;
        Ok((demux, audio_bridge))
    }

    fn resolve_key(&mut self, spec: &HlsKeySpec) -> Result<[u8; 16], String> {
        if let Some(k) = self.key_cache.get(&spec.uri) {
            return Ok(*k);
        }
        let (bytes, _, _) = fetch_url_bytes(&spec.uri, &self.headers, 15, 1024)?;
        if bytes.len() != 16 {
            return Err(format!("HLS AES-128 密钥长度异常（{} 字节）", bytes.len()));
        }
        let mut k = [0u8; 16];
        k.copy_from_slice(&bytes);
        self.key_cache.insert(spec.uri.clone(), k);
        Ok(k)
    }

    fn spawn_prefetch(&self, seg_idx: usize) {
        let Some(seg) = self.segments.get(seg_idx) else {
            return;
        };
        let url = seg.url.clone();
        let headers = self.headers.clone();
        let slot = Arc::clone(&self.prefetch_slot);
        let cancel = Arc::clone(&self.prefetch_cancel);
        let _ = std::thread::Builder::new()
            .name("baize-hls-pf".into())
            .spawn(move || {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let res = fetch_url_bytes(&url, &headers, 20, MAX_SEGMENT_BYTES).map(|(b, _, _)| b);
                if !cancel.load(Ordering::Relaxed)
                    && let Ok(mut g) = slot.lock()
                {
                    *g = Some((seg_idx, res));
                }
            });
    }

    fn load_next_segment(&mut self) -> Result<bool, String> {
        let Some(seg) = self.segments.get(self.next_seg_idx).cloned() else {
            self.audio_bridge.mark_eof();
            return Ok(false);
        };
        let idx = self.next_seg_idx;
        self.next_seg_idx += 1;

        // Use prefetched bytes if ready, else fetch synchronously
        let prefetched = self
            .prefetch_slot
            .lock()
            .ok()
            .and_then(|mut g| {
                if g.as_ref().map(|(i, _)| *i) == Some(idx) {
                    g.take().map(|(_, r)| r)
                } else {
                    None
                }
            });
        let raw_bytes = match prefetched {
            Some(r) => r?,
            None => fetch_url_bytes(&seg.url, &self.headers, 25, MAX_SEGMENT_BYTES)?.0,
        };

        // Kick off prefetch of next segment while we decrypt + demux + play this one
        self.spawn_prefetch(self.next_seg_idx);

        let ts_bytes = if let Some(ref kspec) = seg.key {
            let key = self.resolve_key(kspec)?;
            let iv = kspec.iv.unwrap_or_else(|| {
                let mut v = [0u8; 16];
                v[8..16].copy_from_slice(&seg.media_seq.to_be_bytes());
                v
            });
            aes128_cbc_decrypt(&key, &iv, &raw_bytes)?
        } else {
            raw_bytes
        };

        let parsed = demux_mpegts_segment(&ts_bytes, seg.start_ms);
        if let Some(vc) = parsed.video_codec {
            self.info.codec = vc;
        }
        if self.info.codec_config_annexb.is_empty()
            && let Some((_, _, first_kf)) = parsed.video_frames.iter().find(|(_, kf, _)| *kf)
        {
            self.info.codec_config_annexb = extract_param_sets_annexb(self.info.codec, first_kf);
        }
        for ap in parsed.audio_packets {
            self.audio_bridge.push(ap);
        }
        for vf in parsed.video_frames {
            self.pending_video.push_back(vf);
        }
        Ok(true)
    }

    pub fn seek_ms(&mut self, target_ms: u64) -> u64 {
        self.pending_video.clear();
        self.audio_bridge.reset_for_seek();
        if let Ok(mut g) = self.prefetch_slot.lock() {
            *g = None;
        }
        if self.segments.is_empty() {
            return 0;
        }
        let mut best_idx = 0usize;
        for (i, seg) in self.segments.iter().enumerate() {
            if seg.start_ms <= target_ms {
                best_idx = i;
            } else {
                break;
            }
        }
        self.next_seg_idx = best_idx;
        self.segments[best_idx].start_ms
    }

    pub fn next_sample(&mut self, out: &mut Vec<u8>) -> Result<Option<(u64, bool)>, String> {
        loop {
            if let Some((pts, kf, data)) = self.pending_video.pop_front() {
                out.clear();
                out.extend_from_slice(&data);
                return Ok(Some((pts, kf)));
            }
            if !self.load_next_segment()? {
                return Ok(None);
            }
        }
    }
}

impl Drop for HlsDemuxer {
    fn drop(&mut self) {
        self.prefetch_cancel.store(true, Ordering::Release);
        self.audio_bridge.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aes128_cbc_decrypt_matches_nist_fips197_test_vector() {
        // Official NIST SP 800-38A F.2.2 CBC-AES128 decryption vector:
        let key: [u8; 16] = hex::decode("2b7e151628aed2a6abf7158809cf4f3c")
            .unwrap()
            .try_into()
            .unwrap();
        let iv: [u8; 16] = hex::decode("000102030405060708090a0b0c0d0e0f")
            .unwrap()
            .try_into()
            .unwrap();
        let ct = hex::decode("7649abac8119b246cee98e9b12e9197d5086cb9b507219ee95db113a917678b2")
            .unwrap();
        let expected_pt =
            hex::decode("6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51")
                .unwrap();
        let pt = aes128_cbc_decrypt(&key, &iv, &ct).unwrap();
        assert_eq!(pt, expected_pt);

        // Negative: non-16-byte-aligned ciphertext fails cleanly
        assert!(aes128_cbc_decrypt(&key, &iv, &[1, 2, 3]).is_err());
    }

    #[test]
    fn parse_m3u8_master_and_media_with_aes_key_and_negative() {
        let master = "#EXTM3U\n\
            #EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360\n\
            low/index.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2800000,RESOLUTION=1920x1080\n\
            hd/index.m3u8\n";
        let ParsedM3u8::Master(vars) = parse_m3u8(master, "https://cdn.test/v/master.m3u8").unwrap()
        else {
            panic!("expected master playlist");
        };
        assert_eq!(vars.len(), 2);
        assert_eq!(vars[1].1, 1920);
        assert_eq!(vars[1].3, "https://cdn.test/v/hd/index.m3u8");

        let media = "#EXTM3U\n\
            #EXT-X-MEDIA-SEQUENCE:10\n\
            #EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\",IV=0x00000000000000000000000000000001\n\
            #EXTINF:4.500,\n\
            seg0.ts\n\
            #EXTINF:5.500,\n\
            seg1.ts\n\
            #EXT-X-ENDLIST\n";
        let ParsedM3u8::Media {
            segments,
            total_dur_ms,
            has_endlist,
            ..
        } = parse_m3u8(media, "https://cdn.test/v/hd/index.m3u8").unwrap()
        else {
            panic!("expected media playlist");
        };
        assert!(has_endlist);
        assert_eq!(total_dur_ms, 10_000);
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].media_seq, 10);
        assert_eq!(segments[1].start_ms, 4500);
        assert_eq!(segments[1].url, "https://cdn.test/v/hd/seg1.ts");
        assert_eq!(
            segments[0].key.as_ref().unwrap().uri,
            "https://cdn.test/v/hd/key.bin"
        );

        // Negative: non-M3U8 garbage must cleanly error
        assert!(parse_m3u8("<html>not m3u8</html>", "https://x.test/a").is_err());
    }

    #[test]
    fn demux_mpegts_extracts_h264_and_aac_with_pts() {
        // Synthesize a valid 4-packet MPEG-TS stream (PAT + PMT + H.264 IDR PES + AAC ADTS PES)
        let mut ts = Vec::new();
        let mut push_pkt = |pid: u16, pusi: bool, payload: &[u8]| {
            let mut p = [0xFFu8; 188];
            p[0] = 0x47;
            p[1] = (if pusi { 0x40 } else { 0 }) | ((pid >> 8) as u8 & 0x1F);
            p[2] = (pid & 0xFF) as u8;
            if payload.len() < 184 && pid != 0x0000 && pid != 0x1000 {
                // Standard MPEG-TS adaptation-field stuffing so payload ends cleanly
                let pad_total = 184 - payload.len();
                p[3] = 0x30; // afc = 3 (adaptation + payload)
                p[4] = (pad_total - 1) as u8;
                if pad_total > 1 {
                    p[5] = 0x00;
                }
                let off = 4 + pad_total;
                p[off..off + payload.len()].copy_from_slice(payload);
            } else {
                p[3] = 0x10;
                let n = payload.len().min(184);
                p[4..4 + n].copy_from_slice(&payload[..n]);
            }
            ts.extend_from_slice(&p);
        };

        // PAT: prog 1 -> PMT PID 0x1000
        let pat = [
            0x00, // pointer_field
            0x00, 0xB0, 0x0D, // table_id=0, sec_len=13
            0x00, 0x01, 0xC1, 0x00, 0x00, // tsid, ver, sec_num
            0x00, 0x01, 0xF0, 0x00, // prog 1 -> PID 0x1000
            0, 0, 0, 0, // CRC
        ];
        push_pkt(0x0000, true, &pat);

        // PMT: video H.264 PID 0x0100 (type 0x1B), audio AAC PID 0x0101 (type 0x0F)
        let pmt = [
            0x00, // pointer_field
            0x02, 0xB0, 0x17, // table_id=2, sec_len=23
            0x00, 0x01, 0xC1, 0x00, 0x00, // prog 1
            0xE1, 0x00, // PCR PID 0x100
            0xF0, 0x00, // prog_info_len=0
            0x1B, 0xE1, 0x00, 0xF0, 0x00, // H.264 PID 0x100
            0x0F, 0xE1, 0x01, 0xF0, 0x00, // AAC PID 0x101
            0, 0, 0, 0, // CRC
        ];
        push_pkt(0x1000, true, &pmt);

        // Video PES: PTS = 90000 (1000ms), Annex-B SPS + IDR
        let mut vpes = vec![
            0x00, 0x00, 0x01, 0xE0, 0x00, 0x00, 0x80, 0x80, 0x05,
            0x21, 0x00, 0x05, 0xBF, 0x21, // PTS = 90000
        ];
        vpes.extend_from_slice(&[0, 0, 0, 1, 0x67, 0x42, 0x00, 0, 0, 0, 1, 0x65, 0x88, 0xAA]);
        push_pkt(0x0100, true, &vpes);

        // Audio PES: PTS = 90000 (1000ms), fake ADTS frame
        let mut apes = vec![
            0x00, 0x00, 0x01, 0xC0, 0x00, 0x00, 0x80, 0x80, 0x05,
            0x21, 0x00, 0x05, 0xBF, 0x21,
        ];
        apes.extend_from_slice(&[0xFF, 0xF1, 0x50, 0x80, 0x01, 0x1F, 0xFC, 0xDE, 0xAD]);
        push_pkt(0x0101, true, &apes);

        let parsed = demux_mpegts_segment(&ts, 5000);
        assert_eq!(parsed.video_codec, Some(VideoCodec::H264));
        assert_eq!(parsed.video_frames.len(), 1);
        assert_eq!(parsed.video_frames[0].0, 5000);
        assert!(parsed.video_frames[0].1); // keyframe
        assert!(parsed.video_frames[0].2.ends_with(&[0x65, 0x88, 0xAA]));
        assert_eq!(parsed.audio_packets.len(), 1);
        assert_eq!(parsed.audio_packets[0].codec, HlsAudioCodec::AacAdts);
        assert_eq!(parsed.audio_packets[0].pts_ms, 5000);
    }
}
