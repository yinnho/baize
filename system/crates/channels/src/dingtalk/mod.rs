//! 钉钉（DingTalk Stream）协议腿：
//! - 扫码自动注册钉钉机器人应用并下发 `app_key + app_secret`
//! - 纯出站 Stream WebSocket 长连接（JSON 文本帧 + `SYSTEM/ping` 回显 + `CALLBACK` ACK）
//! - OAuth2 `accessToken` 自动续期与 `robot/oToMessages/batchSend` 出站回复

pub mod api;
pub mod auth;
pub mod models;
pub mod ws;

pub use auth::qr_login;
pub use ws::{find_bind_agent, send_reply, status_list, DingTalkSessionWatcher};
