//! Jailed media & document vault host bridge (`app-photos` and `app-files`) for `aginx-term`.
//!
//! Enforces strict canonical-path confinement inside `/home/photos/`, `/home/files/`, and
//! `/home/jianmu/chats/` (read/preview/export only; deletion is strictly limited to
//! `/home/photos/` and `/home/files/`).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use baize_common::jianmu;
use serde_json::{json, Value};

use crate::media_player::{
    extract_video_thumb, is_audio_filename, is_video_filename, probe_audio_info,
    probe_video_duration_secs, probe_video_info,
};

pub fn videos_dir(home: &Path) -> PathBuf {
    home.join("videos")
}

pub fn music_dir(home: &Path) -> PathBuf {
    home.join("music")
}

const MAX_MEDIA_READ_BYTES: u64 = 16 * 1024 * 1024;
const MAX_PREVIEW_BYTES: usize = 16 * 1024;

/// Canonicalize `raw_path` and verify it lives strictly inside allowed user media/file/chat roots.
pub fn resolve_jailed_file(
    home: &Path,
    raw_path: &str,
    allow_photos: bool,
    allow_files: bool,
    allow_jianmu_chats: bool,
) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("无效文件路径".into());
    }
    let target = fs::canonicalize(trimmed).map_err(|_| format!("文件不存在：{trimmed}"))?;
    if !target.is_file() {
        return Err("仅支持常规文件".into());
    }
    let mut allowed = Vec::new();
    if allow_photos {
        let p = jianmu::photos_dir(home);
        let _ = fs::create_dir_all(&p);
        if let Ok(c) = fs::canonicalize(&p) {
            allowed.push(c);
        }
        let v = videos_dir(home);
        let _ = fs::create_dir_all(&v);
        if let Ok(c) = fs::canonicalize(&v) {
            allowed.push(c);
        }
    }
    if allow_files {
        let f = jianmu::files_dir(home);
        let _ = fs::create_dir_all(&f);
        if let Ok(c) = fs::canonicalize(&f) {
            allowed.push(c);
        }
        let m = music_dir(home);
        let _ = fs::create_dir_all(&m);
        if let Ok(c) = fs::canonicalize(&m) {
            allowed.push(c);
        }
    }
    if allow_jianmu_chats {
        let jc = jianmu::chats_root(home);
        let _ = fs::create_dir_all(&jc);
        if let Ok(c) = fs::canonicalize(&jc) {
            allowed.push(c);
        }
    }
    if allowed.iter().any(|root| target.starts_with(root)) {
        Ok(target)
    } else {
        Err("安全拦截：禁止访问建木/相册/文件目录之外的路径".into())
    }
}

pub fn file_mtime_secs(p: &Path) -> u64 {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn is_image_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".png")
        || lower.ends_with(".webp")
        || lower.ends_with(".gif")
}

pub fn list_photos(home: &Path) -> Vec<Value> {
    let dir = jianmu::photos_dir(home);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut rows: Vec<(u64, String, Value)> = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let is_img = is_image_filename(&name);
        let is_vid = is_video_filename(&name);
        if name.starts_with('.') || (!is_img && !is_vid) {
            continue;
        }
        let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let mtime = file_mtime_secs(&p);
        let dur = if is_vid {
            probe_video_duration_secs(&p)
        } else {
            0
        };
        let source = if is_vid {
            "视频"
        } else if name.starts_with("cam_") || name.starts_with("IMG_") {
            "相机"
        } else if name.starts_with("wx_") || name.starts_with("jm_") || name.starts_with("sent_") {
            "建木"
        } else {
            "本机"
        };
        rows.push((
            mtime,
            name.clone(),
            json!({
                "name": name,
                "path": p.to_string_lossy(),
                "size": size,
                "mtime": mtime,
                "source": source,
                "kind": if is_vid { "video" } else { "image" },
                "duration_secs": dur,
            }),
        ));
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    rows.into_iter().map(|(_, _, v)| v).collect()
}

pub fn list_files(home: &Path) -> Vec<Value> {
    let dir = jianmu::files_dir(home);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut rows: Vec<(u64, String, Value)> = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let mtime = file_mtime_secs(&p);
        let category = jianmu::classify_file_category(&name);
        rows.push((
            mtime,
            name.clone(),
            json!({
                "name": name,
                "path": p.to_string_lossy(),
                "size": size,
                "mtime": mtime,
                "category": category,
                "is_image": is_image_filename(&name),
                "is_video": is_video_filename(&name),
                "is_audio": is_audio_filename(&name),
            }),
        ));
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    rows.into_iter().map(|(_, _, v)| v).collect()
}

