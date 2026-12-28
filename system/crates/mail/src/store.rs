//! Isolated mail account & pending outbox draft persistence under `/home/mail/`.
//!
//! Layout:
//! - `/home/mail/accounts/<id>/account.toml` — non-secret metadata + `SendPolicy`
//! - `/home/mail/accounts/<id>/.secret`      — `0600` authorization code (never exposed in JSON/logs)
//! - `/home/mail/drafts/<draft_id>.json`     — human-in-the-loop pending outbound drafts

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::providers::{AuthKind, SendPolicy};

pub fn mail_root(home: &Path) -> PathBuf {
    home.join("mail")
}

pub fn accounts_dir(home: &Path) -> PathBuf {
    mail_root(home).join("accounts")
}

pub fn drafts_dir(home: &Path) -> PathBuf {
    mail_root(home).join("drafts")
}

/// Non-secret persisted configuration for one authorized email account.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailAccount {
    pub id: String,
    pub provider: String,
    pub email: String,
    pub label: String,
    pub imap_host: String,
    pub imap_port: u16,
    pub smtp_host: String,
    pub smtp_port: u16,
    #[serde(default)]
    pub smtp_starttls: bool,
    /// Per-account proxy URL (e.g. `socks5h://127.0.0.1:8800` for Gmail; empty = direct).
    #[serde(default)]
    pub proxy: String,
    #[serde(default)]
    pub auth_kind: AuthKind,
    #[serde(default)]
    pub send_policy: SendPolicy,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub verified_at: u64,
}

/// Pending outbound email awaiting owner confirmation (when `send_policy == Confirm`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailDraft {
    pub id: String,
    pub account_id: String,
    pub account_email: String,
    pub to: String,
    #[serde(default)]
    pub cc: String,
    pub subject: String,
    pub body: String,
    #[serde(default)]
    pub in_reply_to: String,
    #[serde(default)]
    pub attachments: Vec<String>,
    #[serde(default)]
    pub requested_by: String,
    /// `"pending"` | `"sent"` | `"rejected"`
    pub status: String,
    pub created_at: u64,
    #[serde(default)]
    pub resolved_at: u64,
    #[serde(default)]
    pub error: String,
}

/// Sanitize an email address into a safe filesystem directory slug (`12345@qq.com` -> `12345-qq-com`).
pub fn account_slug(email: &str) -> Result<String> {
    let clean = email.trim().to_ascii_lowercase();
    let (local, domain) = clean
        .split_once('@')
        .ok_or_else(|| anyhow!("邮箱地址格式无效，缺少 @"))?;
    if local.is_empty() || domain.is_empty() || !domain.contains('.') {
        bail!("邮箱地址格式无效：{clean}");
    }
    if clean.contains("..") || clean.contains('/') || clean.contains('\\') || clean.contains('\0') {
        bail!("邮箱地址包含非法字符");
    }
    let slug: String = clean
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c
            } else {
                '-'
            }
        })
        .collect();
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        bail!("无法生成邮箱账号标识");
    }
    Ok(slug)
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

/// Normalize a user-supplied authorization code (strips spaces/dashes often copied from web pages).
pub fn normalize_auth_code(raw: &str) -> Result<String> {
    let clean: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.len() < 6 {
        bail!("授权码长度过短（QQ 邮箱通常为 16 位字母数字）");
    }
    if clean.bytes().any(|b| b < 0x20 || b == 0x7f) {
        bail!("授权码包含非法控制字符");
    }
    Ok(clean)
}

