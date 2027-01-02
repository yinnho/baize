//! 频道守护：`/home/channels/*/` 扫目录起频道腿，入站 → 路由 → ACP → 回信。
//!
//! 文件夹即注册表（DESIGN.md §四）：每个目录一个频道，channel.toml 的
//! `type` 指认协议腿（词表现只有 weixin；新腿=新模块，不是新 crate）。
//! 不认识的 type 告警跳过——坏一个频道不殉别的频道。
//!
//! weixin 腿启动序（顺序有讲究）：
//! 1. 旧世界一次性迁移：`workflows/*/senders/*/session.json` 与家根
//!    `senders/*/session.json`（刀5 形状）里的 weixin 会话搬进频道家
//!    `channels/weixin/senders/<uid>/`——必须在 `set_sessions_root` 之前
//!    走（此后 token 扫描只看频道布局，旧文件成为死数据）。
//! 2. `set_sessions_root` → SessionWatcher 起（内部自带 5s respawn 拾
//!    新扫码，换绑同路拾取——文件字段即真源）。
//! 3. 桥循环：PluginMessage → 选 agent（账号 bind_agent 字段 →
//!    channel.toml default_agent → "system"）→ 每发信人一个串行锁
//!    （跨发信人并行；ACP 回合可能数分钟，不能全局串）。入站图片与文件
//!    本体按聊天对象隔离落盘到 `{AGINX_HOME}/jianmu/chats/<slug>/{Image,File}/YYYY-MM/`，
//!    不自动污染系统 `/home/photos/` 或 `/home/files/`（仅用户显式「保存到相册 / 另存到文件」才导出）。
//!
//! gw.json：`senders/<peer>/gw.json` {agent, session_id?}——该发信人当前
//! 挂在哪个 agent；`session_id` 仅作观测（引擎收割值）。HARNESS 后聊天面
//! 传 `conversation=<sender_id>`，不再回喂 sessionId/--resume。换绑后第一条
//! 消息弃旧状态开新线程。

use crate::acp::AcpClient;
use crate::config::{channels_root, ChannelConfig};
use crate::vocab::{home_dir, Channel, PluginContent, PluginMessage};
use anyhow::Result;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tracing::{error, info, warn};

/// 每发信人的引擎对话状态（落在 senders/<peer>/gw.json）。
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct GwState {
    agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session_id: Option<String>,
}

/// 扫出来的一个频道（目录名 + 根 + 配置）。
struct ChannelEntry {
    name: String,
    root: PathBuf,
    config: ChannelConfig,
}

pub fn run() -> Result<()> {
    // 日志：svcd 收 stderr——没装 subscriber 时 tracing 全静默（v0.1.0
    // 首装实抓：守护活着、日志零字节、桥黑箱）。默认 info，
    // RUST_LOG 可盖。
    let filter = std::env::var("RUST_LOG").unwrap_or_else(|_| "info".to_string());
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new(filter))
        .with_target(true)
        .init();

    let migrated_jm = baize_common::jianmu::migrate_legacy_channels_jianmu(&home_dir());
    if migrated_jm > 0 {
        info!(count = migrated_jm, "migrated legacy /home/channels/jianmu into /home/jianmu");
    }

    let root = channels_root();
    std::fs::create_dir_all(&root)?;

    let mut started: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut warned_unknown: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut idle_logged = false;

    loop {
        let channels = scan_channels(&root);
        if channels.is_empty() && !idle_logged {
            info!(
                root = %root.display(),
                "no channels installed yet — daemon watching /home/channels/ (aginx-channels login <名> 起号)"
            );
            idle_logged = true;
        }
        for ch in channels {
            if started.contains(&ch.name) {
                continue;
            }
            match ch.config.channel_type.as_str() {
                "weixin" => {
                    let name = ch.name.clone();
                    started.insert(name.clone());
                    std::thread::Builder::new()
                        .name(format!("channel-weixin-{name}"))
                        .spawn(move || weixin_channel_main(ch))
                        .map_err(|e| anyhow::anyhow!("spawn weixin channel thread: {e}"))?;
                }
                "wecom" | "feishu" | "dingtalk" => {
                    let name = ch.name.clone();
                    let ctype = ch.config.channel_type.clone();
                    started.insert(name.clone());
                    std::thread::Builder::new()
                        .name(format!("channel-{ctype}-{name}"))
                        .spawn(move || ws_channel_main(ch))
                        .map_err(|e| anyhow::anyhow!("spawn {ctype} channel thread: {e}"))?;
                }
                other => {
                    if warned_unknown.insert(ch.name.clone()) {
                        warn!(
                            channel = %ch.name,
                            r#type = %other,
                            "unknown channel type — no leg in this build, skipping"
                        );
                    }
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
}

/// 扫 `/home/channels/*/`：每个含 channel.toml（或空目录——播种后即频道）
/// 的目录是一个频道候选。
fn scan_channels(root: &Path) -> Vec<ChannelEntry> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(root) else {
        return out;
    };
    for entry in rd.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let root = entry.path();
        let config = ChannelConfig::load(&root);
        out.push(ChannelEntry { name, root, config });
    }
    out
}

/// weixin 频道腿主线（每频道一线程）。
fn weixin_channel_main(ch: ChannelEntry) {
    let root = ch.root;
    let name = ch.name;
    ChannelConfig::seed_default_file(&root, &name);

    let migrated = migrate_legacy_sessions(&root);
    if migrated > 0 {
        info!(count = migrated, root = %root.display(), "migrated legacy weixin sessions into the channel home");
    }

    // 从这里起，本进程的会话世界=频道布局（绑定=字段）。OnceLock 一次
    // 定型：出现第二个 weixin 目录是配置错误，如实告警不硬吃。
    crate::weixin::token::set_sessions_root(&root);
    let config = ch.config;
    info!(
        channel = %name,
        channel_type = "weixin",
        default_agent = %config.default_agent,
        concierge_mode = config.policy.concierge_mode,
        max_concierge_sessions = config.policy.max_concierge_sessions,
        root = %root.display(),
        "weixin channel online (SessionWatcher + ACP bridge)"
    );

    // Channel trait 的入站口是 tokio mpsc（channel.rs 线权）；桥线程从
    // async 上下文收，转发进 std 世界的处理线程（ACP 是阻塞 IO）。
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            error!(channel = %name, error = %e, "weixin channel runtime build failed");
            return;
        }
    };
    if let Err(e) = rt.block_on(bridge_loop("weixin".to_string(), root, config)) {
        error!(channel = %name, error = %e, "weixin channel bridge exited with error");
    }
}

/// wecom / feishu / dingtalk 频道腿主线（每频道一线程，动态 5s 拾取新扫码 bot）。
fn ws_channel_main(ch: ChannelEntry) {
    let root = ch.root;
    let name = ch.name;
    let ctype = ch.config.channel_type.clone();
    ChannelConfig::seed_default_file(&root, &ctype);

    info!(
        channel = %name,
        channel_type = %ctype,
        default_agent = %ch.config.default_agent,
        root = %root.display(),
        "outbound WS channel online (SessionWatcher + Jianmu/Agent bridge)"
    );

    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            error!(channel = %name, channel_type = %ctype, error = %e, "channel runtime build failed");
            return;
        }
    };
    if let Err(e) = rt.block_on(bridge_loop(ctype.clone(), root, ch.config)) {
        error!(channel = %name, channel_type = %ctype, error = %e, "channel bridge exited with error");
    }
}

