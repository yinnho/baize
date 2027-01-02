//! 企业微信 SmartBot WebSocket 长连接守护与出站回复。
//!
//! 连接 `wss://openws.work.weixin.qq.com`，使用 `bot_id + secret` 订阅，
//! 每 30s 心跳，收 `aibot_msg_callback` 转为 `PluginMessage` 推给桥。

use crate::common::{validate_https_url, InboundDedup};
use crate::vocab::{CarrierError, CarrierResult, PluginContent, PluginMessage};
use crate::wecom::aibot_gateway;
use crate::wecom::auth::WecomSessionFile;
use futures::{SinkExt, StreamExt};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use tracing::{error, info, warn};

const WS_URL: &str = "wss://openws.work.weixin.qq.com";
const PING_INTERVAL_SECS: u64 = 30;
const RECONNECT_DELAY_SECS: u64 = 5;
const RESCAN_INTERVAL_SECS: u64 = 5;

/// Pending `response_url` cache keyed by `"{bot_id}:{user_id}"`.
static RESPONSE_URLS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

fn response_urls() -> &'static Mutex<HashMap<String, String>> {
    RESPONSE_URLS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Debug, Clone, Serialize)]
struct WsHeaders {
    req_id: String,
}

#[derive(Debug, Clone, Serialize)]
struct SubscribeBody {
    bot_id: String,
    secret: String,
}

#[derive(Debug, Clone, Serialize)]
struct SubscribeRequest {
    cmd: String,
    headers: WsHeaders,
    body: SubscribeBody,
}

#[derive(Debug, Clone, Deserialize)]
struct MsgCallbackBody {
    msgid: String,
    #[serde(rename = "chatid")]
    chat_id: Option<String>,
    chattype: String,
    from: MsgFrom,
    msgtype: String,
    response_url: Option<String>,
    #[serde(flatten)]
    content: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
struct MsgFrom {
    userid: String,
}

/// Read all valid WeCom SmartBot sessions under `<root>/senders/*/session.json`.
pub fn load_sessions(root: &Path) -> Vec<WecomSessionFile> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root.join("senders")) else {
        return out;
    };
    for ent in rd.flatten() {
        let sp = ent.path().join("session.json");
        let Ok(raw) = std::fs::read_to_string(&sp) else {
            continue;
        };
        let Ok(sf) = serde_json::from_str::<WecomSessionFile>(&raw) else {
            continue;
        };
        if !sf.bot_id.trim().is_empty() && !sf.secret.trim().is_empty() {
            out.push(sf);
        }
    }
    out.sort_by(|a, b| a.bot_id.cmp(&b.bot_id));
    out
}

pub fn find_bind_agent(root: &Path, bot_id: &str) -> Option<String> {
    load_sessions(root)
        .into_iter()
        .find(|s| s.bot_id == bot_id)
        .and_then(|s| s.bind_agent)
        .filter(|a| !a.trim().is_empty())
}

pub fn status_list(root: &Path) -> Vec<serde_json::Value> {
    load_sessions(root)
        .into_iter()
        .map(|s| {
            serde_json::json!({
                "channel": "wecom",
                "mode": s.mode,
                "bot_id": s.bot_id,
                "bind_agent": s.bind_agent,
                "created_at": s.created_at,
            })
        })
        .collect()
}

/// Send markdown reply via SmartBot `response_url` (callback context).
pub async fn send_smartbot_response_async(
    http: &Client,
    response_url: &str,
    content: &str,
) -> CarrierResult<()> {
    validate_https_url(response_url)?;
    let body = serde_json::json!({
        "msgtype": "markdown",
        "markdown": { "content": content }
    });
    let resp: serde_json::Value = http
        .post(response_url)
        .json(&body)
        .send()
        .await
        .map_err(|e| CarrierError::Network(format!("smartbot response failed: {e}")))?
        .json()
        .await
        .map_err(|e| CarrierError::Serialization(format!("smartbot response parse: {e}")))?;

    let errcode = resp["errcode"].as_i64().unwrap_or(-1);
    if errcode != 0 {
        let errmsg = resp["errmsg"].as_str().unwrap_or("unknown");
        return Err(CarrierError::Network(format!(
            "smartbot response error {errcode}: {errmsg}"
        )));
    }
    Ok(())
}

