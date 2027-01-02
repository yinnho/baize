//! Baize Root Merchant Registry (`baize-registry root`).
//!
//! Single source of truth for merchant registration, live TLS `describeAgent` verification,
//! Ed25519 `RootAttestation` issuance, heartbeat tracking, revocation, and push/feed distribution
//! to subscribed Alexa curated directories.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use baize_acp::{
    describe_agent, generate_ed25519_keypair, root_key_id_for_pubkey, sign_attestation, AgentUrl,
    RootAttestation,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectorySubscriber {
    pub directory_id: String,
    pub name: String,
    pub ingest_url: String,
    #[serde(default)]
    pub heartbeat_url: Option<String>,
    /// Public search base URL (e.g. `https://foodie.example.com`) advertised by Root DNS.
    #[serde(default)]
    pub public_url: String,
    /// Directory's own Ed25519 public key (64 hex chars) used to sign served listings & P2P friend-links
    /// so Fraud Proofs can be cryptographically verified without trusting reporters.
    #[serde(default)]
    pub directory_pubkey: String,
    #[serde(default)]
    pub city: String,
    #[serde(default)]
    pub categories: Vec<String>,
    /// Dynamic DNS behavioral trust seed (`0.0..=5.0`, starts at `1.0`).
    #[serde(default = "default_rep_score")]
    pub reputation_score: f64,
    /// Trust-Seeded Friend-Link PageRank weight computed across all subscribed directories.
    #[serde(default = "default_rep_score")]
    pub pagerank_weight: f64,
    /// Friend-link endorsements (`directoryId`s this directory vouches for, like search-engine friend links).
    #[serde(default)]
    pub endorsed_directories: Vec<String>,
    #[serde(default)]
    pub untrusted_incidents: u64,
    #[serde(default)]
    pub good_feedback: u64,
    #[serde(default)]
    pub bad_feedback: u64,
    /// Estimated verified active consumer devices retaining this directory (grows quota cap).
    #[serde(default)]
    pub active_users: u64,
    /// Dynamic scarcity listing cap computed from `active_users` & `pagerank_weight` (starts at 50).
    #[serde(default = "default_quota")]
    pub recommended_quota: u64,
    /// Hard gatekeeper flag: if true, Root DNS blocks clients from visiting this directory and
    /// redirects them to similar healthy alternatives.
    #[serde(default)]
    pub blocked: bool,
    #[serde(default)]
    pub block_reason: String,
    pub subscribed_at: i64,
}

fn default_rep_score() -> f64 {
    1.0
}

fn default_quota() -> u64 {
    50
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RootMerchantRecord {
    pub attestation: RootAttestation,
    pub token_hash: String,
    pub last_heartbeat: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RootStateFile {
    seq: u64,
    merchants: HashMap<String, RootMerchantRecord>,
    subscribers: HashMap<String, DirectorySubscriber>,
    /// Per-directory sha256(directoryToken) auth map (never serialized in public DirectorySubscriber).
    #[serde(default)]
    subscriber_tokens: HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterMerchantRequest {
    #[serde(default)]
    pub merchant_id: Option<String>,
    #[serde(default)]
    pub merchant_token: Option<String>,
    pub agent_uri: String,
    #[serde(default)]
    pub merchant_pubkey: Option<String>,
    pub title: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub city: String,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lng: Option<f64>,
    #[serde(default)]
    pub delivery_radius_km: Option<f64>,
    #[serde(default)]
    pub app_manifest_url: Option<String>,
    /// Validity duration in seconds (default 90 days, clamped 1h..365d).
    #[serde(default)]
    pub ttl_secs: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterMerchantOutcome {
    pub attestation: RootAttestation,
    /// Returned only on initial registration so the merchant can send heartbeats/updates/revoke.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merchant_token: Option<String>,
    pub push_targets: Vec<DirectorySubscriber>,
}

pub struct RootService {
    data_dir: PathBuf,
    root_priv_hex: String,
    root_pub_hex: String,
    root_key_id: String,
    skip_live_probe: bool,
    /// Additional trusted federated root Ed25519 pubkeys (multi-root federation & key rollover).
    federated_root_pubkeys: Vec<String>,
    state: std::sync::Mutex<RootStateFile>,
    /// Per-(source_key, directory_id) sliding window timestamps for anti-flood feedback rate limiting.
    feedback_rate: std::sync::Mutex<HashMap<String, Vec<i64>>>,
}

fn sha256_hex(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}

fn ct_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn is_forbidden_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let [a, b, _, _] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_unspecified()
                || v4.is_multicast()
                || (a == 100 && (64..=127).contains(&b))
                || a == 0
        }
        std::net::IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_forbidden_ip(std::net::IpAddr::V4(v4));
            }
            let seg0 = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg0 & 0xfe00) == 0xfc00
                || (seg0 & 0xffc0) == 0xfe80
        }
    }
}

