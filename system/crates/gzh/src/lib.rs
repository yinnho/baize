//! `aginx-gzh` — Pure-Rust multi-account WeChat Official Account (公众号助手) engine.
//!
//! Integrates `gzh-post` (article flow), `gzh-image` (`newspic` 小绿书 flow),
//! `weixin-cover-swap-pipeline`, online draft management, per-account persona/theme/proxy,
//! and gated publish (`draft_only` default | `confirm` | `auto`).

pub mod api;
pub mod format;
pub mod http;
pub mod store;

use std::collections::HashMap;
use std::path::Path;

use anyhow::{bail, Result};
use serde::Serialize;

use crate::api::{
    detect_egress_ip, detect_relay_egress_ip, draft_add_article, draft_add_newspic, draft_batchget,
    draft_delete, draft_get, draft_update_cover, fetch_stable_token, freepublish_batchget,
    freepublish_get, freepublish_submit, list_image_materials, upload_article_image,
    upload_permanent_image, DraftDetail, DraftSummary, MaterialItem, PublishStatusInfo,
    PublishedSummary,
};
use crate::format::{markdown_to_wechat_html, replace_image_placeholders};
use crate::http::validate_proxy_url;
use crate::store::{
    create_publish_request, list_accounts, list_publish_requests, load_account,
    load_publish_request, normalize_secret, save_account, save_publish_request, validate_appid,
    AccountType, GzhAccount, PublishPolicy, PublishRequest,
};

