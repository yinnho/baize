//! DingTalk Stream API & session type definitions.

use serde::{Deserialize, Serialize};

pub const DINGTALK_API_BASE: &str = "https://api.dingtalk.com";
pub const TOPIC_ROBOT: &str = "/v1.0/im/bot/messages/get";
pub const TOKEN_REFRESH_AHEAD_SECS: u64 = 300;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthTokenRequest {
    pub app_key: String,
    pub app_secret: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthTokenResponse {
    pub access_token: Option<String>,
    pub expire_in: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Subscription {
    pub r#type: String,
    pub topic: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewayOpenRequest {
    pub client_id: String,
    pub client_secret: String,
    pub ua: String,
    pub subscriptions: Vec<Subscription>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewayOpenResponse {
    pub endpoint: Option<String>,
    pub ticket: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WsDownStream {
    pub r#type: Option<String>,
    pub headers: Option<WsHeaders>,
    pub data: Option<String>,
    pub message_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WsHeaders {
    pub content_type: Option<String>,
    pub message_id: Option<String>,
    pub topic: Option<String>,
    pub event_type: Option<String>,
    pub app_id: Option<String>,
    pub connection_id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_string_or_u64")]
    pub time: Option<String>,
}

fn deserialize_string_or_u64<'de, D>(de: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::{self, Visitor};
    use std::fmt;

    struct StringOrU64;
    impl<'de> Visitor<'de> for StringOrU64 {
        type Value = Option<String>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("string, u64, or null")
        }
        fn visit_none<E: de::Error>(self) -> Result<Option<String>, E> {
            Ok(None)
        }
        fn visit_some<D: serde::Deserializer<'de>>(
            self,
            de: D,
        ) -> Result<Option<String>, D::Error> {
            de.deserialize_any(StringOrU64)
        }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Option<String>, E> {
            Ok(Some(v.to_string()))
        }
        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Option<String>, E> {
            Ok(Some(v.to_string()))
        }
        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Option<String>, E> {
            Ok(Some(v.to_string()))
        }
    }
    de.deserialize_option(StringOrU64)
}

#[derive(Debug, Clone, Serialize)]
pub struct WsAck {
    pub code: u32,
    pub headers: WsAckHeaders,
    pub message: String,
    pub data: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WsAckHeaders {
    pub message_id: String,
    pub content_type: String,
}

impl WsAck {
    pub fn for_message(message_id: &str) -> Self {
        Self {
            code: 200,
            headers: WsAckHeaders {
                message_id: message_id.to_string(),
                content_type: "application/json".to_string(),
            },
            message: "OK".to_string(),
            data: r#"{"response":{"success":true}}"#.to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DingTalkInboundMessage {
    pub sender_id: Option<String>,
    pub sender_staff_id: Option<String>,
    pub sender_nick: Option<String>,
    pub conversation_type: Option<String>,
    pub conversation_id: Option<String>,
    pub msgtype: Option<String>,
    pub text: Option<TextContent>,
    pub picture: Option<PictureContent>,
    pub file: Option<FileContent>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TextContent {
    pub content: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PictureContent {
    pub download_code: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FileContent {
    pub download_code: Option<String>,
    pub file_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendDirectRequest {
    pub robot_code: String,
    pub user_ids: Vec<String>,
    pub msg_key: String,
    pub msg_param: String,
}

/// Session persisted at `/home/channels/dingtalk/senders/<app_key>/session.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DingTalkSessionFile {
    #[serde(default = "default_channel")]
    pub channel: String,
    pub app_key: String,
    pub app_secret: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind_agent: Option<String>,
    #[serde(default)]
    pub created_at: u64,
}

fn default_channel() -> String {
    "dingtalk".to_string()
}
