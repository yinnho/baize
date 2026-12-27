//! aibot CLI 网关 — 企业微信 SmartBot 主动推送与会话映射面（迁自 opencarrier）。
//!
//! - 鉴权引导：POST `cgi-bin/aibot/cli/get_cli_config`，携带
//!   `sha256_hex(secret + bot_id + time + nonce)` 签名 → 返回 Bearer token。
//! - 网关调用：POST `https://qyapi.weixin.qq.com/cli<path>`，payload 字符串信封；
//!   token 失效（errcode 853004）静默换新重放一次。
//! - 双 ID 空间桥接：WS 回调 `from.userid` → 网关 `chat_id` 持久化于
//!   `<channel_root>/senders/<bot_id>/chat_ids.json`。

use crate::vocab::{CarrierError, CarrierResult};
use reqwest::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::{debug, warn};

const BOOTSTRAP_URL: &str = "https://qyapi.weixin.qq.com/cgi-bin/aibot/cli/get_cli_config";
const GATEWAY_BASE: &str = "https://qyapi.weixin.qq.com/cli";
const ERR_TOKEN_EXPIRED: i64 = 853004;
const ERR_NO_AUTHORIZATION: i64 = 850002;

#[derive(Debug)]
pub struct GatewayError {
    pub errcode: i64,
    pub errmsg: String,
    pub help_message: Option<String>,
}

impl std::fmt::Display for GatewayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "aibot gateway error {}: {}", self.errcode, self.errmsg)?;
        if self.errcode == ERR_NO_AUTHORIZATION {
            write!(
                f,
                " — bot creator must authorize this service in WeCom (help: {:?})",
                self.help_message.as_deref().unwrap_or("")
            )?;
        }
        Ok(())
    }
}

impl From<GatewayError> for CarrierError {
    fn from(e: GatewayError) -> Self {
        CarrierError::Network(e.to_string())
    }
}

