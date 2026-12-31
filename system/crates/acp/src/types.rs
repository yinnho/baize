//! Shared ACP v1.0 & v1.1 (商号) wire types.

use serde::{Deserialize, Serialize};
use serde_json::Value;

// ---------------------------------------------------------------------------
// JSON-RPC 2.0 Base Envelope
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub jsonrpc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Id {
    String(String),
    Number(i64),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl Response {
    pub fn success(id: Option<Id>, result: impl Serialize) -> Self {
        let result_value = serde_json::to_value(&result).unwrap_or_else(|e| {
            serde_json::json!({"error": format!("Serialization failed: {e}")})
        });
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            method: None,
            params: None,
            result: Some(result_value),
            error: None,
        }
    }

    pub fn error(id: Option<Id>, code: i32, message: &str) -> Self {
        Self {
            jsonrpc: "2.0".to_string(),
            id,
            method: None,
            params: None,
            result: None,
            error: Some(RpcError {
                code,
                message: message.to_string(),
                data: None,
            }),
        }
    }

    pub fn to_ndjson(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }
}

/// Prompt request params (camelCase wire shape per ACP.md §2.5 & §10.4).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(non_snake_case)]
pub struct PromptParams {
    pub agent: String,
    pub message: String,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub sessionId: Option<String>,
    #[serde(default)]
    pub conversation: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub sessionTicket: Option<Value>,
    #[serde(default)]
    pub materials: Option<Value>,
    #[serde(default)]
    pub activeFlow: Option<String>,
    #[serde(default)]
    pub borrower: Option<String>,
    /// Optional explicit owner-confirmed card action receipt (ACP v1.1 §10.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cardAction: Option<CardActionReceipt>,
    /// Optional non-reversible per-end-user hash sent by a Seed Operator (`directory_concierge`)
    /// so merchant gateways can rate-limit individual abusive guests & deduplicate CPA without PII.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guestHash: Option<String>,
}

// ---------------------------------------------------------------------------
// ACP v1.1 商号 (Merchant) Card, Discovery & Events Types
// ---------------------------------------------------------------------------

/// Static `[card]` block declared inside an agent's `aginx.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct CardSpec {
    /// `"merchant"` (商号) or `"personal"` (个人白泽号).
    #[serde(default = "default_card_kind")]
    pub kind: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    /// Optional `baize.app.v1` manifest URL for one-tap desktop app installation (一码双态).
    #[serde(default)]
    pub app_manifest_url: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub cards: Vec<String>,
    /// Explicitly opt this agent into scoped `auto_approve` customer token issuance.
    #[serde(default)]
    pub public_auto_approve: bool,
    /// Optional expiration days for auto-approved tokens (default 30).
    #[serde(default)]
    pub auto_approve_expire_days: Option<i64>,
}

fn default_card_kind() -> String {
    "personal".to_string()
}

/// Sanitized public card returned by unauthenticated `describeAgent` (ACP v1.1 §10.2).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentCardView {
    pub protocol_version: u32,
    pub agent: String,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub category: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_manifest_url: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub cards: Vec<String>,
    /// `"auto_approve"` | `"consent"` | `"private"`
    pub auth_mode: String,
    /// Optional public directory identifier when `kind == "directory"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory_id: Option<String>,
    /// Optional current approved listing count when `kind == "directory"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_used: Option<u64>,
    /// Optional active listing capacity cap when `kind == "directory"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_max: Option<u64>,
}

/// Structured interactive business card emitted by merchant agents (`method: "card"`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BaizeCard {
    pub card_id: String,
    /// `"product_list"` | `"order_confirm"` | `"action_confirm"` | `"status_notice"`
    #[serde(rename = "type")]
    pub card_type: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub requires_owner_confirm: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<u64>,
    #[serde(default)]
    pub fields: Vec<CardField>,
    #[serde(default)]
    pub actions: Vec<CardAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_deep_link: Option<String>,
}

impl BaizeCard {
    /// Enforce safety invariant: `order_confirm` and `action_confirm` ALWAYS require
    /// explicit local owner confirmation, regardless of what the remote merchant sent.
    pub fn enforces_owner_confirm(&self) -> bool {
        self.requires_owner_confirm
            || matches!(self.card_type.as_str(), "order_confirm" | "action_confirm")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CardField {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CardAction {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub style: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirm_text: Option<String>,
}

/// Owner-confirmed card action receipt returned to the merchant via `prompt.cardAction`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CardActionReceipt {
    pub card_id: String,
    pub action_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nonce: Option<String>,
}

/// Single proactive notification item returned by `events/poll`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MerchantEvent {
    pub event_id: String,
    pub ts: u64,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<BaizeCard>,
}

/// Response payload for `events/poll`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EventsPollResult {
    pub cursor: String,
    #[serde(default)]
    pub events: Vec<MerchantEvent>,
}
