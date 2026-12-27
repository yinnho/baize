//! 飞书 / Lark 扫码注册应用（Device-Auth OAuth Registration）。
//!
//! 1. `POST {accounts}/oauth/v1/app/registration` form `action=init` → `nonce`
//! 2. `POST {accounts}/oauth/v1/app/registration` form
//!    `action=begin&nonce=...&archetype=PersonalAgent&auth_method=client_secret&request_user_info=open_id`
//!    → `device_code`, `verification_uri_complete`
//! 3. 轮询 `action=poll&device_code=...` → `app_id + app_secret`

use crate::common::{atomic_write_json_0600, build_http_client, now_unix_secs};
use crate::feishu::models::FeishuSessionFile;
use crate::vocab::{CarrierError, CarrierResult};
use std::path::Path;
use std::time::{Duration, Instant};

const FEISHU_ACCOUNTS: &str = "https://accounts.feishu.cn";
const LARK_ACCOUNTS: &str = "https://accounts.larksuite.com";
const MAX_REFRESHES: usize = 3;
const TOTAL_TIMEOUT_SECS: u64 = 480;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeishuPollStatus {
    Pending,
    Success { app_id: String, app_secret: String },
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
            "飞书 begin 未返回 device_code 或 verification_uri_complete".into(),
        ));
    }
    let expires_in = v.get("expires_in").and_then(|x| x.as_u64()).unwrap_or(240);
    Ok((device_code.to_string(), auth_url.to_string(), expires_in))
}

pub fn parse_poll_response(res: &serde_json::Value) -> FeishuPollStatus {
    let app_id = res
        .get("app_id")
        .or_else(|| res.get("client_id"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    let app_secret = res
        .get("app_secret")
        .or_else(|| res.get("client_secret"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    if !app_id.is_empty() && !app_secret.is_empty() {
        return FeishuPollStatus::Success {
            app_id: app_id.to_string(),
            app_secret: app_secret.to_string(),
        };
    }
    let status = res.get("status").and_then(|v| v.as_str()).unwrap_or("");
    let err = res.get("error").and_then(|v| v.as_str()).unwrap_or("");
    if status.eq_ignore_ascii_case("EXPIRED")
        || status.eq_ignore_ascii_case("FAIL")
        || err.eq_ignore_ascii_case("expired_token")
        || err.eq_ignore_ascii_case("access_denied")
    {
        return FeishuPollStatus::Expired;
    }
    FeishuPollStatus::Pending
}

pub async fn qr_login(
    root: &Path,
    brand: &str,
    bind_agent: Option<&str>,
    on_qr: Option<&dyn Fn(&str)>,
) -> CarrierResult<(String, String)> {
    let brand_norm = if brand.eq_ignore_ascii_case("lark") {
        "lark"
    } else {
        "feishu"
    };
    let base_url = if brand_norm == "lark" {
        LARK_ACCOUNTS
    } else {
        FEISHU_ACCOUNTS
    };
    let reg_url = format!("{base_url}/oauth/v1/app/registration");
    let http = build_http_client();
    let deadline = Instant::now() + Duration::from_secs(TOTAL_TIMEOUT_SECS);
    let mut refreshes = 0usize;

    loop {
        if Instant::now() >= deadline {
            return Err(CarrierError::Network("飞书扫码超时".into()));
        }

        // Step 1: init
        let init_res: serde_json::Value = http
            .post(&reg_url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body("action=init")
            .send()
            .await
            .map_err(|e| CarrierError::Network(format!("飞书 init 请求失败: {e}")))?
            .json()
            .await
            .map_err(|e| CarrierError::Serialization(format!("飞书 init 响应解析失败: {e}")))?;

        let nonce = init_res
            .get("nonce")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if nonce.is_empty() {
            return Err(CarrierError::Network("飞书 init 未返回 nonce".into()));
        }

        // Step 2: begin
        let begin_body = format!(
            "action=begin&nonce={}&archetype=PersonalAgent&auth_method=client_secret&request_user_info=open_id",
            urlencoding::encode(nonce)
        );
        let begin_res: serde_json::Value = http
            .post(&reg_url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(begin_body)
            .send()
            .await
            .map_err(|e| CarrierError::Network(format!("飞书 begin 请求失败: {e}")))?
            .json()
            .await
            .map_err(|e| CarrierError::Serialization(format!("飞书 begin 响应解析失败: {e}")))?;

        let (device_code, auth_url, expires_in) = parse_begin_response(&begin_res)?;
        let code_deadline = Instant::now() + Duration::from_secs(expires_in.clamp(60, 600));
        if let Some(cb) = on_qr {
            cb(&auth_url);
        }

        // Step 3: poll
        let poll_body = format!("action=poll&device_code={}", urlencoding::encode(&device_code));
        loop {
            if Instant::now() >= deadline {
                return Err(CarrierError::Network("飞书扫码超时".into()));
            }
            if Instant::now() >= code_deadline {
                refreshes += 1;
                if refreshes > MAX_REFRESHES {
                    return Err(CarrierError::Network("飞书二维码多次过期".into()));
                }
                break;
            }
            tokio::time::sleep(Duration::from_millis(2500)).await;

            let poll_res: serde_json::Value = match http
                .post(&reg_url)
                .header("Content-Type", "application/x-www-form-urlencoded")
                .body(poll_body.clone())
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
                FeishuPollStatus::Pending => {}
                FeishuPollStatus::Expired => {
                    refreshes += 1;
                    if refreshes > MAX_REFRESHES {
                        return Err(CarrierError::Network("飞书二维码多次过期".into()));
                    }
                    break;
                }
                FeishuPollStatus::Success { app_id, app_secret } => {
                    let session = FeishuSessionFile {
                        channel: "feishu".to_string(),
                        app_id: app_id.clone(),
                        app_secret,
                        brand: brand_norm.to_string(),
                        bind_agent: bind_agent.map(str::to_string),
                        created_at: now_unix_secs(),
                    };
                    let dest = root.join("senders").join(&app_id).join("session.json");
                    atomic_write_json_0600(&dest, &session)?;
                    let msg = format!("飞书机器人已接入（app_id={app_id}）");
                    return Ok((msg, app_id));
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
            "device_code": "dev_1",
            "verification_uri_complete": "https://accounts.feishu.cn/auth?code=1",
            "expires_in": 300
        }))
        .unwrap();
        assert_eq!(dc, "dev_1");
        assert!(url.starts_with("https://accounts.feishu.cn"));
        assert_eq!(exp, 300);

        // Negative: missing auth url
        assert!(parse_begin_response(&serde_json::json!({"device_code": "dev_1"})).is_err());

        assert_eq!(
            parse_poll_response(&serde_json::json!({"error": "authorization_pending"})),
            FeishuPollStatus::Pending
        );
        assert_eq!(
            parse_poll_response(&serde_json::json!({"status": "EXPIRED"})),
            FeishuPollStatus::Expired
        );
        assert_eq!(
            parse_poll_response(&serde_json::json!({
                "client_id": "cli_abc",
                "client_secret": "sec_xyz"
            })),
            FeishuPollStatus::Success {
                app_id: "cli_abc".into(),
                app_secret: "sec_xyz".into()
            }
        );
    }
}
