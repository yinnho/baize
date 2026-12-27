//! DingTalk REST API helpers (OAuth token, Stream gateway open, batchSend, media download).

use crate::dingtalk::models::*;
use crate::vocab::{CarrierError, CarrierResult};
use reqwest::{header::HeaderMap, Client};
use std::time::Duration;

fn dingtalk_headers(token: &str) -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert("Content-Type", "application/json".parse().unwrap());
    h.insert("x-acs-dingtalk-access-token", token.parse().unwrap());
    h
}

pub async fn get_access_token(
    http: &Client,
    app_key: &str,
    app_secret: &str,
) -> CarrierResult<OAuthTokenResponse> {
    let url = format!("{DINGTALK_API_BASE}/v1.0/oauth2/accessToken");
    let body = OAuthTokenRequest {
        app_key: app_key.to_string(),
        app_secret: app_secret.to_string(),
    };
    let resp = http
        .post(&url)
        .json(&body)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| CarrierError::Network(format!("dingtalk token request failed: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(CarrierError::Network(format!(
            "dingtalk token HTTP {status}: {body}"
        )));
    }
    resp.json::<OAuthTokenResponse>()
        .await
        .map_err(|e| CarrierError::Serialization(format!("dingtalk token parse: {e}")))
}

pub async fn open_gateway(
    http: &Client,
    token: &str,
    client_id: &str,
    client_secret: &str,
) -> CarrierResult<GatewayOpenResponse> {
    let url = format!("{DINGTALK_API_BASE}/v1.0/gateway/connections/open");
    let body = GatewayOpenRequest {
        client_id: client_id.to_string(),
        client_secret: client_secret.to_string(),
        ua: "baize".to_string(),
        subscriptions: vec![Subscription {
            r#type: "CALLBACK".to_string(),
            topic: TOPIC_ROBOT.to_string(),
        }],
    };
    let mut headers = dingtalk_headers(token);
    headers.insert("Accept", "application/json".parse().unwrap());

    let resp = http
        .post(&url)
        .headers(headers)
        .json(&body)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| CarrierError::Network(format!("dingtalk gateway open failed: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(CarrierError::Network(format!(
            "dingtalk gateway open HTTP {status}: {body}"
        )));
    }
    resp.json::<GatewayOpenResponse>()
        .await
        .map_err(|e| CarrierError::Serialization(format!("dingtalk gateway open parse: {e}")))
}

pub async fn send_direct_message(
    http: &Client,
    token: &str,
    robot_code: &str,
    user_id: &str,
    text: &str,
) -> CarrierResult<()> {
    let url = format!("{DINGTALK_API_BASE}/v1.0/robot/oToMessages/batchSend");
    let title: String = text.lines().next().unwrap_or("Reply").chars().take(20).collect();
    let body = SendDirectRequest {
        robot_code: robot_code.to_string(),
        user_ids: vec![user_id.to_string()],
        msg_key: "sampleMarkdown".to_string(),
        msg_param: serde_json::json!({ "title": title, "text": text }).to_string(),
    };
    let resp = http
        .post(&url)
        .headers(dingtalk_headers(token))
        .json(&body)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| CarrierError::Network(format!("dingtalk send_direct failed: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(CarrierError::Network(format!(
            "dingtalk send_direct HTTP {status}: {body}"
        )));
    }
    Ok(())
}

pub async fn download_media(
    http: &Client,
    token: &str,
    download_code: &str,
) -> CarrierResult<Vec<u8>> {
    let url = format!("{DINGTALK_API_BASE}/v1.0/im/files/download");
    let resp = http
        .post(&url)
        .headers(dingtalk_headers(token))
        .json(&serde_json::json!({ "downloadCode": download_code }))
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| CarrierError::Network(format!("dingtalk download_media failed: {e}")))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(CarrierError::Network(format!(
            "dingtalk download_media HTTP {status}: {body}"
        )));
    }
    resp.bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| CarrierError::Serialization(format!("dingtalk download_media read: {e}")))
}
