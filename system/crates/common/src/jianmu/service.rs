//! Shared pure-filesystem 建木 service logic (overview, channel discovery, QR codes,
//! messages, contact/profile/read/clear mutations).
//!
//! Used directly by the authoritative single-writer bus daemon (`aginx-channels` over
//! `/run/aginx-jianmu.sock`) AND as an offline fallback for host unit tests or recovery shells,
//! eliminating the duplicated 2,000+ lines previously living inside `aginx-term`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

use super::{
    self as jianmu, ChannelDescriptor, ChatMeta, JianmuProfile, THREAD_SELF_BAIZE,
    TRANSPORT_AGENT_URI, TRANSPORT_LOCAL_AGENT, TRANSPORT_WEIXIN_ILINK, WX_MODE_ASSISTANT,
    WX_MODE_DIRECT, WX_MODE_PROXY,
};

pub const JIANMU_QR_STATE_PATH: &str = "/run/aginx-channels/login.json";

static LOGIN_CHILD: Mutex<Option<Child>> = Mutex::new(None);

/// Read bound WeChat iLink sender sessions directly from `<home>/channels/weixin/senders/*/session.json`.
pub fn read_weixin_accounts(home: &Path) -> Vec<Value> {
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

fn default_compiled_legs() -> &'static Vec<ChannelDescriptor> {
    static CACHE: OnceLock<Vec<ChannelDescriptor>> = OnceLock::new();
    CACHE.get_or_init(|| {
        if let Ok(out) = Command::new("/var/bin/aginx-channels")
            .arg("capabilities")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            && out.status.success()
            && let Ok(val) = serde_json::from_slice::<Value>(&out.stdout)
            && let Some(arr) = val.get("channels").and_then(|v| v.as_array())
        {
            let parsed: Vec<ChannelDescriptor> = arr
                .iter()
                .filter_map(|item| serde_json::from_value::<ChannelDescriptor>(item.clone()).ok())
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

/// Discover every communication channel supported by this device.
/// When `explicit_legs` is `Some` (e.g. inside `aginx-channels daemon`), uses that list directly
/// without ever spawning `/var/bin/aginx-channels capabilities`.
pub fn discover_supported_channels_with_legs(
    home: &Path,
    explicit_legs: Option<&[&str]>,
) -> Vec<ChannelDescriptor> {
    let mut out: Vec<ChannelDescriptor> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

    match explicit_legs {
        Some(legs) => {
            for id in legs {
                let desc = jianmu::channel_descriptor_for(id);
                if seen.insert(desc.id.clone()) {
                    out.push(desc);
                }
            }
        }
        None => {
            for desc in default_compiled_legs() {
                if seen.insert(desc.id.clone()) {
                    out.push(desc.clone());
                }
            }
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

    let (wx_installed, _, _, wx_contacts_n) = read_wechat_app_status(home);
    if (wx_installed
        || wx_contacts_n > 0
        || !list_external_channel_chats(home, "wechat").is_empty())
        && seen.insert("wechat".into())
    {
        out.push(jianmu::channel_descriptor_for("wechat"));
    }

    if seen.insert("agent".into()) {
        out.push(jianmu::channel_descriptor_for("agent"));
    }
    out
}

pub fn discover_supported_channels(home: &Path) -> Vec<ChannelDescriptor> {
    discover_supported_channels_with_legs(home, None)
}

pub fn read_channel_bot_sessions(home: &Path, channel_id: &str) -> Vec<String> {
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

pub fn list_external_channel_chats(home: &Path, channel_id: &str) -> Vec<ChatMeta> {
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
        let Ok(mut meta) = serde_json::from_str::<ChatMeta>(&raw) else {
            continue;
        };
        if meta.transport == tr || meta.thread_id.starts_with(&prefix) {
            if meta.uid.trim().is_empty()
                && let Some(u) = meta.thread_id.strip_prefix(&prefix)
            {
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

pub fn read_douyin_creator_status(home: &Path) -> (bool, String, String) {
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

/// Synced native WeChat contact entry stored by `aginx-android wechat sync-contacts` at
/// `<home>/android/wechat_contacts.json`.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct WechatAppContact {
    pub uid: String,
    pub name: String,
    #[serde(default)]
    pub is_group: bool,
    #[serde(default)]
    pub last_seen_ts: u64,
}

pub fn read_wechat_app_contacts(home: &Path) -> Vec<WechatAppContact> {
    fs::read_to_string(home.join("android/wechat_contacts.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<WechatAppContact>>(&s).ok())
        .unwrap_or_default()
}

/// Returns `(installed, mode_a_keep_alive, container_running, contacts_count)`.
pub fn read_wechat_app_status(home: &Path) -> (bool, bool, bool, usize) {
    let installed = fs::read_to_string(home.join("android/apps.json"))
        .map(|s| s.contains("com.tencent.mm"))
        .unwrap_or(false);
    let mode_a = home.join("android/keep_alive").is_file();
    let container_running = fs::read_to_string("/run/baize-android/init.pid")
        .ok()
        .and_then(|s| s.trim().parse::<i32>().ok())
        .is_some_and(|pid| pid > 1 && Path::new(&format!("/proc/{pid}/stat")).is_file());
    let contacts_n = read_wechat_app_contacts(home).len();
    (installed, mode_a, container_running, contacts_n)
}

pub fn read_generic_channel_peers(
    home: &Path,
    channel_id: &str,
    profile: &JianmuProfile,
) -> (usize, Vec<String>, Vec<Value>) {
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
    } else if channel_id == "wechat" {
        let (installed, mode_a, running, contacts_n) = read_wechat_app_status(home);
        let ok = installed && (running || contacts_n > 0);
        let list = if ok {
            vec![if mode_a {
                "微信(模式A常驻)".to_string()
            } else {
                "本机微信".to_string()
            }]
        } else {
            Vec::new()
        };
        (list, ok)
    } else {
        let b = read_channel_bot_sessions(home, channel_id);
        let conn = !b.is_empty();
        (b, conn)
    };
    let chats = list_external_channel_chats(home, channel_id);
    let mut seen_uids: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out = Vec::new();
    for meta in chats {
        seen_uids.insert(meta.uid.clone());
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
    if channel_id == "wechat" {
        for c in read_wechat_app_contacts(home) {
            if seen_uids.insert(c.uid.clone()) {
                let mode = jianmu::effective_channel_mode(home, profile, "wechat", &c.uid, false);
                out.push(json!({
                    "id": format!("wechat:{}", c.uid),
                    "uid": c.uid,
                    "title": c.name,
                    "is_group": c.is_group,
                    "mode": mode,
                    "connected": bot_connected,
                    "expired": false,
                    "is_owner": false,
                    "is_primary": false,
                }));
            }
        }
    }
    (bots.len(), bots, out)
}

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

pub fn resolve_my_agent_base_uri(home: &Path) -> String {
    resolve_my_agent_base_uri_with_sys(home, Path::new("/etc/aginx/config.toml"))
}

pub fn resolve_my_agent_base_uri_with_sys(home: &Path, sys_config: &Path) -> String {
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

pub fn jianmu_channel_code_with_legs(
    home: &Path,
    default_nickname: &str,
    channel_id: &str,
    start_login: bool,
    explicit_legs: Option<&[&str]>,
) -> Result<Value, String> {
    let cid = channel_id.trim().to_ascii_lowercase();
    if cid.is_empty() || cid.contains('/') || cid.contains("..") {
        return Err("无效渠道标识".into());
    }
    let catalog = discover_supported_channels_with_legs(home, explicit_legs);
    let desc = catalog
        .into_iter()
        .find(|c| c.id == cid)
        .ok_or_else(|| format!("系统暂未支持渠道：{cid}"))?;
    let profile = jianmu::read_profile(home);
    let default_mode = if profile.default_primary_auto_reply {
        WX_MODE_PROXY
    } else {
        WX_MODE_DIRECT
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
            "capabilities": desc.capabilities,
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
                "capabilities": desc.capabilities,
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
            "capabilities": desc.capabilities,
            "status": "error",
            "message": format!("请先在 /home/channels/{}/channel.toml 配置 join_uri", desc.id),
            "hint": desc.hint,
            "default_mode": default_mode,
        }));
    }

    if desc.join_kind == "android_app" {
        let (installed, mode_a, running, contacts_n) = read_wechat_app_status(home);
        let connected = installed && (running || contacts_n > 0);
        return Ok(json!({
            "ok": true,
            "channel_id": desc.id,
            "name": desc.name,
            "short_name": desc.short_name,
            "color": desc.color,
            "join_kind": desc.join_kind,
            "capabilities": desc.capabilities,
            "status": if connected { "connected" } else { "unconfigured" },
            "connected": connected,
            "installed": installed,
            "mode_a": mode_a,
            "running": running,
            "contacts_count": contacts_n,
            "message": if connected {
                format!(
                    "已连接本机微信（{}），已同步 {} 位好友/群；通知实时入建木，发送全程后台无感不抢屏",
                    if mode_a { "模式 A 后台常驻" } else { "按需唤醒" },
                    contacts_n
                )
            } else {
                "请先在桌面打开「微信」完成登录，登录成功后即可一键同步好友名单进入建木".to_string()
            },
            "hint": desc.hint,
            "default_mode": WX_MODE_DIRECT,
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
            "capabilities": desc.capabilities,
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
            "capabilities": desc.capabilities,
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
        "capabilities": desc.capabilities,
        "status": st.get("status").and_then(|v| v.as_str()).unwrap_or("idle"),
        "svg": st.get("svg").cloned().unwrap_or(Value::Null),
        "url": st.get("url").cloned().unwrap_or(Value::Null),
        "uid": st.get("uid").cloned().unwrap_or(Value::Null),
        "message": st.get("message").cloned().unwrap_or(Value::Null),
        "hint": desc.hint,
        "default_mode": default_mode,
    }))
}

pub fn jianmu_channel_code(
    home: &Path,
    default_nickname: &str,
    channel_id: &str,
    start_login: bool,
) -> Result<Value, String> {
    jianmu_channel_code_with_legs(home, default_nickname, channel_id, start_login, None)
}

pub fn jianmu_qr_state() -> Value {
    read_login_state_for("weixin")
}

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

fn thread_preview(home: &Path, tid: &str, fallback: &str) -> (String, u64, usize) {
    let summary = jianmu::thread_summary(home, tid);
    if summary.last_msg_ts > 0 || !summary.last_msg_preview.is_empty() {
        let preview = if !summary.last_msg_preview.is_empty() {
            summary.last_msg_preview
        } else {
            fallback.to_string()
        };
        (preview, summary.last_msg_ts, summary.unread_count)
    } else {
        (fallback.to_string(), 0, summary.unread_count)
    }
}

fn count_visible_files(dir: &Path) -> usize {
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    rd.flatten()
        .filter(|e| {
            let name = e.file_name();
            let s = name.to_string_lossy();
            !s.starts_with('.') && e.path().is_file()
        })
        .count()
}

/// Build the compact 建木 overview payload (`threads`, `channels` with structured `capabilities`,
/// `weixin_accounts`, `unread_total`, `bus_seq`, `my_card`, `counts`).
pub fn jianmu_overview_with_opts(
    home: &Path,
    default_nickname: &str,
    explicit_legs: Option<&[&str]>,
    bus_seq: Option<u64>,
) -> Value {
    let _ = jianmu::migrate_legacy_channels_jianmu(home);
    let profile = jianmu::read_profile(home);
    let mut threads: Vec<Value> = Vec::new();
    let mut unread_total: usize = 0;

    // 1. Pinned thread: 本机白泽 (`self:baize`)
    let (self_prev, self_ts, self_unread) = thread_preview(
        home,
        THREAD_SELF_BAIZE,
        "直接对话本机白泽，发送消息、图片或文件",
    );
    unread_total += self_unread;
    threads.push(json!({
        "id": THREAD_SELF_BAIZE,
        "title": "本机白泽",
        "subtitle": "本地智能体 · 永久置顶",
        "transport": TRANSPORT_LOCAL_AGENT,
        "peer_uri": "local://baize",
        "pinned": true,
        "connected": true,
        "preview": self_prev,
        "last_ts": self_ts,
        "unread": self_unread,
        "capabilities": jianmu::ChannelCapabilities::local_agent(),
    }));

    // 2. WeChat iLink accounts (multi-contact: each scanned WeChat user is an independent thread)
    let wx_accounts = read_weixin_accounts(home);
    let wx_caps = jianmu::channel_descriptor_for("weixin").capabilities;
    let mut enriched_wx: Vec<Value> = Vec::new();
    let mut dynamic_threads: Vec<(u64, Value)> = Vec::new();
    if wx_accounts.is_empty() {
        dynamic_threads.push((
            0,
            json!({
                "id": "weixin:unbound",
                "title": "微信通道",
                "subtitle": "点击扫码绑定微信 iLink",
                "transport": TRANSPORT_WEIXIN_ILINK,
                "peer_uri": "weixin://unbound",
                "pinned": false,
                "connected": false,
                "expired": false,
                "uid": "",
                "is_owner": false,
                "mode": WX_MODE_DIRECT,
                "auto_reply": false,
                "preview": "未绑定微信 · 点右上角「+」或「我 → 通道」扫码接入",
                "last_ts": 0,
                "unread": 0,
                "capabilities": wx_caps,
            }),
        ));
    } else {
        for (i, acc) in wx_accounts.iter().enumerate() {
            let uid = acc["uid"].as_str().unwrap_or("");
            let expired = acc["expired"].as_bool().unwrap_or(false);
            let tid = format!("weixin:{uid}");
            let meta = jianmu::read_chat_meta(home, &tid);
            let is_owner = jianmu::is_owner_weixin_uid(home, &profile, uid);
            let alias = jianmu::effective_weixin_alias(home, uid, is_owner, i);
            let mode = jianmu::effective_weixin_mode(home, &profile, uid, is_owner).to_string();
            let note = meta.note.clone();
            let has_custom = jianmu::has_custom_weixin_meta(home, uid);
            let mode_sub = match mode.as_str() {
                WX_MODE_ASSISTANT => "微信专线 · 个人助手（主人全权限）",
                WX_MODE_PROXY => "微信专线 · 白泽代聊（零工具沙箱）",
                _ => "微信专线 · 本人直聊（无AI执行）",
            };
            let (prev, ts, unread) = thread_preview(
                home,
                &tid,
                if expired {
                    "会话已过期 · 点右上角「···」重扫续期"
                } else if mode == WX_MODE_DIRECT {
                    "已连接 · 本人直聊（图/文件归档本会话）"
                } else if mode == WX_MODE_PROXY {
                    "已连接 · 白泽代聊（零工具/零记忆沙箱）"
                } else {
                    "已连接 · 个人助手模式（主人全权限应答）"
                },
            );
            unread_total += unread;
            let mut acc_obj = acc.clone();
            if let Some(m) = acc_obj.as_object_mut() {
                m.insert("alias".into(), json!(alias));
                m.insert("mode".into(), json!(mode));
                m.insert("is_owner".into(), json!(is_owner));
                m.insert("note".into(), json!(note));
                m.insert("has_custom".into(), json!(has_custom));
            }
            enriched_wx.push(acc_obj);

            dynamic_threads.push((
                ts,
                json!({
                    "id": tid,
                    "channel_id": "weixin",
                    "title": alias,
                    "subtitle": if expired { "微信专线 · 会话已过期（需重扫）" } else { mode_sub },
                    "transport": TRANSPORT_WEIXIN_ILINK,
                    "peer_uri": format!("weixin://{uid}"),
                    "pinned": false,
                    "connected": !expired,
                    "expired": expired,
                    "uid": uid,
                    "is_owner": is_owner,
                    "mode": mode,
                    "note": note,
                    "has_custom": has_custom,
                    "auto_reply": mode != WX_MODE_DIRECT,
                    "preview": prev,
                    "last_ts": ts,
                    "unread": unread,
                    "capabilities": wx_caps,
                }),
            ));
        }
    }

    // 2b. External channels (`wecom`, `feishu`, `dingtalk`, `douyin`, `wechat`)
    let wx_app_contacts_raw = read_wechat_app_contacts(home);
    let (wx_app_installed, wx_app_mode_a, wx_app_running, _) = read_wechat_app_status(home);
    let wx_app_connected = wx_app_installed && (wx_app_running || !wx_app_contacts_raw.is_empty());
    let wx_app_name_by_uid: std::collections::HashMap<String, (String, bool)> = wx_app_contacts_raw
        .iter()
        .map(|c| (c.uid.clone(), (c.name.clone(), c.is_group)))
        .collect();
    for chan_id in ["wecom", "feishu", "dingtalk", "douyin", "wechat"] {
        let bots = read_channel_bot_sessions(home, chan_id);
        let bot_connected = if chan_id == "douyin" {
            read_douyin_creator_status(home).0
        } else if chan_id == "wechat" {
            wx_app_connected
        } else {
            !bots.is_empty()
        };
        let desc = jianmu::channel_descriptor_for(chan_id);
        for meta in list_external_channel_chats(home, chan_id) {
            let mode = jianmu::effective_channel_mode(home, &profile, chan_id, &meta.uid, false)
                .to_string();
            let fallback_name = if chan_id == "wechat" {
                wx_app_name_by_uid
                    .get(&meta.uid)
                    .map(|(n, _)| n.as_str())
                    .unwrap_or(&meta.uid)
            } else {
                &meta.uid
            };
            let alias = jianmu::effective_channel_alias(home, chan_id, &meta.uid, fallback_name);
            let mode_sub = match mode.as_str() {
                WX_MODE_ASSISTANT => format!("{} · 个人助手（自动应答）", desc.short_name),
                WX_MODE_PROXY => format!("{} · 白泽代聊（零工具沙箱）", desc.short_name),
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
                    "transport": jianmu::transport_for_channel(chan_id),
                    "peer_uri": meta.peer_uri,
                    "pinned": false,
                    "connected": bot_connected,
                    "expired": false,
                    "uid": meta.uid,
                    "is_group": if chan_id == "wechat" {
                        wx_app_name_by_uid.get(&meta.uid).map(|(_, g)| *g).unwrap_or(false)
                    } else {
                        false
                    },
                    "is_owner": false,
                    "mode": mode,
                    "note": meta.note,
                    "auto_reply": mode != WX_MODE_DIRECT,
                    "preview": prev,
                    "last_ts": ts,
                    "unread": unread,
                    "capabilities": desc.capabilities,
                }),
            ));
        }
    }

    // 3. External `agent://` (mandatory TLS) peers & 商号 (`/home/peers/*/peer.toml`)
    let peers = jianmu::list_peers(home);
    let agent_caps = jianmu::channel_descriptor_for("agent").capabilities;
    for p in &peers {
        let tid = format!("agent:{}", p.id);
        let is_merchant = p.kind == "merchant";
        let fallback_sub = if is_merchant {
            if !p.tagline.trim().is_empty() {
                format!("商号 · {}", p.tagline.trim())
            } else {
                format!("商号 · {}", p.uri)
            }
        } else {
            p.uri.clone()
        };
        let (prev, ts, unread) = thread_preview(home, &tid, &fallback_sub);
        unread_total += unread;
        let subtitle = if is_merchant {
            if !p.tagline.trim().is_empty() {
                format!("商号 · {}", p.tagline.trim())
            } else {
                "商号 · agent:// 服务".to_string()
            }
        } else if p.mode == "agent_proxy" {
            "agent:// · 白泽代聊（沙箱）".to_string()
        } else {
            "agent:// · 端到端直聊".to_string()
        };
        dynamic_threads.push((
            ts,
            json!({
                "id": tid,
                "channel_id": "agent",
                "peer_id": p.id,
                "kind": if is_merchant { "merchant" } else { "friend" },
                "title": p.name,
                "subtitle": subtitle,
                "transport": TRANSPORT_AGENT_URI,
                "peer_uri": p.uri,
                "mode": p.mode,
                "note": p.note,
                "tagline": p.tagline,
                "category": p.category,
                "app_id": p.app_id,
                "app_manifest_url": p.app_manifest_url,
                "has_app": !p.app_manifest_url.trim().is_empty(),
                "pinned": false,
                "connected": true,
                "preview": prev,
                "last_ts": ts,
                "unread": unread,
                "capabilities": agent_caps,
            }),
        ));
    }

    dynamic_threads.sort_by_key(|t| std::cmp::Reverse(t.0));
    for (_, tv) in dynamic_threads {
        threads.push(tv);
    }

    let photos_count = count_visible_files(&home.join("photos"));
    let files_count = count_visible_files(&home.join("files"));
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
        WX_MODE_PROXY
    } else {
        WX_MODE_DIRECT
    };
    let mut channels_json: Vec<Value> = Vec::new();
    for desc in discover_supported_channels_with_legs(home, explicit_legs) {
        let (bot_count, bound_count, active_count, chan_peers) = match desc.id.as_str() {
            "weixin" => {
                let bound = enriched_wx.len();
                let active = enriched_wx
                    .iter()
                    .filter(|a| a["connected"].as_bool().unwrap_or(false))
                    .count();
                let list: Vec<Value> = enriched_wx
                    .iter()
                    .map(|a| {
                        let uid = a["uid"].as_str().unwrap_or("");
                        let is_owner = a["is_owner"].as_bool().unwrap_or(false);
                        json!({
                            "id": format!("weixin:{uid}"),
                            "uid": uid,
                            "title": a["alias"].as_str().unwrap_or(uid),
                            "mode": a["mode"].as_str().unwrap_or(default_mode_label),
                            "connected": a["connected"].as_bool().unwrap_or(false),
                            "expired": a["expired"].as_bool().unwrap_or(false),
                            "is_owner": is_owner,
                            "is_primary": is_owner,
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
            "capabilities": desc.capabilities,
            "default_mode": default_mode_label,
            "bot_count": bot_count,
            "bound_count": bound_count,
            "active_count": active_count,
            "peers": chan_peers,
        }));
    }

    let wechat_contacts_json: Vec<Value> = wx_app_contacts_raw
        .iter()
        .map(|c| {
            let mode = jianmu::effective_channel_mode(home, &profile, "wechat", &c.uid, false);
            let title = jianmu::effective_channel_alias(home, "wechat", &c.uid, &c.name);
            json!({
                "id": format!("wechat:{}", c.uid),
                "uid": c.uid,
                "name": title,
                "is_group": c.is_group,
                "mode": mode,
                "connected": wx_app_connected,
                "last_seen_ts": c.last_seen_ts,
            })
        })
        .collect();

    let mut out = json!({
        "threads": threads,
        "channels": channels_json,
        "weixin_bound": weixin_active,
        "weixin_accounts": enriched_wx,
        "wechat_contacts": wechat_contacts_json,
        "wechat_mode_a": wx_app_mode_a,
        "wechat_connected": wx_app_connected,
        "owner_weixin_uid": profile.owner_weixin_uid,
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
    });
    if let Some(seq) = bus_seq
        && let Some(obj) = out.as_object_mut()
    {
        obj.insert("bus_seq".into(), json!(seq));
    }
    out
}

pub fn jianmu_overview(home: &Path, default_nickname: &str) -> Value {
    jianmu_overview_with_opts(home, default_nickname, None, None)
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
                "external_id": m.external_id,
                "status": m.status,
                "file_exists": exists,
            })
        })
        .collect();
    let acted_cards = jianmu::read_acted_cards(home, thread_id);
    json!({
        "thread_id": thread_id,
        "messages": items,
        "acted_cards": acted_cards,
    })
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

pub fn set_owner_weixin_rpc(home: &Path, uid: &str) -> Result<Value, String> {
    let profile = jianmu::set_owner_weixin_uid(home, uid)?;
    Ok(json!({
        "ok": true,
        "owner_weixin_uid": profile.owner_weixin_uid,
    }))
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
        let session_file = home
            .join("channels/weixin/senders")
            .join(uid)
            .join("session.json");
        if session_file.is_file() {
            let _ = fs::remove_file(&session_file);
        }
        let profile = jianmu::read_profile(home);
        if profile.owner_weixin_uid.trim() == uid {
            let _ = jianmu::set_owner_weixin_uid(home, "");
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
    let summary = jianmu::thread_summary(home, tid);
    let latest_ts = summary.last_msg_ts.max(summary.last_in_msg_ts);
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

pub fn set_peer_mode_rpc(home: &Path, id: &str, mode: &str) -> Result<Value, String> {
    let entry = jianmu::update_peer_mode(home, id, mode)?;
    Ok(json!({ "ok": true, "peer": entry }))
}

pub fn chat_media_rpc(home: &Path, thread_id: &str) -> Value {
    let items = jianmu::list_chat_media(home, thread_id);
    json!({
        "thread_id": thread_id,
        "items": items,
    })
}

pub fn clear_chat_rpc(home: &Path, thread_id: &str) -> Result<Value, String> {
    let tid = thread_id.trim();
    if tid.is_empty() {
        return Err("无效会话 ID".into());
    }
    jianmu::clear_chat_history(home, tid)?;
    Ok(json!({ "ok": true, "thread_id": tid }))
}

/// Resolve an attachment path strictly inside `<home>/photos`, `<home>/files`, or
/// `<home>/jianmu/chats` (blocks path traversal and symlink escape outside `/home`).
pub fn resolve_jailed_media_path(home: &Path, raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("无效附件路径".into());
    }
    let p = PathBuf::from(trimmed);
    let canon = fs::canonicalize(&p).map_err(|_| format!("文件不存在：{trimmed}"))?;
    if !canon.is_file() {
        return Err("附件不是普通文件".into());
    }
    for sub in ["photos", "files", "jianmu/chats"] {
        let root = home.join(sub);
        if let Ok(root_canon) = fs::canonicalize(&root)
            && canon.starts_with(&root_canon)
        {
            return Ok(canon);
        }
    }
    Err("安全限制：仅允许发送 /home/photos、/home/files 或建木会话目录内的媒体与文件".into())
}
