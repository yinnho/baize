//! Per-chat isolated media storage (`Image/`, `Video/`, `File/`), explicit save-as export
//! to `/home/photos/` & `/home/files/`, file category classification, and base64 helpers.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::UNIX_EPOCH;

use super::{
    chat_dir, files_dir, now_unix_secs, photos_dir, year_month_cst, ChatMediaItem, MSG_SEQ,
};

// Per-Chat Media Storage (`Image/YYYY-MM/` & `File/YYYY-MM/`) + Explicit Save-As
// ---------------------------------------------------------------------------

/// Sniff image format extension from leading magic bytes.
pub fn detect_image_ext(bytes: &[u8]) -> &'static str {
    if bytes.len() >= 8 && bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        "png"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "webp"
    } else if bytes.len() >= 6 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        "gif"
    } else {
        "jpg"
    }
}

/// Sanitize an untrusted inbound filename into a single safe path component.
pub fn sanitize_filename(raw: &str) -> Option<String> {
    let base = raw.rsplit(['/', '\\']).next()?.trim();
    let cleaned: String = base
        .chars()
        .filter(|&c| !c.is_control() && c != '\0' && c != '/' && c != '\\')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Pick a non-colliding path inside `dir` (e.g. `report.pdf` -> `report_2.pdf`).
fn unique_dest_path(dir: &Path, filename: &str) -> (PathBuf, String) {
    let first = dir.join(filename);
    if !first.exists() {
        return (first, filename.to_string());
    }
    let (stem, ext) = match filename.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !e.is_empty() && e.len() <= 10 => (s, Some(e)),
        _ => (filename, None),
    };
    for n in 2..=9999u32 {
        let cand_name = match ext {
            Some(e) => format!("{stem}_{n}.{e}"),
            None => format!("{stem}_{n}"),
        };
        let cand_path = dir.join(&cand_name);
        if !cand_path.exists() {
            return (cand_path, cand_name);
        }
    }
    let ts = now_unix_secs();
    let fallback = format!("{stem}_{ts}");
    (dir.join(&fallback), fallback)
}

/// Sniff video container extension from leading magic bytes.
pub fn detect_video_ext(bytes: &[u8]) -> &'static str {
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        if &bytes[8..10] == b"qt" {
            return "mov";
        }
        return "mp4";
    }
    if bytes.len() >= 4 && bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return "webm";
    }
    "mp4"
}

