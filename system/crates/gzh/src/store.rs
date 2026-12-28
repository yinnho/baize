//! Isolated multi-account storage for WeChat Official Accounts (公众号助手) under `/home/gzh/`.
//!
//! Layout:
//! - `/home/gzh/accounts/<appid>/account.toml` — non-secret metadata, persona, theme, proxy, policy
//! - `/home/gzh/accounts/<appid>/.secret`      — `0600` AppSecret (NEVER logged/exposed to agent)
//! - `/home/gzh/tokens/<appid>.json`           — `0600` cached `stable_token` (7000s TTL)
//! - `/home/gzh/publish_requests/<id>.json`    — human-confirmed publish queue when policy=confirm

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

pub fn gzh_root(home: &Path) -> PathBuf {
    home.join("gzh")
}

pub fn accounts_dir(home: &Path) -> PathBuf {
    gzh_root(home).join("accounts")
}

pub fn tokens_dir(home: &Path) -> PathBuf {
    gzh_root(home).join("tokens")
}

pub fn requests_dir(home: &Path) -> PathBuf {
    gzh_root(home).join("publish_requests")
}

/// Official Account type (`subscription` 订阅号 vs `service` 服务号).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AccountType {
    #[default]
    Subscription,
    Service,
}

impl AccountType {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "subscription" | "sub" | "订阅号" => Some(Self::Subscription),
            "service" | "svc" | "服务号" => Some(Self::Service),
            _ => None,
        }
    }

    pub fn zh_label(&self) -> &'static str {
        match self {
            Self::Subscription => "订阅号",
            Self::Service => "服务号",
        }
    }
}

/// Agent publish boundary per Official Account (default: `DraftOnly`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PublishPolicy {
    /// Agent writes/uploads to draft box only; owner publishes manually in app or mp.weixin.qq.com.
    #[default]
    DraftOnly,
    /// Agent may request publish, queuing a pending card for 1-tap owner approval in Phone GZH app.
    Confirm,
    /// Agent may directly call `freepublish/submit` (still subject to WeChat 48001 verification wall).
    Auto,
}

impl PublishPolicy {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "draft_only" | "draft-only" | "draft" | "仅草稿" => Some(Self::DraftOnly),
            "confirm" | "ask" | "需确认" => Some(Self::Confirm),
            "auto" | "direct" | "allow" | "允许直发" => Some(Self::Auto),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::DraftOnly => "draft_only",
            Self::Confirm => "confirm",
            Self::Auto => "auto",
        }
    }

    pub fn zh_label(&self) -> &'static str {
        match self {
            Self::DraftOnly => "仅落草稿箱",
            Self::Confirm => "发表需确认",
            Self::Auto => "允许直发",
        }
    }
}

/// Non-secret persisted configuration for one bound WeChat Official Account.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GzhAccount {
    /// Canonical directory key (normalized `appid`, e.g. `wxc8fbad41f075853c`).
    pub id: String,
    pub appid: String,
    pub nickname: String,
    #[serde(default)]
    pub account_type: AccountType,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_theme_color")]
    pub theme_color: String,
    /// Dedicated account persona / topic positioning / tone instructions for 白泽.
    #[serde(default)]
    pub persona: String,
    /// Optional fixed-IP proxy (e.g. `socks5h://127.0.0.1:8800`) to satisfy WeChat 40164 IP whitelist.
    #[serde(default)]
    pub proxy: String,
    #[serde(default)]
    pub publish_policy: PublishPolicy,
    #[serde(default)]
    pub default_cover_media_id: String,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub verified_at: u64,
}

fn default_theme_color() -> String {
    "#07c160".to_string()
}

/// Pending human-confirmed publish request (when `publish_policy == Confirm`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishRequest {
    pub id: String,
    pub account_id: String,
    pub account_name: String,
    pub media_id: String,
    pub title: String,
    #[serde(default)]
    pub requested_by: String,
    /// `"pending"` | `"published"` | `"rejected"` | `"failed"`
    pub status: String,
    #[serde(default)]
    pub publish_id: String,
    pub created_at: u64,
    #[serde(default)]
    pub resolved_at: u64,
    #[serde(default)]
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedToken {
    pub access_token: String,
    pub expires_at: u64,
}

