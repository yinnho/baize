//! Feishu/Lark WebSocket v2 client, dynamic session watcher, and outbound send.

use crate::common::{
    build_mobile_http_client, detect_image_mime, get_cached_token, CachedToken, InboundDedup,
};
use crate::feishu::api;
use crate::feishu::models::*;
use crate::feishu::pbbp2::*;
use crate::vocab::{CarrierError, CarrierResult, PluginContent, PluginMessage};
use futures::{SinkExt, StreamExt};
use reqwest::Client;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{error, info, warn};

const DEDUP_TTL: Duration = Duration::from_secs(300);
const MAX_BACKOFF: Duration = Duration::from_secs(60);
const DEFAULT_PING_INTERVAL: Duration = Duration::from_secs(120);
const RESCAN_INTERVAL_SECS: u64 = 5;

pub struct BotTokenCache {
    app_id: String,
    app_secret: String,
    api_base: String,
    http: Client,
    token: Mutex<Option<CachedToken>>,
}

impl BotTokenCache {
    pub fn new(app_id: String, app_secret: String, api_base: &str) -> Self {
        Self {
            app_id,
            app_secret,
            api_base: api_base.to_string(),
            http: build_mobile_http_client(false),
            token: Mutex::new(None),
        }
    }

    pub async fn get_token(&self) -> CarrierResult<String> {
        let http = self.http.clone();
        let api_base = self.api_base.clone();
        let app_id = self.app_id.clone();
        let app_secret = self.app_secret.clone();
        get_cached_token(
            &self.token,
            Duration::from_secs(TOKEN_REFRESH_AHEAD_SECS),
            move || async move {
                let resp = api::get_tenant_token(&http, &api_base, &app_id, &app_secret).await?;
                if resp.code != 0 {
                    return Err(CarrierError::Network(format!(
                        "feishu token API error {}: {}",
                        resp.code, resp.msg
                    )));
                }
                let token = resp.tenant_access_token.ok_or_else(|| {
                    CarrierError::Network("missing tenant_access_token".into())
                })?;
                Ok((token, resp.expire.unwrap_or(7200)))
            },
        )
        .await
    }
}

/// Read all valid Feishu sessions under `<root>/senders/*/session.json`.
pub fn load_sessions(root: &Path) -> Vec<FeishuSessionFile> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root.join("senders")) else {
        return out;
    };
    for ent in rd.flatten() {
        let sp = ent.path().join("session.json");
        let Ok(raw) = std::fs::read_to_string(&sp) else {
            continue;
        };
        let Ok(sf) = serde_json::from_str::<FeishuSessionFile>(&raw) else {
            continue;
        };
        if !sf.app_id.trim().is_empty() && !sf.app_secret.trim().is_empty() {
            out.push(sf);
        }
    }
    out.sort_by(|a, b| a.app_id.cmp(&b.app_id));
    out
}

pub fn find_bind_agent(root: &Path, app_id: &str) -> Option<String> {
    load_sessions(root)
        .into_iter()
        .find(|s| s.app_id == app_id)
        .and_then(|s| s.bind_agent)
        .filter(|a| !a.trim().is_empty())
}

pub fn status_list(root: &Path) -> Vec<serde_json::Value> {
    load_sessions(root)
        .into_iter()
        .map(|s| {
            serde_json::json!({
                "channel": "feishu",
                "app_id": s.app_id,
                "brand": s.brand,
                "bind_agent": s.bind_agent,
                "created_at": s.created_at,
            })
        })
        .collect()
}

/// Synchronous reply entry point used by both `daemon` and `aginx-channels send feishu`.
pub fn send_reply(root: &Path, bot_id: &str, user_id: &str, text: &str) -> CarrierResult<()> {
    let sessions = load_sessions(root);
    let session = if bot_id.trim().is_empty() {
        sessions.into_iter().next()
    } else {
        sessions.into_iter().find(|s| s.app_id == bot_id)
    }
    .ok_or_else(|| {
        CarrierError::InvalidInput(format!("未找到飞书会话（app_id={bot_id:?}）"))
    })?;

    let receive_id_type = if user_id.starts_with("oc_") {
        "chat_id"
    } else {
        "open_id"
    };
    let content = serde_json::json!({ "text": text }).to_string();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| CarrierError::Internal(format!("tokio runtime: {e}")))?;

    rt.block_on(async move {
        let cache = BotTokenCache::new(
            session.app_id.clone(),
            session.app_secret.clone(),
            session.api_base(),
        );
        let token = cache.get_token().await?;
        let resp = api::send_message(
            &cache.http,
            &token,
            &cache.api_base,
            user_id,
            receive_id_type,
            "text",
            &content,
        )
        .await?;
        if resp.code != 0 {
            return Err(CarrierError::Network(format!(
                "feishu send error {}: {}",
                resp.code, resp.msg
            )));
        }
        Ok(())
    })
}

