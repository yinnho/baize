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

/// Merge listings fetched from multiple Alexa curated directories:
/// 1. Hard-verifies every entry's `RootAttestation` locally against `root_pub_hex` (curators cannot
///    inject unregistered merchants or tamper with `agent_uri`).
/// 2. Keeps only `curation_status == "approved"`, applies optional geo/online filters.
/// 3. Deduplicates by `merchant_id`, keeping the highest-`seq` verified attestation and summing
///    `directory.weight * curator_score` across endorsing directories.
pub fn merge_and_verify_listings(
    batches: Vec<(DirectorySource, Vec<CuratedListing>)>,
    root_pub_hex: &str,
    user_geo: Option<(f64, f64)>,
    max_km: Option<f64>,
    only_online: bool,
    now_unix: i64,
) -> DirectoryMergeOutcome {
    let mut rejected_untrusted = 0usize;
    let mut filtered_out = 0usize;

    struct Acc {
        att: RootAttestation,
        online: bool,
        verified_badge: bool,
        category: String,
        score_sum: f64,
        tags: Vec<String>,
        endorsed_by: Vec<DirectoryEndorsement>,
        distance_km: Option<f64>,
    }

    let mut by_id: HashMap<String, Acc> = HashMap::new();

    for (src, listings) in batches {
        let dir_weight = src.weight.clamp(0.05, 10.0);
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
            let contrib = dir_weight * (score + if item.verified_badge { 0.5 } else { 0.0 });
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
                acc.score_sum += contrib;
                for t in item.tags {
                    if !acc.tags.contains(&t) && acc.tags.len() < 12 {
                        acc.tags.push(t);
                    }
                }
                if !acc
                    .endorsed_by
                    .iter()
                    .any(|e| e.directory_id == endorsement.directory_id)
                {
                    acc.endorsed_by.push(endorsement);
                }
            } else {
                by_id.insert(
                    mid,
                    Acc {
                        att: item.attestation,
                        online: item.online,
                        verified_badge: item.verified_badge,
                        category: eff_cat,
                        score_sum: contrib,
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
            let online_bonus = if acc.online { 1.0 } else { 0.0 };
            let dist_penalty = acc
                .distance_km
                .map(|d| (d * 0.15).min(2.0))
                .unwrap_or(0.0);
            let weighted_score = ((acc.score_sum + online_bonus - dist_penalty) * 100.0).round() / 100.0;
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
        };
        let dir_campus = DirectorySource {
            id: "campus-alexa".into(),
            name: "大学城商圈黄页".into(),
            url: "https://campus.example/api".into(),
            weight: 0.8,
            enabled: true,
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
    }
}
