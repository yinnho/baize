//! 企业微信 SmartBot 扫码自动创建智能机器人（零配置获取 `bot_id` + `secret`）。
//!
//! 协议同 opencarrier `wecom_smartbot_generate` / `wecom_smartbot_poll`：
//! 1. `GET https://work.weixin.qq.com/ai/qc/generate?source=wecom_cli_external&plat=1`
//! 2. `GET https://work.weixin.qq.com/ai/qc/query_result?scode={scode}`

use crate::common::{atomic_write_json_0600, build_http_client, now_unix_secs};
use crate::vocab::{CarrierError, CarrierResult};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{Duration, Instant};

const GENERATE_URL: &str =
    "https://work.weixin.qq.com/ai/qc/generate?source=wecom_cli_external&plat=1";
const POLL_URL_PREFIX: &str = "https://work.weixin.qq.com/ai/qc/query_result?scode=";
const MAX_REFRESHES: usize = 3;
const TOTAL_TIMEOUT_SECS: u64 = 480;

/// Session file persisted at `/home/channels/wecom/senders/<bot_id>/session.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WecomSessionFile {
    #[serde(default = "default_channel")]
    pub channel: String,
    #[serde(default = "default_mode")]
    pub mode: String,
    pub bot_id: String,
    pub secret: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind_agent: Option<String>,
    #[serde(default)]
    pub created_at: u64,
}

fn default_channel() -> String {
    "wecom".to_string()
}

fn default_mode() -> String {
    "smartbot".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WecomPollStatus {
    Pending,
    Scanned,
    Success { bot_id: String, secret: String },
    Expired,
}

/// Extract `(scode, auth_url)` from WeCom `qc/generate` JSON response.
pub fn parse_generate_response(data: &serde_json::Value) -> CarrierResult<(String, String)> {
    let inner = data.get("data").unwrap_or(data);
    let scode = inner
        .get("scode")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if scode.is_empty() {
        return Err(CarrierError::Network(
            "企业微信 API 返回了空的 scode".to_string(),
        ));
    }
    let auth_url = inner
        .get("auth_url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            format!(
                "https://work.weixin.qq.com/ai/qc/gen?source=wecom_cli_external&scode={scode}"
            )
        });
    Ok((scode.to_string(), auth_url))
}

