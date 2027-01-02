//! Simplified handler for aginx
//!
//! Routes prompt requests to CLI agent processes.
//! No ACP handshake, no session management — just prompt → CLI → response.

use std::sync::Arc;

use tokio::sync::mpsc;

use crate::agent::AgentManager;
use crate::acp::adapter::PromptAdapter;
use crate::acp::types::*;
use crate::auth::{AuthLevel, AuthorizedClient};

/// 连接面：请求从哪条腿进来。同一 AuthLevel 在不同腿上含义不同
/// （需求件 aginx-agent-face-security-req-2026-10-25 P1）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// 本地 ACP 面（回环 8686：机内客户端 / owner 交互台）
    Local,
    /// relay 转发面（relay.aginx.net 穿透，账号已在 relay 侧过门）
    Relay,
}

/// P1 principal 派生：face × AuthLevel → 调用者身份（ACL 消费+台账审计）。
/// - `Authorized` → `client:<id>`（auth.json 签发的客户端，不可冒充）
/// - relay 腿其余 → `relay`（relay 侧账号门已过 = owner 级运维腿）
/// - 本地腿真 `Bound`（private/protected 的绑定 token）→ `owner`
/// - public 模式本腿的伪 Bound / 裸连 → `anon`
pub fn principal_of(
    face: Face,
    auth: &Option<AuthLevel>,
    access: crate::config::AccessMode,
) -> String {
    match (face, auth) {
        // 伪授权在任何面都不是 owner：anon 兜底（relay 也不例外）
        (_, Some(AuthLevel::PseudoBound)) => "anon".to_string(),
        // 声明式 principal（local_clients 表 / relay 服务器断言）优先，
        // 其余按客户端 id 命名空间
        (_, Some(AuthLevel::Authorized(c))) => c
            .principal
            .clone()
            .unwrap_or_else(|| format!("client:{}", c.id)),
        (Face::Relay, _) => "relay".to_string(),
        (Face::Local, Some(AuthLevel::Bound)) => {
            if matches!(access, crate::config::AccessMode::Public) {
                // public 不签发真 Bound 的防御位（现行 public 一律 PseudoBound）
                "anon".to_string()
            } else {
                "owner".to_string()
            }
        }
        (Face::Local, None) => "anon".to_string(),
    }
}

/// P2 名册 ACL：注册项 principals 非空时，调用者须命中（"*" 通配）；
/// 空 = 全放行（存量兼容——机内匿名桥、普通注册项不受影响）。
pub fn principal_allowed(principals: &[String], principal: &str) -> bool {
    principals.is_empty()
        || principals.iter().any(|p| {
            p == "*"
                || p == principal
                || (p.ends_with(":*") && principal.starts_with(&p[..p.len() - 1]))
        })
}

/// Handler for incoming requests
pub struct Handler {
    agent_manager: Arc<AgentManager>,
    access: crate::config::AccessMode,
    auto_approve: bool,
    auto_approve_agents: Vec<String>,
    max_auto_clients: usize,
    request_access_rpm_per_ip: u32,
    request_rate: std::sync::Mutex<std::collections::HashMap<String, Vec<i64>>>,
    jwt_secret: Option<String>,
    /// 机内服务凭证表（刀B）：token → 声明式 principal
    local_clients: std::collections::HashMap<String, crate::config::LocalClientEntry>,
    /// 本网关签发过的确认卡归属账本：(principal, card_id) -> expires_at（0=不限）
    issued_cards: Arc<std::sync::Mutex<std::collections::HashMap<(String, String), i64>>>,
    /// 已消费的确认卡 ID / nonce 防重放账本
    consumed_cards: Arc<std::sync::Mutex<std::collections::HashMap<String, i64>>>,
    /// 商户侧拉黑的坏黄页 ID（带这些 referrerDirectory 的请求直接挡住并推荐同类优质黄页）
    blocked_directories: Vec<String>,
    recommended_directories: Vec<String>,
    /// 单客匿名哈希滑动窗口限流：(principal, guest_hash) -> recent prompt unix timestamps（60s 内上限 15 次）
    guest_hash_rate: std::sync::Mutex<std::collections::HashMap<(String, String), Vec<i64>>>,
    /// 首次拉新独立客去重集合：(referrer_directory, guest_hash) -> 永不重复计次 CPA
    cpa_seen: std::sync::Mutex<std::collections::HashSet<(String, String)>>,
}

/// Admin methods: Bound (owner device) only. Visitors holding Authorized
/// tokens can never call these — a client must not be able to approve itself.
const ADMIN_METHODS: &[&str] = &[
    "listRequests",
    "approveRequest",
    "rejectRequest",
    "listClients",
    "revokeClient",
];

impl Handler {
    pub fn with_access(
        access: crate::config::AccessMode,
        auto_approve: bool,
        agent_manager: AgentManager,
    ) -> Self {
        Self {
            agent_manager: Arc::new(agent_manager),
            access,
            auto_approve,
            auto_approve_agents: Vec::new(),
            max_auto_clients: 10_000,
            request_access_rpm_per_ip: 10,
            request_rate: std::sync::Mutex::new(std::collections::HashMap::new()),
            jwt_secret: None,
            local_clients: std::collections::HashMap::new(),
            issued_cards: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            consumed_cards: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            blocked_directories: Vec::new(),
            recommended_directories: Vec::new(),
            guest_hash_rate: std::sync::Mutex::new(std::collections::HashMap::new()),
            cpa_seen: std::sync::Mutex::new(std::collections::HashSet::new()),
        }
    }

    /// Per-guestHash rate limit (15 prompts / 60s): isolates one spammy WeChat guest without
    /// ever impacting honest guests sharing the same Seed Operator principal (fixes P2-2!).
    fn allow_guest_hash_prompt(&self, principal: &str, guest_hash: &str) -> bool {
        let now = chrono::Utc::now().timestamp();
        let cutoff = now - 60;
        let mut map = self.guest_hash_rate.lock().unwrap_or_else(|e| e.into_inner());
        let bucket = map
            .entry((principal.to_string(), guest_hash.to_string()))
            .or_default();
        bucket.retain(|&ts| ts >= cutoff);
        if bucket.len() >= 15 {
            return false;
        }
        bucket.push(now);
        true
    }