/// Dynamic session watcher that rescans `<root>/senders/*/session.json` every 5s.
pub struct FeishuSessionWatcher {
    root: PathBuf,
}

impl FeishuSessionWatcher {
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
                present.insert(s.app_id.clone());
                let needs_spawn = match active.get(&s.app_id) {
                    Some((sec, _)) if sec == &s.app_secret => false,
                    Some((_, stop)) => {
                        stop.store(true, Ordering::Relaxed);
                        true
                    }
                    None => true,
                };
                if needs_spawn {
                    let stop = Arc::new(AtomicBool::new(false));
                    active.insert(s.app_id.clone(), (s.app_secret.clone(), stop.clone()));
                    let tx = sender.clone();
                    let cache = Arc::new(BotTokenCache::new(
                        s.app_id.clone(),
                        s.app_secret.clone(),
                        s.api_base(),
                    ));
                    let client = FeishuWsClient::new(s.app_id.clone(), cache, stop);
                    info!(app_id = %s.app_id, "spawning feishu WS loop");
                    tokio::spawn(async move {
                        client.run(&tx).await;
                    });
                }
            }

            active.retain(|aid, (_, stop)| {
                if !present.contains(aid) {
                    info!(app_id = %aid, "feishu session removed, stopping WS loop");
                    stop.store(true, Ordering::Relaxed);
                    false
                } else {
                    true
                }
            });
        }
    }
}

struct FeishuWsClient {
    bot_id: String,
    token_cache: Arc<BotTokenCache>,
    shutdown: Arc<AtomicBool>,
    dedup: InboundDedup,
}

impl FeishuWsClient {
    fn new(bot_id: String, token_cache: Arc<BotTokenCache>, shutdown: Arc<AtomicBool>) -> Self {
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
                    warn!(tenant = %self.bot_id, "feishu WS disconnected, reconnecting...");
                }
                Err(e) => {
                    error!(tenant = %self.bot_id, error = %e, "feishu WS error");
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
        let ws_resp = api::get_ws_endpoint(
            &self.token_cache.http,
            &self.token_cache.app_id,
            &self.token_cache.app_secret,
            &self.token_cache.api_base,
        )
        .await?;
        if ws_resp.code != 0 {
            return Err(CarrierError::Network(format!(
                "feishu ws/endpoint error {}: {}",
                ws_resp.code, ws_resp.msg
            )));
        }
        let ws_url = ws_resp
            .data
            .and_then(|d| d.url)
            .ok_or_else(|| CarrierError::InvalidInput("missing feishu ws url".into()))?;
        let service_id = parse_service_id(&ws_url).unwrap_or(0);

        let (ws_stream, _) = connect_async(&ws_url)
            .await
            .map_err(|e| CarrierError::Network(format!("feishu WS connect failed: {e}")))?;
        info!(tenant = %self.bot_id, service_id, "feishu WS connected");

        let (mut write, mut read) = ws_stream.split();
        let mut ping_interval = tokio::time::interval(DEFAULT_PING_INTERVAL);
        ping_interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut fragments = FragmentCache::new();

        loop {
            if self.shutdown.load(Ordering::Relaxed) {
                let _ = write.close().await;
                return Ok(());
            }
            tokio::select! {
                msg_result = read.next() => {
                    match msg_result {
                        None | Some(Ok(Message::Close(_))) => return Ok(()),
                        Some(Ok(Message::Binary(data))) => {
                            self.handle_binary_frame(&data, &mut write, &mut fragments, sender).await;
                        }
                        Some(Ok(Message::Ping(d))) => {
                            let _ = write.send(Message::Pong(d)).await;
                        }
                        Some(Err(e)) => return Err(CarrierError::Network(format!("feishu WS read: {e}"))),
                        _ => {}
                    }
                }
                _ = ping_interval.tick() => {
                    let ping = Pbbp2Frame::ping(service_id).encode();
                    write.send(Message::Binary(ping)).await
                        .map_err(|e| CarrierError::Network(format!("feishu ping failed: {e}")))?;
                }
            }
        }
    }

    async fn handle_binary_frame(
        &self,
        data: &[u8],
        write: &mut futures::stream::SplitSink<
            tokio_tungstenite::WebSocketStream<
                tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
            >,
            Message,
        >,
        fragments: &mut FragmentCache,
        sender: &mpsc::Sender<PluginMessage>,
    ) {
        let Some(frame) = Pbbp2Frame::decode(data) else {
            return;
        };
        if frame.method != METHOD_DATA {
            return;
        }
        let start = std::time::Instant::now();
        let message_id = frame.header("message_id").unwrap_or("").to_string();
        let seq: usize = frame.header("seq").and_then(|v| v.parse().ok()).unwrap_or(0);
        let sum: usize = frame.header("sum").and_then(|v| v.parse().ok()).unwrap_or(1);

        let payload = match fragments.add(&message_id, seq, sum, frame.payload.clone()) {
            Some(p) => p,
            None => {
                let ack = Pbbp2Frame::ack_for(&frame, start.elapsed().as_millis() as i64);
                let _ = write.send(Message::Binary(ack.encode())).await;
                return;
            }
        };

        let ack = Pbbp2Frame::ack_for(&frame, start.elapsed().as_millis() as i64);
        let _ = write.send(Message::Binary(ack.encode())).await;

        let payload_str = String::from_utf8_lossy(&payload);
        self.dispatch_event(&payload_str, sender).await;
    }

