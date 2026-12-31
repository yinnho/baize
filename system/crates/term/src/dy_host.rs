//! Jailed OS-level host RPC handlers for the built-in 抖音助手 (`app-douyin`) mini-app.
//!
//! Only `session == "app-douyin"` may invoke `dy_*` RPCs (enforced by `diting_rpc.rs`).
//! Also exposes non-secret bound GZH account summaries (`id`, `nickname`, `theme_color`, `persona`)
//! so users can 1-tap hand off any broken-down Douyin video straight into their WeChat Draft Box.

use std::path::Path;

use aginx_dy::api::search_videos;
use aginx_dy::auto_reply::{run_auto_reply, set_auto_reply_config};
use aginx_dy::creator::{
    approve_and_send_comment, cancel_publish_task, creator_2fa_sms, creator_2fa_verify,
    creator_logout, creator_poll, creator_qr, creator_set_brand_kb, creator_set_persona,
    creator_status, creator_videos, draft_comment_reply, ignore_comment, prepare_publish_task,
    submit_publish_task, sync_comments, update_publish_task,
};
use aginx_dy::{
    download_library_card, get_trending, overview_json, parse_and_save, radar_add, radar_remove,
    remove_library_card, scan_radar, transcribe_library_card,
};
use serde_json::{json, Value};

pub fn dy_overview(home: &Path) -> Value {
    let mut ov = overview_json(home);
    let gzh_accounts: Vec<Value> = aginx_gzh::store::list_accounts(home)
        .into_iter()
        .map(|a| {
            json!({
                "id": a.id,
                "appid": a.appid,
                "nickname": a.nickname,
                "author": a.author,
                "theme_color": a.theme_color,
                "persona": a.persona,
            })
        })
        .collect();
    if let Some(obj) = ov.as_object_mut() {
        obj.insert("gzh_accounts".to_string(), Value::Array(gzh_accounts));
    }
    ov
}

pub fn dy_trending(home: &Path, limit: usize, filter: &str) -> Result<Value, String> {
    let rep = get_trending(home, limit, filter).map_err(|e| e.to_string())?;
    serde_json::to_value(rep).map_err(|e| e.to_string())
}

pub fn dy_search(query: &str, limit: usize) -> Result<Value, String> {
    let items = search_videos(query, limit).map_err(|e| e.to_string())?;
    Ok(json!({ "query": query, "count": items.len(), "items": items }))
}

pub fn dy_parse(
    home: &Path,
    input: &str,
    download: bool,
    transcribe: bool,
) -> Result<Value, String> {
    let out = parse_and_save(home, input, download, transcribe).map_err(|e| e.to_string())?;
    serde_json::to_value(out).map_err(|e| e.to_string())
}

pub fn dy_download(home: &Path, aweme_id: &str) -> Result<Value, String> {
    let out = download_library_card(home, aweme_id).map_err(|e| e.to_string())?;
    serde_json::to_value(out).map_err(|e| e.to_string())
}

pub fn dy_transcribe(home: &Path, aweme_id: &str) -> Result<Value, String> {
    let out = transcribe_library_card(home, aweme_id).map_err(|e| e.to_string())?;
    serde_json::to_value(out).map_err(|e| e.to_string())
}

pub fn dy_delete(home: &Path, aweme_id: &str) -> Result<Value, String> {
    remove_library_card(home, aweme_id).map_err(|e| e.to_string())?;
    Ok(json!({ "deleted": aweme_id }))
}

pub fn dy_radar_add(home: &Path, topic: &str) -> Result<Value, String> {
    let cfg = radar_add(home, topic).map_err(|e| e.to_string())?;
    serde_json::to_value(cfg).map_err(|e| e.to_string())
}

pub fn dy_radar_remove(home: &Path, topic: &str) -> Result<Value, String> {
    let cfg = radar_remove(home, topic).map_err(|e| e.to_string())?;
    serde_json::to_value(cfg).map_err(|e| e.to_string())
}

pub fn dy_radar_scan(home: &Path, topic: &str) -> Result<Value, String> {
    let opt = if topic.trim().is_empty() {
        None
    } else {
        Some(topic.trim())
    };
    let rep = scan_radar(home, opt).map_err(|e| e.to_string())?;
    serde_json::to_value(rep).map_err(|e| e.to_string())
}

fn log_dy_err(op: &str, err: impl std::fmt::Display) -> String {
    let msg = err.to_string();
    eprintln!("aginx-term: dy_host {op} failed: {msg}");
    msg
}

