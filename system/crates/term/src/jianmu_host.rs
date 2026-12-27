//! Jailed OS-level host RPC handlers for the built-in core apps:
//! - **建木 (`app-jianmu`)**: independent `/home/jianmu/` per-chat hub (`self:baize` + `weixin_ilink` + `agent://`)
//! - **相机 (`app-camera`)**: live viewfinder shutter -> `/home/photos/`
//! - **相册 (`app-photos`)**: `/home/photos/` gallery (camera shots + explicit "保存到相册" exports)
//! - **文件 (`app-files`)**: `/home/files/` document vault (explicit "另存到文件" exports + local files)
//!
//! Security boundary:
//! - Only trusted built-in sessions (`home`, `app-jianmu`, `app-camera`, `app-photos`, `app-files`)
//!   may invoke these RPC methods; third-party sandboxed micro-apps are unconditionally rejected.
//! - Every file read/preview/export canonicalizes paths and enforces strict confinement inside
//!   `/home/photos/`, `/home/files/`, or `/home/jianmu/chats/` (never exposing `/home/knowledge`,
//!   `/etc`, or `/home/.grok`). File deletion is further restricted to `/home/photos/` & `/home/files/`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use baize_common::jianmu::{
    self, JianmuMessage, THREAD_SELF_BAIZE, TRANSPORT_AGENT_URI, TRANSPORT_LOCAL_AGENT,
    TRANSPORT_WEIXIN_ILINK,
};
use baize_common::send_agent_prompt;
use serde_json::{json, Value};

pub const JIANMU_QR_STATE_PATH: &str = "/run/aginx-channels/login.json";
pub const CAMERA_PREVIEW_JPG: &str = "/run/aginx-camera/preview.jpg";
pub const CAMERA_CAPTURE_JPG: &str = "/run/aginx-camera/capture.jpg";
pub const CAMERA_AF_STATE: &str = "/run/aginx-camera/af.state";
pub const CAMERA_AF_ROI: &str = "/run/aginx-camera/af.roi";
pub const CAMERA_LOG_PATH: &str = "/run/aginx-camera/cam.log";
const MAX_MEDIA_READ_BYTES: u64 = 8 * 1024 * 1024;
const MAX_PREVIEW_BYTES: usize = 16 * 1024;

static LOGIN_CHILD: Mutex<Option<Child>> = Mutex::new(None);
static CAMERA_CHILD: Mutex<Option<Child>> = Mutex::new(None);

/// Only built-in OS shell & core apps may access local media, files, and channels.
pub fn is_system_session(session: &str) -> bool {
    matches!(
        session,
        "home" | "app-jianmu" | "app-camera" | "app-photos" | "app-files"
    )
}

/// Core system app IDs protected from accidental long-press uninstall.
pub fn is_protected_core_app(id: &str) -> bool {
    matches!(id, "jianmu" | "camera" | "photos" | "files")
}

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

fn file_mtime_secs(p: &Path) -> u64 {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn is_image_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".png")
        || lower.ends_with(".webp")
        || lower.ends_with(".gif")
}

/// Read bound WeChat iLink sender sessions directly from `/home/channels/weixin/senders/*/session.json`.
fn read_weixin_accounts(home: &Path) -> Vec<Value> {
    let senders_dir = home.join("channels/weixin/senders");
    let Ok(rd) = fs::read_dir(&senders_dir) else {
        return Vec::new();
    };
    let now = jianmu::now_unix_secs() as i64;
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let sp = dir.join("session.json");
        let Ok(raw) = fs::read_to_string(&sp) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let token_ok = v
            .get("bot_token")
            .and_then(|x| x.as_str())
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        if !token_ok {
            continue;
        }
        let uid = v
            .get("user_id")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                dir.file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string)
            })
            .unwrap_or_default();
        let bot_id = v
            .get("bot_id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let bind_agent = v
            .get("bind_agent")
            .and_then(|x| x.as_str())
            .unwrap_or("system")
            .to_string();
        let expires_at = v.get("expires_at").and_then(|x| x.as_i64()).unwrap_or(0);
        let expired = expires_at > 0 && now >= expires_at;
        if !uid.is_empty() {
            out.push(json!({
                "uid": uid,
                "bot_id": bot_id,
                "bind_agent": bind_agent,
                "expires_at": expires_at,
                "expired": expired,
                "connected": !expired,
            }));
        }
    }
    out.sort_by(|a, b| a["uid"].as_str().cmp(&b["uid"].as_str()));
    out
}

fn channel_qr_state_path(channel_id: &str) -> String {
    if channel_id == "weixin" {
        JIANMU_QR_STATE_PATH.to_string()
    } else {
        format!("/run/aginx-channels/login-{channel_id}.json")
    }
}

fn read_login_state_for(channel_id: &str) -> Value {
    fs::read_to_string(channel_qr_state_path(channel_id))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or(Value::Null)
}

fn read_login_state() -> Value {
    read_login_state_for("weixin")
}

/// Probe compiled-in channel legs from `/var/bin/aginx-channels capabilities` once per process,
/// falling back cleanly to `["weixin"]` on host test machines without the device binary.
fn compiled_channel_legs() -> &'static Vec<jianmu::ChannelDescriptor> {
    static CACHE: OnceLock<Vec<jianmu::ChannelDescriptor>> = OnceLock::new();
    CACHE.get_or_init(|| {
        if let Ok(out) = Command::new("/var/bin/aginx-channels")
            .arg("capabilities")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        {
            if out.status.success() {
                if let Ok(val) = serde_json::from_slice::<Value>(&out.stdout) {
                    if let Some(arr) = val.get("channels").and_then(|v| v.as_array()) {
                        let parsed: Vec<jianmu::ChannelDescriptor> = arr
                            .iter()
                            .filter_map(|item| {
                                serde_json::from_value::<jianmu::ChannelDescriptor>(item.clone()).ok()
                            })
                            .collect();
                        if !parsed.is_empty() {
                            return parsed;
                        }
                    }
                }
            }
        }
        vec![
            jianmu::channel_descriptor_for("weixin"),
            jianmu::channel_descriptor_for("wecom"),
            jianmu::channel_descriptor_for("feishu"),
            jianmu::channel_descriptor_for("dingtalk"),
        ]
    })
}

fn read_channel_toml_join_uri(home: &Path, channel_id: &str) -> Option<String> {
    let p = home.join("channels").join(channel_id).join("channel.toml");
    let raw = fs::read_to_string(&p).ok()?;
    let val = toml::from_str::<toml::Value>(&raw).ok()?;
    for key in ["join_uri", "invite_url", "bot_url", "qr_uri"] {
        if let Some(s) = val.get(key).and_then(|v| v.as_str()) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

/// Discover every communication channel supported by this device:
/// 1) Compiled-in legs reported by `aginx-channels capabilities` (e.g. `weixin`)
/// 2) Any additional configured channel directories under `/home/channels/<name>/channel.toml`
///    (e.g. future `dingtalk`, `telegram`, `feishu`, etc.)
/// 3) Built-in `agent://` direct/proxy peer protocol
pub fn discover_supported_channels(home: &Path) -> Vec<jianmu::ChannelDescriptor> {
    let mut out: Vec<jianmu::ChannelDescriptor> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    for desc in compiled_channel_legs() {
        if seen.insert(desc.id.clone()) {
            out.push(desc.clone());
        }
    }

    if let Ok(rd) = fs::read_dir(home.join("channels")) {
        let mut extra_ids: Vec<String> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if !p.join("channel.toml").is_file() {
                    return None;
                }
                let name = e.file_name().to_str()?.trim().to_ascii_lowercase();
                if name.is_empty()
                    || name == "jianmu"
                    || !name
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
                {
                    return None;
                }
                Some(name)
            })
            .collect();
        extra_ids.sort();
        for cid in extra_ids {
            // Only promote non-compiled channel directories that explicitly declare a scannable
            // `join_uri` / `invite_url` / `bot_url` / `qr_uri` — skips publish-only channels like `weixin-oa`.
            if read_channel_toml_join_uri(home, &cid).is_none() {
                continue;
            }
            if seen.insert(cid.clone()) {
                let mut desc = jianmu::channel_descriptor_for(&cid);
                desc.join_kind = "static_qr".into();
                out.push(desc);
            }
        }
    }

    if seen.insert("agent".into()) {
        out.push(jianmu::channel_descriptor_for("agent"));
    }
    out
}

fn read_channel_bot_sessions(home: &Path, channel_id: &str) -> Vec<String> {
    let senders_dir = home.join("channels").join(channel_id).join("senders");
    let Ok(rd) = fs::read_dir(&senders_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        if entry.path().join("session.json").is_file() {
            let id = entry.file_name().to_string_lossy().to_string();
            if !id.is_empty() {
                out.push(id);
            }
        }
    }
    out.sort();
    out
}

fn list_external_channel_chats(home: &Path, channel_id: &str) -> Vec<jianmu::ChatMeta> {
    let root = jianmu::chats_root(home);
    let Ok(rd) = fs::read_dir(&root) else {
        return Vec::new();
    };
    let tr = jianmu::transport_for_channel(channel_id);
    let prefix = format!("{channel_id}:");
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Ok(raw) = fs::read_to_string(dir.join("chat.json")) else {
            continue;
        };
        let Ok(mut meta) = serde_json::from_str::<jianmu::ChatMeta>(&raw) else {
            continue;
        };
        if meta.transport == tr || meta.thread_id.starts_with(&prefix) {
            if meta.uid.trim().is_empty() {
                if let Some(u) = meta.thread_id.strip_prefix(&prefix) {
                    meta.uid = u.to_string();
                }
            }
            if !meta.uid.trim().is_empty() {
                out.push(meta);
            }
        }
    }
    out.sort_by(|a, b| a.uid.cmp(&b.uid));
    out
}