pub fn read_media_data_url(
    home: &Path,
    raw_path: &str,
    max_dim: Option<u32>,
    crop_square: bool,
) -> Result<Value, String> {
    let target = resolve_jailed_file(home, raw_path, true, true, true)?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let cap_dim = max_dim.filter(|&d| d >= 64).unwrap_or(960).clamp(120, 1440);
    if is_video_filename(&name) {
        let (jpg, img_w, img_h, dur) = extract_video_thumb(&target, cap_dim, crop_square)?;
        let b64 = jianmu::base64_encode(&jpg);
        return Ok(json!({
            "name": name,
            "path": target.to_string_lossy(),
            "mime": "image/jpeg",
            "size": jpg.len(),
            "width": img_w,
            "height": img_h,
            "duration_secs": dur,
            "kind": "video",
            "data_url": format!("data:image/jpeg;base64,{b64}"),
        }));
    }
    let md = fs::metadata(&target).map_err(|e| format!("读取元数据失败：{e}"))?;
    if md.len() > MAX_MEDIA_READ_BYTES {
        return Err(format!("图片过大（超过 {} MB）", MAX_MEDIA_READ_BYTES / 1024 / 1024));
    }
    let orig_bytes = fs::read(&target).map_err(|e| format!("读取图片失败：{e}"))?;
    let (max_w, max_h) = if crop_square {
        (cap_dim, cap_dim)
    } else if cap_dim >= 960 {
        (cap_dim.min(1080), 1800) // D14-exempt: full-HD image cap
    } else {
        (cap_dim, cap_dim)
    };
    let mime_for = |bytes: &[u8]| match jianmu::detect_image_ext(bytes) {
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "image/jpeg",
    };
    let (bytes, mime, img_w, img_h) = if crop_square || orig_bytes.len() > 24 * 1024 {
        let q = if cap_dim <= 520 { 78 } else { 85 };
        match aginx_img::encode_jpeg_thumb_sized(&orig_bytes, max_w, max_h, q, crop_square) {
            Some(t) if !t.bytes.is_empty() && (crop_square || t.bytes.len() <= orig_bytes.len()) => {
                (t.bytes, "image/jpeg", t.w, t.h)
            }
            Some(t) => {
                let m = mime_for(&orig_bytes);
                (orig_bytes, m, t.w, t.h)
            }
            None => {
                let m = mime_for(&orig_bytes);
                (orig_bytes, m, 0, 0)
            }
        }
    } else {
        let (dw, dh) = aginx_img::decode_scaled(&orig_bytes, 4096, 4096)
            .map(|b| (b.w, b.h))
            .unwrap_or((0, 0));
        let m = mime_for(&orig_bytes);
        (orig_bytes, m, dw, dh)
    };
    let b64 = jianmu::base64_encode(&bytes);
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    Ok(json!({
        "name": name,
        "path": target.to_string_lossy(),
        "mime": mime,
        "size": bytes.len(),
        "width": img_w,
        "height": img_h,
        "data_url": format!("data:{mime};base64,{b64}"),
    }))
}

pub fn preview_file(home: &Path, raw_path: &str) -> Result<Value, String> {
    let target = resolve_jailed_file(home, raw_path, true, true, true)?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let size = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
    if is_image_filename(&name) {
        let img = read_media_data_url(home, raw_path, Some(1080), false)?; // D14-exempt: full-HD preview cap
        return Ok(json!({
            "kind": "image",
            "name": name,
            "path": target.to_string_lossy(),
            "size": size,
            "width": img["width"],
            "height": img["height"],
            "data_url": img["data_url"],
        }));
    }
    let mut bytes = Vec::new();
    {
        use std::io::Read;
        let f = fs::File::open(&target).map_err(|e| format!("读取文件失败：{e}"))?;
        f.take((MAX_PREVIEW_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("读取文件失败：{e}"))?;
    }
    let truncated = bytes.len() > MAX_PREVIEW_BYTES;
    let slice = &bytes[..bytes.len().min(MAX_PREVIEW_BYTES)];
    let is_binary = slice.iter().take(512).filter(|&&b| b == 0).count() > 0;
    if is_binary {
        return Ok(json!({
            "kind": "binary",
            "name": name,
            "path": target.to_string_lossy(),
            "size": size,
            "category": jianmu::classify_file_category(&name),
            "text": "",
            "truncated": false,
        }));
    }
    let text = String::from_utf8_lossy(slice).to_string();
    Ok(json!({
        "kind": "text",
        "name": name,
        "path": target.to_string_lossy(),
        "size": size,
        "category": jianmu::classify_file_category(&name),
        "text": text,
        "truncated": truncated,
    }))
}

pub fn delete_jailed_file(home: &Path, raw_path: &str) -> Result<Value, String> {
    let target = resolve_jailed_file(home, raw_path, true, true, false)?;
    fs::remove_file(&target).map_err(|e| format!("删除失败：{e}"))?;
    Ok(json!({ "ok": true, "deleted": target.to_string_lossy() }))
}

fn stem_display_title(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| name.to_string())
}