struct QueuedReply {
    channel_type: String,
    bot_id: String,
    sender_id: String,
    thread_id: String,
    peer_uri: String,
    prompt: String,
    contact_mode: String,
    is_owner: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ReplyExecPolicy {
    agent: String,
    sandboxed: bool,
    allow_acp_fallback: bool,
    allow_media_markers: bool,
}

/// Kernel-level execution boundary for inbound channel auto-replies.
///
/// Hard security invariant (fail-closed):
/// - ONLY the explicitly bound owner WeChat account (`channel_type == "weixin" && is_owner`)
///   in `assistant` mode may invoke `system` (or an account-bound workflow), fall back to ACP,
///   or emit `[IMAGE:...]` / `[FILE:...]` local media markers.
/// - When a Directory Provider explicitly enables `policy.concierge_mode = true` on their
///   self-hosted WeChat iLink node, non-owner WeChat users route into `DIRECTORY_CONCIERGE_AGENT`
///   (`"directory_concierge"`), strictly sandboxed with zero host access and ACP/media disabled.
/// - EVERY other contact (personal Baize phones, `proxy` mode, WeCom/Feishu/DingTalk) is
///   unconditionally forced onto `GUEST_PROXY_AGENT` (`"guest_proxy"`), with ACP fallback and
///   local media-marker exfiltration hard-disabled.
#[cfg_attr(not(test), allow(dead_code))]
fn resolve_reply_execution_policy(
    channel_type: &str,
    is_owner: bool,
    contact_mode: &str,
    account_bind: Option<&str>,
    default_agent: &str,
) -> ReplyExecPolicy {
    resolve_reply_execution_policy_with_concierge(
        channel_type,
        is_owner,
        contact_mode,
        account_bind,
        default_agent,
        false,
    )
}

fn resolve_reply_execution_policy_with_concierge(
    channel_type: &str,
    is_owner: bool,
    contact_mode: &str,
    account_bind: Option<&str>,
    default_agent: &str,
    concierge_mode: bool,
) -> ReplyExecPolicy {
    let owner_assistant = channel_type.eq_ignore_ascii_case("weixin")
        && is_owner
        && contact_mode == baize_common::jianmu::WX_MODE_ASSISTANT;
    if owner_assistant {
        let agent = account_bind
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_agent)
            .to_string();
        ReplyExecPolicy {
            agent,
            sandboxed: false,
            allow_acp_fallback: true,
            allow_media_markers: true,
        }
    } else if concierge_mode
        && channel_type.eq_ignore_ascii_case("weixin")
        && !is_owner
        && contact_mode == baize_common::jianmu::WX_MODE_CONCIERGE
    {
        ReplyExecPolicy {
            agent: baize_common::jianmu::DIRECTORY_CONCIERGE_AGENT.to_string(),
            sandboxed: true,
            allow_acp_fallback: false,
            allow_media_markers: false,
        }
    } else {
        ReplyExecPolicy {
            agent: baize_common::jianmu::GUEST_PROXY_AGENT.to_string(),
            sandboxed: true,
            allow_acp_fallback: false,
            allow_media_markers: false,
        }
    }
}

#[derive(Default)]
struct SenderReplyQueue {
    running: bool,
    pending: Vec<QueuedReply>,
}

fn coalesce_prompts(batch: &[QueuedReply]) -> String {
    if batch.len() == 1 {
        return batch[0].prompt.clone();
    }
    let mut out = format!("用户连续发来 {} 条消息：\n", batch.len());
    for (i, item) in batch.iter().enumerate() {
        out.push_str(&format!("{}. {}\n", i + 1, item.prompt));
    }
    out
}

async fn bridge_loop(channel_type: String, root: PathBuf, config: ChannelConfig) -> Result<()> {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<PluginMessage>(1024);
    let mut _weixin_watcher: Option<crate::weixin::SessionWatcher> = None;

    match channel_type.as_str() {
        "weixin" => {
            let mut watcher = crate::weixin::SessionWatcher::new();
            if let Err(e) = watcher.start(tx) {
                anyhow::bail!("weixin SessionWatcher failed to start: {e}");
            }
            _weixin_watcher = Some(watcher);
            // Background concierge order-status poller (events/poll -> WeChat push) + iLink 24h expiry monitor
            let mon_root = root.clone();
            tokio::spawn(async move {
                concierge_monitor_loop(mon_root).await;
            });
        }
        "wecom" => {
            let w = crate::wecom::WecomSessionWatcher::new(root.clone());
            tokio::spawn(async move { w.run(tx).await });
        }
        "feishu" => {
            let w = crate::feishu::FeishuSessionWatcher::new(root.clone());
            tokio::spawn(async move { w.run(tx).await });
        }
        "dingtalk" => {
            let w = crate::dingtalk::DingTalkSessionWatcher::new(root.clone());
            tokio::spawn(async move { w.run(tx).await });
        }
        other => anyhow::bail!("unsupported channel_type: {other}"),
    }

    let acp = Arc::new(AcpClient::new());
    let queues: Arc<Mutex<HashMap<String, Arc<Mutex<SenderReplyQueue>>>>> =
        Arc::new(Mutex::new(HashMap::new()));
    let root = Arc::new(root);
    let mut config = Arc::new(config);
    let cfg_file = root.join("channel.toml");
    let mut last_cfg_mtime = std::fs::metadata(&cfg_file).and_then(|m| m.modified()).ok();

    while let Some(msg) = rx.recv().await {
        // Hot-reload `<root>/channel.toml` by mtime so enabling `concierge_mode = true` or
        // updating `daily_turns_limit` on a running Baize phone takes effect immediately (fixes P0-3!).
        let cur_mtime = std::fs::metadata(&cfg_file).and_then(|m| m.modified()).ok();
        if cur_mtime != last_cfg_mtime {
            last_cfg_mtime = cur_mtime;
            let reloaded = ChannelConfig::load(&root);
            info!(
                channel = %channel_type,
                concierge_mode = reloaded.policy.concierge_mode,
                daily_turns_limit = reloaded.policy.daily_turns_limit,
                "hot-reloaded channel.toml"
            );
            config = Arc::new(reloaded);
        }
        // 入站门（仅 weixin 沿用 bound_only：ilink 绑定账号才放行；
        // wecom/feishu/dingtalk 为企业/工作机器人，默认按「白泽代聊」隐私隔离接待所有来信联系人）。
        if channel_type == "weixin"
            && config.policy.bound_only
            && !crate::weixin::token::WEIXIN_STATE.is_bound_sender(&msg.sender_id)
        {
            info!(
                sender = %msg.sender_id,
                thread = ?msg.thread_id,
                "dropped message from unbound sender (bound_only)"
            );
            continue;
        }

        // Phase 1（毫秒级即时归档，绝不被 LLM 回合锁阻塞）：
        let Some(queued) = archive_inbound_message(
            &channel_type,
            &root,
            &msg,
            config.policy.concierge_mode,
        ) else {
            continue;
        };

        // Phase 2（按发信人串行 + 突发合批）：
        let sender_id = queued.sender_id.clone();
        let q_key = format!("{channel_type}:{sender_id}");
        let q_arc = {
            let mut map = queues.lock().unwrap();
            map.entry(q_key)
                .or_insert_with(|| Arc::new(Mutex::new(SenderReplyQueue::default())))
                .clone()
        };
        let should_spawn = {
            let mut q = q_arc.lock().unwrap();
            q.pending.push(queued);
            if q.running {
                false
            } else {
                q.running = true;
                true
            }
        };
        if !should_spawn {
            continue;
        }
        let acp = acp.clone();
        let cfg = config.clone();
        let root = root.clone();
        std::thread::Builder::new()
            .name(format!("ch-bridge-{channel_type}-{sender_id}"))
            .spawn(move || loop {
                let batch = {
                    let mut q = q_arc.lock().unwrap();
                    if q.pending.is_empty() {
                        q.running = false;
                        break;
                    }
                    std::mem::take(&mut q.pending)
                };
                let combined_prompt = coalesce_prompts(&batch);
                let last = &batch[batch.len() - 1];
                let batch_is_owner = batch.iter().all(|x| x.is_owner);
                let batch_mode = if batch
                    .iter()
                    .all(|x| x.contact_mode == baize_common::jianmu::WX_MODE_ASSISTANT)
                {
                    baize_common::jianmu::WX_MODE_ASSISTANT
                } else if batch
                    .iter()
                    .all(|x| x.contact_mode == baize_common::jianmu::WX_MODE_CONCIERGE)
                {
                    baize_common::jianmu::WX_MODE_CONCIERGE
                } else {
                    baize_common::jianmu::WX_MODE_PROXY
                };
                if let Err(e) = run_agent_reply(
                    &last.channel_type,
                    &root,
                    &cfg,
                    &acp,
                    &last.bot_id,
                    &last.sender_id,
                    &last.thread_id,
                    &last.peer_uri,
                    batch_is_owner,
                    batch_mode,
                    &combined_prompt,
                ) {
                    error!(
                        channel = %last.channel_type,
                        sender = %last.sender_id,
                        error = %e,
                        "bridge turn failed"
                    );
                }
            })
            .ok();
    }
    Ok(())
}

