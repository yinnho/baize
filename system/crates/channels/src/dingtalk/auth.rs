//! 钉钉扫码自动注册应用（`oapi.dingtalk.com/app/registration/*`）。
//!
//! 1. `POST https://oapi.dingtalk.com/app/registration/init` `{"source":"carrier"}` → `nonce`
//! 2. `POST https://oapi.dingtalk.com/app/registration/begin` `{"nonce":nonce}` → `device_code`, `verification_uri_complete`
//! 3. `POST https://oapi.dingtalk.com/app/registration/poll` `{"device_code":...}` → `client_id`, `client_secret`

use crate::common::{atomic_write_json_0600, build_http_client, now_unix_secs};
use crate::dingtalk::models::DingTalkSessionFile;
use crate::vocab::{CarrierError, CarrierResult};
use std::path::Path;
use std::time::{Duration, Instant};

const BASE_URL: &str = "https://oapi.dingtalk.com";
const MAX_REFRESHES: usize = 3;
const TOTAL_TIMEOUT_SECS: u64 = 480;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DingTalkPollStatus {
    Pending,
    Success {
        app_key: String,
        app_secret: String,
    },
    Expired,
}

pub fn parse_begin_response(v: &serde_json::Value) -> CarrierResult<(String, String, u64)> {
    let device_code = v
        .get("device_code")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .unwrap_or("");
    let auth_url = v
        .get("verification_uri_complete")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .unwrap_or("");
    if device_code.is_empty() || auth_url.is_empty() {
        return Err(CarrierError::Network(
            "钉钉 begin 未返回 device_code 或 verification_uri_complete".into(),
        ));
    }
    let expires_in = v.get("expires_in").and_then(|x| x.as_u64()).unwrap_or(600);
    Ok((device_code.to_string(), auth_url.to_string(), expires_in))
}

pub fn parse_poll_response(res: &serde_json::Value) -> DingTalkPollStatus {
    let status = res
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_uppercase();
    if status == "SUCCESS" {
        let client_id = res
            .get("client_id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        let client_secret = res
            .get("client_secret")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if !client_id.is_empty() && !client_secret.is_empty() {
            return DingTalkPollStatus::Success {
                app_key: client_id.to_string(),
                app_secret: client_secret.to_string(),
            };
        }
    }
    if status == "EXPIRED" || status == "FAIL" {
        return DingTalkPollStatus::Expired;
    }
    DingTalkPollStatus::Pending
}

pub async fn qr_login(
    root: &Path,
    bind_agent: Option<&str>,
    on_qr: Option<&dyn Fn(&str)>,
) -> CarrierResult<(String, String)> {
    let http = build_http_client();
    let deadline = Instant::now() + Duration::from_secs(TOTAL_TIMEOUT_SECS);
    let mut refreshes = 0usize;

    loop {
        if Instant::now() >= deadline {
            return Err(CarrierError::Network("钉钉扫码超时".into()));
        }

        // Step 1: init
        let init_res: serde_json::Value = http
            .post(format!("{BASE_URL}/app/registration/init"))
            .json(&serde_json::json!({ "source": "carrier" }))
            .send()
            .await
            .map_err(|e| CarrierError::Network(format!("钉钉 init 请求失败: {e}")))?
            .json()
            .await
            .map_err(|e| CarrierError::Serialization(format!("钉钉 init 响应解析失败: {e}")))?;

        let nonce = init_res
            .get("nonce")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if nonce.is_empty() {
            return Err(CarrierError::Network("钉钉 init 未返回 nonce".into()));
        }

        // Step 2: begin
        let begin_res: serde_json::Value = http
            .post(format!("{BASE_URL}/app/registration/begin"))
            .json(&serde_json::json!({ "nonce": nonce }))
            .send()
            .await
            .map_err(|e| CarrierError::Network(format!("钉钉 begin 请求失败: {e}")))?
            .json()
            .await
            .map_err(|e| CarrierError::Serialization(format!("钉钉 begin 响应解析失败: {e}")))?;

        let (device_code, auth_url, expires_in) = parse_begin_response(&begin_res)?;
        let code_deadline = Instant::now() + Duration::from_secs(expires_in.clamp(60, 7200));
        if let Some(cb) = on_qr {
            cb(&auth_url);
        }

        // Step 3: poll
        loop {
            if Instant::now() >= deadline {
                return Err(CarrierError::Network("钉钉扫码超时".into()));
            }
            if Instant::now() >= code_deadline {
                refreshes += 1;
                if refreshes > MAX_REFRESHES {
                    return Err(CarrierError::Network("钉钉二维码多次过期".into()));
                }
                break;
            }
            tokio::time::sleep(Duration::from_millis(2500)).await;

            let poll_res: serde_json::Value = match http
                .post(format!("{BASE_URL}/app/registration/poll"))
                .json(&serde_json::json!({ "device_code": device_code }))
                .send()
                .await
            {
                Ok(r) => match r.json().await {
                    Ok(v) => v,
                    Err(_) => continue,
                },
                Err(_) => continue,
            };

            match parse_poll_response(&poll_res) {
                DingTalkPollStatus::Pending => {}
                DingTalkPollStatus::Expired => {
                    refreshes += 1;
                    if refreshes > MAX_REFRESHES {
                        return Err(CarrierError::Network("钉钉二维码多次过期".into()));
                    }
                    break;
                }
                DingTalkPollStatus::Success {
                    app_key,
                    app_secret,
                } => {
                    let session = DingTalkSessionFile {
                        channel: "dingtalk".to_string(),
                        app_key: app_key.clone(),
                        app_secret,
                        bind_agent: bind_agent.map(str::to_string),
                        created_at: now_unix_secs(),
                    };
                    let dest = root.join("senders").join(&app_key).join("session.json");
                    atomic_write_json_0600(&dest, &session)?;
                    let msg = format!("钉钉机器人已接入（app_key={app_key}）");
                    return Ok((msg, app_key));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_begin_and_poll_responses() {
        let (dc, url, exp) = parse_begin_response(&serde_json::json!({
            "device_code": "dd_dev_1",
            "verification_uri_complete": "https://login.dingtalk.com/oauth2/challenge?code=1",
            "expires_in": 900
        }))
        .unwrap();
        assert_eq!(dc, "dd_dev_1");
        assert!(url.starts_with("https://"));
        assert_eq!(exp, 900);

        // Negative: empty begin payload must fail
        assert!(parse_begin_response(&serde_json::json!({})).is_err());

        assert_eq!(
            parse_poll_response(&serde_json::json!({"status": "PENDING"})),
            DingTalkPollStatus::Pending
        );
        assert_eq!(
            parse_poll_response(&serde_json::json!({"status": "EXPIRED"})),
            DingTalkPollStatus::Expired
        );
        assert_eq!(
            parse_poll_response(&serde_json::json!({
                "status": "SUCCESS",
                "client_id": "ding_key_1",
                "client_secret": "ding_sec_1"
            })),
            DingTalkPollStatus::Success {
                app_key: "ding_key_1".into(),
                app_secret: "ding_sec_1".into()
            }
        );
        // Negative: SUCCESS without client_secret stays Pending
        assert_eq!(
            parse_poll_response(&serde_json::json!({"status": "SUCCESS", "client_id": "k"})),
            DingTalkPollStatus::Pending
        );
    }
}
