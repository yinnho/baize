//! Pure-Rust Zero-Dependency Video Demuxer for Baize (`MP4/MOV` + `MKV/WebM`).
//!
//! Supports `H.264` (`avc1`/`avc3`, `V_MPEG4/ISO/AVC`), `H.265/HEVC` (`hvc1`/`hev1`,
//! `V_MPEGH/ISO/HEVC`), and `VP9` (`vp09`, `V_VP9`). Emits Annex-B byte streams (with
//! VPS/SPS/PPS prepended on keyframes) for H.264/HEVC and raw frames for VP9 — ready for
//! both Linux V4L2 Stateful M2M hardware decoders and pure-Rust/software fallbacks.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// Seekable byte source abstraction shared by local `File`s and online `HttpRangeReader`s.
pub trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCodec {
    H264,
    Hevc,
    Vp9,
}

impl VideoCodec {
    pub fn label(self) -> &'static str {
        match self {
            VideoCodec::H264 => "H.264",
            VideoCodec::Hevc => "H.265",
            VideoCodec::Vp9 => "VP9",
        }
    }
}

#[derive(Debug, Clone)]
pub struct VideoTrackInfo {
    pub codec: VideoCodec,
    pub container: &'static str,
    pub width: u32,
    pub height: u32,
    pub dur_ms: u64,
    pub bt709: bool,
    pub nal_len_size: u8,
    pub codec_config_annexb: Vec<u8>,
}

pub enum VideoDemuxer {
    Mp4(Mp4Demuxer),
    Mkv(MkvDemuxer),
    Hls(crate::media_hls::HlsDemuxer),
}

impl VideoDemuxer {
    /// Detect container by magic bytes (with extension fallback) and open the primary video track.
    pub fn open(path: &Path) -> Result<Self, String> {
        let f = File::open(path).map_err(|e| format!("打开视频失败：{e}"))?;
        let file_len = f
            .metadata()
            .map(|m| m.len())
            .map_err(|e| format!("读取视频大小失败：{e}"))?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        Self::open_reader(Box::new(f), file_len, ext)
    }

    /// Open a video track from any seekable byte stream (local `File` or online `HttpRangeReader`).
    pub fn open_reader(
        mut reader: Box<dyn ReadSeek>,
        total_len: u64,
        ext_hint: &str,
    ) -> Result<Self, String> {
        let mut head = [0u8; 16];
        let n = reader.read(&mut head).unwrap_or(0);
        reader
            .seek(SeekFrom::Start(0))
            .map_err(|e| format!("定位视频失败：{e}"))?;
        if n >= 4 && head[0..4] == [0x1A, 0x45, 0xDF, 0xA3] {
            Ok(VideoDemuxer::Mkv(MkvDemuxer::open_reader(reader, total_len)?))
        } else {
            let ext = ext_hint.to_ascii_lowercase();
            if ext == "mkv" || ext == "webm" {
                match MkvDemuxer::open_reader(reader, total_len) {
                    Ok(m) => Ok(VideoDemuxer::Mkv(m)),
                    Err(e) => Err(e),
                }
            } else {
                Ok(VideoDemuxer::Mp4(Mp4Demuxer::open_reader(reader, total_len)?))
            }
        }
    }

    pub fn probe(path: &Path) -> Result<VideoTrackInfo, String> {
        Ok(Self::open(path)?.info().clone())
    }

    pub fn info(&self) -> &VideoTrackInfo {
        match self {
            VideoDemuxer::Mp4(m) => &m.info,
            VideoDemuxer::Mkv(m) => &m.info,
            VideoDemuxer::Hls(h) => &h.info,
        }
    }

    /// Seek to the nearest keyframe at or before `target_ms`. Returns actual keyframe PTS (ms).
    pub fn seek_ms(&mut self, target_ms: u64) -> u64 {
        match self {
            VideoDemuxer::Mp4(m) => m.seek_ms(target_ms),
            VideoDemuxer::Mkv(m) => m.seek_ms(target_ms),
            VideoDemuxer::Hls(h) => h.seek_ms(target_ms),
        }
    }

    /// Read next compressed video access unit into `out` (Annex-B for H.264/HEVC, raw for VP9).
    /// Returns `Ok(Some((pts_ms, is_keyframe)))` or `Ok(None)` at clean EOF.
    pub fn next_sample(&mut self, out: &mut Vec<u8>) -> Result<Option<(u64, bool)>, String> {
        match self {
            VideoDemuxer::Mp4(m) => m.next_sample(out),
            VideoDemuxer::Mkv(m) => m.next_sample(out),
            VideoDemuxer::Hls(h) => h.next_sample(out),
        }
    }
}

// ============================================================================
// Codec Config & NAL Unit Helpers (avcC / hvcC -> Annex-B)
// ============================================================================

/// Parse an ISO-14496-15 `avcC` payload into `(nal_len_size, annexb_sps_pps)`.
pub fn parse_avcc(data: &[u8]) -> (u8, Vec<u8>) {
    let mut out = Vec::new();
    if data.len() < 7 {
        return (4, out);
    }
    let nal_len_size = ((data[4] & 0x03) + 1).clamp(1, 4);
    let num_sps = (data[5] & 0x1F) as usize;
    let mut pos = 6usize;
    for _ in 0..num_sps {
        if pos + 2 > data.len() {
            return (nal_len_size, out);
        }
        let len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        pos += 2;
        if pos + len > data.len() {
            return (nal_len_size, out);
        }
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(&data[pos..pos + len]);
        pos += len;
    }
    if pos >= data.len() {
        return (nal_len_size, out);
    }
    let num_pps = data[pos] as usize;
    pos += 1;
    for _ in 0..num_pps {
        if pos + 2 > data.len() {
            break;
        }
        let len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        pos += 2;
        if pos + len > data.len() {
            break;
        }
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(&data[pos..pos + len]);
        pos += len;
    }
    (nal_len_size, out)
}

/// Parse an ISO-14496-15 `hvcC` payload into `(nal_len_size, annexb_vps_sps_pps)`.
pub fn parse_hvcc(data: &[u8]) -> (u8, Vec<u8>) {
    let mut out = Vec::new();
    if data.len() < 23 {
        return (4, out);
    }
    let nal_len_size = ((data[21] & 0x03) + 1).clamp(1, 4);
    let num_arrays = data[22] as usize;
    let mut pos = 23usize;
    for _ in 0..num_arrays {
        if pos + 3 > data.len() {
            break;
        }
        let _nal_type = data[pos] & 0x3F;
        let num_nalus = u16::from_be_bytes([data[pos + 1], data[pos + 2]]) as usize;
        pos += 3;
        for _ in 0..num_nalus {
            if pos + 2 > data.len() {
                return (nal_len_size, out);
            }
            let len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
            pos += 2;
            if pos + len > data.len() {
                return (nal_len_size, out);
            }
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(&data[pos..pos + len]);
            pos += len;
        }
    }
    (nal_len_size, out)
}

/// Convert length-prefixed AVCC/HVCC NAL units into Annex-B (`00 00 00 01`) start-code stream.
pub fn length_prefixed_to_annexb(src: &[u8], nal_len_size: u8, dst: &mut Vec<u8>) {
    let nls = (nal_len_size as usize).clamp(1, 4);
    let mut i = 0usize;
    while i + nls <= src.len() {
        let mut len = 0usize;
        for b in &src[i..i + nls] {
            len = (len << 8) | (*b as usize);
        }
        i += nls;
        if len == 0 || i + len > src.len() {
            break;
        }
        dst.extend_from_slice(&[0, 0, 0, 1]);
        dst.extend_from_slice(&src[i..i + len]);
        i += len;
    }
}

fn format_sample_payload(info: &VideoTrackInfo, raw: &[u8], is_keyframe: bool, out: &mut Vec<u8>) {
    out.clear();
    match info.codec {
        VideoCodec::Vp9 => {
            out.extend_from_slice(raw);
        }
        VideoCodec::H264 | VideoCodec::Hevc => {
            if is_keyframe && !info.codec_config_annexb.is_empty() {
                out.extend_from_slice(&info.codec_config_annexb);
            }
            // If payload already starts with Annex-B start code (rare in MP4, possible in MKV), keep as-is
            if raw.starts_with(&[0, 0, 0, 1]) || raw.starts_with(&[0, 0, 1]) {
                out.extend_from_slice(raw);
            } else {
                length_prefixed_to_annexb(raw, info.nal_len_size, out);
            }
        }
    }
}

// ============================================================================
// Pure-Rust ISO-BMFF (MP4 / MOV) Video Demuxer
// ============================================================================

#[derive(Clone, Copy)]
struct Mp4SampleEntry {
    offset: u64,
    size: u32,
    pts_ms: u64,
    is_keyframe: bool,
}

pub struct Mp4Demuxer {
    reader: BufReader<Box<dyn ReadSeek>>,
    pub info: VideoTrackInfo,
    samples: Vec<Mp4SampleEntry>,
    cursor: usize,
    raw_buf: Vec<u8>,
}

fn read_u16_be(b: &[u8], off: usize) -> u16 {
    if off + 2 <= b.len() {
        u16::from_be_bytes([b[off], b[off + 1]])
    } else {
        0
    }
}

fn read_u32_be(b: &[u8], off: usize) -> u32 {
    if off + 4 <= b.len() {
        u32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
    } else {
        0
    }
}

fn read_i32_be(b: &[u8], off: usize) -> i32 {
    if off + 4 <= b.len() {
        i32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
    } else {
        0
    }
}

fn read_u64_be(b: &[u8], off: usize) -> u64 {
    if off + 8 <= b.len() {
        u64::from_be_bytes([
            b[off],
            b[off + 1],
            b[off + 2],
            b[off + 3],
            b[off + 4],
            b[off + 5],
            b[off + 6],
            b[off + 7],
        ])
    } else {
        0
    }
}

fn iter_mp4_boxes<'a>(buf: &'a [u8], mut f: impl FnMut([u8; 4], &'a [u8])) {
    let mut pos = 0usize;
    while pos + 8 <= buf.len() {
        let size32 = read_u32_be(buf, pos) as u64;
        let typ = [buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]];
        let (hdr_len, total_len) = if size32 == 1 {
            if pos + 16 > buf.len() {
                break;
            }
            (16usize, read_u64_be(buf, pos + 8) as usize)
        } else if size32 == 0 {
            (8usize, buf.len() - pos)
        } else {
            (8usize, size32 as usize)
        };
        if total_len < hdr_len || pos + total_len > buf.len() {
            break;
        }
        f(typ, &buf[pos + hdr_len..pos + total_len]);
        pos += total_len;
    }
}

fn read_i64_be(b: &[u8], off: usize) -> i64 {
    if off + 8 <= b.len() {
        i64::from_be_bytes([
            b[off],
            b[off + 1],
            b[off + 2],
            b[off + 3],
            b[off + 4],
            b[off + 5],
            b[off + 6],
            b[off + 7],
        ])
    } else {
        0
    }
}

struct ParsedMp4Track {
    info: VideoTrackInfo,
    samples: Vec<Mp4SampleEntry>,
}

