//! Jailed OS-level host RPC handlers for the built-in 公众号助手 (`app-gzh`) mini-app.
//!
//! Only `session == "app-gzh"` may invoke `gzh_*` RPCs (enforced by `diting_rpc.rs`).
//! AppSecret and cached `stable_token` never leave `/home/gzh/` into JS or third-party apps.

use std::path::Path;

use aginx_gzh::store::{
    list_publish_requests, parse_gzh_auth_qr, remove_account, update_profile, update_proxy,
    update_publish_policy, AccountType, GzhAccount, PublishPolicy,
};
use aginx_gzh::{
    approve_publish_request, authorize_account, check_egress_ips, check_publish_status,
    delete_draft, get_draft, list_drafts, list_materials, list_published, overview_json,
    reject_publish_request, submit_publish, swap_draft_cover, verify_account, AuthRequest,
};
use serde_json::{json, Value};

pub fn is_gzh_auth_qr(raw: &str) -> bool {
    parse_gzh_auth_qr(raw).is_some()
}

pub fn gzh_overview(home: &Path) -> Value {
    overview_json(home)
}

pub fn gzh_egress_ip() -> Value {
    check_egress_ips()
}

pub fn gzh_auth(home: &Path, params: &Value) -> Result<Value, String> {
    let pstr = |k: &str| {
        params
            .get(k)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string()
    };
    let type_raw = pstr("account_type");
    let account_type = if type_raw.is_empty() {
        AccountType::Subscription
    } else {
        AccountType::parse(&type_raw).ok_or_else(|| format!("无效公众号类型：{type_raw}"))?
    };
    let pol_raw = pstr("policy");
    let publish_policy = if pol_raw.is_empty() {
        PublishPolicy::DraftOnly
    } else {
        PublishPolicy::parse(&pol_raw).ok_or_else(|| format!("无效发布策略：{pol_raw}"))?
    };
    let proxy = match params.get("proxy").and_then(|v| v.as_str()) {
        Some(v) => v.trim().to_string(),
        None => String::new(),
    };
    let req = AuthRequest {
        appid: pstr("appid"),
        secret: pstr("secret"),
        nickname: pstr("nickname"),
        account_type,
        verified: params
            .get("verified")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        author: pstr("author"),
        theme_color: pstr("theme_color"),
        persona: pstr("persona"),
        proxy,
        publish_policy,
        skip_verify: params
            .get("skip_verify")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    };
    let rep = authorize_account(home, req).map_err(|e| e.to_string())?;
    serde_json::to_value(rep).map_err(|e| e.to_string())
}

