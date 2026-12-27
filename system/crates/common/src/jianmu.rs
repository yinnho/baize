//! 建木（Jianmu）— Independent Communication Data Root (`/home/jianmu/`).
//!
//! Strictly separated from `/home/channels/` (protocol transport legs), `/home/photos/`
//! (system camera + user-saved photos), and `/home/files/` (user-saved files):
//!
//! ```text
//! /home/jianmu/
//! ├── profile.json                     # global Jianmu preferences (my_nickname, notify_sound)
//! ├── .seq                             # O(1) monotonic mtime/payload bump marker for UI watchers
//! └── chats/
//!     └── <chat_slug>/                 # one isolated directory per chat partner
//!         ├── chat.json                # remark alias, mode, pinned, last_read_ts, transport metadata
//!         ├── messages.jsonl           # per-chat NDJSON message log
//!         ├── Image/YYYY-MM/           # per-chat received/sent images (NOT auto-dumped to /home/photos)
//!         ├── Video/YYYY-MM/           # per-chat received/sent videos (NOT auto-dumped to /home/photos)
//!         ├── File/YYYY-MM/            # per-chat received/sent files  (NOT auto-dumped to /home/files)
//!         └── Voice/YYYY-MM/           # reserved for voice messages
//! ```
//!
//! Only an explicit user action ("保存到相册" / "另存到文件") copies a chat asset into
//! `/home/photos/` or `/home/files/`.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const THREAD_SELF_BAIZE: &str = "self:baize";
pub const TRANSPORT_LOCAL_AGENT: &str = "local_agent";
pub const TRANSPORT_WEIXIN_ILINK: &str = "weixin_ilink";
pub const TRANSPORT_WECOM: &str = "wecom";
pub const TRANSPORT_FEISHU: &str = "feishu";
pub const TRANSPORT_DINGTALK: &str = "dingtalk";
pub const TRANSPORT_AGENT_URI: &str = "agent_uri";

pub fn transport_for_channel(channel_id: &str) -> String {
    match channel_id.trim().to_ascii_lowercase().as_str() {
        "weixin" => TRANSPORT_WEIXIN_ILINK.to_string(),
        "agent" => TRANSPORT_AGENT_URI.to_string(),
        other => other.to_string(),
    }
}

pub const WX_MODE_ASSISTANT: &str = "assistant";
pub const WX_MODE_DIRECT: &str = "direct";
pub const WX_MODE_PROXY: &str = "proxy";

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
    /// `"text"` | `"image"` | `"video"` | `"file"` | `"voice"`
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

/// Global Jianmu app preferences stored at `/home/jianmu/profile.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JianmuProfile {
    /// Customizable nickname embedded in this device's own `agent://` QR card.
    #[serde(default)]
    pub my_nickname: String,
    /// Play a gentle chime when a new inbound friend/channel message arrives.
    #[serde(default = "default_true")]
    pub notify_sound: bool,
    /// Default fallback for primary WeChat account when its `chat.json` has no explicit mode.
    #[serde(default = "default_true")]
    pub default_primary_auto_reply: bool,
}

fn default_true() -> bool {
    true
}

impl Default for JianmuProfile {
    fn default() -> Self {
        Self {
            my_nickname: String::new(),
            notify_sound: true,
            default_primary_auto_reply: true,
        }
    }
}

/// Per-chat metadata stored at `/home/jianmu/chats/<chat_slug>/chat.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ChatMeta {
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub transport: String,
    #[serde(default)]
    pub peer_uri: String,
    #[serde(default)]
    pub uid: String,
    /// User-defined remark / alias (e.g. "我的微信", "老王").
    #[serde(default)]
    pub alias: String,
    /// For WeChat contacts: `"assistant"` | `"direct"` | `"proxy"`.
    /// Empty string means unset (falls back to primary=`assistant`, others=`direct`).
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub last_read_ts: u64,
    #[serde(default)]
    pub created_at: u64,
}

/// Canonical descriptor of a communication channel supported by the OS.
/// Every supported channel automatically produces its own entry in Jianmu's
/// "Me -> Channels" list AND its own scannable join QR code tab (N channels => N codes).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChannelDescriptor {
    pub id: String,
    pub name: String,
    pub short_name: String,
    pub badge: String,
    pub color: String,
    /// `"qr_login"` (dynamic login QR via `aginx-channels login <id>`) or
    /// `"static_qr"` (permanent identity/invite URI QR like `agent://` or Telegram bot link).
    pub join_kind: String,
    pub multi_peer: bool,
    pub hint: String,
}

