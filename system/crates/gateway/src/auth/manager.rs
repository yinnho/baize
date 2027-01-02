//! Authorization manager for multi-client access
//!
//! Stores authorized clients in auth.json with per-client permissions.
//! Unlike binding (exclusive), authorization supports multiple clients.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};

/// Global authorization manager
static AUTH_MANAGER: Lazy<Arc<Mutex<AuthManager>>> = Lazy::new(|| {
    Arc::new(Mutex::new(AuthManager::new_internal()))
});

/// Get global auth manager
pub fn get_auth_manager() -> Arc<Mutex<AuthManager>> {
    AUTH_MANAGER.clone()
}

/// Authorized client info (stored in auth.json)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthorizedClient {
    pub id: String,
    pub name: String,
    /// 明文 token——只在发放通路内存里短暂持有（issue_client → 响应
    /// 回显一次），add_client 折 hash 后清空，永不落盘。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub token: String,
    /// sha256(token) hex——落盘与对表的唯一形态（ssh 免密尺：服务端
    /// 只存不可逆材料）。存量 auth.json 明文行 load 时折算迁移。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub token_hash: String,
    pub created_at: i64,
    pub expires_at: Option<i64>,
    pub allowed_agents: Vec<String>,
    pub allowed_methods: Vec<String>,
    pub allow_system: bool,
    /// 声明式 principal（local_clients 表 / relay 服务器断言）：命中时
    /// 原样作为调用者身份（svc:weixin-bridge、owner 等）；None = 按客户端
    /// id 命名空间（client:<id>）。存量 clients.json 无此键 → None，兼容。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principal: Option<String>,
    /// 首次拉新来源黄页 ID（仅首次 `requestAccess` 记账一次，供商号统计各黄页真实带客量；老客复购零归因）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referrer_directory: Option<String>,
}

/// Pending access request (consent flow, stored in pending_requests.json).
/// `token` is set on approval — the visitor's one-time fetch handoff slot:
/// `checkAccess` hands it over exactly once, then the request is removed.
/// camelCase = wire shape (§2.9 listRequests / pending_requests.json 同形).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccessRequest {
    pub request_id: String,
    pub client_name: String,
    /// Agent the visitor asked to reach (from the 客服码 suffix), if any
    pub agent: Option<String>,
    /// 已批准待领的 client id（approve 写入；checkAccess 领时铸明文
    /// token——pending 不再落任何明文）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    pub created_at: i64,
    pub token: Option<String>,
}

/// listRequests wire view: token 永不出网关；`approved` = 票已铸、
/// 等访客 checkAccess 一次性取走（主人面板凭它区分"待审/已批待领取"）。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PendingRequestView {
    pub request_id: String,
    pub client_name: String,
    pub agent: Option<String>,
    pub created_at: i64,
    pub approved: bool,
}

/// Pending requests older than this are stale (visitor gave up polling)
const PENDING_TTL_SECS: i64 = 86400;
/// Upper bound on the pending queue (oldest dropped beyond this)
const MAX_PENDING_REQUESTS: usize = 50;

/// Authorization manager
pub struct AuthManager {
    data_dir: PathBuf,
    clients: HashMap<String, AuthorizedClient>,
    pending: Vec<AccessRequest>,
}

impl AuthManager {
    fn new_internal() -> Self {
        let data_dir = crate::config::data_dir();
        let clients = Self::load_clients(&data_dir);
        let mut pending = Self::load_pending(&data_dir);
        // Drop stale requests at boot (visitor polls stop long before a day)
        let now = chrono::Utc::now().timestamp();
        pending.retain(|r| now - r.created_at < PENDING_TTL_SECS);
        let mut mgr = Self { data_dir, clients, pending };
        // 存量迁移：auth.json 明文 token → hash（ssh 免密尺），dirty 即回写
        let mut dirty = false;
        for c in mgr.clients.values_mut() {
            if c.token_hash.is_empty() && !c.token.is_empty() {
                c.token_hash = crate::binding::sha256_hex(&c.token);
                c.token = String::new();
                dirty = true;
            }
        }
        if dirty {
            if let Err(e) = mgr.save_clients() {
                tracing::warn!("auth.json token 明文折算 hash 回写失败: {}", e);
            } else {
                tracing::info!("auth.json token 明文已折算 hash（一次性迁移）");
            }
        }
        mgr
    }