/// Parse `edts/elst` edit-list offset `(empty_delay_ms, media_time_ticks)`:
/// - Leading empty edits (`media_time == -1`) delay presentation by `segment_duration / movie_ts`.
/// - The first active edit (`media_time >= 0`) trims leading B-frame `ctts` shift so frame 0 aligns to 0 ms.
fn parse_mp4_elst(trak: &[u8], movie_timescale: u32) -> (i64, i64) {
    let mut edts_slice: Option<&[u8]> = None;
    iter_mp4_boxes(trak, |t, body| {
        if &t == b"edts" {
            edts_slice = Some(body);
        }
    });
    let Some(edts) = edts_slice else {
        return (0, 0);
    };
    let mut elst_slice: Option<&[u8]> = None;
    iter_mp4_boxes(edts, |t, body| {
        if &t == b"elst" {
            elst_slice = Some(body);
        }
    });
    let Some(body) = elst_slice else {
        return (0, 0);
    };
    if body.len() < 8 {
        return (0, 0);
    }
    let ver = body[0];
    let count = read_u32_be(body, 4) as usize;
    let entry_sz = if ver == 1 { 20 } else { 12 };
    let max_cnt = count.min((body.len() - 8) / entry_sz);
    let mut empty_delay_ms = 0i64;
    let mut media_time_ticks = 0i64;
    for i in 0..max_cnt {
        let off = 8 + i * entry_sz;
        let (seg_dur, mtime) = if ver == 1 {
            (read_u64_be(body, off) as i64, read_i64_be(body, off + 8))
        } else {
            (read_u32_be(body, off) as i64, read_i32_be(body, off + 4) as i64)
        };
        if mtime < 0 {
            if movie_timescale > 0 && seg_dur > 0 {
                empty_delay_ms = empty_delay_ms
                    .saturating_add(seg_dur.saturating_mul(1000) / movie_timescale as i64);
            }
        } else {
            media_time_ticks = mtime;
            break;
        }
    }
    (empty_delay_ms, media_time_ticks)
}

fn parse_mp4_trak(trak: &[u8], movie_timescale: u32) -> Option<ParsedMp4Track> {
    let (elst_delay_ms, elst_media_time) = parse_mp4_elst(trak, movie_timescale);
    let mut mdia_slice: Option<&[u8]> = None;
    iter_mp4_boxes(trak, |t, body| {
        if &t == b"mdia" {
            mdia_slice = Some(body);
        }
    });
    let mdia = mdia_slice?;

    let mut is_video = false;
    let mut timescale = 0u32;
    let mut mdhd_dur = 0u64;
    let mut minf_slice: Option<&[u8]> = None;
    iter_mp4_boxes(mdia, |t, body| match &t {
        b"hdlr" => {
            if body.len() >= 12 && &body[8..12] == b"vide" {
                is_video = true;
            }
        }
        b"mdhd" => {
            if body.len() >= 24 {
                let ver = body[0];
                if ver == 1 && body.len() >= 32 {
                    timescale = read_u32_be(body, 20);
                    mdhd_dur = read_u64_be(body, 24);
                } else if ver == 0 {
                    timescale = read_u32_be(body, 12);
                    mdhd_dur = read_u32_be(body, 16) as u64;
                }
            }
        }
        b"minf" => minf_slice = Some(body),
        _ => {}
    });
    if !is_video || timescale == 0 {
        return None;
    }
    let minf = minf_slice?;
    let mut stbl_slice: Option<&[u8]> = None;
    iter_mp4_boxes(minf, |t, body| {
        if &t == b"stbl" {
            stbl_slice = Some(body);
        }
    });
    let stbl = stbl_slice?;

    let mut codec: Option<VideoCodec> = None;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bt709_explicit: Option<bool> = None;
    let mut nal_len_size = 4u8;
    let mut codec_config_annexb = Vec::new();

    let mut stts: Vec<(u32, u32)> = Vec::new();
    let mut ctts: Vec<(u32, i64)> = Vec::new();
    let mut stss: Vec<u32> = Vec::new();
    let mut has_stss = false;
    let mut stsc: Vec<(u32, u32)> = Vec::new(); // (first_chunk_1based, samples_per_chunk)
    let mut stsz_fixed = 0u32;
    let mut stsz_count = 0usize;
    let mut stsz: Vec<u32> = Vec::new();
    let mut chunk_offsets: Vec<u64> = Vec::new();

    iter_mp4_boxes(stbl, |t, body| match &t {
        b"stsd" => {
            if body.len() < 16 {
                return;
            }
            // FullBox (4) + entry_count (4)
            iter_mp4_boxes(&body[8..], |st, entry| {
                if codec.is_some() || entry.len() < 78 {
                    return;
                }
                let matched = match &st {
                    b"avc1" | b"avc3" => Some(VideoCodec::H264),
                    b"hvc1" | b"hev1" => Some(VideoCodec::Hevc),
                    b"vp09" => Some(VideoCodec::Vp9),
                    _ => None,
                };
                let Some(c) = matched else {
                    return;
                };
                codec = Some(c);
                width = read_u16_be(entry, 24) as u32;
                height = read_u16_be(entry, 26) as u32;
                // VisualSampleEntry fixed fields are 78 bytes; child boxes follow in any order
                iter_mp4_boxes(&entry[78..], |ct, cbody| match &ct {
                    b"avcC" if c == VideoCodec::H264 => {
                        let (nls, cfg) = parse_avcc(cbody);
                        nal_len_size = nls;
                        codec_config_annexb = cfg;
                    }
                    b"hvcC" if c == VideoCodec::Hevc => {
                        let (nls, cfg) = parse_hvcc(cbody);
                        nal_len_size = nls;
                        codec_config_annexb = cfg;
                    }
                    b"colr" => {
                        // 'nclx' or 'nclc': 4-byte type + u16 primaries + u16 transfer + u16 matrix
                        if cbody.len() >= 10 && (&cbody[0..4] == b"nclx" || &cbody[0..4] == b"nclc")
                        {
                            let matrix = read_u16_be(cbody, 8);
                            if matrix == 1 {
                                bt709_explicit = Some(true);
                            } else if matrix == 5 || matrix == 6 {
                                bt709_explicit = Some(false);
                            }
                        }
                    }
                    _ => {}
                });
            });
        }
        b"stts" => {
            if body.len() >= 8 {
                let cnt = read_u32_be(body, 4) as usize;
                let max_cnt = cnt.min((body.len() - 8) / 8);
                stts.reserve(max_cnt);
                for i in 0..max_cnt {
                    stts.push((read_u32_be(body, 8 + i * 8), read_u32_be(body, 12 + i * 8)));
                }
            }
        }
        b"ctts" => {
            if body.len() >= 8 {
                let ver = body[0];
                let cnt = read_u32_be(body, 4) as usize;
                let max_cnt = cnt.min((body.len() - 8) / 8);
                ctts.reserve(max_cnt);
                for i in 0..max_cnt {
                    let sc = read_u32_be(body, 8 + i * 8);
                    let off = if ver == 1 {
                        read_i32_be(body, 12 + i * 8) as i64
                    } else {
                        read_u32_be(body, 12 + i * 8) as i64
                    };
                    ctts.push((sc, off));
                }
            }
        }
        b"stss" => {
            has_stss = true;
            if body.len() >= 8 {
                let cnt = read_u32_be(body, 4) as usize;
                let max_cnt = cnt.min((body.len() - 8) / 4);
                stss.reserve(max_cnt);
                for i in 0..max_cnt {
                    stss.push(read_u32_be(body, 8 + i * 4));
                }
            }
        }
        b"stsc" => {
            if body.len() >= 8 {
                let cnt = read_u32_be(body, 4) as usize;
                let max_cnt = cnt.min((body.len() - 8) / 12);
                stsc.reserve(max_cnt);
                for i in 0..max_cnt {
                    let fc = read_u32_be(body, 8 + i * 12);
                    let spc = read_u32_be(body, 12 + i * 12);
                    stsc.push((fc, spc));
                }
            }
        }
        b"stsz" => {
            if body.len() >= 12 {
                stsz_fixed = read_u32_be(body, 4);
                stsz_count = read_u32_be(body, 8) as usize;
                if stsz_fixed == 0 {
                    let max_cnt = stsz_count.min((body.len() - 12) / 4);
                    stsz.reserve(max_cnt);
                    for i in 0..max_cnt {
                        stsz.push(read_u32_be(body, 12 + i * 4));
                    }
                    stsz_count = stsz.len();
                }
            }
        }
        b"stco" => {
            if body.len() >= 8 {
                let cnt = read_u32_be(body, 4) as usize;
                let max_cnt = cnt.min((body.len() - 8) / 4);
                chunk_offsets.reserve(max_cnt);
                for i in 0..max_cnt {
                    chunk_offsets.push(read_u32_be(body, 8 + i * 4) as u64);
                }
            }
        }
        b"co64" => {
            if body.len() >= 8 {
                let cnt = read_u32_be(body, 4) as usize;
                let max_cnt = cnt.min((body.len() - 8) / 8);
                chunk_offsets.reserve(max_cnt);
                for i in 0..max_cnt {
                    chunk_offsets.push(read_u64_be(body, 8 + i * 8));
                }
            }
        }
        _ => {}
    });

    let codec = codec?;
    if stsz_count == 0 || chunk_offsets.is_empty() || stsc.is_empty() {
        return None;
    }

    // Build flat sample table (offset, size, pts_ms, is_keyframe)
    let mut samples = Vec::with_capacity(stsz_count);
    let mut stts_idx = 0usize;
    let mut stts_rem = stts.first().map(|e| e.0).unwrap_or(0);
    let mut ctts_idx = 0usize;
    let mut ctts_rem = ctts.first().map(|e| e.0).unwrap_or(0);
    let mut stss_idx = 0usize;
    let mut dts: u64 = 0;

    let mut sample_idx = 0usize;
    for (ci, &chunk_off) in chunk_offsets.iter().enumerate() {
        let chunk_1based = (ci + 1) as u32;
        // Find active stsc entry for this chunk
        let mut spc = stsc[0].1;
        for &(fc, s) in &stsc {
            if fc <= chunk_1based {
                spc = s;
            } else {
                break;
            }
        }
        let mut off = chunk_off;
        for _ in 0..spc {
            if sample_idx >= stsz_count {
                break;
            }
            let sz = if stsz_fixed > 0 {
                stsz_fixed
            } else {
                stsz[sample_idx]
            };
            let delta = if stts_idx < stts.len() {
                let d = stts[stts_idx].1 as u64;
                if stts_rem <= 1 {
                    stts_idx += 1;
                    stts_rem = stts.get(stts_idx).map(|e| e.0).unwrap_or(0);
                } else {
                    stts_rem -= 1;
                }
                d
            } else {
                0
            };
            let cto = if ctts_idx < ctts.len() {
                let o = ctts[ctts_idx].1;
                if ctts_rem <= 1 {
                    ctts_idx += 1;
                    ctts_rem = ctts.get(ctts_idx).map(|e| e.0).unwrap_or(0);
                } else {
                    ctts_rem -= 1;
                }
                o
            } else {
                0
            };
            let pts_ticks = (dts as i64)
                .saturating_add(cto)
                .saturating_sub(elst_media_time);
            let pts_ms = ((pts_ticks.saturating_mul(1000) / timescale as i64)
                .saturating_add(elst_delay_ms))
            .max(0) as u64;
            let s1 = (sample_idx + 1) as u32;
            let is_keyframe = if !has_stss {
                true
            } else {
                while stss_idx < stss.len() && stss[stss_idx] < s1 {
                    stss_idx += 1;
                }
                stss.get(stss_idx) == Some(&s1)
            };
            samples.push(Mp4SampleEntry {
                offset: off,
                size: sz,
                pts_ms,
                is_keyframe,
            });
            off = off.saturating_add(sz as u64);
            dts = dts.saturating_add(delta);
            sample_idx += 1;
        }
        if sample_idx >= stsz_count {
            break;
        }
    }

    if samples.is_empty() {
        return None;
    }
    let dur_ms = if mdhd_dur > 0 {
        mdhd_dur.saturating_mul(1000) / timescale as u64
    } else {
        dts.saturating_mul(1000) / timescale as u64
    };
    let bt709 = bt709_explicit.unwrap_or(width >= 1280 || height >= 720);
    Some(ParsedMp4Track {
        info: VideoTrackInfo {
            codec,
            container: "MP4",
            width,
            height,
            dur_ms,
            bt709,
            nal_len_size,
            codec_config_annexb,
        },
        samples,
    })
}

