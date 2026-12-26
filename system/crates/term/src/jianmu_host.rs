//! Jailed OS-level host RPC handlers for the built-in core apps:
//! - **建木 (`app-jianmu`)**: unified channel + `self:baize` + `weixin_ilink` + `agent://` hub
//! - **相册 (`app-photos`)**: `/home/photos/` gallery viewer & sender
//! - **文件 (`app-files`)**: `/home/files/` document & credential vault
//!
//! Security boundary:
//! - Only trusted built-in sessions (`home`, `app-jianmu`, `app-photos`, `app-files`) may invoke
//!   these RPC methods; third-party sandboxed micro-apps are unconditionally rejected.
//! - Every file read/preview/delete canonicalizes paths and enforces strict confinement inside
//!   `/home/photos/` or `/home/files/` (never exposing `/home/knowledge`, `/etc`, or `/home/.grok`).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use baize_common::jianmu::{
    self, JianmuMessage, JianmuSettings, THREAD_SELF_BAIZE, TRANSPORT_AGENT_URI,
    TRANSPORT_LOCAL_AGENT, TRANSPORT_WEIXIN_ILINK,
};
use baize_common::send_agent_prompt;
use serde_json::{json, Value};

pub const JIANMU_QR_STATE_PATH: &str = "/run/aginx-channels/login.json";
const MAX_MEDIA_READ_BYTES: u64 = 8 * 1024 * 1024;
const MAX_PREVIEW_BYTES: usize = 16 * 1024;

static LOGIN_CHILD: Mutex<Option<Child>> = Mutex::new(None);

/// Only built-in OS shell & core apps may access local media, files, and channels.
pub fn is_system_session(session: &str) -> bool {
    matches!(session, "home" | "app-jianmu" | "app-photos" | "app-files")
}

/// Core system app IDs protected from accidental long-press uninstall.
pub fn is_protected_core_app(id: &str) -> bool {
    matches!(id, "jianmu" | "photos" | "files")
}