/// Save a chat image into `/home/jianmu/chats/<slug>/Image/<YYYY-MM>/<tag>_<ts>_<seq>.<ext>`.
/// Does NOT write to `/home/photos/` — user explicitly taps "保存到相册" to export.
pub fn save_chat_image(
    home: &Path,
    thread_id: &str,
    source_tag: &str,
    bytes: &[u8],
) -> Result<(PathBuf, String), String> {
    if bytes.is_empty() {
        return Err("empty image data".into());
    }
    let ts = now_unix_secs();
    let month = year_month_cst(ts);
    let dir = chat_dir(home, thread_id).join("Image").join(month);
    fs::create_dir_all(&dir).map_err(|e| format!("create chat Image dir: {e}"))?;
    let ext = detect_image_ext(bytes);
    let seq = MSG_SEQ.fetch_add(1, Ordering::Relaxed);
    let tag: String = source_tag
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(16)
        .collect();
    let tag = if tag.is_empty() { "img" } else { tag.as_str() };
    let filename = format!("{tag}_{ts}_{seq}.{ext}");
    let path = dir.join(&filename);
    let tmp = dir.join(format!(".{filename}.tmp"));
    fs::write(&tmp, bytes).map_err(|e| format!("write chat image tmp: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("rename chat image: {e}"))?;
    Ok((path, filename))
}

/// Save a chat video into `/home/jianmu/chats/<slug>/Video/<YYYY-MM>/<tag>_<ts>_<seq>.<ext>`.
/// Does NOT write to `/home/photos/` — user explicitly taps "保存到相册" to export.
pub fn save_chat_video(
    home: &Path,
    thread_id: &str,
    source_tag: &str,
    bytes: &[u8],
) -> Result<(PathBuf, String), String> {
    if bytes.is_empty() {
        return Err("empty video data".into());
    }
    let ts = now_unix_secs();
    let month = year_month_cst(ts);
    let dir = chat_dir(home, thread_id).join("Video").join(month);
    fs::create_dir_all(&dir).map_err(|e| format!("create chat Video dir: {e}"))?;
    let ext = detect_video_ext(bytes);
    let seq = MSG_SEQ.fetch_add(1, Ordering::Relaxed);
    let tag: String = source_tag
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(16)
        .collect();
    let tag = if tag.is_empty() { "vid" } else { tag.as_str() };
    let filename = format!("{tag}_{ts}_{seq}.{ext}");
    let path = dir.join(&filename);
    let tmp = dir.join(format!(".{filename}.tmp"));
    fs::write(&tmp, bytes).map_err(|e| format!("write chat video tmp: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("rename chat video: {e}"))?;
    Ok((path, filename))
}

/// Save a chat file into `/home/jianmu/chats/<slug>/File/<YYYY-MM>/<sanitized_name>`.
/// Preserves history via `_2` suffix on collision; does NOT write to `/home/files/`.
pub fn save_chat_file(
    home: &Path,
    thread_id: &str,
    raw_filename: &str,
    bytes: &[u8],
) -> Result<(PathBuf, String), String> {
    let base_name = sanitize_filename(raw_filename)
        .ok_or_else(|| format!("invalid filename: {raw_filename:?}"))?;
    let ts = now_unix_secs();
    let month = year_month_cst(ts);
    let dir = chat_dir(home, thread_id).join("File").join(month);
    fs::create_dir_all(&dir).map_err(|e| format!("create chat File dir: {e}"))?;
    let (path, final_name) = unique_dest_path(&dir, &base_name);
    let tmp = dir.join(format!(".{final_name}.tmp"));
    fs::write(&tmp, bytes).map_err(|e| format!("write chat file tmp: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("rename chat file: {e}"))?;
    Ok((path, final_name))
}

/// Save a camera photo directly into system `/home/photos/<source>_<ts>_<seq>.<ext>`.
pub fn save_system_photo(
    home: &Path,
    source_tag: &str,
    bytes: &[u8],
) -> Result<(PathBuf, String), String> {
    if bytes.is_empty() {
        return Err("empty image data".into());
    }
    let dir = photos_dir(home);
    fs::create_dir_all(&dir).map_err(|e| format!("create photos dir: {e}"))?;
    let ext = detect_image_ext(bytes);
    let ts = now_unix_secs();
    let seq = MSG_SEQ.fetch_add(1, Ordering::Relaxed);
    let tag: String = source_tag
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(16)
        .collect();
    let tag = if tag.is_empty() { "img" } else { tag.as_str() };
    let filename = format!("{tag}_{ts}_{seq}.{ext}");
    let path = dir.join(&filename);
    let tmp = dir.join(format!(".{filename}.tmp"));
    fs::write(&tmp, bytes).map_err(|e| format!("write photo tmp: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("rename photo: {e}"))?;
    Ok((path, filename))
}

/// Explicitly export ("保存到相册") a verified source image or video into `/home/photos/`.
/// Streams via `fs::copy` + atomic rename so multi-MB videos use minimal RAM.
pub fn copy_to_system_photos(home: &Path, src: &Path) -> Result<(PathBuf, String), String> {
    let md = fs::metadata(src).map_err(|e| format!("读取媒体失败: {e}"))?;
    if !md.is_file() || md.len() == 0 {
        return Err("媒体文件为空".into());
    }
    let dir = photos_dir(home);
    fs::create_dir_all(&dir).map_err(|e| format!("创建相册目录失败: {e}"))?;
    let raw_name = src
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(sanitize_filename)
        .unwrap_or_else(|| {
            let mut hdr = [0u8; 16];
            let n = fs::File::open(src)
                .and_then(|mut f| std::io::Read::read(&mut f, &mut hdr))
                .unwrap_or(0);
            let ext = if n >= 8 && &hdr[4..8] == b"ftyp" {
                detect_video_ext(&hdr[..n])
            } else {
                detect_image_ext(&hdr[..n])
            };
            format!("jm_{}.{ext}", now_unix_secs())
        });
    let (dest, final_name) = unique_dest_path(&dir, &raw_name);
    let tmp = dir.join(format!(".{final_name}.tmp"));
    if let Err(e) = fs::copy(src, &tmp) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("写入相册失败: {e}"));
    }
    if let Err(e) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("保存相册失败: {e}"));
    }
    Ok((dest, final_name))
}

/// Explicitly export ("另存到文件") a verified source file into `/home/files/`.
pub fn copy_to_system_files(home: &Path, src: &Path) -> Result<(PathBuf, String), String> {
    let md = fs::metadata(src).map_err(|e| format!("读取原文件失败: {e}"))?;
    if !md.is_file() {
        return Err("原文件无效".into());
    }
    let dir = files_dir(home);
    fs::create_dir_all(&dir).map_err(|e| format!("创建文件目录失败: {e}"))?;
    let raw_name = src
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(sanitize_filename)
        .unwrap_or_else(|| format!("file_{}", now_unix_secs()));
    let (dest, final_name) = unique_dest_path(&dir, &raw_name);
    let tmp = dir.join(format!(".{final_name}.tmp"));
    if let Err(e) = fs::copy(src, &tmp) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("写入文件库失败: {e}"));
    }
    if let Err(e) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("保存文件失败: {e}"));
    }
    Ok((dest, final_name))
}

