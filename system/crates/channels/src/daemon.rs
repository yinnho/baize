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
//!    （跨发信人并行；ACP 回合可能数分钟，不能全局串）。入站文件
//!    本体（协议腿已从 CDN 拉下）先落 `{AGINX_HOME}/files/` 再进桥
//!    （v0.1.8 前桥只留文件名，data 字节当场扔）。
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

    let root = channels_root();
    std::fs::create_dir_all(&root)?;
    let channels = scan_channels(&root);
    if channels.is_empty() {
        info!(
            root = %root.display(),
            "no channels installed — daemon idles (aginx-channels login <名> 起号)"
        );
    }

    let mut handles = Vec::new();
    for ch in channels {
        match ch.config.channel_type.as_str() {
            "weixin" => {
                let name = ch.name.clone();
                let handle = std::thread::Builder::new()
                    .name(format!("channel-weixin-{name}"))
                    .spawn(move || weixin_channel_main(ch))
                    .map_err(|e| anyhow::anyhow!("spawn weixin channel thread: {e}"))?;
                handles.push(handle);
            }
            other => warn!(
                channel = %ch.name,
                r#type = %other,
                "unknown channel type — no leg in this build, skipping"
            ),
        }
    }

    for h in handles {
        let _ = h.join();
    }
    Ok(())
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
        if name.starts_with('.') || name == "jianmu" {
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
    if let Err(e) = rt.block_on(bridge_loop(root, config)) {
        error!(channel = %name, error = %e, "weixin channel bridge exited with error");
    }
}

async fn bridge_loop(root: PathBuf, config: ChannelConfig) -> Result<()> {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<PluginMessage>(1024);
    let mut watcher = crate::weixin::SessionWatcher::new();
    if let Err(e) = watcher.start(tx) {
        anyhow::bail!("weixin SessionWatcher failed to start: {e}");
    }

    let acp = Arc::new(AcpClient::new());
    let locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>> = Arc::new(Mutex::new(HashMap::new()));
    let root = Arc::new(root);
    let config = Arc::new(config);

    while let Some(msg) = rx.recv().await {
        // 入站门（v0.1.2，真源=用户 10-01 裁决「ilink 绑定的号才能发
        // 信息」）：只放行绑定号本人。v0.1.1 的 dm_only=is_group 判定
        // 错了协议形状——伴生会话本身带 group_id（首条真考实抓被误弃），
        // 旧母体世界也从未按 is_group 过滤过。陌生人弃但记足上下文。
        if config.policy.bound_only
            && !crate::weixin::token::WEIXIN_STATE.is_bound_sender(&msg.sender_id)
        {
            info!(
                sender = %msg.sender_id,
                thread = ?msg.thread_id,
                "dropped message from unbound sender (bound_only)"
            );
            continue;
        }
        let lock = {
            let mut map = locks.lock().unwrap();
            map.entry(msg.sender_id.clone())
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };
        let acp = acp.clone();
        let cfg = config.clone();
        let root = root.clone();
        let sender_id = msg.sender_id.clone();
        std::thread::Builder::new()
            .name(format!("ch-bridge-{sender_id}"))
            .spawn(move || {
                let _guard = lock.lock().unwrap();
                if let Err(e) = bridge_one(&root, &cfg, &acp, msg) {
                    error!(sender = %sender_id, error = %e, "bridge turn failed");
                }
            })
            .ok();
    }
    Ok(())
}