/// Canonicalize `raw_path` and verify it lives strictly inside allowed user media/file roots.
pub fn resolve_jailed_file(
    home: &Path,
    raw_path: &str,
    allow_photos: bool,
    allow_files: bool,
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
    if allowed.iter().any(|root| target.starts_with(root)) {
        Ok(target)
    } else {
        Err("安全拦截：禁止访问相册/文件目录之外的路径".into())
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

fn read_login_state() -> Value {
    fs::read_to_string(JIANMU_QR_STATE_PATH)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .unwrap_or(Value::Null)
}

/// Fingerprint mtime changes for live push to `app-jianmu` (zero-CPU `stat` check).
pub fn jianmu_watch_stamp(home: &Path) -> (Option<SystemTime>, Option<SystemTime>, Option<SystemTime>) {
    let msg_mt = fs::metadata(jianmu::messages_path(home))
        .and_then(|m| m.modified())
        .ok();
    let qr_mt = fs::metadata(JIANMU_QR_STATE_PATH)
        .and_then(|m| m.modified())
        .ok();
    let wx_mt = fs::metadata(home.join("channels/weixin/senders"))
        .and_then(|m| m.modified())
        .ok();
    (msg_mt, qr_mt, wx_mt)
}

/// Build the unified Jianmu overview: pinned `白泽`, `微信 · iLink`, and `/home/peers/` (`agent://`).
pub fn jianmu_overview(home: &Path) -> Value {
    let settings = jianmu::read_settings(home);
    let messages = jianmu::read_messages(home, None, 400);
    let mut last_by_thread: HashMap<String, &JianmuMessage> = HashMap::new();
    let mut count_by_thread: HashMap<String, usize> = HashMap::new();
    for m in &messages {
        last_by_thread.insert(m.thread_id.clone(), m);
        *count_by_thread.entry(m.thread_id.clone()).or_insert(0) += 1;
    }

    let preview_of = |tid: &str, fallback: &str| -> (String, u64, usize) {
        if let Some(m) = last_by_thread.get(tid) {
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
            let cnt = *count_by_thread.get(tid).unwrap_or(&0);
            (p, m.ts, cnt)
        } else {
            (fallback.to_string(), 0, 0)
        }
    };

    let mut threads: Vec<Value> = Vec::new();

    // 1. Pinned local Baize thread (replaces home-screen chat box)
    let (self_prev, self_ts, self_cnt) =
        preview_of(THREAD_SELF_BAIZE, "直接打字或语音，也能发图/文件给白泽处理");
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
        "count": self_cnt,
    }));

    // 2. WeChat iLink channel threads
    let wx_accounts = read_weixin_accounts(home);
    if wx_accounts.is_empty() {
        threads.push(json!({
            "id": "weixin:unbound",
            "title": "微信 · iLink",
            "subtitle": "未绑定 · 点此扫码接入主力机微信",
            "transport": TRANSPORT_WEIXIN_ILINK,
            "peer_uri": "weixin://unbound",
            "pinned": false,
            "connected": false,
            "uid": "",
            "auto_reply": settings.weixin_auto_reply,
            "preview": "扫码后即可从微信直接传文字、图片与文件到本机",
            "last_ts": 0,
            "count": 0,
        }));
    } else {
        for (i, acc) in wx_accounts.iter().enumerate() {
            let uid = acc["uid"].as_str().unwrap_or("");
            let expired = acc["expired"].as_bool().unwrap_or(false);
            let tid = format!("weixin:{uid}");
            let title = if wx_accounts.len() == 1 {
                "微信 · iLink".to_string()
            } else {
                format!("微信 · iLink #{}", i + 1)
            };
            let (prev, ts, cnt) = preview_of(
                &tid,
                if expired {
                    "微信会话已过期 · 点击右上角「扫码重连」恢复传输"
                } else if settings.weixin_auto_reply {
                    "已连接 · 图片自动存相册，文件自动存文件库"
                } else {
                    "已连接 · 纯传输模式（仅归档不自动回复）"
                },
            );
            threads.push(json!({
                "id": tid,
                "title": title,
                "subtitle": if expired {
                    "微信通道 · 会话已过期（需重扫）"
                } else if settings.weixin_auto_reply {
                    "微信通道 · 白泽自动应答"
                } else {
                    "微信通道 · 纯传输助手"
                },
                "transport": TRANSPORT_WEIXIN_ILINK,
                "peer_uri": format!("weixin://{uid}"),
                "pinned": false,
                "connected": !expired,
                "expired": expired,
                "uid": uid,
                "auto_reply": settings.weixin_auto_reply,
                "preview": prev,
                "last_ts": ts,
                "count": cnt,
            }));
        }
    }

    // 3. External `agent://` peers (`/home/peers/*/peer.toml`) for user-to-user / baize-to-baize
    let peers = jianmu::list_peers(home);
    for p in &peers {
        let tid = format!("agent:{}", p.id);
        let (prev, ts, cnt) = preview_of(&tid, &p.uri);
        threads.push(json!({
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
            "count": cnt,
        }));
    }

    let photos_count = list_photos(home).len();
    let files_count = list_files(home).len();

    let weixin_active = wx_accounts
        .iter()
        .any(|a| a["connected"].as_bool().unwrap_or(false));

    json!({
        "threads": threads,
        "weixin_bound": weixin_active,
        "weixin_accounts": wx_accounts,
        "auto_reply": settings.weixin_auto_reply,
        "login_state": read_login_state(),
        "peers_count": peers.len(),
        "counts": {
            "photos": photos_count,
            "files": files_count,
            "messages": messages.len(),
        }
    })
}