pub fn validate_appid(raw: &str) -> Result<String> {
    let clean = raw.trim().to_string();
    if clean.len() < 8
        || clean.len() > 48
        || !clean.starts_with("wx")
        || !clean.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        bail!("公众号 AppID 格式无效（通常以 wx 开头，仅含字母数字）：{raw}");
    }
    Ok(clean)
}

pub fn normalize_secret(raw: &str) -> Result<String> {
    let clean: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.len() < 16 || clean.len() > 128 {
        bail!("公众号 AppSecret 长度异常（通常为 32 位字母数字）");
    }
    if clean.bytes().any(|b| b < 0x20 || b == 0x7f) {
        bail!("AppSecret 包含非法控制字符");
    }
    Ok(clean)
}

pub fn validate_id(id: &str) -> Result<&str> {
    let t = id.trim();
    if t.is_empty()
        || t.len() > 96
        || t.contains("..")
        || !t
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        bail!("非法标识：{id}");
    }
    Ok(t)
}

/// Parse QR payload for quick zero-typing Official Account onboarding:
/// `baize-gzh://add?appid=wx...&secret=...&name=AginxOS&type=subscription&verified=0`
pub struct GzhQrPayload {
    pub appid: String,
    pub secret: String,
    pub nickname: String,
    pub account_type: AccountType,
    pub verified: bool,
    pub author: String,
    pub proxy: String,
}

pub fn parse_gzh_auth_qr(raw: &str) -> Option<GzhQrPayload> {
    let s = raw.trim();
    let rest = s.strip_prefix("baize-gzh://")?;
    let (_, query) = rest.split_once('?')?;
    let mut appid = String::new();
    let mut secret = String::new();
    let mut nickname = String::new();
    let mut account_type = AccountType::Subscription;
    let mut verified = false;
    let mut author = String::new();
    let mut proxy = "relay".to_string();
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let val = baize_common::jianmu::percent_decode_query(v);
            match k {
                "appid" | "app_id" => appid = val,
                "secret" | "app_secret" => secret = val,
                "name" | "nickname" => nickname = val,
                "type" | "account_type" => {
                    if let Some(t) = AccountType::parse(&val) {
                        account_type = t;
                    }
                }
                "verified" => {
                    verified = matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes");
                }
                "author" => author = val,
                "proxy" => proxy = val,
                _ => {}
            }
        }
    }
    if appid.is_empty() || secret.is_empty() {
        return None;
    }
    Some(GzhQrPayload {
        appid,
        secret,
        nickname,
        account_type,
        verified,
        author,
        proxy,
    })
}

fn write_file_mode(path: &Path, content: &[u8], mode: u32) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, content)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(mode));
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn save_account(home: &Path, acc: &GzhAccount, secret: Option<&str>) -> Result<()> {
    validate_id(&acc.id)?;
    let dir = accounts_dir(home).join(&acc.id);
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    let toml_str = toml::to_string_pretty(acc)?;
    write_file_mode(&dir.join("account.toml"), toml_str.as_bytes(), 0o600)?;
    if let Some(raw) = secret {
        let clean = normalize_secret(raw)?;
        write_file_mode(&dir.join(".secret"), clean.as_bytes(), 0o600)?;
    }
    Ok(())
}

pub fn load_secret(home: &Path, account_id: &str) -> Result<String> {
    let id = validate_id(account_id)?;
    let p = accounts_dir(home).join(id).join(".secret");
    let raw = fs::read_to_string(&p)
        .with_context(|| format!("未找到公众号 AppSecret 凭证，请重新绑定：{id}"))?;
    normalize_secret(&raw)
}

pub fn list_accounts(home: &Path) -> Vec<GzhAccount> {
    let dir = accounts_dir(home);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path().join("account.toml");
        if let Ok(raw) = fs::read_to_string(&p)
            && let Ok(acc) = toml::from_str::<GzhAccount>(&raw)
        {
            out.push(acc);
        }
    }
    out.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
    out
}