/// 单条入站消息的完整回合（调用方已持有该发信人的串行锁）。
fn bridge_one(
    root: &Path,
    config: &ChannelConfig,
    acp: &AcpClient,
    msg: PluginMessage,
) -> Result<()> {
    let home = home_dir();
    let thread_id = format!("weixin:{}", msg.sender_id);
    let peer_uri = format!("weixin://{}", msg.sender_id);
    let jm_settings = baize_common::jianmu::read_settings(&home);

    // Determine account index among bound senders so the primary owner account vs additional
    // scanned friends resolve cleanly (`assistant` vs `direct` default) with real remark names.
    let mut sender_ids: Vec<String> = std::fs::read_dir(root.join("senders"))
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("session.json").is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    sender_ids.sort();
    let acc_idx = sender_ids
        .iter()
        .position(|s| s == &msg.sender_id)
        .unwrap_or(0);
    let is_primary = acc_idx == 0;
    let wx_mode =
        baize_common::jianmu::effective_weixin_mode(&jm_settings, &msg.sender_id, is_primary)
            .to_string();
    let sender_label =
        baize_common::jianmu::effective_weixin_alias(&jm_settings, &msg.sender_id, acc_idx);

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
            let saved = data
                .as_deref()
                .and_then(|b| baize_common::jianmu::save_inbound_image(&home, "wx", b).ok());
            match saved {
                Some((path, fname)) => {
                    let sz = data.as_deref().map_or(0, <[u8]>::len) as u64;
                    let cap = caption.as_deref().unwrap_or("").trim();
                    let prompt = if cap.is_empty() {
                        format!(
                            "收到微信图片 {fname}（{} B），已自动存入相册 {}",
                            sz,
                            path.display()
                        )
                    } else {
                        format!(
                            "收到微信图片 {fname}（{} B，附言：{cap}），已自动存入相册 {}",
                            sz,
                            path.display()
                        )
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
                    "（收到图片：CDN 下载失败，未能落盘，请重发）".to_string(),
                    "image",
                    None,
                    None,
                    None,
                ),
            }
        }
        PluginContent::File { filename, data, .. } => {
            match save_inbound_file(filename, data.as_deref()) {
                Some(path) => {
                    let sz = data.as_deref().map_or(0, <[u8]>::len) as u64;
                    let fname = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| filename.clone());
                    (
                        format!(
                            "收到文件 {fname}（{sz} B），已自动存入文件库 {}",
                            path.display()
                        ),
                        "file",
                        Some(path.to_string_lossy().to_string()),
                        Some(fname),
                        Some(sz),
                    )
                }
                None => (
                    format!(
                        "（收到文件 {filename}：本体未落盘——CDN 下载失败或文件名不可用，请重发）"
                    ),
                    "file",
                    None,
                    Some(filename.clone()),
                    None,
                ),
            }
        }
        PluginContent::Video { .. } => (
            "（收到视频消息：暂不支持自动下载）".to_string(),
            "text",
            None,
            None,
            None,
        ),
        other => (
            format!("（暂不支持的消息类型 {other:?}）"),
            "text",
            None,
            None,
            None,
        ),
    };

    // 落建木统一消息账本（所有通道入站消息永久留痕，便于手机端回看、跳转相册/文件与交 Agent 处理）
    let display_text = match inbound_kind {
        "image" => match &msg.content {
            PluginContent::Image { caption: Some(c), .. } if !c.trim().is_empty() => c.clone(),
            _ => String::new(),
        },
        "file" => String::new(),
        _ => text.clone(),
    };
    let _ = baize_common::jianmu::append_message(
        &home,
        &baize_common::jianmu::JianmuMessage {
            id: baize_common::jianmu::new_msg_id(),
            thread_id: thread_id.clone(),
            transport: baize_common::jianmu::TRANSPORT_WEIXIN_ILINK.into(),
            peer_uri: peer_uri.clone(),
            direction: "in".into(),
            sender: sender_label.clone(),
            ts: baize_common::jianmu::now_unix_secs(),
            kind: inbound_kind.into(),
            text: display_text,
            saved_path,
            filename,
            size,
        },
    );

    // 按联系人独立模式决策：
    // - direct（真人直聊 / 纯传输）：已自动归档图片/文件并落建木账本，绝不擅自调 LLM 自动回复。
    // - proxy（白泽代聊）：礼貌代主人回应好友并承诺转告，不泄露本机隐私。
    // - assistant（个人助手）：主人主力机微信，全能力调原生 aginx-agent 响应。
    if wx_mode == baize_common::jianmu::WX_MODE_DIRECT {
        info!(
            sender = %msg.sender_id,
            alias = %sender_label,
            kind = inbound_kind,
            "weixin contact mode=direct — archived to jianmu without auto-reply"
        );
        return Ok(());
    }
    let prompt_for_agent = if wx_mode == baize_common::jianmu::WX_MODE_PROXY {
        format!(
            "[建木·白泽代聊模式] 发信人是主人的微信好友「{sender_label}」。主人当前不方便亲自回复，请以白泽身份用自然、礼貌、简短的一两句话代为回应并告知会转达给主人，不要暴露主人隐私或执行本机工具。\n好友消息：{text}"
        )
    } else {
        text.clone()
    };

    // 路由：账号 bind_agent 字段 → channel.toml default_agent。
    let account_bind = crate::weixin::token::WEIXIN_STATE
        .bots
        .iter()
        .find(|e| e.value().bot_id == msg.bot_id)
        .and_then(|e| e.value().bind_agent.clone())
        .filter(|a| !a.is_empty());
    let agent = account_bind
        .clone()
        .unwrap_or_else(|| config.default_agent.clone());

    let gw_path = gw_json_path(root, &msg.sender_id);
    let mut gw = read_gw(&gw_path);
    // 换绑后第一条消息：agent 变了，旧引擎会话不是这条腿的上下文，弃。
    if !gw.agent.is_empty() && gw.agent != agent {
        info!(sender = %msg.sender_id, from = %gw.agent, to = %agent, "rebound — starting a fresh engine session");
        gw = GwState::default();
    }

    info!(sender = %msg.sender_id, agent = %agent, conversation = %msg.sender_id, "bridge turn");
    // 优先直连 L1 原生 aginx-agent UDS（同人格、零网关依赖）；不可用时回退旧 ACP 桥
    let agent_sock = PathBuf::from(baize_common::DEFAULT_AGENT_SOCKET);
    let (reply_text, reply_media) = if agent_sock.exists() {
        match baize_common::send_agent_prompt(
            &agent_sock,
            &agent,
            &msg.sender_id,
            &prompt_for_agent,
            std::time::Duration::from_secs(180),
            |_| {},
        ) {
            Ok(r) => {
                let (clean_text, media) = crate::acp::extract_media_markers(&r.reply);
                gw.agent = agent;
                write_gw(&gw_path, &gw);
                (clean_text, media)
            }
            Err(e) => {
                warn!(sender = %msg.sender_id, error = %e, "native aginx-agent failed, falling back to ACP");
                match acp.prompt(&agent, &prompt_for_agent, Some(msg.sender_id.as_str())) {
                    Ok(r) => {
                        gw.agent = agent;
                        gw.session_id = r.session_id;
                        write_gw(&gw_path, &gw);
                        (r.text, r.media)
                    }
                    Err(ae) => {
                        warn!(sender = %msg.sender_id, error = %ae, "ACP turn failed — replying honestly");
                        (format!("（白泽频道开小差：{ae}）"), Vec::new())
                    }
                }
            }
        }
    } else {
        match acp.prompt(&agent, &prompt_for_agent, Some(msg.sender_id.as_str())) {
            Ok(r) => {
                gw.agent = agent;
                gw.session_id = r.session_id;
                write_gw(&gw_path, &gw);
                (r.text, r.media)
            }
            Err(e) => {
                warn!(sender = %msg.sender_id, agent = %agent, error = %e, "ACP turn failed — replying honestly");
                (format!("（频道桥开小差：{e}）"), Vec::new())
            }
        }
    };

    let watcher = crate::weixin::SessionWatcher::new();
    if !reply_text.trim().is_empty() {
        watcher
            .send(&msg.bot_id, &msg.sender_id, &reply_text)
            .map_err(|e| anyhow::anyhow!("weixin send failed: {e}"))?;
        let _ = baize_common::jianmu::append_message(
            &home,
            &baize_common::jianmu::JianmuMessage {
                id: baize_common::jianmu::new_msg_id(),
                thread_id: thread_id.clone(),
                transport: baize_common::jianmu::TRANSPORT_WEIXIN_ILINK.into(),
                peer_uri: peer_uri.clone(),
                direction: "out".into(),
                sender: "白泽".into(),
                ts: baize_common::jianmu::now_unix_secs(),
                kind: "text".into(),
                text: reply_text.clone(),
                saved_path: None,
                filename: None,
                size: None,
            },
        );
    }
    for m in &reply_media {
        let path = std::path::Path::new(&m.path);
        if !path.is_file() {
            warn!(sender = %msg.sender_id, path = %m.path, "ACP media path missing — skip");
            continue;
        }
        info!(
            sender = %msg.sender_id,
            kind = m.kind.as_str(),
            path = %m.path,
            "ACP media → CDN upload+send"
        );
        watcher
            .send_media(&msg.bot_id, &msg.sender_id, path, Some(m.kind.as_str()))
            .map_err(|e| anyhow::anyhow!("weixin send media failed: {e}"))?;
        let fname = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string());
        let sz = std::fs::metadata(path).ok().map(|md| md.len());
        let _ = baize_common::jianmu::append_message(
            &home,
            &baize_common::jianmu::JianmuMessage {
                id: baize_common::jianmu::new_msg_id(),
                thread_id: thread_id.clone(),
                transport: baize_common::jianmu::TRANSPORT_WEIXIN_ILINK.into(),
                peer_uri: peer_uri.clone(),
                direction: "out".into(),
                sender: "白泽".into(),
                ts: baize_common::jianmu::now_unix_secs(),
                kind: m.kind.as_str().into(),
                text: String::new(),
                saved_path: Some(m.path.clone()),
                filename: fname,
                size: sz,
            },
        );
    }
    if reply_text.trim().is_empty() && reply_media.is_empty() {
        info!(sender = %msg.sender_id, "engine reply empty — nothing to send");
    }
    Ok(())
}

