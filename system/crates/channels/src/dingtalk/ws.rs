//! DingTalk Stream WebSocket client, dynamic session watcher, and outbound send.

use crate::common::{
    build_mobile_http_client, detect_image_mime, get_cached_token, CachedToken, InboundDedup,
};
use crate::dingtalk::api;
use crate::dingtalk::models::*;
use crate::vocab::{CarrierError, CarrierResult, PluginContent, PluginMessage};
use futures::{SinkExt, StreamExt};
use reqwest::Client;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{error, info, warn};

const DEDUP_TTL: Duration = Duration::from_secs(60);
const MAX_BACKOFF: Duration = Duration::from_secs(60);
const RESCAN_INTERVAL_SECS: u64 = 5;

pub struct AccessTokenCache {
    app_key: String,
    app_secret: String,
    http: Client,
    token: Mutex<Option<CachedToken>>,
}

impl AccessTokenCache {
    pub fn new(app_key: String, app_secret: String) -> Self {
        Self {
            app_key,
            app_secret,
            http: build_mobile_http_client(false),
            token: Mutex::new(None),
        }
    }

    pub async fn get_token(&self) -> CarrierResult<String> {
        let http = self.http.clone();
        let app_key = self.app_key.clone();
        let app_secret = self.app_secret.clone();
        get_cached_token(
            &self.token,
            Duration::from_secs(TOKEN_REFRESH_AHEAD_SECS),
            move || async move {
                let resp = api::get_access_token(&http, &app_key, &app_secret).await?;
                let token = resp.access_token.ok_or_else(|| {
                    CarrierError::Network("missing accessToken in dingtalk response".into())
                })?;
                Ok((token, resp.expire_in.unwrap_or(7200)))
            },
        )
        .await
    }
}

/// Read all valid DingTalk sessions under `<root>/senders/*/session.json`.
pub fn load_sessions(root: &Path) -> Vec<DingTalkSessionFile> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root.join("senders")) else {
        return out;
    };
    for ent in rd.flatten() {
        let sp = ent.path().join("session.json");
        let Ok(raw) = std::fs::read_to_string(&sp) else {
            continue;
        };
        let Ok(sf) = serde_json::from_str::<DingTalkSessionFile>(&raw) else {
            continue;
        };
        if !sf.app_key.trim().is_empty() && !sf.app_secret.trim().is_empty() {
            out.push(sf);
        }
    }
    out.sort_by(|a, b| a.app_key.cmp(&b.app_key));
    out
}

pub fn find_bind_agent(root: &Path, app_key: &str) -> Option<String> {
    load_sessions(root)
        .into_iter()
        .find(|s| s.app_key == app_key)
        .and_then(|s| s.bind_agent)
        .filter(|a| !a.trim().is_empty())
}

pub fn status_list(root: &Path) -> Vec<serde_json::Value> {
    load_sessions(root)
        .into_iter()
        .map(|s| {
            serde_json::json!({
                "channel": "dingtalk",
                "app_key": s.app_key,
                "bind_agent": s.bind_agent,
                "created_at": s.created_at,
            })
        })
        .collect()
}

/// Synchronous reply entry point used by both `daemon` and `aginx-channels send dingtalk`.
pub fn send_reply(root: &Path, bot_id: &str, user_id: &str, text: &str) -> CarrierResult<()> {
    let sessions = load_sessions(root);
    let session = if bot_id.trim().is_empty() {
        sessions.into_iter().next()
    } else {
        sessions.into_iter().find(|s| s.app_key == bot_id)
    }
    .ok_or_else(|| {
        CarrierError::InvalidInput(format!("未找到钉钉会话（app_key={bot_id:?}）"))
    })?;

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| CarrierError::Internal(format!("tokio runtime: {e}")))?;

    rt.block_on(async move {
        let cache = AccessTokenCache::new(session.app_key.clone(), session.app_secret.clone());
        let token = cache.get_token().await?;
        api::send_direct_message(&cache.http, &token, &session.app_key, user_id, text).await
    })
}

/// Dynamic session watcher that rescans `<root>/senders/*/session.json` every 5s.
pub struct DingTalkSessionWatcher {
    root: PathBuf,
}

