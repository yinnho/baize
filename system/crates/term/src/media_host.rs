//! Jailed media & document vault host bridge (`app-photos` and `app-files`) for `aginx-term`.
//!
//! Enforces strict canonical-path confinement inside `/home/photos/`, `/home/files/`, and
//! `/home/jianmu/chats/` (read/preview/export only; deletion is strictly limited to
//! `/home/photos/` and `/home/files/`).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use baize_common::jianmu;
use serde_json::{json, Value};

use crate::media_player::{
    extract_video_thumb, is_audio_filename, is_video_filename, probe_video_duration_secs,
};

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
    }
    if allow_files {
        let f = jianmu::files_dir(home);
        let _ = fs::create_dir_all(&f);
        if let Ok(c) = fs::canonicalize(&f) {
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
    let bytes = fs::read(&target).map_err(|e| format!("读取文件失败：{e}"))?;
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
