//! `agent://` peer registry, QR SVG renderer, and agent identity card URI codec.

use std::fs;
use std::path::Path;

use super::{delete_chat_dir, now_unix_secs, peers_dir, PeerEntry};

// ---------------------------------------------------------------------------
// External `agent://` Peers (`/home/peers/<id>/peer.toml`) & QR Helpers
// ---------------------------------------------------------------------------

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
        if let Ok(raw) = fs::read_to_string(&toml_path)
            && let Ok(mut peer) = toml::from_str::<PeerEntry>(&raw) {
                peer.id = id;
                if peer.uri.starts_with("agent://") || peer.uri.starts_with("agents://") {
                    if peer.kind.trim().is_empty() {
                        peer.kind = "friend".to_string();
                    }
                    out.push(peer);
                }
            }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    out
}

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
    let valid_scheme = (uri.starts_with("agent://") && uri.len() > "agent://".len())
        || (uri.starts_with("agents://") && uri.len() > "agents://".len());
    if !valid_scheme || uri.chars().any(char::is_whitespace) {
        return Err("地址必须是以 agent:// 或 agents:// 开头的合法协议地址".into());
    }
    let mode = match mode.trim() {
        "agent_proxy" => "agent_proxy".to_string(),
        _ => "direct".to_string(),
    };
    let slug = slug_for_agent_uri(uri);
    let peer = PeerEntry {
        id: slug,
        name: name.to_string(),
        uri: uri.to_string(),
        mode,
        note: note.trim().to_string(),
        added_ts: now_unix_secs(),
        kind: "friend".to_string(),
        token: String::new(),
        app_id: String::new(),
        app_manifest_url: String::new(),
        tagline: String::new(),
        category: String::new(),
        events_cursor: String::new(),
    };
    save_peer_entry(home, peer)
}

pub fn slug_for_agent_uri(uri: &str) -> String {
    let bare = uri
        .trim()
        .strip_prefix("agents://")
        .or_else(|| uri.trim().strip_prefix("agent://"))
        .unwrap_or(uri.trim())
        .split('?')
        .next()
        .unwrap_or("");
    let mut slug: String = bare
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
    slug
}

/// Atomically persist or update a `PeerEntry` (personal `friend` or ACP v1.1 `merchant` 商号).
pub fn save_peer_entry(home: &Path, mut peer: PeerEntry) -> Result<PeerEntry, String> {
    if peer.name.trim().is_empty() {
        return Err("名称不能为空".into());
    }
    let uri = peer.uri.trim();
    if !(uri.starts_with("agent://") || uri.starts_with("agents://")) {
        return Err("地址必须以 agent:// 或 agents:// 开头".into());
    }
    if peer.id.trim().is_empty() {
        peer.id = slug_for_agent_uri(uri);
    }
    if peer.kind.trim().is_empty() {
        peer.kind = "friend".to_string();
    }
    if peer.added_ts == 0 {
        peer.added_ts = now_unix_secs();
    }
    let dir = peers_dir(home).join(&peer.id);
    fs::create_dir_all(&dir).map_err(|e| format!("create peer dir: {e}"))?;
    let body = toml::to_string_pretty(&peer).map_err(|e| e.to_string())?;
    let tmp = dir.join("peer.toml.tmp");
    let final_path = dir.join("peer.toml");
    fs::write(&tmp, body).map_err(|e| format!("write peer.toml: {e}"))?;
    fs::rename(&tmp, &final_path).map_err(|e| format!("rename peer.toml: {e}"))?;
    Ok(peer)
}

