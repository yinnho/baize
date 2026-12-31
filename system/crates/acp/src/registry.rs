//! Baize Root Registry + Multi-Alexa Curated Directory primitives (Ed25519 Root Attestation).
//!
//! Architecture (Separation of Powers):
//! 1. **Root Registry** (唯一注册真源): verifies a merchant's live TLS `agent://` endpoint and signs
//!    an unforgeable Ed25519 `RootAttestation`, then pushes it to subscribed curated directories.
//! 2. **Multi-Alexa Curated Directories** (多个策展黄页中心 / 栏目审核员): review, categorize, tag,
//!    and score ONLY root-attested merchants. Curators CANNOT fabricate unregistered merchants or
//!    tamper with `agent_uri` because they do not possess the Root Ed25519 private key.
//! 3. **Baize Client** (`merchant_directory_search`): queries multiple weighted directories and
//!    cryptographically verifies every `RootAttestation` locally against the pinned Root pubkey,
//!    hard-dropping any forged, tampered, revoked, or expired entry before ranking.

use std::collections::HashMap;

use anyhow::{anyhow, bail, Result};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::url::AgentUrl;

/// Unforgeable merchant identity & addressing certificate signed by the Baize Root Registry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RootAttestation {
    #[serde(default = "default_att_version")]
    pub version: u32,
    pub merchant_id: String,
    pub agent_uri: String,
    pub merchant_pubkey: String,
    pub title: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub city: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lat: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lng: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_radius_km: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_manifest_url: Option<String>,
    pub issued_at: i64,
    pub expires_at: i64,
    #[serde(default)]
    pub seq: u64,
    #[serde(default)]
    pub revoked: bool,
    pub root_key_id: String,
    pub root_sig: String,
}

fn default_att_version() -> u32 {
    1
}

/// Curated directory listing produced by an Alexa/DMOZ-style directory curator.
/// Always embeds the original `RootAttestation` verbatim so every client can verify it locally.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CuratedListing {
    pub attestation: RootAttestation,
    pub directory_id: String,
    #[serde(default)]
    pub directory_name: String,
    /// `"approved"` | `"pending"` | `"rejected"` | `"hidden"`
    pub curation_status: String,
    #[serde(default)]
    pub curated_category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Curator rating / quality score in `[0.0, 5.0]`.
    #[serde(default)]
    pub curator_score: f64,
    #[serde(default)]
    pub curator_note: String,
    #[serde(default)]
    pub verified_badge: bool,
    #[serde(default)]
    pub online: bool,
    #[serde(default)]
    pub last_heartbeat: i64,
    #[serde(default)]
    pub curated_at: i64,
    /// Revealed-preference retention metric: fraction of customers who placed repeat orders (`0.0..=1.0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_rate: Option<f64>,
    /// Cumulative verified orders observed (used to weight confidence of `repeat_rate`).
    #[serde(default)]
    pub verified_orders: u64,
}

/// Private on-device "vote with feet" preference stored in `/home/jianmu/merchant_prefs.json`.
/// When the owner tells Baize "that shop wasn't good, skip it next time", Baize silently sets
/// `muted = true` locally instead of posting toxic public reviews.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LocalMerchantPref {
    pub merchant_id: String,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub preferred: bool,
    #[serde(default)]
    pub repeat_count: u32,
    #[serde(default)]
    pub last_order_ts: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referrer_directory: Option<String>,
    #[serde(default)]
    pub note: String,
}

/// Input node for Trust-Seeded Friend-Link PageRank among Alexa curated directories.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryGraphNode {
    pub directory_id: String,
    /// Objective behavioral trust seed (derived from anonymous repeat-order retention & uptime).
    pub behavior_score: f64,
    /// Count of verified untrusted/forged-merchant incidents reported by clients.
    pub untrusted_incidents: u64,
    /// Friend-link endorsements (`directory_id`s that this directory explicitly vouches for).
    pub endorsed_directories: Vec<String>,
}

/// Compute Trust-Seeded Friend-Link PageRank (`d = 0.85`) across Alexa curated directories:
/// - High-trust directories transfer authority along `endorsed_directories` friend links.
/// - Dishonest directories (`untrusted_incidents > 0`) receive 0 teleportation seed AND impose
///   a guilt-by-association penalty on any upstream directory endorsing them (anti-link-farm).
pub fn compute_directory_pagerank(nodes: &[DirectoryGraphNode]) -> HashMap<String, f64> {
    if nodes.is_empty() {
        return HashMap::new();
    }
    const DAMPING: f64 = 0.85;
    const ITERS: usize = 20;

    let id_to_idx: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.directory_id.as_str(), i))
        .collect();
    let n = nodes.len();

    // Base behavioral seed (untrusted nodes drop to 0)
    let mut seeds = vec![0.0f64; n];
    for (i, node) in nodes.iter().enumerate() {
        if node.untrusted_incidents == 0 {
            seeds[i] = node.behavior_score.clamp(0.05, 5.0);
        } else {
            seeds[i] = 0.0;
        }
    }
    let seed_sum: f64 = seeds.iter().sum();
    if seed_sum > 0.0 {
        for s in &mut seeds {
            *s /= seed_sum;
        }
    } else {
        for s in &mut seeds {
            *s = 1.0 / (n as f64);
        }
    }

    // Valid outgoing friend-links (dedup, no self-loops)
    let mut out_links: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut rogue_penalty = vec![0.0f64; n];
    for (i, node) in nodes.iter().enumerate() {
        let mut seen = std::collections::HashSet::new();
        for target in &node.endorsed_directories {
            if let Some(&j) = id_to_idx.get(target.as_str())
                && j != i
                && seen.insert(j)
            {
                if nodes[j].untrusted_incidents > 0 {
                    // Endorsing a dishonest directory incurs guilt-by-association penalty!
                    rogue_penalty[i] += 0.35;
                } else {
                    out_links[i].push(j);
                }
            }
        }
    }

    let mut pr = seeds.clone();
    for _ in 0..ITERS {
        let mut next = vec![0.0f64; n];
        let mut dangling_mass = 0.0f64;
        for i in 0..n {
            if out_links[i].is_empty() {
                dangling_mass += pr[i];
            } else {
                let share = pr[i] / (out_links[i].len() as f64);
                for &j in &out_links[i] {
                    next[j] += DAMPING * share;
                }
            }
        }
        for i in 0..n {
            next[i] += (1.0 - DAMPING) * seeds[i] + DAMPING * dangling_mass * seeds[i];
        }
        pr = next;
    }

    // Scale into intuitive `[0.0, 5.0]` weight range anchored around `1.0` average, applying penalties
    let scale = n as f64;
    let mut out = HashMap::with_capacity(n);
    for (i, node) in nodes.iter().enumerate() {
        let mut w = (pr[i] * scale) - rogue_penalty[i];
        if node.untrusted_incidents > 0 {
            w = (w * 0.1).min(0.05);
        }
        w = (w.clamp(0.0, 5.0) * 1000.0).round() / 1000.0;
        out.insert(node.directory_id.clone(), w);
    }
    out
}