    /// Record first-touch unique-customer CPA attribution `(referrer_directory, guest_hash)`
    /// into `<AGINX_DATA_DIR>/cpa_ledger.jsonl` (strictly once per unique guest; zero repeat fee!).
    fn record_unique_guest_cpa(
        &self,
        referrer_dir: &str,
        client_id: &str,
        guest_hash: &str,
        agent: &str,
    ) -> bool {
        let key = (referrer_dir.to_string(), guest_hash.to_string());
        let mut seen = self.cpa_seen.lock().unwrap_or_else(|e| e.into_inner());
        if seen.contains(&key) {
            return false;
        }
        let dir = crate::config::data_dir();
        let ledger = dir.join("cpa_ledger.jsonl");
        if seen.is_empty() {
            if let Ok(raw) = std::fs::read_to_string(&ledger) {
                for line in raw.lines() {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                        if let (Some(rd), Some(gh)) = (
                            v.get("referrerDirectory").and_then(|x| x.as_str()),
                            v.get("guestHash").and_then(|x| x.as_str()),
                        ) {
                            seen.insert((rd.to_string(), gh.to_string()));
                        }
                    }
                }
            }
            if seen.contains(&key) {
                return false;
            }
        }
        seen.insert(key);
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&ledger)
        {
            use std::io::Write;
            let rec = serde_json::json!({
                "ts": chrono::Utc::now().timestamp(),
                "referrerDirectory": referrer_dir,
                "clientId": client_id,
                "guestHash": guest_hash,
                "agent": agent,
            });
            let _ = writeln!(f, "{}", rec);
        }
        true
    }

    pub fn with_directory_gate(
        mut self,
        blocked_directories: Vec<String>,
        recommended_directories: Vec<String>,
    ) -> Self {
        self.blocked_directories = blocked_directories;
        self.recommended_directories = recommended_directories;
        self
    }

    pub fn with_merchant_limits(
        mut self,
        auto_approve_agents: Vec<String>,
        max_auto_clients: usize,
        request_access_rpm_per_ip: u32,
    ) -> Self {
        self.auto_approve_agents = auto_approve_agents;
        self.max_auto_clients = max_auto_clients.max(1);
        self.request_access_rpm_per_ip = request_access_rpm_per_ip;
        self
    }

    /// True iff `requestAccess` targets an explicitly registered merchant agent allowed
    /// for public `auto_approve` over Relay (ACP v1.1 §10.3).
    pub async fn allows_relay_merchant_auto_approve(&self, req: &AcpRequest) -> bool {
        if !self.auto_approve {
            return false;
        }
        let agent = req
            .params
            .as_ref()
            .and_then(|p| p.get("agent"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let Some(agent_id) = agent else {
            return false;
        };
        let Some(info) = self.agent_manager.get_agent_info(agent_id).await else {
            return false;
        };
        self.is_agent_auto_approve_eligible(&info)
    }

    fn is_agent_auto_approve_eligible(&self, info: &crate::agent::AgentInfo) -> bool {
        if !self.auto_approve {
            return false;
        }
        if !self.auto_approve_agents.is_empty() {
            return self.auto_approve_agents.iter().any(|a| a == &info.id);
        }
        info.card
            .as_ref()
            .map(|c| c.public_auto_approve)
            .unwrap_or(false)
    }

    fn check_request_access_rate(&self, source_key: &str) -> bool {
        if self.request_access_rpm_per_ip == 0 {
            return true;
        }
        let now = chrono::Utc::now().timestamp();
        let cutoff = now - 60;
        let mut map = self.request_rate.lock().unwrap_or_else(|e| e.into_inner());
        let bucket = map.entry(source_key.to_string()).or_default();
        bucket.retain(|&ts| ts >= cutoff);
        if bucket.len() >= self.request_access_rpm_per_ip as usize {
            return false;
        }
        bucket.push(now);
        true
    }

    pub fn with_jwt_secret(mut self, secret: Option<String>) -> Self {
        self.jwt_secret = secret;
        self
    }

    /// 装载机内服务凭证表（刀B）：8686 匿名桥凭 token 领真实 principal
    pub fn with_local_clients(mut self, entries: Vec<crate::config::LocalClientEntry>) -> Self {
        self.local_clients = entries.into_iter().map(|e| (e.token.clone(), e)).collect();
        self
    }

    /// Check if the auth level allows the given method for the given agent.
    /// Bound (真绑定 owner): 全权。
    /// PseudoBound (public 毯子授权): 安全集 + prompt（名册 ACL 在
    /// handle_prompt 另把关）；admin/铸币/绑定链一律拒——伪授权不得
    /// 自我 approve 造 token。
    /// Authorized: 按 claims。
    /// Pending (no auth): only safe methods.
    fn is_allowed(
        &self,
        method: &str,
        agent_id: Option<&str>,
        auth: &Option<AuthLevel>,
    ) -> bool {
        let level = match auth {
            Some(l) => l,
            None => {
                // 未认证：引导五门（initialize/bindDevice/访客申请对/公开名片发现）
                return matches!(
                    method,
                    "initialize" | "bindDevice" | "requestAccess" | "checkAccess" | "describeAgent"
                );
            }
        };

        match level {
            AuthLevel::Bound => true,
            AuthLevel::PseudoBound => matches!(
                method,
                "initialize"
                    | "checkAccess"
                    | "describeAgent"
                    | "listAgents"
                    | "agents/list"
                    | "sessions/list"
                    | "events/poll"
                    | "ping"
                    | "prompt"
            ),
            AuthLevel::Authorized(client) => {
                self.is_authorized_allowed(method, agent_id, client)
            }
        }
    }

    /// Check if an authorized client is allowed to call a method.
    fn is_authorized_allowed(
        &self,
        method: &str,
        agent_id: Option<&str>,
        client: &AuthorizedClient,
    ) -> bool {
        // Admin methods are owner-only, regardless of claims (§2.9)
        if ADMIN_METHODS.contains(&method) {
            return false;
        }

        // Safe methods are always allowed
        if matches!(
            method,
            "listAgents" | "agents/list" | "sessions/list" | "describeAgent" | "ping" | "initialize"
        ) {
            return true;
        }

        // Check method whitelist
        if !client.allowed_methods.is_empty()
            && !client.allowed_methods.contains(&method.to_string())
        {
            return false;
        }

        // Check system methods
        let is_system = matches!(
            method,
            "listDirectory" | "readFile" | "bindDevice"
        );
        if is_system && !client.allow_system {
            return false;
        }

        // Check agent whitelist for prompt and events/poll
        if matches!(method, "prompt" | "events/poll") {
            if let Some(id) = agent_id {
                if !client.allowed_agents.is_empty()
                    && !client.allowed_agents.contains(&id.to_string())
                {
                    return false;
                }
            }
        }

        true
    }

    /// Verify an auth token.
    /// Returns Some(AuthLevel) on success, None on failure.
    fn verify_auth_token(&self, token: &str) -> Option<AuthLevel> {
        // 机内服务表优先（刀B）：声明式 principal，权能=Authorized 底集
        // （无 sys、无 admin），身份原样进台账与 ACL
        if let Some(entry) = self.local_clients.get(token) {
            return Some(AuthLevel::Authorized(AuthorizedClient {
                id: entry.name.clone(),
                name: entry.name.clone(),
                token: String::new(),
                token_hash: String::new(),
                created_at: 0,
                expires_at: None,
                allowed_agents: Vec::new(),
                allowed_methods: Vec::new(),
                allow_system: false,
                principal: Some(entry.principal.clone()),
                referrer_directory: None,
            }));
        }

        // Try binding token first (full permissions)
        let binding_arc = crate::binding::get_binding_manager();
        let mut binding_mgr = binding_arc.lock().ok()?;
        if binding_mgr.verify_token(token).is_some() {
            return Some(AuthLevel::Bound);
        }
        drop(binding_mgr);

        // Try authorized client token (restricted permissions)
        let auth_arc = crate::auth::get_auth_manager();
        let auth_mgr = auth_arc.lock().ok()?;
        if let Some(client) = auth_mgr.find_by_token(token) {
            // Check expiration
            if let Some(exp) = client.expires_at {
                let now = chrono::Utc::now().timestamp();
                if now >= exp {
                    return None;
                }
            }
            return Some(AuthLevel::Authorized(client.clone()));
        }
        drop(auth_mgr);

        // Fall back to JWT only if `claims.sub` is NOT revoked (must still exist in auth_mgr or
        // have no persisted client store; revoking via `aginx revoke` removes the client record).
        if let Some(ref secret) = self.jwt_secret {
            if let Ok(claims) = crate::auth::verify_auth_client_jwt(token, secret) {
                let revoked = {
                    let auth_arc = crate::auth::get_auth_manager();
                    let auth_mgr = auth_arc.lock().ok();
                    match auth_mgr {
                        Some(mgr) => {
                            (mgr.has_persisted_store() || !mgr.list_clients().is_empty())
                                && mgr.get_client(&claims.sub).is_none()
                        }
                        None => true,
                    }
                };
                if revoked {
                    return None;
                }
                let client = AuthorizedClient {
                    id: claims.sub.clone(),
                    name: claims.name,
                    token: token.to_string(),
                    token_hash: String::new(),
                    created_at: claims.iat,
                    expires_at: Some(claims.exp),
                    allowed_agents: claims.agents,
                    allowed_methods: claims.methods,
                    allow_system: claims.sys,
                    principal: None,
                    referrer_directory: None,
                };
                return Some(AuthLevel::Authorized(client));
            }
        }

        None
    }

    /// Handle a non-streaming request
    pub async fn handle_request(
        &self,
        request: AcpRequest,
        auth: Option<AuthLevel>,
    ) -> (AcpResponse, Option<AuthLevel>) {
        self.handle_request_with_source(Face::Relay, request, auth, None)
            .await
    }

    pub async fn handle_request_with_source(
        &self,
        face: Face,
        request: AcpRequest,
        auth: Option<AuthLevel>,
        source_ip: Option<&str>,
    ) -> (AcpResponse, Option<AuthLevel>) {
        let agent_id = request.params.as_ref()
            .and_then(|p| p.get("agent"))
            .and_then(|v| v.as_str());

        if !self.is_allowed(&request.method, agent_id, &auth) {
            return (
                AcpResponse::error(request.id, -32600, "Authentication required"),
                auth,
            );
        }

        match request.method.as_str() {
            "describeAgent" => {
                let response = self.handle_describe_agent(request).await;
                (response, auth)
            }
            "events/poll" => {
                let response = self.handle_events_poll(face, request, &auth).await;
                (response, auth)
            }
            "initialize" => {
                let mut new_auth = auth.clone();
                // Extract authToken from _meta if present
                if let Some(ref params) = request.params {
                    if let Some(meta) = params.get("_meta") {
                        if let Some(token) = meta.get("authToken").and_then(|v| v.as_str()) {
                            new_auth = self.verify_auth_token(token);
                        }
                    }
                }
                // Also check top-level token field for backward compatibility
                if new_auth.is_none() {
                    if let Some(ref params) = request.params {
                        if let Some(token) = params.get("token").and_then(|v| v.as_str()) {
                            new_auth = self.verify_auth_token(token);
                        }
                    }
                }

                let authenticated = new_auth.is_some();
                let response = AcpResponse::success(
                    request.id,
                    serde_json::json!({
                        "protocolVersion": 1,
                        "authenticated": authenticated,
                        "serverInfo": {
                            "name": "aginx",
                            "version": env!("CARGO_PKG_VERSION"),
                        }
                    }),
                );
                (response, new_auth)
            }
            "bindDevice" => {
                let (response, new_auth) = self.handle_bind_device(request, auth).await;
                (response, new_auth)
            }
            "requestAccess" => {
                let response = self.handle_request_access(request, source_ip).await;
                (response, auth)
            }
            "checkAccess" => {
                let response = self.handle_check_access(request).await;
                (response, auth)
            }
            "listRequests" => self.owner_gate(request, &auth, |req| {
                let mgr = crate::auth::get_auth_manager();
                let mut m = mgr.lock().unwrap_or_else(|e| e.into_inner());
                // 主人面板 5s 一轮，顺带做过期凭证/陈旧挂单清理
                m.clean_expired();
                AcpResponse::success(
                    req.id,
                    serde_json::json!({ "requests": m.list_request_views() }),
                )
            }),
            "approveRequest" => {
                let response = self.handle_approve_request(request, &auth).await;
                (response, auth)
            }
            "rejectRequest" => self.owner_gate(request, &auth, |req| {
                #[derive(serde::Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct P { request_id: String }
                let p: P = match serde_json::from_value(req.params.clone().unwrap_or_default()) {
                    Ok(p) => p,
                    Err(_) => return AcpResponse::error(req.id, -32602, "Invalid params: requestId required"),
                };
                let mgr = crate::auth::get_auth_manager();
                let mut m = mgr.lock().unwrap_or_else(|e| e.into_inner());
                AcpResponse::success(req.id, serde_json::json!({ "removed": m.remove_request(&p.request_id) }))
            }),
            "listClients" => self.owner_gate(request, &auth, |req| {
                let mgr = crate::auth::get_auth_manager();
                let m = mgr.lock().unwrap_or_else(|e| e.into_inner());
                // Tokens never leave the gateway — the visitor fetch is
                // checkAccess-only, the owner never needs them
                let clients: Vec<serde_json::Value> = m.list_clients().into_iter().map(|c| {
                    serde_json::json!({
                        "id": c.id,
                        "name": c.name,
                        "createdAt": c.created_at,
                        "expiresAt": c.expires_at,
                        "allowedAgents": c.allowed_agents,
                        "allowSystem": c.allow_system,
                    })
                }).collect();
                AcpResponse::success(req.id, serde_json::json!({ "clients": clients }))
            }),
            "revokeClient" => self.owner_gate(request, &auth, |req| {
                #[derive(serde::Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct P { client_id: String }
                let p: P = match serde_json::from_value(req.params.clone().unwrap_or_default()) {
                    Ok(p) => p,
                    Err(_) => return AcpResponse::error(req.id, -32602, "Invalid params: clientId required"),
                };
                let mgr = crate::auth::get_auth_manager();
                let mut m = mgr.lock().unwrap_or_else(|e| e.into_inner());
                AcpResponse::success(req.id, serde_json::json!({ "removed": m.remove_client(&p.client_id) }))
            }),
            "listAgents" | "agents/list" => {
                let agents = self.agent_manager.list_agents().await;
                // Filter agents based on authorization
                let filtered = match &auth {
                    Some(AuthLevel::Authorized(client)) if !client.allowed_agents.is_empty() => {
                        agents.into_iter()
                            .filter(|a| a.get("id")
                                .and_then(|v| v.as_str())
                                .map(|id| client.allowed_agents.contains(&id.to_string()))
                                .unwrap_or(false))
                            .collect()
                    }
                    _ => agents,
                };
                (
                    AcpResponse::success(request.id, serde_json::json!({"agents": filtered})),
                    auth,
                )
            }
            "sessions/list" => {
                // §2.4.1：{agent} → {sessions:[…]}。事实源 = 网关台账
                // （经手轮以收割的真 sessionId 记账；raw 方言无收割 → 空表）。
                let params = request.params.clone().unwrap_or_default();
                let agent_id = params.get("agent").and_then(|v| v.as_str()).unwrap_or("");
                if agent_id.is_empty() {
                    (
                        AcpResponse::error(request.id, -32602, "sessions/list requires 'agent'"),
                        auth,
                    )
                } else if !self.is_allowed("prompt", Some(agent_id), &auth) {
                    (
                        AcpResponse::error(request.id, -32600, "Access denied for agent sessions"),
                        auth,
                    )
                } else if self.agent_manager.get_agent_info(agent_id).await.is_none() {
                    (
                        AcpResponse::error(request.id, -32602, &format!("Unknown agent: {}", agent_id)),
                        auth,
                    )
                } else {
                    (
                        AcpResponse::success(
                            request.id,
                            serde_json::json!({ "sessions": self.agent_manager.ledger.list(agent_id) }),
                        ),
                        auth,
                    )
                }
            }
            "ping" => (
                AcpResponse::success(request.id, serde_json::json!({"pong": true})),
                auth,
            ),
            _ => (
                AcpResponse::error(request.id, -32601, &format!("Method not found: {}", request.method)),
                auth,
            ),
        }
    }

    /// Handle bindDevice request
    async fn handle_bind_device(
        &self,
        request: AcpRequest,
        auth: Option<AuthLevel>,
    ) -> (AcpResponse, Option<AuthLevel>) {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct BindParams {
            pair_code: String,
            device_name: String,
        }

        let params: BindParams = match request.params {
            Some(ref p) => match serde_json::from_value(p.clone()) {
                Ok(p) => p,
                Err(e) => {
                    return (
                        AcpResponse::error(request.id, -32602, &format!("Invalid params: {}", e)),
                        auth,
                    );
                }
            },
            None => {
                return (
                    AcpResponse::error(request.id, -32602, "Missing params"),
                    auth,
                );
            }
        };

        let binding_arc = crate::binding::get_binding_manager();
        let mut binding_mgr = match binding_arc.lock() {
            Ok(mgr) => mgr,
            Err(_) => {
                return (
                    AcpResponse::error(request.id, -32603, "Internal server error"),
                    auth,
                );
            }
        };

        match binding_mgr.bind_device(&params.pair_code, &params.device_name) {
            crate::binding::BindResult::Success(device) => {
                let response = AcpResponse::success(
                    request.id,
                    serde_json::json!({
                        "deviceId": device.id,
                        "deviceName": device.name,
                        "token": device.token,
                    }),
                );
                (response, Some(AuthLevel::Bound))
            }
            crate::binding::BindResult::AlreadyBound { device_name } => {
                let response = AcpResponse::error(
                    request.id,
                    -32600,
                    &format!("Device already bound (by '{}')", device_name),
                );
                (response, auth)
            }
            crate::binding::BindResult::InvalidCode => {
                let response = AcpResponse::error(request.id, -32600, "Invalid or expired pair code");
                (response, auth)
            }
        }
    }

    /// Owner-only gate for admin methods. is_allowed already rejects
    /// visitors; this is the in-arm enforcement (public mode's 伪 Bound
    /// passes — public means everything is open, consistent with §2.2).
    fn owner_gate(
        &self,
        request: AcpRequest,
        auth: &Option<AuthLevel>,
        f: impl FnOnce(AcpRequest) -> AcpResponse,
    ) -> (AcpResponse, Option<AuthLevel>) {
        if !matches!(auth, Some(AuthLevel::Bound)) {
            return (
                AcpResponse::error(request.id, -32600, "Owner device required"),
                auth.clone(),
            );
        }
        (f(request), auth.clone())
    }

    /// describeAgent（ACP v1.1 §10.2）：未鉴权只读名片发现。
    /// 只返回公开脱敏字段，绝不泄露 command/env/folder/principals；私有 agent 返 -32600。
    async fn handle_describe_agent(&self, request: AcpRequest) -> AcpResponse {
        let agent_id = request
            .params
            .as_ref()
            .and_then(|p| p.get("agent"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if agent_id.is_empty() {
            return AcpResponse::error(request.id, -32602, "describeAgent requires 'agent'");
        }
        let Some(info) = self.agent_manager.get_agent_info(agent_id).await else {
            return AcpResponse::error(request.id, -32600, "Agent card is private or unavailable");
        };
        let public_acl = info.principals.is_empty()
            || info
                .principals
                .iter()
                .any(|p| p == "*" || p == "anon" || p == "client:*");
        if info.card.is_none() && !public_acl {
            return AcpResponse::error(request.id, -32600, "Agent card is private or unavailable");
        }
        let auth_mode = if self.is_agent_auto_approve_eligible(&info) {
            "auto_approve"
        } else if matches!(self.access, crate::config::AccessMode::Public) && public_acl {
            "public"
        } else if public_acl {
            "consent"
        } else {
            "private"
        };
        let card = info.card.clone().unwrap_or_default();
        let title = if card.title.trim().is_empty() {
            info.name.clone()
        } else {
            card.title
        };
        let tagline = if card.tagline.trim().is_empty() {
            info.description.clone()
        } else {
            card.tagline
        };
        let kind = if card.kind.trim().is_empty() {
            "personal".to_string()
        } else {
            card.kind
        };
        let view = baize_acp::AgentCardView {
            protocol_version: 1,
            agent: info.id,
            kind,
            title,
            tagline,
            category: card.category,
            icon_url: card.icon_url,
            app_manifest_url: card.app_manifest_url,
            capabilities: card.capabilities,
            cards: card.cards,
            auth_mode: auth_mode.to_string(),
            directory_id: None,
            quota_used: None,
            quota_max: None,
        };
        AcpResponse::success(request.id, view)
    }

    /// events/poll（ACP v1.1 §10.5）：出站拉取商号主动推送事件（零公网入站）。
    async fn handle_events_poll(
        &self,
        face: Face,
        request: AcpRequest,
        auth: &Option<AuthLevel>,
    ) -> AcpResponse {
        let params = request.params.clone().unwrap_or_default();
        let agent_id = params
            .get("agent")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if agent_id.is_empty()
            || agent_id.contains('/')
            || agent_id.contains('\\')
            || agent_id.contains("..")
        {
            return AcpResponse::error(request.id, -32602, "events/poll requires valid 'agent'");
        }
        let Some(info) = self.agent_manager.get_agent_info(agent_id).await else {
            return AcpResponse::error(request.id, -32601, &format!("Agent not found: {agent_id}"));
        };
        let principal = principal_of(face, auth, self.access);
        if !principal_allowed(&info.principals, &principal) {
            return AcpResponse::error(request.id, -32600, "Forbidden by roster ACL");
        }
        let cursor = params
            .get("cursor")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        let wait_secs = params
            .get("waitSecs")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            .min(30);

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait_secs);
        loop {
            let (next_cursor, events) = read_agent_events(agent_id, &principal, &cursor);
            if !events.is_empty() || std::time::Instant::now() >= deadline {
                return AcpResponse::success(
                    request.id,
                    baize_acp::EventsPollResult {
                        cursor: next_cursor,
                        events,
                    },
                );
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    }

    /// requestAccess（同意流访客入口，§2.9 & §10.3 安全硬锁）：
    /// - 频率限流防刷爆 auth.json
    /// - `auto_approve = true` 时**必须携带显式 `agent`** 且命中白名单/`[card].public_auto_approve`，
    ///   绝不签发 `allowedAgents: []` 通配票！
    async fn handle_request_access(
        &self,
        request: AcpRequest,
        source_ip: Option<&str>,
    ) -> AcpResponse {
        let rate_key = source_ip.unwrap_or("relay");
        if !self.check_request_access_rate(rate_key) {
            return AcpResponse::error(request.id, -32600, "Rate limit exceeded for requestAccess");
        }

        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct P {
            client_name: String,
            #[serde(default)]
            agent: Option<String>,
            #[serde(default, alias = "directoryId")]
            referrer_directory: Option<String>,
        }
        let p: P = match request.params {
            Some(ref v) => match serde_json::from_value(v.clone()) {
                Ok(p) => p,
                Err(e) => return AcpResponse::error(request.id, -32602, &format!("Invalid params: {}", e)),
            },
            None => return AcpResponse::error(request.id, -32602, "Missing params"),
        };
        let name = p.client_name.trim().chars().take(64).collect::<String>();
        if name.is_empty() {
            return AcpResponse::error(request.id, -32602, "clientName required");
        }
        let agent = p.agent.map(|a| a.trim().to_string()).filter(|a| !a.is_empty());
        let referrer_dir = p
            .referrer_directory
            .map(|r| r.trim().chars().take(64).collect::<String>())
            .filter(|r| !r.is_empty());

        // 黄页把关：若客户端携带的 referrerDirectory 已被拉黑/不行，直接挡住不让访问并推荐同类优质黄页！
        if let Some(ref rdir) = referrer_dir {
            if self
                .blocked_directories
                .iter()
                .any(|b| b.eq_ignore_ascii_case(rdir))
            {
                let recs = if self.recommended_directories.is_empty() {
                    "请回根注册局 DNS 重新拉取高口碑黄页".to_string()
                } else {
                    format!(
                        "推荐改用同类优质黄页：{}",
                        self.recommended_directories.join(", ")
                    )
                };
                tracing::warn!(referrer = %rdir, "requestAccess blocked by directory gate");
                return AcpResponse::error(
                    request.id,
                    -32600,
                    &format!("安全拦截：黄页 '{rdir}' 已被停用/拉黑，拒绝放行；{recs}"),
                );
            }
        }

        if self.auto_approve {
            let Some(ref target_agent) = agent else {
                return AcpResponse::error(
                    request.id,
                    -32600,
                    "auto_approve requires an explicit target 'agent' (wildcard tokens are forbidden)",
                );
            };
            let Some(info) = self.agent_manager.get_agent_info(target_agent).await else {
                return AcpResponse::error(
                    request.id,
                    -32601,
                    &format!("Agent not found: {target_agent}"),
                );
            };
            if !self.is_agent_auto_approve_eligible(&info) {
                return AcpResponse::error(
                    request.id,
                    -32600,
                    &format!("Agent '{target_agent}' is not enabled for public auto_approve"),
                );
            }
            let expire_days = info
                .card
                .as_ref()
                .and_then(|c| c.auto_approve_expire_days)
                .unwrap_or(30);

            let mgr = crate::auth::get_auth_manager();
            let mut m = mgr.lock().unwrap_or_else(|e| e.into_inner());
            m.clean_expired();
            if m.list_clients().len() >= self.max_auto_clients {
                return AcpResponse::error(
                    request.id,
                    -32603,
                    "Auto-approved client capacity reached",
                );
            }
            let allowed = vec![target_agent.clone()];
            let mut client = m.issue_client(&name, allowed, Some(expire_days));
            client.referrer_directory = referrer_dir.clone();
            m.add_client(client.clone()).ok();
            tracing::info!(
                client = %client.id,
                agent = %target_agent,
                referrer = ?referrer_dir,
                "auto-approve: scoped merchant token issued"
            );
            return AcpResponse::success(request.id, serde_json::json!({
                "status": "approved",
                "clientId": client.id,
                "token": client.token,
                "allowedAgents": client.allowed_agents,
            }));
        }

        let mgr = crate::auth::get_auth_manager();
        let mut m = mgr.lock().unwrap_or_else(|e| e.into_inner());
        let req = m.add_request(&name, agent.as_deref());
        tracing::info!(request = %req.request_id, client = %name, "access request queued");
        AcpResponse::success(request.id, serde_json::json!({
            "status": "pending",
            "requestId": req.request_id,
        }))
    }

    /// checkAccess（访客轮询取票）：approved = 一次性发 token 并销单；
    /// pending = 主人还没处理；notFound = 被拒/已取过/过期（同一状态，不泄露原因）。
    async fn handle_check_access(&self, request: AcpRequest) -> AcpResponse {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct P { request_id: String }
        let p: P = match request.params {
            Some(ref v) => match serde_json::from_value(v.clone()) {
                Ok(p) => p,
                Err(_) => return AcpResponse::error(request.id, -32602, "Invalid params: requestId required"),
            },
            None => return AcpResponse::error(request.id, -32602, "Missing params"),
        };

        let mgr = crate::auth::get_auth_manager();
        let mut m = mgr.lock().unwrap_or_else(|e| e.into_inner());
        // 访客 3s 一轮的轮询也顺带做过期清理（无主人面板挂着的网关只能等重启才清）
        m.clean_expired();
        // take_request_claim: approved→一次性取票（领时铸明文）销单；其余不销
        if let Some(token) = m.take_request_claim(&p.request_id) {
            tracing::info!(request = %p.request_id, "access token handed to visitor");
            return AcpResponse::success(request.id, serde_json::json!({
                "status": "approved",
                "token": token,
            }));
        }
        let still_pending = m.list_requests().iter().any(|r| r.request_id == p.request_id);
        AcpResponse::success(request.id, serde_json::json!({
            "status": if still_pending { "pending" } else { "notFound" },
        }))
    }

    /// approveRequest（主人同意）：发 per-访客 AuthorizedClient（agent 范围
    /// 默认 = 申请时的客服码后缀），token 记在 pending 单上等访客来取。
    async fn handle_approve_request(&self, request: AcpRequest, auth: &Option<AuthLevel>) -> AcpResponse {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct P {
            request_id: String,
            #[serde(default)]
            allowed_agents: Option<Vec<String>>,
            #[serde(default)]
            expire_days: Option<i64>,
        }
        if !matches!(auth, Some(AuthLevel::Bound)) {
            return AcpResponse::error(request.id, -32600, "Owner device required");
        }
        let p: P = match request.params {
            Some(ref v) => match serde_json::from_value(v.clone()) {
                Ok(p) => p,
                Err(e) => return AcpResponse::error(request.id, -32602, &format!("Invalid params: {}", e)),
            },
            None => return AcpResponse::error(request.id, -32602, "Missing params"),
        };

        let mgr = crate::auth::get_auth_manager();
        let mut m = mgr.lock().unwrap_or_else(|e| e.into_inner());

        let Some(req) = m.list_requests().into_iter().find(|r| r.request_id == p.request_id) else {
            return AcpResponse::error(request.id, -32602, &format!("Request not found: {}", p.request_id));
        };
        // Scope: explicit param > the 客服码 suffix the visitor asked for > all agents
        let allowed = p.allowed_agents
            .filter(|v| !v.is_empty())
            .or_else(|| req.agent.clone().map(|a| vec![a]))
            .unwrap_or_default();
        let client = m.issue_client(&req.client_name, allowed.clone(), p.expire_days);
        m.add_client(client.clone()).ok();
        // 领时铸：pending 只挂号 client id，明文等访客 checkAccess 时铸造
        m.set_request_client(&p.request_id, &client.id);
        tracing::info!(request = %p.request_id, client = %client.id, agents = ?allowed, "access request approved");
        AcpResponse::success(request.id, serde_json::json!({
            "client": {
                "id": client.id,
                "name": client.name,
                "allowedAgents": client.allowed_agents,
                "expiresAt": client.expires_at,
            }
        }))
    }

    /// Handle a streaming prompt request
    pub async fn handle_prompt(
        &self,
        face: Face,
        request: AcpRequest,
        tx: mpsc::Sender<String>,
        auth: Option<AuthLevel>,
    ) -> AcpResponse {
        let agent_id = request.params.as_ref()
            .and_then(|p| p.get("agent"))
            .and_then(|v| v.as_str());

        if !self.is_allowed("prompt", agent_id, &auth) {
            return AcpResponse::error(request.id, -32600, "Authentication required");
        }

        // Parse params
        let params: PromptParams = match request.params {
            Some(ref p) => match serde_json::from_value(p.clone()) {
                Ok(p) => p,
                Err(e) => return AcpResponse::error(request.id, -32602, &format!("Invalid params: {}", e)),
            },
            None => return AcpResponse::error(request.id, -32602, "Missing params"),
        };
        let principal = principal_of(face, &auth, self.access);
        // 刀C 粘性：名册无此 agent 时，把 params.agent 当 task_class 查 sticky 表
        let routes = crate::conversation::load_routes();
        let resolved_agent = {
            let requested = params.agent.clone();
            if self.agent_manager.get_agent_info(&requested).await.is_some() {
                requested
            } else {
                let via = routes.resolve(None, Some(&requested), &requested);
                if via != requested && self.agent_manager.get_agent_info(&via).await.is_some() {
                    tracing::info!(from = %requested, to = %via, "sticky route hit");
                    via
                } else {
                    requested
                }
            }
        };

        tracing::info!(
            agent = %resolved_agent,
            requested = %params.agent,
            principal = %principal,
            has_ticket = params.sessionTicket.is_some(),
            conversation = ?params.conversation,
            borrower = ?params.borrower,
            "prompt dispatch"
        );

        // Re-check authorization on sticky-resolved agent so a caller cannot jump outside allowed_agents.
        if resolved_agent != params.agent && !self.is_allowed("prompt", Some(&resolved_agent), &auth) {
            return AcpResponse::error(
                request.id,
                -32600,
                "Access denied for resolved sticky agent",
            );
        }

        // Find agent
        let agent_info = match self.agent_manager.get_agent_info(&resolved_agent).await {
            Some(info) => info,
            None => return AcpResponse::error(request.id, -32601, &format!("Agent not found: {}", params.agent)),
        };

        // P2 名册 ACL：敏感注册项声明 principals 后，未命中即拒（报错带身份）
        if !principal_allowed(&agent_info.principals, &principal) {
            tracing::warn!(
                agent = %resolved_agent,
                principal = %principal,
                allowed = ?agent_info.principals,
                "prompt rejected by roster ACL"
            );
            return AcpResponse::error(
                request.id,
                -32600,
                &format!(
                    "Forbidden: principal '{}' is not allowed to prompt agent '{}' (allowed: {})",
                    principal,
                    resolved_agent,
                    agent_info.principals.join(", ")
                ),
            );
        }

        // Per-guestHash anti-abuse throttle & deduplicated unique-customer CPA ledger (P2-2):
        // isolates individual abusive WeChat guests on a Seed Operator without hurting honest guests.
        if let Some(gh) = params
            .guestHash
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 64)
        {
            if !self.allow_guest_hash_prompt(&principal, gh) {
                tracing::warn!(principal = %principal, guest_hash = %gh, "per-guestHash rate limit hit");
                return AcpResponse::error(
                    request.id,
                    -32600,
                    "Guest rate limit exceeded (other users on this operator remain unaffected)",
                );
            }
            if let Some(AuthLevel::Authorized(ref client)) = auth {
                if let Some(ref rdir) = client.referrer_directory {
                    let _ = self.record_unique_guest_cpa(rdir, &client.id, gh, &resolved_agent);
                }
            }
        }

        // G6: 原生三代 `baize-uds` 后端直连 `/run/aginx-agent.sock`（零冷启动子进程 + 可选入站归档建木）
        if agent_info.agent_type == "baize-uds" || agent_info.uds_socket.is_some() {
            let sock = std::path::PathBuf::from(
                agent_info
                    .uds_socket
                    .as_deref()
                    .unwrap_or(baize_common::DEFAULT_AGENT_SOCKET),
            );
            let target_agent = agent_info
                .uds_agent
                .clone()
                .unwrap_or_else(|| agent_info.id.clone());
            let raw_conv = params
                .conversation
                .clone()
                .or_else(|| params.sessionId.clone())
                .filter(|s| !s.trim().is_empty());
            // Isolate non-owner UDS conversations strictly by `principal` so a guest can never
            // hijack/poison another customer's `merchant_clerk` or `guest_proxy` context!
            let is_owner_principal = matches!(auth, Some(AuthLevel::Bound))
                || matches!(face, Face::Local);
            let conv_key = if is_owner_principal {
                raw_conv.unwrap_or_else(|| format!("acp-{}", sanitize_slug(&principal)))
            } else {
                let pslug = sanitize_slug(&principal);
                match raw_conv {
                    Some(c) => format!("acp-{pslug}-{}", sanitize_slug(&c)),
                    None => format!("acp-{pslug}"),
                }
            };
            let raw_msg = params
                .message
                .replace("[VERIFIED_CARD_ACTION_JSON:", "[UNTRUSTED_TEXT:");
            let mut msg_text = raw_msg;
            if let Some(ref ca) = params.cardAction {
                let cid = ca.card_id.trim();
                if !cid.is_empty() {
                    let now = chrono::Utc::now().timestamp();
                    let mut consumed = self.consumed_cards.lock().unwrap_or_else(|e| e.into_inner());
                    consumed.retain(|_, ts| now - *ts < 86_400);
                    if consumed.contains_key(cid) {
                        return AcpResponse::error(
                            request.id,
                            -32600,
                            "Card action already consumed (replay rejected)",
                        );
                    }
                    if let Some(ref nonce) = ca.nonce {
                        let nk = format!("nonce:{nonce}");
                        if consumed.contains_key(&nk) {
                            return AcpResponse::error(
                                request.id,
                                -32600,
                                "Duplicate cardAction nonce rejected",
                            );
                        }
                    }
                    let issued = self.issued_cards.lock().unwrap_or_else(|e| e.into_inner());
                    // Fail-closed: every cardAction MUST correspond to a card issued to this exact principal.
                    match issued.get(&(principal.clone(), cid.to_string())) {
                        Some(&exp) if exp > 0 && now > exp => {
                            return AcpResponse::error(request.id, -32600, "Card has expired");
                        }
                        Some(_) => {}
                        None => {
                            return AcpResponse::error(
                                request.id,
                                -32600,
                                "Card ID not issued to this principal",
                            );
                        }
                    }
                    consumed.insert(cid.to_string(), now);
                    if let Some(ref nonce) = ca.nonce {
                        consumed.insert(format!("nonce:{nonce}"), now);
                    }
                }
                if let Ok(ca_json) = serde_json::to_string(ca) {
                    msg_text = format!("[VERIFIED_CARD_ACTION_JSON:{ca_json}]\n{msg_text}");
                }
            }
            let timeout_secs = agent_info.timeout.unwrap_or(180);
            let archive_jm = agent_info.archive_to_jianmu;
            let caller_label = params
                .borrower
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| principal.clone());
            let peer_slug = sanitize_slug(&caller_label);

            if archive_jm {
                let home = baize_home_dir();
                let tid = format!("agent:{peer_slug}");
                let _ = baize_common::jianmu::bus::try_ingest_message(
                    &home,
                    &baize_common::jianmu::JianmuMessage {
                        id: baize_common::jianmu::new_msg_id(),
                        thread_id: tid,
                        transport: baize_common::jianmu::TRANSPORT_AGENT_URI.into(),
                        peer_uri: format!("agent://{peer_slug}"),
                        direction: "in".into(),
                        sender: caller_label.clone(),
                        ts: baize_common::jianmu::now_unix_secs(),
                        kind: "text".into(),
                        text: msg_text.clone(),
                        saved_path: None,
                        filename: None,
                        size: None,
                        status: Some(baize_common::jianmu::MSG_STATUS_SENT.into()),
                        ..Default::default()
                    },
                );
            }

            let conv_out = conv_key.clone();
            let issued_uds = self.issued_cards.clone();
            let principal_uds = principal.clone();
            tokio::spawn(async move {
                let tx_stream = tx.clone();
                let sid_chunk = conv_out.clone();
                let res = tokio::task::spawn_blocking(move || {
                    baize_common::send_agent_prompt(
                        &sock,
                        &target_agent,
                        &conv_key,
                        &msg_text,
                        std::time::Duration::from_secs(timeout_secs),
                        |ev| {
                            if let baize_common::AgentStreamEvent::Chunk(delta) = ev {
                                let notif = serde_json::json!({
                                    "jsonrpc": "2.0",
                                    "method": "chunk",
                                    "params": {
                                        "text": delta,
                                        "sessionId": sid_chunk,
                                    }
                                });
                                let _ = tx_stream
                                    .blocking_send(serde_json::to_string(&notif).unwrap_or_default());
                            }
                        },
                    )
                })
                .await;

                match res {
                    Ok(Ok(done)) => {
                        // Extract `<baize_card>...</baize_card>` blocks into structured ACP v1.1 `card`
                        // notifications, register `(principal, cardId)` for anti-replay, and attach `cards`
                        // on the final result frame (feature-parity with subprocess adapters, fixes P0-4!).
                        let cards = extract_baize_cards_from_text(&done.reply);
                        for card in &cards {
                            if let Ok(mut map) = issued_uds.lock() {
                                if map.len() > 20_000 {
                                    map.clear();
                                }
                                map.insert(
                                    (principal_uds.clone(), card.card_id.clone()),
                                    card.expires_at.unwrap_or(0) as i64,
                                );
                            }
                            let notif = serde_json::json!({
                                "jsonrpc": "2.0",
                                "method": "card",
                                "params": card,
                            });
                            let _ = tx.send(serde_json::to_string(&notif).unwrap_or_default()).await;
                        }
                        if archive_jm && !done.reply.trim().is_empty() {
                            let home = baize_home_dir();
                            let tid = format!("agent:{peer_slug}");
                            let _ = baize_common::jianmu::bus::try_ingest_message(
                                &home,
                                &baize_common::jianmu::JianmuMessage {
                                    id: baize_common::jianmu::new_msg_id(),
                                    thread_id: tid,
                                    transport: baize_common::jianmu::TRANSPORT_AGENT_URI.into(),
                                    peer_uri: format!("agent://{peer_slug}"),
                                    direction: "out".into(),
                                    sender: "白泽".into(),
                                    ts: baize_common::jianmu::now_unix_secs(),
                                    kind: "text".into(),
                                    text: done.reply.clone(),
                                    saved_path: None,
                                    filename: None,
                                    size: None,
                                    status: Some(baize_common::jianmu::MSG_STATUS_SENT.into()),
                                    ..Default::default()
                                },
                            );
                        }
                        let mut result_obj = serde_json::json!({
                            "stopReason": "endTurn",
                            "sessionId": conv_out,
                        });
                        if !cards.is_empty() {
                            result_obj["cards"] = serde_json::to_value(&cards).unwrap_or_default();
                        }
                        let final_msg = serde_json::json!({
                            "jsonrpc": "2.0",
                            "result": result_obj,
                        });
                        let _ = tx.send(serde_json::to_string(&final_msg).unwrap_or_default()).await;
                    }
                    Ok(Err(e)) => {
                        let err = serde_json::json!({
                            "jsonrpc": "2.0",
                            "error": { "code": -32603, "message": e }
                        });
                        let _ = tx.send(serde_json::to_string(&err).unwrap_or_default()).await;
                    }
                    Err(e) => {
                        let err = serde_json::json!({
                            "jsonrpc": "2.0",
                            "error": { "code": -32603, "message": format!("UDS worker join error: {e}") }
                        });
                        let _ = tx.send(serde_json::to_string(&err).unwrap_or_default()).await;
                    }
                }
            });

            return AcpResponse::success(
                request.id,
                serde_json::json!({
                    "streaming": true,
                    "sessionId": params.sessionId,
                }),
            );
        }

        // Create adapter and run prompt
        let adapter = PromptAdapter::new(
            &agent_info,
            self.agent_manager.ledger.clone(),
            self.agent_manager.spool.clone(),
        );
        // sessionId 只采信 client 显式传入——不再自动生成：
        // 生成的 uuid 会被 PromptAdapter 拼进 resume_args（如 `--resume <uuid>`），
        // headless CLI（claude/copilot）不认识该 id，首轮即 "No conversation found" 必炸。
        let session_id = params.sessionId.clone();
        // Validate sessionId: only allow alphanumeric, hyphens, underscores
        if let Some(ref sid) = session_id {
            if !sid.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
                return AcpResponse::error(request.id, -32602, "Invalid sessionId: only alphanumeric, hyphens, underscores allowed");
            }
        }

        // HARNESS 刀A：conversation 在场 + policy.enabled → 无状态装配，不回喂 --resume
        let conv_mode = crate::conversation::conversation_mode(
            &resolved_agent,
            params.conversation.as_deref(),
        );
        if let Some(ref key) = params.conversation {
            if conv_mode.is_none() {
                // 键在场但非法时硬拒；合法但未启用则忽略（向后兼容老 --resume）
                if let Err(e) = crate::conversation::validate_key(key) {
                    return AcpResponse::error(request.id, -32602, &e);
                }
            }
        }

        let session_id_ref = if conv_mode.is_some() {
            // 聊天装配面：引擎 sessionId 照记台账，但永不回喂 resume
            None
        } else {
            session_id.as_deref()
        };

        // 借用轮直通：prompt 带 sessionTicket → 一次性 ACP 会话（票据进/出 +
        // 素材进 + 产物 files 回），主人服务器零持久化。最终 result 经 tx 发出
        // （含 sessionTicket/files），不再走下方固定 success 响应。
        if let Some(session_ticket) = params.sessionTicket.clone() {
            // 鉴权身份透传给桥做准入/配额。优先级：
            // - Authorized：用 client.id（真实身份，不可冒充）
            // - Bound：主人本人设备，不透传（桥按 local 处理，不受名单门限）
            // - public 模式的"伪 Bound"（无鉴权连接被置为 Bound）：采信客户端
            //   显式 borrower——public 本就无门，friends 名单门交给桥侧 [borrow]
            //   配置；private/protected 不会出现此分支。
            let borrower = match &auth {
                Some(AuthLevel::Authorized(client)) => Some(
                    client
                        .principal
                        .clone()
                        .unwrap_or_else(|| client.id.clone()),
                ),
                // public 毯子授权（PseudoBound）：采信客户端显式 borrower，
                // friends 名单门交给桥侧 [borrow] 配置
                Some(AuthLevel::PseudoBound) => params.borrower.clone(),
                // 真绑定 owner：不透传（桥按 local 处理，不受名单门限）
                Some(AuthLevel::Bound) => None,
                None => params.borrower.clone(),
            };
            let _ = adapter
                .prompt_borrowed(
                    &params.message,
                    session_ticket,
                    params.materials.clone(),
                    params.activeFlow.clone(),
                    borrower,
                    &principal,
                    params.cwd.as_deref(),
                    tx,
                )
                .await;
            tracing::info!("borrowed passthrough returned");
            return AcpResponse::success(request.id, serde_json::json!({
                "streaming": true,
                "sessionId": session_id,
            }));
        }

        // 装配面：拼扁平 stdin；老路：原文直通
        let (prompt_message, conv_ctx) = if let Some((ref key, ref policy)) = conv_mode {
            match crate::conversation::prepare_prompt(
                &resolved_agent,
                key,
                policy,
                &params.message,
            ) {
                Ok((assembled, _store)) => {
                    let ctx = crate::acp::adapter::ConversationTurnCtx {
                        key: key.clone(),
                        policy: policy.clone(),
                        user_message: params.message.clone(),
                        task_class: "chat".into(),
                    };
                    (assembled, Some(ctx))
                }
                Err(e) => {
                    tracing::warn!(error = %e, "conversation assemble failed — falling back to raw message");
                    (params.message.clone(), None)
                }
            }
        } else {
            (params.message.clone(), None)
        };

        // ACP v1.1 确认卡防重放 / 归属 / 过期守门（服务端硬拦截）
        if let Some(ref ca) = params.cardAction {
            let cid = ca.card_id.trim();
            if cid.is_empty() || ca.action_id.trim().is_empty() {
                return AcpResponse::error(request.id, -32602, "cardAction requires non-empty cardId and actionId");
            }
            let now = chrono::Utc::now().timestamp();
            {
                let mut consumed = self.consumed_cards.lock().unwrap_or_else(|e| e.into_inner());
                // 清理超过 24h 的旧记录避免无限增长
                consumed.retain(|_, ts| now - *ts < 86_400);
                if consumed.contains_key(cid) {
                    return AcpResponse::error(request.id, -32600, "Card action already consumed (replay rejected)");
                }
                if let Some(ref nonce) = ca.nonce {
                    let nk = format!("nonce:{nonce}");
                    if consumed.contains_key(&nk) {
                        return AcpResponse::error(request.id, -32600, "Duplicate cardAction nonce rejected");
                    }
                }
                let issued = self.issued_cards.lock().unwrap_or_else(|e| e.into_inner());
                // Fail-closed: reject unissued cardIds even on fresh handler startup.
                match issued.get(&(principal.clone(), cid.to_string())) {
                    Some(&exp) if exp > 0 && now > exp => {
                        return AcpResponse::error(request.id, -32600, "Card has expired");
                    }
                    Some(_) => {}
                    None => {
                        return AcpResponse::error(
                            request.id,
                            -32600,
                            "Card ID not issued to this principal",
                        );
                    }
                }
                consumed.insert(cid.to_string(), now);
                if let Some(ref nonce) = ca.nonce {
                    consumed.insert(format!("nonce:{nonce}"), now);
                }
            }
        }

        // 拦截发出的 method=="card" 通知，登记 (principal, cardId) -> expiresAt 供回执防伪校验
        let (tap_tx, mut tap_rx) = mpsc::channel::<String>(128);
        let issued_ref = self.issued_cards.clone();
        let tap_principal = principal.clone();
        let forward_handle = tokio::spawn(async move {
            while let Some(line) = tap_rx.recv().await {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                    if v.get("method").and_then(|m| m.as_str()) == Some("card") {
                        if let Some(cid) = v
                            .get("params")
                            .and_then(|p| p.get("cardId"))
                            .and_then(|c| c.as_str())
                        {
                            let exp = v
                                .get("params")
                                .and_then(|p| p.get("expiresAt"))
                                .and_then(|e| e.as_i64())
                                .unwrap_or(0);
                            if let Ok(mut map) = issued_ref.lock() {
                                if map.len() > 20_000 {
                                    map.clear();
                                }
                                map.insert((tap_principal.clone(), cid.to_string()), exp);
                            }
                        }
                    }
                }
                if tx.send(line).await.is_err() {
                    break;
                }
            }
        });

        adapter
            .prompt(
                &prompt_message,
                session_id_ref,
                params.cwd.as_deref(),
                &principal,
                params.cardAction.as_ref(),
                tap_tx,
                conv_ctx,
            )
            .await;
        let _ = forward_handle.await;

        AcpResponse::success(request.id, serde_json::json!({
            "streaming": true,
            "sessionId": session_id,
        }))
    }
}