impl Mp4Demuxer {
    pub fn open_reader(mut file: Box<dyn ReadSeek>, file_len: u64) -> Result<Self, String> {
        let mut pos = 0u64;
        let mut moov_bytes: Option<Vec<u8>> = None;
        let mut hdr = [0u8; 16];
        while pos + 8 <= file_len {
            file.seek(SeekFrom::Start(pos))
                .map_err(|e| format!("定位 MP4 盒失败：{e}"))?;
            if file.read_exact(&mut hdr[..8]).is_err() {
                break;
            }
            let size32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
            let typ = [hdr[4], hdr[5], hdr[6], hdr[7]];
            let (hdr_len, total_len) = if size32 == 1 {
                if file.read_exact(&mut hdr[8..16]).is_err() {
                    break;
                }
                (16u64, u64::from_be_bytes(hdr[8..16].try_into().unwrap()))
            } else if size32 == 0 {
                (8u64, file_len.saturating_sub(pos))
            } else {
                (8u64, size32)
            };
            if total_len < hdr_len || pos + total_len > file_len {
                break;
            }
            if &typ == b"moov" {
                let body_len = (total_len - hdr_len) as usize;
                if body_len > 64 * 1024 * 1024 {
                    return Err("MP4 moov 索引过大".into());
                }
                let mut buf = vec![0u8; body_len];
                file.read_exact(&mut buf)
                    .map_err(|e| format!("读取 MP4 moov 失败：{e}"))?;
                moov_bytes = Some(buf);
                break;
            }
            pos = pos.saturating_add(total_len);
        }
        let moov = moov_bytes.ok_or_else(|| "无效 MP4：未找到 moov 索引".to_string())?;
        let mut movie_timescale = 1000u32;
        iter_mp4_boxes(&moov, |t, body| {
            if &t == b"mvhd" && body.len() >= 16 {
                let ver = body[0];
                let ts = if ver == 1 && body.len() >= 24 {
                    read_u32_be(body, 20)
                } else {
                    read_u32_be(body, 12)
                };
                if ts > 0 {
                    movie_timescale = ts;
                }
            }
        });
        let mut parsed: Option<ParsedMp4Track> = None;
        iter_mp4_boxes(&moov, |t, body| {
            if parsed.is_none() && &t == b"trak" {
                parsed = parse_mp4_trak(body, movie_timescale);
            }
        });
        let track = parsed.ok_or_else(|| "未找到受支持的视频轨（H.264 / H.265 / VP9）".to_string())?;
        Ok(Self {
            reader: BufReader::with_capacity(256 * 1024, file),
            info: track.info,
            samples: track.samples,
            cursor: 0,
            raw_buf: Vec::with_capacity(64 * 1024),
        })
    }

    pub fn seek_ms(&mut self, target_ms: u64) -> u64 {
        if target_ms == 0 || self.samples.is_empty() {
            self.cursor = 0;
            return self.samples.first().map(|s| s.pts_ms).unwrap_or(0);
        }
        // Find last keyframe with pts_ms <= target_ms
        let mut best = 0usize;
        for (i, s) in self.samples.iter().enumerate() {
            if s.is_keyframe && s.pts_ms <= target_ms {
                best = i;
            } else if s.pts_ms > target_ms && best > 0 {
                break;
            }
        }
        self.cursor = best;
        self.samples[best].pts_ms
    }

    pub fn next_sample(&mut self, out: &mut Vec<u8>) -> Result<Option<(u64, bool)>, String> {
        let Some(&entry) = self.samples.get(self.cursor) else {
            return Ok(None);
        };
        self.cursor += 1;
        if entry.size == 0 || entry.size > 32 * 1024 * 1024 {
            out.clear();
            return Ok(Some((entry.pts_ms, entry.is_keyframe)));
        }
        self.reader
            .seek(SeekFrom::Start(entry.offset))
            .map_err(|e| format!("读取视频帧定位失败：{e}"))?;
        self.raw_buf.resize(entry.size as usize, 0);
        self.reader
            .read_exact(&mut self.raw_buf)
            .map_err(|e| format!("读取视频帧失败：{e}"))?;
        format_sample_payload(&self.info, &self.raw_buf, entry.is_keyframe, out);
        Ok(Some((entry.pts_ms, entry.is_keyframe)))
    }
}

// ============================================================================
// Pure-Rust ISO-BMFF (MP4 / MOV / M4A) Audio Track Demuxer
// (Zero video-frame reads, O(log N) exact-ms seek, exact `edts/elst` sync)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mp4AudioCodec {
    Aac,
    Mp3,
}

#[derive(Debug, Clone)]
pub struct Mp4AudioTrackInfo {
    pub codec: Mp4AudioCodec,
    pub sample_rate: u32,
    pub channels: u16,
    pub timescale: u32,
    pub dur_ms: u64,
    pub extra_data: Vec<u8>, // ISO-14496-3 AudioSpecificConfig from `esds`
}

#[derive(Clone, Copy)]
struct Mp4AudioSampleEntry {
    offset: u64,
    size: u32,
    pts_ms: u64,
    dur_ticks: u32,
}

pub struct Mp4AudioDemuxer {
    reader: BufReader<Box<dyn ReadSeek>>,
    pub info: Mp4AudioTrackInfo,
    samples: Vec<Mp4AudioSampleEntry>,
    cursor: usize,
}

/// Read an ISO-14496-1 expandable descriptor length (up to 4 bytes).
fn read_mp4_descr_len(b: &[u8], pos: &mut usize) -> Option<usize> {
    let mut len = 0usize;
    for _ in 0..4 {
        let byte = *b.get(*pos)?;
        *pos += 1;
        len = (len << 7) | ((byte & 0x7F) as usize);
        if (byte & 0x80) == 0 {
            return Some(len);
        }
    }
    Some(len)
}

/// Parse an ISO-14496-1 `esds` FullBox payload into `(codec, audio_specific_config)`.
pub fn parse_mp4_esds(body: &[u8]) -> Option<(Mp4AudioCodec, Vec<u8>)> {
    if body.len() < 8 {
        return None;
    }
    let mut pos = 4usize; // skip version(1) + flags(3)
    let mut codec: Option<Mp4AudioCodec> = None;
    let mut asc: Vec<u8> = Vec::new();

    while pos < body.len() {
        let tag = body[pos];
        pos += 1;
        let len = read_mp4_descr_len(body, &mut pos)?;
        let end = pos.saturating_add(len).min(body.len());
        match tag {
            0x03 => {
                // ES_DescrTag: ES_ID(2) + flags(1) + optional fields, then nested descriptors
                if pos + 3 > end {
                    break;
                }
                let flags = body[pos + 2];
                pos += 3;
                if (flags & 0x80) != 0 {
                    pos = pos.saturating_add(2);
                }
                if (flags & 0x40) != 0 {
                    let ulen = *body.get(pos).unwrap_or(&0) as usize;
                    pos = pos.saturating_add(1 + ulen);
                }
                if (flags & 0x20) != 0 {
                    pos = pos.saturating_add(2);
                }
            }
            0x04 => {
                // DecoderConfigDescrTag: objectTypeIndication(1) + 12 bytes, then nested tag 0x05
                if pos + 13 > end {
                    break;
                }
                let oti = body[pos];
                codec = match oti {
                    0x40 | 0x66 | 0x67 | 0x68 => Some(Mp4AudioCodec::Aac),
                    0x69 | 0x6B => Some(Mp4AudioCodec::Mp3),
                    _ => None,
                };
                pos += 13;
            }
            0x05 => {
                // DecSpecificInfoTag = AudioSpecificConfig
                asc = body[pos..end].to_vec();
                pos = end;
            }
            _ => {
                pos = end;
            }
        }
    }
    Some((codec?, asc))
}