/// Built-in metadata for known channel protocols (plus graceful defaults for any custom leg).
pub fn channel_descriptor_for(id: &str) -> ChannelDescriptor {
    let clean = id.trim().to_ascii_lowercase();
    match clean.as_str() {
        "weixin" => ChannelDescriptor {
            id: "weixin".into(),
            name: "微信 (iLink)".into(),
            short_name: "微信 iLink".into(),
            badge: "iLink".into(),
            color: "#07C160".into(),
            join_kind: "qr_login".into(),
            multi_peer: true,
            hint: "对方用微信扫一扫即可接入你的建木；支持多人分别扫码加入，默认由白泽代聊，可随时切本人直聊".into(),
        },
        "wecom" => ChannelDescriptor {
            id: "wecom".into(),
            name: "企业微信".into(),
            short_name: "企业微信".into(),
            badge: "WeCom".into(),
            color: "#2B7BF6".into(),
            join_kind: "qr_login".into(),
            multi_peer: true,
            hint: "用企业微信扫一扫一键创建智能机器人并接入你的建木，默认白泽代聊，随时可切本人直聊".into(),
        },
        "agent" => ChannelDescriptor {
            id: "agent".into(),
            name: "白泽互联 (agent://)".into(),
            short_name: "白泽号".into(),
            badge: "agent://".into(),
            color: "#2782D7".into(),
            join_kind: "static_qr".into(),
            multi_peer: true,
            hint: "用另一台白泽手机扫一扫即可互加好友；支持多节点互联，默认白泽代聊，可随时切端到端直聊".into(),
        },
        "dingtalk" => ChannelDescriptor {
            id: "dingtalk".into(),
            name: "钉钉".into(),
            short_name: "钉钉".into(),
            badge: "DingTalk".into(),
            color: "#0089FF".into(),
            join_kind: "qr_login".into(),
            multi_peer: true,
            hint: "用钉钉扫码即可将同事或客户接入你的建木，默认白泽代聊，随时可切本人直聊".into(),
        },
        "telegram" => ChannelDescriptor {
            id: "telegram".into(),
            name: "Telegram".into(),
            short_name: "Telegram".into(),
            badge: "TG".into(),
            color: "#229ED9".into(),
            join_kind: "static_qr".into(),
            multi_peer: true,
            hint: "用 Telegram 扫码直连你的建木，支持多位好友接入，默认白泽代聊，随时可切本人直聊".into(),
        },
        "feishu" => ChannelDescriptor {
            id: "feishu".into(),
            name: "飞书".into(),
            short_name: "飞书".into(),
            badge: "Feishu".into(),
            color: "#3370FF".into(),
            join_kind: "qr_login".into(),
            multi_peer: true,
            hint: "用飞书扫码接入你的建木，默认白泽代聊，随时可切本人直聊".into(),
        },
        other => ChannelDescriptor {
            id: other.to_string(),
            name: other.to_string(),
            short_name: other.to_string(),
            badge: other.to_string(),
            color: "#576B95".into(),
            join_kind: "qr_login".into(),
            multi_peer: true,
            hint: "扫码通过该渠道接入你的建木，默认白泽代聊，随时可切换为本人直聊".into(),
        },
    }
}

/// External `agent://` peer contact stored at `/home/peers/<id>/peer.toml` (`DESIGN.md`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeerEntry {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub uri: String,
    /// `"agent_proxy"` (default: baize-to-baize / 白泽代聊) or `"direct"` (human-to-human).
    #[serde(default = "default_peer_mode")]
    pub mode: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub added_ts: u64,
}

fn default_peer_mode() -> String {
    "agent_proxy".to_string()
}

/// Metadata for a media item inside a chat's `Image/`, `Video/`, or `File/` bucket.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatMediaItem {
    pub kind: String, // "image" | "video" | "file"
    pub name: String,
    pub path: String,
    pub month: String,
    pub size: u64,
    pub mtime: u64,
    pub category: String,
}

// ---------------------------------------------------------------------------
// Canonical Paths under `/home/jianmu/`
// ---------------------------------------------------------------------------

pub fn jianmu_root(home: &Path) -> PathBuf {
    home.join("jianmu")
}

pub fn profile_path(home: &Path) -> PathBuf {
    jianmu_root(home).join("profile.json")
}

/// Single O(1) bump file touched whenever any chat receives or sends a message.
pub fn seq_path(home: &Path) -> PathBuf {
    jianmu_root(home).join(".seq")
}