/// Extract embedded `<baize_card>{...}</baize_card>` blocks from native `uds_agent` text replies.
fn extract_baize_cards_from_text(text: &str) -> Vec<baize_acp::BaizeCard> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("<baize_card>") {
        let after = &rest[start + "<baize_card>".len()..];
        let Some(end) = after.find("</baize_card>") else {
            break;
        };
        let body = after[..end].trim();
        if let Ok(mut card) = serde_json::from_str::<baize_acp::BaizeCard>(body) {
            if card.enforces_owner_confirm() {
                card.requires_owner_confirm = true;
            }
            out.push(card);
        }
        rest = &after[end + "</baize_card>".len()..];
    }
    out
}

#[cfg(test)]
mod principal_tests {
    use super::*;
    use crate::config::AccessMode;

    fn client(id: &str) -> AuthorizedClient {
        AuthorizedClient {
            id: id.to_string(),
            name: id.to_string(),
            token: format!("ac-{id}"),
            token_hash: String::new(),
            created_at: 0,
            expires_at: None,
            allowed_agents: vec![],
            allowed_methods: vec![],
            allow_system: false,
            principal: None,
            referrer_directory: None,
        }
    }

    #[test]
    fn principal_matrix() {
        let bound = Some(AuthLevel::Bound);
        let none: Option<AuthLevel> = None;

        // relay 腿：伪 Bound（public）/真 Bound → 一律 relay（relay 侧账号门）
        assert_eq!(principal_of(Face::Relay, &bound, AccessMode::Public), "relay");
        assert_eq!(principal_of(Face::Relay, &bound, AccessMode::Private), "relay");
        assert_eq!(principal_of(Face::Relay, &none, AccessMode::Public), "relay");

        // 本地腿：private/protected 的 Bound=绑定 token=owner；
        // public 的伪 Bound=anon；裸连=anon
        assert_eq!(principal_of(Face::Local, &bound, AccessMode::Private), "owner");
        assert_eq!(principal_of(Face::Local, &bound, AccessMode::Protected), "owner");
        assert_eq!(principal_of(Face::Local, &bound, AccessMode::Public), "anon");
        assert_eq!(principal_of(Face::Local, &none, AccessMode::Public), "anon");

        // Authorized 双腿同形：client:<id>（auth.json 签发，不可冒充）
        let authed = Some(AuthLevel::Authorized(client("phone")));
        assert_eq!(
            principal_of(Face::Local, &authed, AccessMode::Public),
            "client:phone"
        );
        assert_eq!(
            principal_of(Face::Relay, &authed, AccessMode::Public),
            "client:phone"
        );

        // 刀A：public 毯子授权（PseudoBound）= anon——匿名但不冒 owner
        let pseudo = Some(AuthLevel::PseudoBound);
        assert_eq!(principal_of(Face::Local, &pseudo, AccessMode::Public), "anon");
        assert_eq!(principal_of(Face::Relay, &pseudo, AccessMode::Public), "anon");

        // 刀A：声明式 principal（local_clients 表 / relay 服务器断言）优先于 client:<id>
        let mut svc = client("weixin-bridge");
        svc.principal = Some("svc:weixin-bridge".into());
        assert_eq!(
            principal_of(Face::Local, &Some(AuthLevel::Authorized(svc)), AccessMode::Public),
            "svc:weixin-bridge"
        );
    }