static TOKENS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static CHAT_IDS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static LEARN_HTTP: std::sync::LazyLock<Client> = std::sync::LazyLock::new(Client::new);
static NONCE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn sign(secret: &str, bot_id: &str, time: u64, nonce: &str) -> String {
    let input = format!("{secret}{bot_id}{time}{nonce}");
    let digest = Sha256::digest(input.as_bytes());
    hex::encode(digest)
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

fn gen_nonce() -> String {
    let n = NONCE_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("cli_{}_{n:08x}", now_millis())
}

fn cli_info_header() -> String {
    serde_json::json!({
        "platform": "linux/arm64",
        "build_time": "2026-12-27T00:00:00Z",
        "commit_id": "baize",
        "version": "1.1.0",
        "distribution": "baize",
    })
    .to_string()
}

async fn bootstrap_token(http: &Client, bot_id: &str, secret: &str) -> CarrierResult<String> {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let nonce = gen_nonce();
    let body = serde_json::json!({
        "bot_id": bot_id,
        "time": time,
        "nonce": nonce,
        "signature": sign(secret, bot_id, time, &nonce),
        "bind_source": 2,
    });

    let resp: serde_json::Value = http
        .post(BOOTSTRAP_URL)
        .header("X-WeCom-Cli-Info", cli_info_header())
        .json(&body)
        .send()
        .await
        .map_err(|e| CarrierError::Network(format!("aibot bootstrap request: {e}")))?
        .json()
        .await
        .map_err(|e| CarrierError::Serialization(format!("aibot bootstrap parse: {e}")))?;

    let errcode = resp["errcode"].as_i64().unwrap_or(0);
    if errcode != 0 {
        return Err(CarrierError::Network(format!(
            "aibot bootstrap error {errcode}: {}",
            resp["errmsg"].as_str().unwrap_or("unknown")
        )));
    }
    resp["token"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| CarrierError::Serialization("aibot bootstrap: no token".into()))
}

fn cache_token(bot_id: &str, token: &str) {
    let map = TOKENS.get_or_init(|| Mutex::new(HashMap::new()));
    map.lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(bot_id.to_string(), token.to_string());
}

fn cached_token(bot_id: &str) -> Option<String> {
    let map = TOKENS.get_or_init(|| Mutex::new(HashMap::new()));
    map.lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(bot_id)
        .cloned()
}

fn unwrap_gateway_value(mut v: serde_json::Value) -> Result<serde_json::Value, GatewayError> {
    loop {
        if !v.is_object() {
            return Ok(v);
        }
        let errcode = v["errcode"].as_i64().unwrap_or(0);
        if errcode != 0 {
            return Err(GatewayError {
                errcode,
                errmsg: v["errmsg"].as_str().unwrap_or("unknown").to_string(),
                help_message: v["help_message"].as_str().map(str::to_string),
            });
        }
        let next = if let Some(s) = v.get("result").and_then(|x| x.as_str()) {
            serde_json::from_str::<serde_json::Value>(s).map_err(|e| GatewayError {
                errcode: 0,
                errmsg: format!("result unwrap parse: {e}"),
                help_message: None,
            })?
        } else if let Some(s) = v.get("results_json").and_then(|x| x.as_str()) {
            serde_json::from_str::<serde_json::Value>(s).map_err(|e| GatewayError {
                errcode: 0,
                errmsg: format!("results_json unwrap parse: {e}"),
                help_message: None,
            })?
        } else {
            if let Some(obj) = v.as_object_mut() {
                obj.remove("errcode");
                obj.remove("errmsg");
            }
            return Ok(v);
        };
        v = next;
    }
}

async fn call_with_token(
    http: &Client,
    token: &str,
    path: &str,
    payload: &serde_json::Value,
) -> Result<serde_json::Value, GatewayError> {
    let body = serde_json::json!({ "payload": payload.to_string() });
    let resp: serde_json::Value = http
        .post(format!("{GATEWAY_BASE}{path}"))
        .header("Authorization", format!("Bearer {token}"))
        .header("X-WeCom-Cli-Info", cli_info_header())
        .json(&body)
        .send()
        .await
        .map_err(|e| GatewayError {
            errcode: 0,
            errmsg: format!("network: {e}"),
            help_message: None,
        })?
        .json()
        .await
        .map_err(|e| GatewayError {
            errcode: 0,
            errmsg: format!("parse: {e}"),
            help_message: None,
        })?;
    unwrap_gateway_value(resp)
}

pub async fn gateway_call(
    http: &Client,
    bot_id: &str,
    secret: &str,
    path: &str,
    payload: &serde_json::Value,
) -> CarrierResult<serde_json::Value> {
    let token = match cached_token(bot_id) {
        Some(t) => t,
        None => {
            let t = bootstrap_token(http, bot_id, secret).await?;
            cache_token(bot_id, &t);
            t
        }
    };
    match call_with_token(http, &token, path, payload).await {
        Ok(v) => Ok(v),
        Err(e) if e.errcode == ERR_TOKEN_EXPIRED => {
            warn!(bot_id, "aibot token expired, re-bootstrapping");
            let t = bootstrap_token(http, bot_id, secret).await?;
            cache_token(bot_id, &t);
            call_with_token(http, &t, path, payload)
                .await
                .map_err(Into::into)
        }
        Err(e) => {
            debug!(bot_id, path, errcode = e.errcode, "aibot gateway error");
            Err(e.into())
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AibotSession {
    pub chat_id: String,
    #[serde(default)]
    pub chat_type: String,
    #[serde(default)]
    pub last_msg_time: String,
}

pub async fn list_sessions(
    http: &Client,
    bot_id: &str,
    secret: &str,
) -> CarrierResult<Vec<AibotSession>> {
    let v = gateway_call(
        http,
        bot_id,
        secret,
        "/message/aibot/sessions/list",
        &serde_json::json!({}),
    )
    .await?;
    #[derive(Deserialize)]
    struct Rsp {
        #[serde(default)]
        sessions: Vec<AibotSession>,
    }
    let rsp: Rsp = serde_json::from_value(v)
        .map_err(|e| CarrierError::Serialization(format!("sessions list parse: {e}")))?;
    Ok(rsp.sessions)
}

fn chat_id_map_path(channel_root: &Path, bot_id: &str) -> PathBuf {
    channel_root
        .join("senders")
        .join(bot_id)
        .join("chat_ids.json")
}

fn load_persisted_chat_id(channel_root: &Path, bot_id: &str, user_id: &str) -> Option<String> {
    let map: HashMap<String, String> =
        serde_json::from_str(&std::fs::read_to_string(chat_id_map_path(channel_root, bot_id)).ok()?)
            .ok()?;
    map.get(user_id).cloned()
}

fn persist_chat_id(channel_root: &Path, bot_id: &str, user_id: &str, chat_id: &str) {
    let path = chat_id_map_path(channel_root, bot_id);
    let mut map: HashMap<String, String> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    map.insert(user_id.to_string(), chat_id.to_string());
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_string_pretty(&map) {
        let _ = std::fs::write(&path, json);
    }
}

pub async fn resolve_single_chat(
    channel_root: &Path,
    http: &Client,
    bot_id: &str,
    secret: &str,
    user_id: &str,
) -> CarrierResult<String> {
    let key = format!("{bot_id}:{user_id}");
    if let Some(chat_id) = CHAT_IDS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .cloned()
    {
        return Ok(chat_id);
    }
    if let Some(chat_id) = load_persisted_chat_id(channel_root, bot_id, user_id) {
        CHAT_IDS
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, chat_id.clone());
        return Ok(chat_id);
    }
    let sessions = list_sessions(http, bot_id, secret).await?;
    sessions
        .iter()
        .find(|s| s.chat_type == "single" && s.chat_id == user_id)
        .map(|s| s.chat_id.clone())
        .ok_or_else(|| {
            CarrierError::InvalidInput(format!(
                "recipient {user_id} not resolvable on bot {bot_id}: needs inbound message to learn gateway chat_id"
            ))
        })
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn parse_cst_time(s: &str) -> Option<i64> {
    let mut it = s.split(|c: char| !c.is_ascii_digit());
    let y = it.next()?.parse::<i64>().ok()?;
    let mo = it.next()?.parse::<u32>().ok()?;
    let d = it.next()?.parse::<u32>().ok()?;
    let h = it.next().unwrap_or("0").parse::<i64>().ok()?;
    let mi = it.next().unwrap_or("0").parse::<i64>().ok()?;
    let sec = it.next().unwrap_or("0").parse::<i64>().ok()?;
    Some(days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + sec)
}

fn now_cst_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
        + 8 * 3600
}

pub async fn learn_chat_id(
    channel_root: &Path,
    http: &Client,
    bot_id: &str,
    secret: &str,
    user_id: &str,
) {
    let key = format!("{bot_id}:{user_id}");
    let map = CHAT_IDS.get_or_init(|| Mutex::new(HashMap::new()));
    if map
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(&key)
    {
        return;
    }
    let Ok(sessions) = list_sessions(http, bot_id, secret).await else {
        return;
    };
    let now = now_cst_unix();
    let hits: Vec<&AibotSession> = sessions
        .iter()
        .filter(|s| {
            s.chat_type == "single"
                && parse_cst_time(&s.last_msg_time)
                    .map(|t| (t - now).abs() <= 3)
                    .unwrap_or(false)
        })
        .collect();
    if let [only] = hits.as_slice() {
        map.lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, only.chat_id.clone());
        persist_chat_id(channel_root, bot_id, user_id, &only.chat_id);
        debug!(bot_id, user_id, chat_id = %only.chat_id, "learned wecom gateway chat_id");
    }
}

pub async fn learn_chat_id_shared(channel_root: &Path, bot_id: &str, secret: &str, user_id: &str) {
    learn_chat_id(channel_root, &LEARN_HTTP, bot_id, secret, user_id).await;
}

pub async fn send_markdown(
    http: &Client,
    bot_id: &str,
    secret: &str,
    chat_id: &str,
    content: &str,
) -> CarrierResult<()> {
    let payload = serde_json::json!({
        "chat_id": chat_id,
        "msg_type": "markdown",
        "markdown": { "content": content },
    });
    gateway_call(http, bot_id, secret, "/message/aibot/send", &payload).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_matches_sha256_reference() {
        let expected = hex::encode(Sha256::digest(b"secretbot11000cli_1_00000001"));
        assert_eq!(sign("secret", "bot1", 1000, "cli_1_00000001"), expected);
        assert_ne!(sign("s", "b", 1, "n1"), sign("s", "b", 1, "n2"));
    }

    #[test]
    fn unwrap_resolves_nested_and_errors() {
        let inner = serde_json::json!({ "success": true });
        let mid = serde_json::json!({ "errcode": 0, "result": inner.to_string() });
        let outer = serde_json::json!({ "errcode": 0, "results_json": mid.to_string() });
        let v = unwrap_gateway_value(outer).unwrap();
        assert_eq!(v["success"], serde_json::json!(true));

        let err = unwrap_gateway_value(serde_json::json!({
            "errcode": 850002,
            "errmsg": "no auth",
            "help_message": "https://work.weixin.qq.com/auth"
        }))
        .unwrap_err();
        assert_eq!(err.errcode, ERR_NO_AUTHORIZATION);
        assert!(err.to_string().contains("authorize this service"));

        let exp = unwrap_gateway_value(serde_json::json!({
            "errcode": 853004,
            "errmsg": "expired"
        }))
        .unwrap_err();
        assert_eq!(exp.errcode, ERR_TOKEN_EXPIRED);
    }

    #[test]
    fn parse_cst_time_handles_valid_and_invalid() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2026, 8, 19), 20684);
        assert_eq!(parse_cst_time("1970-01-01 08:00:00"), Some(28_800));
        assert_eq!(parse_cst_time("garbage"), None);
    }
}
