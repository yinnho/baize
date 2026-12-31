//! Multi-Alexa Curated Directory (`baize-registry directory`).
//!
//! Acts like an early-Internet Alexa / DMOZ editorial directory:
//! - Accepts ONLY `RootAttestation` objects validly signed by the pinned Root Registry pubkey
//!   (pushed via `POST /api/v1/directory/ingest` or pulled via `/api/v1/root/feed`).
//! - Curators review, categorize, tag, score, badge, approve, or hide merchants, but CANNOT
//!   inject unregistered merchants or alter `agent_uri` (the API has no URI override and the
//!   verbatim Root-signed `RootAttestation` is returned to clients for independent verification).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use baize_acp::{
    canonical_attestation_bytes, haversine_km, root_key_id_for_pubkey, CuratedListing,
    RootAttestation,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurateRequest {
    pub merchant_id: String,
    /// `"approved"` | `"rejected"` | `"hidden"` | `"pending"`
    pub status: String,
    #[serde(default)]
    pub curated_category: Option<String>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub curator_score: Option<f64>,
    #[serde(default)]
    pub curator_note: Option<String>,
    #[serde(default)]
    pub verified_badge: Option<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct DirectorySearchParams {
    pub q: Option<String>,
    pub category: Option<String>,
    pub city: Option<String>,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
    pub max_km: Option<f64>,
    pub only_online: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeReport {
    pub merchant_id: String,
    pub status: String, // "passed" | "failed"
    pub latency_ms: u64,
    #[serde(default)]
    pub summary: String,
    pub checked_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct DirectoryStateFile {
    last_synced_seq: u64,
    listings: HashMap<String, CuratedListing>,
    revoked_ids: HashMap<String, u64>,
    #[serde(default)]
    probe_reports: HashMap<String, ProbeReport>,
}

pub struct DirectoryService {
    data_dir: PathBuf,
    directory_id: String,
    directory_name: String,
    /// Primary + federated trusted Root Registry Ed25519 pubkeys.
    root_pubkey: String,
    trusted_root_pubkeys: Vec<String>,
    /// Directory's own Ed25519 keypair for signing served listings & P2P friend-links.
    dir_priv_hex: String,
    dir_pub_hex: String,
    curator_token: String,
    auto_approve: bool,
    max_listings: std::sync::atomic::AtomicUsize,
    online_ttl_secs: i64,
    state: std::sync::Mutex<DirectoryStateFile>,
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

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Verify a revocation attestation (where `att.revoked == true`) against the pinned root pubkey.
fn verify_revocation_sig(root_pub_hex: &str, att: &RootAttestation) -> Result<()> {
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    let expected_kid = root_key_id_for_pubkey(root_pub_hex)?;
    if !att.root_key_id.eq_ignore_ascii_case(&expected_kid) {
        bail!("root_key_id mismatch on revocation");
    }
    let pub_bytes: [u8; 32] = hex::decode(root_pub_hex.trim())?
        .try_into()
        .map_err(|_| anyhow!("invalid root pubkey"))?;
    let vk = VerifyingKey::from_bytes(&pub_bytes)?;
    let sig_bytes: [u8; 64] = hex::decode(att.root_sig.trim())?
        .try_into()
        .map_err(|_| anyhow!("invalid root sig"))?;
    let sig = Signature::from_bytes(&sig_bytes);
    let msg = canonical_attestation_bytes(att);
    vk.verify(&msg, &sig)
        .map_err(|_| anyhow!("revocation signature verification failed"))?;
    Ok(())
}

impl DirectoryService {
    pub fn open(
        data_dir: &Path,
        directory_id: String,
        directory_name: String,
        root_pubkey: String,
        curator_token: String,
        auto_approve: bool,
    ) -> Result<Self> {
        let _ = root_key_id_for_pubkey(&root_pubkey)?;
        fs::create_dir_all(data_dir)?;
        let state_path = data_dir.join("directory_state.json");
        let state: DirectoryStateFile = if state_path.exists() {
            serde_json::from_str(&fs::read_to_string(&state_path)?).unwrap_or_default()
        } else {
            DirectoryStateFile::default()
        };
        let key_path = data_dir.join("directory_key.json");
        let (dir_priv_hex, dir_pub_hex) = if key_path.exists() {
            let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&key_path)?)?;
            (
                v["privateKeyHex"].as_str().unwrap_or("").to_string(),
                v["publicKeyHex"].as_str().unwrap_or("").to_string(),
            )
        } else {
            let (sk, pk) = baize_acp::generate_ed25519_keypair();
            let tmp = key_path.with_extension("json.tmp");
            fs::write(
                &tmp,
                serde_json::to_vec_pretty(&serde_json::json!({
                    "privateKeyHex": sk,
                    "publicKeyHex": pk,
                }))?,
            )?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
            }
            fs::rename(&tmp, &key_path)?;
            (sk, pk)
        };
        let trusted_root_pubkeys = vec![root_pubkey.clone()];
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            directory_id,
            directory_name,
            root_pubkey,
            trusted_root_pubkeys,
            dir_priv_hex,
            dir_pub_hex,
            curator_token,
            auto_approve,
            max_listings: std::sync::atomic::AtomicUsize::new(50),
            online_ttl_secs: 180,
            state: std::sync::Mutex::new(state),
        })
    }

    pub fn with_extra_roots(mut self, extra: Vec<String>) -> Self {
        for pk in extra {
            let p = pk.trim().to_ascii_lowercase();
            if p.len() == 64
                && p.bytes().all(|b| b.is_ascii_hexdigit())
                && !self.trusted_root_pubkeys.iter().any(|x| x.eq_ignore_ascii_case(&p))
            {
                self.trusted_root_pubkeys.push(p);
            }
        }
        self
    }

    pub fn directory_pubkey(&self) -> &str {
        &self.dir_pub_hex
    }

    /// Sign each served listing with this directory's Ed25519 key (enables verifiable Fraud Proofs!).
    pub fn sign_served_listings(&self, listings: &[CuratedListing]) -> (i64, Vec<String>) {
        let now = Utc::now().timestamp();
        let sigs = listings
            .iter()
            .map(|l| {
                baize_acp::sign_directory_listing(&self.dir_priv_hex, &self.directory_id, now, l)
                    .map(|(_, sig)| sig)
                    .unwrap_or_default()
            })
            .collect();
        (now, sigs)
    }

    /// Build a cryptographically signed P2P friend-link endorsement document (`GET /api/v1/directory/peers`).
    pub fn build_signed_peers(
        &self,
        peers: Vec<baize_acp::DirectoryPeerRef>,
    ) -> Result<baize_acp::SignedDirectoryEndorsement> {
        let endorsed_ids: Vec<String> = peers.iter().map(|p| p.directory_id.clone()).collect();
        let mut doc = baize_acp::SignedDirectoryEndorsement {
            directory_id: self.directory_id.clone(),
            directory_pubkey: self.dir_pub_hex.clone(),
            peers,
            endorsed_ids,
            seq: 1,
            signed_at: Utc::now().timestamp(),
            sig: String::new(),
        };
        baize_acp::sign_directory_endorsement(&self.dir_priv_hex, &mut doc)?;
        Ok(doc)
    }

    pub fn set_max_listings(&self, cap: usize) {
        self.max_listings
            .store(cap.clamp(1, 5000), std::sync::atomic::Ordering::Relaxed);
    }

    pub fn max_listings(&self) -> usize {
        self.max_listings.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn info(&self) -> serde_json::Value {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let approved = st
            .listings
            .values()
            .filter(|l| l.curation_status == "approved")
            .count();
        let pending = st
            .listings
            .values()
            .filter(|l| l.curation_status == "pending")
            .count();
        let qmax = self.max_listings();
        serde_json::json!({
            "ok": true,
            "kind": "directory",
            "directoryId": self.directory_id,
            "directoryName": self.directory_name,
            "directoryPubkey": self.dir_pub_hex,
            "rootPubkey": self.root_pubkey,
            "trustedRootPubkeys": self.trusted_root_pubkeys,
            "lastSyncedSeq": st.last_synced_seq,
            "totalApproved": approved,
            "totalPending": pending,
            "quotaUsed": approved,
            "quotaMax": qmax,
        })
    }

    pub fn last_synced_seq(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .last_synced_seq
    }

    /// Ingest a `RootAttestation` pushed from (or synced from) the Root Registry.
    /// Cryptographically rejects any forged, tampered, or expired attestation!
    pub fn ingest(&self, att: RootAttestation) -> Result<String> {
        let now = Utc::now().timestamp();
        if att.revoked {
            let ok = self
                .trusted_root_pubkeys
                .iter()
                .any(|pk| verify_revocation_sig(pk, &att).is_ok());
            if !ok {
                bail!("revocation signature verification failed against all trusted roots");
            }
            let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.revoked_ids.insert(att.merchant_id.clone(), att.seq);
            st.listings.remove(&att.merchant_id);
            if att.seq > st.last_synced_seq {
                st.last_synced_seq = att.seq;
            }
            save_json_atomic(&self.data_dir.join("directory_state.json"), &*st)?;
            return Ok("revoked".to_string());
        }

        // Strict cryptographic gate: ONLY merchants attested by a trusted federated root may enter!
        baize_acp::verify_attestation_any_root(&self.trusted_root_pubkeys, &att, now)
            .map_err(|e| anyhow!("安全拦截：根注册凭证验签失败（禁止收录未在受信任根注册局注册的商号）: {e}"))?;

        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(&rev_seq) = st.revoked_ids.get(&att.merchant_id)
            && att.seq <= rev_seq
        {
            bail!("ignoring stale attestation for revoked merchant {}", att.merchant_id);
        }

        let status = if let Some(existing) = st.listings.get_mut(&att.merchant_id) {
            if att.seq >= existing.attestation.seq {
                existing.attestation = att.clone();
                existing.last_heartbeat = existing.last_heartbeat.max(now);
            }
            existing.curation_status.clone()
        } else {
            let initial_status = if self.auto_approve {
                "approved".to_string()
            } else {
                "pending".to_string()
            };
            let listing = CuratedListing {
                curated_category: att.category.clone(),
                directory_id: self.directory_id.clone(),
                directory_name: self.directory_name.clone(),
                curation_status: initial_status.clone(),
                tags: Vec::new(),
                curator_score: if self.auto_approve { 3.5 } else { 0.0 },
                curator_note: String::new(),
                verified_badge: false,
                online: true,
                last_heartbeat: now,
                curated_at: now,
                repeat_rate: None,
                verified_orders: 0,
                attestation: att.clone(),
            };
            st.listings.insert(att.merchant_id.clone(), listing);
            initial_status
        };

        if att.seq > st.last_synced_seq {
            st.last_synced_seq = att.seq;
        }
        save_json_atomic(&self.data_dir.join("directory_state.json"), &*st)?;
        Ok(status)
    }

    pub fn verify_curator(&self, provided_token: Option<&str>) -> Result<()> {
        if self.curator_token.is_empty() {
            bail!("curator token not configured on directory");
        }
        match provided_token {
            Some(t) if constant_time_eq(t.trim(), &self.curator_token) => Ok(()),
            _ => bail!("invalid X-Curator-Token"),
        }
    }

    pub fn list_pending(&self) -> Vec<CuratedListing> {
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut out: Vec<CuratedListing> = st
            .listings
            .values()
            .filter(|l| l.curation_status == "pending")
            .cloned()
            .collect();
        out.sort_by_key(|l| l.attestation.seq);
        out
    }

    /// Curator editorial review with **scarcity quota enforcement & weakest-performer eviction**:
    /// - Can ONLY approve/reject/categorize/score an ALREADY root-attested merchant.
    /// - When approving into a full directory (`approved >= quotaMax`), automatically evicts the
    ///   weakest approved merchant ONLY if the incoming merchant scores strictly higher; otherwise
    ///   rejects approval so directories keep the best stores and drop weak ones.
    pub fn curate(&self, req: CurateRequest) -> Result<CuratedListing> {
        let status = req.status.trim().to_ascii_lowercase();
        if !matches!(status.as_str(), "approved" | "rejected" | "hidden" | "pending") {
            bail!("invalid status: must be approved | rejected | hidden | pending");
        }
        let now = Utc::now().timestamp();
        let target_id = req.merchant_id.trim().to_string();
        let cap = self.max_listings();
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if !st.listings.contains_key(&target_id) {
            bail!(
                "商号 {} 未在根注册局收录，栏目审核员不可凭空新增未注册商号",
                target_id
            );
        }

        // Enforce scarcity quota when newly approving a merchant
        let already_approved = st
            .listings
            .get(&target_id)
            .map(|l| l.curation_status == "approved")
            .unwrap_or(false);
        if status == "approved" && !already_approved {
            let approved_count = st
                .listings
                .values()
                .filter(|l| l.curation_status == "approved")
                .count();
            if approved_count >= cap {
                let incoming_score = req
                    .curator_score
                    .unwrap_or_else(|| {
                        st.listings
                            .get(&target_id)
                            .map(|l| l.curator_score)
                            .unwrap_or(0.0)
                    })
                    .clamp(0.0, 5.0);
                // Find weakest currently approved store (offline first, then lowest score)
                let weakest_id = st
                    .listings
                    .iter()
                    .filter(|(id, l)| *id != &target_id && l.curation_status == "approved")
                    .min_by(|(_, a), (_, b)| {
                        let a_on = (now - a.last_heartbeat) <= self.online_ttl_secs;
                        let b_on = (now - b.last_heartbeat) <= self.online_ttl_secs;
                        a_on.cmp(&b_on)
                            .then_with(|| a.verified_badge.cmp(&b.verified_badge))
                            .then_with(|| {
                                a.curator_score
                                    .partial_cmp(&b.curator_score)
                                    .unwrap_or(std::cmp::Ordering::Equal)
                            })
                            .then_with(|| a.last_heartbeat.cmp(&b.last_heartbeat))
                    })
                    .map(|(id, l)| (id.clone(), l.curator_score));

                if let Some((wid, wscore)) = weakest_id {
                    if incoming_score > wscore {
                        if let Some(weak) = st.listings.get_mut(&wid) {
                            weak.curation_status = "evicted".to_string();
                            weak.curated_at = now;
                        }
                        tracing::info!(
                            "Directory '{}' quota full ({}/{}): evicted '{}' ({:.2}) in favor of '{}' ({:.2})",
                            self.directory_id,
                            approved_count,
                            cap,
                            wid,
                            wscore,
                            target_id,
                            incoming_score
                        );
                    } else {
                        bail!(
                            "黄页席位已满（{}/{}），新商号评分（{:.2}）未超过当前末位商号 '{}'（{:.2}），拒绝收录（请淘汰弱店或提升活跃度扩容）",
                            approved_count,
                            cap,
                            incoming_score,
                            wid,
                            wscore
                        );
                    }
                }
            }
        }

        let listing = st.listings.get_mut(&target_id).unwrap();

        listing.curation_status = status;
        if let Some(cat) = req.curated_category {
            let c = cat.trim();
            if !c.is_empty() {
                listing.curated_category = c.to_ascii_lowercase();
            }
        }
        if let Some(tags) = req.tags {
            listing.tags = tags
                .into_iter()
                .map(|t| t.trim().chars().take(24).collect::<String>())
                .filter(|t| !t.is_empty())
                .take(12)
                .collect();
        }
        if let Some(score) = req.curator_score {
            listing.curator_score = score.clamp(0.0, 5.0);
        }
        if let Some(note) = req.curator_note {
            listing.curator_note = note.trim().chars().take(200).collect();
        }
        if let Some(badge) = req.verified_badge {
            listing.verified_badge = badge;
        }
        listing.curated_at = now;
        let cloned = listing.clone();
        save_json_atomic(&self.data_dir.join("directory_state.json"), &*st)?;
        Ok(cloned)
    }

    /// Automated live mystery-shopper probe: connects over mandatory TLS `agent://` to run
    /// read-only `describeAgent`, recording latency & quality before curator admission.
    pub async fn probe_merchant(&self, merchant_id: &str) -> Result<ProbeReport> {
        let uri = {
            let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
            st.listings
                .get(merchant_id.trim())
                .map(|l| l.attestation.agent_uri.clone())
                .ok_or_else(|| anyhow!("商号未在本黄页待审/名册中: {merchant_id}"))?
        };
        let parsed = baize_acp::AgentUrl::parse(&uri)?;
        let started = std::time::Instant::now();
        let now = Utc::now().timestamp();
        let report = match baize_acp::describe_agent(&parsed, std::time::Duration::from_secs(8)).await {
            Ok(card) => {
                let ms = started.elapsed().as_millis() as u64;
                let ok = card.kind.eq_ignore_ascii_case("merchant") && !card.title.trim().is_empty();
                ProbeReport {
                    merchant_id: merchant_id.trim().to_string(),
                    status: if ok { "passed".into() } else { "failed".into() },
                    latency_ms: ms,
                    summary: format!(
                        "kind={} title='{}' auth={} ({}ms)",
                        card.kind, card.title, card.auth_mode, ms
                    ),
                    checked_at: now,
                }
            }
            Err(e) => ProbeReport {
                merchant_id: merchant_id.trim().to_string(),
                status: "failed".into(),
                latency_ms: started.elapsed().as_millis() as u64,
                summary: format!("probe error: {e}"),
                checked_at: now,
            },
        };
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.probe_reports
            .insert(report.merchant_id.clone(), report.clone());
        let _ = save_json_atomic(&self.data_dir.join("directory_state.json"), &*st);
        Ok(report)
    }

    /// Crawl a peer Alexa directory's public search endpoint, verifying every embedded
    /// `RootAttestation` locally before admitting discovered stores into our `pending` queue.
    pub async fn crawl_peer_directory(&self, peer_base_url: &str) -> Result<usize> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()?;
        let url = format!(
            "{}/api/v1/directory/search",
            peer_base_url.trim_end_matches('/')
        );
        let resp = client.get(&url).send().await?;
        if !resp.status().is_success() {
            bail!("peer directory HTTP {}", resp.status());
        }
        let v: serde_json::Value = resp.json().await?;
        let mut ingested = 0usize;
        if let Some(arr) = v.get("listings").and_then(|x| x.as_array()) {
            for item in arr {
                if let Ok(listing) = serde_json::from_value::<CuratedListing>(item.clone())
                    && self.ingest(listing.attestation).is_ok()
                {
                    ingested += 1;
                }
            }
        }
        Ok(ingested)
    }

    pub fn record_heartbeat(&self, merchant_id: &str, ts: i64) -> bool {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(l) = st.listings.get_mut(merchant_id.trim()) {
            l.last_heartbeat = l.last_heartbeat.max(ts);
            l.online = true;
            let _ = save_json_atomic(&self.data_dir.join("directory_state.json"), &*st);
            return true;
        }
        false
    }

    pub fn search(&self, params: &DirectorySearchParams) -> Vec<CuratedListing> {
        let now = Utc::now().timestamp();
        let q_low = params
            .q
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        let cat_low = params
            .category
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        let city_low = params
            .city
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut out: Vec<CuratedListing> = st
            .listings
            .values()
            .filter(|l| l.curation_status == "approved")
            .filter(|l| baize_acp::verify_attestation_any_root(&self.trusted_root_pubkeys, &l.attestation, now).is_ok())
            .filter_map(|l| {
                let mut item = l.clone();
                item.online = (now - item.last_heartbeat) <= self.online_ttl_secs;
                if params.only_online && !item.online {
                    return None;
                }
                if let Some(ref cat) = cat_low {
                    let c1 = item.curated_category.to_ascii_lowercase();
                    let c2 = item.attestation.category.to_ascii_lowercase();
                    if !c1.starts_with(cat) && !c2.starts_with(cat) {
                        return None;
                    }
                }
                if let Some(ref city) = city_low {
                    if !item.attestation.city.to_ascii_lowercase().contains(city) {
                        return None;
                    }
                }
                if let Some(ref q) = q_low {
                    let hay = format!(
                        "{} {} {} {} {} {}",
                        item.attestation.title,
                        item.attestation.tagline,
                        item.curated_category,
                        item.attestation.category,
                        item.curator_note,
                        item.tags.join(" ")
                    )
                    .to_ascii_lowercase();
                    if !hay.contains(q) {
                        return None;
                    }
                }
                if let (Some(ulat), Some(ulng), Some(mlat), Some(mlng)) =
                    (params.lat, params.lng, item.attestation.lat, item.attestation.lng)
                {
                    let d = haversine_km(ulat, ulng, mlat, mlng);
                    if let Some(limit) = params.max_km
                        && d > limit
                    {
                        return None;
                    }
                    if let Some(radius) = item.attestation.delivery_radius_km
                        && radius > 0.0
                        && d > radius
                    {
                        return None;
                    }
                }
                Some(item)
            })
            .collect();

        out.sort_by(|a, b| {
            b.online
                .cmp(&a.online)
                .then_with(|| b.verified_badge.cmp(&a.verified_badge))
                .then_with(|| {
                    b.curator_score
                        .partial_cmp(&a.curator_score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| a.attestation.merchant_id.cmp(&b.attestation.merchant_id))
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::root::{RegisterMerchantRequest, RootService};

    #[tokio::test]
    async fn root_to_directory_curate_and_block_unregistered_forgeries() {
        let tmp_root = tempfile::tempdir().unwrap();
        let tmp_dir = tempfile::tempdir().unwrap();

        let root = RootService::open(tmp_root.path(), true).unwrap();
        let dir = DirectoryService::open(
            tmp_dir.path(),
            "foodie-gz".into(),
            "广州探店黄页".into(),
            root.root_pubkey().to_string(),
            "curator-secret-123".into(),
            false,
        )
        .unwrap();

        // 1. Merchant registers at Root Registry
        let reg = root
            .register(RegisterMerchantRequest {
                merchant_id: Some("m_hmj01".into()),
                merchant_token: None,
                agent_uri: "agent://hmj01.relay.aginx.net/shop".into(),
                merchant_pubkey: None,
                title: "老王黄焖鸡".into(),
                tagline: "现炖现送 · 零平台抽成".into(),
                category: "food".into(),
                city: "广州".into(),
                lat: Some(23.1291),
                lng: Some(113.2644),
                delivery_radius_km: Some(3.0),
                app_manifest_url: None,
                ttl_secs: Some(86_400),
            })
            .await
            .unwrap();
        let mtok = reg.merchant_token.unwrap();

        // 2. Push to directory -> enters pending (NOT searchable before curator approval!)
        let st = dir.ingest(reg.attestation.clone()).unwrap();
        assert_eq!(st, "pending");
        assert!(dir.search(&DirectorySearchParams::default()).is_empty());

        // 3. NEGATIVE: Forged attestation (signed by rogue key) MUST be rejected by directory!
        let (rogue_priv, _) = baize_acp::generate_ed25519_keypair();
        let mut fake = reg.attestation.clone();
        fake.merchant_id = "m_fake".into();
        fake.agent_uri = "agent://phish.example/shop".into();
        baize_acp::sign_attestation(&rogue_priv, &mut fake).unwrap();
        assert!(dir.ingest(fake).is_err(), "directory must reject non-root signed attestation");

        // 4. NEGATIVE: Curator CANNOT invent/approve an unregistered merchant ID!
        assert!(
            dir.curate(CurateRequest {
                merchant_id: "m_unregistered".into(),
                status: "approved".into(),
                curated_category: Some("food".into()),
                tags: None,
                curator_score: Some(5.0),
                curator_note: None,
                verified_badge: Some(true),
            })
            .is_err(),
            "curator must never be able to add unregistered merchants"
        );

        // 5. POSITIVE: Curator approves root-attested m_hmj01 -> searchable with geo filter!
        dir.curate(CurateRequest {
            merchant_id: "m_hmj01".into(),
            status: "approved".into(),
            curated_category: Some("food/waimai".into()),
            tags: Some(vec!["黄焖鸡".into(), "现炒".into()]),
            curator_score: Some(4.8),
            curator_note: Some("实地探店卫生放心".into()),
            verified_badge: Some(true),
        })
        .unwrap();

        let hits = dir.search(&DirectorySearchParams {
            q: Some("黄焖鸡".into()),
            category: Some("food".into()),
            city: Some("广州".into()),
            lat: Some(23.1300),
            lng: Some(113.2650),
            max_km: Some(3.0),
            only_online: true,
        });
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].attestation.agent_uri, "agent://hmj01.relay.aginx.net/shop");
        assert!(hits[0].verified_badge);

        // 6. NEGATIVE: Far-away user (20km away) filtered out by merchant's 3km delivery radius!
        let far = dir.search(&DirectorySearchParams {
            lat: Some(23.3000),
            lng: Some(113.4000),
            ..Default::default()
        });
        assert!(far.is_empty());

        // 7. Revocation pushed from Root immediately removes merchant from directory!
        let (rev_att, _) = root.revoke("m_hmj01", &mtok).unwrap();
        assert_eq!(dir.ingest(rev_att).unwrap(), "revoked");
        assert!(dir.search(&DirectorySearchParams::default()).is_empty());

        // 8. Scarcity quota + weakest-performer eviction test (cap = 1)
        dir.set_max_listings(1);
        let r_a = root
            .register(RegisterMerchantRequest {
                merchant_id: Some("m_a".into()),
                merchant_token: None,
                agent_uri: "agent://a.relay.aginx.net/shop".into(),
                merchant_pubkey: None,
                title: "普通店A".into(),
                tagline: "".into(),
                category: "food".into(),
                city: "广州".into(),
                lat: None,
                lng: None,
                delivery_radius_km: None,
                app_manifest_url: None,
                ttl_secs: Some(86_400),
            })
            .await
            .unwrap();
        let r_b = root
            .register(RegisterMerchantRequest {
                merchant_id: Some("m_b".into()),
                merchant_token: None,
                agent_uri: "agent://b.relay.aginx.net/shop".into(),
                merchant_pubkey: None,
                title: "王牌店B".into(),
                tagline: "".into(),
                category: "food".into(),
                city: "广州".into(),
                lat: None,
                lng: None,
                delivery_radius_km: None,
                app_manifest_url: None,
                ttl_secs: Some(86_400),
            })
            .await
            .unwrap();
        dir.ingest(r_a.attestation).unwrap();
        dir.ingest(r_b.attestation).unwrap();
        dir.curate(CurateRequest {
            merchant_id: "m_a".into(),
            status: "approved".into(),
            curated_category: None,
            tags: None,
            curator_score: Some(3.8),
            curator_note: None,
            verified_badge: None,
        })
        .unwrap();
        // Lower score cannot evict m_a (3.8)
        assert!(dir
            .curate(CurateRequest {
                merchant_id: "m_b".into(),
                status: "approved".into(),
                curated_category: None,
                tags: None,
                curator_score: Some(3.5),
                curator_note: None,
                verified_badge: None,
            })
            .is_err());
        // Higher score (4.9) automatically evicts weaker m_a and takes the single scarce slot!
        dir.curate(CurateRequest {
            merchant_id: "m_b".into(),
            status: "approved".into(),
            curated_category: None,
            tags: None,
            curator_score: Some(4.9),
            curator_note: None,
            verified_badge: Some(true),
        })
        .unwrap();
        let final_hits = dir.search(&DirectorySearchParams::default());
        assert_eq!(final_hits.len(), 1);
        assert_eq!(final_hits[0].attestation.merchant_id, "m_b");
    }
}