pub(crate) fn validate_subscriber_webhook_url(raw: &str, allow_local: bool) -> Result<()> {
    let trimmed = raw.trim();
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|e| anyhow!("subscriber URL 非法 ({trimmed}): {e}"))?;
    let scheme = parsed.scheme();
    if scheme != "https" && !(allow_local && scheme == "http") {
        bail!("安全拦截：subscriber URL 必须使用 https://（收到 {scheme}://）");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("安全拦截：subscriber URL 不允许携带内嵌凭据");
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| anyhow!("subscriber URL 缺少主机名"))?;
    if !allow_local {
        let lower = host.to_ascii_lowercase();
        if lower == "localhost"
            || lower.ends_with(".localhost")
            || lower.ends_with(".local")
            || lower.ends_with(".internal")
        {
            bail!("安全拦截：禁止注册内网/回环 subscriber URL ({host})");
        }
        if let Ok(ip) = host.trim_matches(['[', ']']).parse::<std::net::IpAddr>() {
            if is_forbidden_ip(ip) {
                bail!("安全拦截：禁止注册私网/回环 IP 作为 subscriber URL ({host})");
            }
        }
    }
    Ok(())
}

fn random_hex(bytes: usize) -> String {
    use rand::RngCore;
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    hex::encode(buf)
}