/// Parse an optional QR import payload:
/// - `baize-mail://qq?email=12345@qq.com&code=abcd...`
/// - `mailto:...` is rejected (no secret)
pub fn parse_mail_auth_qr(raw: &str) -> Option<(String, String, String)> {
    let s = raw.trim();
    let rest = s.strip_prefix("baize-mail://")?;
    let (provider, query) = rest.split_once('?')?;
    let mut email = String::new();
    let mut code = String::new();
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let val = baize_common::jianmu::percent_decode_query(v);
            match k {
                "email" | "user" => email = val,
                "code" | "auth_code" | "token" => code = val,
                _ => {}
            }
        }
    }
    if email.is_empty() || code.is_empty() {
        return None;
    }
    Some((provider.trim().to_ascii_lowercase(), email, code))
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
        fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn save_account(home: &Path, acc: &MailAccount, secret: Option<&str>) -> Result<()> {
    validate_id(&acc.id)?;
    let dir = accounts_dir(home).join(&acc.id);
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    let toml_str = toml::to_string_pretty(acc).context("serialize account.toml")?;
    write_file_mode(&dir.join("account.toml"), toml_str.as_bytes(), 0o600)?;
    if let Some(code) = secret {
        let clean = normalize_auth_code(code)?;
        write_file_mode(&dir.join(".secret"), clean.as_bytes(), 0o600)?;
    }
    Ok(())
}

pub fn load_account(home: &Path, id_or_email: &str) -> Result<MailAccount> {
    let q = id_or_email.trim();
    if q.is_empty() {
        let all = list_accounts(home);
        return all
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("尚未授权任何邮箱，请先在手机「邮箱」应用完成 QQ 邮箱授权"));
    }
    for acc in list_accounts(home) {
        if acc.id == q || acc.email.eq_ignore_ascii_case(q) || acc.label == q {
            return Ok(acc);
        }
    }
    bail!("未找到邮箱账号：{q}")
}

pub fn load_secret(home: &Path, account_id: &str) -> Result<String> {
    validate_id(account_id)?;
    let path = accounts_dir(home).join(account_id).join(".secret");
    let raw = fs::read_to_string(&path)
        .with_context(|| format!("读取邮箱授权凭证失败（账号 {account_id}）"))?;
    let trimmed = raw.trim().to_string();
    if trimmed.is_empty() {
        bail!("邮箱授权码为空，请重新授权");
    }
    Ok(trimmed)
}

pub fn list_accounts(home: &Path) -> Vec<MailAccount> {
    let dir = accounts_dir(home);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path().join("account.toml");
        if !p.is_file() {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&p)
            && let Ok(acc) = toml::from_str::<MailAccount>(&raw)
        {
            out.push(acc);
        }
    }
    out.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));
    out
}

pub fn remove_account(home: &Path, id_or_email: &str) -> Result<MailAccount> {
    let acc = load_account(home, id_or_email)?;
    let dir = accounts_dir(home).join(&acc.id);
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    Ok(acc)
}

pub fn update_send_policy(home: &Path, id_or_email: &str, policy: SendPolicy) -> Result<MailAccount> {
    let mut acc = load_account(home, id_or_email)?;
    acc.send_policy = policy;
    save_account(home, &acc, None)?;
    Ok(acc)
}

pub fn update_proxy(home: &Path, id_or_email: &str, raw_proxy: &str) -> Result<MailAccount> {
    let normalized = crate::tls::validate_proxy_url(raw_proxy)?;
    let mut acc = load_account(home, id_or_email)?;
    acc.proxy = normalized;
    save_account(home, &acc, None)?;
    Ok(acc)
}

pub fn create_draft(
    home: &Path,
    acc: &MailAccount,
    to: &str,
    cc: &str,
    subject: &str,
    body: &str,
    requested_by: &str,
) -> Result<MailDraft> {
    create_draft_full(home, acc, to, cc, subject, body, "", &[], requested_by)
}