pub fn update_peer_mode(home: &Path, id: &str, mode: &str) -> Result<PeerEntry, String> {
    let id = id.trim();
    if id.is_empty() || id.contains('/') || id.contains("..") {
        return Err("无效好友 ID".into());
    }
    let dir = peers_dir(home).join(id);
    let toml_p = dir.join("peer.toml");
    let raw = fs::read_to_string(&toml_p).map_err(|_| "未找到该白泽好友".to_string())?;
    let mut entry: PeerEntry = toml::from_str(&raw).map_err(|e| format!("解析好友配置失败：{e}"))?;
    if entry.id.is_empty() {
        entry.id = id.to_string();
    }
    entry.mode = match mode.trim() {
        "direct" => "direct".to_string(),
        _ => "agent_proxy".to_string(),
    };
    let text = toml::to_string_pretty(&entry).map_err(|e| e.to_string())?;
    let tmp = dir.join("peer.toml.tmp");
    fs::write(&tmp, text).map_err(|e| format!("write peer.toml.tmp: {e}"))?;
    fs::rename(&tmp, &toml_p).map_err(|e| format!("rename peer.toml: {e}"))?;
    Ok(entry)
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
    let _ = delete_chat_dir(home, &format!("agent:{id}"));
    Ok(())
}

/// Generate a pure vector SVG QR code with run-length merged `<rect>` modules.
pub fn render_qr_svg(text: &str, px: u32) -> String {
    use qrcodegen::{QrCode, QrCodeEcc};
    use std::fmt::Write as _;
    let Ok(qr) = QrCode::encode_text(text, QrCodeEcc::Medium) else {
        return String::new();
    };
    let size = qr.size();
    let border = 3;
    let total = size + border * 2;
    let mut rects = String::with_capacity((size * size) as usize * 12);
    for y in 0..size {
        let mut x = 0;
        while x < size {
            if qr.get_module(x, y) {
                let start = x;
                while x < size && qr.get_module(x, y) {
                    x += 1;
                }
                let w = x - start;
                let _ = write!(
                    rects,
                    "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"1\" fill=\"#111111\"/>",
                    start + border,
                    y + border,
                    w
                );
            } else {
                x += 1;
            }
        }
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{px}\" height=\"{px}\" viewBox=\"0 0 {total} {total}\" shape-rendering=\"crispEdges\"><rect x=\"0\" y=\"0\" width=\"{total}\" height=\"{total}\" fill=\"#ffffff\"/>{rects}</svg>"
    )
}

fn percent_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

pub fn percent_decode_query(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
                && let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn build_my_agent_card_uri(base_uri: &str, nickname: &str) -> String {
    let base = base_uri.trim().split('?').next().unwrap_or("").trim();
    let nick = nickname.trim();
    if nick.is_empty() {
        base.to_string()
    } else {
        format!("{base}?name={}", percent_encode_query(nick))
    }
}

pub fn parse_agent_peer_qr(raw: &str) -> Option<(String, String, String)> {
    let trimmed = raw.trim();
    if !(trimmed.starts_with("agent://") || trimmed.starts_with("agents://"))
        || trimmed.chars().any(char::is_whitespace)
    {
        return None;
    }
    let (base, query) = match trimmed.split_once('?') {
        Some((b, q)) => (b.trim(), Some(q)),
        None => (trimmed, None),
    };
    let rest = base
        .strip_prefix("agents://")
        .or_else(|| base.strip_prefix("agent://"))?;
    if rest.is_empty() || (!rest.contains('.') && !rest.contains('/')) {
        return None;
    }
    let mut name = String::new();
    let mut mode = "agent_proxy".to_string();
    if let Some(q) = query {
        for pair in q.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                let dec = percent_decode_query(v);
                match k {
                    "name" | "nick" | "title" => name = dec.trim().to_string(),
                    "mode" if dec.trim() == "direct" => mode = "direct".to_string(),
                    "mode" if dec.trim() == "agent_proxy" => mode = "agent_proxy".to_string(),
                    _ => {}
                }
            }
        }
    }
    if name.is_empty() {
        let host = rest.split('/').next().unwrap_or(rest);
        let first = host.split('.').next().unwrap_or(host).trim();
        name = if first.is_empty() {
            "白泽好友".to_string()
        } else {
            format!("{first} 的白泽")
        };
    }
    Some((base.to_string(), name, mode))
}