fn parse_mp4_audio_trak(trak: &[u8], movie_timescale: u32) -> Option<(Mp4AudioTrackInfo, Vec<Mp4AudioSampleEntry>)> {
    let (elst_delay_ms, elst_media_time) = parse_mp4_elst(trak, movie_timescale);
    let mut mdia_slice: Option<&[u8]> = None;
    iter_mp4_boxes(trak, |t, body| {
        if &t == b"mdia" {
            mdia_slice = Some(body);
        }
    });
    let mdia = mdia_slice?;

    let mut is_audio = false;
    let mut timescale = 0u32;
    let mut mdhd_dur = 0u64;
    let mut minf_slice: Option<&[u8]> = None;
    iter_mp4_boxes(mdia, |t, body| match &t {
        b"hdlr" => {
            if body.len() >= 12 && &body[8..12] == b"soun" {
                is_audio = true;
            }
        }
        b"mdhd" => {
            if body.len() >= 24 {
                let ver = body[0];
                if ver == 1 && body.len() >= 32 {
                    timescale = read_u32_be(body, 20);
                    mdhd_dur = read_u64_be(body, 24);
                } else if ver == 0 {
                    timescale = read_u32_be(body, 12);
                    mdhd_dur = read_u32_be(body, 16) as u64;
                }
            }
        }
        b"minf" => minf_slice = Some(body),
        _ => {}
    });
    if !is_audio || timescale == 0 {
        return None;
    }
    let minf = minf_slice?;
    let mut stbl_slice: Option<&[u8]> = None;
    iter_mp4_boxes(minf, |t, body| {
        if &t == b"stbl" {
            stbl_slice = Some(body);
        }
    });
    let stbl = stbl_slice?;

    let mut codec: Option<Mp4AudioCodec> = None;
    let mut sample_rate = timescale;
    let mut channels = 2u16;
    let mut extra_data = Vec::new();
    let mut stts: Vec<(u32, u32)> = Vec::new();
    let mut stsc: Vec<(u32, u32)> = Vec::new();
    let mut stsz_fixed = 0u32;
    let mut stsz_count = 0usize;
    let mut stsz: Vec<u32> = Vec::new();
    let mut chunk_offsets: Vec<u64> = Vec::new();

    iter_mp4_boxes(stbl, |t, body| match &t {
        b"stsd" => {
            if body.len() < 16 {
                return;
            }
            iter_mp4_boxes(&body[8..], |st, entry| {
                if codec.is_some() || entry.len() < 28 {
                    return;
                }
                if &st == b".mp3" || &st == b"mp3 " {
                    codec = Some(Mp4AudioCodec::Mp3);
                } else if &st != b"mp4a" {
                    return;
                }
                let ver = read_u16_be(entry, 8);
                let ch = read_u16_be(entry, 16);
                let sr = read_u16_be(entry, 24) as u32;
                if ch > 0 {
                    channels = ch;
                }
                if sr >= 8_000 {
                    sample_rate = sr;
                }
                let child_off = match ver {
                    1 => 44,
                    2 => 64,
                    _ => 28,
                };
                if child_off <= entry.len() {
                    iter_mp4_boxes(&entry[child_off..], |ct, cbody| match &ct {
                        b"esds" => {
                            if let Some((c, asc)) = parse_mp4_esds(cbody) {
                                codec = Some(c);
                                extra_data = asc;
                            }
                        }
                        b"wave" => {
                            iter_mp4_boxes(cbody, |wt, wbody| {
                                if &wt == b"esds"
                                    && let Some((c, asc)) = parse_mp4_esds(wbody)
                                {
                                    codec = Some(c);
                                    extra_data = asc;
                                }
                            });
                        }
                        _ => {}
                    });
                }
            });
        }
        b"stts" => {
            if body.len() >= 8 {
                let cnt = read_u32_be(body, 4) as usize;
                let max_cnt = cnt.min((body.len() - 8) / 8);
                stts.reserve(max_cnt);
                for i in 0..max_cnt {
                    stts.push((read_u32_be(body, 8 + i * 8), read_u32_be(body, 12 + i * 8)));
                }
            }
        }
        b"stsc" => {
            if body.len() >= 8 {
                let cnt = read_u32_be(body, 4) as usize;
                let max_cnt = cnt.min((body.len() - 8) / 12);
                stsc.reserve(max_cnt);
                for i in 0..max_cnt {
                    stsc.push((read_u32_be(body, 8 + i * 12), read_u32_be(body, 12 + i * 12)));
                }
            }
        }
        b"stsz" => {
            if body.len() >= 12 {
                stsz_fixed = read_u32_be(body, 4);
                stsz_count = read_u32_be(body, 8) as usize;
                if stsz_fixed == 0 {
                    let max_cnt = stsz_count.min((body.len() - 12) / 4);
                    stsz.reserve(max_cnt);
                    for i in 0..max_cnt {
                        stsz.push(read_u32_be(body, 12 + i * 4));
                    }
                    stsz_count = stsz.len();
                }
            }
        }
        b"stco" => {
            if body.len() >= 8 {
                let cnt = read_u32_be(body, 4) as usize;
                let max_cnt = cnt.min((body.len() - 8) / 4);
                chunk_offsets.reserve(max_cnt);
                for i in 0..max_cnt {
                    chunk_offsets.push(read_u32_be(body, 8 + i * 4) as u64);
                }
            }
        }
        b"co64" => {
            if body.len() >= 8 {
                let cnt = read_u32_be(body, 4) as usize;
                let max_cnt = cnt.min((body.len() - 8) / 8);
                chunk_offsets.reserve(max_cnt);
                for i in 0..max_cnt {
                    chunk_offsets.push(read_u64_be(body, 8 + i * 8));
                }
            }
        }
        _ => {}
    });

    let codec = codec?;
    if stsz_count == 0 || chunk_offsets.is_empty() || stsc.is_empty() {
        return None;
    }

    let mut samples = Vec::with_capacity(stsz_count);
    let mut stts_idx = 0usize;
    let mut stts_rem = stts.first().map(|e| e.0).unwrap_or(0);
    let mut dts: u64 = 0;
    let mut sample_idx = 0usize;
    let mut stsc_cursor = 0usize;

    for (ci, &chunk_off) in chunk_offsets.iter().enumerate() {
        let chunk_1based = (ci + 1) as u32;
        while stsc_cursor + 1 < stsc.len() && stsc[stsc_cursor + 1].0 <= chunk_1based {
            stsc_cursor += 1;
        }
        let spc = stsc[stsc_cursor].1;
        let mut off = chunk_off;
        for _ in 0..spc {
            if sample_idx >= stsz_count {
                break;
            }
            let sz = if stsz_fixed > 0 { stsz_fixed } else { stsz[sample_idx] };
            let delta = if stts_idx < stts.len() {
                let d = stts[stts_idx].1;
                if stts_rem <= 1 {
                    stts_idx += 1;
                    stts_rem = stts.get(stts_idx).map(|e| e.0).unwrap_or(0);
                } else {
                    stts_rem -= 1;
                }
                d
            } else {
                0
            };
            let pts_ticks = (dts as i64).saturating_sub(elst_media_time);
            let pts_ms = ((pts_ticks.saturating_mul(1000) / timescale as i64)
                .saturating_add(elst_delay_ms))
            .max(0) as u64;
            samples.push(Mp4AudioSampleEntry {
                offset: off,
                size: sz,
                pts_ms,
                dur_ticks: delta,
            });
            off = off.saturating_add(sz as u64);
            dts = dts.saturating_add(delta as u64);
            sample_idx += 1;
        }
        if sample_idx >= stsz_count {
            break;
        }
    }

    if samples.is_empty() {
        return None;
    }
    let dur_ms = if mdhd_dur > 0 {
        mdhd_dur.saturating_mul(1000) / timescale as u64
    } else {
        dts.saturating_mul(1000) / timescale as u64
    };
    Some((
        Mp4AudioTrackInfo {
            codec,
            sample_rate,
            channels,
            timescale,
            dur_ms,
            extra_data,
        },
        samples,
    ))
}

impl Mp4AudioDemuxer {
    /// Open an ISO-BMFF MP4/MOV/M4A audio track (`AAC` / `MP3`) directly from any seekable
    /// stream (`File` or `HttpRangeReader`). Rejects fragmented fMP4 (`mvex`) so caller falls
    /// back cleanly to `symphonia::FormatReader`.
    pub fn open_reader(mut file: Box<dyn ReadSeek>, file_len: u64) -> Result<Self, String> {
        let mut pos = 0u64;
        let mut moov_bytes: Option<Vec<u8>> = None;
        let mut hdr = [0u8; 16];
        while pos + 8 <= file_len {
            file.seek(SeekFrom::Start(pos))
                .map_err(|e| format!("定位 MP4 音轨盒失败：{e}"))?;
            if file.read_exact(&mut hdr[..8]).is_err() {
                break;
            }
            let size32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
            let typ = [hdr[4], hdr[5], hdr[6], hdr[7]];
            let (hdr_len, total_len) = if size32 == 1 {
                if file.read_exact(&mut hdr[8..16]).is_err() {
                    break;
                }
                (16u64, u64::from_be_bytes(hdr[8..16].try_into().unwrap()))
            } else if size32 == 0 {
                (8u64, file_len.saturating_sub(pos))
            } else {
                (8u64, size32)
            };
            if total_len < hdr_len || pos + total_len > file_len {
                break;
            }
            if &typ == b"moov" {
                let body_len = (total_len - hdr_len) as usize;
                if body_len > 64 * 1024 * 1024 {
                    return Err("MP4 moov 过大".into());
                }
                let mut buf = vec![0u8; body_len];
                file.read_exact(&mut buf)
                    .map_err(|e| format!("读取 MP4 moov 失败：{e}"))?;
                moov_bytes = Some(buf);
                break;
            }
            pos = pos.saturating_add(total_len);
        }
        let moov = moov_bytes.ok_or_else(|| "未找到 MP4 moov".to_string())?;
        let mut movie_timescale = 1000u32;
        let mut is_fragmented = false;
        iter_mp4_boxes(&moov, |t, body| {
            if &t == b"mvex" {
                is_fragmented = true;
            } else if &t == b"mvhd" && body.len() >= 16 {
                let ver = body[0];
                let ts = if ver == 1 && body.len() >= 24 {
                    read_u32_be(body, 20)
                } else {
                    read_u32_be(body, 12)
                };
                if ts > 0 {
                    movie_timescale = ts;
                }
            }
        });
        if is_fragmented {
            return Err("fragmented fMP4".into());
        }
        let mut parsed: Option<(Mp4AudioTrackInfo, Vec<Mp4AudioSampleEntry>)> = None;
        iter_mp4_boxes(&moov, |t, body| {
            if parsed.is_none() && &t == b"trak" {
                parsed = parse_mp4_audio_trak(body, movie_timescale);
            }
        });
        let (info, samples) = parsed.ok_or_else(|| "未找到 AAC/MP3 音轨".to_string())?;
        Ok(Self {
            reader: BufReader::with_capacity(64 * 1024, file),
            info,
            samples,
            cursor: 0,
        })
    }

    /// O(log N) exact-millisecond audio track seek. Returns actual sample PTS (ms).
    pub fn seek_ms(&mut self, target_ms: u64) -> u64 {
        if target_ms == 0 || self.samples.is_empty() {
            self.cursor = 0;
            return self.samples.first().map(|s| s.pts_ms).unwrap_or(0);
        }
        let idx = self
            .samples
            .partition_point(|s| s.pts_ms <= target_ms)
            .saturating_sub(1);
        self.cursor = idx;
        self.samples[idx].pts_ms
    }

    /// Read next compressed audio packet into `out`, returning `(pts_ms, dur_ticks)`.
    pub fn next_sample(&mut self, out: &mut Vec<u8>) -> Result<Option<(u64, u32)>, String> {
        let Some(&entry) = self.samples.get(self.cursor) else {
            return Ok(None);
        };
        self.cursor += 1;
        if entry.size == 0 || entry.size > 4 * 1024 * 1024 {
            out.clear();
            return Ok(Some((entry.pts_ms, entry.dur_ticks)));
        }
        self.reader
            .seek(SeekFrom::Start(entry.offset))
            .map_err(|e| format!("读取音频帧定位失败：{e}"))?;
        out.resize(entry.size as usize, 0);
        self.reader
            .read_exact(out)
            .map_err(|e| format!("读取音频帧失败：{e}"))?;
        Ok(Some((entry.pts_ms, entry.dur_ticks)))
    }
}

// ============================================================================
// Pure-Rust EBML / Matroska (MKV / WebM) Video Demuxer
// ============================================================================

const EBML_ID_HEADER: u32 = 0x1A45DFA3;
const EBML_ID_SEGMENT: u32 = 0x18538067;
const EBML_ID_INFO: u32 = 0x1549A966;
const EBML_ID_TIMECODE_SCALE: u32 = 0x2AD7B1;
const EBML_ID_DURATION: u32 = 0x4489;
const EBML_ID_TRACKS: u32 = 0x1654AE6B;
const EBML_ID_TRACK_ENTRY: u32 = 0xAE;
const EBML_ID_TRACK_NUMBER: u32 = 0xD7;
const EBML_ID_TRACK_TYPE: u32 = 0x83;
const EBML_ID_CODEC_ID: u32 = 0x86;
const EBML_ID_CODEC_PRIVATE: u32 = 0x63A2;
const EBML_ID_VIDEO: u32 = 0xE0;
const EBML_ID_PIXEL_WIDTH: u32 = 0xB0;
const EBML_ID_PIXEL_HEIGHT: u32 = 0xBA;
const EBML_ID_COLOUR: u32 = 0x55B0;
const EBML_ID_MATRIX_COEFFS: u32 = 0x55B1;
const EBML_ID_CUES: u32 = 0x1C53BB6B;
const EBML_ID_CUE_POINT: u32 = 0xBB;
const EBML_ID_CUE_TIME: u32 = 0xB3;
const EBML_ID_CUE_TRACK_POS: u32 = 0xB7;
const EBML_ID_CUE_TRACK: u32 = 0xF7;
const EBML_ID_CUE_CLUSTER_POS: u32 = 0xF1;
const EBML_ID_CLUSTER: u32 = 0x1F43B675;
const EBML_ID_CLUSTER_TIMECODE: u32 = 0xE7;
const EBML_ID_SIMPLE_BLOCK: u32 = 0xA3;
const EBML_ID_BLOCK_GROUP: u32 = 0xA0;
const EBML_ID_BLOCK: u32 = 0xA1;
const EBML_ID_REFERENCE_BLOCK: u32 = 0xFB;

const EBML_UNKNOWN_SIZE: u64 = u64::MAX;

fn read_vint_id<R: Read>(r: &mut R) -> std::io::Result<Option<u32>> {
    let mut first = [0u8; 1];
    if r.read(&mut first)? == 0 {
        return Ok(None);
    }
    let b0 = first[0];
    if b0 == 0 {
        return Ok(None);
    }
    let len = b0.leading_zeros() as usize + 1;
    if len > 4 {
        return Ok(None);
    }
    let mut val = b0 as u32;
    if len > 1 {
        let mut rest = [0u8; 3];
        r.read_exact(&mut rest[..len - 1])?;
        for &b in &rest[..len - 1] {
            val = (val << 8) | b as u32;
        }
    }
    Ok(Some(val))
}