impl DingTalkSessionWatcher {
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
                present.insert(s.app_key.clone());
                let needs_spawn = match active.get(&s.app_key) {
                    Some((sec, _)) if sec == &s.app_secret => false,
                    Some((_, stop)) => {
                        stop.store(true, Ordering::Relaxed);
                        true
                    }
                    None => true,
                };
                if needs_spawn {
                    let stop = Arc::new(AtomicBool::new(false));
                    active.insert(s.app_key.clone(), (s.app_secret.clone(), stop.clone()));
                    let tx = sender.clone();
                    let cache =
                        Arc::new(AccessTokenCache::new(s.app_key.clone(), s.app_secret.clone()));
                    let client = DingTalkWsClient::new(s.app_key.clone(), cache, stop);
                    info!(app_key = %s.app_key, "spawning dingtalk Stream WS loop");
                    tokio::spawn(async move {
                        client.run(&tx).await;
                    });
                }
            }

            active.retain(|ak, (_, stop)| {
                if !present.contains(ak) {
                    info!(app_key = %ak, "dingtalk session removed, stopping WS loop");
                    stop.store(true, Ordering::Relaxed);
                    false
                } else {
                    true
                }
            });
        }
    }
}

struct DingTalkWsClient {
    bot_id: String,
    token_cache: Arc<AccessTokenCache>,
    shutdown: Arc<AtomicBool>,
    dedup: InboundDedup,
}

impl DingTalkWsClient {
    fn new(bot_id: String, token_cache: Arc<AccessTokenCache>, shutdown: Arc<AtomicBool>) -> Self {
        Self {
            bot_id,
            token_cache,
            shutdown,
            dedup: InboundDedup::new(DEDUP_TTL, 10_000),
        }
    }

