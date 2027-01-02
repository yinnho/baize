//! Channel discovery, QR login/binding state, and `agent://` identity card helpers for 建木.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};

use baize_common::jianmu;
use serde_json::{json, Value};

pub const JIANMU_QR_STATE_PATH: &str = "/run/aginx-channels/login.json";

static LOGIN_CHILD: Mutex<Option<Child>> = Mutex::new(None);

/// Read bound WeChat iLink sender sessions directly from `/home/channels/weixin/senders/*/session.json`.
pub(crate) fn read_weixin_accounts(home: &Path) -> Vec<Value> {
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
            && out.status.success()
                && let Ok(val) = serde_json::from_slice::<Value>(&out.stdout)
                    && let Some(arr) = val.get("channels").and_then(|v| v.as_array()) {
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

    if (home.join("dy/creator.json").is_file()
        || home.join("dy/dm_seen.json").is_file()
        || !list_external_channel_chats(home, "douyin").is_empty())
        && seen.insert("douyin".into())
    {
        out.push(jianmu::channel_descriptor_for("douyin"));
    }

    if seen.insert("agent".into()) {
        out.push(jianmu::channel_descriptor_for("agent"));
    }
    out
}

pub(crate) fn read_channel_bot_sessions(home: &Path, channel_id: &str) -> Vec<String> {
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

pub(crate) fn list_external_channel_chats(home: &Path, channel_id: &str) -> Vec<jianmu::ChatMeta> {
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
            if meta.uid.trim().is_empty()
                && let Some(u) = meta.thread_id.strip_prefix(&prefix) {
                    meta.uid = u.to_string();
                }
            if !meta.uid.trim().is_empty() {
                out.push(meta);
            }
        }
    }
    out.sort_by(|a, b| a.uid.cmp(&b.uid));
    out
}

/// Read live Douyin Creator login state from `<home>/dy/creator.json` so 建木 reuses the
/// existing「抖音助手」creator session instead of looking for a nonexistent `aginx-channels` bot.
pub(crate) fn read_douyin_creator_status(home: &Path) -> (bool, String, String) {
    let raw = match fs::read_to_string(home.join("dy/creator.json")) {
        Ok(s) => s,
        Err(_) => return (false, String::new(), String::new()),
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return (false, String::new(), String::new());
    };
    let logged_in = v.get("logged_in").and_then(|b| b.as_bool()) == Some(true)
        || v.get("state").and_then(|s| s.as_str()) == Some("logged_in");
    let nickname = v
        .get("nickname")
        .and_then(|s| s.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let douyin_id = v
        .get("douyin_id")
        .and_then(|s| s.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    (logged_in, nickname, douyin_id)
}

pub(crate) fn read_generic_channel_peers(home: &Path, channel_id: &str, profile: &jianmu::JianmuProfile) -> (usize, Vec<String>, Vec<Value>) {
    let (bots, bot_connected) = if channel_id == "douyin" {
        let (logged_in, nick, dy_id) = read_douyin_creator_status(home);
        let list = if logged_in {
            vec![if !nick.is_empty() {
                nick
            } else if !dy_id.is_empty() {
                dy_id
            } else {
                "douyin_creator".to_string()
            }]
        } else {
            Vec::new()
        };
        (list, logged_in)
    } else {
        let b = read_channel_bot_sessions(home, channel_id);
        let conn = !b.is_empty();
        (b, conn)
    };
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
            "is_owner": false,
            "is_primary": false,
        }));
    }
    (bots.len(), bots, out)
}

/// Extract host/domain from a relay `domain` or `server` config value.
fn normalize_relay_domain(raw: &str) -> Option<String> {
    let s = raw
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("wss://")
        .trim_start_matches("ws://")
        .trim_start_matches("relay://")
        .split('/')
        .next()
        .unwrap_or("")
        .trim();
    if s.is_empty() || s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        None
    } else {
        Some(s.to_string())
    }
}

/// Resolve this device's canonical `agent://` URI from explicit `[relay]` / `relay.toml` config.
///
/// Precedence:
/// 1. Explicit `mode = "off"` / `enabled = false` → returns `""` (disabled).
/// 2. Explicit `agent_uri` / `public_uri` (`agent://...`) → returns verbatim (supports user's own static IP / domain).
/// 3. `[relay]` with `id`/`subdomain` + custom `domain`/`server` → `agent://<id>.<domain>/system`.
/// 4. `[relay]` with `domain`/`server` only (direct static IP/host) → `agent://<domain>/system`.
/// 5. Legacy `[relay]` with `id` only → `agent://<id>.relay.aginx.net/system`.
/// 6. Unconfigured fresh install → returns `""` (never pretends to be registered on a third-party relay).
pub fn resolve_my_agent_base_uri(home: &Path) -> String {
    resolve_my_agent_base_uri_with_sys(home, Path::new("/etc/aginx/config.toml"))
}