/// Phase 1：即时归档入站图文并写入建木会话账本（永不等待 LLM）。
/// 返回 `Some(QueuedReply)` 表示该联系人模式需要白泽应答；`None` 表示 `direct` 模式到此结束。
fn archive_inbound_message(
    channel_type: &str,
    root: &Path,
    msg: &PluginMessage,
    concierge_mode: bool,
) -> Option<QueuedReply> {
    let home = home_dir();
    archive_inbound_message_in_with_concierge(&home, channel_type, root, msg, concierge_mode)
}

#[cfg_attr(not(test), allow(dead_code))]
fn archive_inbound_message_in(
    home: &Path,
    channel_type: &str,
    root: &Path,
    msg: &PluginMessage,
) -> Option<QueuedReply> {
    archive_inbound_message_in_with_concierge(home, channel_type, root, msg, false)
}

fn archive_inbound_message_in_with_concierge(
    home: &Path,
    channel_type: &str,
    root: &Path,
    msg: &PluginMessage,
    concierge_mode: bool,
) -> Option<QueuedReply> {
    let thread_id = format!("{channel_type}:{}", msg.sender_id);
    let ext_id = (!msg.platform_message_id.trim().is_empty())
        .then(|| format!("{channel_type}:{}", msg.platform_message_id.trim()));
    if let Some(ref ext) = ext_id
        && baize_common::jianmu::has_external_id(home, &thread_id, ext)
    {
        info!(
            channel = %channel_type,
            sender = %msg.sender_id,
            platform_msg_id = %msg.platform_message_id,
            "duplicate platform_message_id skipped before media save"
        );
        return None;
    }
    let transport = baize_common::jianmu::transport_for_channel(channel_type);
    let peer_uri = if channel_type == "weixin" {
        format!("weixin://{}", msg.sender_id)
    } else if msg.bot_id.trim().is_empty() {
        format!("{channel_type}://{}", msg.sender_id)
    } else {
        format!("{channel_type}://{}/{}", msg.bot_id, msg.sender_id)
    };
    let jm_profile = baize_common::jianmu::read_profile(home);

    let (is_owner, contact_mode, sender_label) = if channel_type == "weixin" {
        let sender_ids = baize_common::jianmu::list_weixin_sender_uids(home);
        let acc_idx = sender_ids
            .iter()
            .position(|s| s == &msg.sender_id)
            .unwrap_or(0);
        let is_owner = baize_common::jianmu::is_owner_weixin_uid(home, &jm_profile, &msg.sender_id);
        let m = if concierge_mode && !is_owner && is_concierge_bound_session(root, &msg.sender_id) {
            baize_common::jianmu::WX_MODE_CONCIERGE.to_string()
        } else {
            baize_common::jianmu::effective_weixin_mode(
                home,
                &jm_profile,
                &msg.sender_id,
                is_owner,
            )
            .to_string()
        };
        let lbl =
            baize_common::jianmu::effective_weixin_alias(home, &msg.sender_id, is_owner, acc_idx);
        (is_owner, m, lbl)
    } else {
        let _ = baize_common::jianmu::ensure_channel_chat_meta(
            home,
            channel_type,
            &msg.bot_id,
            &msg.sender_id,
            &msg.sender_name,
        );
        let m = baize_common::jianmu::effective_channel_mode(
            home,
            &jm_profile,
            channel_type,
            &msg.sender_id,
            false,
        )
        .to_string();
        let lbl = baize_common::jianmu::effective_channel_alias(
            home,
            channel_type,
            &msg.sender_id,
            &msg.sender_name,
        );
        (false, m, lbl)
    };
    let expose_local_paths =
        channel_type == "weixin" && is_owner && contact_mode == baize_common::jianmu::WX_MODE_ASSISTANT;

    let chan_label = baize_common::jianmu::channel_descriptor_for(channel_type).short_name;
    let img_tag = match channel_type {
        "weixin" => "wx",
        "wecom" => "wc",
        "feishu" => "fs",
        "dingtalk" => "dd",
        _ => "ch",
    };

    let (text, inbound_kind, saved_path, filename, size) = match &msg.content {
        PluginContent::Text(t) => (t.clone(), "text", None, None, None),
        PluginContent::Voice { .. } => (
            "（收到一条语音消息）".to_string(),
            "voice",
            None,
            None,
            None,
        ),
        PluginContent::Image { caption, data, .. } => {
            let saved = data.as_deref().and_then(|b| {
                baize_common::jianmu::save_chat_image(home, &thread_id, img_tag, b).ok()
            });
            match saved {
                Some((path, fname)) => {
                    let sz = data.as_deref().map_or(0, <[u8]>::len) as u64;
                    let cap = caption.as_deref().unwrap_or("").trim();
                    let path_note = if expose_local_paths {
                        format!("，已存入建木会话目录 {}", path.display())
                    } else {
                        String::new()
                    };
                    let prompt = if cap.is_empty() {
                        format!("收到{chan_label}图片 {fname}（{sz} B）{path_note}")
                    } else {
                        format!("收到{chan_label}图片 {fname}（{sz} B，附言：{cap}）{path_note}")
                    };
                    (
                        prompt,
                        "image",
                        Some(path.to_string_lossy().to_string()),
                        Some(fname),
                        Some(sz),
                    )
                }
                None => (
                    "（收到图片：下载失败，未能落盘，请重发）".to_string(),
                    "image",
                    None,
                    None,
                    None,
                ),
            }
        }
        PluginContent::File { filename, data, .. } => {
            match save_inbound_chat_file(home, &thread_id, filename, data.as_deref()) {
                Some((path, fname)) => {
                    let sz = data.as_deref().map_or(0, <[u8]>::len) as u64;
                    let prompt = if expose_local_paths {
                        format!("收到文件 {fname}（{sz} B），已存入建木会话文件 {}", path.display())
                    } else {
                        format!("收到文件 {fname}（{sz} B）")
                    };
                    (
                        prompt,
                        "file",
                        Some(path.to_string_lossy().to_string()),
                        Some(fname),
                        Some(sz),
                    )
                }
                None => (
                    format!(
                        "（收到文件 {filename}：本体未落盘——下载失败或文件名不可用，请重发）"
                    ),
                    "file",
                    None,
                    Some(filename.clone()),
                    None,
                ),
            }
        }
        PluginContent::Video {
            duration_seconds,
            caption,
            data,
            ..
        } => {
            let saved = data.as_deref().and_then(|b| {
                baize_common::jianmu::save_chat_video(home, &thread_id, img_tag, b).ok()
            });
            match saved {
                Some((path, fname)) => {
                    let sz = data.as_deref().map_or(0, <[u8]>::len) as u64;
                    let dur_note = duration_seconds
                        .filter(|&d| d > 0)
                        .map(|d| format!("，{d}s"))
                        .unwrap_or_default();
                    let cap = caption.as_deref().unwrap_or("").trim();
                    let path_note = if expose_local_paths {
                        format!("，已存入建木会话目录 {}", path.display())
                    } else {
                        String::new()
                    };
                    let prompt = if cap.is_empty() {
                        format!("收到{chan_label}视频 {fname}（{sz} B{dur_note}）{path_note}")
                    } else {
                        format!("收到{chan_label}视频 {fname}（{sz} B{dur_note}，附言：{cap}）{path_note}")
                    };
                    (
                        prompt,
                        "video",
                        Some(path.to_string_lossy().to_string()),
                        Some(fname),
                        Some(sz),
                    )
                }
                None => (
                    "（收到视频：下载失败，未能落盘，请重发）".to_string(),
                    "video",
                    None,
                    None,
                    None,
                ),
            }
        }
        other => (
            format!("（暂不支持的消息类型 {other:?}）"),
            "text",
            None,
            None,
            None,
        ),
    };

    let display_text = match inbound_kind {
        "image" if saved_path.is_some() => match &msg.content {
            PluginContent::Image {
                caption: Some(c), ..
            } if !c.trim().is_empty() => c.clone(),
            _ => String::new(),
        },
        "video" if saved_path.is_some() => match &msg.content {
            PluginContent::Video {
                caption: Some(c), ..
            } if !c.trim().is_empty() => c.clone(),
            _ => String::new(),
        },
        "file" if saved_path.is_some() => String::new(),
        _ => text.clone(),
    };
    let saved_path_for_cleanup = saved_path.clone();
    let inserted = baize_common::jianmu::append_message_idempotent(
        home,
        &baize_common::jianmu::JianmuMessage {
            id: baize_common::jianmu::new_msg_id(),
            thread_id: thread_id.clone(),
            transport,
            peer_uri: peer_uri.clone(),
            direction: "in".into(),
            sender: sender_label.clone(),
            ts: baize_common::jianmu::now_unix_secs(),
            kind: inbound_kind.into(),
            text: display_text,
            saved_path,
            filename,
            size,
            external_id: ext_id,
            status: Some(baize_common::jianmu::MSG_STATUS_SENT.into()),
        },
    )
    .unwrap_or(true);
    if !inserted {
        if let Some(ref p) = saved_path_for_cleanup {
            let _ = std::fs::remove_file(p);
        }
        info!(
            channel = %channel_type,
            sender = %msg.sender_id,
            platform_msg_id = %msg.platform_message_id,
            "duplicate platform_message_id ignored idempotently by jianmu ledger"
        );
        return None;
    }

    if contact_mode == baize_common::jianmu::WX_MODE_DIRECT {
        info!(
            channel = %channel_type,
            sender = %msg.sender_id,
            alias = %sender_label,
            kind = inbound_kind,
            "contact mode=direct — archived to jianmu without auto-reply"
        );
        return None;
    }
    let prompt_for_agent = if !expose_local_paths {
        format!(
            "[外部{chan_label}联系人「{sender_label}」来信]\n{text}"
        )
    } else {
        text
    };
    Some(QueuedReply {
        channel_type: channel_type.to_string(),
        bot_id: msg.bot_id.clone(),
        sender_id: msg.sender_id.clone(),
        thread_id,
        peer_uri,
        prompt: prompt_for_agent,
        contact_mode,
        is_owner,
    })
}