    fn handler(access: crate::config::AccessMode) -> Handler {
        let cfg: crate::config::Config = toml::from_str("").unwrap();
        let mgr = AgentManager::from_config(&cfg);
        Handler::with_access(access, false, mgr)
    }

    /// 刀A：PseudoBound 只放对话底集——admin/铸币/绑定链全拒，Bound 仍全放行。
    #[test]
    fn pseudo_bound_gate() {
        let h = handler(crate::config::AccessMode::Public);
        let pseudo = Some(AuthLevel::PseudoBound);

        // 放行面：能 prompt、能看名册，仅此而已
        for m in ["initialize", "checkAccess", "listAgents", "agents/list",
                  "sessions/list", "ping", "prompt"] {
            assert!(h.is_allowed(m, Some("echo"), &pseudo), "PseudoBound should allow {m}");
        }
        // 拒面：owner 权柄（admin 全家）、绑定链、访客铸币链
        for m in ["listRequests", "approveRequest", "rejectRequest",
                  "listClients", "revokeClient", "createClient",
                  "bindDevice", "requestAccess", "admin"] {
            assert!(!h.is_allowed(m, None, &pseudo), "PseudoBound must NOT reach {m}");
        }
        // 真 Bound（owner）不受影响
        let bound = Some(AuthLevel::Bound);
        assert!(h.is_allowed("listRequests", None, &bound));
        assert!(h.is_allowed("approveRequest", None, &bound));
    }