pub fn resolve_my_agent_base_uri_with_sys(home: &Path, sys_config: &Path) -> String {
    // 1. Authoritative config.toml (`[relay]`)
    for cfg in [home.join("aginx/config.toml"), sys_config.to_path_buf()] {
        if let Ok(raw) = fs::read_to_string(&cfg)
            && let Ok(val) = toml::from_str::<toml::Value>(&raw)
            && let Some(relay) = val.get("relay").and_then(|v| v.as_table())
        {
            if relay.get("enabled").and_then(|v| v.as_bool()) == Some(false)
                || relay
                    .get("mode")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    == Some("off")
            {
                return String::new();
            }
            if let Some(u) = relay
                .get("agent_uri")
                .or_else(|| relay.get("public_uri"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| s.starts_with("agent://"))
            {
                return u.to_string();
            }
            let custom_domain = relay
                .get("domain")
                .or_else(|| relay.get("server"))
                .and_then(|v| v.as_str())
                .and_then(normalize_relay_domain);
            let id = relay
                .get("id")
                .or_else(|| relay.get("subdomain"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.contains('/'));
            match (id, custom_domain) {
                (Some(id), Some(dom)) => return format!("agent://{id}.{dom}/system"),
                (None, Some(dom)) => return format!("agent://{dom}/system"),
                (Some(id), None) => return format!("agent://{id}.relay.aginx.net/system"),
                (None, None) => {}
            }
        }
    }
    // 2. Standalone relay.toml files
    for cand in [
        home.join("aginx/relay.toml"),
        PathBuf::from("/etc/aginx/relay.toml"),
        home.join("relay/relay.toml"),
    ] {
        if let Ok(raw) = fs::read_to_string(&cand)
            && let Ok(val) = toml::from_str::<toml::Value>(&raw)
        {
            if val.get("enabled").and_then(|v| v.as_bool()) == Some(false)
                || val.get("mode").and_then(|v| v.as_str()).map(str::trim) == Some("off")
            {
                return String::new();
            }
            for key in ["agent_uri", "uri", "public_uri"] {
                if let Some(u) = val.get(key).and_then(|v| v.as_str()) {
                    let t = u.trim();
                    if t.starts_with("agent://") {
                        return t.to_string();
                    }
                }
            }
            let custom_domain = val
                .get("domain")
                .or_else(|| val.get("server"))
                .and_then(|v| v.as_str())
                .and_then(normalize_relay_domain);
            let sub = val
                .get("subdomain")
                .or_else(|| val.get("name"))
                .or_else(|| val.get("id"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.contains('/'));
            match (sub, custom_domain) {
                (Some(s), Some(dom)) => return format!("agent://{s}.{dom}/system"),
                (None, Some(dom)) => return format!("agent://{dom}/system"),
                (Some(s), None) => return format!("agent://{s}.relay.aginx.net/system"),
                (None, None) => {}
            }
        }
    }
    String::new()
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
    if my_base_uri.is_empty() {
        return json!({
            "configured": false,
            "nickname": nick,
            "uri": "",
            "card_uri": "",
            "svg": "",
            "hint": "未配置固定 IP 或中继地址，请前往「设置 → 互联与中继」配置后生成白泽互联名片",
        });
    }
    let my_card_uri = jianmu::build_my_agent_card_uri(&my_base_uri, &nick);
    let svg = jianmu::render_qr_svg(&my_card_uri, 480);
    json!({
        "configured": true,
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
        let configured = card
            .get("configured")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        return Ok(json!({
            "ok": true,
            "channel_id": desc.id,
            "name": desc.name,
            "short_name": desc.short_name,
            "color": desc.color,
            "join_kind": desc.join_kind,
            "status": if configured { "qr" } else { "unconfigured" },
            "configured": configured,
            "svg": card["svg"],
            "uri": card["uri"],
            "card_uri": card["card_uri"],
            "nickname": card["nickname"],
            "hint": if configured { desc.hint.as_str() } else { card["hint"].as_str().unwrap_or("请前往设置配置固定 IP 或中继地址") },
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

    if desc.join_kind == "creator_reuse" {
        let (logged_in, nickname, douyin_id) = read_douyin_creator_status(home);
        let label = if !nickname.is_empty() {
            nickname.clone()
        } else if !douyin_id.is_empty() {
            douyin_id.clone()
        } else {
            "抖音创作者中心".to_string()
        };
        return Ok(json!({
            "ok": true,
            "channel_id": desc.id,
            "name": desc.name,
            "short_name": desc.short_name,
            "color": desc.color,
            "join_kind": desc.join_kind,
            "status": if logged_in { "connected" } else { "unconfigured" },
            "connected": logged_in,
            "nickname": nickname,
            "douyin_id": douyin_id,
            "message": if logged_in {
                format!("已复用「抖音助手」创作者登录态（{label}），1对1 私信自动同步中")
            } else {
                "尚未登录抖音创作者中心：请先在桌面打开「抖音助手」扫码登录，登录成功后建木将自动复用该会话同步私信".to_string()
            },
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
    read_login_state_for("weixin")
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