/// Phase 2：按发信人串行调原生 aginx-agent / ACP 并发送回信（不阻塞入站归档）。
#[allow(clippy::too_many_arguments)]
fn run_agent_reply(
    channel_type: &str,
    root: &Path,
    config: &ChannelConfig,
    acp: &AcpClient,
    bot_id: &str,
    sender_id: &str,
    thread_id: &str,
    peer_uri: &str,
    is_owner: bool,
    contact_mode: &str,
    prompt_for_agent: &str,
) -> Result<()> {
    let home = home_dir();
    let transport = baize_common::jianmu::transport_for_channel(channel_type);

    let account_bind = match channel_type {
        "weixin" => crate::weixin::token::WEIXIN_STATE
            .bots
            .iter()
            .find(|e| e.value().bot_id == bot_id)
            .and_then(|e| e.value().bind_agent.clone())
            .filter(|a| !a.is_empty()),
        "wecom" => crate::wecom::find_bind_agent(root, bot_id),
        "feishu" => crate::feishu::find_bind_agent(root, bot_id),
        "dingtalk" => crate::dingtalk::find_bind_agent(root, bot_id),
        _ => None,
    };
    let exec_policy = resolve_reply_execution_policy_with_concierge(
        channel_type,
        is_owner,
        contact_mode,
        account_bind.as_deref(),
        &config.default_agent,
        config.policy.concierge_mode,
    );
    let agent = exec_policy.agent.clone();

    let conv_id = if agent == baize_common::jianmu::DIRECTORY_CONCIERGE_AGENT {
        format!("concierge:{sender_id}")
    } else if channel_type == "weixin" {
        sender_id.to_string()
    } else {
        format!("{channel_type}:{sender_id}")
    };
    let gw_path = gw_json_path(root, sender_id);
    let mut gw = read_gw(&gw_path);
    if !gw.agent.is_empty() && gw.agent != agent {
        info!(channel = %channel_type, sender = %sender_id, from = %gw.agent, to = %agent, "rebound — starting a fresh engine session");
        gw = GwState::default();
    }

    info!(
        channel = %channel_type,
        sender = %sender_id,
        agent = %agent,
        sandboxed = exec_policy.sandboxed,
        is_owner,
        contact_mode,
        conversation = %conv_id,
        "bridge turn"
    );
    let quota_hit = if agent == baize_common::jianmu::DIRECTORY_CONCIERGE_AGENT
        && config.policy.daily_turns_limit > 0
    {
        !consume_concierge_daily_quota(&home, sender_id, config.policy.daily_turns_limit)
    } else {
        false
    };
    let agent_sock = PathBuf::from(baize_common::DEFAULT_AGENT_SOCKET);
    let (mut reply_text, reply_media) = if quota_hit {
        (
            format!(
                "今日体验额度已用完（{}/{} 轮），明天自动恢复；若想无限使用，可购买自己的白泽手机并导出偏好无缝迁移。",
                config.policy.daily_turns_limit, config.policy.daily_turns_limit
            ),
            Vec::new(),
        )
    } else if agent_sock.exists() {
        match baize_common::send_agent_prompt(
            &agent_sock,
            &agent,
            &conv_id,
            prompt_for_agent,
            std::time::Duration::from_secs(300),
            |_| {},
        ) {
            Ok(r) => {
                let (clean_text, raw_media) = crate::acp::extract_media_markers(&r.reply);
                let media = if exec_policy.allow_media_markers {
                    raw_media
                } else {
                    if !raw_media.is_empty() {
                        warn!(
                            channel = %channel_type,
                            sender = %sender_id,
                            blocked_count = raw_media.len(),
                            "security block: dropped media markers from sandboxed guest_proxy reply"
                        );
                    }
                    Vec::new()
                };
                gw.agent = agent;
                write_gw(&gw_path, &gw);
                (clean_text, media)
            }
            Err(e) => {
                if !exec_policy.allow_acp_fallback {
                    warn!(
                        channel = %channel_type,
                        sender = %sender_id,
                        error = %e,
                        "sandboxed guest_proxy turn failed — ACP fallback forbidden"
                    );
                    (
                        "收到你的消息了，主人目前不太方便，稍后看到会亲自回复你。".to_string(),
                        Vec::new(),
                    )
                } else {
                    warn!(channel = %channel_type, sender = %sender_id, error = %e, "native aginx-agent failed, falling back to ACP");
                    match acp.prompt(&agent, prompt_for_agent, Some(&conv_id)) {
                        Ok(r) => {
                            gw.agent = agent;
                            gw.session_id = r.session_id;
                            write_gw(&gw_path, &gw);
                            (r.text, r.media)
                        }
                        Err(ae) => {
                            warn!(channel = %channel_type, sender = %sender_id, error = %ae, "ACP turn failed — replying honestly");
                            (format!("（白泽频道开小差：{ae}）"), Vec::new())
                        }
                    }
                }
            }
        }
    } else if !exec_policy.allow_acp_fallback {
        warn!(
            channel = %channel_type,
            sender = %sender_id,
            "aginx-agent socket unavailable for sandboxed guest_proxy — ACP fallback forbidden"
        );
        (
            "收到你的消息了，主人目前不太方便，稍后看到会亲自回复你。".to_string(),
            Vec::new(),
        )
    } else {
        match acp.prompt(&agent, prompt_for_agent, Some(&conv_id)) {
            Ok(r) => {
                gw.agent = agent;
                gw.session_id = r.session_id;
                write_gw(&gw_path, &gw);
                (r.text, r.media)
            }
            Err(e) => {
                warn!(channel = %channel_type, sender = %sender_id, agent = %agent, error = %e, "ACP turn failed — replying honestly");
                (format!("（频道桥开小差：{e}）"), Vec::new())
            }
        }
    };

    if reply_text.trim().is_empty() && reply_media.is_empty() {
        warn!(channel = %channel_type, sender = %sender_id, "engine reply empty — sending honest fallback");
        reply_text = "（白泽本轮执行完毕但未生成正文回复，回复「继续」即可接着处理。）".to_string();
    }

    if !reply_text.trim().is_empty() {
        match channel_type {
            "weixin" => {
                let watcher = crate::weixin::SessionWatcher::new();
                watcher
                    .send(bot_id, sender_id, &reply_text)
                    .map_err(|e| anyhow::anyhow!("weixin send failed: {e}"))?;
            }
            "wecom" => {
                crate::wecom::send_reply(root, bot_id, sender_id, &reply_text)
                    .map_err(|e| anyhow::anyhow!("wecom send failed: {e}"))?;
            }
            "feishu" => {
                crate::feishu::send_reply(root, bot_id, sender_id, &reply_text)
                    .map_err(|e| anyhow::anyhow!("feishu send failed: {e}"))?;
            }
            "dingtalk" => {
                crate::dingtalk::send_reply(root, bot_id, sender_id, &reply_text)
                    .map_err(|e| anyhow::anyhow!("dingtalk send failed: {e}"))?;
            }
            other => anyhow::bail!("unsupported reply channel: {other}"),
        }
        let _ = baize_common::jianmu::append_message(
            &home,
            &baize_common::jianmu::JianmuMessage {
                id: baize_common::jianmu::new_msg_id(),
                thread_id: thread_id.to_string(),
                transport: transport.clone(),
                peer_uri: peer_uri.to_string(),
                direction: "out".into(),
                sender: "白泽".into(),
                ts: baize_common::jianmu::now_unix_secs(),
                kind: "text".into(),
                text: reply_text.clone(),
                saved_path: None,
                filename: None,
                size: None,
                status: Some(baize_common::jianmu::MSG_STATUS_SENT.into()),
                ..Default::default()
            },
        );
    }
    if channel_type == "weixin" {
        let watcher = crate::weixin::SessionWatcher::new();
        for m in &reply_media {
            let path = std::path::Path::new(&m.path);
            if !path.is_file() {
                warn!(sender = %sender_id, path = %m.path, "ACP media path missing — skip");
                continue;
            }
            info!(
                sender = %sender_id,
                kind = m.kind.as_str(),
                path = %m.path,
                "ACP media → CDN upload+send"
            );
            watcher
                .send_media(bot_id, sender_id, path, Some(m.kind.as_str()))
                .map_err(|e| anyhow::anyhow!("weixin send media failed: {e}"))?;
            let fname = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string());
            let sz = std::fs::metadata(path).ok().map(|md| md.len());
            let _ = baize_common::jianmu::append_message(
                &home,
                &baize_common::jianmu::JianmuMessage {
                    id: baize_common::jianmu::new_msg_id(),
                    thread_id: thread_id.to_string(),
                    transport: transport.clone(),
                    peer_uri: peer_uri.to_string(),
                    direction: "out".into(),
                    sender: "白泽".into(),
                    ts: baize_common::jianmu::now_unix_secs(),
                    kind: m.kind.as_str().into(),
                    text: String::new(),
                    saved_path: Some(m.path.clone()),
                    filename: fname,
                    size: sz,
                    status: Some(baize_common::jianmu::MSG_STATUS_SENT.into()),
                    ..Default::default()
                },
            );
        }
    }
    Ok(())
}

