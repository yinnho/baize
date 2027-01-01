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

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

mod media;
mod migrate;
mod peers;

pub use media::*;
pub use migrate::*;
pub use peers::*;

pub const THREAD_SELF_BAIZE: &str = "self:baize";
pub const TRANSPORT_LOCAL_AGENT: &str = "local_agent";
pub const TRANSPORT_WEIXIN_ILINK: &str = "weixin_ilink";
pub const TRANSPORT_WECOM: &str = "wecom";
pub const TRANSPORT_FEISHU: &str = "feishu";
pub const TRANSPORT_DINGTALK: &str = "dingtalk";
pub const TRANSPORT_DOUYIN_DM: &str = "douyin_dm";
pub const TRANSPORT_AGENT_URI: &str = "agent_uri";

pub fn transport_for_channel(channel_id: &str) -> String {
    match channel_id.trim().to_ascii_lowercase().as_str() {
        "weixin" => TRANSPORT_WEIXIN_ILINK.to_string(),
        "douyin" => TRANSPORT_DOUYIN_DM.to_string(),
        "agent" => TRANSPORT_AGENT_URI.to_string(),
        other => other.to_string(),
    }
}

pub const WX_MODE_ASSISTANT: &str = "assistant";
pub const WX_MODE_DIRECT: &str = "direct";
pub const WX_MODE_PROXY: &str = "proxy";
/// Multi-tenant WeChat iLink concierge mode for self-hosted Directory Baize nodes:
/// ordinary WeChat users scan the directory's QR and talk to an isolated storefront-discovery
/// sandbox (`directory_concierge`) with strict per-user memory isolation and zero host access.
pub const WX_MODE_CONCIERGE: &str = "concierge";

/// Built-in zero-tool, zero-private-memory sandbox agent id enforced by `aginx-agent`
/// and `aginx-channels` for ALL non-owner / external-contact auto-replies (`proxy` mode).
pub const GUEST_PROXY_AGENT: &str = "guest_proxy";

/// Isolated small-merchant storefront clerk sandbox (`/home/shop/` only): reads menu/hours,
/// drafts `order_confirm` cards into `/home/shop/orders.jsonl`, and alerts the shop owner —
/// while strictly isolated from owner's private `/home` memory, SMS, mail, photos, and files.
pub const MERCHANT_CLERK_AGENT: &str = "merchant_clerk";

/// Isolated multi-tenant Directory Concierge sandbox (`/home/directory/` only): serves ordinary
/// WeChat iLink visitors on a Directory Provider's Baize host, discovering root-attested merchants,
/// calling `agent://` merchant clerks carrying `directoryId`, and keeping per-user prefs strictly
/// isolated with zero owner/host/shell access.
pub const DIRECTORY_CONCIERGE_AGENT: &str = "directory_concierge";

pub(super) static MSG_SEQ: AtomicU64 = AtomicU64::new(1);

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
    /// Default fallback for primary/external auto-reply when a contact's `chat.json` has no explicit mode.
    #[serde(default = "default_true")]
    pub default_primary_auto_reply: bool,
    /// Explicit WeChat UID bound as the device owner (`assistant` full-privilege mode is ONLY
    /// permitted for this exact UID; never inferred by alphabetical sort across multiple senders).
    #[serde(default)]
    pub owner_weixin_uid: String,
}

pub(super) fn default_true() -> bool {
    true
}