#[allow(clippy::too_many_arguments)]
pub fn create_draft_full(
    home: &Path,
    acc: &MailAccount,
    to: &str,
    cc: &str,
    subject: &str,
    body: &str,
    in_reply_to: &str,
    attachments: &[String],
    requested_by: &str,
) -> Result<MailDraft> {
    let now = baize_common::jianmu::now_unix_secs();
    let seq = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_millis())
        .unwrap_or(0);
    let id = format!("draft_{now}_{seq:03}");
    let draft = MailDraft {
        id: id.clone(),
        account_id: acc.id.clone(),
        account_email: acc.email.clone(),
        to: to.trim().to_string(),
        cc: cc.trim().to_string(),
        subject: subject.trim().to_string(),
        body: body.to_string(),
        in_reply_to: in_reply_to.trim().to_string(),
        attachments: attachments.to_vec(),
        requested_by: requested_by.to_string(),
        status: "pending".to_string(),
        created_at: now,
        resolved_at: 0,
        error: String::new(),
    };
    save_draft(home, &draft)?;
    Ok(draft)
}

pub fn save_draft(home: &Path, draft: &MailDraft) -> Result<()> {
    validate_id(&draft.id)?;
    let path = drafts_dir(home).join(format!("{}.json", draft.id));
    let raw = serde_json::to_string_pretty(draft)?;
    write_file_mode(&path, raw.as_bytes(), 0o600)
}

pub fn load_draft(home: &Path, draft_id: &str) -> Result<MailDraft> {
    let id = validate_id(draft_id)?;
    let path = drafts_dir(home).join(format!("{id}.json"));
    let raw = fs::read_to_string(&path).with_context(|| format!("未找到待确认草稿：{id}"))?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn list_drafts(home: &Path, only_pending: bool) -> Vec<MailDraft> {
    let dir = drafts_dir(home);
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
            && let Ok(d) = serde_json::from_str::<MailDraft>(&raw)
            && (!only_pending || d.status == "pending")
        {
            out.push(d);
        }
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.created_at));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_secret_and_draft_roundtrip_and_negative_validation() {
        let dir = std::env::temp_dir().join(format!("baize-mail-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(account_slug("123456@QQ.COM").unwrap(), "123456-qq-com");
        assert!(account_slug("not-an-email").is_err());
        assert!(account_slug("../evil@qq.com").is_err());
        assert!(normalize_auth_code("123").is_err());
        assert_eq!(
            normalize_auth_code("abcd efgh ijkl mnop").unwrap(),
            "abcdefghijklmnop"
        );

        let acc = MailAccount {
            id: account_slug("123456@qq.com").unwrap(),
            provider: "qq".into(),
            email: "123456@qq.com".into(),
            label: "QQ 邮箱".into(),
            imap_host: "imap.qq.com".into(),
            imap_port: 993,
            smtp_host: "smtp.qq.com".into(),
            smtp_port: 465,
            smtp_starttls: false,
            proxy: String::new(),
            auth_kind: AuthKind::AuthCode,
            send_policy: SendPolicy::Confirm,
            created_at: 100,
            verified_at: 100,
        };
        save_account(&dir, &acc, Some("abcd efgh ijkl mnop")).unwrap();
        assert_eq!(load_secret(&dir, &acc.id).unwrap(), "abcdefghijklmnop");
        assert_eq!(list_accounts(&dir).len(), 1);

        let acc2 = update_send_policy(&dir, "123456@qq.com", SendPolicy::ReadOnly).unwrap();
        assert_eq!(acc2.send_policy, SendPolicy::ReadOnly);

        let d = create_draft(&dir, &acc2, "bob@qq.com", "", "测试", "正文", "baize").unwrap();
        assert_eq!(list_drafts(&dir, true).len(), 1);
        assert_eq!(load_draft(&dir, &d.id).unwrap().subject, "测试");

        let qr = parse_mail_auth_qr("baize-mail://qq?email=123%40qq.com&code=abcdefghijklmnop")
            .unwrap();
        assert_eq!(qr, ("qq".into(), "123@qq.com".into(), "abcdefghijklmnop".into()));
        assert!(parse_mail_auth_qr("https://example.com").is_none());

        remove_account(&dir, &acc.id).unwrap();
        assert!(list_accounts(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