pub fn dy_creator_status(home: &Path) -> Result<Value, String> {
    let st = creator_status(home).map_err(|e| log_dy_err("creator_status", e))?;
    serde_json::to_value(st).map_err(|e| log_dy_err("creator_status_ser", e))
}

pub fn dy_creator_qr(home: &Path, force: bool) -> Result<Value, String> {
    creator_qr(home, force).map_err(|e| log_dy_err("creator_qr", e))
}

pub fn dy_creator_poll(home: &Path) -> Result<Value, String> {
    creator_poll(home).map_err(|e| log_dy_err("creator_poll", e))
}

pub fn dy_creator_2fa_sms(home: &Path) -> Result<Value, String> {
    creator_2fa_sms(home).map_err(|e| log_dy_err("creator_2fa_sms", e))
}

pub fn dy_creator_2fa_verify(home: &Path, code: &str) -> Result<Value, String> {
    creator_2fa_verify(home, code).map_err(|e| log_dy_err("creator_2fa_verify", e))
}

pub fn dy_creator_logout(home: &Path) -> Result<Value, String> {
    let st = creator_logout(home).map_err(|e| log_dy_err("creator_logout", e))?;
    serde_json::to_value(st).map_err(|e| log_dy_err("creator_logout_ser", e))
}

pub fn dy_creator_persona(home: &Path, persona: &str) -> Result<Value, String> {
    let st = creator_set_persona(home, persona).map_err(|e| log_dy_err("creator_persona", e))?;
    serde_json::to_value(st).map_err(|e| log_dy_err("creator_persona_ser", e))
}

pub fn dy_creator_brand_kb(home: &Path, kb: &str) -> Result<Value, String> {
    let st = creator_set_brand_kb(home, kb).map_err(|e| log_dy_err("creator_brand_kb", e))?;
    serde_json::to_value(st).map_err(|e| log_dy_err("creator_brand_kb_ser", e))
}

pub fn dy_creator_videos(home: &Path, count: usize) -> Result<Value, String> {
    creator_videos(home, count).map_err(|e| log_dy_err("creator_videos", e))
}

pub fn dy_comments_sync(home: &Path, item_id: &str, count: usize) -> Result<Value, String> {
    sync_comments(home, item_id, count).map_err(|e| log_dy_err("comments_sync", e))
}

pub fn dy_comment_draft(
    home: &Path,
    comment_id: &str,
    reply: &str,
    category: &str,
) -> Result<Value, String> {
    let item = draft_comment_reply(home, comment_id, reply, category)
        .map_err(|e| log_dy_err("comment_draft", e))?;
    serde_json::to_value(item).map_err(|e| log_dy_err("comment_draft_ser", e))
}

pub fn dy_comment_send(
    home: &Path,
    comment_id: &str,
    reply: &str,
) -> Result<Value, String> {
    let ov = if reply.trim().is_empty() {
        None
    } else {
        Some(reply.trim())
    };
    let item = approve_and_send_comment(home, comment_id, ov)
        .map_err(|e| log_dy_err("comment_send", e))?;
    eprintln!("aginx-term: dy_host comment_send ok cid={comment_id}");
    serde_json::to_value(item).map_err(|e| log_dy_err("comment_send_ser", e))
}

pub fn dy_comment_ignore(home: &Path, comment_id: &str) -> Result<Value, String> {
    let item = ignore_comment(home, comment_id).map_err(|e| log_dy_err("comment_ignore", e))?;
    serde_json::to_value(item).map_err(|e| log_dy_err("comment_ignore_ser", e))
}

pub fn dy_publish_prepare(
    home: &Path,
    video_path: &str,
    title: &str,
    description: &str,
    hashtags: &[String],
    mode: &str,
) -> Result<Value, String> {
    let task = prepare_publish_task(home, video_path, title, description, hashtags, mode)
        .map_err(|e| log_dy_err("publish_prepare", e))?;
    serde_json::to_value(task).map_err(|e| log_dy_err("publish_prepare_ser", e))
}

pub fn dy_publish_update(
    home: &Path,
    id: &str,
    title: Option<&str>,
    description: Option<&str>,
    hashtags: Option<&[String]>,
    mode: Option<&str>,
) -> Result<Value, String> {
    let task = update_publish_task(home, id, title, description, hashtags, mode)
        .map_err(|e| log_dy_err("publish_update", e))?;
    serde_json::to_value(task).map_err(|e| log_dy_err("publish_update_ser", e))
}