fn read_generic_channel_peers(home: &Path, channel_id: &str, profile: &jianmu::JianmuProfile) -> (usize, Vec<String>, Vec<Value>) {
    let bots = read_channel_bot_sessions(home, channel_id);
    let bot_connected = !bots.is_empty();
    let chats = list_external_channel_chats(home, channel_id);
    let mut out = Vec::new();
    for meta in chats {
        let mode = jianmu::effective_channel_mode(home, profile, channel_id, &meta.uid, false);
        let title = jianmu::effective_channel_alias(home, channel_id, &meta.uid, &meta.uid);
        out.push(json!({
            "id": meta.thread_id,
            "uid": meta.uid,
            "title": title,
            "mode": mode,
            "connected": bot_connected,
            "expired": false,
            "is_primary": false,
        }));
    }
    (bots.len(), bots, out)
}

/// Fingerprint mtime changes for live push to `app-jianmu` (O(1) single `stat` on `/home/jianmu/.seq`).
/// Intentionally does NOT watch per-chat `chat.json` or `profile.json` so `mark_read` / remark edits
/// never trigger a self-feeding `jianmu_updated` feedback storm.
pub fn jianmu_watch_stamp(
    home: &Path,
) -> (Option<SystemTime>, Option<SystemTime>, Option<SystemTime>) {
    let seq_mt = fs::metadata(jianmu::seq_path(home))
        .and_then(|m| m.modified())
        .ok();
    let qr_mt = fs::metadata("/run/aginx-channels")
        .or_else(|_| fs::metadata(JIANMU_QR_STATE_PATH))
        .and_then(|m| m.modified())
        .ok();
    let ch_mt = fs::metadata(home.join("channels/weixin/senders"))
        .or_else(|_| fs::metadata(home.join("channels")))
        .and_then(|m| m.modified())
        .ok();
    (seq_mt, qr_mt, ch_mt)
}

/// Resolve this device's canonical `agent://` relay URI from gateway/relay config, device profile, or hostname.
pub fn resolve_my_agent_base_uri(home: &Path) -> String {
    // 1. Authoritative aginx-gateway config (`[relay] id = "redfin"`)
    for cfg in [
        home.join("aginx/config.toml"),
        PathBuf::from("/etc/aginx/config.toml"),
    ] {
        if let Ok(raw) = fs::read_to_string(&cfg) {
            if let Ok(val) = toml::from_str::<toml::Value>(&raw) {
                if let Some(relay) = val.get("relay").and_then(|v| v.as_table()) {
                    if let Some(u) = relay
                        .get("agent_uri")
                        .or_else(|| relay.get("public_uri"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| s.starts_with("agent://"))
                    {
                        return u.to_string();
                    }
                    if let Some(id) = relay
                        .get("id")
                        .or_else(|| relay.get("subdomain"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && !s.contains('/'))
                    {
                        return format!("agent://{id}.relay.aginx.net/system");
                    }
                }
            }
        }
    }
    // 2. Standalone relay.toml files
    for cand in [
        home.join("aginx/relay.toml"),
        PathBuf::from("/etc/aginx/relay.toml"),
        home.join("relay/relay.toml"),
    ] {
        if let Ok(raw) = fs::read_to_string(&cand) {
            if let Ok(val) = toml::from_str::<toml::Value>(&raw) {
                for key in ["agent_uri", "uri", "public_uri"] {
                    if let Some(u) = val.get(key).and_then(|v| v.as_str()) {
                        let t = u.trim();
                        if t.starts_with("agent://") {
                            return t.to_string();
                        }
                    }
                }
                if let Some(sub) = val
                    .get("subdomain")
                    .or_else(|| val.get("name"))
                    .or_else(|| val.get("id"))
                    .and_then(|v| v.as_str())
                {
                    let s = sub.trim();
                    if !s.is_empty() && !s.contains('/') {
                        return format!("agent://{s}.relay.aginx.net/system");
                    }
                }
            }
        }
    }
    // 3. Hardware device codename from `/etc/aginx/device.toml` (`[device] name = "redfin"`)
    if let Ok(dev) = hwd::from_path(&hwd::default_path()) {
        let name = dev.device.name.trim();
        if !name.is_empty() && !name.contains('/') {
            return format!("agent://{name}.relay.aginx.net/system");
        }
    }
    let host = fs::read_to_string("/etc/hostname")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != "localhost")
        .unwrap_or_else(|| "baize".to_string());
    format!("agent://{host}.relay.aginx.net/system")
}

fn thread_preview(home: &Path, tid: &str, fallback: &str) -> (String, u64, usize) {
    let unread = jianmu::chat_unread_count(home, tid);
    if let Some(m) = jianmu::read_chat_messages(home, tid, 1).pop() {
        let p = match m.kind.as_str() {
            "image" => format!("[图片] {}", m.filename.as_deref().unwrap_or("照片")),
            "file" => format!("[文件] {}", m.filename.as_deref().unwrap_or("附件")),
            "voice" => {
                if m.text.trim().is_empty() {
                    "[语音消息]".into()
                } else {
                    format!("[语音] {}", m.text.trim())
                }
            }
            _ => m.text.trim().to_string(),
        };
        (p, m.ts, unread)
    } else {
        (fallback.to_string(), 0, unread)
    }
}

/// Build the unified Jianmu overview: pinned `白泽`, multi-iLink WeChat contacts (sorted by recency),
/// `/home/peers/` (`agent://`), persistent per-chat unread counts, and this device's `agent://` card.
pub fn jianmu_overview(home: &Path, default_nickname: &str) -> Value {
    let _ = jianmu::migrate_legacy_channels_jianmu(home);
    let profile = jianmu::read_profile(home);
    let mut unread_total = 0usize;

    let mut threads: Vec<Value> = Vec::new();

    // 1. Pinned local Baize thread (always #1)
    let (self_prev, self_ts, self_unread) =
        thread_preview(home, THREAD_SELF_BAIZE, "直接打字或语音，也能发图/文件给白泽处理");
    unread_total += self_unread;
    threads.push(json!({
        "id": THREAD_SELF_BAIZE,
        "title": "白泽",
        "subtitle": "本机助手 · 语音/文字/图文直通",
        "transport": TRANSPORT_LOCAL_AGENT,
        "peer_uri": "local://baize",
        "pinned": true,
        "connected": true,
        "preview": self_prev,
        "last_ts": self_ts,
        "unread": self_unread,
    }));

    // Collect non-pinned threads to sort by most recent activity (WeChat style)
    let mut dynamic_threads: Vec<(u64, Value)> = Vec::new();

    // 2. Multi-iLink WeChat contacts (owner's own WeChat + any scanned friends)
    let wx_accounts = read_weixin_accounts(home);
    let mut enriched_wx: Vec<Value> = Vec::new();
    if wx_accounts.is_empty() {
        dynamic_threads.push((
            0,
            json!({
                "id": "weixin:unbound",
                "title": "微信 · 扫码接入",
                "subtitle": "未绑定 · 扫一扫接入自己或好友的微信",
                "transport": TRANSPORT_WEIXIN_ILINK,
                "peer_uri": "weixin://unbound",
                "pinned": false,
                "connected": false,
                "uid": "",
                "mode": jianmu::WX_MODE_ASSISTANT,
                "auto_reply": profile.default_primary_auto_reply,
                "preview": "扫码接入微信聊天，图片与文件按会话归档，按需另存相册或文件",
                "last_ts": 0,
                "unread": 0,
            }),
        ));
    } else {
        for (i, acc) in wx_accounts.iter().enumerate() {
            let uid = acc["uid"].as_str().unwrap_or("");
            let expired = acc["expired"].as_bool().unwrap_or(false);
            let tid = format!("weixin:{uid}");
            let meta = jianmu::read_chat_meta(home, &tid);
            let alias = jianmu::effective_weixin_alias(home, uid, i);
            let mode = jianmu::effective_weixin_mode(home, &profile, uid, i == 0).to_string();
            let note = meta.note.clone();
            let has_custom = jianmu::has_custom_weixin_meta(home, uid);
            let mode_sub = match mode.as_str() {
                jianmu::WX_MODE_ASSISTANT => "微信专线 · 个人助手（自动应答）",
                jianmu::WX_MODE_PROXY => "微信专线 · 白泽代聊",
                _ => "微信专线 · 真人直聊",
            };
            let (prev, ts, unread) = thread_preview(
                home,
                &tid,
                if expired {
                    "会话已过期 · 点右上角「···」重扫续期"
                } else if mode == jianmu::WX_MODE_DIRECT {
                    "已连接 · 真人直聊（图/文件归档本会话）"
                } else if mode == jianmu::WX_MODE_PROXY {
                    "已连接 · 白泽代聊模式"
                } else {
                    "已连接 · 个人助手模式（白泽自动应答）"
                },
            );
            unread_total += unread;
            let mut acc_obj = acc.clone();
            if let Some(m) = acc_obj.as_object_mut() {
                m.insert("alias".into(), json!(alias));
                m.insert("mode".into(), json!(mode));
                m.insert("note".into(), json!(note));
                m.insert("has_custom".into(), json!(has_custom));
            }
            enriched_wx.push(acc_obj);

            dynamic_threads.push((
                ts,
                json!({
                    "id": tid,
                    "title": alias,
                    "subtitle": if expired { "微信专线 · 会话已过期（需重扫）" } else { mode_sub },
                    "transport": TRANSPORT_WEIXIN_ILINK,
                    "peer_uri": format!("weixin://{uid}"),
                    "pinned": false,
                    "connected": !expired,
                    "expired": expired,
                    "uid": uid,
                    "mode": mode,
                    "note": note,
                    "has_custom": has_custom,
                    "auto_reply": mode != jianmu::WX_MODE_DIRECT,
                    "preview": prev,
                    "last_ts": ts,
                    "unread": unread,
                }),
            ));
        }
    }

    // 2b. External outbound-WS channels (`wecom`, `feishu`, `dingtalk`)
    for chan_id in ["wecom", "feishu", "dingtalk"] {
        let bots = read_channel_bot_sessions(home, chan_id);
        let bot_connected = !bots.is_empty();
        let desc = jianmu::channel_descriptor_for(chan_id);
        for meta in list_external_channel_chats(home, chan_id) {
            let mode = jianmu::effective_channel_mode(home, &profile, chan_id, &meta.uid, false)
                .to_string();
            let alias = jianmu::effective_channel_alias(home, chan_id, &meta.uid, &meta.uid);
            let mode_sub = match mode.as_str() {
                jianmu::WX_MODE_ASSISTANT => format!("{} · 个人助手（自动应答）", desc.short_name),
                jianmu::WX_MODE_PROXY => format!("{} · 白泽代聊", desc.short_name),
                _ => format!("{} · 本人直聊", desc.short_name),
            };
            let (prev, ts, unread) = thread_preview(home, &meta.thread_id, &mode_sub);
            unread_total += unread;
            dynamic_threads.push((
                ts,
                json!({
                    "id": meta.thread_id,
                    "channel_id": chan_id,
                    "title": alias,
                    "subtitle": mode_sub,
                    "transport": chan_id,
                    "peer_uri": meta.peer_uri,
                    "pinned": false,
                    "connected": bot_connected,
                    "expired": false,
                    "uid": meta.uid,
                    "mode": mode,
                    "note": meta.note,
                    "auto_reply": mode != jianmu::WX_MODE_DIRECT,
                    "preview": prev,
                    "last_ts": ts,
                    "unread": unread,
                }),
            ));
        }
    }

    // 3. External `agent://` peers (`/home/peers/*/peer.toml`)
    let peers = jianmu::list_peers(home);
    for p in &peers {
        let tid = format!("agent:{}", p.id);
        let (prev, ts, unread) = thread_preview(home, &tid, &p.uri);
        unread_total += unread;
        dynamic_threads.push((
            ts,
            json!({
                "id": tid,
                "peer_id": p.id,
                "title": p.name,
                "subtitle": if p.mode == "agent_proxy" { "agent:// · 白泽代聊" } else { "agent:// · 端到端直聊" },
                "transport": TRANSPORT_AGENT_URI,
                "peer_uri": p.uri,
                "mode": p.mode,
                "note": p.note,
                "pinned": false,
                "connected": true,
                "preview": prev,
                "last_ts": ts,
                "unread": unread,
            }),
        ));
    }

    dynamic_threads.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, tv) in dynamic_threads {
        threads.push(tv);
    }

    let photos_count = list_photos(home).len();
    let files_count = list_files(home).len();
    let weixin_active = wx_accounts
        .iter()
        .any(|a| a["connected"].as_bool().unwrap_or(false));

    let nick = if !profile.my_nickname.trim().is_empty() {
        profile.my_nickname.trim().to_string()
    } else if !default_nickname.trim().is_empty() {
        default_nickname.trim().to_string()
    } else {
        "小白泽".to_string()
    };
    let my_base_uri = resolve_my_agent_base_uri(home);
    let my_card_uri = jianmu::build_my_agent_card_uri(&my_base_uri, &nick);

    let default_mode_label = if profile.default_primary_auto_reply {
        jianmu::WX_MODE_PROXY
    } else {
        jianmu::WX_MODE_DIRECT
    };
    let mut channels_json: Vec<Value> = Vec::new();
    for desc in discover_supported_channels(home) {
        let (bot_count, bound_count, active_count, chan_peers) = match desc.id.as_str() {
            "weixin" => {
                let bound = enriched_wx.len();
                let active = enriched_wx
                    .iter()
                    .filter(|a| a["connected"].as_bool().unwrap_or(false))
                    .count();
                let list: Vec<Value> = enriched_wx
                    .iter()
                    .enumerate()
                    .map(|(idx, a)| {
                        let uid = a["uid"].as_str().unwrap_or("");
                        json!({
                            "id": format!("weixin:{uid}"),
                            "uid": uid,
                            "title": a["alias"].as_str().unwrap_or(uid),
                            "mode": a["mode"].as_str().unwrap_or(default_mode_label),
                            "connected": a["connected"].as_bool().unwrap_or(false),
                            "expired": a["expired"].as_bool().unwrap_or(false),
                            "is_primary": idx == 0,
                        })
                    })
                    .collect();
                (bound, bound, active, list)
            }
            "agent" => {
                let list: Vec<Value> = peers
                    .iter()
                    .map(|p| {
                        json!({
                            "id": format!("agent:{}", p.id),
                            "peer_id": p.id,
                            "title": p.name,
                            "uri": p.uri,
                            "mode": p.mode,
                            "connected": true,
                            "expired": false,
                        })
                    })
                    .collect();
                (1, list.len(), list.len(), list)
            }
            other => {
                let (bots_n, _bots, list) = read_generic_channel_peers(home, other, &profile);
                (bots_n, bots_n.max(list.len()), bots_n, list)
            }
        };
        channels_json.push(json!({
            "id": desc.id,
            "name": desc.name,
            "short_name": desc.short_name,
            "badge": desc.badge,
            "color": desc.color,
            "join_kind": desc.join_kind,
            "multi_peer": desc.multi_peer,
            "hint": desc.hint,
            "default_mode": default_mode_label,
            "bot_count": bot_count,
            "bound_count": bound_count,
            "active_count": active_count,
            "peers": chan_peers,
        }));
    }

    // Keep overview payload ultra-compact (< 3 KB): heavy SVG QR payloads are fetched on demand
    // via `jianmu_channel_code` / `jianmu_my_card` / `jianmu_qr_state` so V8 never stalls parsing SVGs.
    json!({
        "threads": threads,
        "channels": channels_json,
        "weixin_bound": weixin_active,
        "weixin_accounts": enriched_wx,
        "auto_reply": profile.default_primary_auto_reply,
        "notify_sound": profile.notify_sound,
        "unread_total": unread_total,
        "peers_count": peers.len(),
        "my_card": {
            "nickname": nick,
            "uri": my_base_uri,
            "card_uri": my_card_uri,
        },
        "counts": {
            "photos": photos_count,
            "files": files_count,
        }
    })
}