    async fn run(&self, sender: &mpsc::Sender<PluginMessage>) {
        let mut backoff = Duration::from_secs(5);
        loop {
            if self.shutdown.load(Ordering::Relaxed) {
                return;
            }
            match self.connect_and_listen(sender).await {
                Ok(()) => {
                    if self.shutdown.load(Ordering::Relaxed) {
                        return;
                    }
                    warn!(tenant = %self.bot_id, "dingtalk WS disconnected, reconnecting...");
                }
                Err(e) => {
                    error!(tenant = %self.bot_id, error = %e, "dingtalk WS error");
                }
            }
            let mut waited = Duration::ZERO;
            while waited < backoff {
                if self.shutdown.load(Ordering::Relaxed) {
                    return;
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
                waited += Duration::from_secs(1);
            }
            backoff = (backoff * 2).min(MAX_BACKOFF);
        }
    }

    async fn connect_and_listen(&self, sender: &mpsc::Sender<PluginMessage>) -> CarrierResult<()> {
        let token = self.token_cache.get_token().await?;
        let gw = api::open_gateway(
            &self.token_cache.http,
            &token,
            &self.token_cache.app_key,
            &self.token_cache.app_secret,
        )
        .await?;
        let endpoint = gw
            .endpoint
            .ok_or_else(|| CarrierError::InvalidInput("missing dingtalk endpoint".into()))?;
        let ticket = gw
            .ticket
            .ok_or_else(|| CarrierError::InvalidInput("missing dingtalk ticket".into()))?;
        let ws_url = format!("{endpoint}?ticket={ticket}");

        let (ws_stream, _) = connect_async(&ws_url)
            .await
            .map_err(|e| CarrierError::Network(format!("dingtalk WS connect failed: {e}")))?;
        info!(tenant = %self.bot_id, "dingtalk Stream WS connected");

        let (mut write, mut read) = ws_stream.split();
        loop {
            if self.shutdown.load(Ordering::Relaxed) {
                let _ = write.close().await;
                return Ok(());
            }
            match read.next().await {
                None | Some(Ok(Message::Close(_))) => return Ok(()),
                Some(Ok(Message::Text(text))) => {
                    self.handle_text_frame(&text, &mut write, sender).await;
                }
                Some(Ok(Message::Ping(d))) => {
                    let _ = write.send(Message::Pong(d)).await;
                }
                Some(Err(e)) => return Err(CarrierError::Network(format!("dingtalk WS read: {e}"))),
                _ => {}
            }
        }
    }

    async fn handle_text_frame(
        &self,
        text: &str,
        write: &mut futures::stream::SplitSink<
            tokio_tungstenite::WebSocketStream<
                tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
            >,
            Message,
        >,
        sender: &mpsc::Sender<PluginMessage>,
    ) {
        let Ok(frame) = serde_json::from_str::<WsDownStream>(text) else {
            return;
        };
        let frame_type = frame.r#type.as_deref().unwrap_or("");
        let message_id = frame
            .headers
            .as_ref()
            .and_then(|h| h.message_id.clone())
            .or(frame.message_id.clone())
            .unwrap_or_default();
        let topic = frame
            .headers
            .as_ref()
            .and_then(|h| h.topic.as_deref())
            .unwrap_or("");

        match frame_type {
            "SYSTEM" => {
                if topic == "ping" {
                    if let Ok(ack) = serde_json::to_string(&serde_json::json!({
                        "code": 200,
                        "headers": frame.headers,
                        "message": "OK",
                        "data": frame.data
                    })) {
                        let _ = write.send(Message::Text(ack)).await;
                    }
                }
            }
            "CALLBACK" => {
                if !message_id.is_empty() {
                    let ack = WsAck::for_message(&message_id);
                    if let Ok(ack_json) = serde_json::to_string(&ack) {
                        let _ = write.send(Message::Text(ack_json)).await;
                    }
                }
                if topic == TOPIC_ROBOT {
                    self.dispatch_callback(&message_id, &frame, sender).await;
                }
            }
            _ => {}
        }
    }

    async fn dispatch_callback(
        &self,
        message_id: &str,
        frame: &WsDownStream,
        sender: &mpsc::Sender<PluginMessage>,
    ) {
        let Some(data_str) = frame.data.as_deref().filter(|s| !s.is_empty()) else {
            return;
        };
        let Ok(msg) = serde_json::from_str::<DingTalkInboundMessage>(data_str) else {
            return;
        };
        if !message_id.is_empty() && !self.dedup.check(message_id) {
            return;
        }

        let msg_type = msg.msgtype.as_deref().unwrap_or("");
        let content = match msg_type {
            "text" => {
                let text = msg
                    .text
                    .as_ref()
                    .and_then(|t| t.content.as_deref())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if text.is_empty() {
                    return;
                }
                PluginContent::Text(text)
            }
            "picture" => {
                let code = msg
                    .picture
                    .as_ref()
                    .and_then(|p| p.download_code.as_deref())
                    .unwrap_or("")
                    .to_string();
                if code.is_empty() {
                    PluginContent::Image {
                        url: String::new(),
                        caption: None,
                        data: None,
                    }
                } else {
                    match self.download_media(&code).await {
                        Ok(raw) => {
                            let mime = detect_image_mime(&raw);
                            let b64 = base64::Engine::encode(
                                &base64::engine::general_purpose::STANDARD,
                                &raw,
                            );
                            PluginContent::Image {
                                url: format!("data:{mime};base64,{b64}"),
                                caption: None,
                                data: Some(raw),
                            }
                        }
                        Err(_) => PluginContent::Image {
                            url: String::new(),
                            caption: None,
                            data: None,
                        },
                    }
                }
            }
            "file" => {
                let code = msg
                    .file
                    .as_ref()
                    .and_then(|f| f.download_code.as_deref())
                    .unwrap_or("")
                    .to_string();
                let name = msg
                    .file
                    .as_ref()
                    .and_then(|f| f.file_name.as_deref())
                    .unwrap_or("")
                    .to_string();
                let data = if !code.is_empty() {
                    self.download_media(&code).await.ok()
                } else {
                    None
                };
                PluginContent::File {
                    url: code,
                    filename: name,
                    data,
                }
            }
            _ => return,
        };

        let sender_id_raw = msg.sender_id.clone().unwrap_or_default();
        let user_id = msg
            .sender_staff_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&sender_id_raw)
            .to_string();
        if user_id.is_empty() {
            return;
        }
        let sender_nick = msg
            .sender_nick
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| user_id.clone());
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        let plugin_msg = PluginMessage {
            channel_type: "dingtalk".to_string(),
            platform_message_id: message_id.to_string(),
            sender_id: user_id,
            sender_name: sender_nick,
            bot_id: self.bot_id.clone(),
            content,
            timestamp_ms: ts_ms,
            is_group: msg.conversation_type.as_deref() == Some("2"),
            thread_id: msg.conversation_id,
            metadata: Default::default(),
        };
        let _ = sender.send(plugin_msg).await;
    }

    async fn download_media(&self, code: &str) -> CarrierResult<Vec<u8>> {
        let token = self.token_cache.get_token().await?;
        api::download_media(&self.token_cache.http, &token, code).await
    }
}