pub fn jianmu_messages_json(home: &Path, thread_id: &str, limit: usize) -> Value {
    let msgs = jianmu::read_messages(home, Some(thread_id), limit.clamp(1, 200));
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

/// Start WeChat iLink QR login in the background, publishing live SVG QR state to `JIANMU_QR_STATE_PATH`.
pub fn start_weixin_qr_login() -> Result<Value, String> {
    if let Ok(mut guard) = LOGIN_CHILD.lock() {
        if let Some(mut old) = guard.take() {
            let _ = old.kill();
            let _ = old.wait();
        }
        let state_p = Path::new(JIANMU_QR_STATE_PATH);
        if let Some(parent) = state_p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::remove_file(state_p);
        let child = Command::new("/var/bin/aginx-channels")
            .args(["login", "weixin", "--qr-state", JIANMU_QR_STATE_PATH])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("启动微信扫码失败：{e}"))?;
        *guard = Some(child);
    }
    Ok(json!({ "ok": true, "status": "starting" }))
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
        Some(mp) => Some(resolve_jailed_file(home, mp, true, true)?),
        None => None,
    };
    if text.is_empty() && media_checked.is_none() {
        return Err("发送内容不能为空".into());
    }

    let (msg_kind, fname, fsize, saved_str) = if let Some(ref p) = media_checked {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".into());
        let size = fs::metadata(p).ok().map(|m| m.len());
        let k = match kind_hint {
            Some("image") => "image",
            Some("file") => "file",
            _ if is_image_filename(&name) => "image",
            _ => "file",
        };
        (
            k.to_string(),
            Some(name),
            size,
            Some(p.to_string_lossy().to_string()),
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
    let settings = JianmuSettings {
        weixin_auto_reply: enabled,
    };
    jianmu::write_settings(home, &settings)?;
    Ok(json!({ "ok": true, "weixin_auto_reply": enabled }))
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
        let source = if name.starts_with("wx_") {
            "微信"
        } else if name.starts_with("cam_") || name.starts_with("IMG_") {
            "相机"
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

pub fn read_media_data_url(home: &Path, raw_path: &str) -> Result<Value, String> {
    let target = resolve_jailed_file(home, raw_path, true, true)?;
    let md = fs::metadata(&target).map_err(|e| format!("读取元数据失败：{e}"))?;
    if md.len() > MAX_MEDIA_READ_BYTES {
        return Err(format!("图片过大（超过 {} MB）", MAX_MEDIA_READ_BYTES / 1024 / 1024));
    }
    let bytes = fs::read(&target).map_err(|e| format!("读取图片失败：{e}"))?;
    let ext = jianmu::detect_image_ext(&bytes);
    let mime = match ext {
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "image/jpeg",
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
        "data_url": format!("data:{mime};base64,{b64}"),
    }))
}

pub fn preview_file(home: &Path, raw_path: &str) -> Result<Value, String> {
    let target = resolve_jailed_file(home, raw_path, true, true)?;
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let size = fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
    if is_image_filename(&name) {
        let img = read_media_data_url(home, raw_path)?;
        return Ok(json!({
            "kind": "image",
            "name": name,
            "path": target.to_string_lossy(),
            "size": size,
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
    let target = resolve_jailed_file(home, raw_path, true, true)?;
    fs::remove_file(&target).map_err(|e| format!("删除失败：{e}"))?;
    Ok(json!({ "ok": true, "deleted": target.to_string_lossy() }))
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
    fn jailed_file_ops_block_escape_and_allow_photos_and_files() {
        let h = tmp_home("jail");
        let secret = h.join("knowledge/secret.md");
        fs::write(&secret, "top-secret").unwrap();
        let file = h.join("files/auth.json");
        fs::write(&file, r#"{"token":"ok"}"#).unwrap();
        let photo = h.join("photos/wx_1.png");
        fs::write(&photo, &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0]).unwrap();

        // Negative: escape outside photos/files MUST fail
        assert!(resolve_jailed_file(&h, &secret.to_string_lossy(), true, true).is_err());
        assert!(delete_jailed_file(&h, &secret.to_string_lossy()).is_err());
        assert!(secret.is_file());

        // Positive: list, preview, media_read, and delete inside jail work cleanly
        assert_eq!(list_files(&h).len(), 1);
        assert_eq!(list_photos(&h).len(), 1);
        let prev = preview_file(&h, &file.to_string_lossy()).unwrap();
        assert_eq!(prev["kind"], "text");
        assert_eq!(prev["category"], "credential");
        let img = read_media_data_url(&h, &photo.to_string_lossy()).unwrap();
        assert!(img["data_url"].as_str().unwrap().starts_with("data:image/png;base64,"));
        delete_jailed_file(&h, &file.to_string_lossy()).unwrap();
        assert!(!file.exists());
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn jianmu_overview_combines_self_weixin_and_agent_peers() {
        let h = tmp_home("overview");
        jianmu::add_peer(&h, "张三的白泽", "agent://zhang.relay.aginx.net/system", "direct", "")
            .unwrap();
        let ov = jianmu_overview(&h);
        let threads = ov["threads"].as_array().unwrap();
        assert_eq!(threads.len(), 3);
        assert_eq!(threads[0]["id"], THREAD_SELF_BAIZE);
        assert_eq!(threads[1]["transport"], TRANSPORT_WEIXIN_ILINK);
        assert_eq!(threads[2]["transport"], TRANSPORT_AGENT_URI);
        assert_eq!(threads[2]["title"], "张三的白泽");
        let _ = fs::remove_dir_all(&h);
    }
}