impl Default for JianmuProfile {
    fn default() -> Self {
        Self {
            my_nickname: String::new(),
            notify_sound: true,
            default_primary_auto_reply: true,
            owner_weixin_uid: String::new(),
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
        "douyin" => ChannelDescriptor {
            id: "douyin".into(),
            name: "抖音私信".into(),
            short_name: "抖音".into(),
            badge: "抖音".into(),
            color: "#FE2C55".into(),
            join_kind: "creator_reuse".into(),
            multi_peer: true,
            hint: "复用抖音助手创作者登录态统一收发 1 对 1 好友私信（自动过滤群聊）；默认本人直聊，可按好友随时切白泽代聊".into(),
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

/// External `agent://` (mandatory TLS) peer or 商号 (merchant) contact stored at
/// `/home/peers/<id>/peer.toml` (`DESIGN.md` & `ACP.md` §10).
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
    /// `"friend"` (个人白泽好友, default) or `"merchant"` (商号, ACP v1.1).
    #[serde(default = "default_peer_kind")]
    pub kind: String,
    /// Per-peer scoped `ac-` auth token issued by the remote `aginx-gateway`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub token: String,
    /// Optional installed desktop `baize.app.v1` app ID linked to this 商号 (一码双态).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub app_id: String,
    /// Optional `baize.app.v1` manifest URL announced by the 商号's `[card]`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub app_manifest_url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tagline: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    /// Outbound `events/poll` cursor for proactive merchant notifications.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub events_cursor: String,
}

fn default_peer_mode() -> String {
    "agent_proxy".to_string()
}

fn default_peer_kind() -> String {
    "friend".to_string()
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

/// List all WeChat sender UIDs that currently hold a `session.json` under
/// `<home>/channels/weixin/senders/<uid>/session.json`.
pub fn list_weixin_sender_uids(home: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(home.join("channels/weixin/senders"))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("session.json").is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    out.sort();
    out
}

/// Determine whether `uid` is the explicitly designated owner WeChat account.
///
/// Security invariant (fail-closed):
/// - If `profile.owner_weixin_uid` is non-empty, ONLY an exact match returns `true`.
/// - If `profile.owner_weixin_uid` is empty (legacy single-account upgrade), ONLY when there
///   is **exactly one** WeChat sender on disk and it equals `uid` does this return `true`.
/// - When 0 or >= 2 senders exist with `owner_weixin_uid` unset, ALWAYS returns `false`
///   (never guesses by alphabetical sort!).
pub fn is_owner_weixin_uid(home: &Path, profile: &JianmuProfile, uid: &str) -> bool {
    let target = uid.trim();
    if target.is_empty() {
        return false;
    }
    let configured = profile.owner_weixin_uid.trim();
    if !configured.is_empty() {
        return target == configured;
    }
    let senders = list_weixin_sender_uids(home);
    senders.len() == 1 && senders[0] == target
}

/// Explicitly bind (or clear with `""`) the owner WeChat UID in `/home/jianmu/profile.json`.
///
/// When ownership transfers away from a previous UID whose `chat.json` was set to `assistant`,
/// that previous chat is immediately downgraded to `direct` so no stale full-privilege config remains.
pub fn set_owner_weixin_uid(home: &Path, uid: &str) -> Result<JianmuProfile, String> {
    let clean = uid.trim();
    if clean.contains('/') || clean.contains('\\') || clean.contains('\0') || clean == "." || clean == ".." {
        return Err("无效微信号标识".into());
    }
    let mut profile = read_profile(home);
    let prev_owner = profile.owner_weixin_uid.trim().to_string();
    profile.owner_weixin_uid = clean.to_string();
    write_profile(home, &profile)?;

    if !prev_owner.is_empty() && prev_owner != clean {
        let prev_tid = format!("weixin:{prev_owner}");
        let mut prev_meta = read_chat_meta(home, &prev_tid);
        if prev_meta.mode.eq_ignore_ascii_case(WX_MODE_ASSISTANT) {
            prev_meta.mode = WX_MODE_DIRECT.to_string();
            let _ = write_chat_meta(home, &prev_tid, &prev_meta);
        }
    }
    Ok(profile)
}

/// Resolve active reply mode (`assistant` | `proxy` | `direct`) for any channel contact.
///
/// Hard security invariant (fail-closed):
/// - `WX_MODE_ASSISTANT` (full local `system` agent privilege) is ONLY allowed when
///   `channel_id == "weixin" && is_owner_account`.
/// - Even if a stale `chat.json` contains `"mode": "assistant"` for a non-owner or non-WeChat
///   contact, it is strictly clamped down to `WX_MODE_DIRECT` (zero AI execution).
/// - When unset and global `default_primary_auto_reply` is enabled:
///   - Owner WeChat account defaults to `assistant`.
///   - External contacts default to `proxy` (strictly isolated `guest_proxy` zero-tool sandbox).
/// - When global default auto-reply is turned off, unset contacts fall back to `direct`.
pub fn effective_channel_mode(
    home: &Path,
    profile: &JianmuProfile,
    channel_id: &str,
    uid: &str,
    is_owner_account: bool,
) -> &'static str {
    let allow_assistant = channel_id.eq_ignore_ascii_case("weixin") && is_owner_account;
    let tid = format!("{}:{uid}", channel_id.trim().to_ascii_lowercase());
    let meta = read_chat_meta(home, &tid);
    if !meta.mode.trim().is_empty() {
        let normalized = normalize_wx_mode(&meta.mode);
        if normalized == WX_MODE_ASSISTANT && !allow_assistant {
            return WX_MODE_DIRECT;
        }
        return normalized;
    }
    if !profile.default_primary_auto_reply {
        return WX_MODE_DIRECT;
    }
    if allow_assistant {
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
    is_owner_account: bool,
) -> &'static str {
    effective_channel_mode(home, profile, "weixin", uid, is_owner_account)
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
pub fn effective_weixin_alias(home: &Path, uid: &str, is_owner: bool, index: usize) -> String {
    let tid = format!("weixin:{uid}");
    let meta = read_chat_meta(home, &tid);
    let a = meta.alias.trim();
    if !a.is_empty() {
        return a.to_string();
    }
    if is_owner {
        "我的微信".to_string()
    } else {
        format!("微信联系人 #{}", index + 1)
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
    let normalized_mode = normalize_wx_mode(mode);
    if normalized_mode == WX_MODE_ASSISTANT {
        let profile = read_profile(home);
        let allowed = cid == "weixin" && is_owner_weixin_uid(home, &profile, uid);
        if !allowed {
            return Err("安全隔离：仅机主本人微信账号可开启「个人助手（全权限）」模式；外部联系人仅支持「本人直聊」或「白泽代聊（安全沙箱）」".into());
        }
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
    meta.mode = normalized_mode.to_string();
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

pub(super) fn bump_seq_event(home: &Path, thread_id: &str, id: &str, tag: &str) {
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

/// Read the last `max_lines` lines from a JSONL ledger in O(tail) I/O without loading
/// multi-megabyte history into RAM, and decode via `from_utf8_lossy` so a torn write or
/// single corrupt non-UTF8 byte never wipes out valid recent messages.
fn read_jsonl_tail_messages(path: &Path, limit: usize) -> Vec<JianmuMessage> {
    let Ok(mut f) = File::open(path) else {
        return Vec::new();
    };
    let Ok(file_len) = f.metadata().map(|m| m.len()) else {
        return Vec::new();
    };
    if file_len == 0 {
        return Vec::new();
    }

    const SMALL_FILE_THRESHOLD: u64 = 64 * 1024;
    const CHUNK_SIZE: usize = 32 * 1024;

    let (bytes, started_mid_file) = if limit == 0 || file_len <= SMALL_FILE_THRESHOLD {
        let mut buf = Vec::with_capacity(file_len as usize);
        if f.read_to_end(&mut buf).is_err() {
            return Vec::new();
        }
        (buf, false)
    } else {
        // Need enough lines to cover `limit` valid records plus slack for trailing newline / corrupt lines.
        let target_newlines = limit.saturating_add(16);
        let mut pos = file_len;
        let mut chunks: Vec<Vec<u8>> = Vec::new();
        let mut newlines = 0usize;
        while pos > 0 && newlines < target_newlines {
            let to_read = (pos as usize).min(CHUNK_SIZE);
            pos -= to_read as u64;
            if f.seek(SeekFrom::Start(pos)).is_err() {
                break;
            }
            let mut chunk = vec![0u8; to_read];
            if f.read_exact(&mut chunk).is_err() {
                break;
            }
            newlines += chunk.iter().filter(|&&b| b == b'\n').count();
            chunks.push(chunk);
        }
        let total_bytes: usize = chunks.iter().map(Vec::len).sum();
        let mut merged = Vec::with_capacity(total_bytes);
        for c in chunks.into_iter().rev() {
            merged.extend_from_slice(&c);
        }
        (merged, pos > 0)
    };

    let raw = String::from_utf8_lossy(&bytes);
    let slice = if started_mid_file {
        match raw.find('\n') {
            Some(idx) => &raw[idx + 1..],
            None => raw.as_ref(),
        }
    } else {
        raw.as_ref()
    };

    let mut out: Vec<JianmuMessage> = slice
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

/// Read up to `limit` most recent messages for one chat (chronological order).
pub fn read_chat_messages(home: &Path, thread_id: &str, limit: usize) -> Vec<JianmuMessage> {
    read_jsonl_tail_messages(&chat_messages_path(home, thread_id), limit)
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
        let msgs = read_jsonl_tail_messages(&dir.join("messages.jsonl"), 200);
        for m in &msgs {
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

/// Persistent record of a confirmed/acted 商号 card so buttons stay disabled across restarts
/// and accidental duplicate orders are impossible.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ActedCardRecord {
    pub card_id: String,
    pub action_id: String,
    #[serde(default)]
    pub label: String,
    pub ts: u64,
}

fn acted_cards_path(home: &Path, thread_id: &str) -> PathBuf {
    chat_dir(home, thread_id).join("acted_cards.json")
}

pub fn read_acted_cards(home: &Path, thread_id: &str) -> std::collections::BTreeMap<String, ActedCardRecord> {
    let p = acted_cards_path(home, thread_id);
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn mark_card_acted(
    home: &Path,
    thread_id: &str,
    card_id: &str,
    action_id: &str,
    label: &str,
) -> Result<ActedCardRecord, String> {
    let cid = card_id.trim();
    if cid.is_empty() {
        return Err("card_id 不能为空".into());
    }
    let dir = chat_dir(home, thread_id);
    fs::create_dir_all(&dir).map_err(|e| format!("create chat dir: {e}"))?;
    let mut map = read_acted_cards(home, thread_id);
    let rec = ActedCardRecord {
        card_id: cid.to_string(),
        action_id: action_id.trim().to_string(),
        label: label.trim().to_string(),
        ts: now_unix_secs(),
    };
    map.insert(cid.to_string(), rec.clone());
    let p = acted_cards_path(home, thread_id);
    let tmp = p.with_extension("json.tmp");
    let raw = serde_json::to_string_pretty(&map).map_err(|e| format!("serialize acted cards: {e}"))?;
    fs::write(&tmp, raw).map_err(|e| format!("write acted cards: {e}"))?;
    fs::rename(&tmp, &p).map_err(|e| format!("rename acted cards: {e}"))?;
    Ok(rec)
}

// ---------------------------------------------------------------------------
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
                owner_weixin_uid: "u1@im.wechat".into(),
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
        assert_eq!(effective_weixin_alias(&h, "u2@im.wechat", false, 1), "老王");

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

        let card = build_my_agent_card_uri("agent://phone1.relay.aginx.net/system", "小白泽");
        let (uri, name, mode) = parse_agent_peer_qr(&card).unwrap();
        assert_eq!(uri, "agent://phone1.relay.aginx.net/system");
        assert_eq!(name, "小白泽");
        assert_eq!(mode, "agent_proxy");
        assert_eq!(
            parse_agent_peer_qr("agent://phone1.relay.aginx.net/system?mode=direct").unwrap().2,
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

    #[test]
    fn read_chat_messages_tails_large_ledger_and_survives_corrupt_utf8() {
        let h = tmp_home("tail-corrupt");
        let tid = "weixin:large_chat";
        let dir = chat_dir(&h, tid);
        fs::create_dir_all(&dir).unwrap();
        let path = chat_messages_path(&h, tid);

        // Positive: >96KB ledger (500 messages) forces backward chunked EOF seek
        let mut raw = Vec::new();
        for i in 0..500u64 {
            let m = JianmuMessage {
                id: format!("m-{i:04}"),
                thread_id: tid.into(),
                transport: TRANSPORT_WEIXIN_ILINK.into(),
                peer_uri: String::new(),
                direction: "in".into(),
                sender: "Alice".into(),
                ts: 1_700_000_000 + i,
                kind: "text".into(),
                text: format!("第 {i} 条消息，用于验证超过 64KB 尾部倒序读取的正确性与顺序。"),
                saved_path: None,
                filename: None,
                size: None,
            };
            raw.extend_from_slice(serde_json::to_string(&m).unwrap().as_bytes());
            raw.push(b'\n');
            // Negative: inject raw invalid UTF-8 torn line right near the tail
            if i == 490 {
                raw.extend_from_slice(b"\xff\xfe{\"id\":\"corrupt\n");
            }
        }
        assert!(raw.len() > 80_000, "fixture must exceed 64KB threshold");
        fs::write(&path, &raw).unwrap();

        let last25 = read_chat_messages(&h, tid, 25);
        assert_eq!(last25.len(), 25);
        assert_eq!(last25.first().unwrap().id, "m-0475");
        assert_eq!(last25.last().unwrap().id, "m-0499");

        // Full read (limit = 0) must also skip the corrupt UTF-8 line and return all 500 valid rows
        let all = read_chat_messages(&h, tid, 0);
        assert_eq!(all.len(), 500);
        assert_eq!(all.first().unwrap().id, "m-0000");
        assert_eq!(all.last().unwrap().id, "m-0499");

        // Unread scanner must also succeed over the corrupt-UTF8 large ledger
        let (unread, newest) = scan_all_chats_unread_and_latest_external(&h);
        assert_eq!(unread, 200);
        assert_eq!(newest.unwrap().id, "m-0499");

        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn owner_weixin_binding_prevents_alphabetical_hijack_and_clamps_stale_assistant() {
        let h = tmp_home("owner-isolation");

        // 1. Legacy single-sender device (owner_weixin_uid unset): sole sender is owner
        let s1 = h.join("channels/weixin/senders/z_owner@im.wechat");
        fs::create_dir_all(&s1).unwrap();
        fs::write(s1.join("session.json"), "{}").unwrap();
        let prof_empty = read_profile(&h);
        assert!(is_owner_weixin_uid(&h, &prof_empty, "z_owner@im.wechat"));
        assert!(!is_owner_weixin_uid(&h, &prof_empty, "a_guest@im.wechat"));

        // 2. Multi-sender device with unset owner_weixin_uid: FAIL-CLOSED for ALL (even alphabetically first!)
        let s2 = h.join("channels/weixin/senders/a_guest@im.wechat");
        fs::create_dir_all(&s2).unwrap();
        fs::write(s2.join("session.json"), "{}").unwrap();
        assert!(
            !is_owner_weixin_uid(&h, &prof_empty, "a_guest@im.wechat"),
            "alphabetically first guest MUST NOT become owner when owner_weixin_uid is unset"
        );
        assert!(!is_owner_weixin_uid(&h, &prof_empty, "z_owner@im.wechat"));

        // 3. Explicit owner binding locks privilege solely to z_owner@im.wechat
        let prof = set_owner_weixin_uid(&h, "z_owner@im.wechat").unwrap();
        assert!(is_owner_weixin_uid(&h, &prof, "z_owner@im.wechat"));
        assert!(!is_owner_weixin_uid(&h, &prof, "a_guest@im.wechat"));

        // 4. Setting assistant mode on non-owner or non-WeChat contact MUST return Err
        assert!(
            set_weixin_contact(&h, "a_guest@im.wechat", "外部好友", WX_MODE_ASSISTANT, "").is_err(),
            "non-owner WeChat friend must be rejected from assistant mode"
        );
        assert!(
            set_channel_contact(&h, "feishu", "ou_1", "飞书联系人", WX_MODE_ASSISTANT, "").is_err(),
            "external channel contact must be rejected from assistant mode"
        );
        // Positive: owner WeChat CAN enable assistant; non-owner CAN set direct or proxy
        set_weixin_contact(&h, "z_owner@im.wechat", "我的微信", WX_MODE_ASSISTANT, "").unwrap();
        set_weixin_contact(&h, "a_guest@im.wechat", "外部好友", WX_MODE_PROXY, "").unwrap();

        // 5. Defense in depth: even if a stale disk chat.json says "assistant" for a non-owner,
        // effective_weixin_mode MUST clamp it down to WX_MODE_DIRECT!
        write_chat_meta(
            &h,
            "weixin:a_guest@im.wechat",
            &ChatMeta {
                thread_id: "weixin:a_guest@im.wechat".into(),
                mode: WX_MODE_ASSISTANT.into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            effective_weixin_mode(&h, &prof, "a_guest@im.wechat", false),
            WX_MODE_DIRECT,
            "stale assistant mode on non-owner must clamp to direct"
        );
        assert_eq!(
            effective_weixin_mode(&h, &prof, "z_owner@im.wechat", true),
            WX_MODE_ASSISTANT
        );

        // 6. Transferring or clearing ownership immediately downgrades old owner's assistant chat to direct
        set_owner_weixin_uid(&h, "").unwrap();
        assert_eq!(
            read_chat_meta(&h, "weixin:z_owner@im.wechat").mode,
            WX_MODE_DIRECT
        );

        let _ = fs::remove_dir_all(&h);
    }
}