pub fn chats_root(home: &Path) -> PathBuf {
    jianmu_root(home).join("chats")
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

/// Deterministic, POSIX-safe directory slug for any `thread_id`.
/// - `self:baize` -> `self-baize`
/// - `weixin:<uid>` -> `wx-<safe_uid>`
/// - `agent:<peer_id>` -> `agent-<safe_peer_id>`
pub fn chat_slug(thread_id: &str) -> String {
    let t = thread_id.trim();
    if t == THREAD_SELF_BAIZE {
        return "self-baize".to_string();
    }
    let (prefix, rest) = if let Some(u) = t.strip_prefix("weixin:") {
        ("wx-", u)
    } else if let Some(u) = t.strip_prefix("wecom:") {
        ("wecom-", u)
    } else if let Some(u) = t.strip_prefix("feishu:") {
        ("feishu-", u)
    } else if let Some(u) = t.strip_prefix("dingtalk:") {
        ("dingtalk-", u)
    } else if let Some(p) = t.strip_prefix("agent:") {
        ("agent-", p)
    } else {
        ("chat-", t)
    };
    let mut safe: String = rest
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    safe = safe.trim_matches(|c| c == '.' || c == '_').to_string();
    if safe.is_empty() {
        safe = "default".to_string();
    }
    if safe.len() > 72 {
        safe.truncate(72);
    }
    format!("{prefix}{safe}")
}

pub fn chat_dir(home: &Path, thread_id: &str) -> PathBuf {
    chats_root(home).join(chat_slug(thread_id))
}

pub fn chat_meta_path(home: &Path, thread_id: &str) -> PathBuf {
    chat_dir(home, thread_id).join("chat.json")
}

pub fn chat_messages_path(home: &Path, thread_id: &str) -> PathBuf {
    chat_dir(home, thread_id).join("messages.jsonl")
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

/// Convert Unix seconds to `"YYYY-MM"` in CST (UTC+8) without external date crates
/// (Howard Hinnant's civil-from-days algorithm).
pub fn year_month_cst(unix_secs: u64) -> String {
    let local = unix_secs.saturating_add(8 * 3600);
    let z = (local / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}")
}

pub fn normalize_wx_mode(mode: &str) -> &'static str {
    match mode.trim() {
        WX_MODE_ASSISTANT => WX_MODE_ASSISTANT,
        WX_MODE_PROXY => WX_MODE_PROXY,
        _ => WX_MODE_DIRECT,
    }
}

// ---------------------------------------------------------------------------
// Profile & Per-Chat Metadata
// ---------------------------------------------------------------------------

pub fn read_profile(home: &Path) -> JianmuProfile {
    fs::read_to_string(profile_path(home))
        .ok()
        .and_then(|s| serde_json::from_str::<JianmuProfile>(&s).ok())
        .unwrap_or_default()
}

pub fn write_profile(home: &Path, profile: &JianmuProfile) -> Result<(), String> {
    let dir = jianmu_root(home);
    fs::create_dir_all(&dir).map_err(|e| format!("create jianmu root: {e}"))?;
    let p = profile_path(home);
    let tmp = dir.join("profile.json.tmp");
    let body = serde_json::to_string_pretty(profile).map_err(|e| e.to_string())?;
    fs::write(&tmp, body).map_err(|e| format!("write profile tmp: {e}"))?;
    fs::rename(&tmp, &p).map_err(|e| format!("rename profile: {e}"))?;
    Ok(())
}

pub fn read_chat_meta(home: &Path, thread_id: &str) -> ChatMeta {
    fs::read_to_string(chat_meta_path(home, thread_id))
        .ok()
        .and_then(|s| serde_json::from_str::<ChatMeta>(&s).ok())
        .unwrap_or_else(|| ChatMeta {
            thread_id: thread_id.to_string(),
            ..ChatMeta::default()
        })
}

pub fn write_chat_meta(home: &Path, thread_id: &str, meta: &ChatMeta) -> Result<(), String> {
    let dir = chat_dir(home, thread_id);
    fs::create_dir_all(&dir).map_err(|e| format!("create chat dir: {e}"))?;
    let p = chat_meta_path(home, thread_id);
    let tmp = dir.join("chat.json.tmp");
    let body = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
    fs::write(&tmp, body).map_err(|e| format!("write chat.json tmp: {e}"))?;
    fs::rename(&tmp, &p).map_err(|e| format!("rename chat.json: {e}"))?;
    Ok(())
}

/// Resolve active reply mode (`assistant` | `proxy` | `direct`) for any channel contact.
///
/// Safety & default policy:
/// - Any explicit per-contact mode saved in `chat.json` is ALWAYS respected (owner can toggle freely).
/// - When unset and global `default_primary_auto_reply` is enabled (the default):
///   - Primary WeChat account (`channel_id == "weixin" && is_primary_account`) defaults to `assistant`.
///   - Any other scanned friend or external channel peer defaults to `proxy` (白泽代聊 — privacy-isolated).
/// - When global default auto-reply is turned off, unset contacts fall back to `direct` (本人直聊).
pub fn effective_channel_mode(
    home: &Path,
    profile: &JianmuProfile,
    channel_id: &str,
    uid: &str,
    is_primary_account: bool,
) -> &'static str {
    let tid = format!("{}:{uid}", channel_id.trim().to_ascii_lowercase());
    let meta = read_chat_meta(home, &tid);
    if !meta.mode.trim().is_empty() {
        return normalize_wx_mode(&meta.mode);
    }
    if !profile.default_primary_auto_reply {
        return WX_MODE_DIRECT;
    }
    if channel_id.eq_ignore_ascii_case("weixin") && is_primary_account {
        WX_MODE_ASSISTANT
    } else {
        WX_MODE_PROXY
    }
}