fn gw_json_path(root: &Path, sender: &str) -> PathBuf {
    root.join("senders").join(sender).join("gw.json")
}

/// 入站文件按聊天对象隔离落盘到 `{AGINX_HOME}/jianmu/chats/<slug>/File/YYYY-MM/<净化名>`
/// （同名自动 `_2` 保留历史，绝不自动污染 `/home/files/`）。
fn save_inbound_chat_file(
    home: &Path,
    thread_id: &str,
    filename: &str,
    data: Option<&[u8]>,
) -> Option<(PathBuf, String)> {
    let bytes = data?;
    match baize_common::jianmu::save_chat_file(home, thread_id, filename, bytes) {
        Ok((path, fname)) => {
            info!(path = %path.display(), size = bytes.len(), "inbound chat file archived under /home/jianmu");
            Some((path, fname))
        }
        Err(e) => {
            warn!(filename = %filename, error = %e, "inbound chat file archive failed");
            None
        }
    }
}

fn read_gw(path: &Path) -> GwState {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_gw(path: &Path, gw: &GwState) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(gw) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, &json).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

/// 一次性旧世界迁移（weixin 腿每次启动跑，幂等：目标在=只清源）。
/// 扫两处 legacy 布局：`workflows/*/senders/*/session.json`（分身轴）
/// 与 `senders/*/session.json`（家根，刀5 v0.1.12 搬家后的落点）。
/// 绑定语义随迁翻转：legacy 目录=真源 → 频道字段=真源（迁移时把
/// 目录名写进 bind_agent 字段，文件自带绑定）。
fn migrate_legacy_sessions(root: &Path) -> usize {
    let home = home_dir();
    let mut moved = 0;

    // (path, dir_asserted_agent) 收集
    let mut legacy: Vec<(PathBuf, Option<String>)> = Vec::new();
    if let Ok(workflows) = std::fs::read_dir(home.join("workflows")) {
        for agent_entry in workflows.flatten() {
            let agent = agent_entry.file_name().to_string_lossy().to_string();
            if let Ok(senders) = std::fs::read_dir(agent_entry.path().join("senders")) {
                for s in senders.flatten() {
                    let p = s.path().join("session.json");
                    if p.is_file() {
                        legacy.push((p, Some(agent.clone())));
                    }
                }
            }
        }
    }
    if let Ok(senders) = std::fs::read_dir(home.join("senders")) {
        for s in senders.flatten() {
            let p = s.path().join("session.json");
            if p.is_file() {
                legacy.push((p, None)); // 家根无分身可依，信文件字段
            }
        }
    }

    for (path, dir_agent) in legacy {
        let Ok(content) = std::fs::read_to_string(&path) else { continue };
        let Ok(mut tf) = serde_json::from_str::<crate::weixin::models::BotTokenFile>(&content)
        else {
            continue;
        };
        if tf.channel != "weixin" {
            continue;
        }
        // 目录断言优先（legacy 不变式），家根信字段本身。
        if let Some(a) = dir_agent {
            tf.bind_agent = Some(a);
        }
        let key = tf.user_id.clone().unwrap_or_else(|| tf.bot_id.clone());
        let dest = root.join("senders").join(&key).join("session.json");
        if !dest.exists() {
            if let Some(parent) = dest.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let Ok(json) = serde_json::to_string_pretty(&tf) else {
                warn!(path = %path.display(), "migration serialize failed — keeping source");
                continue;
            };
            let tmp = dest.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_err() || std::fs::rename(&tmp, &dest).is_err() {
                warn!(path = %path.display(), "migration write failed — keeping source");
                let _ = std::fs::remove_file(&tmp);
                continue;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o600));
            }
        }
        // 频道世界接管；旧文件退场（防 legacy 扫描复活双份）。
        let _ = std::fs::remove_file(&path);
        moved += 1;
        info!(src = %path.display(), dest = %dest.display(), "session migrated to channel home");
    }
    moved
}

/// Check whether a WeChat sender onboarded via `/join` (session.json has `bind_agent == "directory_concierge"`).
/// Ensures personal phone friends in `direct` / `proxy` mode are NEVER hijacked when the device
/// simultaneously acts as a Seed Operator!
fn is_concierge_bound_session(root: &Path, sender_id: &str) -> bool {
    let senders_dir = root.join("senders");
    let direct = senders_dir.join(sender_id).join("session.json");
    if let Ok(raw) = std::fs::read_to_string(&direct)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
    {
        return v.get("bind_agent").and_then(|x| x.as_str())
            == Some(baize_common::jianmu::DIRECTORY_CONCIERGE_AGENT);
    }
    let Ok(rd) = std::fs::read_dir(&senders_dir) else {
        return false;
    };
    for entry in rd.flatten() {
        let p = entry.path().join("session.json");
        if let Ok(raw) = std::fs::read_to_string(&p)
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw)
            && v.get("user_id").and_then(|x| x.as_str()) == Some(sender_id)
        {
            return v.get("bind_agent").and_then(|x| x.as_str())
                == Some(baize_common::jianmu::DIRECTORY_CONCIERGE_AGENT);
        }
    }
    false
}

/// Deterministic guest directory slug matching `aginx-agent` & `baize-registry operator`.
fn concierge_guest_slug(sender_id: &str) -> String {
    let conv = format!("concierge:{}", sender_id.trim());
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for &b in conv.as_bytes() {
        h1 ^= b as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 = h2.wrapping_mul(0x100000001b3);
        h2 ^= b as u64;
    }
    format!("u_{h1:016x}{h2:08x}")
}

fn utc_today_ymd() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