fn save_json_atomic<T: Serialize>(path: &Path, v: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_vec_pretty(v)?;
    fs::write(&tmp, body)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

impl RootService {
    pub fn open(data_dir: &Path, skip_live_probe: bool) -> Result<Self> {
        fs::create_dir_all(data_dir)?;
        let priv_path = data_dir.join("root.key");
        let pub_path = data_dir.join("root.pub");

        let (root_priv_hex, root_pub_hex) = if priv_path.exists() && pub_path.exists() {
            (
                fs::read_to_string(&priv_path)?.trim().to_string(),
                fs::read_to_string(&pub_path)?.trim().to_string(),
            )
        } else {
            let (sk, pk) = generate_ed25519_keypair();
            #[cfg(unix)]
            {
                use std::io::Write;
                use std::os::unix::fs::OpenOptionsExt;
                let mut f = fs::OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .mode(0o600)
                    .open(&priv_path)?;
                f.write_all(sk.as_bytes())?;
            }
            #[cfg(not(unix))]
            fs::write(&priv_path, &sk)?;
            fs::write(&pub_path, &pk)?;
            (sk, pk)
        };

        let root_key_id = root_key_id_for_pubkey(&root_pub_hex)?;
        let state_path = data_dir.join("root_state.json");
        let state: RootStateFile = if state_path.exists() {
            serde_json::from_str(&fs::read_to_string(&state_path)?).unwrap_or_default()
        } else {
            RootStateFile::default()
        };

        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            root_priv_hex,
            root_pub_hex,
            root_key_id,
            skip_live_probe,
            federated_root_pubkeys: Vec::new(),
            state: std::sync::Mutex::new(state),
            feedback_rate: std::sync::Mutex::new(HashMap::new()),
        })
    }

    pub fn with_federated_roots(mut self, extra_pubkeys: Vec<String>) -> Self {
        self.federated_root_pubkeys = extra_pubkeys
            .into_iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .collect();
        self
    }

    pub fn all_trusted_root_pubkeys(&self) -> Vec<String> {
        let mut all = vec![self.root_pub_hex.clone()];
        for pk in &self.federated_root_pubkeys {
            if !all.iter().any(|x| x.eq_ignore_ascii_case(pk)) {
                all.push(pk.clone());
            }
        }
        all
    }

    /// Mirror a signed attestation from a trusted federated peer Root Registry.
    pub fn ingest_federated_attestation(&self, att: RootAttestation) -> Result<bool> {
        let now = Utc::now().timestamp();
        let trusted = self.all_trusted_root_pubkeys();
        baize_acp::verify_attestation_any_root(&trusted, &att, now)?;
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let dominated = st
            .merchants
            .get(&att.merchant_id)
            .map(|existing| existing.attestation.seq >= att.seq)
            .unwrap_or(false);
        if dominated {
            return Ok(false);
        }
        st.seq += 1;
        let mid = att.merchant_id.clone();
        st.merchants.insert(
            mid,
            RootMerchantRecord {
                attestation: att,
                token_hash: String::new(),
                last_heartbeat: now,
            },
        );
        save_json_atomic(&self.data_dir.join("root_state.json"), &*st)?;
        Ok(true)
    }

    pub fn root_pubkey(&self) -> &str {
        &self.root_pub_hex
    }

    pub fn root_key_id(&self) -> &str {
        &self.root_key_id
    }

    /// Register or update a merchant, optionally verifying live TLS `describeAgent` first.
    pub async fn register(&self, req: RegisterMerchantRequest) -> Result<RegisterMerchantOutcome> {
        // Strict unified `agent://` mandatory-TLS check
        let parsed = AgentUrl::parse(&req.agent_uri)?;
        let canonical_uri = parsed.canonical_base();
        let title = req.title.trim();
        if title.is_empty() {
            bail!("商号名称 title 不能为空");
        }

        // Anti-spoofing live probe over TLS `agent://`
        if !self.skip_live_probe {
            let card = describe_agent(&parsed, Duration::from_secs(10))
                .await
                .map_err(|e| {
                    anyhow!(
                        "活体 TLS 核验失败（无法访问 {} describeAgent）: {e}",
                        canonical_uri
                    )
                })?;
            if !card.kind.eq_ignore_ascii_case("merchant") {
                bail!(
                    "活体核验失败：目标 {} 声明的 kind='{}'，不是商号（merchant）",
                    canonical_uri,
                    card.kind
                );
            }
        }

        let now = Utc::now().timestamp();
        let ttl = req.ttl_secs.unwrap_or(90 * 86_400).clamp(3600, 365 * 86_400);
        let merchant_pubkey = match req.merchant_pubkey.as_deref().map(str::trim) {
            Some(pk) if pk.len() == 64 && pk.bytes().all(|b| b.is_ascii_hexdigit()) => {
                pk.to_ascii_lowercase()
            }
            Some(_) => bail!("merchantPubkey 必须是 64 位十六进制 Ed25519 公钥"),
            None => generate_ed25519_keypair().1,
        };

        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let (merchant_id, issued_token, token_hash) = if let Some(ref mid) = req.merchant_id {
            let mid = mid.trim().to_string();
            if let Some(existing) = st.merchants.get(&mid) {
                let provided = req
                    .merchant_token
                    .as_deref()
                    .ok_or_else(|| anyhow!("更新已有商号 {mid} 必须提供 merchantToken"))?;
                if !ct_eq(&sha256_hex(provided), &existing.token_hash) {
                    bail!("merchantToken 校验失败，拒绝修改商号 {mid}");
                }
                (mid, None, existing.token_hash.clone())
            } else {
                let tok = format!("mr_{}", random_hex(24));
                let th = sha256_hex(&tok);
                (mid, Some(tok), th)
            }
        } else {
            let mid = format!("m_{}", random_hex(6));
            let tok = format!("mr_{}", random_hex(24));
            let th = sha256_hex(&tok);
            (mid, Some(tok), th)
        };

        st.seq += 1;
        let seq = st.seq;
        let mut att = RootAttestation {
            version: 1,
            merchant_id: merchant_id.clone(),
            agent_uri: canonical_uri,
            merchant_pubkey,
            title: title.chars().take(64).collect(),
            tagline: req.tagline.trim().chars().take(160).collect(),
            category: req.category.trim().to_ascii_lowercase(),
            city: req.city.trim().chars().take(40).collect(),
            lat: req.lat,
            lng: req.lng,
            delivery_radius_km: req.delivery_radius_km,
            app_manifest_url: req.app_manifest_url.filter(|s| !s.trim().is_empty()),
            issued_at: now,
            expires_at: now + ttl,
            seq,
            revoked: false,
            root_key_id: self.root_key_id.clone(),
            root_sig: String::new(),
        };
        sign_attestation(&self.root_priv_hex, &mut att)?;

        st.merchants.insert(
            merchant_id,
            RootMerchantRecord {
                attestation: att.clone(),
                token_hash,
                last_heartbeat: now,
            },
        );
        // Quality-gated push: prioritize healthy, non-blocked directories sorted by PageRank!
        let mut push_targets: Vec<DirectorySubscriber> = st
            .subscribers
            .values()
            .filter(|d| !d.blocked && d.untrusted_incidents == 0 && d.pagerank_weight >= 0.35)
            .cloned()
            .collect();
        push_targets.sort_by(|a, b| {
            b.pagerank_weight
                .partial_cmp(&a.pagerank_weight)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        save_json_atomic(&self.data_dir.join("root_state.json"), &*st)?;

        Ok(RegisterMerchantOutcome {
            attestation: att,
            merchant_token: issued_token,
            push_targets,
        })
    }

    pub fn heartbeat(
        &self,
        merchant_id: &str,
        merchant_token: &str,
    ) -> Result<(i64, Vec<DirectorySubscriber>)> {
        let now = Utc::now().timestamp();
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let rec = st
            .merchants
            .get_mut(merchant_id.trim())
            .ok_or_else(|| anyhow!("商号不存在: {merchant_id}"))?;
        if !ct_eq(&sha256_hex(merchant_token.trim()), &rec.token_hash) {
            bail!("merchantToken 校验失败");
        }
        if rec.attestation.revoked {
            bail!("商号已被吊销");
        }
        rec.last_heartbeat = now;
        let targets: Vec<DirectorySubscriber> = st.subscribers.values().cloned().collect();
        save_json_atomic(&self.data_dir.join("root_state.json"), &*st)?;
        Ok((now, targets))
    }

    pub fn revoke(
        &self,
        merchant_id: &str,
        merchant_token: &str,
    ) -> Result<(RootAttestation, Vec<DirectorySubscriber>)> {
        let now = Utc::now().timestamp();
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut att = {
            let rec = st
                .merchants
                .get(merchant_id.trim())
                .ok_or_else(|| anyhow!("商号不存在: {merchant_id}"))?;
            if !ct_eq(&sha256_hex(merchant_token.trim()), &rec.token_hash) {
                bail!("merchantToken 校验失败");
            }
            rec.attestation.clone()
        };
        st.seq += 1;
        att.seq = st.seq;
        att.revoked = true;
        att.issued_at = now;
        sign_attestation(&self.root_priv_hex, &mut att)?;
        if let Some(rec) = st.merchants.get_mut(merchant_id.trim()) {
            rec.attestation = att.clone();
        }
        let targets: Vec<DirectorySubscriber> = st.subscribers.values().cloned().collect();
        save_json_atomic(&self.data_dir.join("root_state.json"), &*st)?;
        Ok((att, targets))
    }

    /// Subscribe or update a directory.
    /// - First registration issues a high-entropy `directoryToken` (`dr_...`) stored as sha256 hash.
    /// - Updating an existing `directoryId` REQUIRES matching `provided_token` so attackers cannot
    ///   hijack a rival directory's `publicUrl` or `ingestUrl` (fixes P0-1!).
    pub fn subscribe_directory(
        &self,
        mut sub: DirectorySubscriber,
        provided_token: Option<&str>,
    ) -> Result<(DirectorySubscriber, Option<String>)> {
        if sub.directory_id.trim().is_empty() || sub.ingest_url.trim().is_empty() {
            bail!("directoryId 和 ingestUrl 不能为空");
        }
        validate_subscriber_webhook_url(&sub.ingest_url, self.skip_live_probe)?;
        if let Some(ref hb) = sub.heartbeat_url {
            if !hb.trim().is_empty() {
                validate_subscriber_webhook_url(hb, self.skip_live_probe)?;
            }
        }
        if sub.public_url.trim().is_empty() {
            sub.public_url = sub
                .ingest_url
                .trim_end_matches("/api/v1/directory/ingest")
                .trim_end_matches('/')
                .to_string();
        }
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut issued_token = None;
        if let Some(prev) = st.subscribers.get(&sub.directory_id) {
            if let Some(expected_hash) = st.subscriber_tokens.get(&sub.directory_id) {
                let tok = provided_token
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        anyhow!(
                            "安全拦截：更新已有黄页 '{}' 必须提供 X-Directory-Token（防止劫持）",
                            sub.directory_id
                        )
                    })?;
                if !ct_eq(&sha256_hex(tok), expected_hash) {
                    bail!("安全拦截：X-Directory-Token 校验失败，拒绝修改黄页 '{}'", sub.directory_id);
                }
            }
            sub.reputation_score = prev.reputation_score;
            sub.pagerank_weight = prev.pagerank_weight;
            sub.untrusted_incidents = prev.untrusted_incidents;
            sub.good_feedback = prev.good_feedback;
            sub.bad_feedback = prev.bad_feedback;
            sub.active_users = prev.active_users;
            sub.recommended_quota = prev.recommended_quota;
            sub.blocked = prev.blocked;
            sub.block_reason = prev.block_reason.clone();
            if sub.directory_pubkey.trim().is_empty() {
                sub.directory_pubkey = prev.directory_pubkey.clone();
            }
            if sub.endorsed_directories.is_empty() {
                sub.endorsed_directories = prev.endorsed_directories.clone();
            }
        } else {
            let tok = format!("dr_{}", random_hex(24));
            st.subscriber_tokens
                .insert(sub.directory_id.clone(), sha256_hex(&tok));
            issued_token = Some(tok);
        }
        st.subscribers.insert(sub.directory_id.clone(), sub.clone());
        recompute_subscribers_pagerank(&mut st);
        let saved = st.subscribers.get(&sub.directory_id).cloned().unwrap_or(sub);
        save_json_atomic(&self.data_dir.join("root_state.json"), &*st)?;
        Ok((saved, issued_token))
    }

    /// Gatekeeper check (`GET /api/v1/root/directories/check?id=...`):
    /// Agents present the target `directoryId` before accessing it. If the directory is blocked,
    /// untrusted, or degraded, Root DNS hard-blocks access and returns top similar healthy alternatives.
    pub fn check_directory(
        &self,
        directory_id: &str,
        city: Option<&str>,
        category: Option<&str>,
    ) -> baize_acp::DirectoryGateDecision {
        let did = directory_id.trim();
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let target = st.subscribers.get(did);
        let effective_city = city
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| target.map(|t| t.city.as_str()).filter(|s| !s.is_empty()));
        let effective_cat = category
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| target.and_then(|t| t.categories.first().map(String::as_str)));

        let (allowed, reason, quota) = match target {
            None => (
                false,
                format!("黄页 '{did}' 未在根注册局登记或已下线"),
                0,
            ),
            Some(d) if d.blocked => (
                false,
                if d.block_reason.is_empty() {
                    format!("黄页 '{}' 已被根注册局拦截停用", d.name)
                } else {
                    d.block_reason.clone()
                },
                0,
            ),
            Some(d) if d.untrusted_incidents > 0 => (
                false,
                format!("黄页 '{}' 曾夹带未验签假商号，已被拦截", d.name),
                0,
            ),
            Some(d) if d.reputation_score < 0.40 || d.pagerank_weight < 0.25 => (
                false,
                format!(
                    "黄页 '{}' 近期口碑/可用性跌破红线（score={:.2}, pr={:.2}），已自动切换推荐",
                    d.name, d.reputation_score, d.pagerank_weight
                ),
                0,
            ),
            Some(d) => (true, "ok".to_string(), d.recommended_quota),
        };

        if allowed {
            return baize_acp::DirectoryGateDecision {
                allowed: true,
                blocked: false,
                directory_id: did.to_string(),
                reason,
                recommended_quota: quota,
                alternatives: Vec::new(),
            };
        }

        // Build similar healthy alternatives (prefer same city & overlapping category)
        let city_low = effective_city.map(|s| s.to_ascii_lowercase());
        let cat_low = effective_cat.map(|s| s.to_ascii_lowercase());
        let mut alts: Vec<&DirectorySubscriber> = st
            .subscribers
            .values()
            .filter(|d| {
                d.directory_id != did
                    && !d.blocked
                    && d.untrusted_incidents == 0
                    && d.reputation_score >= 0.40
                    && !d.public_url.trim().is_empty()
            })
            .collect();
        alts.sort_by(|a, b| {
            let match_score = |d: &&DirectorySubscriber| -> i32 {
                let mut m = 0;
                if let Some(ref c) = city_low
                    && !d.city.is_empty()
                    && d.city.to_ascii_lowercase().contains(c)
                {
                    m += 2;
                }
                if let Some(ref cat) = cat_low
                    && d.categories.iter().any(|x| x.to_ascii_lowercase().starts_with(cat))
                {
                    m += 2;
                }
                m
            };
            match_score(b)
                .cmp(&match_score(a))
                .then_with(|| {
                    b.pagerank_weight
                        .partial_cmp(&a.pagerank_weight)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });

        let alternatives = alts
            .into_iter()
            .take(3)
            .map(|d| baize_acp::DirectorySource {
                id: d.directory_id.clone(),
                name: d.name.clone(),
                url: d.public_url.clone(),
                weight: d.pagerank_weight.clamp(0.1, 5.0),
                enabled: true,
                recommended_quota: Some(d.recommended_quota),
                approved_count: None,
            })
            .collect();

        baize_acp::DirectoryGateDecision {
            allowed: false,
            blocked: true,
            directory_id: did.to_string(),
            reason,
            recommended_quota: 0,
            alternatives,
        }
    }

    /// Update a directory's friend-link endorsements (`endorsed_directories`) and recompute
    /// Trust-Seeded PageRank across all directories in Root DNS.
    /// Authenticated via EITHER `X-Directory-Token` OR Ed25519 `SignedDirectoryEndorsement` (fixes P0-1!).
    pub fn set_directory_endorsements(
        &self,
        directory_id: &str,
        endorsed: Vec<String>,
        provided_token: Option<&str>,
        signed_doc: Option<&baize_acp::SignedDirectoryEndorsement>,
    ) -> Result<DirectorySubscriber> {
        let did = directory_id.trim();
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let registered_pk = st
            .subscribers
            .get(did)
            .map(|s| s.directory_pubkey.clone())
            .ok_or_else(|| anyhow!("黄页中心不存在: {did}"))?;

        let mut authed = false;
        if let Some(doc) = signed_doc {
            if doc.directory_id.trim() != did {
                bail!("签名友链 directoryId 与目标不一致");
            }
            if !registered_pk.is_empty()
                && !registered_pk.eq_ignore_ascii_case(doc.directory_pubkey.trim())
            {
                bail!("签名友链公钥与已登记黄页公钥不匹配");
            }
            baize_acp::verify_directory_endorsement(doc)?;
            authed = true;
        }
        if !authed
            && let Some(expected_hash) = st.subscriber_tokens.get(did)
            && let Some(tok) = provided_token.map(str::trim).filter(|s| !s.is_empty())
            && ct_eq(&sha256_hex(tok), expected_hash)
        {
            authed = true;
        }
        if !authed {
            bail!(
                "安全拦截：修改黄页 '{}' 友链必须提供有效 X-Directory-Token 或黄页私钥签名 (signedEndorsement)",
                did
            );
        }

        let clean: Vec<String> = endorsed
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != did)
            .take(20)
            .collect();
        if let Some(sub) = st.subscribers.get_mut(did) {
            sub.endorsed_directories = clean;
            if sub.directory_pubkey.is_empty()
                && let Some(doc) = signed_doc
            {
                sub.directory_pubkey = doc.directory_pubkey.clone();
            }
        }
        recompute_subscribers_pagerank(&mut st);
        let saved = st
            .subscribers
            .get(did)
            .cloned()
            .ok_or_else(|| anyhow!("黄页中心不存在: {did}"))?;
        save_json_atomic(&self.data_dir.join("root_state.json"), &*st)?;
        Ok(saved)
    }

    /// DNS-style discovery endpoint: return high-reputation Alexa curated directories so Baize
    /// phones can cache them locally and come back to Root DNS whenever cached ones misbehave.
    pub fn list_recommended_directories(
        &self,
        city: Option<&str>,
        category: Option<&str>,
        limit: usize,
    ) -> Vec<DirectorySubscriber> {
        let city_low = city.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());
        let cat_low = category.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut dirs: Vec<DirectorySubscriber> = st
            .subscribers
            .values()
            .filter(|d| !d.blocked && d.untrusted_incidents == 0 && d.reputation_score >= 0.40 && !d.public_url.trim().is_empty())
            .filter(|d| {
                if let Some(ref c) = city_low
                    && !d.city.trim().is_empty()
                    && !d.city.to_ascii_lowercase().contains(c)
                {
                    return false;
                }
                if let Some(ref cat) = cat_low
                    && !d.categories.is_empty()
                    && !d
                        .categories
                        .iter()
                        .any(|x| x.to_ascii_lowercase().starts_with(cat))
                {
                    return false;
                }
                true
            })
            .cloned()
            .collect();
        dirs.sort_by(|a, b| {
            b.pagerank_weight
                .partial_cmp(&a.pagerank_weight)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    b.reputation_score
                        .partial_cmp(&a.reputation_score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| a.directory_id.cmp(&b.directory_id))
        });
        dirs.truncate(limit.clamp(1, 30));
        dirs
    }

    /// Rate-limited anonymous behavioral retention feedback from Baize clients.
    /// - `repeat_order` / `good` / `silent_drop` / `bad` are strictly rate-limited per `(source, dir)`
    ///   (max 6 events per hour) to stop quota-pumping & DoS loops (fixes P0-1!).
    /// - Unverified `"untrusted"` claims are REJECTED here: banning a directory for serving forged
    ///   listings requires a mathematically verified `DirectoryFraudProof` via `submit_fraud_proof()`.
    pub fn record_directory_feedback(
        &self,
        directory_id: &str,
        outcome: &str,
        source_key: &str,
    ) -> Result<(f64, f64)> {
        let did = directory_id.trim();
        let out_low = outcome.trim().to_ascii_lowercase();
        if out_low == "untrusted" {
            bail!(
                "安全拦截：禁止裸报 untrusted（防竞争对手一发秒杀）；请提交黄页签名作弊证据至 POST /api/v1/root/directories/fraud-proof"
            );
        }

        // Per-source sliding window rate limit: max 6 feedbacks per (source, dir) per 3600s
        let now = Utc::now().timestamp();
        {
            let mut rl = self.feedback_rate.lock().unwrap_or_else(|e| e.into_inner());
            let key = format!("{}:{did}", source_key.trim());
            let bucket = rl.entry(key).or_default();
            bucket.retain(|&ts| ts >= now - 3600);
            if bucket.len() >= 6 {
                bail!("频控拦截：同一来源每小时对同一黄页最多上报 6 次反馈（防刷配额/刷差评）");
            }
            bucket.push(now);
        }

        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        {
            let sub = st
                .subscribers
                .get_mut(did)
                .ok_or_else(|| anyhow!("黄页中心不存在: {did}"))?;
            match out_low.as_str() {
                "repeat_order" => {
                    sub.good_feedback += 1;
                    sub.active_users = sub.active_users.saturating_add(1);
                    sub.reputation_score = (sub.reputation_score + 0.12).min(5.0);
                }
                "good" => {
                    sub.good_feedback += 1;
                    sub.active_users = sub.active_users.saturating_add(1);
                    sub.reputation_score = (sub.reputation_score + 0.05).min(5.0);
                }
                "silent_drop" => {
                    sub.bad_feedback += 1;
                    sub.reputation_score = (sub.reputation_score - 0.05).max(0.0);
                }
                "bad" => {
                    sub.bad_feedback += 1;
                    sub.reputation_score = (sub.reputation_score - 0.15).max(0.0);
                    if sub.reputation_score < 0.35 {
                        sub.blocked = true;
                        sub.block_reason = "连续可用性/口碑评分跌破红线，自动停用".to_string();
                    }
                }
                other => bail!("invalid outcome '{other}': expected repeat_order | good | silent_drop | bad"),
            }
        }
        recompute_subscribers_pagerank(&mut st);
        let sub = st
            .subscribers
            .get(did)
            .ok_or_else(|| anyhow!("黄页中心不存在: {did}"))?;
        let out = (sub.reputation_score, sub.pagerank_weight);
        save_json_atomic(&self.data_dir.join("root_state.json"), &*st)?;
        Ok(out)
    }

    /// Cryptographically verify a self-proving `DirectoryFraudProof` before blocking a directory.
    /// Zero trust in the reporter: anyone can verify the directory's Ed25519 signature over the
    /// forged listing in <1ms, making false rival-framing mathematically impossible!
    pub fn submit_fraud_proof(&self, proof: &baize_acp::DirectoryFraudProof) -> Result<(f64, f64)> {
        let did = proof.directory_id.trim();
        let now = Utc::now().timestamp();
        let trusted_roots = self.all_trusted_root_pubkeys();

        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let registered_pk = st
            .subscribers
            .get(did)
            .map(|s| s.directory_pubkey.clone())
            .ok_or_else(|| anyhow!("黄页中心不存在: {did}"))?;
        if registered_pk.trim().is_empty() {
            bail!(
                "黄页 '{did}' 未登记 directoryPubkey，无法校验签名作弊证据（请升级支持签名榜单）"
            );
        }

        baize_acp::verify_directory_fraud_proof(
            proof,
            Some(&registered_pk),
            &trusted_roots,
            now,
        )?;

        if let Some(sub) = st.subscribers.get_mut(did) {
            sub.bad_feedback += 1;
            sub.untrusted_incidents += 1;
            sub.reputation_score = (sub.reputation_score - 0.50).max(0.0);
            sub.blocked = true;
            sub.block_reason = format!(
                "密码学作弊证据核实（夹带未验签商号 {}），已全网拦截",
                proof.listing.attestation.merchant_id
            );
        }
        recompute_subscribers_pagerank(&mut st);
        let sub = st
            .subscribers
            .get(did)
            .ok_or_else(|| anyhow!("黄页中心不存在: {did}"))?;
        let out = (sub.reputation_score, sub.pagerank_weight);
        save_json_atomic(&self.data_dir.join("root_state.json"), &*st)?;
        Ok(out)
    }
}