pub fn dy_publish_submit(home: &Path, id: &str, mode: &str) -> Result<Value, String> {
    let ov = if mode.trim().is_empty() {
        None
    } else {
        Some(mode.trim())
    };
    let task = submit_publish_task(home, id, ov).map_err(|e| log_dy_err("publish_submit", e))?;
    eprintln!("aginx-term: dy_host publish_submit ok id={id} mode={}", task.mode);
    serde_json::to_value(task).map_err(|e| log_dy_err("publish_submit_ser", e))
}

pub fn dy_publish_cancel(home: &Path, id: &str) -> Result<Value, String> {
    cancel_publish_task(home, id).map_err(|e| log_dy_err("publish_cancel", e))?;
    Ok(json!({ "cancelled": id }))
}

pub fn dy_auto_config(
    home: &Path,
    enabled: Option<bool>,
    mode: Option<&str>,
    max_per_run: Option<usize>,
    daily_limit: Option<usize>,
    notify: Option<&str>,
) -> Result<Value, String> {
    let cfg = set_auto_reply_config(home, enabled, mode, max_per_run, daily_limit, notify)
        .map_err(|e| log_dy_err("auto_config", e))?;
    eprintln!(
        "aginx-term: dy_host auto_config ok enabled={} mode={} max_per_run={} daily_limit={} notify={}",
        cfg.enabled, cfg.mode, cfg.max_per_run, cfg.daily_limit, cfg.notify
    );
    serde_json::to_value(cfg).map_err(|e| log_dy_err("auto_config_ser", e))
}

pub fn dy_auto_run(home: &Path, force: bool, dry_run: bool) -> Result<Value, String> {
    let out = run_auto_reply(home, force, dry_run).map_err(|e| log_dy_err("auto_run", e))?;
    eprintln!("aginx-term: dy_host auto_run ok force={force} dry_run={dry_run}");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dy_host_overview_and_radar_never_leak_cookies_or_gzh_secrets() {
        let dir = std::env::temp_dir().join(format!("baize-dy-host-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        aginx_dy::store::save_cookie(&dir, "sessionid=super_secret_dy_cookie_999").unwrap();
        let _ = aginx_gzh::authorize_account(
            &dir,
            aginx_gzh::AuthRequest {
                appid: "wxc8fbad41f075853c".into(),
                secret: "gzh_secret_never_leak_0123456789".into(),
                nickname: "AginxOS".into(),
                account_type: aginx_gzh::store::AccountType::Subscription,
                verified: false,
                author: "白泽".into(),
                theme_color: "#07c160".into(),
                persona: "AI".into(),
                proxy: "relay".into(),
                publish_policy: aginx_gzh::store::PublishPolicy::DraftOnly,
                skip_verify: true,
            },
        )
        .unwrap();

        let r = dy_radar_add(&dir, "具身智能").unwrap();
        assert!(r["topics"].as_array().unwrap().iter().any(|v| v == "具身智能"));
        assert!(dy_radar_add(&dir, "").is_err());

        let ov = dy_overview(&dir);
        let dumped = serde_json::to_string(&ov).unwrap();
        assert!(!dumped.contains("super_secret_dy_cookie_999"));
        assert!(!dumped.contains("gzh_secret_never_leak"));
        assert!(dumped.contains("AginxOS"));
        assert_eq!(ov["stats"]["has_cookie"], true);

        let _ = dy_radar_remove(&dir, "具身智能").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dy_host_auto_config_supports_daily_limit_500_and_rejects_invalid_modes() {
        let dir = std::env::temp_dir().join(format!(
            "baize-dy-host-auto-cfg-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let cfg = dy_auto_config(
            &dir,
            Some(true),
            Some("smart"),
            Some(8),
            Some(200),
            Some("alert_only"),
        )
        .unwrap();
        assert_eq!(cfg["enabled"], true);
        assert_eq!(cfg["mode"], "smart");
        assert_eq!(cfg["max_per_run"], 8);
        assert_eq!(cfg["daily_limit"], 200);
        assert_eq!(cfg["notify"], "alert_only");

        let clamped = dy_auto_config(&dir, None, None, Some(99), Some(999), None).unwrap();
        assert_eq!(clamped["max_per_run"], 10);
        assert_eq!(clamped["daily_limit"], 500);

        let min_clamped = dy_auto_config(&dir, None, None, Some(0), Some(0), None).unwrap();
        assert_eq!(min_clamped["max_per_run"], 1);
        assert_eq!(min_clamped["daily_limit"], 1);

        assert!(dy_auto_config(&dir, None, Some("bogus_mode"), None, None, None).is_err());
        assert!(dy_auto_config(&dir, None, None, None, None, Some("bogus_notify")).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
