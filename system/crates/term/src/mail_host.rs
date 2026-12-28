//! Jailed OS-level host RPC handlers for the built-in 邮箱 (`app-mail`) mini-app.
//!
//! Only `session == "app-mail"` may invoke `mail_*` RPCs (enforced by `diting_rpc.rs`).
//! Credentials never leave `/home/mail/accounts/<id>/.secret` into JS or third-party surfaces.

use std::path::Path;

use aginx_mail::providers::SendPolicy;
use aginx_mail::store::{
    list_drafts, parse_mail_auth_qr, remove_account, update_proxy, update_send_policy, MailAccount,
};
use aginx_mail::{
    approve_draft, authorize_account, list_inbox, overview_json, read_email, reject_draft,
    search_inbox, send_email, verify_existing_account, AuthRequest,
};
use serde_json::{json, Value};

pub fn is_mail_auth_qr(raw: &str) -> bool {
    parse_mail_auth_qr(raw).is_some()
}

pub fn mail_overview(home: &Path) -> Value {
    overview_json(home)
}

pub fn mail_auth(home: &Path, params: &Value) -> Result<Value, String> {
    let pstr = |k: &str| {
        params
            .get(k)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string()
    };
    let pu16 = |k: &str| {
        params
            .get(k)
            .and_then(|v| v.as_u64())
            .map(|n| n.min(u16::MAX as u64) as u16)
            .unwrap_or(0)
    };
    let policy_raw = pstr("policy");
    let send_policy = if policy_raw.is_empty() {
        SendPolicy::Confirm
    } else {
        SendPolicy::parse(&policy_raw).ok_or_else(|| format!("无效权限档位：{policy_raw}"))?
    };
    let req = AuthRequest {
        provider: pstr("provider"),
        email: pstr("email"),
        auth_code: pstr("auth_code"),
        label: pstr("label"),
        imap_host: pstr("imap_host"),
        imap_port: pu16("imap_port"),
        smtp_host: pstr("smtp_host"),
        smtp_port: pu16("smtp_port"),
        smtp_starttls: params
            .get("smtp_starttls")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        proxy: pstr("proxy"),
        send_policy,
        skip_verify: params
            .get("skip_verify")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    };
    let rep = authorize_account(home, req).map_err(|e| e.to_string())?;
    serde_json::to_value(rep).map_err(|e| e.to_string())
}

pub fn mail_auth_from_qr(home: &Path, qr_payload: &str) -> Result<MailAccount, String> {
    let Some((provider, email, code)) = parse_mail_auth_qr(qr_payload) else {
        return Err("不是有效的白泽邮箱授权二维码".into());
    };
    let rep = authorize_account(
        home,
        AuthRequest {
            provider,
            email,
            auth_code: code,
            label: String::new(),
            imap_host: String::new(),
            imap_port: 0,
            smtp_host: String::new(),
            smtp_port: 0,
            smtp_starttls: false,
            proxy: String::new(),
            send_policy: SendPolicy::Confirm,
            skip_verify: false,
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(rep.account)
}

pub fn mail_verify(home: &Path, account: &str) -> Result<Value, String> {
    let rep = verify_existing_account(home, account).map_err(|e| e.to_string())?;
    serde_json::to_value(rep).map_err(|e| e.to_string())
}

pub fn mail_set_policy(home: &Path, account: &str, policy: &str) -> Result<Value, String> {
    let p = SendPolicy::parse(policy).ok_or_else(|| format!("无效权限档位：{policy}"))?;
    let acc = update_send_policy(home, account, p).map_err(|e| e.to_string())?;
    serde_json::to_value(acc).map_err(|e| e.to_string())
}

pub fn mail_set_proxy(home: &Path, account: &str, proxy: &str) -> Result<Value, String> {
    let acc = update_proxy(home, account, proxy).map_err(|e| e.to_string())?;
    serde_json::to_value(acc).map_err(|e| e.to_string())
}

pub fn mail_remove(home: &Path, account: &str) -> Result<Value, String> {
    let acc = remove_account(home, account).map_err(|e| e.to_string())?;
    serde_json::to_value(acc).map_err(|e| e.to_string())
}

pub fn mail_inbox(home: &Path, account: &str, folder: &str, limit: usize) -> Result<Value, String> {
    let (acc, total, items) =
        list_inbox(home, account, folder, limit).map_err(|e| e.to_string())?;
    Ok(json!({
        "account": acc,
        "folder": folder,
        "total": total,
        "messages": items,
        "pending_drafts": list_drafts(home, true),
    }))
}

pub fn mail_search(
    home: &Path,
    account: &str,
    folder: &str,
    query: &str,
    limit: usize,
) -> Result<Value, String> {
    let (acc, items) =
        search_inbox(home, account, folder, query, limit).map_err(|e| e.to_string())?;
    Ok(json!({
        "account": acc,
        "query": query,
        "messages": items,
    }))
}

pub fn mail_read(
    home: &Path,
    account: &str,
    folder: &str,
    uid: u32,
    save_attachments: bool,
) -> Result<Value, String> {
    let view =
        read_email(home, account, folder, uid, save_attachments).map_err(|e| e.to_string())?;
    serde_json::to_value(view).map_err(|e| e.to_string())
}

pub fn mail_send_owner(
    home: &Path,
    account: &str,
    to: &str,
    cc: &str,
    subject: &str,
    body: &str,
) -> Result<Value, String> {
    // Explicit owner action inside Phone Mail UI -> send directly via SMTP
    let out = send_email(home, account, to, cc, subject, body, false).map_err(|e| e.to_string())?;
    serde_json::to_value(out).map_err(|e| e.to_string())
}

pub fn mail_approve_draft(home: &Path, draft_id: &str) -> Result<Value, String> {
    let d = approve_draft(home, draft_id).map_err(|e| e.to_string())?;
    serde_json::to_value(d).map_err(|e| e.to_string())
}

pub fn mail_reject_draft(home: &Path, draft_id: &str) -> Result<Value, String> {
    let d = reject_draft(home, draft_id).map_err(|e| e.to_string())?;
    serde_json::to_value(d).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mail_host_auth_overview_policy_and_qr_detection_never_leak_secret() {
        let dir = std::env::temp_dir().join(format!("baize-mail-host-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        assert!(is_mail_auth_qr("baize-mail://qq?email=10001@qq.com&code=abcdefghijklmnop"));
        assert!(!is_mail_auth_qr("https://mail.qq.com"));

        let res = mail_auth(
            &dir,
            &json!({
                "provider": "qq",
                "email": "10001@qq.com",
                "auth_code": "supersecret16chr",
                "policy": "confirm",
                "skip_verify": true
            }),
        )
        .unwrap();
        assert_eq!(res["account"]["imap_host"], "imap.qq.com");
        assert_eq!(res["account"]["smtp_host"], "smtp.qq.com");
        assert_eq!(res["account"]["send_policy"], "confirm");

        let ov = mail_overview(&dir);
        let dumped = serde_json::to_string(&ov).unwrap();
        assert!(!dumped.contains("supersecret16chr"), "secret MUST NEVER leak into overview JSON");
        assert_eq!(ov["accounts"].as_array().unwrap().len(), 1);

        let updated = mail_set_policy(&dir, "10001@qq.com", "read_only").unwrap();
        assert_eq!(updated["send_policy"], "read_only");
        assert!(mail_set_policy(&dir, "10001@qq.com", "invalid").is_err());

        mail_remove(&dir, "10001@qq.com").unwrap();
        assert!(mail_overview(&dir)["accounts"].as_array().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