/// On-demand SVG QR business card for this device (`agent://...`).
pub fn jianmu_my_card(home: &Path, default_nickname: &str) -> Value {
    let profile = jianmu::read_profile(home);
    let nick = if !profile.my_nickname.trim().is_empty() {
        profile.my_nickname.trim().to_string()
    } else if !default_nickname.trim().is_empty() {
        default_nickname.trim().to_string()
    } else {
        "小白泽".to_string()
    };
    let my_base_uri = resolve_my_agent_base_uri(home);
    let my_card_uri = jianmu::build_my_agent_card_uri(&my_base_uri, &nick);
    let svg = jianmu::render_qr_svg(&my_card_uri, 480);
    json!({
        "nickname": nick,
        "uri": my_base_uri,
        "card_uri": my_card_uri,
        "svg": svg,
    })
}

/// Generalized multi-channel QR code provider: N supported channels => N join QR codes.
/// - `channel_id == "agent"`: instant static `agent://` identity QR.
/// - `join_kind == "qr_login"` (e.g. `weixin`, future `dingtalk`/`feishu`): starts or polls
///   `aginx-channels login <channel_id> --qr-state <path>`.
/// - `join_kind == "static_qr"` (e.g. future `telegram` with `join_uri` in `channel.toml`):
///   renders SVG QR directly from its invite URI.
pub fn jianmu_channel_code(
    home: &Path,
    default_nickname: &str,
    channel_id: &str,
    start_login: bool,
) -> Result<Value, String> {
    let cid = channel_id.trim().to_ascii_lowercase();
    if cid.is_empty() || cid.contains('/') || cid.contains("..") {
        return Err("无效渠道标识".into());
    }
    let catalog = discover_supported_channels(home);
    let desc = catalog
        .into_iter()
        .find(|c| c.id == cid)
        .ok_or_else(|| format!("系统暂未支持渠道：{cid}"))?;
    let profile = jianmu::read_profile(home);
    let default_mode = if profile.default_primary_auto_reply {
        jianmu::WX_MODE_PROXY
    } else {
        jianmu::WX_MODE_DIRECT
    };

    if desc.id == "agent" {
        let card = jianmu_my_card(home, default_nickname);
        return Ok(json!({
            "ok": true,
            "channel_id": desc.id,
            "name": desc.name,
            "short_name": desc.short_name,
            "color": desc.color,
            "join_kind": desc.join_kind,
            "status": "qr",
            "svg": card["svg"],
            "uri": card["uri"],
            "card_uri": card["card_uri"],
            "nickname": card["nickname"],
            "hint": desc.hint,
            "default_mode": default_mode,
        }));
    }

    if desc.join_kind == "static_qr" {
        if let Some(uri) = read_channel_toml_join_uri(home, &desc.id) {
            let svg = jianmu::render_qr_svg(&uri, 480);
            return Ok(json!({
                "ok": true,
                "channel_id": desc.id,
                "name": desc.name,
                "short_name": desc.short_name,
                "color": desc.color,
                "join_kind": desc.join_kind,
                "status": "qr",
                "svg": svg,
                "uri": uri,
                "hint": desc.hint,
                "default_mode": default_mode,
            }));
        }
        return Ok(json!({
            "ok": true,
            "channel_id": desc.id,
            "name": desc.name,
            "short_name": desc.short_name,
            "color": desc.color,
            "join_kind": desc.join_kind,
            "status": "error",
            "message": format!("请先在 /home/channels/{}/channel.toml 配置 join_uri", desc.id),
            "hint": desc.hint,
            "default_mode": default_mode,
        }));
    }

    if start_login {
        start_channel_qr_login(&desc.id)?;
        return Ok(json!({
            "ok": true,
            "channel_id": desc.id,
            "name": desc.name,
            "short_name": desc.short_name,
            "color": desc.color,
            "join_kind": desc.join_kind,
            "status": "starting",
            "hint": desc.hint,
            "default_mode": default_mode,
        }));
    }

    let st = read_login_state_for(&desc.id);
    Ok(json!({
        "ok": true,
        "channel_id": desc.id,
        "name": desc.name,
        "short_name": desc.short_name,
        "color": desc.color,
        "join_kind": desc.join_kind,
        "status": st.get("status").and_then(|v| v.as_str()).unwrap_or("idle"),
        "svg": st.get("svg").cloned().unwrap_or(Value::Null),
        "url": st.get("url").cloned().unwrap_or(Value::Null),
        "uid": st.get("uid").cloned().unwrap_or(Value::Null),
        "message": st.get("message").cloned().unwrap_or(Value::Null),
        "hint": desc.hint,
        "default_mode": default_mode,
    }))
}