pub fn gzh_auth_from_qr(home: &Path, qr_payload: &str) -> Result<GzhAccount, String> {
    let Some(qr) = parse_gzh_auth_qr(qr_payload) else {
        return Err("不是有效的白泽公众号授权二维码".into());
    };
    let rep = authorize_account(
        home,
        AuthRequest {
            appid: qr.appid,
            secret: qr.secret,
            nickname: qr.nickname,
            account_type: qr.account_type,
            verified: qr.verified,
            author: qr.author,
            theme_color: "#07c160".into(),
            persona: String::new(),
            proxy: qr.proxy,
            publish_policy: PublishPolicy::DraftOnly,
            skip_verify: false,
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(rep.account)
}

pub fn gzh_verify(home: &Path, account: &str) -> Result<Value, String> {
    let rep = verify_account(home, account).map_err(|e| e.to_string())?;
    serde_json::to_value(rep).map_err(|e| e.to_string())
}

pub fn gzh_set_policy(home: &Path, account: &str, policy: &str) -> Result<Value, String> {
    let p = PublishPolicy::parse(policy).ok_or_else(|| format!("无效发布策略：{policy}"))?;
    let acc = update_publish_policy(home, account, p).map_err(|e| e.to_string())?;
    serde_json::to_value(acc).map_err(|e| e.to_string())
}

pub fn gzh_set_proxy(home: &Path, account: &str, proxy: &str) -> Result<Value, String> {
    let acc = update_proxy(home, account, proxy).map_err(|e| e.to_string())?;
    serde_json::to_value(acc).map_err(|e| e.to_string())
}

pub fn gzh_update_profile(home: &Path, params: &Value) -> Result<Value, String> {
    let account = params
        .get("account")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let opt = |k: &str| params.get(k).and_then(|v| v.as_str());
    let verified = params.get("verified").and_then(|v| v.as_bool());
    let account_type = opt("account_type").and_then(AccountType::parse);
    let acc = update_profile(
        home,
        account,
        opt("nickname"),
        opt("author"),
        opt("theme_color"),
        opt("persona"),
        verified,
        account_type,
        opt("default_cover_media_id"),
    )
    .map_err(|e| e.to_string())?;
    serde_json::to_value(acc).map_err(|e| e.to_string())
}

pub fn gzh_remove(home: &Path, account: &str) -> Result<Value, String> {
    let acc = remove_account(home, account).map_err(|e| e.to_string())?;
    serde_json::to_value(acc).map_err(|e| e.to_string())
}

pub fn gzh_drafts(home: &Path, account: &str, count: usize) -> Result<Value, String> {
    let (acc, total, items) = list_drafts(home, account, count).map_err(|e| e.to_string())?;
    Ok(json!({
        "account": acc,
        "total": total,
        "drafts": items,
        "pending_requests": list_publish_requests(home, true),
    }))
}

pub fn gzh_draft_get(home: &Path, account: &str, media_id: &str) -> Result<Value, String> {
    let (acc, detail) = get_draft(home, account, media_id).map_err(|e| e.to_string())?;
    Ok(json!({ "account": acc, "draft": detail }))
}

pub fn gzh_draft_delete(home: &Path, account: &str, media_id: &str) -> Result<Value, String> {
    let acc = delete_draft(home, account, media_id).map_err(|e| e.to_string())?;
    Ok(json!({ "account_id": acc.id, "deleted_media_id": media_id }))
}

pub fn gzh_materials(home: &Path, account: &str, count: usize) -> Result<Value, String> {
    let (acc, total, items) = list_materials(home, account, count).map_err(|e| e.to_string())?;
    Ok(json!({ "account": acc, "total": total, "items": items }))
}

pub fn gzh_published(home: &Path, account: &str, count: usize) -> Result<Value, String> {
    let (acc, total, items) = list_published(home, account, count).map_err(|e| e.to_string())?;
    Ok(json!({ "account": acc, "total": total, "items": items }))
}

pub fn gzh_swap_cover(
    home: &Path,
    account: &str,
    media_id: &str,
    cover_path: &str,
) -> Result<Value, String> {
    let (thumb_id, url) =
        swap_draft_cover(home, account, media_id, cover_path, 0).map_err(|e| e.to_string())?;
    Ok(json!({ "media_id": media_id, "thumb_media_id": thumb_id, "url": url }))
}

/// Explicit owner tap in Phone「公众号助手」UI -> calls `freepublish/submit` directly.
pub fn gzh_publish_owner(
    home: &Path,
    account: &str,
    media_id: &str,
    title: &str,
) -> Result<Value, String> {
    let out = submit_publish(home, account, media_id, title, false).map_err(|e| e.to_string())?;
    serde_json::to_value(out).map_err(|e| e.to_string())
}

pub fn gzh_publish_status(home: &Path, account: &str, publish_id: &str) -> Result<Value, String> {
    let st = check_publish_status(home, account, publish_id).map_err(|e| e.to_string())?;
    serde_json::to_value(st).map_err(|e| e.to_string())
}

pub fn gzh_approve_request(home: &Path, request_id: &str) -> Result<Value, String> {
    let r = approve_publish_request(home, request_id).map_err(|e| e.to_string())?;
    serde_json::to_value(r).map_err(|e| e.to_string())
}

pub fn gzh_reject_request(home: &Path, request_id: &str) -> Result<Value, String> {
    let r = reject_publish_request(home, request_id).map_err(|e| e.to_string())?;
    serde_json::to_value(r).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gzh_host_auth_overview_policy_proxy_and_qr_never_leak_secret() {
        let dir = std::env::temp_dir().join(format!("baize-gzh-host-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        assert!(is_gzh_auth_qr(
            "baize-gzh://add?appid=wx1111222233334444&secret=supersecret32chars00000000000000"
        ));
        assert!(!is_gzh_auth_qr("https://mp.weixin.qq.com"));

        let res = gzh_auth(
            &dir,
            &json!({
                "appid": "wx1111222233334444",
                "secret": "supersecret32chars00000000000000",
                "nickname": "AginxOS",
                "account_type": "subscription",
                "policy": "draft_only",
                "skip_verify": true
            }),
        )
        .unwrap();
        assert_eq!(res["account"]["appid"], "wx1111222233334444");
        assert_eq!(res["account"]["publish_policy"], "draft_only");
        assert_eq!(res["account"]["proxy"], "");

        let ov = gzh_overview(&dir);
        let dumped = serde_json::to_string(&ov).unwrap();
        assert!(
            !dumped.contains("supersecret32chars"),
            "AppSecret MUST NEVER leak into overview JSON"
        );

        let p = gzh_set_policy(&dir, "AginxOS", "confirm").unwrap();
        assert_eq!(p["publish_policy"], "confirm");
        assert!(gzh_set_policy(&dir, "AginxOS", "bogus").is_err());

        let px_sys = gzh_set_proxy(&dir, "AginxOS", "system").unwrap();
        assert_eq!(px_sys["proxy"], "system");
        let px = gzh_set_proxy(&dir, "AginxOS", "socks5h://127.0.0.1:8800").unwrap();
        assert_eq!(px["proxy"], "socks5h://127.0.0.1:8800");
        let px_http = gzh_set_proxy(&dir, "AginxOS", "http://192.168.1.5:7890").unwrap();
        assert_eq!(px_http["proxy"], "http://192.168.1.5:7890");
        let px_dir = gzh_set_proxy(&dir, "AginxOS", "direct").unwrap();
        assert_eq!(px_dir["proxy"], "");
        assert!(gzh_set_proxy(&dir, "AginxOS", "ftp://bad:1").is_err());

        gzh_remove(&dir, "AginxOS").unwrap();
        assert!(gzh_overview(&dir)["accounts"].as_array().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