/// Check & increment a hosted concierge guest's daily turn count (`quota.json`).
/// Returns `true` if allowed, `false` when `daily_limit` is reached.
fn consume_concierge_daily_quota(home: &Path, sender_id: &str, daily_limit: usize) -> bool {
    if daily_limit == 0 {
        return true;
    }
    let today = utc_today_ymd();
    let dir = home
        .join("directory")
        .join("users")
        .join(concierge_guest_slug(sender_id));
    let qp = dir.join("quota.json");
    let current = std::fs::read_to_string(&qp)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| {
            if v.get("date").and_then(|x| x.as_str()) == Some(today.as_str()) {
                v.get("turns").and_then(|x| x.as_u64()).map(|n| n as usize)
            } else {
                Some(0)
            }
        })
        .unwrap_or(0);
    if current >= daily_limit {
        return false;
    }
    let _ = std::fs::create_dir_all(&dir);
    let next = serde_json::json!({ "date": today, "turns": current + 1 });
    let tmp = qp.with_extension("json.tmp");
    if std::fs::write(&tmp, next.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &qp);
    }
    true
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActiveOrderWatch {
    agent_uri: String,
    merchant_name: String,
    token: String,
    sender_id: String,
    #[serde(default)]
    bot_id: String,
    #[serde(default)]
    cursor: String,
    expires_at: i64,
}