/// Resolve active reply mode (`assistant` | `proxy` | `direct`) for a WeChat `uid`.
pub fn effective_weixin_mode(
    home: &Path,
    profile: &JianmuProfile,
    uid: &str,
    is_primary_account: bool,
) -> &'static str {
    effective_channel_mode(home, profile, "weixin", uid, is_primary_account)
}

/// Resolve display remark for a non-WeChat external channel contact (`wecom`/`feishu`/`dingtalk`).
pub fn effective_channel_alias(
    home: &Path,
    channel_id: &str,
    uid: &str,
    fallback_name: &str,
) -> String {
    let tid = format!("{}:{uid}", channel_id.trim().to_ascii_lowercase());
    let meta = read_chat_meta(home, &tid);
    let a = meta.alias.trim();
    if !a.is_empty() {
        return a.to_string();
    }
    let fb = fallback_name.trim();
    if !fb.is_empty() {
        return fb.to_string();
    }
    uid.to_string()
}

/// Ensure `/home/jianmu/chats/<slug>/chat.json` has transport, `peer_uri`, and `uid` seeded
/// on inbound messages from `wecom` / `feishu` / `dingtalk` without overwriting user edits.
pub fn ensure_channel_chat_meta(
    home: &Path,
    channel_id: &str,
    bot_id: &str,
    uid: &str,
    sender_name: &str,
) -> Result<ChatMeta, String> {
    let cid = channel_id.trim().to_ascii_lowercase();
    let uid = uid.trim();
    if cid.is_empty() || uid.is_empty() {
        return Err("无效渠道联系人".into());
    }
    let tid = format!("{cid}:{uid}");
    let mut meta = read_chat_meta(home, &tid);
    let mut dirty = false;
    if meta.thread_id != tid {
        meta.thread_id = tid.clone();
        dirty = true;
    }
    let tr = transport_for_channel(&cid);
    if meta.transport != tr {
        meta.transport = tr;
        dirty = true;
    }
    let uri = if bot_id.trim().is_empty() {
        format!("{cid}://{uid}")
    } else {
        format!("{cid}://{}/{uid}", bot_id.trim())
    };
    if meta.peer_uri != uri {
        meta.peer_uri = uri;
        dirty = true;
    }
    if meta.uid != uid {
        meta.uid = uid.to_string();
        dirty = true;
    }
    if meta.alias.trim().is_empty() && !sender_name.trim().is_empty() {
        meta.alias = sender_name.trim().chars().take(32).collect();
        dirty = true;
    }
    if meta.created_at == 0 {
        meta.created_at = now_unix_secs();
        dirty = true;
    }
    if dirty {
        write_chat_meta(home, &tid, &meta)?;
    }
    Ok(meta)
}

/// Resolve display remark for a WeChat `uid`.
pub fn effective_weixin_alias(home: &Path, uid: &str, index: usize) -> String {
    let tid = format!("weixin:{uid}");
    let meta = read_chat_meta(home, &tid);
    let a = meta.alias.trim();
    if !a.is_empty() {
        return a.to_string();
    }
    if index == 0 {
        "我的微信".to_string()
    } else {
        format!("微信好友 #{}", index + 1)
    }
}

pub fn has_custom_weixin_meta(home: &Path, uid: &str) -> bool {
    let tid = format!("weixin:{uid}");
    let meta = read_chat_meta(home, &tid);
    !meta.alias.trim().is_empty() || !meta.mode.trim().is_empty()
}

pub fn set_channel_contact(
    home: &Path,
    channel_id: &str,
    uid: &str,
    alias: &str,
    mode: &str,
    note: &str,
) -> Result<ChatMeta, String> {
    let cid = channel_id.trim().to_ascii_lowercase();
    let uid = uid.trim();
    if cid.is_empty()
        || !cid
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return Err("无效渠道标识".into());
    }
    if uid.is_empty() || uid.contains('/') || uid.contains('\0') {
        return Err("无效联系人标识".into());
    }
    let tid = format!("{cid}:{uid}");
    let mut meta = read_chat_meta(home, &tid);
    meta.thread_id = tid.clone();
    meta.transport = transport_for_channel(&cid);
    if meta.peer_uri.trim().is_empty() {
        meta.peer_uri = format!("{cid}://{uid}");
    }
    meta.uid = uid.to_string();
    meta.alias = alias.trim().chars().take(32).collect();
    meta.mode = normalize_wx_mode(mode).to_string();
    meta.note = note.trim().chars().take(120).collect();
    if meta.created_at == 0 {
        meta.created_at = now_unix_secs();
    }
    write_chat_meta(home, &tid, &meta)?;
    Ok(meta)
}

pub fn set_weixin_contact(
    home: &Path,
    uid: &str,
    alias: &str,
    mode: &str,
    note: &str,
) -> Result<ChatMeta, String> {
    set_channel_contact(home, "weixin", uid, alias, mode, note)
}