/// Synchronous reply entry point used by both `daemon` and `aginx-channels send wecom`.
pub fn send_reply(root: &Path, bot_id: &str, user_id: &str, text: &str) -> CarrierResult<()> {
    let sessions = load_sessions(root);
    let session = if bot_id.trim().is_empty() {
        sessions.into_iter().next()
    } else {
        sessions.into_iter().find(|s| s.bot_id == bot_id)
    }
    .ok_or_else(|| {
        CarrierError::InvalidInput(format!("未找到企业微信会话（bot_id={bot_id:?}）"))
    })?;

    let key = format!("{}:{user_id}", session.bot_id);
    let cached_url = response_urls()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&key);

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| CarrierError::Internal(format!("tokio runtime: {e}")))?;
    let http = crate::common::build_mobile_http_client(true);

    rt.block_on(async move {
        if let Some(url) = cached_url {
            match send_smartbot_response_async(&http, &url, text).await {
                Ok(()) => return Ok(()),
                Err(e) => warn!(
                    bot_id = %session.bot_id,
                    error = %e,
                    "wecom response_url failed, falling back to aibot gateway"
                ),
            }
        }
        let chat_id =
            aibot_gateway::resolve_single_chat(root, &http, &session.bot_id, &session.secret, user_id)
                .await?;
        aibot_gateway::send_markdown(&http, &session.bot_id, &session.secret, &chat_id, text).await
    })
}

/// Dynamic watcher that rescans `<root>/senders/*/session.json` every 5s and keeps
/// one SmartBot WS loop running per bound `bot_id`.
pub struct WecomSessionWatcher {
    root: PathBuf,
}

impl WecomSessionWatcher {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub async fn run(self, sender: mpsc::Sender<PluginMessage>) {
        let mut active: HashMap<String, (String, Arc<AtomicBool>)> = HashMap::new();
        let mut interval = tokio::time::interval(Duration::from_secs(RESCAN_INTERVAL_SECS));

        loop {
            interval.tick().await;
            let sessions = load_sessions(&self.root);
            let mut present = std::collections::HashSet::new();

            for s in sessions {
                present.insert(s.bot_id.clone());
                let needs_spawn = match active.get(&s.bot_id) {
                    Some((sec, _)) if sec == &s.secret => false,
                    Some((_, stop)) => {
                        stop.store(true, Ordering::Relaxed);
                        true
                    }
                    None => true,
                };
                if needs_spawn {
                    let stop = Arc::new(AtomicBool::new(false));
                    active.insert(s.bot_id.clone(), (s.secret.clone(), stop.clone()));
                    let root = self.root.clone();
                    let tx = sender.clone();
                    let bot_id = s.bot_id.clone();
                    let secret = s.secret.clone();
                    info!(bot_id = %bot_id, "spawning wecom SmartBot WS loop");
                    tokio::spawn(async move {
                        run_ws_loop(root, bot_id, secret, stop, tx).await;
                    });
                }
            }

            active.retain(|bid, (_, stop)| {
                if !present.contains(bid) {
                    info!(bot_id = %bid, "wecom session removed, stopping WS loop");
                    stop.store(true, Ordering::Relaxed);
                    false
                } else {
                    true
                }
            });
        }
    }
}