/// Parse WeCom `qc/query_result` JSON response.
pub fn parse_poll_response(data: &serde_json::Value) -> WecomPollStatus {
    let inner = data.get("data").unwrap_or(data);
    let status = inner
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match status.as_str() {
        "success" | "confirmed" => {
            if let Some(info) = inner.get("bot_info") {
                let bot_id = info
                    .get("botid")
                    .or_else(|| info.get("bot_id"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .unwrap_or("");
                let secret = info
                    .get("secret")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .unwrap_or("");
                if !bot_id.is_empty() && !secret.is_empty() {
                    return WecomPollStatus::Success {
                        bot_id: bot_id.to_string(),
                        secret: secret.to_string(),
                    };
                }
            }
            WecomPollStatus::Pending
        }
        "scanned" | "scaned" => WecomPollStatus::Scanned,
        "expired" | "timeout" | "cancel" | "canceled" | "fail" => WecomPollStatus::Expired,
        _ => WecomPollStatus::Pending,
    }
}

/// Run the interactive WeCom SmartBot QR login flow, persisting credentials into
/// `<root>/senders/<bot_id>/session.json`.
pub async fn qr_login(
    root: &Path,
    bind_agent: Option<&str>,
    on_qr: Option<&dyn Fn(&str)>,
    on_status: Option<&dyn Fn(&str)>,
) -> CarrierResult<(String, String)> {
    let http = build_http_client();
    let deadline = Instant::now() + Duration::from_secs(TOTAL_TIMEOUT_SECS);
    let mut refreshes = 0usize;

    loop {
        if Instant::now() >= deadline {
            return Err(CarrierError::Network("企业微信扫码超时".into()));
        }

        let resp_text = http
            .get(GENERATE_URL)
            .send()
            .await
            .map_err(|e| CarrierError::Network(format!("请求企业微信二维码失败: {e}")))?
            .text()
            .await
            .map_err(|e| CarrierError::Network(format!("读取企业微信二维码响应失败: {e}")))?;
        let data: serde_json::Value = serde_json::from_str(&resp_text)
            .map_err(|e| CarrierError::Serialization(format!("解析企业微信二维码响应失败: {e}")))?;
        let (scode, auth_url) = parse_generate_response(&data)?;

        if let Some(cb) = on_qr {
            cb(&auth_url);
        }

        let poll_url = format!("{POLL_URL_PREFIX}{}", urlencoding::encode(&scode));
        let mut notified_scanned = false;

        loop {
            if Instant::now() >= deadline {
                return Err(CarrierError::Network("企业微信扫码超时".into()));
            }
            tokio::time::sleep(Duration::from_secs(2)).await;

            let poll_text = match http.get(&poll_url).send().await {
                Ok(r) => match r.text().await {
                    Ok(t) => t,
                    Err(_) => continue,
                },
                Err(_) => continue,
            };
            let Ok(poll_json) = serde_json::from_str::<serde_json::Value>(&poll_text) else {
                continue;
            };

            match parse_poll_response(&poll_json) {
                WecomPollStatus::Pending => {}
                WecomPollStatus::Scanned => {
                    if !notified_scanned {
                        notified_scanned = true;
                        if let Some(cb) = on_status {
                            cb("scanned");
                        }
                    }
                }
                WecomPollStatus::Expired => {
                    refreshes += 1;
                    if refreshes > MAX_REFRESHES {
                        return Err(CarrierError::Network(
                            "企业微信二维码多次过期，请重新发起扫码".into(),
                        ));
                    }
                    break;
                }
                WecomPollStatus::Success { bot_id, secret } => {
                    let session = WecomSessionFile {
                        channel: "wecom".to_string(),
                        mode: "smartbot".to_string(),
                        bot_id: bot_id.clone(),
                        secret,
                        bind_agent: bind_agent.map(str::to_string),
                        created_at: now_unix_secs(),
                    };
                    let dest = root.join("senders").join(&bot_id).join("session.json");
                    atomic_write_json_0600(&dest, &session)?;
                    let msg = format!("企业微信智能机器人已接入（bot_id={bot_id}）");
                    return Ok((msg, bot_id));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_generate_response_handles_explicit_and_fallback_urls() {
        let with_url = serde_json::json!({
            "data": { "scode": "abc123", "auth_url": "https://work.weixin.qq.com/ai/custom" }
        });
        let (sc, url) = parse_generate_response(&with_url).unwrap();
        assert_eq!(sc, "abc123");
        assert_eq!(url, "https://work.weixin.qq.com/ai/custom");

        let fallback = serde_json::json!({ "data": { "scode": "xyz789" } });
        let (sc2, url2) = parse_generate_response(&fallback).unwrap();
        assert_eq!(sc2, "xyz789");
        assert!(url2.contains("scode=xyz789"));

        // Negative: empty scode must fail
        assert!(parse_generate_response(&serde_json::json!({"data": {}})).is_err());
    }

    #[test]
    fn parse_poll_response_handles_all_states() {
        assert_eq!(
            parse_poll_response(&serde_json::json!({"data": {"status": "waiting"}})),
            WecomPollStatus::Pending
        );
        assert_eq!(
            parse_poll_response(&serde_json::json!({"data": {"status": "scanned"}})),
            WecomPollStatus::Scanned
        );
        assert_eq!(
            parse_poll_response(&serde_json::json!({"data": {"status": "expired"}})),
            WecomPollStatus::Expired
        );
        assert_eq!(
            parse_poll_response(&serde_json::json!({
                "data": {
                    "status": "success",
                    "bot_info": { "botid": "bot_1", "secret": "sec_1" }
                }
            })),
            WecomPollStatus::Success {
                bot_id: "bot_1".into(),
                secret: "sec_1".into()
            }
        );
        // Negative: success without credentials stays pending
        assert_eq!(
            parse_poll_response(&serde_json::json!({"data": {"status": "success", "bot_info": {}}})),
            WecomPollStatus::Pending
        );
    }
}