fn read_vint_size<R: Read>(r: &mut R) -> std::io::Result<Option<u64>> {
    let mut first = [0u8; 1];
    if r.read(&mut first)? == 0 {
        return Ok(None);
    }
    let b0 = first[0];
    if b0 == 0 {
        return Ok(None);
    }
    let len = b0.leading_zeros() as usize + 1;
    if len > 8 {
        return Ok(None);
    }
    let mask = if len == 8 { 0 } else { (1u8 << (8 - len)) - 1 };
    let mut val = (b0 & mask) as u64;
    let all_ones = if len == 8 {
        0x00FF_FFFF_FFFF_FFFFu64
    } else {
        (1u64 << (7 * len)) - 1
    };
    if len > 1 {
        let mut rest = [0u8; 7];
        r.read_exact(&mut rest[..len - 1])?;
        for &b in &rest[..len - 1] {
            val = (val << 8) | b as u64;
        }
    }
    if val == all_ones {
        Ok(Some(EBML_UNKNOWN_SIZE))
    } else {
        Ok(Some(val))
    }
}

fn parse_vint_id_slice(buf: &[u8]) -> Option<(u32, usize)> {
    let b0 = *buf.first()?;
    if b0 == 0 {
        return None;
    }
    let len = b0.leading_zeros() as usize + 1;
    if len > 4 || len > buf.len() {
        return None;
    }
    let mut val = b0 as u32;
    for &b in &buf[1..len] {
        val = (val << 8) | b as u32;
    }
    Some((val, len))
}

fn parse_vint_val_slice(buf: &[u8]) -> Option<(u64, usize)> {
    let b0 = *buf.first()?;
    if b0 == 0 {
        return None;
    }
    let len = b0.leading_zeros() as usize + 1;
    if len > 8 || len > buf.len() {
        return None;
    }
    let mask = if len == 8 { 0 } else { (1u8 << (8 - len)) - 1 };
    let mut val = (b0 & mask) as u64;
    for &b in &buf[1..len] {
        val = (val << 8) | b as u64;
    }
    Some((val, len))
}

fn parse_vint_signed_slice(buf: &[u8]) -> Option<(i64, usize)> {
    let (u, len) = parse_vint_val_slice(buf)?;
    let bias = (1i64 << (7 * len - 1)) - 1;
    Some((u as i64 - bias, len))
}

fn iter_ebml_slice<'a>(mut buf: &'a [u8], mut f: impl FnMut(u32, &'a [u8])) {
    while !buf.is_empty() {
        let Some((id, id_len)) = parse_vint_id_slice(buf) else {
            break;
        };
        buf = &buf[id_len..];
        let Some((sz, sz_len)) = parse_vint_val_slice(buf) else {
            break;
        };
        buf = &buf[sz_len..];
        let sz = sz as usize;
        if sz > buf.len() {
            break;
        }
        f(id, &buf[..sz]);
        buf = &buf[sz..];
    }
}

fn ebml_uint(b: &[u8]) -> u64 {
    let mut v = 0u64;
    for &x in b.iter().take(8) {
        v = (v << 8) | x as u64;
    }
    v
}

fn ebml_float(b: &[u8]) -> f64 {
    match b.len() {
        4 => f32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f64,
        8 => f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
        _ => 0.0,
    }
}

#[derive(Clone, Copy)]
struct MkvCue {
    time_ms: u64,
    cluster_file_pos: u64,
}

pub struct MkvDemuxer {
    reader: BufReader<Box<dyn ReadSeek>>,
    file_len: u64,
    pub info: VideoTrackInfo,
    video_track_num: u64,
    timecode_scale_ns: u64,
    first_cluster_pos: u64,
    cues: Vec<MkvCue>,
    cur_cluster_timecode: u64,
    cur_cluster_end: u64,
    pending_frames: VecDeque<(u64, bool, Vec<u8>)>,
    block_buf: Vec<u8>,
}

impl MkvDemuxer {
    pub fn open_reader(file: Box<dyn ReadSeek>, file_len: u64) -> Result<Self, String> {
        let mut reader = BufReader::with_capacity(256 * 1024, file);

        // Verify EBML header and find Segment start
        let mut seg_data_start = 0u64;
        let mut seg_end = file_len;
        let mut saw_ebml = false;
        while let Ok(Some(id)) = read_vint_id(&mut reader) {
            let Ok(Some(sz)) = read_vint_size(&mut reader) else {
                break;
            };
            let pos = reader.stream_position().unwrap_or(0);
            if id == EBML_ID_HEADER {
                saw_ebml = true;
                if sz != EBML_UNKNOWN_SIZE {
                    let _ = reader.seek(SeekFrom::Start(pos.saturating_add(sz)));
                }
            } else if id == EBML_ID_SEGMENT {
                seg_data_start = pos;
                seg_end = if sz == EBML_UNKNOWN_SIZE {
                    file_len
                } else {
                    pos.saturating_add(sz).min(file_len)
                };
                break;
            } else if sz == EBML_UNKNOWN_SIZE {
                break;
            } else {
                let _ = reader.seek(SeekFrom::Start(pos.saturating_add(sz)));
            }
        }
        if !saw_ebml || seg_data_start == 0 {
            return Err("无效 MKV/WebM：未找到 EBML Segment".into());
        }

        let mut timecode_scale_ns = 1_000_000u64; // default 1ms
        let mut duration_ticks = 0.0f64;
        let mut video_track_num = 0u64;
        let mut codec: Option<VideoCodec> = None;
        let mut width = 0u32;
        let mut height = 0u32;
        let mut bt709_explicit: Option<bool> = None;
        let mut nal_len_size = 4u8;
        let mut codec_config_annexb = Vec::new();
        let mut first_cluster_pos = 0u64;
        let mut cues: Vec<MkvCue> = Vec::new();
        let mut seek_head_cue_pos: Option<u64> = None;
        let mut is_webm = false;

        // Scan top-level Segment children until the first Cluster (plus optional SeekHead -> Cues)
        reader
            .seek(SeekFrom::Start(seg_data_start))
            .map_err(|e| format!("定位 Segment 失败：{e}"))?;

        while reader.stream_position().unwrap_or(seg_end) < seg_end {
            let elem_start = reader.stream_position().unwrap_or(seg_end);
            let Ok(Some(id)) = read_vint_id(&mut reader) else {
                break;
            };
            let Ok(Some(sz)) = read_vint_size(&mut reader) else {
                break;
            };
            let data_start = reader.stream_position().unwrap_or(seg_end);
            let next_pos = if sz == EBML_UNKNOWN_SIZE {
                seg_end
            } else {
                data_start.saturating_add(sz).min(seg_end)
            };

            match id {
                EBML_ID_INFO if sz != EBML_UNKNOWN_SIZE && sz <= 1024 * 1024 => {
                    let mut buf = vec![0u8; sz as usize];
                    if reader.read_exact(&mut buf).is_ok() {
                        iter_ebml_slice(&buf, |cid, body| match cid {
                            EBML_ID_TIMECODE_SCALE => {
                                let v = ebml_uint(body);
                                if v > 0 {
                                    timecode_scale_ns = v;
                                }
                            }
                            EBML_ID_DURATION => {
                                duration_ticks = ebml_float(body);
                            }
                            _ => {}
                        });
                    }
                }
                EBML_ID_TRACKS if sz != EBML_UNKNOWN_SIZE && sz <= 4 * 1024 * 1024 => {
                    let mut buf = vec![0u8; sz as usize];
                    if reader.read_exact(&mut buf).is_ok() {
                        iter_ebml_slice(&buf, |cid, entry| {
                            if cid != EBML_ID_TRACK_ENTRY || codec.is_some() {
                                return;
                            }
                            let mut tnum = 0u64;
                            let mut ttype = 0u64;
                            let mut cid_str = String::new();
                            let mut cpriv: Vec<u8> = Vec::new();
                            let mut pw = 0u32;
                            let mut ph = 0u32;
                            let mut mat_bt709: Option<bool> = None;
                            iter_ebml_slice(entry, |fid, fbody| match fid {
                                EBML_ID_TRACK_NUMBER => tnum = ebml_uint(fbody),
                                EBML_ID_TRACK_TYPE => ttype = ebml_uint(fbody),
                                EBML_ID_CODEC_ID => {
                                    cid_str = String::from_utf8_lossy(fbody).trim().to_string();
                                }
                                EBML_ID_CODEC_PRIVATE => cpriv = fbody.to_vec(),
                                EBML_ID_VIDEO => {
                                    iter_ebml_slice(fbody, |vid, vbody| match vid {
                                        EBML_ID_PIXEL_WIDTH => pw = ebml_uint(vbody) as u32,
                                        EBML_ID_PIXEL_HEIGHT => ph = ebml_uint(vbody) as u32,
                                        EBML_ID_COLOUR => {
                                            iter_ebml_slice(vbody, |colid, colbody| {
                                                if colid == EBML_ID_MATRIX_COEFFS {
                                                    let m = ebml_uint(colbody);
                                                    if m == 1 {
                                                        mat_bt709 = Some(true);
                                                    } else if m == 5 || m == 6 {
                                                        mat_bt709 = Some(false);
                                                    }
                                                }
                                            });
                                        }
                                        _ => {}
                                    });
                                }
                                _ => {}
                            });
                            if ttype != 1 || tnum == 0 {
                                return;
                            }
                            let parsed_codec = match cid_str.as_str() {
                                "V_MPEG4/ISO/AVC" => Some(VideoCodec::H264),
                                "V_MPEGH/ISO/HEVC" => Some(VideoCodec::Hevc),
                                "V_VP9" => {
                                    is_webm = true;
                                    Some(VideoCodec::Vp9)
                                }
                                _ => None,
                            };
                            if let Some(c) = parsed_codec {
                                codec = Some(c);
                                video_track_num = tnum;
                                width = pw;
                                height = ph;
                                bt709_explicit = mat_bt709;
                                match c {
                                    VideoCodec::H264 => {
                                        let (nls, cfg) = parse_avcc(&cpriv);
                                        nal_len_size = nls;
                                        codec_config_annexb = cfg;
                                    }
                                    VideoCodec::Hevc => {
                                        let (nls, cfg) = parse_hvcc(&cpriv);
                                        nal_len_size = nls;
                                        codec_config_annexb = cfg;
                                    }
                                    VideoCodec::Vp9 => {}
                                }
                            }
                        });
                    }
                }
                0x114D9B74 if sz != EBML_UNKNOWN_SIZE && sz <= 256 * 1024 => {
                    // SeekHead: locate Cues placed at the tail of the file (standard ffmpeg MKV layout!)
                    let mut buf = vec![0u8; sz as usize];
                    if reader.read_exact(&mut buf).is_ok() {
                        iter_ebml_slice(&buf, |sid, sbody| {
                            if sid != 0x4DBB {
                                return;
                            }
                            let mut target_id = 0u32;
                            let mut target_pos = 0u64;
                            iter_ebml_slice(sbody, |fid, fbody| match fid {
                                0x53AB => target_id = ebml_uint(fbody) as u32,
                                0x53AC => target_pos = ebml_uint(fbody),
                                _ => {}
                            });
                            if target_id == EBML_ID_CUES && target_pos > 0 {
                                seek_head_cue_pos = Some(seg_data_start.saturating_add(target_pos));
                            }
                        });
                    }
                }
                EBML_ID_CUES if sz != EBML_UNKNOWN_SIZE && sz <= 8 * 1024 * 1024 => {
                    let mut buf = vec![0u8; sz as usize];
                    if reader.read_exact(&mut buf).is_ok() {
                        parse_mkv_cues(
                            &buf,
                            video_track_num,
                            timecode_scale_ns,
                            seg_data_start,
                            &mut cues,
                        );
                    }
                }
                EBML_ID_CLUSTER => {
                    if first_cluster_pos == 0 {
                        first_cluster_pos = elem_start;
                    }
                    // Stop header scan once we hit the first Cluster & already have Tracks
                    if codec.is_some() {
                        break;
                    }
                }
                _ => {}
            }
            if reader.seek(SeekFrom::Start(next_pos)).is_err() {
                break;
            }
        }

        let codec = codec.ok_or_else(|| "MKV/WebM 中未找到受支持的视频轨（H.264 / H.265 / VP9）".to_string())?;
        if first_cluster_pos == 0 {
            return Err("MKV/WebM 中未找到媒体 Cluster".into());
        }

        // If Cues are at the end of file (referenced by SeekHead), read them once for O(log N) Seek!
        if cues.is_empty()
            && let Some(cue_pos) = seek_head_cue_pos
            && cue_pos < file_len
            && reader.seek(SeekFrom::Start(cue_pos)).is_ok()
            && let Ok(Some(EBML_ID_CUES)) = read_vint_id(&mut reader)
            && let Ok(Some(sz)) = read_vint_size(&mut reader)
            && sz != EBML_UNKNOWN_SIZE
            && sz <= 8 * 1024 * 1024
        {
            let mut buf = vec![0u8; sz as usize];
            if reader.read_exact(&mut buf).is_ok() {
                parse_mkv_cues(
                    &buf,
                    video_track_num,
                    timecode_scale_ns,
                    seg_data_start,
                    &mut cues,
                );
            }
        }
        cues.sort_by_key(|c| c.time_ms);

        let dur_ms = if duration_ticks > 0.0 {
            ((duration_ticks * timecode_scale_ns as f64) / 1_000_000.0).round() as u64
        } else {
            cues.last().map(|c| c.time_ms).unwrap_or(0)
        };
        let bt709 = bt709_explicit.unwrap_or(width >= 1280 || height >= 720);

        reader
            .seek(SeekFrom::Start(first_cluster_pos))
            .map_err(|e| format!("定位首个 Cluster 失败：{e}"))?;

        Ok(Self {
            reader,
            file_len,
            info: VideoTrackInfo {
                codec,
                container: if is_webm { "WebM" } else { "MKV" },
                width,
                height,
                dur_ms,
                bt709,
                nal_len_size,
                codec_config_annexb,
            },
            video_track_num,
            timecode_scale_ns,
            first_cluster_pos,
            cues,
            cur_cluster_timecode: 0,
            cur_cluster_end: 0,
            pending_frames: VecDeque::new(),
            block_buf: Vec::with_capacity(64 * 1024),
        })
    }