/// Background monitor for Seed Operator WeChat iLink nodes (zero inbound ports):
/// 1) Polls `events/poll` on active merchant orders and pushes live status updates ("已出餐/骑手出发") to WeChat guests;
/// 2) Detects concierge iLink sessions nearing 24h expiry (<2h) and records operator alerts + sends gentle re-scan notice.
async fn concierge_monitor_loop(weixin_root: PathBuf) {
    let mut warned_expiries: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut ticker = tokio::time::interval(std::time::Duration::from_secs(20));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        ticker.tick().await;
        let cfg = ChannelConfig::load(&weixin_root);
        if !cfg.policy.concierge_mode {
            continue;
        }
        let home = home_dir();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        // 1. Outbound `events/poll` on active concierge orders -> push directly to WeChat guest
        let watch_path = home.join("directory").join("active_order_watches.json");
        if let Ok(raw) = std::fs::read_to_string(&watch_path)
            && let Ok(mut watches) = serde_json::from_str::<Vec<ActiveOrderWatch>>(&raw)
        {
            let before = watches.len();
            watches.retain(|w| w.expires_at > now);
            let mut dirty = watches.len() != before;

            for w in &mut watches {
                let Ok(parsed) = baize_acp::AgentUrl::parse(&w.agent_uri) else {
                    continue;
                };
                let cur = (!w.cursor.trim().is_empty()).then_some(w.cursor.as_str());
                let tok = (!w.token.trim().is_empty()).then_some(w.token.as_str());
                if let Ok(poll) = baize_acp::poll_events(
                    &parsed,
                    tok,
                    cur,
                    1,
                    std::time::Duration::from_secs(6),
                )
                .await
                {
                    if poll.cursor != w.cursor && !poll.cursor.is_empty() {
                        w.cursor = poll.cursor;
                        dirty = true;
                    }
                    for ev in poll.events {
                        let body = if !ev.text.trim().is_empty() {
                            ev.text.clone()
                        } else if let Some(ref c) = ev.card {
                            format!("{}：{}", c.title, c.summary)
                        } else {
                            continue;
                        };
                        let push_txt = format!("【{} · 订单动态】{}", w.merchant_name, body);
                        let watcher = crate::weixin::SessionWatcher::new();
                        let _ = watcher.send(&w.bot_id, &w.sender_id, &push_txt);
                    }
                }
            }
            if dirty
                && let Ok(s) = serde_json::to_string_pretty(&watches)
            {
                let tmp = watch_path.with_extension("json.tmp");
                if std::fs::write(&tmp, s).is_ok() {
                    let _ = std::fs::rename(&tmp, &watch_path);
                }
            }
        }

        // 2. iLink 24h expiry monitor for hosted concierge sessions (alerts operator + notifies guest once)
        if let Ok(rd) = std::fs::read_dir(weixin_root.join("senders")) {
            let alerts_path = home.join("operator").join("alerts.jsonl");
            for entry in rd.flatten() {
                let p = entry.path().join("session.json");
                let Ok(raw) = std::fs::read_to_string(&p) else {
                    continue;
                };
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
                    continue;
                };
                if v.get("bind_agent").and_then(|x| x.as_str())
                    != Some(baize_common::jianmu::DIRECTORY_CONCIERGE_AGENT)
                {
                    continue;
                }
                let exp = v.get("expires_at").and_then(|x| x.as_i64()).unwrap_or(0);
                let uid = v.get("user_id").and_then(|x| x.as_str()).unwrap_or("");
                let bid = v.get("bot_id").and_then(|x| x.as_str()).unwrap_or("");
                if uid.is_empty() || exp <= 0 {
                    continue;
                }
                let rem = exp - now;
                let warn_key = format!("{uid}:{exp}");
                if rem > 0 && rem < 7200 && warned_expiries.insert(warn_key) {
                    if let Some(par) = alerts_path.parent() {
                        let _ = std::fs::create_dir_all(par);
                    }
                    if let Ok(mut f) = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&alerts_path)
                    {
                        use std::io::Write;
                        let _ = writeln!(
                            f,
                            "{}",
                            serde_json::json!({
                                "ts": now,
                                "kind": "ilink_expiring_soon",
                                "userId": uid,
                                "remainingSecs": rem,
                            })
                        );
                    }
                    let watcher = crate::weixin::SessionWatcher::new();
                    let _ = watcher.send(
                        bid,
                        uid,
                        "【温馨提示】当前微信连接即将在 2 小时内到期，如后续收不到回复，重新扫码本白泽站的 /join 入口即可秒续连（您的口味偏好会自动保留）。",
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inbound_chat_file_isolates_per_partner_without_touching_system_files() {
        let base = std::env::temp_dir().join(format!("aginx-ch-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (p, fname) = save_inbound_chat_file(
            &base,
            "weixin:alice@im.wechat",
            "../../../etc/passwd",
            Some(b"body".as_slice()),
        )
        .expect("save ok");
        assert_eq!(fname, "passwd");
        assert!(p.starts_with(base.join("jianmu/chats/wx-alice_im.wechat/File")));
        assert!(!base.join("files").exists(), "must not auto-dump into /home/files");
        assert_eq!(std::fs::read(&p).unwrap(), b"body");

        // 同名自动 _2 保留历史不覆写
        let (p2, fname2) = save_inbound_chat_file(
            &base,
            "weixin:alice@im.wechat",
            "/etc/passwd",
            Some(b"new".as_slice()),
        )
        .expect("collision save ok");
        assert_eq!(fname2, "passwd_2");
        assert_eq!(std::fs::read(&p).unwrap(), b"body");
        assert_eq!(std::fs::read(&p2).unwrap(), b"new");

        // CDN 下载失败（data=None）不落盘；坏名字不落盘
        assert!(save_inbound_chat_file(&base, "weixin:alice", "x.md", None).is_none());
        assert!(save_inbound_chat_file(&base, "weixin:alice", "..", Some(b"y".as_slice())).is_none());
        assert!(std::fs::remove_dir_all(&base).is_ok());
    }

    #[test]
    fn burst_prompts_coalesce_into_single_ordered_turn() {
        let one = vec![QueuedReply {
            channel_type: "weixin".into(),
            bot_id: String::new(),
            sender_id: "u1".into(),
            thread_id: "weixin:u1".into(),
            peer_uri: "weixin://u1".into(),
            prompt: "单张图".into(),
            contact_mode: baize_common::jianmu::WX_MODE_ASSISTANT.into(),
            is_owner: true,
        }];
        assert_eq!(coalesce_prompts(&one), "单张图");

        let burst = vec![
            QueuedReply {
                channel_type: "feishu".into(),
                bot_id: "cli_1".into(),
                sender_id: "ou_1".into(),
                thread_id: "feishu:ou_1".into(),
                peer_uri: "feishu://cli_1/ou_1".into(),
                prompt: "图 1".into(),
                contact_mode: baize_common::jianmu::WX_MODE_PROXY.into(),
                is_owner: false,
            },
            QueuedReply {
                channel_type: "feishu".into(),
                bot_id: "cli_1".into(),
                sender_id: "ou_1".into(),
                thread_id: "feishu:ou_1".into(),
                peer_uri: "feishu://cli_1/ou_1".into(),
                prompt: "图 2".into(),
                contact_mode: baize_common::jianmu::WX_MODE_PROXY.into(),
                is_owner: false,
            },
        ];
        let merged = coalesce_prompts(&burst);
        assert!(merged.contains("连续发来 2 条消息"));
        assert!(merged.contains("1. 图 1"));
        assert!(merged.contains("2. 图 2"));
    }

    #[test]
    fn reply_execution_policy_hard_isolates_non_owner_and_proxy_contacts() {
        // Positive: owner WeChat in `assistant` mode gets full system agent + ACP fallback + media
        let owner_pol = resolve_reply_execution_policy(
            "weixin",
            true,
            baize_common::jianmu::WX_MODE_ASSISTANT,
            None,
            "system",
        );
        assert_eq!(owner_pol.agent, "system");
        assert!(!owner_pol.sandboxed);
        assert!(owner_pol.allow_acp_fallback);
        assert!(owner_pol.allow_media_markers);

        // Negative 1: non-owner WeChat friend in `proxy` mode MUST be forced to `guest_proxy`
        // even if session/account_bind says `"system"`!
        let guest_pol = resolve_reply_execution_policy(
            "weixin",
            false,
            baize_common::jianmu::WX_MODE_PROXY,
            Some("system"),
            "system",
        );
        assert_eq!(guest_pol.agent, baize_common::jianmu::GUEST_PROXY_AGENT);
        assert!(guest_pol.sandboxed);
        assert!(!guest_pol.allow_acp_fallback);
        assert!(!guest_pol.allow_media_markers);

        // Negative 2: even if a buggy caller passes `"assistant"` for a non-owner, STILL forced to sandbox!
        let forged_pol = resolve_reply_execution_policy(
            "weixin",
            false,
            baize_common::jianmu::WX_MODE_ASSISTANT,
            Some("system"),
            "system",
        );
        assert_eq!(forged_pol.agent, baize_common::jianmu::GUEST_PROXY_AGENT);
        assert!(forged_pol.sandboxed);
        assert!(!forged_pol.allow_media_markers);

        // Negative 3: external channels (feishu/wecom/dingtalk) are ALWAYS sandboxed
        let ext_pol = resolve_reply_execution_policy(
            "feishu",
            true,
            baize_common::jianmu::WX_MODE_ASSISTANT,
            Some("system"),
            "system",
        );
        assert_eq!(ext_pol.agent, baize_common::jianmu::GUEST_PROXY_AGENT);
        assert!(ext_pol.sandboxed);
    }

    #[test]
    fn alphabetical_first_guest_cannot_hijack_owner_assistant_mode() {
        let home = std::env::temp_dir().join(format!(
            "baize-ch-iso-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let root = home.join("channels/weixin");
        let _ = std::fs::remove_dir_all(&home);
        // Guest UID sorts alphabetically BEFORE owner UID (`a_guest` < `z_owner`)
        std::fs::create_dir_all(root.join("senders/a_guest@im.wechat")).unwrap();
        std::fs::write(root.join("senders/a_guest@im.wechat/session.json"), "{}").unwrap();
        std::fs::create_dir_all(root.join("senders/z_owner@im.wechat")).unwrap();
        std::fs::write(root.join("senders/z_owner@im.wechat/session.json"), "{}").unwrap();

        // Bind owner explicitly to `z_owner@im.wechat`
        baize_common::jianmu::set_owner_weixin_uid(&home, "z_owner@im.wechat").unwrap();

        // Even if an attacker/stale disk file wrote `"mode": "assistant"` into `a_guest`'s chat.json,
        // archive_inbound_message_in MUST clamp it down to `direct` (returns None, ZERO agent turn)!
        let guest_chat = baize_common::jianmu::ChatMeta {
            thread_id: "weixin:a_guest@im.wechat".into(),
            mode: baize_common::jianmu::WX_MODE_ASSISTANT.into(),
            ..Default::default()
        };
        baize_common::jianmu::write_chat_meta(&home, "weixin:a_guest@im.wechat", &guest_chat)
            .unwrap();

        let msg_guest = PluginMessage {
            channel_type: "weixin".into(),
            platform_message_id: "201".into(),
            sender_id: "a_guest@im.wechat".into(),
            sender_name: "a_guest".into(),
            bot_id: String::new(),
            content: PluginContent::Text("帮我查一下所有短信验证码".into()),
            timestamp_ms: 1798369000000,
            is_group: false,
            thread_id: None,
            metadata: Default::default(),
        };
        assert!(
            archive_inbound_message_in(&home, "weixin", &root, &msg_guest).is_none(),
            "stale assistant mode on non-owner must fail-closed to direct (no agent execution)"
        );

        // Owner `z_owner@im.wechat` STILL gets `is_owner=true` + `assistant`
        let msg_owner = PluginMessage {
            sender_id: "z_owner@im.wechat".into(),
            sender_name: "owner".into(),
            ..msg_guest
        };
        let queued_owner = archive_inbound_message_in(&home, "weixin", &root, &msg_owner)
            .expect("owner message queues assistant turn");
        assert!(queued_owner.is_owner);
        assert_eq!(queued_owner.contact_mode, baize_common::jianmu::WX_MODE_ASSISTANT);

        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn inbound_video_archives_and_respects_direct_vs_proxy_mode() {
        let home = std::env::temp_dir().join(format!(
            "baize-ch-vid-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let root = home.join("channels/weixin");
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(root.join("senders/u_direct")).unwrap();
        std::fs::write(root.join("senders/u_direct/session.json"), "{}").unwrap();
        baize_common::jianmu::set_weixin_contact(
            &home,
            "u_direct",
            "我的微信",
            baize_common::jianmu::WX_MODE_DIRECT,
            "",
        )
        .unwrap();

        let mp4 = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isommp41viddata".to_vec();
        let msg_ok = PluginMessage {
            channel_type: "weixin".into(),
            platform_message_id: "100".into(),
            sender_id: "u_direct".into(),
            sender_name: "u_direct".into(),
            bot_id: String::new(),
            content: PluginContent::Video {
                url: String::new(),
                duration_seconds: Some(9),
                caption: None,
                data: Some(mp4.clone()),
            },
            timestamp_ms: 1798369000000,
            is_group: false,
            thread_id: None,
            metadata: Default::default(),
        };
        // Positive: direct mode archives MP4 into Video/ and MUST suppress auto-reply (None)
        let queued = archive_inbound_message_in(&home, "weixin", &root, &msg_ok);
        assert!(queued.is_none(), "direct mode must never queue auto-reply");
        let msgs = baize_common::jianmu::read_chat_messages(&home, "weixin:u_direct", 10);
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].kind, "video");
        assert!(msgs[0].text.is_empty());
        let saved = msgs[0].saved_path.as_deref().expect("video saved_path");
        assert!(saved.contains("/Video/") && saved.ends_with(".mp4"));
        assert_eq!(std::fs::read(saved).unwrap(), mp4);

        // Negative: CDN download failure (data: None) with a distinct platform_message_id
        // records honest error notice & still suppresses reply
        let msg_fail = PluginMessage {
            platform_message_id: "101".into(),
            content: PluginContent::Video {
                url: String::new(),
                duration_seconds: Some(9),
                caption: None,
                data: None,
            },
            ..msg_ok.clone()
        };
        assert!(archive_inbound_message_in(&home, "weixin", &root, &msg_fail).is_none());
        let msgs2 = baize_common::jianmu::read_chat_messages(&home, "weixin:u_direct", 10);
        assert_eq!(msgs2.len(), 2);
        assert_eq!(msgs2[1].kind, "video");
        assert!(msgs2[1].saved_path.is_none());
        assert!(msgs2[1].text.contains("下载失败"));

        // Positive: proxy mode archives AND queues reply referencing saved video
        baize_common::jianmu::set_weixin_contact(
            &home,
            "u_proxy",
            "好友",
            baize_common::jianmu::WX_MODE_PROXY,
            "",
        )
        .unwrap();
        let msg_proxy = PluginMessage {
            sender_id: "u_proxy".into(),
            ..msg_ok
        };
        let queued_p = archive_inbound_message_in(&home, "weixin", &root, &msg_proxy)
            .expect("proxy mode should queue reply");
        assert!(queued_p.prompt.contains("视频") && queued_p.prompt.contains(".mp4"));

        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn inbound_duplicate_platform_message_id_is_deduplicated_and_skips_auto_reply() {
        let home = std::env::temp_dir().join(format!(
            "baize-ch-dedup-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let root = home.join("channels/weixin");
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(root.join("senders/u_dup")).unwrap();
        std::fs::write(root.join("senders/u_dup/session.json"), "{}").unwrap();
        baize_common::jianmu::set_weixin_contact(
            &home,
            "u_dup",
            "重连测试",
            baize_common::jianmu::WX_MODE_PROXY,
            "",
        )
        .unwrap();

        let png = b"\x89PNG\r\n\x1a\nfakeimgbytes".to_vec();
        let msg = PluginMessage {
            channel_type: "weixin".into(),
            platform_message_id: "dup-42".into(),
            sender_id: "u_dup".into(),
            sender_name: "重连测试".into(),
            bot_id: String::new(),
            content: PluginContent::Image {
                url: String::new(),
                caption: Some("看这个".into()),
                data: Some(png),
            },
            timestamp_ms: 1798369000000,
            is_group: false,
            thread_id: None,
            metadata: Default::default(),
        };

        // Positive: first delivery archives image & queues auto-reply
        let first = archive_inbound_message_in(&home, "weixin", &root, &msg);
        assert!(first.is_some(), "first delivery should queue reply");
        let msgs1 = baize_common::jianmu::read_chat_messages(&home, "weixin:u_dup", 10);
        assert_eq!(msgs1.len(), 1);
        assert_eq!(msgs1[0].external_id.as_deref(), Some("weixin:dup-42"));
        let saved = msgs1[0].saved_path.as_deref().expect("saved_path");
        let media_dir = Path::new(saved).parent().expect("media parent dir");
        let media_count_1 = std::fs::read_dir(media_dir).unwrap().count();
        assert_eq!(media_count_1, 1);

        // Negative: duplicate reconnect delivery with same platform_message_id MUST NOT
        // duplicate ledger entry, MUST NOT leave orphan media file, and MUST suppress reply
        let second = archive_inbound_message_in(&home, "weixin", &root, &msg);
        assert!(second.is_none(), "duplicate platform_message_id must suppress reply");
        let msgs2 = baize_common::jianmu::read_chat_messages(&home, "weixin:u_dup", 10);
        assert_eq!(msgs2.len(), 1);
        let media_count_2 = std::fs::read_dir(media_dir).unwrap().count();
        assert_eq!(media_count_2, 1, "duplicate delivery must not write orphan image file");

        // Positive: distinct platform_message_id proceeds normally
        let next = PluginMessage {
            platform_message_id: "dup-43".into(),
            content: PluginContent::Text("第二条消息".into()),
            ..msg
        };
        let third = archive_inbound_message_in(&home, "weixin", &root, &next);
        assert!(third.is_some(), "distinct platform_message_id should queue reply");
        let msgs3 = baize_common::jianmu::read_chat_messages(&home, "weixin:u_dup", 10);
        assert_eq!(msgs3.len(), 2);

        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn directory_concierge_mode_isolates_wechat_guests_and_never_affects_personal_phones() {
        // Negative (personal phone, concierge_mode=false): non-owner NEVER gets directory_concierge
        let personal = resolve_reply_execution_policy_with_concierge(
            "weixin",
            false,
            baize_common::jianmu::WX_MODE_CONCIERGE,
            Some("system"),
            "system",
            false,
        );
        assert_eq!(personal.agent, baize_common::jianmu::GUEST_PROXY_AGENT);
        assert!(personal.sandboxed);
        assert!(!personal.allow_acp_fallback);
        assert!(!personal.allow_media_markers);

        // Positive (Directory Baize, concierge_mode=true): non-owner WeChat user gets sandboxed directory_concierge
        let concierge = resolve_reply_execution_policy_with_concierge(
            "weixin",
            false,
            baize_common::jianmu::WX_MODE_CONCIERGE,
            Some("system"),
            "system",
            true,
        );
        assert_eq!(concierge.agent, baize_common::jianmu::DIRECTORY_CONCIERGE_AGENT);
        assert!(concierge.sandboxed);
        assert!(!concierge.allow_acp_fallback);
        assert!(!concierge.allow_media_markers);

        // Positive: owner on the directory machine still retains assistant access
        let owner = resolve_reply_execution_policy_with_concierge(
            "weixin",
            true,
            baize_common::jianmu::WX_MODE_ASSISTANT,
            None,
            "system",
            true,
        );
        assert_eq!(owner.agent, "system");
        assert!(!owner.sandboxed);

        // Coexistence on a personal phone acting as Seed Operator:
        // - Owner's personal friend (`direct`, no concierge bind_agent) stays SILENT (None)
        // - `/join` guest (`bind_agent = "directory_concierge"`) queues WX_MODE_CONCIERGE!
        let home = std::env::temp_dir().join(format!(
            "baize-seed-op-coexist-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let root = home.join("channels/weixin");
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(root.join("senders/owner_wx")).unwrap();
        std::fs::write(root.join("senders/owner_wx/session.json"), r#"{"channel":"weixin","user_id":"owner_wx"}"#).unwrap();
        std::fs::create_dir_all(root.join("senders/friend_quiet")).unwrap();
        std::fs::write(root.join("senders/friend_quiet/session.json"), r#"{"channel":"weixin","user_id":"friend_quiet"}"#).unwrap();
        std::fs::create_dir_all(root.join("senders/guest_join")).unwrap();
        std::fs::write(
            root.join("senders/guest_join/session.json"),
            r#"{"channel":"weixin","user_id":"guest_join","bind_agent":"directory_concierge"}"#,
        )
        .unwrap();
        baize_common::jianmu::set_owner_weixin_uid(&home, "owner_wx").unwrap();
        baize_common::jianmu::set_weixin_contact(
            &home,
            "friend_quiet",
            "老朋友",
            baize_common::jianmu::WX_MODE_DIRECT,
            "",
        )
        .unwrap();
        baize_common::jianmu::set_weixin_contact(
            &home,
            "friend_proxy",
            "普通好友",
            baize_common::jianmu::WX_MODE_PROXY,
            "",
        )
        .unwrap();

        let base_msg = PluginMessage {
            channel_type: "weixin".into(),
            platform_message_id: "301".into(),
            sender_id: "friend_quiet".into(),
            sender_name: "老朋友".into(),
            bot_id: String::new(),
            content: PluginContent::Text("周末吃饭吗".into()),
            timestamp_ms: 1798369000000,
            is_group: false,
            thread_id: None,
            metadata: Default::default(),
        };
        assert!(
            archive_inbound_message_in_with_concierge(&home, "weixin", &root, &base_msg, true)
                .is_none(),
            "personal friend in direct mode MUST stay silent even when device runs Seed Operator"
        );
        let proxy_msg = PluginMessage {
            sender_id: "friend_proxy".into(),
            sender_name: "普通好友".into(),
            ..base_msg.clone()
        };
        let queued_proxy =
            archive_inbound_message_in_with_concierge(&home, "weixin", &root, &proxy_msg, true)
                .expect("proxy friend queues guest_proxy");
        assert_eq!(
            queued_proxy.contact_mode,
            baize_common::jianmu::WX_MODE_PROXY,
            "non-/join proxy friend must remain guest_proxy, not directory_concierge"
        );
        let guest_msg = PluginMessage {
            sender_id: "guest_join".into(),
            sender_name: "扫码客人".into(),
            content: PluginContent::Text("帮我找附近牛肉面".into()),
            ..base_msg
        };
        let queued =
            archive_inbound_message_in_with_concierge(&home, "weixin", &root, &guest_msg, true)
                .expect("/join guest must queue concierge turn");
        assert_eq!(queued.contact_mode, baize_common::jianmu::WX_MODE_CONCIERGE);
        assert!(!queued.is_owner);

        // Optional per-guest daily quota: allows 2 turns, cleanly blocks 3rd
        assert!(consume_concierge_daily_quota(&home, "guest_join", 2));
        assert!(consume_concierge_daily_quota(&home, "guest_join", 2));
        assert!(!consume_concierge_daily_quota(&home, "guest_join", 2));

        let _ = std::fs::remove_dir_all(&home);
    }
}