fn gw_json_path(root: &Path, sender: &str) -> PathBuf {
    root.join("senders").join(sender).join("gw.json")
}

/// 频道来的文件名净化：basename 化（`/` 与 `\` 都算分隔），空/
/// `.`/`..` 拒收——频道字符串不可信，落盘前必须过这一关。
fn sanitize_filename(raw: &str) -> Option<&str> {
    let name = raw.rsplit(['/', '\\']).next()?.trim();
    (!name.is_empty() && name != "." && name != "..").then_some(name)
}

/// 入站文件本体落盘。iLink 协议腿早就会拉本体（channel.rs 的
/// ITEM_TYPE_FILE：CDN 下载+AES 解密，5528B/200ms 实证），v0.1 的
/// 桥把 data 字节扔了只留文件名——本函数补上落盘：
/// `{AGINX_HOME}/files/<净化名>`，同名新件覆写（new-wins，同迁移律）。
/// 返回落盘路径；data 缺失（CDN 下载失败）或名字不可用 = None，
/// 调用方如实转告发信人。
fn save_inbound_file(filename: &str, data: Option<&[u8]>) -> Option<PathBuf> {
    save_inbound_file_at(&crate::vocab::home_dir(), filename, data)
}

fn save_inbound_file_at(base: &Path, filename: &str, data: Option<&[u8]>) -> Option<PathBuf> {
    let bytes = data?;
    let name = sanitize_filename(filename)?;
    let dir = base.join("files");
    let path = dir.join(name);
    match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, bytes)) {
        Ok(()) => {
            info!(path = %path.display(), size = bytes.len(), "inbound file saved");
            Some(path)
        }
        Err(e) => {
            warn!(path = %path.display(), error = %e, "inbound file save failed");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_keeps_basename_only() {
        assert_eq!(sanitize_filename("report.md"), Some("report.md"));
        assert_eq!(sanitize_filename("/etc/passwd"), Some("passwd"));
        assert_eq!(sanitize_filename("..\\..\\evil.txt"), Some("evil.txt"));
        assert_eq!(sanitize_filename("  spaced.md "), Some("spaced.md"));
        assert_eq!(sanitize_filename(""), None);
        assert_eq!(sanitize_filename("."), None);
        assert_eq!(sanitize_filename(".."), None);
        assert_eq!(sanitize_filename("a/b/"), None);
    }

    #[test]
    fn save_inbound_file_lands_bytes() {
        let base = std::env::temp_dir().join(format!("aginx-ch-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let p = save_inbound_file_at(&base, "../../../etc/passwd", Some(b"body".as_slice()))
            .expect("save ok");
        assert_eq!(p, base.join("files").join("passwd"));
        assert_eq!(std::fs::read(&p).unwrap(), b"body");
        // 同名覆写 new-wins
        save_inbound_file_at(&base, "/etc/passwd", Some(b"new".as_slice())).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"new");
        // CDN 下载失败（data=None）不落盘；坏名字不落盘
        assert!(save_inbound_file_at(&base, "x.md", None).is_none());
        assert!(save_inbound_file_at(&base, "..", Some(b"y".as_slice())).is_none());
        assert!(std::fs::remove_dir_all(&base).is_ok());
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