pub fn mark_thread_read(home: &Path, thread_id: &str, ts: u64) -> Result<u64, String> {
    let tid = thread_id.trim();
    if tid.is_empty() {
        return Err("无效会话 ID".into());
    }
    let mut meta = read_chat_meta(home, tid);
    meta.thread_id = tid.to_string();
    if ts > meta.last_read_ts {
        meta.last_read_ts = ts;
        write_chat_meta(home, tid, &meta)?;
    }
    Ok(meta.last_read_ts)
}

// ---------------------------------------------------------------------------
// Per-Chat Message Ledger + O(1) `.seq` Bump
// ---------------------------------------------------------------------------

fn write_seq_bump(home: &Path, msg: &JianmuMessage) {
    bump_seq_event(home, &msg.thread_id, &msg.id, &msg.direction);
}

fn bump_seq_event(home: &Path, thread_id: &str, id: &str, tag: &str) {
    let dir = jianmu_root(home);
    let _ = fs::create_dir_all(&dir);
    let p = seq_path(home);
    let tmp = dir.join(".seq.tmp");
    let line = format!("{}\t{}\t{}\t{}\n", now_unix_secs(), id, thread_id, tag);
    if fs::write(&tmp, line).is_ok() {
        let _ = fs::rename(&tmp, &p);
    }
}

/// Append one `JianmuMessage` atomically to `/home/jianmu/chats/<slug>/messages.jsonl`
/// and bump `/home/jianmu/.seq` so UI watchers wake in O(1).
pub fn append_message(home: &Path, msg: &JianmuMessage) -> Result<(), String> {
    let dir = chat_dir(home, &msg.thread_id);
    fs::create_dir_all(&dir).map_err(|e| format!("create chat dir: {e}"))?;
    let path = chat_messages_path(home, &msg.thread_id);
    let mut line = serde_json::to_string(msg).map_err(|e| format!("serialize msg: {e}"))?;
    line.push('\n');
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("open {}: {e}", path.display()))?;
    f.write_all(line.as_bytes())
        .map_err(|e| format!("write {}: {e}", path.display()))?;
    write_seq_bump(home, msg);
    Ok(())
}

/// Read up to `limit` most recent messages for one chat (chronological order).
pub fn read_chat_messages(home: &Path, thread_id: &str, limit: usize) -> Vec<JianmuMessage> {
    let path = chat_messages_path(home, thread_id);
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
            serde_json::from_str::<JianmuMessage>(trimmed).ok()
        })
        .collect();
    if limit > 0 && out.len() > limit {
        let drop_n = out.len() - limit;
        out.drain(0..drop_n);
    }
    out
}

/// Count unread inbound messages in a single chat (`direction == "in" && ts > meta.last_read_ts`).
pub fn chat_unread_count(home: &Path, thread_id: &str) -> usize {
    let meta = read_chat_meta(home, thread_id);
    read_chat_messages(home, thread_id, 200)
        .into_iter()
        .filter(|m| m.direction == "in" && m.ts > meta.last_read_ts)
        .count()
}