/// Resolve an account by `appid`, `id`, or `nickname` (case-insensitive); empty selects first.
pub fn load_account(home: &Path, selector: &str) -> Result<GzhAccount> {
    let all = list_accounts(home);
    if all.is_empty() {
        bail!("尚未绑定任何公众号，请在手机「公众号助手」中添加 AppID 和 AppSecret");
    }
    let key = selector.trim();
    if key.is_empty() {
        return Ok(all.into_iter().next().unwrap());
    }
    let lower = key.to_ascii_lowercase();
    all.into_iter()
        .find(|a| {
            a.id.eq_ignore_ascii_case(key)
                || a.appid.eq_ignore_ascii_case(key)
                || a.nickname.to_ascii_lowercase() == lower
        })
        .ok_or_else(|| anyhow!("未找到公众号：{key}"))
}

pub fn remove_account(home: &Path, selector: &str) -> Result<GzhAccount> {
    let acc = load_account(home, selector)?;
    let dir = accounts_dir(home).join(&acc.id);
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    let _ = fs::remove_file(tokens_dir(home).join(format!("{}.json", acc.id)));
    Ok(acc)
}

pub fn update_publish_policy(
    home: &Path,
    selector: &str,
    policy: PublishPolicy,
) -> Result<GzhAccount> {
    let mut acc = load_account(home, selector)?;
    acc.publish_policy = policy;
    save_account(home, &acc, None)?;
    Ok(acc)
}

pub fn update_proxy(home: &Path, selector: &str, raw_proxy: &str) -> Result<GzhAccount> {
    let normalized = crate::http::validate_proxy_url(raw_proxy)?;
    let mut acc = load_account(home, selector)?;
    acc.proxy = normalized;
    save_account(home, &acc, None)?;
    Ok(acc)
}

#[allow(clippy::too_many_arguments)]
pub fn update_profile(
    home: &Path,
    selector: &str,
    nickname: Option<&str>,
    author: Option<&str>,
    theme_color: Option<&str>,
    persona: Option<&str>,
    verified: Option<bool>,
    account_type: Option<AccountType>,
    default_cover_media_id: Option<&str>,
) -> Result<GzhAccount> {
    let mut acc = load_account(home, selector)?;
    if let Some(n) = nickname
        && !n.trim().is_empty()
    {
        acc.nickname = n.trim().to_string();
    }
    if let Some(a) = author {
        acc.author = a.trim().to_string();
    }
    if let Some(c) = theme_color
        && !c.trim().is_empty()
    {
        acc.theme_color = c.trim().to_string();
    }
    if let Some(p) = persona {
        acc.persona = p.trim().to_string();
    }
    if let Some(v) = verified {
        acc.verified = v;
    }
    if let Some(t) = account_type {
        acc.account_type = t;
    }
    if let Some(cid) = default_cover_media_id {
        acc.default_cover_media_id = cid.trim().to_string();
    }
    save_account(home, &acc, None)?;
    Ok(acc)
}

pub fn load_cached_token(home: &Path, account_id: &str) -> Option<String> {
    let id = validate_id(account_id).ok()?;
    let raw = fs::read_to_string(tokens_dir(home).join(format!("{id}.json"))).ok()?;
    let tok: CachedToken = serde_json::from_str(&raw).ok()?;
    let now = baize_common::jianmu::now_unix_secs();
    if tok.expires_at > now + 120 && !tok.access_token.is_empty() {
        Some(tok.access_token)
    } else {
        None
    }
}

pub fn save_cached_token(home: &Path, account_id: &str, token: &str, expires_in: u64) -> Result<()> {
    let id = validate_id(account_id)?;
    let now = baize_common::jianmu::now_unix_secs();
    let ttl = expires_in.saturating_sub(180).max(60);
    let ct = CachedToken {
        access_token: token.to_string(),
        expires_at: now + ttl,
    };
    let raw = serde_json::to_string(&ct)?;
    write_file_mode(&tokens_dir(home).join(format!("{id}.json")), raw.as_bytes(), 0o600)
}

pub fn clear_cached_token(home: &Path, account_id: &str) {
    if let Ok(id) = validate_id(account_id) {
        let _ = fs::remove_file(tokens_dir(home).join(format!("{id}.json")));
    }
}

