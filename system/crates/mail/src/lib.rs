//! `aginx-mail` — Pure-Rust extensible email authorization (QQ Mail first-class preset),
//! IMAP/SMTP TLS client, and human-confirmed outbound drafts for `baize`.

pub mod imap;
pub mod mime;
pub mod providers;
pub mod smtp;
pub mod store;
pub mod tls;

use std::path::Path;

use anyhow::{bail, Result};
use serde::Serialize;

use crate::imap::{fetch_inbox_headers, read_imap_message, search_inbox_headers, verify_imap, MailHeader};
use crate::mime::{load_outbound_attachments, save_attachment_to_files, MailAttachmentMeta};
use crate::providers::{detect_provider_for_email, find_provider, AuthKind, SendPolicy};
use crate::smtp::{send_smtp_with_options, verify_smtp};
use crate::store::{
    account_slug, create_draft_full, list_accounts, list_drafts, load_account, load_draft,
    load_secret, normalize_auth_code, save_account, save_draft, MailAccount, MailDraft,
};

#[derive(Debug, Clone)]
pub struct AuthRequest {
    pub provider: String,
    pub email: String,
    pub auth_code: String,
    pub label: String,
    pub imap_host: String,
    pub imap_port: u16,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_starttls: bool,
    pub proxy: String,
    pub send_policy: SendPolicy,
    pub skip_verify: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VerifyReport {
    pub account: MailAccount,
    pub imap_ok: bool,
    pub smtp_ok: bool,
    pub inbox_count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct MailReadView {
    pub account_id: String,
    pub uid: u32,
    pub from: String,
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub date: String,
    pub message_id: String,
    pub body: String,
    pub attachments: Vec<MailAttachmentMeta>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SendOutcome {
    Sent {
        account_id: String,
        from: String,
        to: String,
        subject: String,
    },
    PendingConfirmation {
        draft: Box<MailDraft>,
        message: String,
    },
}

/// Authorize a new (or update an existing) email account, verifying BOTH IMAP + SMTP TLS auth
/// before persisting credentials to `0600` `/home/mail/accounts/<id>/.secret`.
pub fn authorize_account(home: &Path, req: AuthRequest) -> Result<VerifyReport> {
    let email = req.email.trim().to_string();
    let id = account_slug(&email)?;
    let code = normalize_auth_code(&req.auth_code)?;

    let preset = if req.provider.trim().is_empty() {
        detect_provider_for_email(&email)
    } else {
        find_provider(&req.provider).unwrap_or_else(|| detect_provider_for_email(&email))
    };

    let imap_host = if req.imap_host.trim().is_empty() {
        preset.imap_host.to_string()
    } else {
        req.imap_host.trim().to_string()
    };
    let imap_port = if req.imap_port == 0 {
        preset.imap_port
    } else {
        req.imap_port
    };
    let smtp_host = if req.smtp_host.trim().is_empty() {
        preset.smtp_host.to_string()
    } else {
        req.smtp_host.trim().to_string()
    };
    let smtp_port = if req.smtp_port == 0 {
        preset.smtp_port
    } else {
        req.smtp_port
    };
    let smtp_starttls = if req.smtp_host.trim().is_empty() {
        preset.smtp_starttls
    } else {
        req.smtp_starttls
    };
    let proxy = if req.proxy.trim().is_empty() {
        preset.default_proxy.to_string()
    } else {
        tls::validate_proxy_url(&req.proxy)?
    };
    if imap_host.is_empty() || smtp_host.is_empty() {
        bail!("自定义邮箱请填写完整的 IMAP 与 SMTP 服务器地址");
    }

    let inbox_count = if req.skip_verify {
        0
    } else {
        let cnt = verify_imap(&imap_host, imap_port, &proxy, &email, &code)?;
        verify_smtp(&smtp_host, smtp_port, smtp_starttls, &proxy, &email, &code)?;
        cnt
    };

    let now = baize_common::jianmu::now_unix_secs();
    let label = if req.label.trim().is_empty() {
        preset.name.to_string()
    } else {
        req.label.trim().to_string()
    };
    let acc = MailAccount {
        id,
        provider: preset.id.to_string(),
        email,
        label,
        imap_host,
        imap_port,
        smtp_host,
        smtp_port,
        smtp_starttls,
        proxy,
        auth_kind: AuthKind::AuthCode,
        send_policy: req.send_policy,
        created_at: now,
        verified_at: if req.skip_verify { 0 } else { now },
    };
    save_account(home, &acc, Some(&code))?;
    Ok(VerifyReport {
        account: acc,
        imap_ok: !req.skip_verify,
        smtp_ok: !req.skip_verify,
        inbox_count,
    })
}

pub fn verify_existing_account(home: &Path, id_or_email: &str) -> Result<VerifyReport> {
    let mut acc = load_account(home, id_or_email)?;
    let secret = load_secret(home, &acc.id)?;
    let cnt = verify_imap(&acc.imap_host, acc.imap_port, &acc.proxy, &acc.email, &secret)?;
    verify_smtp(
        &acc.smtp_host,
        acc.smtp_port,
        acc.smtp_starttls,
        &acc.proxy,
        &acc.email,
        &secret,
    )?;
    acc.verified_at = baize_common::jianmu::now_unix_secs();
    save_account(home, &acc, None)?;
    Ok(VerifyReport {
        account: acc,
        imap_ok: true,
        smtp_ok: true,
        inbox_count: cnt,
    })
}

pub fn list_inbox(
    home: &Path,
    account: &str,
    folder: &str,
    limit: usize,
) -> Result<(MailAccount, usize, Vec<MailHeader>)> {
    let acc = load_account(home, account)?;
    let secret = load_secret(home, &acc.id)?;
    let (total, headers) = fetch_inbox_headers(
        &acc.imap_host,
        acc.imap_port,
        &acc.proxy,
        &acc.email,
        &secret,
        folder,
        limit,
    )?;
    Ok((acc, total, headers))
}

pub fn search_inbox(
    home: &Path,
    account: &str,
    folder: &str,
    query: &str,
    limit: usize,
) -> Result<(MailAccount, Vec<MailHeader>)> {
    let acc = load_account(home, account)?;
    let secret = load_secret(home, &acc.id)?;
    let headers = search_inbox_headers(
        &acc.imap_host,
        acc.imap_port,
        &acc.proxy,
        &acc.email,
        &secret,
        folder,
        query,
        limit,
    )?;
    Ok((acc, headers))
}

pub fn read_email(
    home: &Path,
    account: &str,
    folder: &str,
    uid: u32,
    save_attachments: bool,
) -> Result<MailReadView> {
    let acc = load_account(home, account)?;
    let secret = load_secret(home, &acc.id)?;
    let parsed = read_imap_message(
        &acc.imap_host,
        acc.imap_port,
        &acc.proxy,
        &acc.email,
        &secret,
        folder,
        uid,
    )?;
    let mut attach_meta = Vec::with_capacity(parsed.attachments.len());
    for att in parsed.attachments {
        let saved_path = if save_attachments {
            let p = save_attachment_to_files(home, &att.filename, &att.data)?;
            Some(p.to_string_lossy().into_owned())
        } else {
            None
        };
        attach_meta.push(MailAttachmentMeta {
            filename: att.filename,
            content_type: att.content_type,
            size: att.data.len(),
            saved_path,
        });
    }
    Ok(MailReadView {
        account_id: acc.id,
        uid,
        from: parsed.from,
        to: parsed.to,
        cc: parsed.cc,
        subject: parsed.subject,
        date: parsed.date,
        message_id: parsed.message_id,
        body: parsed.text_body,
        attachments: attach_meta,
    })
}

/// Send or queue an outbound email.
/// - When `from_agent == true`, strictly enforces `acc.send_policy`:
///   - `ReadOnly` -> rejects with clear permission error
///   - `Confirm`  -> creates a Pending Draft under `/home/mail/drafts/` for owner approval
///   - `Auto`     -> sends directly via SMTP
/// - When `from_agent == false` (explicit human tap in Phone Mail UI), sends immediately.
#[allow(clippy::too_many_arguments)]
pub fn send_email(
    home: &Path,
    account: &str,
    to: &str,
    cc: &str,
    subject: &str,
    body: &str,
    from_agent: bool,
) -> Result<SendOutcome> {
    send_email_full(home, account, to, cc, subject, body, "", &[], from_agent)
}

#[allow(clippy::too_many_arguments)]
pub fn send_email_full(
    home: &Path,
    account: &str,
    to: &str,
    cc: &str,
    subject: &str,
    body: &str,
    in_reply_to: &str,
    attachments: &[String],
    from_agent: bool,
) -> Result<SendOutcome> {
    let acc = load_account(home, account)?;
    if to.trim().is_empty() {
        bail!("收件人不能为空");
    }
    let loaded_atts = load_outbound_attachments(attachments)?;
    if from_agent {
        match acc.send_policy {
            SendPolicy::ReadOnly => {
                bail!(
                    "权限拒绝：邮箱「{}」当前为只读授权（read_only），禁止白泽对外发信。如需发信请在手机「邮箱」应用修改权限档位。",
                    acc.email
                );
            }
            SendPolicy::Confirm => {
                let draft = create_draft_full(
                    home,
                    &acc,
                    to,
                    cc,
                    subject,
                    body,
                    in_reply_to,
                    attachments,
                    "白泽",
                )?;
                return Ok(SendOutcome::PendingConfirmation {
                    message: format!(
                        "已按安全策略生成待确认草稿（{}），请在手机「邮箱」应用顶部点「确认发送」后才会真正发出。",
                        draft.id
                    ),
                    draft: Box::new(draft),
                });
            }
            SendPolicy::Auto => {}
        }
    }

    let secret = load_secret(home, &acc.id)?;
    send_smtp_with_options(
        &acc.smtp_host,
        acc.smtp_port,
        acc.smtp_starttls,
        &acc.proxy,
        &acc.email,
        &secret,
        to,
        cc,
        subject,
        body,
        in_reply_to,
        &loaded_atts,
    )?;
    Ok(SendOutcome::Sent {
        account_id: acc.id,
        from: acc.email,
        to: to.trim().to_string(),
        subject: subject.trim().to_string(),
    })
}

/// Owner approves a pending draft in the Phone Mail app -> sends immediately via SMTP.
pub fn approve_draft(home: &Path, draft_id: &str) -> Result<MailDraft> {
    let mut draft = load_draft(home, draft_id)?;
    if draft.status != "pending" {
        bail!("该草稿当前状态为 {}，无法重复发送", draft.status);
    }
    let acc = load_account(home, &draft.account_id)?;
    let secret = load_secret(home, &acc.id)?;
    let loaded_atts = load_outbound_attachments(&draft.attachments)?;
    match send_smtp_with_options(
        &acc.smtp_host,
        acc.smtp_port,
        acc.smtp_starttls,
        &acc.proxy,
        &acc.email,
        &secret,
        &draft.to,
        &draft.cc,
        &draft.subject,
        &draft.body,
        &draft.in_reply_to,
        &loaded_atts,
    ) {
        Ok(()) => {
            draft.status = "sent".to_string();
            draft.resolved_at = baize_common::jianmu::now_unix_secs();
            draft.error.clear();
            save_draft(home, &draft)?;
            Ok(draft)
        }
        Err(e) => {
            draft.error = e.to_string();
            let _ = save_draft(home, &draft);
            Err(e)
        }
    }
}

pub fn reject_draft(home: &Path, draft_id: &str) -> Result<MailDraft> {
    let mut draft = load_draft(home, draft_id)?;
    draft.status = "rejected".to_string();
    draft.resolved_at = baize_common::jianmu::now_unix_secs();
    save_draft(home, &draft)?;
    Ok(draft)
}

pub fn overview_json(home: &Path) -> serde_json::Value {
    let accounts = list_accounts(home);
    let pending_drafts = list_drafts(home, true);
    serde_json::json!({
        "providers": providers::PROVIDERS,
        "accounts": accounts,
        "pending_drafts": pending_drafts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_send_enforces_confirm_and_readonly_policies() {
        let dir = std::env::temp_dir().join(format!("baize-mail-policy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        // Authorize QQ account with skip_verify=true & default Confirm policy
        let rep = authorize_account(
            &dir,
            AuthRequest {
                provider: "qq".into(),
                email: "10001@qq.com".into(),
                auth_code: "abcd1234efgh5678".into(),
                label: "".into(),
                imap_host: String::new(),
                imap_port: 0,
                smtp_host: String::new(),
                smtp_port: 0,
                smtp_starttls: false,
                proxy: String::new(),
                send_policy: SendPolicy::Confirm,
                skip_verify: true,
            },
        )
        .unwrap();
        assert_eq!(rep.account.imap_host, "imap.qq.com");
        assert_eq!(rep.account.smtp_host, "smtp.qq.com");
        assert_eq!(rep.account.proxy, "");
        assert_eq!(rep.account.send_policy, SendPolicy::Confirm);

        // Gmail defaults to per-account local SOCKS5h proxy while QQ stays direct
        let g_rep = authorize_account(
            &dir,
            AuthRequest {
                provider: "gmail".into(),
                email: "alice@gmail.com".into(),
                auth_code: "abcd1234efgh5678".into(),
                label: "".into(),
                imap_host: String::new(),
                imap_port: 0,
                smtp_host: String::new(),
                smtp_port: 0,
                smtp_starttls: false,
                proxy: String::new(),
                send_policy: SendPolicy::Confirm,
                skip_verify: true,
            },
        )
        .unwrap();
        assert_eq!(g_rep.account.proxy, "socks5h://127.0.0.1:8800");
        let g_direct = store::update_proxy(&dir, "alice@gmail.com", "direct").unwrap();
        assert_eq!(g_direct.proxy, "");
        assert!(store::update_proxy(&dir, "alice@gmail.com", "bogus://bad").is_err());

        // Positive: agent send under Confirm queues PendingConfirmation instead of sending
        let out = send_email(&dir, "10001@qq.com", "bob@qq.com", "", "你好", "测试正文", true).unwrap();
        let draft_id = match out {
            SendOutcome::PendingConfirmation { draft, .. } => {
                assert_eq!(draft.status, "pending");
                assert_eq!(draft.to, "bob@qq.com");
                draft.id
            }
            SendOutcome::Sent { .. } => panic!("Confirm policy must NOT auto-send for agent!"),
        };
        let rej = reject_draft(&dir, &draft_id).unwrap();
        assert_eq!(rej.status, "rejected");

        // Negative: ReadOnly policy hard-rejects agent send
        store::update_send_policy(&dir, "10001@qq.com", SendPolicy::ReadOnly).unwrap();
        let err = send_email(&dir, "10001@qq.com", "bob@qq.com", "", "你好", "正文", true)
            .unwrap_err()
            .to_string();
        assert!(err.contains("只读"), "err={err}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