#[derive(Debug, Clone)]
pub struct AuthRequest {
    pub appid: String,
    pub secret: String,
    pub nickname: String,
    pub account_type: AccountType,
    pub verified: bool,
    pub author: String,
    pub theme_color: String,
    pub persona: String,
    pub proxy: String,
    pub publish_policy: PublishPolicy,
    pub skip_verify: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VerifyReport {
    pub account: GzhAccount,
    pub token_ok: bool,
    pub expires_in: u64,
    pub draft_count: usize,
    pub draft_api_ok: bool,
    pub draft_api_error: String,
}

#[derive(Debug, Clone)]
pub struct PostArticleRequest {
    pub account: String,
    pub title: String,
    pub author: String,
    pub digest: String,
    pub markdown: String,
    pub content_html: String,
    pub cover_path: String,
    pub thumb_media_id: String,
    /// Inline article image paths mapped to `[[IMG0]]`, `[[IMG1]]`, ...
    pub inline_images: Vec<String>,
    pub need_open_comment: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct PostArticleResult {
    pub account_id: String,
    pub account_name: String,
    pub draft_media_id: String,
    pub thumb_media_id: String,
    pub uploaded_inline_count: usize,
    pub title: String,
    pub policy: PublishPolicy,
}

#[derive(Debug, Clone)]
pub struct PostNewspicRequest {
    pub account: String,
    pub title: String,
    pub content: String,
    pub image_paths: Vec<String>,
    pub need_open_comment: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct PostNewspicResult {
    pub account_id: String,
    pub account_name: String,
    pub draft_media_id: String,
    pub article_type: String,
    pub image_media_ids: Vec<String>,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PublishOutcome {
    Published {
        account_id: String,
        media_id: String,
        publish_id: String,
        message: String,
    },
    PendingConfirmation {
        request: Box<PublishRequest>,
        message: String,
    },
}

/// Bind or update a WeChat Official Account, verifying `stable_token` before saving `0600 .secret`.
pub fn authorize_account(home: &Path, req: AuthRequest) -> Result<VerifyReport> {
    let appid = validate_appid(&req.appid)?;
    let secret = normalize_secret(&req.secret)?;
    let proxy = validate_proxy_url(&req.proxy)?;
    let now = baize_common::jianmu::now_unix_secs();
    let nickname = if req.nickname.trim().is_empty() {
        appid.clone()
    } else {
        req.nickname.trim().to_string()
    };
    let theme_color = if req.theme_color.trim().is_empty() {
        "#07c160".to_string()
    } else {
        req.theme_color.trim().to_string()
    };
    let acc = GzhAccount {
        id: appid.clone(),
        appid,
        nickname,
        account_type: req.account_type,
        verified: req.verified,
        author: req.author.trim().to_string(),
        theme_color,
        persona: req.persona.trim().to_string(),
        proxy,
        publish_policy: req.publish_policy,
        default_cover_media_id: String::new(),
        created_at: now,
        verified_at: if req.skip_verify { 0 } else { now },
    };

    let (expires_in, draft_count, draft_api_ok, draft_api_error) = if req.skip_verify {
        (0, 0, true, String::new())
    } else {
        let (_, exp) = fetch_stable_token(home, &acc, Some(&secret), true)?;
        save_account(home, &acc, Some(&secret))?;
        let (cnt, api_ok, api_err) = match draft_batchget(home, &acc, 1) {
            Ok((c, _)) => (c, true, String::new()),
            Err(e) => (0, false, e.to_string()),
        };
        return Ok(VerifyReport {
            account: acc,
            token_ok: true,
            expires_in: exp,
            draft_count: cnt,
            draft_api_ok: api_ok,
            draft_api_error: api_err,
        });
    };

    save_account(home, &acc, Some(&secret))?;
    Ok(VerifyReport {
        account: acc,
        token_ok: !req.skip_verify,
        expires_in,
        draft_count,
        draft_api_ok,
        draft_api_error,
    })
}

pub fn verify_account(home: &Path, selector: &str) -> Result<VerifyReport> {
    let mut acc = load_account(home, selector)?;
    let (_, exp) = fetch_stable_token(home, &acc, None, true)?;
    let (cnt, api_ok, api_err) = match draft_batchget(home, &acc, 1) {
        Ok((c, _)) => (c, true, String::new()),
        Err(e) => (0, false, e.to_string()),
    };
    acc.verified_at = baize_common::jianmu::now_unix_secs();
    save_account(home, &acc, None)?;
    Ok(VerifyReport {
        account: acc,
        token_ok: true,
        expires_in: exp,
        draft_count: cnt,
        draft_api_ok: api_ok,
        draft_api_error: api_err,
    })
}

/// Resolve a cover `thumb_media_id` via explicit file upload, explicit media_id,
/// account `default_cover_media_id`, or latest permanent image material fallback.
fn resolve_cover_media_id(
    home: &Path,
    acc: &mut GzhAccount,
    cover_path: &str,
    explicit_id: &str,
) -> Result<String> {
    if !cover_path.trim().is_empty() {
        let (mid, _) = upload_permanent_image(home, acc, cover_path)?;
        if acc.default_cover_media_id.is_empty() {
            acc.default_cover_media_id = mid.clone();
            let _ = save_account(home, acc, None);
        }
        return Ok(mid);
    }
    if !explicit_id.trim().is_empty() {
        return Ok(explicit_id.trim().to_string());
    }
    if !acc.default_cover_media_id.trim().is_empty() {
        return Ok(acc.default_cover_media_id.trim().to_string());
    }
    let (_, mats) = list_image_materials(home, acc, 1)?;
    if let Some(first) = mats.first()
        && !first.media_id.is_empty()
    {
        return Ok(first.media_id.clone());
    }
    bail!(
        "公众号「{}」缺少封面素材：请传入 cover_path（本地 PNG/JPG 图片路径），或先在公众号素材库上传至少一张封面图。",
        acc.nickname
    )
}

/// Complete `gzh-post` article flow:
/// Markdown→WeChat HTML → upload cover & inline images → replace `[[IMG0]]` → `draft/add`.
pub fn post_article_flow(home: &Path, req: PostArticleRequest) -> Result<PostArticleResult> {
    let mut acc = load_account(home, &req.account)?;
    if req.title.trim().is_empty() {
        bail!("文章标题不能为空");
    }
    let raw_html = if !req.content_html.trim().is_empty() {
        req.content_html.clone()
    } else if !req.markdown.trim().is_empty() {
        let footer = if acc.nickname.is_empty() {
            String::new()
        } else {
            format!("{} · 由白泽公众号助手排版", acc.nickname)
        };
        markdown_to_wechat_html(&req.markdown, &acc.theme_color, &footer)
    } else {
        bail!("请提供正文 markdown 或 content_html");
    };

    let thumb_media_id = resolve_cover_media_id(home, &mut acc, &req.cover_path, &req.thumb_media_id)?;

    let mut urls = HashMap::new();
    for (idx, img_path) in req.inline_images.iter().enumerate() {
        if img_path.trim().is_empty() {
            continue;
        }
        let url = upload_article_image(home, &acc, img_path)?;
        urls.insert(format!("IMG{idx}"), url);
    }
    let final_html = replace_image_placeholders(&raw_html, &urls)?;
    let author = if req.author.trim().is_empty() {
        acc.author.clone()
    } else {
        req.author.trim().to_string()
    };

    let draft_media_id = draft_add_article(
        home,
        &acc,
        &req.title,
        &author,
        &req.digest,
        &final_html,
        &thumb_media_id,
        req.need_open_comment,
    )?;

    Ok(PostArticleResult {
        account_id: acc.id,
        account_name: acc.nickname,
        draft_media_id,
        thumb_media_id,
        uploaded_inline_count: urls.len(),
        title: req.title.trim().to_string(),
        policy: acc.publish_policy,
    })
}

/// Complete `gzh-image` (`newspic` 小绿书) flow:
/// upload N permanent images → `draft/add` with `article_type:"newspic"` + raw UTF-8 text.
pub fn post_newspic_flow(home: &Path, req: PostNewspicRequest) -> Result<PostNewspicResult> {
    let acc = load_account(home, &req.account)?;
    if req.title.trim().is_empty() {
        bail!("小绿书标题不能为空");
    }
    if req.image_paths.is_empty() {
        bail!("小绿书贴图至少需要提供 1 张本地图片路径");
    }
    let mut media_ids = Vec::with_capacity(req.image_paths.len());
    for p in &req.image_paths {
        if p.trim().is_empty() {
            continue;
        }
        let (mid, _) = upload_permanent_image(home, &acc, p)?;
        media_ids.push(mid);
    }
    let draft_media_id = draft_add_newspic(
        home,
        &acc,
        &req.title,
        &req.content,
        &media_ids,
        req.need_open_comment,
    )?;
    Ok(PostNewspicResult {
        account_id: acc.id,
        account_name: acc.nickname,
        draft_media_id,
        article_type: "newspic".to_string(),
        image_media_ids: media_ids,
        title: req.title.trim().to_string(),
    })
}

pub fn swap_draft_cover(
    home: &Path,
    selector: &str,
    draft_media_id: &str,
    cover_path: &str,
    index: usize,
) -> Result<(String, String)> {
    let acc = load_account(home, selector)?;
    let (thumb_id, url) = upload_permanent_image(home, &acc, cover_path)?;
    draft_update_cover(home, &acc, draft_media_id, index, &thumb_id)?;
    Ok((thumb_id, url))
}

pub fn list_drafts(
    home: &Path,
    selector: &str,
    count: usize,
) -> Result<(GzhAccount, usize, Vec<DraftSummary>)> {
    let acc = load_account(home, selector)?;
    let (total, items) = draft_batchget(home, &acc, count)?;
    Ok((acc, total, items))
}

pub fn get_draft(home: &Path, selector: &str, media_id: &str) -> Result<(GzhAccount, DraftDetail)> {
    let acc = load_account(home, selector)?;
    let detail = draft_get(home, &acc, media_id)?;
    Ok((acc, detail))
}

pub fn delete_draft(home: &Path, selector: &str, media_id: &str) -> Result<GzhAccount> {
    let acc = load_account(home, selector)?;
    draft_delete(home, &acc, media_id)?;
    Ok(acc)
}

pub fn list_materials(
    home: &Path,
    selector: &str,
    count: usize,
) -> Result<(GzhAccount, usize, Vec<MaterialItem>)> {
    let acc = load_account(home, selector)?;
    let (total, items) = list_image_materials(home, &acc, count)?;
    Ok((acc, total, items))
}

pub fn list_published(
    home: &Path,
    selector: &str,
    count: usize,
) -> Result<(GzhAccount, usize, Vec<PublishedSummary>)> {
    let acc = load_account(home, selector)?;
    let (total, items) = freepublish_batchget(home, &acc, count)?;
    Ok((acc, total, items))
}

pub fn check_publish_status(
    home: &Path,
    selector: &str,
    publish_id: &str,
) -> Result<PublishStatusInfo> {
    let acc = load_account(home, selector)?;
    freepublish_get(home, &acc, publish_id)
}

/// Submit a draft for publishing (`freepublish/submit`).
/// - When `from_agent == true`, strictly enforces `acc.publish_policy`:
///   - `DraftOnly` (default): hard-refused (draft stays in draft box for owner manual publish)
///   - `Confirm`: queues a `PublishRequest` for 1-tap owner approval in Phone GZH Assistant
///   - `Auto`: submits directly via `freepublish/submit`
/// - When `from_agent == false` (explicit owner tap in Phone GZH Assistant): submits immediately.
pub fn submit_publish(
    home: &Path,
    selector: &str,
    media_id: &str,
    title: &str,
    from_agent: bool,
) -> Result<PublishOutcome> {
    let acc = load_account(home, selector)?;
    if media_id.trim().is_empty() {
        bail!("草稿 media_id 不能为空");
    }
    if from_agent {
        match acc.publish_policy {
            PublishPolicy::DraftOnly => {
                bail!(
                    "权限边界：公众号「{}」当前策略为「仅落草稿箱（draft_only）」，禁止白泽自动发表。请主人在手机「公众号助手」或微信后台手工发表。",
                    acc.nickname
                );
            }
            PublishPolicy::Confirm => {
                let req = create_publish_request(home, &acc, media_id, title, "白泽")?;
                return Ok(PublishOutcome::PendingConfirmation {
                    message: format!(
                        "已按安全策略生成待确认发表请求（{}），请在手机「公众号助手」顶部点「确认发表」。",
                        req.id
                    ),
                    request: Box::new(req),
                });
            }
            PublishPolicy::Auto => {}
        }
    }

    let publish_id = freepublish_submit(home, &acc, media_id)?;
    Ok(PublishOutcome::Published {
        account_id: acc.id,
        media_id: media_id.trim().to_string(),
        publish_id,
        message: "已提交微信异步发表队列（可在已发表或状态接口复查结果）".to_string(),
    })
}

pub fn approve_publish_request(home: &Path, req_id: &str) -> Result<PublishRequest> {
    let mut req = load_publish_request(home, req_id)?;
    if req.status != "pending" {
        bail!("该发表请求当前状态为 {}，无法重复执行", req.status);
    }
    let acc = load_account(home, &req.account_id)?;
    match freepublish_submit(home, &acc, &req.media_id) {
        Ok(pid) => {
            req.status = "published".to_string();
            req.publish_id = pid;
            req.resolved_at = baize_common::jianmu::now_unix_secs();
            req.error.clear();
            save_publish_request(home, &req)?;
            Ok(req)
        }
        Err(e) => {
            req.error = e.to_string();
            let _ = save_publish_request(home, &req);
            Err(e)
        }
    }
}

pub fn reject_publish_request(home: &Path, req_id: &str) -> Result<PublishRequest> {
    let mut req = load_publish_request(home, req_id)?;
    req.status = "rejected".to_string();
    req.resolved_at = baize_common::jianmu::now_unix_secs();
    save_publish_request(home, &req)?;
    Ok(req)
}

pub fn check_egress_ips() -> serde_json::Value {
    let sys_proxy = crate::http::read_system_proxy_url();
    let sys_proxy_clone = sys_proxy.clone();

    let t_direct = std::thread::spawn(|| detect_egress_ip(""));
    let t_sys_proxy = std::thread::spawn(move || {
        if sys_proxy_clone.is_empty() {
            Ok(String::new())
        } else {
            detect_egress_ip(&sys_proxy_clone)
        }
    });
    let t_relay = std::thread::spawn(|| {
        if crate::api::load_relay_config(None).is_ok() {
            detect_relay_egress_ip()
        } else {
            Ok((String::new(), String::new()))
        }
    });

    let direct_ip = t_direct.join().ok().and_then(|r| r.ok()).unwrap_or_default();
    let (system_proxy_ip, system_proxy_error) = match t_sys_proxy.join() {
        Ok(Ok(ip)) => (ip, String::new()),
        Ok(Err(e)) => (String::new(), e.to_string()),
        Err(_) => (String::new(), "代理探测异常".to_string()),
    };
    let (relay_ip, relay_domain, relay_error) = match t_relay.join() {
        Ok(Ok((ip, dom))) => (ip, dom, String::new()),
        Ok(Err(e)) => (String::new(), String::new(), e.to_string()),
        Err(_) => (String::new(), String::new(), String::new()),
    };

    serde_json::json!({
        "direct_ip": direct_ip,
        "system_proxy_url": sys_proxy,
        "system_proxy_ip": system_proxy_ip,
        "system_proxy_error": system_proxy_error,
        "relay_ip": relay_ip,
        "relay_domain": relay_domain,
        "relay_error": relay_error,
    })
}

pub fn overview_json(home: &Path) -> serde_json::Value {
    serde_json::json!({
        "accounts": list_accounts(home),
        "pending_requests": list_publish_requests(home, true),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_publish_strictly_enforces_draft_only_and_confirm_policies() {
        let dir = std::env::temp_dir().join(format!("baize-gzh-policy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let rep = authorize_account(
            &dir,
            AuthRequest {
                appid: "wxc8fbad41f075853c".into(),
                secret: "0123456789abcdef0123456789abcdef".into(),
                nickname: "AginxOS".into(),
                account_type: AccountType::Subscription,
                verified: false,
                author: "白泽".into(),
                theme_color: "#07c160".into(),
                persona: "Agent OS 技术号".into(),
                proxy: String::new(),
                publish_policy: PublishPolicy::DraftOnly,
                skip_verify: true,
            },
        )
        .unwrap();
        assert_eq!(rep.account.publish_policy, PublishPolicy::DraftOnly);

        // Negative: default DraftOnly hard-blocks agent publish
        let err = submit_publish(&dir, "AginxOS", "draft_media_1", "测试标题", true)
            .unwrap_err()
            .to_string();
        assert!(err.contains("draft_only"), "err={err}");

        // Positive: Confirm policy queues pending request without hitting network
        store::update_publish_policy(&dir, "AginxOS", PublishPolicy::Confirm).unwrap();
        let out = submit_publish(&dir, "AginxOS", "draft_media_1", "测试标题", true).unwrap();
        let rid = match out {
            PublishOutcome::PendingConfirmation { request, .. } => {
                assert_eq!(request.status, "pending");
                assert_eq!(request.media_id, "draft_media_1");
                request.id
            }
            PublishOutcome::Published { .. } => panic!("Confirm must not auto-publish"),
        };
        let rej = reject_publish_request(&dir, &rid).unwrap();
        assert_eq!(rej.status, "rejected");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