async fn run_ws_loop(
    root: PathBuf,
    bot_id: String,
    secret: String,
    shutdown: Arc<AtomicBool>,
    sender: mpsc::Sender<PluginMessage>,
) {
    let dedup = InboundDedup::new(Duration::from_secs(300), 10_000);
    while !shutdown.load(Ordering::Relaxed) {
        match connect_and_handle(&root, &bot_id, &secret, &shutdown, &dedup, &sender).await {
            Ok(()) => {
                if shutdown.load(Ordering::Relaxed) {
                    return;
                }
                info!(bot_id = %bot_id, "wecom WS closed, reconnecting...");
            }
            Err(e) => {
                error!(bot_id = %bot_id, error = %e, "wecom WS error, retrying...");
            }
        }
        for _ in 0..RECONNECT_DELAY_SECS {
            if shutdown.load(Ordering::Relaxed) {
                return;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
}

async fn connect_and_handle(
    root: &Path,
    bot_id: &str,
    secret: &str,
    shutdown: &AtomicBool,
    dedup: &InboundDedup,
    sender: &mpsc::Sender<PluginMessage>,
) -> CarrierResult<()> {
    let (ws_stream, _) = tokio_tungstenite::connect_async(WS_URL)
        .await
        .map_err(|e| CarrierError::Network(format!("wecom WS connect failed: {e}")))?;
    let (mut write, mut read) = ws_stream.split();

    let subscribe = SubscribeRequest {
        cmd: "aibot_subscribe".to_string(),
        headers: WsHeaders {
            req_id: uuid::Uuid::new_v4().to_string(),
        },
        body: SubscribeBody {
            bot_id: bot_id.to_string(),
            secret: secret.to_string(),
        },
    };
    write
        .send(Message::Text(serde_json::to_string(&subscribe).unwrap()))
        .await
        .map_err(|e| CarrierError::Network(format!("wecom subscribe send: {e}")))?;

    let sub_text = read
        .next()
        .await
        .ok_or_else(|| CarrierError::Network("wecom WS closed before subscribe ack".into()))?
        .map_err(|e| CarrierError::Network(format!("wecom subscribe read: {e}")))?
        .into_text()
        .map_err(|e| CarrierError::Network(format!("wecom subscribe non-text: {e}")))?;
    let sub_resp: serde_json::Value = serde_json::from_str(&sub_text)
        .map_err(|e| CarrierError::Serialization(format!("wecom subscribe parse: {e}")))?;
    if sub_resp["errcode"].as_i64() != Some(0) {
        return Err(CarrierError::Network(format!(
            "wecom subscribe error: {}",
            sub_resp["errmsg"].as_str().unwrap_or("unknown")
        )));
    }
    info!(bot_id = %bot_id, "wecom SmartBot WS subscribed");

    let mut ping_interval = tokio::time::interval(Duration::from_secs(PING_INTERVAL_SECS));
    loop {
        if shutdown.load(Ordering::Relaxed) {
            let _ = write.close().await;
            return Ok(());
        }
        tokio::select! {
            _ = ping_interval.tick() => {
                let ping = serde_json::json!({
                    "cmd": "ping",
                    "headers": { "req_id": uuid::Uuid::new_v4().to_string() }
                });
                write.send(Message::Text(ping.to_string())).await
                    .map_err(|e| CarrierError::Network(format!("wecom ping: {e}")))?;
            }
            frame = read.next() => {
                match frame {
                    Some(Ok(Message::Text(t))) => {
                        if let Err(e) = handle_ws_message(root, &t, bot_id, secret, dedup, sender).await {
                            warn!(bot_id = %bot_id, error = %e, "wecom message handling error");
                        }
                    }
                    Some(Ok(Message::Ping(d))) => {
                        let _ = write.send(Message::Pong(d)).await;
                    }
                    Some(Ok(Message::Close(_))) | None => return Ok(()),
                    Some(Err(e)) => return Err(CarrierError::Network(format!("wecom WS read: {e}"))),
                    _ => {}
                }
            }
        }
    }
}

async fn handle_ws_message(
    root: &Path,
    raw: &str,
    bot_id: &str,
    secret: &str,
    dedup: &InboundDedup,
    sender: &mpsc::Sender<PluginMessage>,
) -> CarrierResult<()> {
    let json: serde_json::Value = serde_json::from_str(raw)
        .map_err(|e| CarrierError::Serialization(format!("parse wecom ws json: {e}")))?;
    let cmd = json["cmd"].as_str().unwrap_or("");
    if cmd != "aibot_msg_callback" {
        return Ok(());
    }

    let body: MsgCallbackBody = serde_json::from_value(json["body"].clone())
        .map_err(|e| CarrierError::Serialization(format!("parse msg_callback: {e}")))?;
    if !dedup.check(&body.msgid) {
        return Ok(());
    }

    let user_id = body.from.userid.clone();
    let content = match body.msgtype.as_str() {
        "text" => {
            let text = body
                .content
                .as_ref()
                .and_then(|c| c.get("text")?.get("content")?.as_str())
                .unwrap_or("")
                .to_string();
            let text = if text.starts_with('@') {
                text.find(' ')
                    .map(|p| text[p + 1..].trim().to_string())
                    .unwrap_or(text)
            } else {
                text
            };
            if text.is_empty() {
                return Ok(());
            }
            PluginContent::Text(text)
        }
        "voice" => {
            let text = body
                .content
                .as_ref()
                .and_then(|c| c.get("voice")?.get("content")?.as_str())
                .unwrap_or("")
                .to_string();
            if text.is_empty() {
                return Ok(());
            }
            PluginContent::Text(text)
        }
        "image" => {
            let url = body
                .content
                .as_ref()
                .and_then(|c| c.get("image")?.get("image_url")?.as_str())
                .unwrap_or("")
                .to_string();
            let data = if !url.is_empty() && validate_https_url(&url).is_ok() {
                static MEDIA_HTTP: OnceLock<Client> = OnceLock::new();
                // Disable redirects (prevent 302 -> 127.0.0.1 SSRF) and cap image size to 16 MiB.
                let http = MEDIA_HTTP.get_or_init(|| {
                    Client::builder()
                        .redirect(reqwest::redirect::Policy::none())
                        .timeout(std::time::Duration::from_secs(20))
                        .build()
                        .unwrap_or_else(|_| crate::common::build_mobile_http_client(false))
                });
                match http.get(&url).send().await {
                    Ok(mut r) if r.status().is_success() => {
                        const MAX_IMG: usize = 16 * 1024 * 1024;
                        let mut buf = Vec::new();
                        let mut ok = true;
                        while let Ok(Some(chunk)) = r.chunk().await {
                            if buf.len().saturating_add(chunk.len()) > MAX_IMG {
                                ok = false;
                                break;
                            }
                            buf.extend_from_slice(&chunk);
                        }
                        ok.then_some(buf)
                    }
                    _ => None,
                }
            } else {
                None
            };
            PluginContent::Image {
                url,
                caption: None,
                data,
            }
        }
        _ => return Ok(()),
    };

    if let Some(ref url) = body.response_url {
        let key = format!("{bot_id}:{user_id}");
        response_urls()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, url.clone());
    }

    let ts_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;

    let mut metadata = HashMap::new();
    metadata.insert("bot_id".into(), serde_json::Value::String(bot_id.to_string()));
    if let Some(ref cid) = body.chat_id {
        metadata.insert("chat_id".into(), serde_json::Value::String(cid.clone()));
    }

    let msg = PluginMessage {
        channel_type: "wecom".to_string(),
        platform_message_id: body.msgid,
        sender_id: user_id.clone(),
        sender_name: user_id.clone(),
        bot_id: bot_id.to_string(),
        content,
        timestamp_ms: ts_ms,
        is_group: body.chattype == "group",
        thread_id: body.chat_id,
        metadata,
    };

    let _ = sender.send(msg).await;
    aibot_gateway::learn_chat_id_shared(root, bot_id, secret, &user_id).await;
    Ok(())
}