/// A subscribed Alexa/curated directory source on the consumer's Baize device.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DirectorySource {
    pub id: String,
    pub name: String,
    pub url: String,
    /// Relative trust weight assigned by the user/system (e.g. `1.0` official, `0.9` local foodie).
    #[serde(default = "default_dir_weight")]
    pub weight: f64,
    #[serde(default = "default_dir_enabled")]
    pub enabled: bool,
    /// Dynamic listing quota recommended by Root DNS based on active usage & PageRank.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_quota: Option<u64>,
    /// Actual approved listing count reported by this directory (used for anti-dilution checks).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_count: Option<u64>,
}

/// Gatekeeper decision returned by Root DNS (`GET /api/v1/root/directories/check?id=...`)
/// when an agent presents a `directoryId`: if the directory is degraded/untrusted/over-quota,
/// access is blocked and similar high-reputation alternatives are returned immediately.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryGateDecision {
    pub allowed: bool,
    pub blocked: bool,
    pub directory_id: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub recommended_quota: u64,
    #[serde(default)]
    pub alternatives: Vec<DirectorySource>,
}

/// Dynamic scarcity quota formula: new directories start with a tight cap (`50`) so they MUST
/// curate quality stores and evict weak ones; cap grows only as verified active usage & PageRank rise.
pub fn compute_recommended_quota(active_users: u64, pagerank_weight: f64) -> u64 {
    const BASE_CAP: u64 = 50;
    const MAX_CAP: u64 = 5_000;
    let bonus = (12.0 * (active_users as f64).sqrt() * pagerank_weight.clamp(0.1, 5.0)).floor() as u64;
    (BASE_CAP.saturating_add(bonus)).clamp(BASE_CAP, MAX_CAP)
}

/// Anti-dilution multiplier: if a directory bypasses its scarcity quota and floods low-quality
/// listings beyond `recommended_quota`, clients automatically dilute its effective trust weight.
pub fn compute_dilution_multiplier(approved_count: u64, recommended_quota: u64) -> f64 {
    if recommended_quota == 0 || approved_count <= recommended_quota {
        return 1.0;
    }
    ((recommended_quota as f64) / (approved_count as f64)).clamp(0.15, 1.0)
}

fn default_dir_weight() -> f64 {
    1.0
}
fn default_dir_enabled() -> bool {
    true
}

/// Endorsement metadata from one verified Alexa directory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryEndorsement {
    pub directory_id: String,
    pub directory_name: String,
    pub directory_weight: f64,
    pub curated_category: String,
    pub curator_score: f64,
    pub curator_note: String,
    pub verified_badge: bool,
    pub tags: Vec<String>,
}

/// Verified, deduplicated, weighted merchant result returned to the owner's Baize agent.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RankedMerchant {
    pub merchant_id: String,
    pub agent_uri: String,
    pub title: String,
    pub tagline: String,
    pub category: String,
    pub city: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance_km: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_radius_km: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_manifest_url: Option<String>,
    pub online: bool,
    pub verified_badge: bool,
    pub weighted_score: f64,
    pub tags: Vec<String>,
    pub endorsed_by: Vec<DirectoryEndorsement>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryMergeOutcome {
    pub merchants: Vec<RankedMerchant>,
    /// Number of listings hard-dropped due to invalid/missing/tampered/expired RootAttestation.
    pub rejected_untrusted: usize,
    /// Number of listings skipped because curation_status != "approved" or outside filters.
    pub filtered_out: usize,
}

/// Generate a fresh Ed25519 keypair encoded as lowercase hex `(private_key_hex, public_key_hex)`.
pub fn generate_ed25519_keypair() -> (String, String) {
    use rand_core::RngCore;
    let mut seed = [0u8; 32];
    rand_core::OsRng.fill_bytes(&mut seed);
    let sk = SigningKey::from_bytes(&seed);
    let vk = sk.verifying_key();
    (hex::encode(sk.to_bytes()), hex::encode(vk.to_bytes()))
}

/// Short deterministic key identifier (first 16 hex chars of SHA-256 of the raw 32-byte pubkey).
pub fn root_key_id_for_pubkey(root_pub_hex: &str) -> Result<String> {
    let raw = hex::decode(root_pub_hex.trim())
        .map_err(|e| anyhow!("invalid root pubkey hex: {e}"))?;
    if raw.len() != 32 {
        bail!("root pubkey must be 32 bytes (64 hex chars)");
    }
    let digest = Sha256::digest(&raw);
    Ok(hex::encode(&digest[..8]))
}

/// Canonical byte string signed by the Root Registry Ed25519 private key.
/// Binds identity, `agent://` address, merchant key, validity window, sequence, and revocation.
pub fn canonical_attestation_bytes(att: &RootAttestation) -> Vec<u8> {
    format!(
        "baize-root-attestation-v1\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n",
        att.version,
        att.merchant_id.trim(),
        att.agent_uri.trim(),
        att.merchant_pubkey.trim().to_ascii_lowercase(),
        att.issued_at,
        att.expires_at,
        att.seq,
        if att.revoked { "1" } else { "0" },
        att.root_key_id.trim().to_ascii_lowercase(),
    )
    .into_bytes()
}

/// Sign a `RootAttestation` using the Root Registry's 32-byte hex Ed25519 private key.
pub fn sign_attestation(root_priv_hex: &str, att: &mut RootAttestation) -> Result<()> {
    let raw = hex::decode(root_priv_hex.trim())
        .map_err(|e| anyhow!("invalid root private key hex: {e}"))?;
    let key_bytes: [u8; 32] = raw
        .try_into()
        .map_err(|_| anyhow!("root private key must be 32 bytes"))?;
    let sk = SigningKey::from_bytes(&key_bytes);
    let pub_hex = hex::encode(sk.verifying_key().to_bytes());

    // Enforce unified mandatory-TLS `agent://` scheme before signing
    let parsed = AgentUrl::parse(&att.agent_uri)?;
    att.agent_uri = parsed.canonical_base();
    att.version = 1;
    att.root_key_id = root_key_id_for_pubkey(&pub_hex)?;
    let msg = canonical_attestation_bytes(att);
    let sig = sk.sign(&msg);
    att.root_sig = hex::encode(sig.to_bytes());
    Ok(())
}

