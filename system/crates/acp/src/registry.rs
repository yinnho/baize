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
pub fn merge_and_verify_listings_with_prefs(
    batches: Vec<(DirectorySource, Vec<CuratedListing>)>,
    root_pub_hex: &str,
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
            // Cryptographic gate FIRST: unverified/forged entries are NEVER trusted
            if verify_attestation(root_pub_hex, &item.attestation, now_unix).is_err() {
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
    }
}