fn walk_media_dir(
    dir: &Path,
    src: &'static str,
    depth: usize,
    seen_dirs: &mut HashSet<PathBuf>,
    seen_files: &mut HashSet<PathBuf>,
    out: &mut Vec<(PathBuf, &'static str)>,
) {
    if depth > 4 {
        return;
    }
    let canon_dir = match fs::canonicalize(dir) {
        Ok(c) if c.is_dir() => c,
        _ => return,
    };
    if !seen_dirs.insert(canon_dir) {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let p = entry.path();
        if p.is_dir() {
            walk_media_dir(&p, src, depth + 1, seen_dirs, seen_files, out);
        } else if p.is_file() {
            let canon = fs::canonicalize(&p).unwrap_or(p);
            if seen_files.insert(canon.clone()) {
                out.push((canon, src));
            }
        }
    }
}

fn collect_media_paths(
    home: &Path,
    primary_dir: PathBuf,
    primary_label: &'static str,
    include_photos: bool,
) -> Vec<(PathBuf, &'static str)> {
    let mut roots: Vec<(PathBuf, &'static str)> = Vec::new();
    let _ = fs::create_dir_all(&primary_dir);
    roots.push((primary_dir, primary_label));
    if include_photos {
        roots.push((jianmu::photos_dir(home), "相册"));
    }
    roots.push((jianmu::files_dir(home), "文件"));
    roots.push((jianmu::chats_root(home), "建木"));

    let mut seen_dirs = HashSet::new();
    let mut seen_files = HashSet::new();
    let mut out = Vec::new();
    for (dir, src) in roots {
        walk_media_dir(&dir, src, 0, &mut seen_dirs, &mut seen_files, &mut out);
    }
    out
}

/// Scan `/home/videos`, `/home/photos`, `/home/files`, and `/home/jianmu/chats/*` for videos.
pub fn list_videos(home: &Path) -> Vec<Value> {
    let mut rows: Vec<(u64, String, Value)> = Vec::new();
    for (p, source) in collect_media_paths(home, videos_dir(home), "视频", true) {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if !is_video_filename(&name) {
            continue;
        }
        let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let mtime = file_mtime_secs(&p);
        let vinfo = probe_video_info(&p);
        let duration_secs = vinfo.as_ref().map(|i| i.dur_ms / 1000).unwrap_or(0);
        let codec = vinfo.as_ref().map(|i| i.codec.label()).unwrap_or("");
        let container = vinfo.as_ref().map(|i| i.container).unwrap_or("");
        let width = vinfo.as_ref().map(|i| i.width).unwrap_or(0);
        let height = vinfo.as_ref().map(|i| i.height).unwrap_or(0);
        let deletable = source != "建木";
        rows.push((
            mtime,
            name.clone(),
            json!({
                "name": name,
                "title": stem_display_title(&name),
                "path": p.to_string_lossy(),
                "size": size,
                "mtime": mtime,
                "duration_secs": duration_secs,
                "codec": codec,
                "container": container,
                "width": width,
                "height": height,
                "source": source,
                "deletable": deletable,
            }),
        ));
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    rows.into_iter().map(|(_, _, v)| v).collect()
}

/// Scan `/home/music`, `/home/files`, and `/home/jianmu/chats/*` for audio tracks with tags & duration.
pub fn list_audios(home: &Path) -> Vec<Value> {
    let mut rows: Vec<(u64, String, Value)> = Vec::new();
    for (p, source) in collect_media_paths(home, music_dir(home), "音乐", false) {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if !is_audio_filename(&name) {
            continue;
        }
        let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let mtime = file_mtime_secs(&p);
        let meta = probe_audio_info(&p);
        let title = if !meta.title.is_empty() {
            meta.title
        } else {
            stem_display_title(&name)
        };
        let deletable = source != "建木";
        rows.push((
            mtime,
            name.clone(),
            json!({
                "name": name,
                "title": title,
                "artist": meta.artist,
                "album": meta.album,
                "codec": meta.codec,
                "sample_rate": meta.sample_rate,
                "channels": meta.channels,
                "duration_ms": meta.dur_ms,
                "path": p.to_string_lossy(),
                "size": size,
                "mtime": mtime,
                "source": source,
                "deletable": deletable,
            }),
        ));
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    rows.into_iter().map(|(_, _, v)| v).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(1);

    fn tmp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "baize-mediahost-{}-{}-{}",
            tag,
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(p.join("videos")).unwrap();
        fs::create_dir_all(p.join("music")).unwrap();
        fs::create_dir_all(p.join("photos")).unwrap();
        fs::create_dir_all(p.join("files")).unwrap();
        fs::create_dir_all(p.join("knowledge")).unwrap();
        p
    }

    fn minimal_wav_bytes() -> Vec<u8> {
        let frames = 4800usize; // 100ms @ 48kHz stereo
        let data_bytes = (frames * 4) as u32;
        let mut buf = Vec::with_capacity(44 + data_bytes as usize);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        buf.extend_from_slice(b"WAVEfmt ");
        buf.extend_from_slice(&16u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&48_000u32.to_le_bytes());
        buf.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
        buf.extend_from_slice(&4u16.to_le_bytes());
        buf.extend_from_slice(&16u16.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&data_bytes.to_le_bytes());
        buf.resize(44 + data_bytes as usize, 0);
        buf
    }

    #[test]
    fn list_videos_and_audios_aggregate_sources_and_enforce_jail() {
        let h = tmp_home("vault");
        let vid_primary = h.join("videos/demo.mp4");
        fs::write(&vid_primary, b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isommp41").unwrap();
        let vid_photo = h.join("photos/clip.mov");
        fs::write(&vid_photo, b"\x00\x00\x00\x18ftypqt  \x00\x00\x02\x00qt  ").unwrap();
        let (chat_vid, _) = jianmu::save_chat_video(
            &h,
            "weixin:u1",
            "wx",
            b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isommp41",
        )
        .unwrap();

        let mus_primary = h.join("music/ambient.wav");
        fs::write(&mus_primary, minimal_wav_bytes()).unwrap();
        let mus_file = h.join("files/voice.wav");
        fs::write(&mus_file, minimal_wav_bytes()).unwrap();
        let (chat_aud, _) =
            jianmu::save_chat_file(&h, "weixin:u1", "note.wav", &minimal_wav_bytes()).unwrap();

        let secret = h.join("knowledge/private.md");
        fs::write(&secret, "secret").unwrap();

        // Positive: videos & audios list all allowed roots with accurate source + deletable flags
        let vids = list_videos(&h);
        assert_eq!(vids.len(), 3);
        assert!(vids.iter().any(|v| v["name"] == "demo.mp4" && v["source"] == "视频" && v["deletable"] == true));
        assert!(vids.iter().any(|v| v["name"] == "clip.mov" && v["source"] == "相册" && v["deletable"] == true));
        assert!(vids.iter().any(|v| v["path"] == fs::canonicalize(&chat_vid).unwrap().to_string_lossy().as_ref() && v["source"] == "建木" && v["deletable"] == false));

        let auds = list_audios(&h);
        assert_eq!(auds.len(), 3);
        let amb = auds.iter().find(|a| a["name"] == "ambient.wav").unwrap();
        assert_eq!(amb["source"], "音乐");
        assert_eq!(amb["deletable"], true);
        assert_eq!(amb["codec"], "WAV");
        assert_eq!(amb["sample_rate"], 48_000);
        assert_eq!(amb["channels"], 2);
        assert!(amb["duration_ms"].as_u64().unwrap() >= 90);
        assert!(auds.iter().any(|a| a["name"] == "voice.wav" && a["source"] == "文件" && a["deletable"] == true));
        assert!(auds.iter().any(|a| a["path"] == fs::canonicalize(&chat_aud).unwrap().to_string_lossy().as_ref() && a["source"] == "建木" && a["deletable"] == false));

        // Positive: resolve_jailed_file allows /home/videos and /home/music
        assert!(resolve_jailed_file(&h, &vid_primary.to_string_lossy(), true, false, false).is_ok());
        assert!(resolve_jailed_file(&h, &mus_primary.to_string_lossy(), false, true, false).is_ok());

        // Negative: escape outside media roots & deletion of chat files MUST fail
        assert!(resolve_jailed_file(&h, &secret.to_string_lossy(), true, true, true).is_err());
        assert!(delete_jailed_file(&h, &secret.to_string_lossy()).is_err());
        assert!(delete_jailed_file(&h, &chat_aud.to_string_lossy()).is_err());
        assert!(chat_aud.is_file());

        // Positive: deleting a primary music file works
        delete_jailed_file(&h, &mus_primary.to_string_lossy()).unwrap();
        assert!(!mus_primary.exists());

        let _ = fs::remove_dir_all(&h);
    }
}