fn recompute_subscribers_pagerank(st: &mut RootStateFile) {
    let nodes: Vec<baize_acp::DirectoryGraphNode> = st
        .subscribers
        .values()
        .map(|s| baize_acp::DirectoryGraphNode {
            directory_id: s.directory_id.clone(),
            behavior_score: s.reputation_score,
            untrusted_incidents: s.untrusted_incidents,
            endorsed_directories: s.endorsed_directories.clone(),
        })
        .collect();
    let pr = baize_acp::compute_directory_pagerank(&nodes);
    for (id, sub) in st.subscribers.iter_mut() {
        if let Some(&w) = pr.get(id) {
            sub.pagerank_weight = w;
            sub.recommended_quota = baize_acp::compute_recommended_quota(sub.active_users, w);
        }
    }
}

impl RootService {

    pub fn feed_since(&self, since_seq: u64) -> (u64, Vec<RootAttestation>) {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut items: Vec<RootAttestation> = st
            .merchants
            .values()
            .filter(|r| r.attestation.seq > since_seq)
            .map(|r| r.attestation.clone())
            .collect();
        items.sort_by_key(|a| a.seq);
        (st.seq, items)
    }
}

/// Asynchronously push a signed `RootAttestation` to all subscribed Alexa directories.
pub async fn push_attestation_to_subscribers(
    att: RootAttestation,
    subscribers: Vec<DirectorySubscriber>,
) {
    if subscribers.is_empty() {
        return;
    }
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(c) => c,
        Err(_) => return,
    };
    let allow_local = std::env::var("BAIZE_ALLOW_LOCAL_SUBSCRIBER").ok().as_deref() == Some("1");
    let payload = serde_json::json!({ "attestation": att });
    for sub in subscribers {
        if let Err(e) = validate_subscriber_webhook_url(&sub.ingest_url, allow_local) {
            tracing::warn!(
                "Skipping unsafe subscriber ingestUrl for '{}': {e}",
                sub.directory_id
            );
            continue;
        }
        let c = client.clone();
        let body = payload.clone();
        let mid = att.merchant_id.clone();
        tokio::spawn(async move {
            match c.post(&sub.ingest_url).json(&body).send().await {
                Ok(resp) if resp.status().is_success() => {
                    tracing::info!(
                        "Pushed root attestation {} -> directory '{}' ({})",
                        mid,
                        sub.directory_id,
                        sub.ingest_url
                    );
                }
                Ok(resp) => {
                    tracing::warn!(
                        "Directory '{}' rejected push ({}): HTTP {}",
                        sub.directory_id,
                        sub.ingest_url,
                        resp.status()
                    );
                }
                Err(e) => {
                    tracing::warn!(
                        "Push to directory '{}' ({}) failed: {e}",
                        sub.directory_id,
                        sub.ingest_url
                    );
                }
            }
        });
    }
}

