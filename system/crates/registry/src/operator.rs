//! Standalone Seed Operator service (`baize-registry operator`).
//!
//! Enables **ANY** Baize device (personal Pixel phone, mini ARM box, or dedicated cluster node)
//! to act as a self-hosted Baize Seed Operator WITHOUT needing to host a curated Directory:
//! - Serves `GET /join` dynamic WeChat iLink QR onboarding (reusing `ConciergeJoinService`)
//! - Auto-seeds `<weixin_dir>/channel.toml` with `concierge_mode = true` and optional operator-chosen
//!   `max_sessions` (0 = unlimited) & `daily_turns_limit` (0 = unlimited)
//! - Admin-gated (`X-Operator-Token`) user roster (`GET /api/v1/operator/users`), guest revocation
//!   (`POST /api/v1/operator/users/revoke`), and "number-portability" single-guest seed export
//!   (`GET /api/v1/operator/export?user=<uid>`) so guests who graduate to their own Baize phone
//!   can migrate their preferences & favorite merchants cleanly and become the next seed!

use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::concierge::{ConciergeJoinService, WeixinSessionFile};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperatorConfig {
    pub operator_id: String,
    pub brand_name: String,
    #[serde(default)]
    pub welcome_note: String,
    /// Optional cap on active iLink sessions on this node (0 = unlimited).
    #[serde(default)]
    pub max_sessions: usize,
    /// Optional per-guest daily turn quota (0 = unlimited).
    #[serde(default)]
    pub daily_turns_limit: usize,
    /// Optional overflow `/join` URL on a peer Baize node when `max_sessions` is reached.
    #[serde(default)]
    pub overflow_join_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct OperatorService {
    pub config: OperatorConfig,
    pub home_dir: PathBuf,
    pub admin_token: String,
    pub concierge: ConciergeJoinService,
}

/// Deterministic per-guest directory slug matching `aginx-agent`'s `concierge_user_slug`
/// for conversation `"concierge:<sender_id>"`.
pub fn guest_prefs_slug(sender_id: &str) -> String {
    let conv = format!("concierge:{}", sender_id.trim());
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for &b in conv.as_bytes() {
        h1 ^= b as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 = h2.wrapping_mul(0x100000001b3);
        h2 ^= b as u64;
    }
    format!("u_{h1:016x}{h2:08x}")
}

fn constant_time_eq(a: &str, b: &str) -> bool {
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

impl OperatorService {
    pub fn open(
        home_dir: PathBuf,
        weixin_dir: PathBuf,
        config: OperatorConfig,
        admin_token: String,
        ilink_api_base: String,
    ) -> Result<Self> {
        if config.operator_id.trim().is_empty() {
            bail!("operator_id 不能为空");
        }
        let brand = if config.brand_name.trim().is_empty() {
            config.operator_id.clone()
        } else {
            config.brand_name.clone()
        };
        let concierge = ConciergeJoinService::new_with_options(
            config.operator_id.clone(),
            brand.clone(),
            weixin_dir,
            config.max_sessions,
            config.daily_turns_limit,
            config.overflow_join_url.clone(),
            ilink_api_base,
        );
        let svc = Self {
            config: OperatorConfig {
                brand_name: brand,
                ..config
            },
            home_dir,
            admin_token,
            concierge,
        };
        svc.ensure_operator_files();
        Ok(svc)
    }

    fn ensure_operator_files(&self) {
        // Seed/update daily_turns_limit in weixin channel.toml if freshly created
        let ch_toml = self.concierge.weixin_dir.join("channel.toml");
        if let Ok(raw) = std::fs::read_to_string(&ch_toml)
            && !raw.contains("daily_turns_limit")
            && self.config.daily_turns_limit > 0
        {
            let updated = format!(
                "{}\ndaily_turns_limit = {}\n",
                raw.trim_end(),
                self.config.daily_turns_limit
            );
            let _ = std::fs::write(&ch_toml, updated);
        }

        // Seed /home/operator/operator.toml (non-destructive if operator edited it)
        let op_dir = self.home_dir.join("operator");
        if std::fs::create_dir_all(&op_dir).is_ok() {
            let op_toml = op_dir.join("operator.toml");
            if !op_toml.exists() {
                let body = format!(
                    "operator_id = \"{}\"\nbrand_name = \"{}\"\nwelcome_note = \"{}\"\nmax_sessions = {}\ndaily_turns_limit = {}\n",
                    self.config.operator_id.replace('"', ""),
                    self.config.brand_name.replace('"', ""),
                    self.config.welcome_note.replace('"', ""),
                    self.config.max_sessions,
                    self.config.daily_turns_limit,
                );
                let _ = std::fs::write(&op_toml, body);
            }
        }

        // Seed /home/directory/CONCIERGE.md so directory_concierge greets guests with operator's brand
        let dir_root = self.home_dir.join("directory");
        if std::fs::create_dir_all(&dir_root).is_ok() {
            let md = dir_root.join("CONCIERGE.md");
            if !md.exists() {
                let note = if self.config.welcome_note.trim().is_empty() {
                    format!(
                        "本白泽由种子运营商「{}」提供托管服务，直连根注册局验签商号，零平台抽成，按微信用户严格隔离。",
                        self.config.brand_name
                    )
                } else {
                    self.config.welcome_note.clone()
                };
                let _ = std::fs::write(&md, note);
            }
        }
    }

    pub fn verify_admin(&self, provided: Option<&str>) -> Result<()> {
        if self.admin_token.trim().is_empty() {
            bail!("operator admin token not configured");
        }
        match provided {
            Some(t) if constant_time_eq(t.trim(), self.admin_token.trim()) => Ok(()),
            _ => bail!("invalid X-Operator-Token"),
        }
    }

    pub fn public_info(&self) -> Value {
        json!({
            "ok": true,
            "kind": "operator",
            "operatorId": self.config.operator_id,
            "brandName": self.config.brand_name,
            "activeSessions": self.concierge.count_active_sessions(),
            "maxSessions": self.config.max_sessions,
            "dailyTurnsLimit": self.config.daily_turns_limit,
            "joinPath": "/join",
        })
    }

    /// List hosted iLink guest sessions (metadata + daily usage ONLY; zero private chat leak).
    pub fn list_users(&self) -> Vec<Value> {
        let now = Utc::now().timestamp();
        let today = Utc::now().format("%Y-%m-%d").to_string();
        let Ok(rd) = std::fs::read_dir(self.concierge.weixin_dir.join("senders")) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for entry in rd.flatten() {
            let slug = entry.file_name().to_string_lossy().to_string();
            let p = entry.path().join("session.json");
            let Ok(raw) = std::fs::read_to_string(&p) else {
                continue;
            };
            let Ok(sf) = serde_json::from_str::<WeixinSessionFile>(&raw) else {
                continue;
            };
            if sf.channel != "weixin" {
                continue;
            }
            // Only list operator concierge guest sessions (never expose owner's private session!)
            if sf.bind_agent.as_deref() != Some("directory_concierge") {
                continue;
            }
            let uid = sf.user_id.as_deref().unwrap_or(&slug);
            let today_turns = read_guest_today_turns(&self.home_dir, uid, &today);
            out.push(json!({
                "slug": slug,
                "userId": uid,
                "active": sf.expires_at > now,
                "expiresAt": sf.expires_at,
                "todayTurns": today_turns,
                "dailyTurnsLimit": self.config.daily_turns_limit,
            }));
        }
        out.sort_by(|a, b| a["slug"].as_str().cmp(&b["slug"].as_str()));
        out
    }

    /// Revoke/kick a hosted guest's iLink session cleanly (never touches owner's session!).
    pub fn revoke_user(&self, user_or_slug: &str) -> Result<bool> {
        let target = user_or_slug.trim();
        if target.is_empty() || target.contains('/') || target.contains("..") {
            bail!("invalid user identifier");
        }
        let senders_dir = self.concierge.weixin_dir.join("senders");
        let Ok(rd) = std::fs::read_dir(&senders_dir) else {
            return Ok(false);
        };
        for entry in rd.flatten() {
            let slug = entry.file_name().to_string_lossy().to_string();
            let p = entry.path().join("session.json");
            let Ok(raw) = std::fs::read_to_string(&p) else {
                continue;
            };
            let Ok(sf) = serde_json::from_str::<WeixinSessionFile>(&raw) else {
                continue;
            };
            // Hard guard: NEVER allow operator revoke endpoint to delete the device owner's session!
            if sf.bind_agent.as_deref() != Some("directory_concierge") {
                continue;
            }
            let matches = slug == target || sf.user_id.as_deref() == Some(target);
            if matches {
                let _ = std::fs::remove_file(&p);
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Portable "number-portability" seed export (`baize.seed.export.v1`):
    /// exports ONLY one guest's isolated preferences + public directory sources (zero owner data,
    /// zero other guests' data) so they can migrate seamlessly onto their own new Baize phone!
    pub fn export_guest_seed(&self, user_id: &str) -> Result<Value> {
        let uid = user_id.trim();
        if uid.is_empty() {
            bail!("user 参数不能为空");
        }
        let slug = guest_prefs_slug(uid);
        let prefs_path = self
            .home_dir
            .join("directory")
            .join("users")
            .join(&slug)
            .join("prefs.json");
        let prefs: Value = std::fs::read_to_string(&prefs_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| json!({}));

        // Public subscribed directories (stripped of any private tokens)
        let dir_cfg_path = {
            let d1 = self.home_dir.join("directory").join("directories.json");
            if d1.is_file() {
                d1
            } else {
                self.home_dir.join("jianmu").join("directories.json")
            }
        };
        let dirs: Value = std::fs::read_to_string(&dir_cfg_path)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .map(|v| {
                json!({
                    "rootUrl": v.get("rootUrl"),
                    "rootPubkey": v.get("rootPubkey"),
                    "directories": v.get("directories").cloned().unwrap_or_else(|| json!([])),
                })
            })
            .unwrap_or_else(|| json!({}));

        Ok(json!({
            "spec": "baize.seed.export.v1",
            "exportedAt": Utc::now().timestamp(),
            "fromOperatorId": self.config.operator_id,
            "fromBrandName": self.config.brand_name,
            "guestSlug": slug,
            "merchantPreferences": prefs,
            "directories": dirs,
            "note": "仅包含您本人在本运营商节点上的商号偏好与公开黄页源；导入您的新白泽手机即可无缝继承并成为下一颗种子。",
        }))
    }
}

fn read_guest_today_turns(home_dir: &Path, uid: &str, today: &str) -> usize {
    let slug = guest_prefs_slug(uid);
    let qp = home_dir
        .join("directory")
        .join("users")
        .join(slug)
        .join("quota.json");
    let Ok(raw) = std::fs::read_to_string(qp) else {
        return 0;
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return 0;
    };
    if v.get("date").and_then(|x| x.as_str()) == Some(today) {
        v.get("turns").and_then(|x| x.as_u64()).unwrap_or(0) as usize
    } else {
        0
    }
}

/// Parse optional `/home/operator/operator.toml` overrides.
pub fn load_operator_config_file(path: &Path) -> Result<OperatorConfig> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| anyhow!("读取 {} 失败: {e}", path.display()))?;
    let mut cfg = OperatorConfig {
        operator_id: String::new(),
        brand_name: String::new(),
        welcome_note: String::new(),
        max_sessions: 0,
        daily_turns_limit: 0,
        overflow_join_url: None,
    };
    for line in raw.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            let key = k.trim();
            let val = v.trim().trim_matches('"');
            match key {
                "operator_id" => cfg.operator_id = val.to_string(),
                "brand_name" => cfg.brand_name = val.to_string(),
                "welcome_note" => cfg.welcome_note = val.to_string(),
                "max_sessions" => cfg.max_sessions = val.parse().unwrap_or(0),
                "daily_turns_limit" => cfg.daily_turns_limit = val.parse().unwrap_or(0),
                _ => {}
            }
        }
    }
    Ok(cfg)
}

/// One-click "number-portability" seed import (`baize-registry import-seed`) on a new personal Baize device:
/// cleanly merges `merchantPreferences` into `<home>/jianmu/merchant_prefs.json` and `directories`
/// into `<home>/jianmu/directories.json` without clobbering existing entries (fixes P1-2!).
pub fn import_guest_seed_file(home_dir: &Path, bundle_path: &Path) -> Result<Value> {
    let raw = std::fs::read_to_string(bundle_path)
        .map_err(|e| anyhow!("读取迁移包 {} 失败: {e}", bundle_path.display()))?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| anyhow!("迁移包 JSON 解析失败: {e}"))?;
    let bundle = v.get("bundle").unwrap_or(&v);
    if bundle.get("spec").and_then(|x| x.as_str()) != Some("baize.seed.export.v1") {
        bail!("不支持的迁移包格式（需要 spec = \"baize.seed.export.v1\"）");
    }

    let jm_dir = home_dir.join("jianmu");
    std::fs::create_dir_all(&jm_dir)?;

    // 1. Merge merchantPreferences into /home/jianmu/merchant_prefs.json
    let prefs_path = jm_dir.join("merchant_prefs.json");
    let mut existing_prefs: serde_json::Map<String, Value> = std::fs::read_to_string(&prefs_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut prefs_added = 0usize;
    if let Some(obj) = bundle.get("merchantPreferences").and_then(|x| x.as_object()) {
        for (k, val) in obj {
            if !existing_prefs.contains_key(k) {
                existing_prefs.insert(k.clone(), val.clone());
                prefs_added += 1;
            }
        }
    }
    let tmp_p = prefs_path.with_extension("json.tmp");
    std::fs::write(&tmp_p, serde_json::to_string_pretty(&existing_prefs)?)?;
    std::fs::rename(&tmp_p, &prefs_path)?;

    // 2. Merge directories & rootPubkey into /home/jianmu/directories.json
    let dirs_path = jm_dir.join("directories.json");
    let mut dirs_added = 0usize;
    if let Some(dobj) = bundle.get("directories").and_then(|x| x.as_object())
        && !dobj.is_empty()
    {
        let mut target: Value = std::fs::read_to_string(&dirs_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| json!({ "directories": [] }));
        if target.get("rootPubkey").and_then(|x| x.as_str()).unwrap_or("").is_empty()
            && let Some(rpk) = dobj.get("rootPubkey")
        {
            target["rootPubkey"] = rpk.clone();
        }
        if target.get("rootUrl").is_none()
            && let Some(ru) = dobj.get("rootUrl")
        {
            target["rootUrl"] = ru.clone();
        }
        if let Some(src_arr) = dobj.get("directories").and_then(|x| x.as_array()) {
            let dst_arr = target
                .as_object_mut()
                .unwrap()
                .entry("directories")
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .unwrap();
            for item in src_arr {
                let id = item.get("id").and_then(|x| x.as_str()).unwrap_or("");
                if !id.is_empty()
                    && !dst_arr
                        .iter()
                        .any(|e| e.get("id").and_then(|x| x.as_str()) == Some(id))
                {
                    dst_arr.push(item.clone());
                    dirs_added += 1;
                }
            }
        }
        let tmp_d = dirs_path.with_extension("json.tmp");
        std::fs::write(&tmp_d, serde_json::to_string_pretty(&target)?)?;
        std::fs::rename(&tmp_d, &dirs_path)?;
    }

    Ok(json!({
        "ok": true,
        "spec": "baize.seed.export.v1",
        "homeDir": home_dir.display().to_string(),
        "prefsImported": prefs_added,
        "directoriesImported": dirs_added,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn standalone_operator_protects_owner_session_and_exports_isolated_guest_seed() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().to_path_buf();
        let wx_dir = home.join("channels/weixin");

        let svc = OperatorService::open(
            home.clone(),
            wx_dir.clone(),
            OperatorConfig {
                operator_id: "geek-seed-01".into(),
                brand_name: "极客种子白泽站".into(),
                welcome_note: "亲友邻里扫码即用".into(),
                max_sessions: 0,
                daily_turns_limit: 30,
                overflow_join_url: None,
            },
            "op_admin_tok".into(),
            crate::concierge::DEFAULT_ILINK_API_BASE.into(),
        )
        .unwrap();

        // Channel config seeded with concierge_mode + daily_turns_limit
        let ch = std::fs::read_to_string(wx_dir.join("channel.toml")).unwrap();
        assert!(ch.contains("concierge_mode = true"));
        assert!(ch.contains("daily_turns_limit = 30"));

        // Write BOTH an owner session (bind_agent=None) and a hosted guest session (bind_agent=directory_concierge)
        std::fs::create_dir_all(wx_dir.join("senders/owner_wx")).unwrap();
        let owner_sf = WeixinSessionFile {
            channel: "weixin".into(),
            sender_key: "openid".into(),
            bot_id: "owner".into(),
            bot_token: "tok_owner".into(),
            baseurl: crate::concierge::DEFAULT_ILINK_API_BASE.into(),
            ilink_bot_id: "b_owner@im.bot".into(),
            user_id: Some("owner_wx".into()),
            expires_at: Utc::now().timestamp() + 3600,
            bind_agent: None,
            context_tokens: HashMap::new(),
        };
        std::fs::write(
            wx_dir.join("senders/owner_wx/session.json"),
            serde_json::to_string_pretty(&owner_sf).unwrap(),
        )
        .unwrap();

        std::fs::create_dir_all(wx_dir.join("senders/guest_a")).unwrap();
        let guest_sf = WeixinSessionFile {
            bot_id: "concierge_guest_a".into(),
            bot_token: "tok_guest".into(),
            user_id: Some("guest_a".into()),
            bind_agent: Some("directory_concierge".into()),
            ..owner_sf
        };
        std::fs::write(
            wx_dir.join("senders/guest_a/session.json"),
            serde_json::to_string_pretty(&guest_sf).unwrap(),
        )
        .unwrap();

        // Positive: list_users shows ONLY hosted concierge guests, NEVER owner session
        let users = svc.list_users();
        assert_eq!(users.len(), 1);
        assert_eq!(users[0]["userId"], "guest_a");

        // Negative: revoking owner_wx MUST NOT delete owner's session!
        assert!(!svc.revoke_user("owner_wx").unwrap());
        assert!(wx_dir.join("senders/owner_wx/session.json").is_file());

        // Seed portability export contains ONLY guest_a's isolated prefs (never owner MEMORY.md!)
        std::fs::write(home.join("MEMORY.md"), "OWNER_PRIVATE_OTP_SECRET").unwrap();
        let gslug = guest_prefs_slug("guest_a");
        std::fs::create_dir_all(home.join("directory/users").join(&gslug)).unwrap();
        std::fs::write(
            home.join("directory/users").join(&gslug).join("prefs.json"),
            r#"{"m_noodle":{"merchantId":"m_noodle","repeatCount":4,"preferred":true}}"#,
        )
        .unwrap();
        let bundle = svc.export_guest_seed("guest_a").unwrap();
        let txt = serde_json::to_string(&bundle).unwrap();
        assert!(txt.contains("baize.seed.export.v1") && txt.contains("m_noodle"));
        assert!(!txt.contains("OWNER_PRIVATE_OTP_SECRET"));

        // Positive: revoking guest_a cleanly deletes guest_a's session.json
        assert!(svc.revoke_user("guest_a").unwrap());
        assert!(!wx_dir.join("senders/guest_a/session.json").is_file());
    }
}
