//! 建木（Jianmu）— Unified Channel & `agent://` Peer Ledger + Media Archive contracts.
//!
//! Shared by `aginx-channels` (WeChat iLink daemon) and `aginx-term` (Phone Shell + `diting` UI)
//! so inbound/outbound messages, auto-archived `/home/photos/` & `/home/files/` paths, settings,
//! and `/home/peers/<id>/peer.toml` (`agent://` contacts) obey one exact schema with zero drift.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const THREAD_SELF_BAIZE: &str = "self:baize";
pub const TRANSPORT_LOCAL_AGENT: &str = "local_agent";
pub const TRANSPORT_WEIXIN_ILINK: &str = "weixin_ilink";
pub const TRANSPORT_AGENT_URI: &str = "agent_uri";

static MSG_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JianmuMessage {
    pub id: String,
    pub thread_id: String,
    pub transport: String,
    pub peer_uri: String,
    /// `"in"` (received from peer / Baize reply) or `"out"` (sent by user).
    pub direction: String,
    pub sender: String,
    pub ts: u64,
    /// `"text"` | `"image"` | `"file"` | `"voice"`
    pub kind: String,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JianmuSettings {
    /// When `true` (default), inbound WeChat iLink messages are forwarded to the agent for auto-reply.
    /// When `false` ("纯传输助手模式"), messages/images/files are still archived to `/home/photos/`
    /// and `/home/files/` + Jianmu ledger without invoking the LLM.
    #[serde(default = "default_true")]
    pub weixin_auto_reply: bool,
}

fn default_true() -> bool {
    true
}

impl Default for JianmuSettings {
    fn default() -> Self {
        Self {
            weixin_auto_reply: true,
        }
    }
}

/// External `agent://` peer contact stored at `/home/peers/<id>/peer.toml` (`DESIGN.md`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeerEntry {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub uri: String,
    /// `"direct"` (human-to-human) or `"agent_proxy"` (baize-to-baize).
    #[serde(default = "default_peer_mode")]
    pub mode: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub added_ts: u64,
}

fn default_peer_mode() -> String {
    "direct".to_string()
}

pub fn jianmu_dir(home: &Path) -> PathBuf {
    home.join("channels").join("jianmu")
}

pub fn messages_path(home: &Path) -> PathBuf {
    jianmu_dir(home).join("messages.jsonl")
}

pub fn settings_path(home: &Path) -> PathBuf {
    jianmu_dir(home).join("settings.json")
}

pub fn peers_dir(home: &Path) -> PathBuf {
    home.join("peers")
}

pub fn photos_dir(home: &Path) -> PathBuf {
    home.join("photos")
}

pub fn files_dir(home: &Path) -> PathBuf {
    home.join("files")
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn new_msg_id() -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = MSG_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("jm_{ms}_{seq}")
}

/// Append one `JianmuMessage` atomically as a single NDJSON line.
pub fn append_message(home: &Path, msg: &JianmuMessage) -> Result<(), String> {
    let dir = jianmu_dir(home);
    fs::create_dir_all(&dir).map_err(|e| format!("create jianmu dir: {e}"))?;
    let path = messages_path(home);
    let mut line = serde_json::to_string(msg).map_err(|e| format!("serialize msg: {e}"))?;
    line.push('\n');
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("open {}: {e}", path.display()))?;
    f.write_all(line.as_bytes())
        .map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(())
}

/// Read up to `limit` most recent messages (in chronological order), optionally filtered by `thread_id`.
pub fn read_messages(home: &Path, thread_id: Option<&str>, limit: usize) -> Vec<JianmuMessage> {
    let path = messages_path(home);
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut out: Vec<JianmuMessage> = raw
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            let m: JianmuMessage = serde_json::from_str(trimmed).ok()?;
            if let Some(tid) = thread_id {
                if m.thread_id != tid {
                    return None;
                }
            }
            Some(m)
        })
        .collect();
    if limit > 0 && out.len() > limit {
        let drop_n = out.len() - limit;
        out.drain(0..drop_n);
    }
    out
}

