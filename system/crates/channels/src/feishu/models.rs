//! Feishu/Lark API & session type definitions.

use serde::{Deserialize, Serialize};

pub const FEISHU_API_BASE: &str = "https://open.feishu.cn";
pub const LARK_API_BASE: &str = "https://open.larksuite.com";
pub const TOKEN_REFRESH_AHEAD_SECS: u64 = 300;

#[derive(Debug, Clone, Serialize)]
pub struct TenantTokenRequest {
    pub app_id: String,
    pub app_secret: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TenantTokenResponse {
    pub code: i64,
    pub msg: String,
    pub tenant_access_token: Option<String>,
    pub expire: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SendMessageRequest {
    pub receive_id: String,
    pub msg_type: String,
    pub content: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SendMessageResponse {
    pub code: i64,
    pub msg: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WsEndpointResponse {
    pub code: i64,
    pub msg: String,
    pub data: Option<WsEndpointData>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WsEndpointData {
    #[serde(alias = "URL", alias = "endpoint")]
    pub url: Option<String>,
}

/// Session persisted at `/home/channels/feishu/senders/<app_id>/session.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeishuSessionFile {
    #[serde(default = "default_channel")]
    pub channel: String,
    pub app_id: String,
    pub app_secret: String,
    #[serde(default = "default_brand")]
    pub brand: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind_agent: Option<String>,
    #[serde(default)]
    pub created_at: u64,
}

fn default_channel() -> String {
    "feishu".to_string()
}

fn default_brand() -> String {
    "feishu".to_string()
}

impl FeishuSessionFile {
    pub fn api_base(&self) -> &'static str {
        if self.brand.eq_ignore_ascii_case("lark") {
            LARK_API_BASE
        } else {
            FEISHU_API_BASE
        }
    }
}