/// Strictly verify a `RootAttestation` against the pinned Root Registry Ed25519 public key.
/// Rejects forged signatures, tampered `agent_uri`/`merchant_id`, non-`agent://` schemes,
/// expired certificates, and revoked merchants.
pub fn verify_attestation(
    root_pub_hex: &str,
    att: &RootAttestation,
    now_unix: i64,
) -> Result<()> {
    if att.version != 1 {
        bail!("unsupported attestation version: {}", att.version);
    }
    if att.merchant_id.trim().is_empty() {
        bail!("empty merchant_id");
    }
    if att.revoked {
        bail!("merchant attestation revoked");
    }
    // Must be a valid unified `agent://` URI (mandatory TLS; rejects agents:// or http://)
    let _ = AgentUrl::parse(&att.agent_uri)
        .map_err(|e| anyhow!("invalid attested agent_uri: {e}"))?;

    if att.expires_at <= att.issued_at {
        bail!("invalid attestation validity window");
    }
    if now_unix > att.expires_at {
        bail!("merchant attestation expired");
    }

    let expected_kid = root_key_id_for_pubkey(root_pub_hex)?;
    if !att.root_key_id.eq_ignore_ascii_case(&expected_kid) {
        bail!(
            "root_key_id mismatch: expected {}, got {}",
            expected_kid,
            att.root_key_id
        );
    }

    let pub_raw = hex::decode(root_pub_hex.trim())
        .map_err(|e| anyhow!("invalid root pubkey hex: {e}"))?;
    let pub_bytes: [u8; 32] = pub_raw
        .try_into()
        .map_err(|_| anyhow!("root pubkey must be 32 bytes"))?;
    let vk = VerifyingKey::from_bytes(&pub_bytes)
        .map_err(|e| anyhow!("invalid Ed25519 root pubkey: {e}"))?;

    let sig_raw = hex::decode(att.root_sig.trim())
        .map_err(|e| anyhow!("invalid root_sig hex: {e}"))?;
    let sig_bytes: [u8; 64] = sig_raw
        .try_into()
        .map_err(|_| anyhow!("root_sig must be 64 bytes"))?;
    let sig = Signature::from_bytes(&sig_bytes);

    let msg = canonical_attestation_bytes(att);
    vk.verify(&msg, &sig)
        .map_err(|_| anyhow!("Ed25519 root signature verification failed"))?;
    Ok(())
}