    pub fn seek_ms(&mut self, target_ms: u64) -> u64 {
        self.pending_frames.clear();
        self.cur_cluster_end = 0;
        if target_ms == 0 || self.cues.is_empty() {
            let _ = self.reader.seek(SeekFrom::Start(self.first_cluster_pos));
            return 0;
        }
        let mut chosen = self.cues[0];
        for &cue in &self.cues {
            if cue.time_ms <= target_ms {
                chosen = cue;
            } else {
                break;
            }
        }
        let _ = self.reader.seek(SeekFrom::Start(chosen.cluster_file_pos));
        chosen.time_ms
    }

    fn parse_block_into_queue(&mut self, block: &[u8], is_keyframe: bool) {
        let Some((track_num, tn_len)) = parse_vint_val_slice(block) else {
            return;
        };
        if track_num != self.video_track_num || tn_len + 3 > block.len() {
            return;
        }
        let rel_tc = i16::from_be_bytes([block[tn_len], block[tn_len + 1]]) as i64;
        let flags = block[tn_len + 2];
        let lacing = (flags >> 1) & 0x03;
        let payload = &block[tn_len + 3..];
        let pts_ticks = (self.cur_cluster_timecode as i64).saturating_add(rel_tc).max(0) as u64;
        let pts_ms = pts_ticks.saturating_mul(self.timecode_scale_ns) / 1_000_000;

        if lacing == 0 {
            let mut formatted = Vec::with_capacity(payload.len() + 64);
            format_sample_payload(&self.info, payload, is_keyframe, &mut formatted);
            self.pending_frames.push_back((pts_ms, is_keyframe, formatted));
            return;
        }
        if payload.is_empty() {
            return;
        }
        let n_frames = payload[0] as usize + 1;
        let mut pos = 1usize;
        let mut sizes = Vec::with_capacity(n_frames);
        match lacing {
            1 => {
                // Xiph lacing
                for _ in 0..n_frames.saturating_sub(1) {
                    let mut s = 0usize;
                    while pos < payload.len() {
                        let b = payload[pos] as usize;
                        pos += 1;
                        s += b;
                        if b < 255 {
                            break;
                        }
                    }
                    sizes.push(s);
                }
            }
            2 => {
                // Fixed-size lacing
                let rem = payload.len().saturating_sub(pos);
                let each = rem / n_frames.max(1);
                for _ in 0..n_frames.saturating_sub(1) {
                    sizes.push(each);
                }
            }
            3 => {
                // EBML lacing
                if n_frames > 1
                    && let Some((first_sz, l)) = parse_vint_val_slice(&payload[pos..])
                {
                    pos += l;
                    let mut cur = first_sz as i64;
                    sizes.push(cur.max(0) as usize);
                    for _ in 2..n_frames {
                        if let Some((delta, dl)) = parse_vint_signed_slice(&payload[pos..]) {
                            pos += dl;
                            cur = cur.saturating_add(delta);
                            sizes.push(cur.max(0) as usize);
                        } else {
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
        let mut frame_off = pos;
        for (idx, sz) in sizes.iter().copied().enumerate() {
            if frame_off + sz > payload.len() {
                return;
            }
            let kf = is_keyframe && idx == 0;
            let mut formatted = Vec::with_capacity(sz + 64);
            format_sample_payload(&self.info, &payload[frame_off..frame_off + sz], kf, &mut formatted);
            self.pending_frames.push_back((pts_ms, kf, formatted));
            frame_off += sz;
        }
        if frame_off < payload.len() {
            let kf = is_keyframe && sizes.is_empty();
            let mut formatted = Vec::with_capacity(payload.len() - frame_off + 64);
            format_sample_payload(&self.info, &payload[frame_off..], kf, &mut formatted);
            self.pending_frames.push_back((pts_ms, kf, formatted));
        }
    }

    pub fn next_sample(&mut self, out: &mut Vec<u8>) -> Result<Option<(u64, bool)>, String> {
        loop {
            if let Some((pts, kf, data)) = self.pending_frames.pop_front() {
                out.clear();
                out.extend_from_slice(&data);
                return Ok(Some((pts, kf)));
            }
            let pos = self.reader.stream_position().unwrap_or(self.file_len);
            if pos >= self.file_len {
                return Ok(None);
            }
            // If outside active Cluster, advance to the next Cluster element
            if pos >= self.cur_cluster_end {
                let mut entered = false;
                while self.reader.stream_position().unwrap_or(self.file_len) < self.file_len {
                    let Ok(Some(id)) = read_vint_id(&mut self.reader) else {
                        return Ok(None);
                    };
                    let Ok(Some(sz)) = read_vint_size(&mut self.reader) else {
                        return Ok(None);
                    };
                    let dpos = self.reader.stream_position().unwrap_or(self.file_len);
                    if id == EBML_ID_CLUSTER {
                        self.cur_cluster_timecode = 0;
                        self.cur_cluster_end = if sz == EBML_UNKNOWN_SIZE {
                            self.file_len
                        } else {
                            dpos.saturating_add(sz).min(self.file_len)
                        };
                        entered = true;
                        break;
                    } else if sz == EBML_UNKNOWN_SIZE {
                        return Ok(None);
                    } else {
                        let _ = self.reader.seek(SeekFrom::Start(dpos.saturating_add(sz)));
                    }
                }
                if !entered {
                    return Ok(None);
                }
            }

            // Read next child element inside current Cluster
            let elem_start = self.reader.stream_position().unwrap_or(self.file_len);
            if elem_start >= self.cur_cluster_end {
                continue;
            }
            let Ok(Some(id)) = read_vint_id(&mut self.reader) else {
                return Ok(None);
            };
            let Ok(Some(sz)) = read_vint_size(&mut self.reader) else {
                return Ok(None);
            };
            let dpos = self.reader.stream_position().unwrap_or(self.file_len);
            // If the Cluster had unknown size and we hit another top-level Cluster/Cues, start fresh
            if id == EBML_ID_CLUSTER {
                self.cur_cluster_timecode = 0;
                self.cur_cluster_end = if sz == EBML_UNKNOWN_SIZE {
                    self.file_len
                } else {
                    dpos.saturating_add(sz).min(self.file_len)
                };
                continue;
            }
            if id == EBML_ID_CUES || id == EBML_ID_TRACKS || id == EBML_ID_INFO {
                self.cur_cluster_end = 0;
                if sz != EBML_UNKNOWN_SIZE {
                    let _ = self.reader.seek(SeekFrom::Start(dpos.saturating_add(sz)));
                }
                continue;
            }
            if sz == EBML_UNKNOWN_SIZE || sz > 32 * 1024 * 1024 {
                return Ok(None);
            }
            match id {
                EBML_ID_CLUSTER_TIMECODE => {
                    let mut b = [0u8; 8];
                    let l = (sz as usize).min(8);
                    self.reader
                        .read_exact(&mut b[..l])
                        .map_err(|e| format!("读取 Cluster 时间戳失败：{e}"))?;
                    self.cur_cluster_timecode = ebml_uint(&b[..l]);
                }
                EBML_ID_SIMPLE_BLOCK => {
                    self.block_buf.resize(sz as usize, 0);
                    self.reader
                        .read_exact(&mut self.block_buf)
                        .map_err(|e| format!("读取 SimpleBlock 失败：{e}"))?;
                    let is_kf = parse_vint_val_slice(&self.block_buf)
                        .and_then(|(_, l)| self.block_buf.get(l + 2))
                        .map(|&f| (f & 0x80) != 0)
                        .unwrap_or(false);
                    let raw = std::mem::take(&mut self.block_buf);
                    self.parse_block_into_queue(&raw, is_kf);
                    self.block_buf = raw;
                }
                EBML_ID_BLOCK_GROUP => {
                    self.block_buf.resize(sz as usize, 0);
                    self.reader
                        .read_exact(&mut self.block_buf)
                        .map_err(|e| format!("读取 BlockGroup 失败：{e}"))?;
                    let mut blk: Option<Vec<u8>> = None;
                    let mut has_ref = false;
                    iter_ebml_slice(&self.block_buf, |bid, bbody| match bid {
                        EBML_ID_BLOCK => blk = Some(bbody.to_vec()),
                        EBML_ID_REFERENCE_BLOCK => has_ref = true,
                        _ => {}
                    });
                    if let Some(b) = blk {
                        self.parse_block_into_queue(&b, !has_ref);
                    }
                }
                _ => {
                    let _ = self.reader.seek(SeekFrom::Start(dpos.saturating_add(sz)));
                }
            }
        }
    }
}

fn parse_mkv_cues(
    buf: &[u8],
    video_track_num: u64,
    timecode_scale_ns: u64,
    seg_data_start: u64,
    out: &mut Vec<MkvCue>,
) {
    iter_ebml_slice(buf, |id, pt| {
        if id != EBML_ID_CUE_POINT {
            return;
        }
        let mut ctime = 0u64;
        let mut matched_pos: Option<u64> = None;
        iter_ebml_slice(pt, |pid, pbody| match pid {
            EBML_ID_CUE_TIME => ctime = ebml_uint(pbody),
            EBML_ID_CUE_TRACK_POS => {
                let mut track = 0u64;
                let mut cpos = 0u64;
                iter_ebml_slice(pbody, |tid, tbody| match tid {
                    EBML_ID_CUE_TRACK => track = ebml_uint(tbody),
                    EBML_ID_CUE_CLUSTER_POS => cpos = ebml_uint(tbody),
                    _ => {}
                });
                if video_track_num == 0 || track == video_track_num {
                    matched_pos = Some(seg_data_start.saturating_add(cpos));
                }
            }
            _ => {}
        });
        if let Some(cluster_file_pos) = matched_pos {
            let time_ms = ctime.saturating_mul(timecode_scale_ns) / 1_000_000;
            out.push(MkvCue {
                time_ms,
                cluster_file_pos,
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn mk_mp4_box(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut v = Vec::with_capacity(8 + payload.len());
        v.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
        v.extend_from_slice(tag);
        v.extend_from_slice(payload);
        v
    }

    fn ebml_vint_size(val: usize) -> Vec<u8> {
        if val < 0x7F {
            vec![0x80 | val as u8]
        } else if val < 0x3FFF {
            vec![0x40 | ((val >> 8) as u8), (val & 0xFF) as u8]
        } else {
            vec![
                0x20 | ((val >> 16) as u8),
                ((val >> 8) & 0xFF) as u8,
                (val & 0xFF) as u8,
            ]
        }
    }

    fn mk_ebml(id: &[u8], payload: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(id);
        v.extend_from_slice(&ebml_vint_size(payload.len()));
        v.extend_from_slice(payload);
        v
    }

    #[test]
    fn parse_avcc_and_hvcc_extract_parameter_sets_to_annexb() {
        // Minimal avcC: 1 SPS (0x67 0x42 0x00) + 1 PPS (0x68 0xCE)
        let avcc = [
            1, 0x42, 0x00, 0x1E, 0xFF, // nal_len_size = 4
            0xE1, 0x00, 0x03, 0x67, 0x42, 0x00, // 1 SPS
            0x01, 0x00, 0x02, 0x68, 0xCE, // 1 PPS
        ];
        let (nls, cfg) = parse_avcc(&avcc);
        assert_eq!(nls, 4);
        assert_eq!(cfg, vec![0, 0, 0, 1, 0x67, 0x42, 0x00, 0, 0, 0, 1, 0x68, 0xCE]);

        // Minimal hvcC: 23-byte header + 2 arrays (VPS + SPS)
        let mut hvcc = vec![0u8; 23];
        hvcc[0] = 1;
        hvcc[21] = 0xFF; // nal_len_size = 4
        hvcc[22] = 2; // 2 arrays
        hvcc.extend_from_slice(&[32, 0, 1, 0, 2, 0x40, 0x01]); // VPS
        hvcc.extend_from_slice(&[33, 0, 1, 0, 3, 0x42, 0x01, 0x01]); // SPS
        let (hnls, hcfg) = parse_hvcc(&hvcc);
        assert_eq!(hnls, 4);
        assert_eq!(
            hcfg,
            vec![0, 0, 0, 1, 0x40, 0x01, 0, 0, 0, 1, 0x42, 0x01, 0x01]
        );
    }

    #[test]
    fn mp4_hvc1_with_colr_before_hvcc_demuxes_and_seeks() {
        // Synthesize a complete minimal valid MP4 with `hvc1` + `colr`(BT.709) BEFORE `hvcC`
        // (regression test for mp4-0.14 crate which fails on hvc1 & non-first hvcC!).
        let ftyp = mk_mp4_box(b"ftyp", b"isom\x00\x00\x02\x00isomhvc1");
        let sample1 = [0u8, 0, 0, 4, 0x26, 0x01, 0xAA, 0xBB]; // IDR slice
        let sample2 = [0u8, 0, 0, 3, 0x02, 0x01, 0xCC]; // P slice
        let sample3 = [0u8, 0, 0, 4, 0x26, 0x01, 0xDD, 0xEE]; // 2nd IDR @ 1000ms
        let mut mdat_body = Vec::new();
        mdat_body.extend_from_slice(&sample1);
        mdat_body.extend_from_slice(&sample2);
        mdat_body.extend_from_slice(&sample3);
        let mdat = mk_mp4_box(b"mdat", &mdat_body);
        let sample_base_off = (ftyp.len() + 8) as u32;

        // Build `hvc1` sample entry with `colr` BEFORE `hvcC`
        let mut hvc1_body = vec![0u8; 78];
        hvc1_body[24..26].copy_from_slice(&1920u16.to_be_bytes());
        hvc1_body[26..28].copy_from_slice(&1080u16.to_be_bytes());
        let colr = mk_mp4_box(b"colr", &[b'n', b'c', b'l', b'x', 0, 1, 0, 1, 0, 1, 0]);
        let mut hvcc_raw = vec![0u8; 23];
        hvcc_raw[0] = 1;
        hvcc_raw[21] = 0xFF;
        hvcc_raw[22] = 1;
        hvcc_raw.extend_from_slice(&[33, 0, 1, 0, 2, 0x42, 0x01]);
        let hvcc = mk_mp4_box(b"hvcC", &hvcc_raw);
        hvc1_body.extend_from_slice(&colr);
        hvc1_body.extend_from_slice(&hvcc);
        let hvc1 = mk_mp4_box(b"hvc1", &hvc1_body);

        let mut stsd_body = vec![0, 0, 0, 0, 0, 0, 0, 1];
        stsd_body.extend_from_slice(&hvc1);
        let stsd = mk_mp4_box(b"stsd", &stsd_body);

        // stts: 3 samples * 500 ticks @ timescale=1000 => pts 0, 500, 1000ms
        let mut stts_body = vec![0, 0, 0, 0, 0, 0, 0, 1];
        stts_body.extend_from_slice(&3u32.to_be_bytes());
        stts_body.extend_from_slice(&500u32.to_be_bytes());
        let stts = mk_mp4_box(b"stts", &stts_body);

        // stss: keyframes at sample 1 and sample 3
        let mut stss_body = vec![0, 0, 0, 0, 0, 0, 0, 2];
        stss_body.extend_from_slice(&1u32.to_be_bytes());
        stss_body.extend_from_slice(&3u32.to_be_bytes());
        let stss = mk_mp4_box(b"stss", &stss_body);

        let mut stsc_body = vec![0, 0, 0, 0, 0, 0, 0, 1];
        stsc_body.extend_from_slice(&1u32.to_be_bytes());
        stsc_body.extend_from_slice(&3u32.to_be_bytes());
        stsc_body.extend_from_slice(&1u32.to_be_bytes());
        let stsc = mk_mp4_box(b"stsc", &stsc_body);

        let mut stsz_body = vec![0, 0, 0, 0, 0, 0, 0, 0];
        stsz_body.extend_from_slice(&3u32.to_be_bytes());
        stsz_body.extend_from_slice(&(sample1.len() as u32).to_be_bytes());
        stsz_body.extend_from_slice(&(sample2.len() as u32).to_be_bytes());
        stsz_body.extend_from_slice(&(sample3.len() as u32).to_be_bytes());
        let stsz = mk_mp4_box(b"stsz", &stsz_body);

        let mut stco_body = vec![0, 0, 0, 0, 0, 0, 0, 1];
        stco_body.extend_from_slice(&sample_base_off.to_be_bytes());
        let stco = mk_mp4_box(b"stco", &stco_body);

        let mut stbl_body = Vec::new();
        for b in [stsd, stts, stss, stsc, stsz, stco] {
            stbl_body.extend_from_slice(&b);
        }
        let stbl = mk_mp4_box(b"stbl", &stbl_body);
        let minf = mk_mp4_box(b"minf", &stbl);
        let mut mdhd_body = vec![0u8; 24];
        mdhd_body[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mdhd_body[16..20].copy_from_slice(&1500u32.to_be_bytes());
        let mdhd = mk_mp4_box(b"mdhd", &mdhd_body);
        let mut hdlr_body = vec![0u8; 16];
        hdlr_body[8..12].copy_from_slice(b"vide");
        let hdlr = mk_mp4_box(b"hdlr", &hdlr_body);
        let mut mdia_body = Vec::new();
        mdia_body.extend_from_slice(&mdhd);
        mdia_body.extend_from_slice(&hdlr);
        mdia_body.extend_from_slice(&minf);
        let mdia = mk_mp4_box(b"mdia", &mdia_body);
        let trak = mk_mp4_box(b"trak", &mdia);
        let moov = mk_mp4_box(b"moov", &trak);

        let tmp = std::env::temp_dir().join(format!("baize-demux-hvc1-{}.mp4", std::process::id()));
        {
            let mut f = File::create(&tmp).unwrap();
            f.write_all(&ftyp).unwrap();
            f.write_all(&mdat).unwrap();
            f.write_all(&moov).unwrap();
        }

        let mut demux = VideoDemuxer::open(&tmp).expect("open hvc1 mp4");
        assert_eq!(demux.info().codec, VideoCodec::Hevc);
        assert_eq!(demux.info().width, 1920);
        assert_eq!(demux.info().height, 1080);
        assert_eq!(demux.info().dur_ms, 1500);
        assert!(demux.info().bt709);

        let mut pkt = Vec::new();
        let (pts0, kf0) = demux.next_sample(&mut pkt).unwrap().unwrap();
        assert_eq!((pts0, kf0), (0, true));
        assert_eq!(pkt, vec![0, 0, 0, 1, 0x42, 0x01, 0, 0, 0, 1, 0x26, 0x01, 0xAA, 0xBB]);
        let (pts1, kf1) = demux.next_sample(&mut pkt).unwrap().unwrap();
        assert_eq!((pts1, kf1), (500, false));
        assert_eq!(pkt, vec![0, 0, 0, 1, 0x02, 0x01, 0xCC]);

        // Seek to 1100ms -> snaps to keyframe at 1000ms
        assert_eq!(demux.seek_ms(1100), 1000);
        let (pts2, kf2) = demux.next_sample(&mut pkt).unwrap().unwrap();
        assert_eq!((pts2, kf2), (1000, true));
        assert!(pkt.ends_with(&[0x26, 0x01, 0xDD, 0xEE]));
        assert!(demux.next_sample(&mut pkt).unwrap().is_none());

        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn mkv_hevc_demux_cues_seek_and_corrupt_negative() {
        // Build a complete minimal valid MKV with Info + Tracks(HEVC) + 2 Clusters + Cues
        let ebml_hdr = mk_ebml(&[0x1A, 0x45, 0xDF, 0xA3], &mk_ebml(&[0x42, 0x82], b"matroska"));

        let mut info_body = Vec::new();
        info_body.extend_from_slice(&mk_ebml(&[0x2A, 0xD7, 0xB1], &1_000_000u32.to_be_bytes()));
        info_body.extend_from_slice(&mk_ebml(&[0x44, 0x89], &2000.0f64.to_be_bytes()));
        let info = mk_ebml(&[0x15, 0x49, 0xA9, 0x66], &info_body);

        let mut hvcc_raw = vec![0u8; 23];
        hvcc_raw[0] = 1;
        hvcc_raw[21] = 0xFF;
        hvcc_raw[22] = 1;
        hvcc_raw.extend_from_slice(&[33, 0, 1, 0, 2, 0x42, 0x01]);
        let mut vid_body = Vec::new();
        vid_body.extend_from_slice(&mk_ebml(&[0xB0], &1280u16.to_be_bytes()));
        vid_body.extend_from_slice(&mk_ebml(&[0xBA], &720u16.to_be_bytes()));
        let mut trk_body = Vec::new();
        trk_body.extend_from_slice(&mk_ebml(&[0xD7], &[1]));
        trk_body.extend_from_slice(&mk_ebml(&[0x83], &[1])); // video
        trk_body.extend_from_slice(&mk_ebml(&[0x86], b"V_MPEGH/ISO/HEVC"));
        trk_body.extend_from_slice(&mk_ebml(&[0x63, 0xA2], &hvcc_raw));
        trk_body.extend_from_slice(&mk_ebml(&[0xE0], &vid_body));
        let tracks = mk_ebml(&[0x16, 0x54, 0xAE, 0x6B], &mk_ebml(&[0xAE], &trk_body));

        let mut sb1 = vec![0x81, 0x00, 0x00, 0x80]; // track=1, rel=0, keyframe=1
        sb1.extend_from_slice(&[0, 0, 0, 3, 0x26, 0x01, 0x11]);
        let mut c1_body = mk_ebml(&[0xE7], &0u16.to_be_bytes());
        c1_body.extend_from_slice(&mk_ebml(&[0xA3], &sb1));
        let cluster1 = mk_ebml(&[0x1F, 0x43, 0xB6, 0x75], &c1_body);

        let mut sb2 = vec![0x81, 0x00, 0x00, 0x80]; // track=1, rel=0, keyframe=1
        sb2.extend_from_slice(&[0, 0, 0, 3, 0x26, 0x01, 0x22]);
        let mut c2_body = mk_ebml(&[0xE7], &1000u16.to_be_bytes());
        c2_body.extend_from_slice(&mk_ebml(&[0xA3], &sb2));
        let cluster2 = mk_ebml(&[0x1F, 0x43, 0xB6, 0x75], &c2_body);

        // Compute Cluster offsets relative to Segment data start (Cues placed right before Clusters)
        let mut cues_est = Vec::new();
        let make_cues = |c1_off: u64, c2_off: u64| {
            let mut cp = Vec::new();
            for (t, off) in [(0u16, c1_off), (1000u16, c2_off)] {
                let mut tp = mk_ebml(&[0xF7], &[1]);
                tp.extend_from_slice(&mk_ebml(&[0xF1], &(off as u16).to_be_bytes()));
                let mut pt = mk_ebml(&[0xB3], &t.to_be_bytes());
                pt.extend_from_slice(&mk_ebml(&[0xB7], &tp));
                cp.extend_from_slice(&mk_ebml(&[0xBB], &pt));
            }
            mk_ebml(&[0x1C, 0x53, 0xBB, 0x6B], &cp)
        };
        let dummy_cues = make_cues(0, 0);
        let c1_off = (info.len() + tracks.len() + dummy_cues.len()) as u64;
        let c2_off = c1_off + cluster1.len() as u64;
        cues_est.extend_from_slice(&make_cues(c1_off, c2_off));

        let mut seg_body = Vec::new();
        seg_body.extend_from_slice(&info);
        seg_body.extend_from_slice(&tracks);
        seg_body.extend_from_slice(&cues_est);
        seg_body.extend_from_slice(&cluster1);
        seg_body.extend_from_slice(&cluster2);
        let seg = mk_ebml(&[0x18, 0x53, 0x80, 0x67], &seg_body);

        let tmp = std::env::temp_dir().join(format!("baize-demux-test-{}.mkv", std::process::id()));
        {
            let mut f = File::create(&tmp).unwrap();
            f.write_all(&ebml_hdr).unwrap();
            f.write_all(&seg).unwrap();
        }

        let mut demux = VideoDemuxer::open(&tmp).expect("open synthetic mkv");
        assert_eq!(demux.info().container, "MKV");
        assert_eq!(demux.info().codec, VideoCodec::Hevc);
        assert_eq!(demux.info().width, 1280);
        assert_eq!(demux.info().height, 720);
        assert_eq!(demux.info().dur_ms, 2000);

        let mut pkt = Vec::new();
        assert_eq!(demux.next_sample(&mut pkt).unwrap(), Some((0, true)));
        assert!(pkt.ends_with(&[0, 0, 0, 1, 0x26, 0x01, 0x11]));
        assert_eq!(demux.next_sample(&mut pkt).unwrap(), Some((1000, true)));
        assert!(pkt.ends_with(&[0, 0, 0, 1, 0x26, 0x01, 0x22]));
        assert_eq!(demux.next_sample(&mut pkt).unwrap(), None);

        // Seek via Cues back to Cluster 2 (1000ms)
        assert_eq!(demux.seek_ms(1200), 1000);
        assert_eq!(demux.next_sample(&mut pkt).unwrap(), Some((1000, true)));
        assert!(pkt.ends_with(&[0, 0, 0, 1, 0x26, 0x01, 0x22]));

        // Positive 2: ffmpeg-style MKV with SeekHead at front pointing to Cues at tail of file
        let make_seekhead = |cues_rel_off: u64| {
            let mut seek_entry = mk_ebml(&[0x53, 0xAB], &EBML_ID_CUES.to_be_bytes());
            seek_entry.extend_from_slice(&mk_ebml(&[0x53, 0xAC], &(cues_rel_off as u16).to_be_bytes()));
            mk_ebml(&[0x11, 0x4D, 0x9B, 0x74], &mk_ebml(&[0x4D, 0xBB], &seek_entry))
        };
        let dummy_sh = make_seekhead(0);
        let tail_c1_off = (dummy_sh.len() + info.len() + tracks.len()) as u64;
        let tail_c2_off = tail_c1_off + cluster1.len() as u64;
        let tail_cues_off = tail_c2_off + cluster2.len() as u64;
        let sh = make_seekhead(tail_cues_off);
        assert_eq!(sh.len(), dummy_sh.len());
        let tail_cues = make_cues(tail_c1_off, tail_c2_off);
        let mut tail_seg_body = Vec::new();
        tail_seg_body.extend_from_slice(&sh);
        tail_seg_body.extend_from_slice(&info);
        tail_seg_body.extend_from_slice(&tracks);
        tail_seg_body.extend_from_slice(&cluster1);
        tail_seg_body.extend_from_slice(&cluster2);
        tail_seg_body.extend_from_slice(&tail_cues);
        let tail_seg = mk_ebml(&[0x18, 0x53, 0x80, 0x67], &tail_seg_body);
        let tmp_tail =
            std::env::temp_dir().join(format!("baize-demux-tail-{}.mkv", std::process::id()));
        {
            let mut f = File::create(&tmp_tail).unwrap();
            f.write_all(&ebml_hdr).unwrap();
            f.write_all(&tail_seg).unwrap();
        }
        let mut tail_demux = VideoDemuxer::open(&tmp_tail).expect("open ffmpeg-style tail-cues mkv");
        assert_eq!(tail_demux.seek_ms(1000), 1000);
        assert_eq!(tail_demux.next_sample(&mut pkt).unwrap(), Some((1000, true)));
        assert!(pkt.ends_with(&[0, 0, 0, 1, 0x26, 0x01, 0x22]));
        let _ = std::fs::remove_file(&tmp_tail);

        // Negative: corrupt file MUST cleanly error without panicking
        let bad = std::env::temp_dir().join(format!("baize-demux-bad-{}.mkv", std::process::id()));
        std::fs::write(&bad, b"garbage-bytes-not-ebml").unwrap();
        assert!(VideoDemuxer::open(&bad).is_err());

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(&bad);
    }

    #[test]
    fn mp4_elst_aligns_bframe_ctts_and_empty_edit_delay() {
        let mk_box = |typ: &[u8; 4], body: &[u8]| -> Vec<u8> {
            let mut v = Vec::with_capacity(8 + body.len());
            v.extend_from_slice(&((8 + body.len()) as u32).to_be_bytes());
            v.extend_from_slice(typ);
            v.extend_from_slice(body);
            v
        };
        // Positive 1: standard x264/ByteDance B-frame elst (media_time = 2000 ticks @ 24000Hz)
        let mut elst_body = vec![0u8, 0, 0, 0]; // version=0, flags=0
        elst_body.extend_from_slice(&1u32.to_be_bytes()); // entry_count=1
        elst_body.extend_from_slice(&10000u32.to_be_bytes()); // segment_duration
        elst_body.extend_from_slice(&2000i32.to_be_bytes()); // media_time = +2000
        elst_body.extend_from_slice(&[0, 1, 0, 0]); // media_rate = 1.0
        let trak1 = mk_box(b"edts", &mk_box(b"elst", &elst_body));
        assert_eq!(parse_mp4_elst(&trak1, 1000), (0, 2000));

        // Positive 2: leading empty edit (delay 150ms @ movie_timescale=1000) + media_time=500
        let mut elst2 = vec![0u8, 0, 0, 0];
        elst2.extend_from_slice(&2u32.to_be_bytes());
        elst2.extend_from_slice(&150u32.to_be_bytes());
        elst2.extend_from_slice(&(-1i32).to_be_bytes());
        elst2.extend_from_slice(&[0, 1, 0, 0]);
        elst2.extend_from_slice(&5000u32.to_be_bytes());
        elst2.extend_from_slice(&500i32.to_be_bytes());
        elst2.extend_from_slice(&[0, 1, 0, 0]);
        let trak2 = mk_box(b"edts", &mk_box(b"elst", &elst2));
        assert_eq!(parse_mp4_elst(&trak2, 1000), (150, 500));

        // Negative: missing edts/elst returns neutral (0, 0)
        assert_eq!(parse_mp4_elst(&[], 1000), (0, 0));
    }

    #[test]
    fn mp4_esds_parser_extracts_aac_and_mp3_audio_specific_config() {
        // Positive 1: standard AAC-LC 48kHz stereo ESDS (`AudioSpecificConfig = [0x11, 0x90]`)
        let esds_aac: Vec<u8> = vec![
            0, 0, 0, 0, // version + flags
            0x03, 0x19, // ES_DescrTag len=25
            0x00, 0x02, 0x00, // ES_ID=2, flags=0
            0x04, 0x11, // DecoderConfigDescrTag len=17
            0x40, // objectTypeIndication = MPEG-4 AAC
            0x15, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, // 12B config
            0x05, 0x02, 0x11, 0x90, // DecSpecificInfoTag len=2 -> [0x11, 0x90]
            0x06, 0x01, 0x02, // SLConfigDescriptor
        ];
        let (c, asc) = parse_mp4_esds(&esds_aac).expect("parse valid AAC esds");
        assert_eq!(c, Mp4AudioCodec::Aac);
        assert_eq!(asc, vec![0x11, 0x90]);

        // Positive 2: MP3 in MP4 (`oti = 0x6B`)
        let esds_mp3: Vec<u8> = vec![
            0, 0, 0, 0, 0x03, 0x12, 0x00, 0x01, 0x00, 0x04, 0x0D, 0x6B, 0x15, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0,
        ];
        let (c2, asc2) = parse_mp4_esds(&esds_mp3).expect("parse valid MP3 esds");
        assert_eq!(c2, Mp4AudioCodec::Mp3);
        assert!(asc2.is_empty());

        // Negative: truncated / unknown OTI returns None cleanly
        assert!(parse_mp4_esds(&[0, 0, 0, 0]).is_none());
    }
}