/// List all images, videos, and files archived inside ONE chat's `Image/`, `Video/`, and `File/`
/// directories, newest-first (powers WeChat-style "聊天图片与文件").
pub fn list_chat_media(home: &Path, thread_id: &str) -> Vec<ChatMediaItem> {
    let base = chat_dir(home, thread_id);
    let mut out = Vec::new();
    for (bucket, kind) in [("Image", "image"), ("Video", "video"), ("File", "file")] {
        let bdir = base.join(bucket);
        let Ok(months) = fs::read_dir(&bdir) else {
            continue;
        };
        for m_ent in months.flatten() {
            let mpath = m_ent.path();
            if mpath.is_file() {
                push_chat_media_file(&mpath, kind, "", &mut out);
            } else if mpath.is_dir() {
                let month = m_ent.file_name().to_string_lossy().to_string();
                if let Ok(files) = fs::read_dir(&mpath) {
                    for f_ent in files.flatten() {
                        let fp = f_ent.path();
                        if fp.is_file() {
                            push_chat_media_file(&fp, kind, &month, &mut out);
                        }
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| b.mtime.cmp(&a.mtime).then_with(|| a.name.cmp(&b.name)));
    out
}

fn push_chat_media_file(p: &Path, kind: &str, month: &str, out: &mut Vec<ChatMediaItem>) {
    let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    if name.starts_with('.') {
        return;
    }
    let md = fs::metadata(p).ok();
    let size = md.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime = md
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    out.push(ChatMediaItem {
        kind: kind.to_string(),
        name: name.to_string(),
        path: p.to_string_lossy().to_string(),
        month: month.to_string(),
        size,
        mtime,
        category: classify_file_category(name).to_string(),
    });
}


/// Classify a file into a clean UI category (`credential`, `image`, `doc`, `code`, `archive`, `other`).
pub fn classify_file_category(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.contains("auth")
        || lower.contains("token")
        || lower.contains("secret")
        || lower.contains("credential")
        || lower.ends_with(".pem")
        || lower.ends_with(".key")
        || lower.ends_with(".crt")
        || lower.ends_with(".cer")
        || lower.ends_with(".p12")
        || lower.ends_with(".env")
        || lower.ends_with(".conf")
        || lower.ends_with(".toml")
    {
        return "credential";
    }
    if lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".png")
        || lower.ends_with(".webp")
        || lower.ends_with(".gif")
    {
        return "image";
    }
    if lower.ends_with(".mp4")
        || lower.ends_with(".m4v")
        || lower.ends_with(".mov")
        || lower.ends_with(".webm")
        || lower.ends_with(".mkv")
    {
        return "video";
    }
    if lower.ends_with(".pdf")
        || lower.ends_with(".md")
        || lower.ends_with(".txt")
        || lower.ends_with(".doc")
        || lower.ends_with(".docx")
        || lower.ends_with(".csv")
        || lower.ends_with(".xlsx")
        || lower.ends_with(".pptx")
    {
        return "doc";
    }
    if lower.ends_with(".json")
        || lower.ends_with(".rs")
        || lower.ends_with(".py")
        || lower.ends_with(".js")
        || lower.ends_with(".ts")
        || lower.ends_with(".html")
        || lower.ends_with(".css")
        || lower.ends_with(".sh")
        || lower.ends_with(".c")
        || lower.ends_with(".h")
        || lower.ends_with(".yaml")
        || lower.ends_with(".yml")
    {
        return "code";
    }
    if lower.ends_with(".zip")
        || lower.ends_with(".tar")
        || lower.ends_with(".gz")
        || lower.ends_with(".tgz")
        || lower.ends_with(".xz")
    {
        return "archive";
    }
    "other"
}

/// Standard RFC 4648 base64 encoder (zero extra dependencies).
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i + 3 <= input.len() {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8) | (input[i + 2] as u32);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push(TABLE[(n & 63) as usize] as char);
        i += 3;
    }
    let rem = input.len() - i;
    if rem == 1 {
        let n = (input[i] as u32) << 16;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rem == 2 {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8);
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push('=');
    }
    out
}

/// Standard + URL-safe RFC 4648 base64 decoder (ignores ASCII whitespace and `=`).
pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut vals = Vec::with_capacity(input.len());
    for b in input.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        };
        vals.push(v);
    }
    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    let mut i = 0;
    while i + 1 < vals.len() {
        let a = vals[i];
        let b = vals[i + 1];
        out.push((a << 2) | (b >> 4));
        if i + 2 < vals.len() {
            let c = vals[i + 2];
            out.push((b << 4) | (c >> 2));
            if i + 3 < vals.len() {
                let d = vals[i + 3];
                out.push((c << 6) | d);
            }
        }
        i += 4;
    }
    Some(out)
}