/// Great-circle distance in kilometers (Haversine formula).
pub fn haversine_km(lat1: f64, lng1: f64, lat2: f64, lng2: f64) -> f64 {
    const EARTH_R_KM: f64 = 6371.0;
    let dlat = (lat2 - lat1).to_radians();
    let dlng = (lng2 - lng1).to_radians();
    let a = (dlat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlng / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    EARTH_R_KM * c
}

/// Merge listings fetched from multiple Alexa curated directories (without local preference overrides).
pub fn merge_and_verify_listings(
    batches: Vec<(DirectorySource, Vec<CuratedListing>)>,
    root_pub_hex: &str,
    user_geo: Option<(f64, f64)>,
    max_km: Option<f64>,
    only_online: bool,
    now_unix: i64,
) -> DirectoryMergeOutcome {
    merge_and_verify_listings_with_prefs(
        batches,
        root_pub_hex,
        user_geo,
        max_km,
        only_online,
        now_unix,
        &HashMap::new(),
    )
}

/// Anti-Sybil multi-Alexa merge with behavioral retention & private on-device "vote with feet":
/// 1. Hard-verifies every entry's `RootAttestation` locally against `root_pub_hex`.
/// 2. Silently excludes any merchant locally muted by the owner (`pref.muted == true`).
/// 3. Uses **Weighted Average** `Σ(w_i * eff_score_i) / Σ(w_i)` + **Log-Capped Consensus Bonus**
///    `min(0.8, 0.35 * ln(1 + Σw_i))` so spinning up 10 low-weight Sybil directories can NEVER
///    outscore 1 authoritative directory + high real repeat-order retention!
/// Verify a `RootAttestation` against ANY trusted Root pubkey in a federated root set
/// (multi-root federation & smooth key rollover). Returns the matched root pubkey hex.
pub fn verify_attestation_any_root(
    trusted_root_pubkeys: &[String],
    att: &RootAttestation,
    now_unix: i64,
) -> Result<String> {
    if trusted_root_pubkeys.is_empty() {
        bail!("trusted_root_pubkeys cannot be empty");
    }
    let mut last_err = anyhow!("no trusted root matched");
    for pk in trusted_root_pubkeys {
        let p = pk.trim();
        if p.is_empty() {
            continue;
        }
        match verify_attestation(p, att, now_unix) {
            Ok(()) => return Ok(p.to_ascii_lowercase()),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

/// Derive a deterministic self-certifying `merchant_id` from a merchant's own Ed25519 pubkey:
/// `"m_" + sha256(pubkey_bytes)[..16]` (identity decoupled from IP, domain, relay, or any single root).
pub fn merchant_id_from_pubkey(merchant_pub_hex: &str) -> Result<String> {
    let raw = hex::decode(merchant_pub_hex.trim())
        .map_err(|e| anyhow!("invalid merchant_pubkey hex: {e}"))?;
    if raw.len() != 32 {
        bail!("merchant_pubkey must be 32 bytes (64 hex chars)");
    }
    let digest = Sha256::digest(&raw);
    Ok(format!("m_{}", &hex::encode(digest)[..16]))
}

/// Self-certifying P2P Merchant Manifest signed by the merchant's OWN Ed25519 private key.
/// Decouples stable merchant identity (`merchant_pubkey`) from dynamic endpoints (direct IPv6,
/// custom domain, or any crowdsourced `aginx-relay`), preventing spoofing even with zero central root!
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MerchantManifest {
    #[serde(default = "default_att_version")]
    pub version: u32,
    pub merchant_id: String,
    pub merchant_pubkey: String,
    /// Primary canonical `agent://` URI (mandatory TLS).
    pub agent_uri: String,
    /// Multi-endpoint P2P list in preference order (e.g. direct IPv6 > domain > crowdsourced relay).
    #[serde(default)]
    pub endpoints: Vec<String>,
    pub title: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub city: String,
    pub seq: u64,
    pub issued_at: i64,
    pub expires_at: i64,
    pub merchant_sig: String,
}

fn canonical_merchant_manifest_bytes(m: &MerchantManifest) -> Result<Vec<u8>> {
    let mut eps = m.endpoints.clone();
    eps.sort();
    eps.dedup();
    let payload = serde_json::json!({
        "v": m.version,
        "merchant_id": m.merchant_id.trim(),
        "merchant_pubkey": m.merchant_pubkey.trim().to_ascii_lowercase(),
        "agent_uri": m.agent_uri.trim(),
        "endpoints": eps,
        "title": m.title.trim(),
        "tagline": m.tagline.trim(),
        "category": m.category.trim().to_ascii_lowercase(),
        "city": m.city.trim(),
        "seq": m.seq,
        "issued_at": m.issued_at,
        "expires_at": m.expires_at,
    });
    serde_json::to_vec(&payload).map_err(|e| anyhow!("serialize manifest: {e}"))
}

pub fn sign_merchant_manifest(merchant_priv_hex: &str, m: &mut MerchantManifest) -> Result<()> {
    let raw = hex::decode(merchant_priv_hex.trim())?;
    let arr: [u8; 32] = raw
        .try_into()
        .map_err(|_| anyhow!("merchant private key must be 32 bytes"))?;
    let sk = SigningKey::from_bytes(&arr);
    let pub_hex = hex::encode(sk.verifying_key().to_bytes());
    m.merchant_pubkey = pub_hex.clone();
    if m.merchant_id.trim().is_empty() {
        m.merchant_id = merchant_id_from_pubkey(&pub_hex)?;
    }
    let _ = AgentUrl::parse(&m.agent_uri)?;
    for ep in &m.endpoints {
        let _ = AgentUrl::parse(ep)?;
    }
    let bytes = canonical_merchant_manifest_bytes(m)?;
    m.merchant_sig = hex::encode(sk.sign(&bytes).to_bytes());
    Ok(())
}

pub fn verify_merchant_manifest(m: &MerchantManifest, now_unix: i64) -> Result<()> {
    let expected_id = merchant_id_from_pubkey(&m.merchant_pubkey)?;
    if m.merchant_id.trim() != expected_id {
        bail!(
            "self-certifying merchant_id mismatch: expected {expected_id}, got {}",
            m.merchant_id
        );
    }
    if m.expires_at <= now_unix {
        bail!("merchant manifest expired");
    }
    let _ = AgentUrl::parse(&m.agent_uri)?;
    for ep in &m.endpoints {
        let _ = AgentUrl::parse(ep)?;
    }
    let pk_bytes: [u8; 32] = hex::decode(m.merchant_pubkey.trim())?
        .try_into()
        .map_err(|_| anyhow!("invalid merchant_pubkey length"))?;
    let vk = VerifyingKey::from_bytes(&pk_bytes)?;
    let sig_bytes: [u8; 64] = hex::decode(m.merchant_sig.trim())?
        .try_into()
        .map_err(|_| anyhow!("invalid merchant_sig length"))?;
    let sig = Signature::from_bytes(&sig_bytes);
    let bytes = canonical_merchant_manifest_bytes(m)?;
    vk.verify(&bytes, &sig)
        .map_err(|_| anyhow!("merchant manifest Ed25519 signature verification failed"))
}

/// Public peer reference embedded in a directory's P2P signed friend-link document.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryPeerRef {
    pub directory_id: String,
    #[serde(default)]
    pub name: String,
    pub public_url: String,
    #[serde(default)]
    pub directory_pubkey: String,
    #[serde(default)]
    pub city: String,
    #[serde(default)]
    pub categories: Vec<String>,
}

/// Cryptographically signed P2P friend-link endorsement document published by each Directory.
/// Enables P2P directory hopping & personalized TrustRank even when all central roots are offline!
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SignedDirectoryEndorsement {
    pub directory_id: String,
    pub directory_pubkey: String,
    #[serde(default)]
    pub peers: Vec<DirectoryPeerRef>,
    #[serde(default)]
    pub endorsed_ids: Vec<String>,
    pub seq: u64,
    pub signed_at: i64,
    pub sig: String,
}

fn canonical_endorsement_bytes(e: &SignedDirectoryEndorsement) -> Result<Vec<u8>> {
    let payload = serde_json::json!({
        "directory_id": e.directory_id.trim(),
        "directory_pubkey": e.directory_pubkey.trim().to_ascii_lowercase(),
        "peers": e.peers,
        "endorsed_ids": e.endorsed_ids,
        "seq": e.seq,
        "signed_at": e.signed_at,
    });
    serde_json::to_vec(&payload).map_err(|err| anyhow!("serialize endorsement: {err}"))
}

pub fn sign_directory_endorsement(
    dir_priv_hex: &str,
    e: &mut SignedDirectoryEndorsement,
) -> Result<()> {
    let arr: [u8; 32] = hex::decode(dir_priv_hex.trim())?
        .try_into()
        .map_err(|_| anyhow!("directory private key must be 32 bytes"))?;
    let sk = SigningKey::from_bytes(&arr);
    e.directory_pubkey = hex::encode(sk.verifying_key().to_bytes());
    let bytes = canonical_endorsement_bytes(e)?;
    e.sig = hex::encode(sk.sign(&bytes).to_bytes());
    Ok(())
}

pub fn verify_directory_endorsement(e: &SignedDirectoryEndorsement) -> Result<()> {
    let pk: [u8; 32] = hex::decode(e.directory_pubkey.trim())?
        .try_into()
        .map_err(|_| anyhow!("invalid directory_pubkey"))?;
    let vk = VerifyingKey::from_bytes(&pk)?;
    let sig_b: [u8; 64] = hex::decode(e.sig.trim())?
        .try_into()
        .map_err(|_| anyhow!("invalid endorsement sig"))?;
    let sig = Signature::from_bytes(&sig_b);
    let bytes = canonical_endorsement_bytes(e)?;
    vk.verify(&bytes, &sig)
        .map_err(|_| anyhow!("directory endorsement Ed25519 signature invalid"))
}

fn canonical_listing_claim_bytes(
    directory_id: &str,
    directory_pubkey: &str,
    signed_at: i64,
    listing: &CuratedListing,
) -> Result<Vec<u8>> {
    let payload = serde_json::json!({
        "directory_id": directory_id.trim(),
        "directory_pubkey": directory_pubkey.trim().to_ascii_lowercase(),
        "signed_at": signed_at,
        "listing": listing,
    });
    serde_json::to_vec(&payload).map_err(|err| anyhow!("serialize listing claim: {err}"))
}

/// Sign a single served `CuratedListing` with the directory's Ed25519 private key so any client
/// can prove cryptographically which directory served a forged or tampered listing.
pub fn sign_directory_listing(
    dir_priv_hex: &str,
    directory_id: &str,
    signed_at: i64,
    listing: &CuratedListing,
) -> Result<(String, String)> {
    let arr: [u8; 32] = hex::decode(dir_priv_hex.trim())?
        .try_into()
        .map_err(|_| anyhow!("directory private key must be 32 bytes"))?;
    let sk = SigningKey::from_bytes(&arr);
    let pub_hex = hex::encode(sk.verifying_key().to_bytes());
    let bytes = canonical_listing_claim_bytes(directory_id, &pub_hex, signed_at, listing)?;
    let sig = hex::encode(sk.sign(&bytes).to_bytes());
    Ok((pub_hex, sig))
}

/// Self-proving cryptographic Fraud Proof against a dishonest Directory:
/// ANY peer or Root Registry can verify in <1ms without trusting the reporter that:
/// 1. `directory_sig` is a VALID Ed25519 signature by `directory_pubkey` over `listing` (cannot frame innocent rivals!), AND
/// 2. `listing.attestation` FAILS Ed25519 verification against ALL trusted Root pubkeys (genuinely forged/tampered/revoked!).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryFraudProof {
    pub directory_id: String,
    pub directory_pubkey: String,
    pub signed_at: i64,
    pub listing: CuratedListing,
    pub directory_sig: String,
    #[serde(default)]
    pub reason: String,
}

pub fn verify_directory_fraud_proof(
    proof: &DirectoryFraudProof,
    expected_directory_pubkey: Option<&str>,
    trusted_root_pubkeys: &[String],
    now_unix: i64,
) -> Result<()> {
    if let Some(exp) = expected_directory_pubkey.map(str::trim).filter(|s| !s.is_empty())
        && !exp.eq_ignore_ascii_case(proof.directory_pubkey.trim())
    {
        bail!("fraud proof directory_pubkey does not match registered directory pubkey");
    }
    // Step 1: Prove the directory genuinely signed this served listing (prevents rival framing!)
    let pk: [u8; 32] = hex::decode(proof.directory_pubkey.trim())?
        .try_into()
        .map_err(|_| anyhow!("invalid proof directory_pubkey"))?;
    let vk = VerifyingKey::from_bytes(&pk)?;
    let sig_b: [u8; 64] = hex::decode(proof.directory_sig.trim())?
        .try_into()
        .map_err(|_| anyhow!("invalid proof directory_sig"))?;
    let sig = Signature::from_bytes(&sig_b);
    let bytes = canonical_listing_claim_bytes(
        &proof.directory_id,
        &proof.directory_pubkey,
        proof.signed_at,
        &proof.listing,
    )?;
    vk.verify(&bytes, &sig)
        .map_err(|_| anyhow!("伪造举报被拒：directorySig 验签失败，无法证明该黄页下发过此条目"))?;

    // Step 2: Prove the embedded RootAttestation is genuinely invalid across ALL trusted roots
    if verify_attestation_any_root(trusted_root_pubkeys, &proof.listing.attestation, now_unix).is_ok() {
        bail!("无效举报：该商号条目通过了受信任根注册局验签，属于合法收录");
    }
    Ok(())
}

/// Merge and verify curated listings from multiple Alexa directories against a single root pubkey.
pub fn merge_and_verify_listings_with_prefs(
    batches: Vec<(DirectorySource, Vec<CuratedListing>)>,
    root_pub_hex: &str,
    user_geo: Option<(f64, f64)>,
    max_km: Option<f64>,
    only_online: bool,
    now_unix: i64,
    local_prefs: &HashMap<String, LocalMerchantPref>,
) -> DirectoryMergeOutcome {
    merge_and_verify_listings_multi_root(
        batches,
        &[root_pub_hex.to_string()],
        user_geo,
        max_km,
        only_online,
        now_unix,
        local_prefs,
    )
}

/// Federated Multi-Root merge & anti-Sybil ranking across multiple Alexa directories.
pub fn merge_and_verify_listings_multi_root(
    batches: Vec<(DirectorySource, Vec<CuratedListing>)>,
    trusted_root_pubkeys: &[String],
    user_geo: Option<(f64, f64)>,
    max_km: Option<f64>,
    only_online: bool,
    now_unix: i64,
    local_prefs: &HashMap<String, LocalMerchantPref>,
) -> DirectoryMergeOutcome {
    let mut rejected_untrusted = 0usize;
    let mut filtered_out = 0usize;

    struct Acc {
        att: RootAttestation,
        online: bool,
        verified_badge: bool,
        category: String,
        weighted_score_num: f64,
        weight_sum: f64,
        tags: Vec<String>,
        endorsed_by: Vec<DirectoryEndorsement>,
        distance_km: Option<f64>,
    }

    let mut by_id: HashMap<String, Acc> = HashMap::new();

    for (src, listings) in batches {
        let dilution = match (src.approved_count, src.recommended_quota) {
            (Some(cnt), Some(q)) => compute_dilution_multiplier(cnt, q),
            _ => 1.0,
        };
        let dir_weight = (src.weight * dilution).clamp(0.05, 10.0);
        for item in listings {
            // Cryptographic gate FIRST: unverified/forged entries are NEVER trusted across any federated root
            if verify_attestation_any_root(trusted_root_pubkeys, &item.attestation, now_unix).is_err() {
                rejected_untrusted += 1;
                continue;
            }
            if !item.curation_status.eq_ignore_ascii_case("approved") {
                filtered_out += 1;
                continue;
            }
            if only_online && !item.online {
                filtered_out += 1;
                continue;
            }
            // Private on-device "vote with feet": if owner muted this shop, silently skip it
            if local_prefs
                .get(&item.attestation.merchant_id)
                .map(|p| p.muted)
                .unwrap_or(false)
            {
                filtered_out += 1;
                continue;
            }

            let dist = match (user_geo, item.attestation.lat, item.attestation.lng) {
                (Some((ulat, ulng)), Some(mlat), Some(mlng)) => {
                    Some(haversine_km(ulat, ulng, mlat, mlng))
                }
                _ => None,
            };
            if let (Some(d), Some(limit)) = (dist, max_km)
                && d > limit
            {
                filtered_out += 1;
                continue;
            }
            if let (Some(d), Some(radius)) = (dist, item.attestation.delivery_radius_km)
                && radius > 0.0
                && d > radius
            {
                filtered_out += 1;
                continue;
            }

            let score = item.curator_score.clamp(0.0, 5.0);
            // Revealed-preference boost: verified repeat-order retention outweighs empty star-talk
            let repeat_boost = item
                .repeat_rate
                .map(|r| {
                    let conf = ((item.verified_orders.max(1) as f64) / 20.0).min(1.0);
                    r.clamp(0.0, 1.0) * 1.4 * (0.4 + 0.6 * conf)
                })
                .unwrap_or(0.0);
            let effective_listing_score =
                score + if item.verified_badge { 0.4 } else { 0.0 } + repeat_boost;
            let eff_cat = if !item.curated_category.trim().is_empty() {
                item.curated_category.trim().to_string()
            } else {
                item.attestation.category.trim().to_string()
            };
            let endorsement = DirectoryEndorsement {
                directory_id: if item.directory_id.is_empty() {
                    src.id.clone()
                } else {
                    item.directory_id.clone()
                },
                directory_name: if item.directory_name.is_empty() {
                    src.name.clone()
                } else {
                    item.directory_name.clone()
                },
                directory_weight: dir_weight,
                curated_category: eff_cat.clone(),
                curator_score: score,
                curator_note: item.curator_note.chars().take(200).collect(),
                verified_badge: item.verified_badge,
                tags: item.tags.clone(),
            };

            let mid = item.attestation.merchant_id.clone();
            if let Some(acc) = by_id.get_mut(&mid) {
                if item.attestation.seq > acc.att.seq {
                    acc.att = item.attestation;
                }
                acc.online = acc.online || item.online;
                acc.verified_badge = acc.verified_badge || item.verified_badge;
                if !acc
                    .endorsed_by
                    .iter()
                    .any(|e| e.directory_id == endorsement.directory_id)
                {
                    acc.weighted_score_num += dir_weight * effective_listing_score;
                    acc.weight_sum += dir_weight;
                    acc.endorsed_by.push(endorsement);
                }
                for t in item.tags {
                    if !acc.tags.contains(&t) && acc.tags.len() < 12 {
                        acc.tags.push(t);
                    }
                }
            } else {
                by_id.insert(
                    mid,
                    Acc {
                        att: item.attestation,
                        online: item.online,
                        verified_badge: item.verified_badge,
                        category: eff_cat,
                        weighted_score_num: dir_weight * effective_listing_score,
                        weight_sum: dir_weight,
                        tags: item.tags.into_iter().take(12).collect(),
                        endorsed_by: vec![endorsement],
                        distance_km: dist,
                    },
                );
            }
        }
    }

    let mut merchants: Vec<RankedMerchant> = by_id
        .into_values()
        .map(|acc| {
            let weighted_avg = if acc.weight_sum > 0.0 {
                acc.weighted_score_num / acc.weight_sum
            } else {
                0.0
            };
            // Capped logarithmic consensus bonus: multi-authority endorsement helps, Sybil farms cannot explode score
            let consensus_bonus = (0.35 * (1.0 + acc.weight_sum).ln()).min(0.8);
            let online_bonus = if acc.online { 0.8 } else { 0.0 };
            let dist_penalty = acc
                .distance_km
                .map(|d| (d * 0.15).min(2.0))
                .unwrap_or(0.0);
            let local_boost = local_prefs
                .get(&acc.att.merchant_id)
                .map(|p| {
                    let rep = (0.45 * (p.repeat_count as f64)).min(1.5);
                    let pref = if p.preferred { 0.6 } else { 0.0 };
                    rep + pref
                })
                .unwrap_or(0.0);
            let weighted_score =
                ((weighted_avg + consensus_bonus + online_bonus + local_boost - dist_penalty) * 100.0)
                    .round()
                    / 100.0;
            RankedMerchant {
                merchant_id: acc.att.merchant_id,
                agent_uri: acc.att.agent_uri,
                title: acc.att.title,
                tagline: acc.att.tagline,
                category: acc.category,
                city: acc.att.city,
                distance_km: acc.distance_km.map(|d| (d * 100.0).round() / 100.0),
                delivery_radius_km: acc.att.delivery_radius_km,
                app_manifest_url: acc.att.app_manifest_url,
                online: acc.online,
                verified_badge: acc.verified_badge,
                weighted_score,
                tags: acc.tags,
                endorsed_by: acc.endorsed_by,
            }
        })
        .collect();

    merchants.sort_by(|a, b| {
        b.weighted_score
            .partial_cmp(&a.weighted_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.merchant_id.cmp(&b.merchant_id))
    });

    DirectoryMergeOutcome {
        merchants,
        rejected_untrusted,
        filtered_out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_att(id: &str, uri: &str, lat: f64, lng: f64, radius: f64, now: i64) -> RootAttestation {
        let (_, mpub) = generate_ed25519_keypair();
        RootAttestation {
            version: 1,
            merchant_id: id.to_string(),
            agent_uri: uri.to_string(),
            merchant_pubkey: mpub,
            title: format!("店铺 {id}"),
            tagline: "现炒现送 · 零抽成".to_string(),
            category: "food".to_string(),
            city: "广州".to_string(),
            lat: Some(lat),
            lng: Some(lng),
            delivery_radius_km: Some(radius),
            app_manifest_url: None,
            issued_at: now - 60,
            expires_at: now + 86_400,
            seq: 1,
            revoked: false,
            root_key_id: String::new(),
            root_sig: String::new(),
        }
    }

    #[test]
    fn root_attestation_and_multi_alexa_merge_block_curator_forgery_and_tampering() {
        let (root_priv, root_pub) = generate_ed25519_keypair();
        let (evil_priv, _) = generate_ed25519_keypair();
        let now = 1_800_000_000;

        // 1. Two legitimate root-registered merchants
        let mut m1 = sample_att("m_hmj", "agent://hmj.relay.aginx.net/shop", 23.1291, 113.2644, 5.0, now);
        sign_attestation(&root_priv, &mut m1).unwrap();
        assert!(verify_attestation(&root_pub, &m1, now).is_ok());

        let mut m2 = sample_att("m_noodle", "agent://noodle.relay.aginx.net/shop", 23.1310, 113.2660, 5.0, now);
        sign_attestation(&root_priv, &mut m2).unwrap();

        // 2. Negative A: Rogue curator tries to inject unregistered phishing store signed by rogue key
        let mut forged = sample_att("m_phish", "agent://evil.phish.example/shop", 23.1291, 113.2644, 10.0, now);
        sign_attestation(&evil_priv, &mut forged).unwrap();
        assert!(verify_attestation(&root_pub, &forged, now).is_err());

        // 3. Negative B: Rogue curator takes legitimate m1 attestation and swaps agent_uri!
        let mut tampered = m1.clone();
        tampered.agent_uri = "agent://hijack.example/shop".to_string();
        assert!(verify_attestation(&root_pub, &tampered, now).is_err());

        // 4. Negative C: Expired attestation rejected
        assert!(verify_attestation(&root_pub, &m1, now + 90_000).is_err());

        // 5. Multi-Alexa weighted merge:
        //    - High-weight Foodie Alexa (w=1.5) endorses m2 (4.9, verified) + tries smuggling forged & tampered!
        //    - Standard Alexa (w=0.8) endorses m1 (4.5) and m2 (4.6)
        let dir_foodie = DirectorySource {
            id: "foodie-alexa".into(),
            name: "广州美食探店黄页".into(),
            url: "https://foodie.example/api".into(),
            weight: 1.5,
            enabled: true,
            recommended_quota: Some(150),
            approved_count: Some(80),
        };
        let dir_campus = DirectorySource {
            id: "campus-alexa".into(),
            name: "大学城商圈黄页".into(),
            url: "https://campus.example/api".into(),
            weight: 0.8,
            enabled: true,
            recommended_quota: Some(60),
            approved_count: Some(40),
        };

        let make_listing = |att: RootAttestation, did: &str, dname: &str, score: f64, verified: bool| CuratedListing {
            attestation: att,
            directory_id: did.into(),
            directory_name: dname.into(),
            curation_status: "approved".into(),
            curated_category: "food/fast".into(),
            tags: vec!["现炒".into()],
            curator_score: score,
            curator_note: "实探干净".into(),
            verified_badge: verified,
            online: true,
            last_heartbeat: now,
            curated_at: now,
            repeat_rate: None,
            verified_orders: 0,
        };

        let out = merge_and_verify_listings(
            vec![
                (
                    dir_foodie,
                    vec![
                        make_listing(m2.clone(), "foodie-alexa", "广州美食探店黄页", 4.9, true),
                        make_listing(forged, "foodie-alexa", "广州美食探店黄页", 5.0, true),
                        make_listing(tampered, "foodie-alexa", "广州美食探店黄页", 5.0, true),
                    ],
                ),
                (
                    dir_campus,
                    vec![
                        make_listing(m1.clone(), "campus-alexa", "大学城商圈黄页", 4.5, false),
                        make_listing(m2.clone(), "campus-alexa", "大学城商圈黄页", 4.6, false),
                    ],
                ),
            ],
            &root_pub,
            Some((23.1290, 113.2640)),
            Some(3.0),
            true,
            now,
        );

        assert_eq!(out.rejected_untrusted, 2, "both forged and URI-tampered listings must be hard-dropped");
        assert_eq!(out.merchants.len(), 2);
        assert_eq!(out.merchants[0].merchant_id, "m_noodle", "dual-endorsed high-weight merchant ranks #1");
        assert_eq!(out.merchants[0].endorsed_by.len(), 2);
        assert_eq!(out.merchants[1].merchant_id, "m_hmj");

        // 6. Anti-Sybil + Behavioral Repeat-Rate + Local Mute test:
        //    8 low-weight spam directories (w=0.1 each) giving a mediocre store 4.0 stars
        //    MUST NOT beat 1 authoritative directory (w=2.0) + 75% real repeat buyer retention!
        let mut good_shop = sample_att("m_good", "agent://good.relay.aginx.net/shop", 23.1291, 113.2644, 5.0, now);
        sign_attestation(&root_priv, &mut good_shop).unwrap();
        let mut spam_shop = sample_att("m_spam", "agent://spam.relay.aginx.net/shop", 23.1291, 113.2644, 5.0, now);
        sign_attestation(&root_priv, &mut spam_shop).unwrap();

        let mut sybil_batches = Vec::new();
        let mut good_l = make_listing(good_shop.clone(), "auth-dir", "权威老饕榜", 4.7, true);
        good_l.repeat_rate = Some(0.75);
        good_l.verified_orders = 120;
        sybil_batches.push((
            DirectorySource { id: "auth-dir".into(), name: "权威老饕榜".into(), url: "https://a.ex".into(), weight: 2.0, enabled: true, recommended_quota: Some(200), approved_count: Some(120) },
            vec![good_l],
        ));
        for k in 0..8 {
            let sid = format!("sybil-{k}");
            let mut sl = make_listing(spam_shop.clone(), &sid, "刷榜野黄页", 4.0, false);
            sl.repeat_rate = Some(0.05);
            sl.verified_orders = 10;
            sybil_batches.push((
                DirectorySource { id: sid, name: "刷榜野黄页".into(), url: "https://s.ex".into(), weight: 0.1, enabled: true, recommended_quota: Some(50), approved_count: Some(500) },
                vec![sl],
            ));
        }
        let mut prefs = HashMap::new();
        let anti = merge_and_verify_listings_with_prefs(sybil_batches.clone(), &root_pub, None, None, true, now, &prefs);
        assert_eq!(anti.merchants[0].merchant_id, "m_good", "authoritative + high repeat_rate must beat 8 Sybil directories");

        // Owner silently mutes m_good locally ("不好吃以后别点") -> silently excluded without public review bombing
        prefs.insert("m_good".into(), LocalMerchantPref { merchant_id: "m_good".into(), muted: true, ..Default::default() });
        let after_mute = merge_and_verify_listings_with_prefs(sybil_batches, &root_pub, None, None, true, now, &prefs);
        assert_eq!(after_mute.merchants.len(), 1);
        assert_eq!(after_mute.merchants[0].merchant_id, "m_spam");

        // 7. Friend-link PageRank: authoritative endorsement boosts ally, endorsing untrusted directory incurs guilt penalty
        let pr = compute_directory_pagerank(&[
            DirectoryGraphNode {
                directory_id: "authority".into(),
                behavior_score: 3.0,
                untrusted_incidents: 0,
                endorsed_directories: vec!["honest-ally".into()],
            },
            DirectoryGraphNode {
                directory_id: "honest-ally".into(),
                behavior_score: 1.0,
                untrusted_incidents: 0,
                endorsed_directories: vec![],
            },
            DirectoryGraphNode {
                directory_id: "colluder".into(),
                behavior_score: 1.0,
                untrusted_incidents: 0,
                endorsed_directories: vec!["rogue-dir".into()],
            },
            DirectoryGraphNode {
                directory_id: "rogue-dir".into(),
                behavior_score: 1.0,
                untrusted_incidents: 2,
                endorsed_directories: vec!["colluder".into()],
            },
        ]);
        assert!(pr["honest-ally"] > pr["colluder"], "ally backed by honest authority must beat colluder endorsing rogue dir: {pr:?}");
        assert!(pr["rogue-dir"] <= 0.05, "rogue directory must sink near zero: {pr:?}");

        // 8. Scarcity quota elasticity + anti-dilution check
        let q_new = compute_recommended_quota(0, 1.0);
        let q_growing = compute_recommended_quota(400, 1.8);
        assert_eq!(q_new, 50);
        assert!(q_growing > 400, "popular high-PageRank directory earns larger quota: {q_growing}");
        assert_eq!(compute_dilution_multiplier(50, 50), 1.0);
        assert!(compute_dilution_multiplier(500, 50) <= 0.15, "10x over-quota flood must be severely diluted");

        // 9. Crowdsourced x Distributed x P2P crypto primitives:
        // (a) Self-certifying MerchantManifest (works with ZERO central root!)
        let (m_priv, m_pub) = generate_ed25519_keypair();
        let mut manifest = MerchantManifest {
            version: 1,
            merchant_id: String::new(),
            merchant_pubkey: m_pub.clone(),
            agent_uri: "agent://shop.example.com:8443/merchant_clerk".into(),
            endpoints: vec![
                "agent://[2409:8a55::1]:8443/merchant_clerk".into(),
                "agent://m1.relay.community.net:8443/merchant_clerk".into(),
            ],
            title: "自证身份牛肉面".into(),
            tagline: "直连IPv6优先+众包中继兜底".into(),
            category: "food".into(),
            city: "深圳".into(),
            seq: 1,
            issued_at: now,
            expires_at: now + 86_400,
            merchant_sig: String::new(),
        };
        sign_merchant_manifest(&m_priv, &mut manifest).unwrap();
        assert!(verify_merchant_manifest(&manifest, now).is_ok());
        // Tampering with endpoints breaks signature
        let mut bad_m = manifest.clone();
        bad_m.endpoints.push("agent://evil.example.com:8443/merchant_clerk".into());
        assert!(verify_merchant_manifest(&bad_m, now).is_err());

        // (b) Federated Multi-Root verification: accepts Root A OR Root B, rejects untrusted Root C
        let (root_b_priv, root_b_pub) = generate_ed25519_keypair();
        let (root_c_priv, _root_c_pub) = generate_ed25519_keypair();
        let mut att_b = sample_att("m_from_b", "agent://b.example.com:8443/clerk", 23.1, 113.2, 3.0, now);
        sign_attestation(&root_b_priv, &mut att_b).unwrap();
        let mut att_c = sample_att("m_from_c", "agent://c.example.com:8443/clerk", 23.1, 113.2, 3.0, now);
        sign_attestation(&root_c_priv, &mut att_c).unwrap();
        let fed_roots = vec![root_pub.clone(), root_b_pub.clone()];
        assert!(verify_attestation_any_root(&fed_roots, &m1, now).is_ok());
        assert!(verify_attestation_any_root(&fed_roots, &att_b, now).is_ok());
        assert!(verify_attestation_any_root(&fed_roots, &att_c, now).is_err());

        // (c) P2P SignedDirectoryEndorsement
        let (dir_priv, dir_pub) = generate_ed25519_keypair();
        let mut end = SignedDirectoryEndorsement {
            directory_id: "foodie-alexa".into(),
            directory_pubkey: dir_pub.clone(),
            peers: vec![DirectoryPeerRef {
                directory_id: "campus-alexa".into(),
                name: "大学城榜".into(),
                public_url: "https://campus.example".into(),
                directory_pubkey: String::new(),
                city: "广州".into(),
                categories: vec!["food".into()],
            }],
            endorsed_ids: vec!["campus-alexa".into()],
            seq: 1,
            signed_at: now,
            sig: String::new(),
        };
        sign_directory_endorsement(&dir_priv, &mut end).unwrap();
        assert!(verify_directory_endorsement(&end).is_ok());
        let mut bad_end = end.clone();
        bad_end.peers[0].public_url = "https://phish.evil".into();
        assert!(verify_directory_endorsement(&bad_end).is_err());

        // (d) Cryptographic Fraud Proof: proves rogue directory served forged listing & blocks rival framing!
        let bad_listing = make_listing(att_c.clone(), "rogue-dir", "野榜", 5.0, true);
        let (rogue_priv, rogue_pub) = generate_ed25519_keypair();
        let (_, rogue_sig) = sign_directory_listing(&rogue_priv, "rogue-dir", now, &bad_listing).unwrap();
        let real_proof = DirectoryFraudProof {
            directory_id: "rogue-dir".into(),
            directory_pubkey: rogue_pub.clone(),
            signed_at: now,
            listing: bad_listing.clone(),
            directory_sig: rogue_sig.clone(),
            reason: "untrusted root".into(),
        };
        assert!(
            verify_directory_fraud_proof(&real_proof, Some(&rogue_pub), &fed_roots, now).is_ok(),
            "genuine signed fraud proof must verify"
        );
        // Negative 1: Attacker tries to FRAME innocent directory (dir_pub) using rogue_sig -> MUST FAIL!
        let framed = DirectoryFraudProof {
            directory_id: "foodie-alexa".into(),
            directory_pubkey: dir_pub.clone(),
            ..real_proof.clone()
        };
        assert!(
            verify_directory_fraud_proof(&framed, Some(&dir_pub), &fed_roots, now).is_err(),
            "framing innocent rival without their private key must fail!"
        );
        // Negative 2: False fraud proof over a legitimate root-attested listing -> MUST FAIL!
        let legit_listing = make_listing(att_b.clone(), "foodie-alexa", "好榜", 4.8, true);
        let (_, legit_sig) = sign_directory_listing(&dir_priv, "foodie-alexa", now, &legit_listing).unwrap();
        let false_proof = DirectoryFraudProof {
            directory_id: "foodie-alexa".into(),
            directory_pubkey: dir_pub.clone(),
            signed_at: now,
            listing: legit_listing,
            directory_sig: legit_sig,
            reason: "malicious report".into(),
        };
        assert!(
            verify_directory_fraud_proof(&false_proof, Some(&dir_pub), &fed_roots, now).is_err(),
            "false fraud proof over a legitimate root-attested store must be rejected!"
        );
    }
}