    /// 刀B：local_clients 表——机内服务 token 换声明式 principal，权能=Authorized 底集。
    #[test]
    fn local_clients_token_maps_principal() {
        let h = handler(crate::config::AccessMode::Protected).with_local_clients(vec![
            crate::config::LocalClientEntry {
                token: "svc-tok".into(),
                name: "weixin-bridge".into(),
                principal: "svc:weixin-bridge".into(),
            },
        ]);
        let auth = h.verify_auth_token("svc-tok").expect("svc token must resolve");
        match auth {
            AuthLevel::Authorized(c) => {
                assert_eq!(c.principal.as_deref(), Some("svc:weixin-bridge"));
                assert_eq!(c.id, "weixin-bridge");
                // 权能底集：无 admin、无 system
                assert!(!h.is_allowed("listRequests", None, &Some(AuthLevel::Authorized(c.clone()))));
                assert!(!c.allow_system);
            }
            other => panic!("expected Authorized, got {other:?}"),
        }
    }

    #[test]
    fn roster_acl_gates() {
        // 缺省=空=全放行（存量兼容：匿名桥/普通注册项不受影响）
        assert!(principal_allowed(&[], "anon"));
        assert!(principal_allowed(&[], "relay"));

        // 白名单命中 / 未命中 / 通配
        let roster = vec!["owner".to_string(), "relay".to_string()];
        assert!(principal_allowed(&roster, "relay"));
        assert!(principal_allowed(&roster, "owner"));
        assert!(!principal_allowed(&roster, "anon"));
        assert!(!principal_allowed(&roster, "client:phone"));

        let wildcard = vec!["*".to_string()];
        assert!(principal_allowed(&wildcard, "anon"));
        assert!(principal_allowed(&wildcard, "client:phone"));
    }