/// Summarize total unread across all chat dirs + newest external inbound message (for OLED wake/chime).
pub fn scan_all_chats_unread_and_latest_external(home: &Path) -> (usize, Option<JianmuMessage>) {
    let root = chats_root(home);
    let Ok(rd) = fs::read_dir(&root) else {
        return (0, None);
    };
    let mut total = 0usize;
    let mut newest_ext: Option<JianmuMessage> = None;
    for entry in rd.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let meta = fs::read_to_string(dir.join("chat.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<ChatMeta>(&s).ok())
            .unwrap_or_default();
        let Ok(raw) = fs::read_to_string(dir.join("messages.jsonl")) else {
            continue;
        };
        let msgs: Vec<JianmuMessage> = raw
            .lines()
            .filter_map(|l| serde_json::from_str::<JianmuMessage>(l.trim()).ok())
            .collect();
        let tail_start = msgs.len().saturating_sub(200);
        for m in &msgs[tail_start..] {
            if m.direction == "in" && m.ts > meta.last_read_ts {
                total += 1;
            }
            if m.direction == "in" && m.thread_id != THREAD_SELF_BAIZE {
                let replace = match &newest_ext {
                    None => true,
                    Some(prev) => m.ts > prev.ts || (m.ts == prev.ts && m.id > prev.id),
                };
                if replace {
                    newest_ext = Some(m.clone());
                }
            }
        }
    }
    (total, newest_ext)
}

/// Clear all messages & per-chat cached `Image/` + `Video/` + `File/` + `Voice/` for ONE chat partner.
/// NEVER touches `/home/photos/` or `/home/files/` (user's explicitly saved assets stay intact!).
pub fn clear_chat_history(home: &Path, thread_id: &str) -> Result<(), String> {
    let dir = chat_dir(home, thread_id);
    if !dir.is_dir() {
        return Ok(());
    }
    let _ = fs::remove_file(dir.join("messages.jsonl"));
    for sub in ["Image", "Video", "File", "Voice"] {
        let p = dir.join(sub);
        if p.is_dir() {
            let _ = fs::remove_dir_all(&p);
        }
    }
    bump_seq_event(home, thread_id, &new_msg_id(), "clear");
    Ok(())
}

/// Completely delete one chat directory (used when unbinding/removing a contact).
pub fn delete_chat_dir(home: &Path, thread_id: &str) -> Result<(), String> {
    let dir = chat_dir(home, thread_id);
    if dir.is_dir() {
        fs::remove_dir_all(&dir).map_err(|e| format!("清理会话目录失败: {e}"))?;
    }
    bump_seq_event(home, thread_id, &new_msg_id(), "delete");
    Ok(())
}

// ---------------------------------------------------------------------------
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

// ---------------------------------------------------------------------------
// One-Shot Migration from Legacy `/home/channels/jianmu/` -> `/home/jianmu/`
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
struct LegacyWeixinContact {
    #[serde(default)]
    alias: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    note: String,
}

#[derive(Debug, Deserialize, Default)]
struct LegacySettings {
    #[serde(default = "default_true")]
    weixin_auto_reply: bool,
    #[serde(default)]
    my_nickname: String,
    #[serde(default = "default_true")]
    notify_sound: bool,
    #[serde(default)]
    contacts: HashMap<String, LegacyWeixinContact>,
    #[serde(default)]
    last_read: HashMap<String, u64>,
}

/// Idempotently migrate legacy `/home/channels/jianmu/{messages.jsonl,settings.json}` into the
/// new `/home/jianmu/` per-chat tree, then remove `/home/channels/jianmu/`.
pub fn migrate_legacy_channels_jianmu(home: &Path) -> usize {
    let legacy_dir = home.join("channels").join("jianmu");
    if !legacy_dir.is_dir() {
        return 0;
    }
    let mut migrated_msgs = 0usize;

    // 1. Migrate legacy settings.json -> profile.json + per-chat chat.json
    if let Ok(raw) = fs::read_to_string(legacy_dir.join("settings.json")) {
        if let Ok(ls) = serde_json::from_str::<LegacySettings>(&raw) {
            if !profile_path(home).exists() {
                let _ = write_profile(
                    home,
                    &JianmuProfile {
                        my_nickname: ls.my_nickname,
                        notify_sound: ls.notify_sound,
                        default_primary_auto_reply: ls.weixin_auto_reply,
                    },
                );
            }
            for (uid, c) in ls.contacts {
                let _ = set_weixin_contact(home, &uid, &c.alias, &c.mode, &c.note);
            }
            for (tid, ts) in ls.last_read {
                let _ = mark_thread_read(home, &tid, ts);
            }
        }
    }

    // 2. Migrate legacy messages.jsonl -> per-chat /home/jianmu/chats/<slug>/messages.jsonl
    //    (and relocate any wx_* photo or file referenced by chat messages into the chat's folder)
    if let Ok(raw) = fs::read_to_string(legacy_dir.join("messages.jsonl")) {
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(mut m) = serde_json::from_str::<JianmuMessage>(trimmed) else {
                continue;
            };
            // Relocate ONLY legacy inbound (`direction == "in"`) chat-originated files/images
            // that were auto-dumped into `/home/{photos,files}` before `/home/jianmu/` existed.
            // Never remove user's own outbound camera shots (`cam_*.jpg`) or personal files.
            if m.direction == "in" {
                if let Some(ref sp) = m.saved_path.clone() {
                    let p = Path::new(sp);
                    if p.is_file()
                        && (p.starts_with(photos_dir(home)) || p.starts_with(files_dir(home)))
                    {
                        if let Ok(bytes) = fs::read(p) {
                            let moved = if m.kind == "image" {
                                save_chat_image(home, &m.thread_id, "wx", &bytes)
                            } else {
                                let fnm = m
                                    .filename
                                    .as_deref()
                                    .or_else(|| p.file_name().and_then(|n| n.to_str()))
                                    .unwrap_or("file");
                                save_chat_file(home, &m.thread_id, fnm, &bytes)
                            };
                            if let Ok((new_p, new_name)) = moved {
                                m.saved_path = Some(new_p.to_string_lossy().to_string());
                                m.filename = Some(new_name);
                                let _ = fs::remove_file(p);
                            }
                        }
                    }
                }
            }
            if append_message(home, &m).is_ok() {
                migrated_msgs += 1;
            }
        }
    }

    let _ = fs::remove_dir_all(&legacy_dir);
    migrated_msgs
}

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
    if !uri.starts_with("agent://")
        || uri.len() <= "agent://".len()
        || uri.chars().any(char::is_whitespace)
    {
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
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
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
    if !trimmed.starts_with("agent://") || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    let (base, query) = match trimmed.split_once('?') {
        Some((b, q)) => (b.trim(), Some(q)),
        None => (trimmed, None),
    };
    let rest = base.strip_prefix("agent://")?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "baize-jianmu-v2-{}-{}-{}",
            tag,
            std::process::id(),
            MSG_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn per_chat_storage_isolates_messages_media_and_explicit_save_as() {
        let h = tmp_home("perchat");
        let prof = read_profile(&h);
        assert!(prof.notify_sound);
        write_profile(
            &h,
            &JianmuProfile {
                my_nickname: "阿明".into(),
                notify_sound: false,
                default_primary_auto_reply: true,
            },
        )
        .unwrap();
        assert_eq!(read_profile(&h).my_nickname, "阿明");

        // Per-chat contacts & modes under /home/jianmu/chats/<slug>/chat.json
        set_weixin_contact(&h, "u1@im.wechat", "我的微信", WX_MODE_ASSISTANT, "").unwrap();
        set_weixin_contact(&h, "u2@im.wechat", "老王", WX_MODE_DIRECT, "朋友").unwrap();
        let p2 = read_profile(&h);
        assert_eq!(effective_weixin_mode(&h, &p2, "u1@im.wechat", true), WX_MODE_ASSISTANT);
        assert_eq!(effective_weixin_mode(&h, &p2, "u2@im.wechat", false), WX_MODE_DIRECT);
        // Unconfigured newly-scanned friend defaults to WX_MODE_PROXY (白泽代聊) when global default is ON
        assert_eq!(effective_weixin_mode(&h, &p2, "u3@im.wechat", false), WX_MODE_PROXY);
        // Turning off global default switches unset friends to WX_MODE_DIRECT while keeping explicit overrides
        let mut p_off = p2.clone();
        p_off.default_primary_auto_reply = false;
        assert_eq!(effective_weixin_mode(&h, &p_off, "u3@im.wechat", false), WX_MODE_DIRECT);
        assert_eq!(effective_weixin_mode(&h, &p_off, "u1@im.wechat", true), WX_MODE_ASSISTANT);
        assert_eq!(effective_weixin_alias(&h, "u2@im.wechat", 1), "老王");

        // Save chat image, video & PDF into老王's isolated chat dir — MUST NOT pollute /home/photos or /home/files!
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];
        let (img_p, _) = save_chat_image(&h, "weixin:u2@im.wechat", "wx", &png).unwrap();
        assert!(img_p.starts_with(chat_dir(&h, "weixin:u2@im.wechat").join("Image")));
        assert!(!photos_dir(&h).exists());

        let fake_mp4 = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isommp41";
        let (vid_p, vid_name) =
            save_chat_video(&h, "weixin:u2@im.wechat", "wx", fake_mp4).unwrap();
        assert!(vid_name.ends_with(".mp4"));
        assert!(vid_p.starts_with(chat_dir(&h, "weixin:u2@im.wechat").join("Video")));
        assert!(!photos_dir(&h).exists());
        // Negative: empty video payload rejected
        assert!(save_chat_video(&h, "weixin:u2@im.wechat", "wx", &[]).is_err());

        let (pdf_p, pdf_name) =
            save_chat_file(&h, "weixin:u2@im.wechat", "../../plan.pdf", b"%PDF-1.7").unwrap();
        assert_eq!(pdf_name, "plan.pdf");
        assert!(pdf_p.starts_with(chat_dir(&h, "weixin:u2@im.wechat").join("File")));
        assert!(!files_dir(&h).exists());

        // Collision preserves history
        let (pdf_p2, pdf_name2) =
            save_chat_file(&h, "weixin:u2@im.wechat", "plan.pdf", b"%PDF-1.7-v2").unwrap();
        assert_eq!(pdf_name2, "plan_2.pdf");
        assert!(pdf_p2.is_file());

        // Chat media list returns ONLY that partner's files (image + video + 2 pdfs)
        let listed = list_chat_media(&h, "weixin:u2@im.wechat");
        assert_eq!(listed.len(), 4);
        assert!(listed.iter().any(|x| x.kind == "video" && x.category == "video"));
        assert_eq!(list_chat_media(&h, "weixin:u1@im.wechat").len(), 0);

        // Explicit Save-As copies into /home/photos (both image and video) and /home/files
        let (exported_img, _) = copy_to_system_photos(&h, &img_p).unwrap();
        let (exported_vid, exported_vid_name) = copy_to_system_photos(&h, &vid_p).unwrap();
        let (exported_pdf, _) = copy_to_system_files(&h, &pdf_p).unwrap();
        assert!(exported_img.starts_with(photos_dir(&h)) && exported_img.is_file());
        assert!(exported_vid.starts_with(photos_dir(&h)) && exported_vid_name.ends_with(".mp4"));
        assert_eq!(fs::read(&exported_vid).unwrap(), fake_mp4);
        assert!(exported_pdf.starts_with(files_dir(&h)) && exported_pdf.is_file());

        // Negative: empty source file cannot be exported to photos
        let empty_p = h.join("empty.mp4");
        fs::write(&empty_p, b"").unwrap();
        assert!(copy_to_system_photos(&h, &empty_p).is_err());

        // Clearing chat removes chat files (incl. Video/), leaves explicitly saved system assets untouched!
        clear_chat_history(&h, "weixin:u2@im.wechat").unwrap();
        assert!(!img_p.exists());
        assert!(!vid_p.exists());
        assert!(!pdf_p.exists());
        assert!(exported_img.is_file());
        assert!(exported_vid.is_file());
        assert!(exported_pdf.is_file());

        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn per_chat_messages_unread_and_legacy_migration() {
        let h = tmp_home("migrate");
        // Seed legacy /home/channels/jianmu/
        let leg = h.join("channels/jianmu");
        fs::create_dir_all(&leg).unwrap();
        fs::create_dir_all(files_dir(&h)).unwrap();
        let leg_pdf = files_dir(&h).join("old.pdf");
        fs::write(&leg_pdf, b"%PDF-old").unwrap();
        fs::write(
            leg.join("settings.json"),
            r#"{"weixin_auto_reply":true,"my_nickname":"小泽","notify_sound":true,"contacts":{"u1":{"alias":"我的微信","mode":"assistant"}},"last_read":{}}"#,
        )
        .unwrap();
        let leg_msg = JianmuMessage {
            id: "jm_1".into(),
            thread_id: "weixin:u1".into(),
            transport: TRANSPORT_WEIXIN_ILINK.into(),
            peer_uri: "weixin://u1".into(),
            direction: "in".into(),
            sender: "我的微信".into(),
            ts: 1798325331,
            kind: "file".into(),
            text: String::new(),
            saved_path: Some(leg_pdf.to_string_lossy().to_string()),
            filename: Some("old.pdf".into()),
            size: Some(8),
        };
        fs::write(
            leg.join("messages.jsonl"),
            format!("{}\n", serde_json::to_string(&leg_msg).unwrap()),
        )
        .unwrap();

        let moved = migrate_legacy_channels_jianmu(&h);
        assert_eq!(moved, 1);
        assert!(!leg.exists(), "legacy /home/channels/jianmu must be removed");
        assert!(!leg_pdf.exists(), "legacy chat pdf must relocate into /home/jianmu/chats/");
        assert_eq!(read_profile(&h).my_nickname, "小泽");
        let msgs = read_chat_messages(&h, "weixin:u1", 10);
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].saved_path.as_deref().unwrap().contains("/jianmu/chats/wx-u1/File/"));
        let (unread, latest) = scan_all_chats_unread_and_latest_external(&h);
        assert_eq!(unread, 1);
        assert_eq!(latest.unwrap().id, "jm_1");
        mark_thread_read(&h, "weixin:u1", 1798325331).unwrap();
        assert_eq!(chat_unread_count(&h, "weixin:u1"), 0);
        assert!(seq_path(&h).is_file());
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn peers_qr_and_helpers_work() {
        let h = tmp_home("peers");
        assert!(add_peer(&h, "A", "https://bad", "direct", "").is_err());
        let p = add_peer(&h, "张三", "agent://zhang.relay.aginx.net/system", "agent_proxy", "").unwrap();
        assert_eq!(p.mode, "agent_proxy");
        let p_dir = update_peer_mode(&h, &p.id, "direct").unwrap();
        assert_eq!(p_dir.mode, "direct");
        assert!(update_peer_mode(&h, "../escape", "direct").is_err());
        assert_eq!(list_peers(&h).len(), 1);
        delete_peer(&h, &p.id).unwrap();
        assert!(list_peers(&h).is_empty());

        let card = build_my_agent_card_uri("agent://redfin.relay.aginx.net/system", "小白泽");
        let (uri, name, mode) = parse_agent_peer_qr(&card).unwrap();
        assert_eq!(uri, "agent://redfin.relay.aginx.net/system");
        assert_eq!(name, "小白泽");
        assert_eq!(mode, "agent_proxy");
        assert_eq!(
            parse_agent_peer_qr("agent://redfin.relay.aginx.net/system?mode=direct").unwrap().2,
            "direct"
        );
        assert!(parse_agent_peer_qr("https://example.com").is_none());
        assert_eq!(channel_descriptor_for("weixin").join_kind, "qr_login");
        assert_eq!(channel_descriptor_for("dingtalk").name, "钉钉");
        assert_eq!(channel_descriptor_for("telegram").join_kind, "static_qr");
        assert!(render_qr_svg(&card, 480).contains("<rect "));
        assert_eq!(year_month_cst(1798325331), "2026-12");
        assert_eq!(classify_file_category("auth.json"), "credential");
        assert_eq!(classify_file_category("plan.pdf"), "doc");
        assert_eq!(base64_encode(b"baize"), "YmFpemU=");
        assert_eq!(base64_decode("YmFpemU=").as_deref(), Some(b"baize".as_slice()));
        assert_eq!(base64_decode("YWJjZA").as_deref(), Some(b"abcd".as_slice()));
        assert!(base64_decode("bad!char").is_none());
        assert_eq!(percent_decode_query("hello+%E7%99%BD%E6%B3%BD"), "hello 白泽");
        let _ = fs::remove_dir_all(&h);
    }
}