/// On-demand WeChat iLink QR login state (including SVG) polled only while QR modal is open.
pub fn jianmu_qr_state() -> Value {
    read_login_state()
}

/// Fast unread count & latest external inbound message check for Home badge + wake/chime.
pub fn unread_and_latest_external(home: &Path) -> (usize, Option<JianmuMessage>) {
    let _ = jianmu::migrate_legacy_channels_jianmu(home);
    jianmu::scan_all_chats_unread_and_latest_external(home)
}

/// Check if a decoded QR payload is an `agent://` friend card.
pub fn is_agent_peer_qr(raw: &str) -> bool {
    jianmu::parse_agent_peer_qr(raw).is_some()
}

/// Add an `agent://` friend directly from a scanned QR payload (zero typing).
pub fn add_peer_from_qr(home: &Path, raw: &str) -> Result<jianmu::PeerEntry, String> {
    let (uri, name, parsed_mode) = jianmu::parse_agent_peer_qr(raw)
        .ok_or_else(|| "二维码不是有效的 agent:// 白泽名片".to_string())?;
    let explicit_mode = raw.contains("mode=direct") || raw.contains("mode=agent_proxy");
    let effective_mode = if explicit_mode {
        parsed_mode
    } else if jianmu::read_profile(home).default_primary_auto_reply {
        "agent_proxy".to_string()
    } else {
        "direct".to_string()
    };
    jianmu::add_peer(home, &name, &uri, &effective_mode, "扫码添加")
}

pub fn set_peer_mode_rpc(home: &Path, id: &str, mode: &str) -> Result<Value, String> {
    let entry = jianmu::update_peer_mode(home, id, mode)?;
    Ok(json!({ "ok": true, "peer": entry }))
}