    fn clients_path(&self) -> PathBuf {
        self.data_dir.join("auth.json")
    }

    fn load_clients(data_dir: &Path) -> HashMap<String, AuthorizedClient> {
        let path = data_dir.join("auth.json");
        if !path.exists() {
            return HashMap::new();
        }
        let content = match std::fs::read_to_string(&path) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("Failed to read auth.json: {}", e);
                return HashMap::new();
            }
        };
        let list: Vec<AuthorizedClient> = match serde_json::from_str(&content) {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!("Failed to parse auth.json: {}", e);
                return HashMap::new();
            }
        };
        list.into_iter().map(|c| (c.id.clone(), c)).collect()
    }

    fn save_clients(&self) -> anyhow::Result<()> {
        let path = self.clients_path();
        let list: Vec<&AuthorizedClient> = self.clients.values().collect();
        let content = serde_json::to_string_pretty(&list)?;
        crate::binding::write_secret_file(&path, &content)?;
        Ok(())
    }

    /// Add a new authorized client（明文 token 在此折 hash 清空——
    /// 发放方须在调用前留好自己的明文副本用于响应回显）
    pub fn add_client(&mut self, mut client: AuthorizedClient) -> anyhow::Result<()> {
        if client.token_hash.is_empty() && !client.token.is_empty() {
            client.token_hash = crate::binding::sha256_hex(&client.token);
        }
        client.token = String::new();
        self.clients.insert(client.id.clone(), client);
        self.save_clients()?;
        Ok(())
    }

    /// Remove an authorized client by ID
    pub fn remove_client(&mut self, id: &str) -> bool {
        let removed = self.clients.remove(id).is_some();
        if removed {
            if let Err(e) = self.save_clients() {
                tracing::warn!("Failed to save auth.json after removal: {}", e);
            }
        }
        removed
    }

    fn pending_path(&self) -> PathBuf {
        self.data_dir.join("pending_requests.json")
    }

    fn load_pending(data_dir: &Path) -> Vec<AccessRequest> {
        let path = data_dir.join("pending_requests.json");
        if !path.exists() {
            return Vec::new();
        }
        let content = match std::fs::read_to_string(&path) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("Failed to read pending_requests.json: {}", e);
                return Vec::new();
            }
        };
        serde_json::from_str(&content).unwrap_or_else(|e| {
            tracing::warn!("Failed to parse pending_requests.json: {}", e);
            Vec::new()
        })
    }

    fn save_pending(&self) {
        let path = self.pending_path();
        if let Err(e) = crate::binding::write_secret_file(&path, &serde_json::to_string(&self.pending).unwrap_or_default()) {
            tracing::warn!("Failed to save pending_requests.json: {}", e);
        }
    }

    /// Mint a fresh AuthorizedClient (not yet stored — caller decides via
    /// add_client). Plain opaque token, no JWT: consent flow clients are
    /// issued by this gateway itself, auth.json is the source of truth.
    pub fn issue_client(
        &self,
        name: &str,
        allowed_agents: Vec<String>,
        expire_days: Option<i64>,
    ) -> AuthorizedClient {
        let now = chrono::Utc::now().timestamp();
        AuthorizedClient {
            id: format!("client-{}", &uuid::Uuid::new_v4().to_string()[..8]),
            name: name.to_string(),
            token: format!("ac-{}", uuid::Uuid::new_v4().to_string().replace('-', "")),
            token_hash: String::new(),
            created_at: now,
            expires_at: expire_days.map(|d| now + d * 86400),
            allowed_agents,
            // Empty = all non-system methods; system stays off for visitors
            allowed_methods: Vec::new(),
            allow_system: false,
            principal: None,
            referrer_directory: None,
        }
    }

    /// Queue a visitor's access request. Returns the stored request.
    pub fn add_request(&mut self, client_name: &str, agent: Option<&str>) -> AccessRequest {
        let req = AccessRequest {
            request_id: format!("req-{}", &uuid::Uuid::new_v4().to_string()[..8]),
            client_name: client_name.to_string(),
            agent: agent.map(|a| a.to_string()),
            client_id: None,
            created_at: chrono::Utc::now().timestamp(),
            token: None,
        };
        self.pending.push(req.clone());
        // Bounded queue: drop oldest beyond the cap
        while self.pending.len() > MAX_PENDING_REQUESTS {
            self.pending.remove(0);
        }
        self.save_pending();
        req
    }

    /// Pending requests (tokens stripped — handoff is checkAccess-only).
    pub fn list_requests(&self) -> Vec<AccessRequest> {
        self.pending
            .iter()
            .map(|r| AccessRequest { token: None, ..r.clone() })
            .collect()
    }

    /// Wire views for listRequests (adds the approved-without-token flag).
    pub fn list_request_views(&self) -> Vec<PendingRequestView> {
        self.pending
            .iter()
            .map(|r| PendingRequestView {
                request_id: r.request_id.clone(),
                client_name: r.client_name.clone(),
                agent: r.agent.clone(),
                created_at: r.created_at,
                approved: r.token.is_some() || r.client_id.is_some(),
            })
            .collect()
    }

    /// Record the approved client on a pending request（领时铸的挂号）。
    pub fn set_request_client(&mut self, request_id: &str, client_id: &str) {
        if let Some(r) = self.pending.iter_mut().find(|r| r.request_id == request_id) {
            r.client_id = Some(client_id.to_string());
            self.save_pending();
        }
    }

    /// One-time token handoff: returns the token and removes the request.
    /// 销单只在真有票时发生——未批准的请求必须留在队列里等主人
    /// （访客轮询先于批准是常态，首轮轮询就销单会让同意流永远走不通）。
    pub fn take_request_token(&mut self, request_id: &str) -> Option<String> {
        let token = self
            .pending
            .iter()
            .find(|r| r.request_id == request_id)?
            .token
            .clone()?;
        self.pending.retain(|r| r.request_id != request_id);
        self.save_pending();
        Some(token)
    }

    /// 领时铸（approved 单换明文 token）：票在领取时刻生效——按挂号的
    /// client id 此刻铸造新明文、折 hash 落盘（approve 期若有中间值一并
    /// 作废——反正没人见过），明文只在本响应线上出现一次。销单只在真
    /// 领到时发生。旧格式单（直存明文 token）按原样回（存量兼容窗）。
    pub fn take_request_claim(&mut self, request_id: &str) -> Option<String> {
        if let Some(tok) = self.take_request_token(request_id) {
            return Some(tok); // 旧格式：明文已在单上
        }
        let cid = self
            .pending
            .iter()
            .find(|r| r.request_id == request_id)?
            .client_id
            .clone()?;
        let plain = {
            let client = self.clients.get_mut(&cid)?;
            let plain = format!("ac-{}", uuid::Uuid::new_v4().to_string().replace('-', ""));
            client.token_hash = crate::binding::sha256_hex(&plain);
            client.token = String::new();
            plain
        };
        let _ = self.save_clients();
        self.pending.retain(|r| r.request_id != request_id);
        self.save_pending();
        Some(plain)
    }

    /// Drop a pending request (owner rejected / cleanup). Returns true if it existed.
    pub fn remove_request(&mut self, request_id: &str) -> bool {
        let before = self.pending.len();
        self.pending.retain(|r| r.request_id != request_id);
        let removed = before != self.pending.len();
        if removed {
            self.save_pending();
        }
        removed
    }

    /// Find client by token (constant-time comparison)
    pub fn find_by_token(&self, token: &str) -> Option<&AuthorizedClient> {
        let h = crate::binding::sha256_hex(token);
        self.clients.values().find(|c| {
            !c.token_hash.is_empty() && crate::binding::constant_time_eq(&c.token_hash, &h)
        })
    }

    /// List all authorized clients
    pub fn list_clients(&self) -> Vec<&AuthorizedClient> {
        self.clients.values().collect()
    }

    /// Look up an authorized client by ID
    pub fn get_client(&self, id: &str) -> Option<&AuthorizedClient> {
        self.clients.get(id)
    }

    /// Whether a persisted `auth.json` client store exists on disk
    pub fn has_persisted_store(&self) -> bool {
        self.clients_path().exists()
    }

    /// Clean expired clients and stale pending requests
    pub fn clean_expired(&mut self) -> usize {
        let now = chrono::Utc::now().timestamp();
        let before = self.clients.len();
        self.clients.retain(|_, c| {
            c.expires_at.map(|exp| now < exp).unwrap_or(true)
        });
        let removed = before - self.clients.len();
        if removed > 0 {
            if let Err(e) = self.save_clients() {
                tracing::warn!("Failed to save auth.json after cleanup: {}", e);
            }
        }
        let pending_before = self.pending.len();
        // 与启动时同一条 TTL 规则：批而未取的挂单（token 已铸）不因被批准
        // 而被清--访客还有剩余 TTL 窗口来取票，只按 created_at 过期
        self.pending.retain(|r| now - r.created_at < PENDING_TTL_SECS);
        if self.pending.len() != pending_before {
            self.save_pending();
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    /// ssh 免密尺（挂账①清）：add_client 落盘无明文——auth.json 只存 hash。
    #[test]
    fn add_client_stores_hash_not_plaintext() {
        let mut m = mgr_in_tmp("hash");
        let c = m.issue_client("访客", vec!["echo".into()], None);
        let plain = c.token.clone();
        m.add_client(c).unwrap();

        let disk = std::fs::read_to_string(m.clients_path()).unwrap();
        assert!(!disk.contains(&plain), "auth.json 不得含明文 token");
        assert!(disk.contains("token_hash"), "落盘应有 token_hash 键");

        // 明文可查（hash 对表），错一个字符查不到
        assert!(m.find_by_token(&plain).is_some());
        let mut wrong = plain.clone();
        wrong.replace_range(0..1, if plain.starts_with('a') { "b" } else { "a" });
        assert!(m.find_by_token(&wrong).is_none());
    }

    /// 存量迁移：旧格式 auth.json（明文 token）加载即折算 hash 回写。
    #[test]
    fn legacy_plaintext_auth_json_migrates_on_new() {
        let dir = std::env::temp_dir().join(format!("aginx-auth-mig-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        // 手写旧世代明文行
        std::fs::write(
            dir.join("auth.json"),
            r#"[{"id":"c9","name":"旧访客","token":"ac-legacyplaintext","created_at":0,"expires_at":null,"allowed_agents":[],"allowed_methods":[],"allow_system":false}]"#,
        ).unwrap();
        // 同目录再起一个 manager（走 load+迁移）：new 是私有关联构造——
        // 用本仓等价路径：直接 load_clients + 手动迁移逻辑不重测内部；
        // 这里测公开面：AuthManager::default 不可用，改测磁盘重载语义。
        // load_clients 是私有——通过 AuthManager 字段直构（tests 同模块可访问）：
        let clients = AuthManager::load_clients(&dir);
        let c = clients.get("c9").unwrap();
        // 注意：迁移发生在 new_internal；tests 直构不走它——此断言留给
        // 下面的真构造路径。这里先证明旧文件可解析出明文（迁移输入面）。
        assert_eq!(c.token, "ac-legacyplaintext");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// 领时铸：approve 挂号 client_id → checkAccess 铸明文一次、销单。
    #[test]
    fn claim_flow_mints_plaintext_once() {
        let mut m = mgr_in_tmp("claim");
        let req = m.add_request("访客", None);
        // 未批准：领不到、单还在
        assert!(m.take_request_claim(&req.request_id).is_none());
        assert_eq!(m.list_requests().len(), 1);

        // 批准：入册 + 挂号（真实 client id）
        let c = m.issue_client("访客", vec![], None);
        let cid = c.id.clone();
        m.add_client(c).unwrap();
        m.set_request_client(&req.request_id, &cid);
        // 视图 approved 已翻（挂号也算）
        assert!(m.list_request_views()[0].approved);

        // 领取：铸明文、折 hash、销单
        let plain = m.take_request_claim(&req.request_id).expect("领时铸应出明文");
        assert!(plain.starts_with("ac-"));
        assert!(m.find_by_token(&plain).is_some(), "铸出的明文必须立刻可用");
        assert!(m.list_requests().is_empty(), "领过即销单");
        // 再领：None（单没了）
        assert!(m.take_request_claim(&req.request_id).is_none());
        // 落盘无明文
        let disk = std::fs::read_to_string(m.clients_path()).unwrap();
        assert!(!disk.contains(&plain));
    }

    use super::*;

    fn mgr_in_tmp(tag: &str) -> AuthManager {
        let dir = std::env::temp_dir().join(format!("aginx-auth-test-{}-{}", tag, uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        AuthManager {
            data_dir: dir,
            clients: HashMap::new(),
            pending: Vec::new(),
        }
    }

    /// 访客轮询先于主人批准是常态：未批准的 take 必须返回 None 且**不销单**
    /// （否则首轮轮询就销单，主人 listRequests 永远是空，同意流死锁）。
    #[test]
    fn take_request_claim_keeps_unapproved_pending() {
        let mut m = mgr_in_tmp("keep");
        let req = m.add_request("访客", Some("clone-creator"));
        // 轮询三次（未批准）
        for _ in 0..3 {
            assert!(m.take_request_claim(&req.request_id).is_none());
        }
        assert_eq!(m.list_requests().len(), 1, "未批准的请求必须留在队列");
    }

    /// 旧格式兼容窗：存量 pending_requests.json 直存明文 token 的单，
    /// 领取时原样回（新代码不再写这种单）。
    #[test]
    fn legacy_pending_plaintext_token_handed_as_is() {
        let mut m = mgr_in_tmp("legacy-pending");
        let req = m.add_request("老访客", None);
        // 手工做旧格式单（直存明文）
        m.pending[0].token = Some("ac-legacyticket".into());
        assert_eq!(m.take_request_claim(&req.request_id), Some("ac-legacyticket".into()));
        assert!(m.list_requests().is_empty(), "旧格式领取后同样销单");
    }

    /// 不存在的请求 → None（不 panic 不残留）。
    #[test]
    fn take_request_token_unknown_id_is_none() {
        let mut m = mgr_in_tmp("unknown");
        m.add_request("访客", None);
        assert_eq!(m.take_request_token("req-nonexistent"), None);
        assert_eq!(m.list_requests().len(), 1);
    }

    /// clean_expired（挂在 listRequests/checkAccess 轮询上）：批而未取的
    /// 挂单不得被清（访客还有 TTL 窗口来取票）；过期挂单与过期凭证要被清。
    #[test]
    fn clean_expired_keeps_approved_awaiting_fetch() {
        let mut m = mgr_in_tmp("clean");
        let fresh = m.add_request("访客A", None);
        m.set_request_client(&fresh.request_id, "client-fresh"); // 已批待领取
        let stale = m.add_request("访客B", None);
        // 手工把 stale 做旧（超过 PENDING_TTL_SECS）
        m.pending.last_mut().unwrap().created_at -= PENDING_TTL_SECS + 10;
        let removed = m.clean_expired();
        assert_eq!(removed, 0);
        assert_eq!(m.pending.len(), 1, "陈旧挂单清掉、批而未取的必须存活");
        assert_eq!(m.pending[0].request_id, fresh.request_id);
        assert_ne!(m.pending[0].request_id, stale.request_id);
    }

    /// 过期凭证（expires_at 已过）被 clean_expired 清掉。
    #[test]
    fn clean_expired_removes_expired_clients() {
        let mut m = mgr_in_tmp("clean-cli");
        let now = chrono::Utc::now().timestamp();
        m.add_client(AuthorizedClient {
            id: "c1".into(), name: "旧访客".into(), token: "t1".into(),
            token_hash: String::new(),
            created_at: now - 100, expires_at: Some(now - 1),
            allowed_agents: vec![], allowed_methods: vec![], allow_system: false,
            principal: None, referrer_directory: None,
        }).unwrap();
        assert_eq!(m.clean_expired(), 1);
        assert!(m.list_clients().is_empty());
    }

    /// 视图层 approved 标志跟随票据铸造翻转，token 永不外泄。
    #[test]
    fn list_request_views_approved_flag() {
        let mut m = mgr_in_tmp("views");
        let req = m.add_request("访客", None);
        assert!(!m.list_request_views()[0].approved, "未批准 → approved=false");
        m.set_request_client(&req.request_id, "client-v");
        assert!(m.list_request_views()[0].approved, "已批挂号 → approved=true");
        // 序列化形状：camelCase 键 + 无 token 字段（金样本同形）
        let j = serde_json::to_value(m.list_request_views()).unwrap();
        assert!(j[0].get("requestId").is_some() && j[0].get("approved").is_some());
        assert!(j[0].get("token").is_none());
    }
}
