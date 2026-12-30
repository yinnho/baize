//! Configuration management

mod loader;

pub use loader::*;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Get the aginx data directory (~/.aginx)
pub fn data_dir() -> PathBuf {
    // Test/multi-instance override: consent-flow E2E spins an isolated
    // gateway alongside the real one via AGINX_DATA_DIR
    if let Ok(d) = std::env::var("AGINX_DATA_DIR") {
        return PathBuf::from(d);
    }
    dirs::home_dir()
        .map(|h| h.join(".aginx"))
        .unwrap_or_else(|| PathBuf::from(".aginx"))
}

/// Get the aginx agents directory (~/.aginx/agents)
pub fn agents_dir() -> PathBuf {
    data_dir().join("agents")
}

/// Server mode
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ServerMode {
    Direct,
    #[default]
    Relay,
}

/// Default relay domain
pub const DEFAULT_RELAY_DOMAIN: &str = "relay.aginx.net";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum AccessMode {
    /// Fully open — no authentication required
    Public,
    /// Team/internal — JWT or device binding (flexible)
    Protected,
    /// Personal — strict device pairing required
    #[default]
    Private,
}

/// 注册项授权声明（需求件 aginx-agent-face-security-req-2026-10-25 P2）：
/// `[access] principals = [...]`。空 = 不设限（存量兼容——机内匿名桥、
/// 普通 caller 全放行；敏感注册项才声明白名单）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AccessSpec {
    /// 允许 prompt 本注册项的 principal：
    /// "owner" / "relay" / "anon" / "client:<id>"，"*" 通配。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub principals: Vec<String>,
}

impl AccessSpec {
    pub fn is_empty(&self) -> bool {
        self.principals.is_empty()
    }
}

/// Main config
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub relay: RelayConfig,
    #[serde(default)]
    pub direct: DirectConfig,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub agents: AgentsConfig,
    /// 机内服务凭证表（安全面刀B）：token → 声明式 principal
    /// （svc:weixin-bridge 等）。8686 匿名桥凭它获得真实身份而非 anon；
    /// token 随服务单元 env 注入，不落通用路径。
    #[serde(default)]
    pub local_clients: Vec<LocalClientEntry>,
}

/// `[[local_clients]]` 一行：机内服务凭证
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalClientEntry {
    pub token: String,
    pub name: String,
    /// 声明式 principal（原样进台账与 ACL 判定）
    pub principal: String,
}

impl Config {
    /// Validate config values — returns Err for critical issues
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.server.port == 0 {
            anyhow::bail!("server.port must be > 0");
        }
        if self.server.max_connections == 0 {
            anyhow::bail!("server.max_connections must be > 0");
        }
        // 安全面刀C：Direct TLS 证书与私钥须成对配置（fail-closed）
        if self.server.tls_cert.is_some() != self.server.tls_key.is_some() {
            anyhow::bail!("server.tls_cert and server.tls_key must be configured together");
        }
        // 安全面刀C：protected 模式声称有 JWT 层就得真有（fail-closed）
        if matches!(self.server.access, AccessMode::Protected) && self.auth.jwt_secret.is_none() {
            anyhow::bail!("server.access=protected requires auth.jwt_secret");
        }
        // 安全面刀A：relay 模式必须有设备凭证（device_secret 新正路，
        // relay_secret 旧路仅迁移窗内放行）
        if matches!(self.server.mode, ServerMode::Relay)
            && self.relay.device_secret.is_none()
            && self.relay.relay_secret.is_none()
        {
            anyhow::bail!("relay mode requires relay.device_secret (or legacy relay_secret)");
        }
        // 安全面刀B：机内服务凭证表完整性
        let mut seen = std::collections::HashSet::new();
        for lc in &self.local_clients {
            if lc.token.is_empty() || lc.principal.is_empty() || lc.name.is_empty() {
                anyhow::bail!("local_clients entries need non-empty token/name/principal");
            }
            if !seen.insert(lc.token.clone()) {
                anyhow::bail!("local_clients duplicate token for {}", lc.name);
            }
        }
        Ok(())
    }
}

/// Server config
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    #[serde(default)]
    pub mode: ServerMode,
    #[serde(default = "default_server_name")]
    pub name: String,
    #[serde(default = "default_server_version")]
    pub version: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default)]
    pub access: AccessMode,
    /// Consent flow: auto-approve visitor requestAccess (商号码/客服码即扫即用).
    /// Requires explicit target `agent` hitting `auto_approve_agents` or `[card].public_auto_approve = true`.
    #[serde(default)]
    pub auto_approve: bool,
    /// Explicit allowlist of agent IDs permitted for `auto_approve` (ACP v1.1 §10.3).
    #[serde(default)]
    pub auto_approve_agents: Vec<String>,
    /// Hard cap on total authorized clients in `auth.json` under `auto_approve` (anti-flood).
    #[serde(default = "default_max_auto_clients")]
    pub max_auto_clients: usize,
    /// Rolling per-source requests-per-minute limit for `requestAccess`.
    #[serde(default = "default_request_access_rpm")]
    pub request_access_rpm_per_ip: u32,
    /// Blocked Alexa directory IDs: any `requestAccess` carrying a blocked `referrerDirectory`
    /// is hard-rejected and deflected to `recommended_directories`.
    #[serde(default)]
    pub blocked_directories: Vec<String>,
    /// Similar healthy directory IDs recommended back to clients when deflecting a blocked directory.
    #[serde(default)]
    pub recommended_directories: Vec<String>,
    /// Direct TLS certificate PEM path (mandatory whenever Direct mode binds non-loopback).
    #[serde(default)]
    pub tls_cert: Option<PathBuf>,
    /// Direct TLS private key PEM path (mandatory whenever Direct mode binds non-loopback).
    #[serde(default)]
    pub tls_key: Option<PathBuf>,
    #[serde(default = "default_max_connections")]
    pub max_connections: usize,
    #[serde(default = "default_max_concurrent_sessions")]
    pub max_concurrent_sessions: usize,
    #[serde(default = "default_session_timeout_seconds")]
    pub session_timeout_seconds: u64,
}

