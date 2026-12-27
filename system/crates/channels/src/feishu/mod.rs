//! 飞书 / Lark 协议腿：
//! - Device-Auth 扫码自动创建个人智能体应用并下发 `app_id + app_secret`
//! - 纯出站 WebSocket v2 二进制 Protobuf (`pbbp2.Frame`) 长连接
//! - `tenant_access_token` 自动续期与 `im/v1/messages` 出站回复

pub mod api;
pub mod auth;
pub mod models;
pub mod pbbp2;
pub mod ws;

pub use auth::qr_login;
pub use ws::{find_bind_agent, send_reply, status_list, FeishuSessionWatcher};