    async fn dispatch_event(&self, payload_str: &str, sender: &mpsc::Sender<PluginMessage>) {
        let Ok(event) = serde_json::from_str::<serde_json::Value>(payload_str) else {
            return;
        };
        let event_type = event
            .get("header")
            .and_then(|h| h.get("event_type"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if event_type != "im.message.receive_v1" {
            return;
        }
        let Some(message) = event.get("event").and_then(|e| e.get("message")) else {
            return;
        };
        let Some(msg_id) = message
            .get("message_id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        else {
            return;
        };
        if !self.dedup.check(msg_id) {
            return;
        }

        let msg_type = message
            .get("message_type")
            .or_else(|| message.get("msg_type"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let content_json: Option<serde_json::Value> = message
            .get("content")
            .and_then(|c| c.as_str())
            .and_then(|c| serde_json::from_str(c).ok());

        let content = match msg_type {
            "text" => {
                let text = content_json
                    .as_ref()
                    .and_then(|v| v.get("text")?.as_str())
                    .unwrap_or("")
                    .to_string();
                if text.is_empty() {
                    return;
                }
                PluginContent::Text(text)
            }
            "image" => {
                let image_key = content_json
                    .as_ref()
                    .and_then(|v| v.get("image_key")?.as_str())
                    .unwrap_or("")
                    .to_string();
                if image_key.is_empty() {
                    PluginContent::Image {
                        url: String::new(),
                        caption: None,
                        data: None,
                    }
                } else {
                    match self.download_media(&image_key, "image").await {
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
                let file_key = content_json
                    .as_ref()
                    .and_then(|v| v.get("file_key")?.as_str())
                    .unwrap_or("")
                    .to_string();
                let file_name = content_json
                    .as_ref()
                    .and_then(|v| v.get("file_name")?.as_str())
                    .unwrap_or("")
                    .to_string();
                let data = if !file_key.is_empty() {
                    self.download_media(&file_key, "file").await.ok()
                } else {
                    None
                };
                PluginContent::File {
                    url: file_key,
                    filename: file_name,
                    data,
                }
            }
            "audio" => {
                let file_key = content_json
                    .as_ref()
                    .and_then(|v| v.get("file_key")?.as_str())
                    .unwrap_or("")
                    .to_string();
                PluginContent::Voice {
                    url: file_key,
                    duration_seconds: 0,
                }
            }
            _ => return,
        };

        let open_id = event
            .get("event")
            .and_then(|e| e.get("sender"))
            .and_then(|s| s.get("sender_id"))
            .and_then(|sid| sid.get("open_id"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if open_id.is_empty() {
            return;
        }
        let chat_type = message
            .get("chat_type")
            .and_then(|v| v.as_str())
            .unwrap_or("p2p");
        let ts_ms = message
            .get("create_time")
            .and_then(|v| v.as_str())
            .and_then(|t| t.parse::<u64>().ok())
            .unwrap_or_else(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64
            });

        let msg = PluginMessage {
            channel_type: "feishu".to_string(),
            platform_message_id: msg_id.to_string(),
            sender_id: open_id.to_string(),
            sender_name: open_id.to_string(),
            bot_id: self.bot_id.clone(),
            content,
            timestamp_ms: ts_ms,
            is_group: chat_type == "group",
            thread_id: message
                .get("chat_id")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            metadata: Default::default(),
        };
        let _ = sender.send(msg).await;
    }

    async fn download_media(&self, key: &str, kind: &str) -> CarrierResult<Vec<u8>> {
        let token = self.token_cache.get_token().await?;
        match kind {
            "image" => {
                api::download_image(&self.token_cache.http, &token, &self.token_cache.api_base, key)
                    .await
            }
            "file" => {
                api::download_file(&self.token_cache.http, &token, &self.token_cache.api_base, key)
                    .await
            }
            _ => Err(CarrierError::InvalidInput(format!("unknown media kind: {kind}"))),
        }
    }
}

fn parse_service_id(url: &str) -> Option<i32> {
    url.split("service_id=")
        .nth(1)?
        .split('&')
        .next()
        .and_then(|v| v.parse().ok())
}