/// Play a soft, pleasant two-tone jade notification chime (880Hz -> 1175Hz, ~180ms) via `/bin/snd-play`.
/// Non-blocking fire-and-forget on a background thread; silently no-ops if audio hardware is absent.
pub fn play_notify_chime() {
    if !Path::new("/bin/snd-play").is_file() {
        return;
    }
    std::thread::spawn(|| {
        let Ok(dev) = hwd::from_path(&hwd::default_path()) else {
            return;
        };
        let rate = dev.audio.rate.max(16_000) as usize;
        let chans = dev.audio.playback_channels.max(1) as usize;
        let dup_mono = dev.quirks.playback_dup_mono;
        let dur_ms = 180usize;
        let total_frames = rate * dur_ms / 1000;
        let mut pcm = Vec::with_capacity(total_frames * chans * 2);
        let split = total_frames * 45 / 100;
        for i in 0..total_frames {
            let t = i as f32 / rate as f32;
            let (freq, local_pos, local_len) = if i < split {
                (880.0f32, i as f32, split as f32)
            } else {
                (1174.66f32, (i - split) as f32, (total_frames - split) as f32)
            };
            // Smooth raised-cosine attack + exponential decay for gentle glass-chime timbre
            let env = (local_pos / (rate as f32 * 0.008)).min(1.0)
                * (-3.8f32 * (local_pos / local_len.max(1.0))).exp();
            let s = (2.0 * std::f32::consts::PI * freq * t).sin() * env * 9000.0;
            let sample = (s.clamp(-32767.0, 32767.0)) as i16;
            let bytes = sample.to_le_bytes();
            if dup_mono || chans == 1 {
                for _ in 0..chans {
                    pcm.extend_from_slice(&bytes);
                }
            } else {
                pcm.extend_from_slice(&bytes);
                for _ in 1..chans {
                    pcm.extend_from_slice(&bytes);
                }
            }
        }
        let raw_path = "/tmp/aginx-jianmu-chime.raw";
        if fs::write(raw_path, &pcm).is_err() {
            return;
        }
        let vol = dev.audio.volume_min.max(55).min(80).to_string();
        let _ = Command::new("/bin/snd-play")
            .args([
                dev.audio.playback_pcm.as_str(),
                raw_path,
                &rate.to_string(),
                &chans.to_string(),
                &vol,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

pub fn jianmu_messages_json(home: &Path, thread_id: &str, limit: usize) -> Value {
    let _ = jianmu::migrate_legacy_channels_jianmu(home);
    let msgs = jianmu::read_chat_messages(home, thread_id, limit.clamp(1, 200));
    let items: Vec<Value> = msgs
        .into_iter()
        .map(|m| {
            let exists = m
                .saved_path
                .as_deref()
                .map(|p| Path::new(p).is_file())
                .unwrap_or(false);
            json!({
                "id": m.id,
                "thread_id": m.thread_id,
                "transport": m.transport,
                "peer_uri": m.peer_uri,
                "direction": m.direction,
                "sender": m.sender,
                "ts": m.ts,
                "kind": m.kind,
                "text": m.text,
                "saved_path": m.saved_path,
                "filename": m.filename,
                "size": m.size,
                "file_exists": exists,
            })
        })
        .collect();
    json!({
        "thread_id": thread_id,
        "messages": items,
    })
}

/// Start channel QR login (`weixin`, future `dingtalk`/`feishu`, etc.) in the background,
/// publishing live SVG QR state to `/run/aginx-channels/login*.json`.
pub fn start_channel_qr_login(channel_id: &str) -> Result<Value, String> {
    let cid = channel_id.trim().to_ascii_lowercase();
    if cid.is_empty()
        || !cid
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return Err("无效渠道名".into());
    }
    let state_path = channel_qr_state_path(&cid);
    if let Ok(mut guard) = LOGIN_CHILD.lock() {
        if let Some(mut old) = guard.take() {
            let _ = old.kill();
            let _ = old.wait();
        }
        let state_p = Path::new(&state_path);
        if let Some(parent) = state_p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::remove_file(state_p);
        let child = Command::new("/var/bin/aginx-channels")
            .args(["login", &cid, "--qr-state", &state_path])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("启动 {cid} 扫码失败：{e}"))?;
        *guard = Some(child);
    }
    Ok(json!({ "ok": true, "channel_id": cid, "status": "starting" }))
}

/// Start WeChat iLink QR login in the background, publishing live SVG QR state to `JIANMU_QR_STATE_PATH`.
pub fn start_weixin_qr_login() -> Result<Value, String> {
    start_channel_qr_login("weixin")
}

/// Send a message or media attachment over `self:baize`, `weixin:<uid>`, or `agent:<peer_id>`.
/// Intended to run on a background worker thread so the UI never blocks.
pub fn jianmu_send_blocking(
    home: &Path,
    agent_sock: &Path,
    thread_id: &str,
    text: &str,
    media_path: Option<&str>,
    kind_hint: Option<&str>,
) -> Result<Value, String> {
    let text = text.trim();
    let media_checked = match media_path.map(str::trim).filter(|s| !s.is_empty()) {
        Some(mp) => Some(resolve_jailed_file(home, mp, true, true, true)?),
        None => None,
    };
    if text.is_empty() && media_checked.is_none() {
        return Err("发送内容不能为空".into());
    }

    let (msg_kind, fname, fsize, saved_str) = if let Some(ref p) = media_checked {
        let orig_name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".into());
        let size = fs::metadata(p).ok().map(|m| m.len());
        let k = match kind_hint {
            Some("image") => "image",
            Some("file") => "file",
            _ if is_image_filename(&orig_name) => "image",
            _ => "file",
        };
        // Archive an isolated copy inside this chat's `{Image,File}/YYYY-MM/` if sending from
        // `/home/photos`, `/home/files`, or another chat so this chat's "聊天图片与文件" stays
        // self-contained and clearing chat never touches `/home/photos` or `/home/files`.
        let chat_root = jianmu::chat_dir(home, thread_id);
        let already_in_chat = fs::canonicalize(&chat_root)
            .map(|c| p.starts_with(&c))
            .unwrap_or(false);
        let (archived_path, archived_name) = if already_in_chat {
            (p.clone(), orig_name)
        } else if let Ok(bytes) = fs::read(p) {
            if k == "image" {
                jianmu::save_chat_image(home, thread_id, "sent", &bytes)
                    .unwrap_or_else(|_| (p.clone(), orig_name.clone()))
            } else {
                jianmu::save_chat_file(home, thread_id, &orig_name, &bytes)
                    .unwrap_or_else(|_| (p.clone(), orig_name.clone()))
            }
        } else {
            (p.clone(), orig_name)
        };
        (
            k.to_string(),
            Some(archived_name),
            size,
            Some(archived_path.to_string_lossy().to_string()),
        )
    } else {
        ("text".to_string(), None, None, None)
    };

    if thread_id == THREAD_SELF_BAIZE {
        let out_msg = JianmuMessage {
            id: jianmu::new_msg_id(),
            thread_id: THREAD_SELF_BAIZE.into(),
            transport: TRANSPORT_LOCAL_AGENT.into(),
            peer_uri: "local://baize".into(),
            direction: "out".into(),
            sender: "我".into(),
            ts: jianmu::now_unix_secs(),
            kind: msg_kind.clone(),
            text: text.to_string(),
            saved_path: saved_str.clone(),
            filename: fname.clone(),
            size: fsize,
        };
        let _ = jianmu::append_message(home, &out_msg);

        let agent_prompt = if let Some(ref sp) = saved_str {
            let tag = if msg_kind == "image" { "照片" } else { "文件" };
            if text.is_empty() {
                format!("用户在建木中向你发送了本地{tag}：{sp}。请结合路径与文件信息进行查看、分析或询问下一步需要如何处理。")
            } else {
                format!("[用户在建木中附加了本地{tag}：{sp}]\n{text}")
            }
        } else {
            text.to_string()
        };

        let reply_res = send_agent_prompt(
            agent_sock,
            "system",
            "jianmu-self",
            &agent_prompt,
            Duration::from_secs(150),
            |_| {},
        );
        match reply_res {
            Ok(done) => {
                let rep_msg = JianmuMessage {
                    id: jianmu::new_msg_id(),
                    thread_id: THREAD_SELF_BAIZE.into(),
                    transport: TRANSPORT_LOCAL_AGENT.into(),
                    peer_uri: "local://baize".into(),
                    direction: "in".into(),
                    sender: "白泽".into(),
                    ts: jianmu::now_unix_secs(),
                    kind: "text".into(),
                    text: done.reply.clone(),
                    saved_path: None,
                    filename: None,
                    size: None,
                };
                let _ = jianmu::append_message(home, &rep_msg);
                Ok(json!({ "ok": true, "reply": done.reply, "ui_reloaded": done.ui_reloaded }))
            }
            Err(e) => {
                let err_msg = JianmuMessage {
                    id: jianmu::new_msg_id(),
                    thread_id: THREAD_SELF_BAIZE.into(),
                    transport: TRANSPORT_LOCAL_AGENT.into(),
                    peer_uri: "local://baize".into(),
                    direction: "in".into(),
                    sender: "白泽".into(),
                    ts: jianmu::now_unix_secs(),
                    kind: "text".into(),
                    text: format!("（本机内核暂未响应：{e}）"),
                    saved_path: None,
                    filename: None,
                    size: None,
                };
                let _ = jianmu::append_message(home, &err_msg);
                Err(e)
            }
        }
    } else if let Some(uid) = thread_id.strip_prefix("weixin:") {
        if uid.is_empty() || uid == "unbound" {
            return Err("微信 iLink 尚未绑定，请先扫码绑定".into());
        }
        if let Some(ref p) = media_checked {
            let flag = if msg_kind == "image" { "--image" } else { "--file" };
            let out = Command::new("/var/bin/aginx-channels")
                .args(["send", "weixin", uid, flag, &p.to_string_lossy()])
                .output()
                .map_err(|e| format!("调用 aginx-channels 失败：{e}"))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return Err(if err.is_empty() {
                    "微信媒体发送失败".into()
                } else {
                    err
                });
            }
            let _ = jianmu::append_message(
                home,
                &JianmuMessage {
                    id: jianmu::new_msg_id(),
                    thread_id: thread_id.to_string(),
                    transport: TRANSPORT_WEIXIN_ILINK.into(),
                    peer_uri: format!("weixin://{uid}"),
                    direction: "out".into(),
                    sender: "我 (本机)".into(),
                    ts: jianmu::now_unix_secs(),
                    kind: msg_kind,
                    text: String::new(),
                    saved_path: saved_str,
                    filename: fname,
                    size: fsize,
                },
            );
        }
        if !text.is_empty() {
            let out = Command::new("/var/bin/aginx-channels")
                .args(["send", "weixin", uid, text])
                .output()
                .map_err(|e| format!("调用 aginx-channels 失败：{e}"))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return Err(if err.is_empty() {
                    "微信消息发送失败".into()
                } else {
                    err
                });
            }
            let _ = jianmu::append_message(
                home,
                &JianmuMessage {
                    id: jianmu::new_msg_id(),
                    thread_id: thread_id.to_string(),
                    transport: TRANSPORT_WEIXIN_ILINK.into(),
                    peer_uri: format!("weixin://{uid}"),
                    direction: "out".into(),
                    sender: "我 (本机)".into(),
                    ts: jianmu::now_unix_secs(),
                    kind: "text".into(),
                    text: text.to_string(),
                    saved_path: None,
                    filename: None,
                    size: None,
                },
            );
        }
        Ok(json!({ "ok": true }))
    } else if let Some((chan_id, uid)) = thread_id
        .split_once(':')
        .filter(|(c, u)| matches!(*c, "wecom" | "feishu" | "dingtalk") && !u.trim().is_empty())
    {
        if text.is_empty() {
            return Err(format!("{chan_id} 暂仅支持发送文字回复"));
        }
        let meta = jianmu::read_chat_meta(home, thread_id);
        let peer_uri = if meta.peer_uri.trim().is_empty() {
            format!("{chan_id}://{uid}")
        } else {
            meta.peer_uri.clone()
        };
        let bot_id = peer_uri
            .strip_prefix(&format!("{chan_id}://"))
            .and_then(|rest| rest.split_once('/'))
            .map(|(b, _)| b.to_string())
            .filter(|b| !b.is_empty());

        let mut cmd = Command::new("/var/bin/aginx-channels");
        cmd.args(["send", chan_id, uid]);
        if let Some(ref bid) = bot_id {
            cmd.args(["--bot", bid]);
        }
        cmd.arg(text);
        let out = cmd
            .output()
            .map_err(|e| format!("调用 aginx-channels 失败：{e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                format!("{chan_id} 消息发送失败")
            } else {
                err
            });
        }
        let _ = jianmu::append_message(
            home,
            &JianmuMessage {
                id: jianmu::new_msg_id(),
                thread_id: thread_id.to_string(),
                transport: chan_id.to_string(),
                peer_uri,
                direction: "out".into(),
                sender: "我 (本机)".into(),
                ts: jianmu::now_unix_secs(),
                kind: "text".into(),
                text: text.to_string(),
                saved_path: None,
                filename: None,
                size: None,
            },
        );
        Ok(json!({ "ok": true }))
    } else if let Some(peer_id) = thread_id.strip_prefix("agent:") {
        let peer = jianmu::list_peers(home)
            .into_iter()
            .find(|p| p.id == peer_id)
            .ok_or_else(|| format!("未找到 agent:// 联系人：{peer_id}"))?;
        let _ = jianmu::append_message(
            home,
            &JianmuMessage {
                id: jianmu::new_msg_id(),
                thread_id: thread_id.to_string(),
                transport: TRANSPORT_AGENT_URI.into(),
                peer_uri: peer.uri.clone(),
                direction: "out".into(),
                sender: "我".into(),
                ts: jianmu::now_unix_secs(),
                kind: msg_kind,
                text: text.to_string(),
                saved_path: saved_str,
                filename: fname,
                size: fsize,
            },
        );
        // Attempt `agc` delivery when installed; otherwise keep honest local record ready for peer relay.
        let agc_bin = Path::new("/var/bin/agc");
        if agc_bin.is_file() && !text.is_empty() {
            match Command::new(agc_bin).args(["send", &peer.uri, text]).output() {
                Ok(out) if out.status.success() => {
                    let rep = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !rep.is_empty() {
                        let _ = jianmu::append_message(
                            home,
                            &JianmuMessage {
                                id: jianmu::new_msg_id(),
                                thread_id: thread_id.to_string(),
                                transport: TRANSPORT_AGENT_URI.into(),
                                peer_uri: peer.uri.clone(),
                                direction: "in".into(),
                                sender: peer.name,
                                ts: jianmu::now_unix_secs(),
                                kind: "text".into(),
                                text: rep.clone(),
                                saved_path: None,
                                filename: None,
                                size: None,
                            },
                        );
                    }
                    return Ok(json!({ "ok": true, "delivered": true }));
                }
                Ok(out) => {
                    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    let _ = jianmu::append_message(
                        home,
                        &JianmuMessage {
                            id: jianmu::new_msg_id(),
                            thread_id: thread_id.to_string(),
                            transport: TRANSPORT_AGENT_URI.into(),
                            peer_uri: peer.uri.clone(),
                            direction: "in".into(),
                            sender: "建木系统".into(),
                            ts: jianmu::now_unix_secs(),
                            kind: "text".into(),
                            text: format!("（agent:// 投递未达：{}）", if err.is_empty() { "对端离线或未鉴权" } else { &err }),
                            saved_path: None,
                            filename: None,
                            size: None,
                        },
                    );
                    return Ok(json!({ "ok": true, "delivered": false }));
                }
                Err(_) => {}
            }
        }
        let _ = jianmu::append_message(
            home,
            &JianmuMessage {
                id: jianmu::new_msg_id(),
                thread_id: thread_id.to_string(),
                transport: TRANSPORT_AGENT_URI.into(),
                peer_uri: peer.uri,
                direction: "in".into(),
                sender: "建木系统".into(),
                ts: jianmu::now_unix_secs(),
                kind: "text".into(),
                text: "（已记入建木账本；配置对端 relay 信任后将通过 agent:// 自动直达对方白泽）".into(),
                saved_path: None,
                filename: None,
                size: None,
            },
        );
        Ok(json!({ "ok": true, "delivered": false }))
    } else {
        Err(format!("未知会话：{thread_id}"))
    }
}