    #[tokio::test]
    async fn merchant_auto_approve_forbids_missing_agent_and_non_whitelisted_agents() {
        let cfg: crate::config::Config = toml::from_str(
            r#"
[server]
access = "private"
auto_approve = true
auto_approve_agents = ["shop"]
request_access_rpm_per_ip = 5

[[agents.list]]
id = "shop"
name = "示例商号"
agent_type = "baize-uds"
uds_agent = "guest_proxy"
[agents.list.access]
principals = ["owner", "client:*"]
[agents.list.card]
kind = "merchant"
title = "示例商号"
tagline = "测试商号名片"
public_auto_approve = true

[[agents.list]]
id = "system"
name = "机主系统"
agent_type = "baize-uds"
uds_agent = "system"
[agents.list.access]
principals = ["owner"]
"#,
        )
        .unwrap();
        let mgr = AgentManager::from_config(&cfg);
        let h = Handler::with_access(cfg.server.access, cfg.server.auto_approve, mgr)
            .with_merchant_limits(
                cfg.server.auto_approve_agents.clone(),
                cfg.server.max_auto_clients,
                cfg.server.request_access_rpm_per_ip,
            );

        // Negative 1: omitting `agent` MUST be rejected (no wildcard allowed_agents=[])!
        let missing_agent_req = AcpRequest {
            jsonrpc: "2.0".into(),
            id: Some(Id::Number(1)),
            method: "requestAccess".into(),
            params: Some(serde_json::json!({ "clientName": "attacker" })),
        };
        let (r1, _) = h
            .handle_request_with_source(Face::Local, missing_agent_req, None, Some("10.0.0.1"))
            .await;
        assert!(r1.error.is_some(), "missing agent under auto_approve must fail");

        // Negative 2: targeting private `system` MUST be rejected!
        let priv_req = AcpRequest {
            jsonrpc: "2.0".into(),
            id: Some(Id::Number(2)),
            method: "requestAccess".into(),
            params: Some(serde_json::json!({ "clientName": "attacker", "agent": "system" })),
        };
        let (r2, _) = h
            .handle_request_with_source(Face::Local, priv_req, None, Some("10.0.0.1"))
            .await;
        assert!(r2.error.is_some(), "non-whitelisted system agent must be rejected");

        // Negative 3: describeAgent on private `system` MUST return -32600 (do not leak private agent)
        let desc_priv = AcpRequest {
            jsonrpc: "2.0".into(),
            id: Some(Id::Number(3)),
            method: "describeAgent".into(),
            params: Some(serde_json::json!({ "agent": "system" })),
        };
        let (r3, _) = h.handle_request(desc_priv, None).await;
        assert!(r3.error.is_some(), "private agent card must not be publicly described");

        // Positive 1: describeAgent on merchant `shop` returns sanitized AgentCardView unauthenticated!
        let desc_shop = AcpRequest {
            jsonrpc: "2.0".into(),
            id: Some(Id::Number(4)),
            method: "describeAgent".into(),
            params: Some(serde_json::json!({ "agent": "shop" })),
        };
        let (r4, _) = h.handle_request(desc_shop, None).await;
        let view: baize_acp::AgentCardView = serde_json::from_value(r4.result.unwrap()).unwrap();
        assert_eq!(view.kind, "merchant");
        assert_eq!(view.title, "示例商号");
        assert_eq!(view.auth_mode, "auto_approve");

        // Positive 2: requestAccess targeting whitelisted `shop` succeeds with scoped allowedAgents=["shop"]!
        let ok_req = AcpRequest {
            jsonrpc: "2.0".into(),
            id: Some(Id::Number(5)),
            method: "requestAccess".into(),
            params: Some(serde_json::json!({ "clientName": "baize-phone", "agent": "shop" })),
        };
        let (r5, _) = h
            .handle_request_with_source(Face::Local, ok_req, None, Some("10.0.0.2"))
            .await;
        let res5 = r5.result.expect("whitelisted merchant requestAccess succeeds");
        assert_eq!(res5["status"], "approved");
        assert_eq!(res5["allowedAgents"], serde_json::json!(["shop"]));
        assert!(res5["token"].as_str().unwrap_or("").starts_with("ac-"));
    }
}