pub fn read_settings(home: &Path) -> JianmuSettings {
    let path = settings_path(home);
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<JianmuSettings>(&s).ok())
        .unwrap_or_default()
}

pub fn write_settings(home: &Path, settings: &JianmuSettings) -> Result<(), String> {
    let dir = jianmu_dir(home);
    fs::create_dir_all(&dir).map_err(|e| format!("create jianmu dir: {e}"))?;
    let path = settings_path(home);
    let tmp = dir.join("settings.json.tmp");
    let body = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(&tmp, body).map_err(|e| format!("write settings tmp: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("rename settings: {e}"))?;
    Ok(())
}

/// List all valid `/home/peers/<id>/peer.toml` contacts sorted by name.
pub fn list_peers(home: &Path) -> Vec<PeerEntry> {
    let root = peers_dir(home);
    let Ok(rd) = fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let id = entry.file_name().to_string_lossy().to_string();
        if id.starts_with('.') {
            continue;
        }
        let toml_path = p.join("peer.toml");
        if let Ok(raw) = fs::read_to_string(&toml_path) {
            if let Ok(mut peer) = toml::from_str::<PeerEntry>(&raw) {
                peer.id = id;
                if peer.uri.starts_with("agent://") {
                    out.push(peer);
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    out
}

/// Validate and persist a new `agent://` peer contact at `/home/peers/<id>/peer.toml`.
pub fn add_peer(
    home: &Path,
    name: &str,
    uri: &str,
    mode: &str,
    note: &str,
) -> Result<PeerEntry, String> {
    let name = name.trim();
    let uri = uri.trim();
    if name.is_empty() {
        return Err("联系人名称不能为空".into());
    }
    if !uri.starts_with("agent://") || uri.len() <= "agent://".len() || uri.chars().any(char::is_whitespace) {
        return Err("地址必须是以 agent:// 开头的合法协议地址".into());
    }
    let mode = match mode.trim() {
        "agent_proxy" => "agent_proxy".to_string(),
        _ => "direct".to_string(),
    };
    let mut slug: String = uri
        .trim_start_matches("agent://")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    while slug.contains("--") {
        slug = slug.replace("--", "-");
    }
    slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        slug = format!("peer-{}", now_unix_secs());
    }
    if slug.len() > 40 {
        slug.truncate(40);
        slug = slug.trim_end_matches('-').to_string();
    }

    let dir = peers_dir(home).join(&slug);
    fs::create_dir_all(&dir).map_err(|e| format!("create peer dir: {e}"))?;
    let peer = PeerEntry {
        id: slug.clone(),
        name: name.to_string(),
        uri: uri.to_string(),
        mode,
        note: note.trim().to_string(),
        added_ts: now_unix_secs(),
    };
    let body = toml::to_string_pretty(&peer).map_err(|e| e.to_string())?;
    let tmp = dir.join("peer.toml.tmp");
    let final_path = dir.join("peer.toml");
    fs::write(&tmp, body).map_err(|e| format!("write peer.toml: {e}"))?;
    fs::rename(&tmp, &final_path).map_err(|e| format!("rename peer.toml: {e}"))?;
    Ok(peer)
}

pub fn delete_peer(home: &Path, id: &str) -> Result<(), String> {
    let id = id.trim();
    if id.is_empty() || id == "." || id == ".." || id.contains('/') || id.contains('\\') {
        return Err("非法联系人 ID".into());
    }
    let dir = peers_dir(home).join(id);
    if dir.is_dir() {
        fs::remove_dir_all(&dir).map_err(|e| format!("删除联系人失败: {e}"))?;
    }
    Ok(())
}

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

/// Save an inbound image automatically into `/home/photos/<source>_<ts>_<seq>.<ext>`.
pub fn save_inbound_image(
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

/// Save an inbound file automatically into `/home/files/<sanitized_name>`.
pub fn save_inbound_file(
    home: &Path,
    raw_filename: &str,
    bytes: &[u8],
) -> Result<(PathBuf, String), String> {
    let filename = sanitize_filename(raw_filename)
        .ok_or_else(|| format!("invalid filename: {raw_filename:?}"))?;
    let dir = files_dir(home);
    fs::create_dir_all(&dir).map_err(|e| format!("create files dir: {e}"))?;
    let path = dir.join(&filename);
    let tmp = dir.join(format!(".{filename}.tmp"));
    fs::write(&tmp, bytes).map_err(|e| format!("write file tmp: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("rename file: {e}"))?;
    Ok((path, filename))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "baize-jianmu-test-{}-{}-{}",
            tag,
            std::process::id(),
            MSG_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn ledger_append_filter_and_settings_roundtrip() {
        let h = tmp_home("ledger");
        assert!(read_settings(&h).weixin_auto_reply);
        write_settings(&h, &JianmuSettings { weixin_auto_reply: false }).unwrap();
        assert!(!read_settings(&h).weixin_auto_reply);

        let m1 = JianmuMessage {
            id: new_msg_id(),
            thread_id: THREAD_SELF_BAIZE.into(),
            transport: TRANSPORT_LOCAL_AGENT.into(),
            peer_uri: "local://baize".into(),
            direction: "out".into(),
            sender: "我".into(),
            ts: 1000,
            kind: "text".into(),
            text: "你好白泽".into(),
            saved_path: None,
            filename: None,
            size: None,
        };
        let m2 = JianmuMessage {
            id: new_msg_id(),
            thread_id: "weixin:u1".into(),
            transport: TRANSPORT_WEIXIN_ILINK.into(),
            peer_uri: "weixin://u1".into(),
            direction: "in".into(),
            sender: "我 (微信)".into(),
            ts: 1001,
            kind: "file".into(),
            text: String::new(),
            saved_path: Some("/home/files/auth.json".into()),
            filename: Some("auth.json".into()),
            size: Some(1806),
        };
        append_message(&h, &m1).unwrap();
        append_message(&h, &m2).unwrap();

        assert_eq!(read_messages(&h, None, 10).len(), 2);
        let wx = read_messages(&h, Some("weixin:u1"), 10);
        assert_eq!(wx.len(), 1);
        assert_eq!(wx[0].filename.as_deref(), Some("auth.json"));
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn peers_crud_validates_agent_uri() {
        let h = tmp_home("peers");
        assert!(add_peer(&h, "Alice", "https://example.com", "direct", "").is_err());
        assert!(add_peer(&h, "", "agent://alice.relay.aginx.net/system", "direct", "").is_err());
        let p = add_peer(
            &h,
            "Alice 的白泽",
            "agent://alice.relay.aginx.net/system",
            "agent_proxy",
            "测试好友",
        )
        .unwrap();
        let list = list_peers(&h);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].uri, "agent://alice.relay.aginx.net/system");
        assert_eq!(list[0].mode, "agent_proxy");
        delete_peer(&h, &p.id).unwrap();
        assert!(list_peers(&h).is_empty());
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn inbound_media_saves_and_sanitizes_paths() {
        let h = tmp_home("media");
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];
        let (p, name) = save_inbound_image(&h, "wx", &png).unwrap();
        assert!(p.is_file());
        assert!(name.ends_with(".png"));
        assert!(p.starts_with(photos_dir(&h)));

        let (fp, fname) = save_inbound_file(&h, "../../etc/auth.json", b"{}").unwrap();
        assert_eq!(fname, "auth.json");
        assert_eq!(fp, files_dir(&h).join("auth.json"));
        assert!(save_inbound_file(&h, "..", b"x").is_err());
        assert_eq!(classify_file_category("auth.json"), "credential");
        assert_eq!(classify_file_category("contract.pdf"), "doc");
        assert_eq!(base64_encode(b"baize"), "YmFpemU=");
        let _ = fs::remove_dir_all(&h);
    }
}