pub fn set_auto_reply(home: &Path, enabled: bool) -> Result<Value, String> {
    let mut profile = jianmu::read_profile(home);
    profile.default_primary_auto_reply = enabled;
    jianmu::write_profile(home, &profile)?;
    Ok(json!({ "ok": true, "weixin_auto_reply": enabled }))
}

pub fn set_channel_contact_rpc(
    home: &Path,
    channel_id: &str,
    uid: &str,
    alias: &str,
    mode: &str,
    note: &str,
) -> Result<Value, String> {
    let cid = if channel_id.trim().is_empty() {
        "weixin"
    } else {
        channel_id.trim()
    };
    let meta = jianmu::set_channel_contact(home, cid, uid, alias, mode, note)?;
    Ok(json!({ "ok": true, "channel_id": cid, "uid": uid.trim(), "contact": meta }))
}

pub fn remove_channel_contact_rpc(
    home: &Path,
    channel_id: &str,
    uid: &str,
) -> Result<Value, String> {
    let cid = if channel_id.trim().is_empty() {
        "weixin"
    } else {
        channel_id.trim()
    };
    let uid = uid.trim();
    if uid.is_empty() || uid == "." || uid == ".." || uid.contains('/') || uid.contains('\\') {
        return Err("无效联系人标识".into());
    }
    if cid == "weixin" {
        let session_file = home.join("channels/weixin/senders").join(uid).join("session.json");
        if session_file.is_file() {
            let _ = fs::remove_file(&session_file);
        }
    }
    jianmu::delete_chat_dir(home, &format!("{cid}:{uid}"))?;
    Ok(json!({ "ok": true, "channel_id": cid, "removed": uid }))
}

pub fn mark_read_rpc(home: &Path, thread_id: &str) -> Result<Value, String> {
    let tid = thread_id.trim();
    if tid.is_empty() {
        return Err("无效会话 ID".into());
    }
    let latest_ts = jianmu::read_chat_messages(home, tid, 1)
        .last()
        .map(|m| m.ts)
        .unwrap_or(0);
    let ts = jianmu::mark_thread_read(home, tid, latest_ts)?;
    Ok(json!({ "ok": true, "thread_id": tid, "ts": ts }))
}

pub fn set_profile_rpc(
    home: &Path,
    nickname: Option<&str>,
    notify_sound: Option<bool>,
) -> Result<Value, String> {
    let mut profile = jianmu::read_profile(home);
    if let Some(n) = nickname {
        profile.my_nickname = n.trim().chars().take(24).collect();
    }
    if let Some(snd) = notify_sound {
        profile.notify_sound = snd;
    }
    jianmu::write_profile(home, &profile)?;
    Ok(json!({
        "ok": true,
        "my_nickname": profile.my_nickname,
        "notify_sound": profile.notify_sound,
    }))
}

/// Explicitly export ("保存到相册") a jailed chat image into `/home/photos/`.
pub fn save_to_photos_rpc(home: &Path, raw_path: &str) -> Result<Value, String> {
    let target = resolve_jailed_file(home, raw_path, true, true, true)?;
    let (dest, name) = jianmu::copy_to_system_photos(home, &target)?;
    Ok(json!({
        "ok": true,
        "name": name,
        "path": dest.to_string_lossy(),
    }))
}

/// Explicitly export ("另存到文件") a jailed chat file into `/home/files/`.
pub fn save_to_files_rpc(home: &Path, raw_path: &str) -> Result<Value, String> {
    let target = resolve_jailed_file(home, raw_path, true, true, true)?;
    let (dest, name) = jianmu::copy_to_system_files(home, &target)?;
    Ok(json!({
        "ok": true,
        "name": name,
        "path": dest.to_string_lossy(),
    }))
}

/// List all images & files archived inside one chat's `Image/` + `File/` folders (WeChat style).
pub fn chat_media_rpc(home: &Path, thread_id: &str) -> Value {
    let items = jianmu::list_chat_media(home, thread_id);
    json!({
        "thread_id": thread_id,
        "items": items,
    })
}

/// Clear chat messages & per-chat media for one thread (never touches `/home/photos` or `/home/files`).
pub fn clear_chat_rpc(home: &Path, thread_id: &str) -> Result<Value, String> {
    let tid = thread_id.trim();
    if tid.is_empty() {
        return Err("无效会话 ID".into());
    }
    jianmu::clear_chat_history(home, tid)?;
    Ok(json!({ "ok": true, "thread_id": tid }))
}