pub fn create_publish_request(
    home: &Path,
    acc: &GzhAccount,
    media_id: &str,
    title: &str,
    requested_by: &str,
) -> Result<PublishRequest> {
    let now = baize_common::jianmu::now_unix_secs();
    let seq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_millis())
        .unwrap_or(0);
    let id = format!("pub_{now}_{seq:03}");
    let req = PublishRequest {
        id: id.clone(),
        account_id: acc.id.clone(),
        account_name: acc.nickname.clone(),
        media_id: media_id.trim().to_string(),
        title: title.trim().to_string(),
        requested_by: requested_by.to_string(),
        status: "pending".to_string(),
        publish_id: String::new(),
        created_at: now,
        resolved_at: 0,
        error: String::new(),
    };
    save_publish_request(home, &req)?;
    Ok(req)
}

pub fn save_publish_request(home: &Path, req: &PublishRequest) -> Result<()> {
    validate_id(&req.id)?;
    let path = requests_dir(home).join(format!("{}.json", req.id));
    let raw = serde_json::to_string_pretty(req)?;
    write_file_mode(&path, raw.as_bytes(), 0o600)
}

pub fn load_publish_request(home: &Path, req_id: &str) -> Result<PublishRequest> {
    let id = validate_id(req_id)?;
    let path = requests_dir(home).join(format!("{id}.json"));
    let raw = fs::read_to_string(&path).with_context(|| format!("未找到待确认发布请求：{id}"))?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn list_publish_requests(home: &Path, only_pending: bool) -> Vec<PublishRequest> {
    let dir = requests_dir(home);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&p)
            && let Ok(r) = serde_json::from_str::<PublishRequest>(&raw)
            && (!only_pending || r.status == "pending")
        {
            out.push(r);
        }
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.created_at));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_account_crud_secret_isolation_and_qr_parse() {
        let dir = std::env::temp_dir().join(format!("baize-gzh-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        assert!(validate_appid("bad-id").is_err());
        assert_eq!(validate_appid("wx1234567890abcdef").unwrap(), "wx1234567890abcdef");
        assert!(normalize_secret("short").is_err());

        let acc1 = GzhAccount {
            id: "wx1111111111111111".into(),
            appid: "wx1111111111111111".into(),
            nickname: "AginxOS 技术号".into(),
            account_type: AccountType::Subscription,
            verified: false,
            author: "白泽".into(),
            theme_color: "#07c160".into(),
            persona: "硬核 Agent OS 技术解读".into(),
            proxy: String::new(),
            publish_policy: PublishPolicy::DraftOnly,
            default_cover_media_id: String::new(),
            created_at: 100,
            verified_at: 100,
        };
        let acc2 = GzhAccount {
            id: "wx2222222222222222".into(),
            appid: "wx2222222222222222".into(),
            nickname: "星象周报".into(),
            account_type: AccountType::Service,
            verified: true,
            author: "星象君".into(),
            theme_color: "#2563eb".into(),
            persona: "每周一十二星座运势小绿书".into(),
            proxy: "socks5h://127.0.0.1:8800".into(),
            publish_policy: PublishPolicy::Confirm,
            default_cover_media_id: String::new(),
            created_at: 200,
            verified_at: 200,
        };
        save_account(&dir, &acc1, Some("sec11111111111111111111111111111")).unwrap();
        save_account(&dir, &acc2, Some("sec22222222222222222222222222222")).unwrap();

        assert_eq!(list_accounts(&dir).len(), 2);
        // Lookup by nickname, appid, or default (empty)
        assert_eq!(load_account(&dir, "星象周报").unwrap().appid, "wx2222222222222222");
        assert_eq!(load_account(&dir, "").unwrap().appid, "wx1111111111111111");
        assert_eq!(
            load_secret(&dir, "wx2222222222222222").unwrap(),
            "sec22222222222222222222222222222"
        );

        let qr = parse_gzh_auth_qr(
            "baize-gzh://add?appid=wx3333333333333333&secret=sec33333333333333333333333333333&name=%E6%B5%8B%E8%AF%95%E5%8F%B7&type=service&verified=1",
        )
        .unwrap();
        assert_eq!(qr.appid, "wx3333333333333333");
        assert_eq!(qr.nickname, "测试号");
        assert_eq!(qr.account_type, AccountType::Service);
        assert!(qr.verified);
        assert!(parse_gzh_auth_qr("https://mp.weixin.qq.com").is_none());

        remove_account(&dir, "wx1111111111111111").unwrap();
        assert_eq!(list_accounts(&dir).len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