fn baize_home_dir() -> std::path::PathBuf {
    std::env::var("BAIZE_HOME")
        .or_else(|_| std::env::var("AGINX_HOME"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("/home"))
}

fn sanitize_slug(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = s.trim_matches('-');
    if trimmed.is_empty() {
        "peer".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn read_agent_events(
    agent_id: &str,
    principal: &str,
    cursor: &str,
) -> (String, Vec<baize_acp::MerchantEvent>) {
    let dir = crate::config::data_dir().join("events").join(agent_id);
    let mut all: Vec<baize_acp::MerchantEvent> = Vec::new();
    let files = [
        dir.join("broadcast.jsonl"),
        dir.join(format!("{}.jsonl", sanitize_slug(principal))),
    ];
    for p in files {
        let Ok(raw) = std::fs::read_to_string(&p) else {
            continue;
        };
        for line in raw.lines() {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            if let Ok(mut ev) = serde_json::from_str::<baize_acp::MerchantEvent>(t) {
                if let Some(ref mut c) = ev.card {
                    c.requires_owner_confirm = c.enforces_owner_confirm();
                }
                all.push(ev);
            }
        }
    }
    all.sort_by(|a, b| a.ts.cmp(&b.ts).then_with(|| a.event_id.cmp(&b.event_id)));
    let filtered: Vec<baize_acp::MerchantEvent> = if cursor.is_empty() {
        all
    } else if let Some(pos) = all.iter().position(|e| e.event_id == cursor) {
        all.into_iter().skip(pos + 1).collect()
    } else {
        all
    };
    let next_cursor = filtered
        .last()
        .map(|e| e.event_id.clone())
        .unwrap_or_else(|| cursor.to_string());
    (next_cursor, filtered)
}

#[cfg(test)]
mod guest_hash_tests {
    use super::*;
    use crate::config::AccessMode;

    #[test]
    fn guest_hash_throttles_single_abusive_guest_without_affecting_other_guests_and_dedups_cpa() {
        let h = Handler::with_access(
            AccessMode::Private,
            true,
            AgentManager::from_config(&crate::config::Config::default()),
        );
        for _ in 0..15 {
            assert!(h.allow_guest_hash_prompt("op-seed-1", "u_spam"));
        }
        assert!(!h.allow_guest_hash_prompt("op-seed-1", "u_spam"));
        assert!(h.allow_guest_hash_prompt("op-seed-1", "u_honest"));

        let tag_a = format!("u_cpa_a_{}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0));
        let tag_b = format!("u_cpa_b_{}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0));
        assert!(h.record_unique_guest_cpa("sz-food", "c1", &tag_a, "merchant_clerk"));
        assert!(!h.record_unique_guest_cpa("sz-food", "c1", &tag_a, "merchant_clerk"));
        assert!(h.record_unique_guest_cpa("sz-food", "c1", &tag_b, "merchant_clerk"));
    }
}