/// Ask local `aginx-agent` to draft ONE concise, natural reply based on recent chat messages
/// for the human to review/edit in the composer (never auto-sent).
pub fn draft_reply_blocking(
    home: &Path,
    agent_sock: &Path,
    thread_id: &str,
) -> Result<Value, String> {
    let recent = jianmu::read_chat_messages(home, thread_id, 8);
    if recent.is_empty() {
        return Err("当前会话暂无聊天记录，无法拟稿".into());
    }
    let mut transcript = String::new();
    for m in &recent {
        let who = if m.direction == "out" {
            "我"
        } else {
            m.sender.as_str()
        };
        let body = if !m.text.trim().is_empty() {
            m.text.trim().to_string()
        } else if let Some(ref f) = m.filename {
            format!("[{} {}]", m.kind, f)
        } else {
            format!("[{}]", m.kind)
        };
        transcript.push_str(&format!("{who}: {body}\n"));
    }
    let prompt = format!(
        "以下是用户和微信/建木好友最近的对话，请帮用户拟一条简短、自然、得体的回复草稿。要求：只输出回复正文，不要解释、不要引号、不要前缀。\n\n{transcript}"
    );
    let done = send_agent_prompt(
        agent_sock,
        "system",
        "jianmu-draft",
        &prompt,
        Duration::from_secs(60),
        |_| {},
    )?;
    Ok(json!({ "ok": true, "draft": done.reply.trim() }))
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
        if name.starts_with('.') || !is_image_filename(&name) {
            continue;
        }
        let size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        let mtime = file_mtime_secs(&p);
        let source = if name.starts_with("cam_") || name.starts_with("IMG_") {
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
    let md = fs::metadata(&target).map_err(|e| format!("读取元数据失败：{e}"))?;
    if md.len() > MAX_MEDIA_READ_BYTES {
        return Err(format!("图片过大（超过 {} MB）", MAX_MEDIA_READ_BYTES / 1024 / 1024));
    }
    let orig_bytes = fs::read(&target).map_err(|e| format!("读取图片失败：{e}"))?;
    let cap_dim = max_dim.filter(|&d| d >= 64).unwrap_or(960).clamp(120, 1440);
    // For fullscreen viewer requests (cap_dim >= 960, non-square), fit into the 1080x1800
    // portrait display box so 3:4 phone photos keep full 1080px screen width instead of
    // shrinking to 710x946 inside a 1080x1080 square box.
    let (max_w, max_h) = if crop_square {
        (cap_dim, cap_dim)
    } else if cap_dim >= 960 {
        (cap_dim.min(1080), 1800)
    } else {
        (cap_dim, cap_dim)
    };
    let (bytes, mime, img_w, img_h) = if crop_square || orig_bytes.len() > 24 * 1024 {
        let q = if cap_dim <= 520 { 78 } else { 85 };
        match aginx_img::encode_jpeg_thumb_sized(&orig_bytes, max_w, max_h, q, crop_square) {
            Some(t) if !t.bytes.is_empty() && (crop_square || t.bytes.len() <= orig_bytes.len()) => {
                (t.bytes, "image/jpeg", t.w, t.h)
            }
            Some(t) => {
                let ext = jianmu::detect_image_ext(&orig_bytes);
                let m = match ext {
                    "png" => "image/png",
                    "webp" => "image/webp",
                    "gif" => "image/gif",
                    _ => "image/jpeg",
                };
                (orig_bytes, m, t.w, t.h)
            }
            None => {
                let ext = jianmu::detect_image_ext(&orig_bytes);
                let m = match ext {
                    "png" => "image/png",
                    "webp" => "image/webp",
                    "gif" => "image/gif",
                    _ => "image/jpeg",
                };
                (orig_bytes, m, 0, 0)
            }
        }
    } else {
        let (dw, dh) = aginx_img::decode_scaled(&orig_bytes, 4096, 4096)
            .map(|b| (b.w, b.h))
            .unwrap_or((0, 0));
        let ext = jianmu::detect_image_ext(&orig_bytes);
        let m = match ext {
            "png" => "image/png",
            "webp" => "image/webp",
            "gif" => "image/gif",
            _ => "image/jpeg",
        };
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
        let img = read_media_data_url(home, raw_path, Some(1080), false)?;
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

/// Stop any active in-app camera stream cleanly (`SIGTERM` + grace) so camera hardware
/// is unconditionally released when leaving `app-camera`.
pub fn camera_stop() {
    if let Ok(mut guard) = CAMERA_CHILD.lock() {
        if let Some(mut child) = guard.take() {
            let pid = child.id() as i32;
            if unsafe { libc::kill(pid, libc::SIGTERM) } == 0 {
                let deadline = std::time::Instant::now() + Duration::from_millis(1500);
                while std::time::Instant::now() < deadline {
                    match child.try_wait() {
                        Ok(Some(_)) => break,
                        Ok(None) => std::thread::sleep(Duration::from_millis(60)),
                        Err(_) => break,
                    }
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    let _ = fs::remove_file(CAMERA_PREVIEW_JPG);
    let _ = fs::remove_file(CAMERA_CAPTURE_JPG);
    let _ = fs::remove_file(CAMERA_AF_STATE);
    let _ = fs::remove_file(CAMERA_AF_ROI);
}

/// Build the per-lens argv for `/usr/bin/aginx-cam-shot` in the built-in Camera app.
/// - `"rear"`: slot 0 IMX363 `--slowrear` (true 30fps, 1.5x brighter CIT, 0 congestion) + CAF/tap-AF
/// - `"uw"`: slot 1 IMX481 fixed-focus ultrawide (NO `--af-scan`, 0 CCI NACKs)
/// - `"front"`: slot 2 IMX355 selfie (`--rot 270 --mirror`, NO `--af-scan`)
pub(crate) fn camera_spawn_args(lens: &str) -> (&'static str, Vec<&'static str>) {
    let norm = match lens.trim() {
        "uw" => "uw",
        "front" => "front",
        _ => "rear",
    };
    let mut args = vec!["--stream"];
    match norm {
        "uw" => {
            args.extend_from_slice(&["--uw", "--rot", "90"]);
        }
        "front" => {
            args.extend_from_slice(&["--front", "--rot", "270", "--mirror"]);
        }
        _ => {
            args.extend_from_slice(&[
                "--rear",
                "--slowrear",
                "--rot",
                "90",
                "--af-scan",
                "--af-grace",
                "6",
                "--af-state",
                CAMERA_AF_STATE,
                "--af-roi",
                CAMERA_AF_ROI,
            ]);
        }
    }
    args.extend_from_slice(&[
        "--forever",
        "--aec",
        "--jpeg",
        "--jpeg-every-ms",
        "180",
        "--preview",
        "720",
        "--vf-window",
        "4",
        "--nr",
        "3:3:2:2",
        "--aspect",
        "1080:1440",
        "--jpeg-out",
        CAMERA_PREVIEW_JPG,
        "--capture-out",
        CAMERA_CAPTURE_JPG,
        "--quiet",
    ]);
    (norm, args)
}

/// Start live camera preview stream (`lens`: `"rear"`, `"uw"`, or `"front"`) via `/usr/bin/aginx-cam-shot`.
pub fn camera_start(lens: &str) -> Result<Value, String> {
    camera_stop();
    let (norm, args) = camera_spawn_args(lens);
    let preview_p = Path::new(CAMERA_PREVIEW_JPG);
    if let Some(parent) = preview_p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if norm != "rear" {
        let _ = fs::write(CAMERA_AF_STATE, "fixed\n");
    }
    let log_file = fs::File::create(CAMERA_LOG_PATH).ok();
    let stdout_cfg = log_file
        .as_ref()
        .and_then(|f| f.try_clone().ok())
        .map_or_else(Stdio::null, Stdio::from);
    let stderr_cfg = log_file.map_or_else(Stdio::null, Stdio::from);

    let mut cmd = Command::new("/usr/bin/aginx-cam-shot");
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(stdout_cfg)
        .stderr(stderr_cfg);
    let child = cmd.spawn().map_err(|e| format!("启动相机失败：{e}"))?;
    if let Ok(mut guard) = CAMERA_CHILD.lock() {
        *guard = Some(child);
    }
    Ok(json!({ "ok": true, "lens": norm }))
}

/// Trigger instant tap-to-focus (`SIGUSR1`) on the active camera process (rear main AF).
/// Optional `(nx, ny)` in `[0..1]` writes a normalized portrait screen ROI to `CAMERA_AF_ROI`.
pub fn camera_focus(nx: Option<f64>, ny: Option<f64>) -> Result<Value, String> {
    if let (Some(x), Some(y)) = (nx, ny) {
        if x.is_finite() && y.is_finite() {
            let cx = x.clamp(0.1, 0.9);
            let cy = y.clamp(0.1, 0.9);
            let _ = fs::write(CAMERA_AF_ROI, format!("{cx:.3} {cy:.3}\n"));
        }
    } else {
        let _ = fs::remove_file(CAMERA_AF_ROI);
    }
    if let Ok(guard) = CAMERA_CHILD.lock() {
        if let Some(child) = guard.as_ref() {
            let pid = child.id() as i32;
            unsafe {
                libc::kill(pid, libc::SIGUSR1);
            }
            return Ok(json!({ "ok": true }));
        }
    }
    Err("相机未运行".into())
}

fn file_mtime_ms(p: &Path) -> u64 {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Read the latest preview JPEG frame if newer than `since_ms`, plus live AF status.
pub fn camera_frame(since_ms: u64) -> Value {
    let af_state = fs::read_to_string(CAMERA_AF_STATE)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let p = Path::new(CAMERA_PREVIEW_JPG);
    let mtime_ms = file_mtime_ms(p);
    if mtime_ms == 0 || mtime_ms <= since_ms {
        return json!({ "changed": false, "ts_ms": mtime_ms, "af_state": af_state });
    }
    let Ok(bytes) = fs::read(p) else {
        return json!({ "changed": false, "ts_ms": since_ms, "af_state": af_state });
    };
    if bytes.len() < 1024 || !bytes.starts_with(&[0xFF, 0xD8]) {
        return json!({ "changed": false, "ts_ms": since_ms, "af_state": af_state });
    }
    let b64 = jianmu::base64_encode(&bytes);
    json!({
        "changed": true,
        "ts_ms": mtime_ms,
        "af_state": af_state,
        "data_url": format!("data:image/jpeg;base64,{b64}"),
    })
}

/// Capture a full-resolution denoised q92 still via `SIGUSR2` -> `/run/aginx-camera/capture.jpg`
/// (with graceful fallback to the live preview JPEG) and save into `/home/photos/cam_<ts>_<seq>.jpg`.
pub fn camera_capture(home: &Path) -> Result<Value, String> {
    let cap_p = Path::new(CAMERA_CAPTURE_JPG);
    let _ = fs::remove_file(cap_p);
    let mut signaled = false;
    if let Ok(guard) = CAMERA_CHILD.lock() {
        if let Some(child) = guard.as_ref() {
            let pid = child.id() as i32;
            if unsafe { libc::kill(pid, libc::SIGUSR2) } == 0 {
                signaled = true;
            }
        }
    }
    let mut hq_bytes: Option<Vec<u8>> = None;
    if signaled {
        let deadline = std::time::Instant::now() + Duration::from_millis(1400);
        while std::time::Instant::now() < deadline {
            if let Ok(b) = fs::read(cap_p) {
                if b.len() >= 1024 && b.starts_with(&[0xFF, 0xD8]) {
                    hq_bytes = Some(b);
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(35));
        }
    }
    let full_res = hq_bytes.is_some();
    let bytes = match hq_bytes {
        Some(b) => b,
        None => {
            let p = Path::new(CAMERA_PREVIEW_JPG);
            let b = fs::read(p).map_err(|_| "相机尚未出图，请稍候一秒再拍".to_string())?;
            if b.len() < 1024 || !b.starts_with(&[0xFF, 0xD8]) {
                return Err("当前帧尚未就绪，请重试".into());
            }
            b
        }
    };
    let (saved_path, filename) = jianmu::save_system_photo(home, "cam", &bytes)?;
    // Keep 100% untouched full-resolution q92 JPEG on disk; emit a crisp portrait-screen
    // preview (<= 1080x1600, q82) + tiny 160x160 square thumbnail so V8 stays well inside
    // its synchronous decode budget when opening the post-capture review sheet.
    let (ui_bytes, ui_w, ui_h) = match aginx_img::encode_jpeg_thumb_sized(&bytes, 1080, 1600, 82, false) {
        Some(t) if !t.bytes.is_empty() => (t.bytes, t.w, t.h),
        _ => (bytes.clone(), 1080, 1440),
    };
    let thumb_url = aginx_img::encode_jpeg_thumb_sized(&bytes, 160, 160, 76, true)
        .map(|t| format!("data:image/jpeg;base64,{}", jianmu::base64_encode(&t.bytes)))
        .unwrap_or_default();
    let b64 = jianmu::base64_encode(&ui_bytes);
    Ok(json!({
        "ok": true,
        "full_res": full_res,
        "name": filename,
        "path": saved_path.to_string_lossy(),
        "size": bytes.len(),
        "width": ui_w,
        "height": ui_h,
        "data_url": format!("data:image/jpeg;base64,{b64}"),
        "thumb_data_url": thumb_url,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(1);

    fn tmp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "baize-jmhost-{}-{}-{}",
            tag,
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(p.join("photos")).unwrap();
        fs::create_dir_all(p.join("files")).unwrap();
        fs::create_dir_all(p.join("knowledge")).unwrap();
        p
    }

    #[test]
    fn system_session_allowlist_blocks_third_party_apps() {
        assert!(is_system_session("home"));
        assert!(is_system_session("app-jianmu"));
        assert!(is_system_session("app-photos"));
        assert!(is_system_session("app-files"));
        assert!(!is_system_session("app-sudoku"));
        assert!(!is_system_session("app-racing"));
        assert!(is_protected_core_app("jianmu"));
        assert!(!is_protected_core_app("sudoku"));
    }

    #[test]
    fn camera_spawn_args_isolates_af_to_rear_and_enables_front_mirror() {
        let (r_lens, r_args) = camera_spawn_args("rear");
        assert_eq!(r_lens, "rear");
        assert!(r_args.contains(&"--slowrear"));
        assert!(r_args.contains(&"--af-scan"));
        assert!(r_args.contains(&"--capture-out"));

        let (u_lens, u_args) = camera_spawn_args("uw");
        assert_eq!(u_lens, "uw");
        assert!(u_args.contains(&"--uw"));
        assert!(!u_args.contains(&"--af-scan"), "UW is fixed-focus and must never run AF");

        let (f_lens, f_args) = camera_spawn_args("front");
        assert_eq!(f_lens, "front");
        assert!(f_args.contains(&"--front"));
        assert!(f_args.contains(&"--mirror"));
        assert!(f_args.contains(&"270"));
        assert!(!f_args.contains(&"--af-scan"), "Front is fixed-focus and must never run AF");
    }

    #[test]
    fn jailed_file_ops_block_escape_and_allow_jianmu_save_as() {
        let h = tmp_home("jail");
        let secret = h.join("knowledge/secret.md");
        fs::write(&secret, "top-secret").unwrap();
        let file = h.join("files/auth.json");
        fs::write(&file, r#"{"token":"ok"}"#).unwrap();
        let photo = h.join("photos/cam_1.png");
        fs::write(&photo, &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0]).unwrap();

        // Chat-local image & file under /home/jianmu/chats/wx-u1/
        let (chat_img, _) = jianmu::save_chat_image(
            &h,
            "weixin:u1",
            "wx",
            &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 9],
        )
        .unwrap();
        let (chat_pdf, _) = jianmu::save_chat_file(&h, "weixin:u1", "plan.pdf", b"%PDF-1.7").unwrap();

        // Negative: escape outside photos/files/chats MUST fail
        assert!(resolve_jailed_file(&h, &secret.to_string_lossy(), true, true, true).is_err());
        assert!(save_to_photos_rpc(&h, &secret.to_string_lossy()).is_err());
        assert!(save_to_files_rpc(&h, &secret.to_string_lossy()).is_err());
        assert!(delete_jailed_file(&h, &secret.to_string_lossy()).is_err());
        // Negative: delete_jailed_file MUST NOT delete files inside /home/jianmu/chats/
        assert!(delete_jailed_file(&h, &chat_pdf.to_string_lossy()).is_err());
        assert!(secret.is_file());
        assert!(chat_pdf.is_file());

        // Positive: preview & media_read work across /home/photos, /home/files, AND /home/jianmu/chats
        assert_eq!(list_files(&h).len(), 1);
        assert_eq!(list_photos(&h).len(), 1);
        assert_eq!(chat_media_rpc(&h, "weixin:u1")["items"].as_array().unwrap().len(), 2);
        let prev = preview_file(&h, &file.to_string_lossy()).unwrap();
        assert_eq!(prev["kind"], "text");
        assert_eq!(prev["category"], "credential");
        let img = read_media_data_url(&h, &chat_img.to_string_lossy(), Some(480), false).unwrap();
        assert!(img["data_url"].as_str().unwrap().starts_with("data:image/png;base64,"));

        // Positive: explicit Save-As exports chat media to /home/photos & /home/files
        let exp_p = save_to_photos_rpc(&h, &chat_img.to_string_lossy()).unwrap();
        let exp_f = save_to_files_rpc(&h, &chat_pdf.to_string_lossy()).unwrap();
        assert_eq!(list_photos(&h).len(), 2);
        assert_eq!(list_files(&h).len(), 2);
        assert!(Path::new(exp_p["path"].as_str().unwrap()).is_file());
        assert!(Path::new(exp_f["path"].as_str().unwrap()).is_file());

        // Clearing chat removes chat files, leaves explicitly exported photos/files intact!
        clear_chat_rpc(&h, "weixin:u1").unwrap();
        assert!(!chat_img.exists() && !chat_pdf.exists());
        assert_eq!(list_photos(&h).len(), 2);
        assert_eq!(list_files(&h).len(), 2);

        delete_jailed_file(&h, &file.to_string_lossy()).unwrap();
        assert!(!file.exists());
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn jianmu_overview_combines_self_weixin_and_agent_peers() {
        let h = tmp_home("overview");
        jianmu::add_peer(&h, "张三的白泽", "agent://zhang.relay.aginx.net/system", "direct", "")
            .unwrap();
        let ov = jianmu_overview(&h, "小白泽");
        let threads = ov["threads"].as_array().unwrap();
        assert_eq!(threads.len(), 3);
        assert_eq!(threads[0]["id"], THREAD_SELF_BAIZE);
        assert_eq!(ov["my_card"]["nickname"], "小白泽");
        assert!(ov["my_card"].get("svg").is_none(), "overview must stay slim without inline SVG");
        let card = jianmu_my_card(&h, "小白泽");
        assert!(card["svg"].as_str().unwrap().starts_with("<svg "));
        assert!(is_agent_peer_qr(card["card_uri"].as_str().unwrap()));
        let added = add_peer_from_qr(&h, "agent://lisi.relay.aginx.net/system?name=%E6%9D%8E%E5%9B%9B").unwrap();
        assert_eq!(added.name, "李四");
        assert_eq!(added.uri, "agent://lisi.relay.aginx.net/system");
        assert_eq!(added.mode, "agent_proxy", "newly scanned agent peer defaults to 白泽代聊");

        // Owner can safely toggle peer mode to direct anytime
        let toggled = set_peer_mode_rpc(&h, &added.id, "direct").unwrap();
        assert_eq!(toggled["peer"]["mode"], "direct");

        // Multi-channel catalog: all 5 channels (weixin, wecom, feishu, dingtalk, agent)
        let chans = ov["channels"].as_array().unwrap();
        assert!(chans.iter().any(|c| c["id"] == "weixin" && c["join_kind"] == "qr_login"));
        assert!(chans.iter().any(|c| c["id"] == "wecom" && c["join_kind"] == "qr_login"));
        assert!(chans.iter().any(|c| c["id"] == "feishu" && c["join_kind"] == "qr_login"));
        assert!(chans.iter().any(|c| c["id"] == "dingtalk" && c["join_kind"] == "qr_login"));
        assert!(chans.iter().any(|c| c["id"] == "agent" && c["join_kind"] == "static_qr"));
        assert_eq!(chans[0]["default_mode"], "proxy");

        // Inbound Feishu chat + bound bot session surface in threads & channels[feishu].peers with proxy default
        fs::create_dir_all(h.join("channels/feishu/senders/cli_bot1")).unwrap();
        fs::write(
            h.join("channels/feishu/senders/cli_bot1/session.json"),
            r#"{"channel":"feishu","app_id":"cli_bot1","app_secret":"sec","brand":"feishu"}"#,
        )
        .unwrap();
        jianmu::ensure_channel_chat_meta(&h, "feishu", "cli_bot1", "ou_alice", "Alice").unwrap();
        let ov_fs = jianmu_overview(&h, "小白泽");
        assert!(ov_fs["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == "feishu:ou_alice" && t["mode"] == "proxy" && t["connected"] == true));
        set_channel_contact_rpc(&h, "feishu", "ou_alice", "Alice 飞书", "direct", "").unwrap();
        let ov_fs2 = jianmu_overview(&h, "小白泽");
        assert!(ov_fs2["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == "feishu:ou_alice" && t["mode"] == "direct" && t["title"] == "Alice 飞书"));

        // Relay URI resolution prefers `[relay] id` from aginx/config.toml
        fs::create_dir_all(h.join("aginx")).unwrap();
        fs::write(h.join("aginx/config.toml"), "[relay]\nid = \"redfin\"\n").unwrap();
        assert_eq!(
            resolve_my_agent_base_uri(&h),
            "agent://redfin.relay.aginx.net/system"
        );

        // Adding a new channel directory WITH join_uri (e.g. telegram) automatically adds a 3rd channel & QR code,
        // while a publish-only directory WITHOUT join_uri (e.g. weixin-oa) MUST NOT leak into scannable channels!
        let tg_dir = h.join("channels/telegram");
        fs::create_dir_all(&tg_dir).unwrap();
        fs::write(
            tg_dir.join("channel.toml"),
            "type = \"telegram\"\njoin_uri = \"https://t.me/baize_demo_bot\"\n",
        )
        .unwrap();
        let oa_dir = h.join("channels/weixin-oa");
        fs::create_dir_all(&oa_dir).unwrap();
        fs::write(oa_dir.join("channel.toml"), "type = \"weixin-oa\"\n").unwrap();
        let ov2 = jianmu_overview(&h, "小白泽");
        let chans2 = ov2["channels"].as_array().unwrap();
        assert!(chans2.iter().any(|c| c["id"] == "telegram" && c["join_kind"] == "static_qr"));
        assert!(
            !chans2.iter().any(|c| c["id"] == "weixin-oa"),
            "publish-only channel without join_uri must not appear as scannable QR channel"
        );
        let tg_qr = jianmu_channel_code(&h, "小白泽", "telegram", false).unwrap();
        assert_eq!(tg_qr["status"], "qr");
        assert!(tg_qr["svg"].as_str().unwrap().starts_with("<svg "));
        let ag_qr = jianmu_channel_code(&h, "小白泽", "agent", false).unwrap();
        assert!(ag_qr["svg"].as_str().unwrap().starts_with("<svg "));

        // Negative: unknown or traversal channel ID must be rejected
        assert!(jianmu_channel_code(&h, "小白泽", "../etc", false).is_err());
        assert!(jianmu_channel_code(&h, "小白泽", "nonexistent_channel", false).is_err());
        let _ = fs::remove_dir_all(&h);
    }
}
