//! 企业微信智能机器人（WeCom SmartBot）协议腿：
//! - 扫码建号（`work.weixin.qq.com/ai/qc/generate` + `query_result`）
//! - 纯出站 WebSocket 长连接（`wss://openws.work.weixin.qq.com`）
//! - `response_url` 即时回复 + `aibot_gateway` 主动推送回退

pub mod aibot_gateway;
pub mod auth;
pub mod smartbot;

pub use auth::qr_login;
pub use smartbot::{find_bind_agent, send_reply, status_list, WecomSessionWatcher};
