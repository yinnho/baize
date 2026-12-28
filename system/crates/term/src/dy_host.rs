//! Jailed OS-level host RPC handlers for the built-in 抖音助手 (`app-douyin`) mini-app.
//!
//! Only `session == "app-douyin"` may invoke `dy_*` RPCs (enforced by `diting_rpc.rs`).
//! Also exposes non-secret bound GZH account summaries (`id`, `nickname`, `theme_color`, `persona`)
//! so users can 1-tap hand off any broken-down Douyin video straight into their WeChat Draft Box.

use std::path::Path;

use aginx_dy::api::search_videos;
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
}
