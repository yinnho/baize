//! Unified in-process outbound channel adapter dispatch (`weixin`, `wecom`, `feishu`, `dingtalk`).
//!
//! Shared between the CLI subcommand (`aginx-channels send ...`) and the in-process 建木 single-writer
//! message bus (`jianmu_bus.rs`), eliminating subprocess forks on every outbound chat message.

use std::path::Path;

use anyhow::{anyhow, Result};

use crate::vocab::Channel;

/// Send a plain text message directly over a compiled channel leg (`weixin` / `wecom` / `feishu` / `dingtalk`).
pub fn send_channel_text(
    home: &Path,
    channel_id: &str,
    bot_id: &str,
    uid: &str,
    text: &str,
) -> Result<()> {
    let text = text.trim();
    if text.is_empty() {
        return Err(anyhow!("发送文本不能为空"));
    }
    let root = home.join("channels").join(channel_id);
    match channel_id {
        "weixin" => {
            crate::weixin::token::set_sessions_root(&root);
            let state = &crate::weixin::token::WEIXIN_STATE;
            // Inside `aginx-channels daemon`, WEIXIN_STATE already holds live BotSessions with
            // active poll loops & cursors; calling load_from_dir() unconditionally would overwrite
            // them with active=false and leak duplicate poll threads! Only load when empty or
            // incrementally for newly discovered accounts.
            if state.bots.is_empty() || !state.bots.contains_key(bot_id) {
                state.load_new_from_dir();
            }
            let watcher = crate::weixin::SessionWatcher::new();
            watcher
                .send(bot_id, uid, text)
                .map_err(|e| anyhow!("微信发送失败：{e}"))
        }
        "wecom" => crate::wecom::send_reply(&root, bot_id, uid, text)
            .map_err(|e| anyhow!("企业微信发送失败：{e}")),
        "feishu" => crate::feishu::send_reply(&root, bot_id, uid, text)
            .map_err(|e| anyhow!("飞书发送失败：{e}")),
        "dingtalk" => crate::dingtalk::send_reply(&root, bot_id, uid, text)
            .map_err(|e| anyhow!("钉钉发送失败：{e}")),
        other => Err(anyhow!("暂不支持该渠道发送：{other}")),
    }
}

/// Send an image / video / file attachment over a compiled channel leg (`weixin` iLink CDN).
pub fn send_channel_media(
    home: &Path,
    channel_id: &str,
    bot_id: &str,
    uid: &str,
    path: &Path,
    kind: Option<&str>,
) -> Result<()> {
    if !path.is_file() {
        return Err(anyhow!("媒体文件不存在：{}", path.display()));
    }
    let root = home.join("channels").join(channel_id);
    match channel_id {
        "weixin" => {
            crate::weixin::token::set_sessions_root(&root);
            let state = &crate::weixin::token::WEIXIN_STATE;
            if state.bots.is_empty() || !state.bots.contains_key(bot_id) {
                state.load_new_from_dir();
            }
            let watcher = crate::weixin::SessionWatcher::new();
            watcher
                .send_media(bot_id, uid, path, kind)
                .map_err(|e| anyhow!("微信媒体发送失败：{e}"))
        }
        other => Err(anyhow!("{other} 暂不支持发送媒体附件")),
    }
}