fn default_server_name() -> String { "aginx".to_string() }
fn default_server_version() -> String { "0.1.0".to_string() }
fn default_port() -> u16 { 8443 }
fn default_host() -> String { "0.0.0.0".to_string() }
fn default_max_connections() -> usize { 100 }
fn default_max_auto_clients() -> usize { 10_000 }
fn default_request_access_rpm() -> u32 { 10 }
fn default_max_concurrent_sessions() -> usize { 10 }
fn default_session_timeout_seconds() -> u64 { 1800 }

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            mode: ServerMode::default(),
            name: default_server_name(),
            version: default_server_version(),
            port: default_port(),
            host: default_host(),
            access: AccessMode::default(),
            auto_approve: false,
            auto_approve_agents: Vec::new(),
            max_auto_clients: default_max_auto_clients(),
            request_access_rpm_per_ip: default_request_access_rpm(),
            blocked_directories: Vec::new(),
            recommended_directories: Vec::new(),
            tls_cert: None,
            tls_key: None,
            max_connections: default_max_connections(),
            max_concurrent_sessions: default_max_concurrent_sessions(),
            session_timeout_seconds: default_session_timeout_seconds(),
        }
    }
}

/// Default relay TLS port
pub const DEFAULT_RELAY_PORT: u16 = 8443;

/// Relay config
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelayConfig {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default = "default_relay_domain")]
    pub domain: String,
    #[serde(default = "default_relay_port")]
    pub port: u16,
    #[serde(default = "default_true")]
    pub use_tls: bool,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default = "default_heartbeat_interval")]
    pub heartbeat_interval: u64,
    #[serde(default = "default_reconnect_interval")]
    pub reconnect_interval: u64,
    /// Shared secret for relay authentication (legacy, migration window only)
    #[serde(default)]
    pub relay_secret: Option<String>,
    /// 本机专属凭证（安全面刀A：per-device key，register 时向 relay 证明；
    /// 与 relay_secret 二选一，设备侧 fail-closed 见 validate）
    #[serde(default)]
    pub device_secret: Option<String>,
    /// 是否作为「公开商号」向中继开放陌生白泽手机连入（由本机网关 ac- token 与
    /// auto_approve_agents 自行把关；个人私有设备默认 false，绝不开放）
    #[serde(default)]
    pub public_merchant: bool,
}

fn default_relay_domain() -> String { DEFAULT_RELAY_DOMAIN.to_string() }
fn default_relay_port() -> u16 { DEFAULT_RELAY_PORT }
fn default_true() -> bool { true }
fn default_heartbeat_interval() -> u64 { 30 }
fn default_reconnect_interval() -> u64 { 5 }

impl Default for RelayConfig {
    fn default() -> Self {
        Self {
            id: None,
            token: None,
            domain: default_relay_domain(),
            port: default_relay_port(),
            use_tls: default_true(),
            url: None,
            heartbeat_interval: default_heartbeat_interval(),
            reconnect_interval: default_reconnect_interval(),
            relay_secret: None,
            device_secret: None,
            public_merchant: false,
        }
    }
}

impl RelayConfig {
    /// Dial address for the relay connection. Always the bare relay host —
    /// the relay routes by the `register` message's id, so the id-prefixed
    /// `<id>.<domain>` name in `url` is a logical address only and never
    /// needs to resolve in DNS.
    pub fn get_connect_url(&self) -> String {
        format!("{}:{}", self.domain, self.port)
    }

    pub fn has_id(&self) -> bool {
        self.id.is_some()
    }
}

/// Direct mode config
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DirectConfig {
    #[serde(default)]
    pub public_url: Option<String>,
}

/// Auth config
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AuthConfig {
    pub jwt_secret: Option<String>,
}

/// Agents config
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AgentsConfig {
    #[serde(default)]
    pub list: Vec<AgentEntry>,
    #[serde(default)]
    pub dir: Option<PathBuf>,
}

fn default_agent_type() -> String { "process".to_string() }

/// Agent entry in main config
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentEntry {
    pub id: String,
    pub name: String,
    #[serde(default = "default_agent_type")]
    pub agent_type: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_dir: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    pub env: std::collections::HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,
    /// stdout dialect declaration (ACP.md §2.8): "raw" | "claude-stream-json"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// 产物回流目录（ACP.md §4.2 files 回）：轮成功后收集本轮新写/改的文件附终帧
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<String>,
    /// 授权声明（P2）：principals 非空时 prompt 须命中；缺省=全放行
    #[serde(default, skip_serializing_if = "AccessSpec::is_empty")]
    pub access: AccessSpec,
    /// ACP v1.1 商号/个人名片声明（`describeAgent` 公开返回）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<baize_acp::CardSpec>,
    /// 原生三代 UDS 后端路径（如 `/run/aginx-agent.sock`），零子进程冷启动
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uds_socket: Option<String>,
    /// 原生 UDS 后端目标 agent（如 `"system"` 或 `"guest_proxy"`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uds_agent: Option<String>,
    /// 入站/回信同步归档到本机建木会话账本（`/home/jianmu/chats/`）
    #[serde(default)]
    pub archive_to_jianmu: bool,
}