/// Asynchronously forward merchant heartbeat to subscribed directories.
pub async fn push_heartbeat_to_subscribers(
    merchant_id: String,
    ts: i64,
    subscribers: Vec<DirectorySubscriber>,
) {
    if subscribers.is_empty() {
        return;
    }
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(c) => c,
        Err(_) => return,
    };
    let allow_local = std::env::var("BAIZE_ALLOW_LOCAL_SUBSCRIBER").ok().as_deref() == Some("1");
    let payload = serde_json::json!({ "merchantId": merchant_id, "ts": ts });
    for sub in subscribers {
        let Some(hb_url) = sub.heartbeat_url else {
            continue;
        };
        if validate_subscriber_webhook_url(&hb_url, allow_local).is_err() {
            continue;
        }
        let c = client.clone();
        let body = payload.clone();
        tokio::spawn(async move {
            let _ = c.post(&hb_url).json(&body).send().await;
        });
    }
}

#[cfg(test)]
mod security_tests {
    use super::*;

    #[test]
    fn subscriber_webhook_url_allows_public_https_and_blocks_ssrf() {
        assert!(validate_subscriber_webhook_url("https://dir.example.com/api/v1/directory/ingest", false).is_ok());
        assert!(validate_subscriber_webhook_url("http://dir.example.com/ingest", false).is_err());
        assert!(validate_subscriber_webhook_url("https://127.0.0.1/ingest", false).is_err());
        assert!(validate_subscriber_webhook_url("https://169.254.169.254/latest/meta-data", false).is_err());
        assert!(validate_subscriber_webhook_url("https://10.0.0.1/ingest", false).is_err());
        assert!(validate_subscriber_webhook_url("https://localhost/ingest", false).is_err());
        assert!(validate_subscriber_webhook_url("https://user:pass@dir.example.com/ingest", false).is_err());
        assert!(ct_eq("abcdef", "abcdef"));
        assert!(!ct_eq("abcdef", "abcdee"));
        assert!(!ct_eq("abc", "abcd"));
    }
}
