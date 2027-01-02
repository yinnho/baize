//! Outbound message/media dispatch across all 建木 transports (`self:baize`, WeChat iLink,
//! Feishu/DingTalk/WeCom, `agent://` peers) plus local `aginx-agent` AI reply drafting.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use baize_common::jianmu::{
    self, JianmuMessage, THREAD_SELF_BAIZE, TRANSPORT_AGENT_URI, TRANSPORT_LOCAL_AGENT,
    TRANSPORT_WEIXIN_ILINK,
};
use baize_common::send_agent_prompt;
use serde_json::{json, Value};

use crate::media_host::{is_image_filename, resolve_jailed_file};
use crate::media_player::is_video_filename;

/// Build CLI arguments for `/var/bin/agc` (`agc --wait-secs 45 <agent://uri> -- <text>`).
pub(crate) fn build_agc_send_args<'a>(uri: &'a str, text: &'a str) -> [&'a str; 5] {
    ["--wait-secs", "45", uri, "--", text]
}

/// Send a message or media attachment over `self:baize`, `weixin:<uid>`, or `agent:<peer_id>`.
/// Intended to run on a background worker thread so the UI never blocks.
pub fn jianmu_send_blocking(
    home: &Path,
    agent_sock: &Path,
    thread_id: &str,
    text: &str,
    media_path: Option<&str>,
    kind_hint: Option<&str>,
) -> Result<Value, String> {
    // Stage 2: route through the single-writer `aginx-jianmu` bus daemon first (in-process
    // channel dispatch with zero subprocess fork + live bus_seq broadcast).
    if let Some(res) = baize_common::jianmu::bus::call_if_available(
        home,
        "jianmu_send",
        json!({
            "thread_id": thread_id,
            "text": text,
            "media_path": media_path,
            "kind": kind_hint,
            "agent_sock": agent_sock.to_string_lossy(),
        }),
        Duration::from_secs(160),
    ) {
        return res;
    }
    let text = text.trim();
    let media_checked = match media_path.map(str::trim).filter(|s| !s.is_empty()) {
        Some(mp) => Some(resolve_jailed_file(home, mp, true, true, true)?),
        None => None,
    };
    if text.is_empty() && media_checked.is_none() {
        return Err("发送内容不能为空".into());
    }

    let (msg_kind, fname, fsize, saved_str) = if let Some(ref p) = media_checked {
        let orig_name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".into());
        let size = fs::metadata(p).ok().map(|m| m.len());
        let k = match kind_hint {
            Some("image") => "image",
            Some("video") => "video",
            Some("file") => "file",
            _ if is_image_filename(&orig_name) => "image",
            _ if is_video_filename(&orig_name) => "video",
            _ => "file",
        };
        // Archive an isolated copy inside this chat's `{Image,Video,File}/YYYY-MM/` if sending from
        // `/home/photos`, `/home/files`, or another chat so this chat's "聊天图片与文件" stays
        // self-contained and clearing chat never touches `/home/photos` or `/home/files`.
        let chat_root = jianmu::chat_dir(home, thread_id);
        let already_in_chat = fs::canonicalize(&chat_root)
            .map(|c| p.starts_with(&c))
            .unwrap_or(false);
        let (archived_path, archived_name) = if already_in_chat {
            (p.clone(), orig_name)
        } else if let Ok(bytes) = fs::read(p) {
            if k == "image" {
                jianmu::save_chat_image(home, thread_id, "sent", &bytes)
                    .unwrap_or_else(|_| (p.clone(), orig_name.clone()))
            } else if k == "video" {
                jianmu::save_chat_video(home, thread_id, "sent", &bytes)
                    .unwrap_or_else(|_| (p.clone(), orig_name.clone()))
            } else {
                jianmu::save_chat_file(home, thread_id, &orig_name, &bytes)
                    .unwrap_or_else(|_| (p.clone(), orig_name.clone()))
            }
        } else {
            (p.clone(), orig_name)
        };
        (
            k.to_string(),
            Some(archived_name),
            size,
            Some(archived_path.to_string_lossy().to_string()),
        )
    } else {
        ("text".to_string(), None, None, None)
    };

    if thread_id == THREAD_SELF_BAIZE {
        let out_msg = JianmuMessage {
            id: jianmu::new_msg_id(),
            thread_id: THREAD_SELF_BAIZE.into(),
            transport: TRANSPORT_LOCAL_AGENT.into(),
            peer_uri: "local://baize".into(),
            direction: "out".into(),
            sender: "我".into(),
            ts: jianmu::now_unix_secs(),
            kind: msg_kind.clone(),
            text: text.to_string(),
            saved_path: saved_str.clone(),
            filename: fname.clone(),
            size: fsize,
            ..Default::default()
        };
        let _ = jianmu::append_message(home, &out_msg);

        let agent_prompt = if let Some(ref sp) = saved_str {
            let tag = match msg_kind.as_str() {
                "image" => "照片",
                "video" => "视频",
                _ => "文件",
            };
            if text.is_empty() {
                format!("用户在建木中向你发送了本地{tag}：{sp}。请结合路径与文件信息进行查看、分析或询问下一步需要如何处理。")
            } else {
                format!("[用户在建木中附加了本地{tag}：{sp}]\n{text}")
            }
        } else {
            text.to_string()
        };

        let reply_res = send_agent_prompt(
            agent_sock,
            "system",
            "jianmu-self",
            &agent_prompt,
            Duration::from_secs(150),
            |_| {},
        );
        match reply_res {
            Ok(done) => {
                let rep_msg = JianmuMessage {
                    id: jianmu::new_msg_id(),
                    thread_id: THREAD_SELF_BAIZE.into(),
                    transport: TRANSPORT_LOCAL_AGENT.into(),
                    peer_uri: "local://baize".into(),
                    direction: "in".into(),
                    sender: "白泽".into(),
                    ts: jianmu::now_unix_secs(),
                    kind: "text".into(),
                    text: done.reply.clone(),
                    saved_path: None,
                    filename: None,
                    size: None,
                    ..Default::default()
                };
                let _ = jianmu::append_message(home, &rep_msg);
                Ok(json!({ "ok": true, "reply": done.reply, "ui_reloaded": done.ui_reloaded }))
            }
            Err(e) => {
                let err_msg = JianmuMessage {
                    id: jianmu::new_msg_id(),
                    thread_id: THREAD_SELF_BAIZE.into(),
                    transport: TRANSPORT_LOCAL_AGENT.into(),
                    peer_uri: "local://baize".into(),
                    direction: "in".into(),
                    sender: "白泽".into(),
                    ts: jianmu::now_unix_secs(),
                    kind: "text".into(),
                    text: format!("（本机内核暂未响应：{e}）"),
                    saved_path: None,
                    filename: None,
                    size: None,
                    ..Default::default()
                };
                let _ = jianmu::append_message(home, &err_msg);
                Err(e)
            }
        }
    } else if let Some(uid) = thread_id.strip_prefix("weixin:") {
        if uid.is_empty() || uid == "unbound" {
            return Err("微信 iLink 尚未绑定，请先扫码绑定".into());
        }
        if let Some(ref p) = media_checked {
            let flag = match msg_kind.as_str() {
                "image" => "--image",
                "video" => "--video",
                _ => "--file",
            };
            let out = Command::new("/var/bin/aginx-channels")
                .args(["send", "weixin", uid, flag, &p.to_string_lossy()])
                .output()
                .map_err(|e| format!("调用 aginx-channels 失败：{e}"))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return Err(if err.is_empty() {
                    "微信媒体发送失败".into()
                } else {
                    err
                });
            }
            let _ = jianmu::append_message(
                home,
                &JianmuMessage {
                    id: jianmu::new_msg_id(),
                    thread_id: thread_id.to_string(),
                    transport: TRANSPORT_WEIXIN_ILINK.into(),
                    peer_uri: format!("weixin://{uid}"),
                    direction: "out".into(),
                    sender: "我 (本机)".into(),
                    ts: jianmu::now_unix_secs(),
                    kind: msg_kind,
                    text: String::new(),
                    saved_path: saved_str,
                    filename: fname,
                    size: fsize,
                    status: Some(jianmu::MSG_STATUS_SENT.into()),
                    ..Default::default()
                },
            );
        }
        if !text.is_empty() {
            let out = Command::new("/var/bin/aginx-channels")
                .args(["send", "weixin", uid, text])
                .output()
                .map_err(|e| format!("调用 aginx-channels 失败：{e}"))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return Err(if err.is_empty() {
                    "微信消息发送失败".into()
                } else {
                    err
                });
            }
            let _ = jianmu::append_message(
                home,
                &JianmuMessage {
                    id: jianmu::new_msg_id(),
                    thread_id: thread_id.to_string(),
                    transport: TRANSPORT_WEIXIN_ILINK.into(),
                    peer_uri: format!("weixin://{uid}"),
                    direction: "out".into(),
                    sender: "我 (本机)".into(),
                    ts: jianmu::now_unix_secs(),
                    kind: "text".into(),
                    text: text.to_string(),
                    saved_path: None,
                    filename: None,
                    size: None,
                    status: Some(jianmu::MSG_STATUS_SENT.into()),
                    ..Default::default()
                },
            );
        }
        Ok(json!({ "ok": true }))
    } else if let Some(uid) = thread_id.strip_prefix("douyin:") {
        send_douyin_dm_with_bin(home, "/var/bin/aginx-dy", thread_id, uid, text)
    } else if let Some(uid) = thread_id.strip_prefix("wechat:") {
        if uid.trim().is_empty() {
            return Err("微信联系人 ID 无效".into());
        }
        if text.is_empty() {
            return Err("本机微信通道暂仅支持发送文字消息".into());
        }
        let meta = jianmu::read_chat_meta(home, thread_id);
        let target_name = if !meta.alias.trim().is_empty() {
            meta.alias.trim().to_string()
        } else {
            jianmu::service::read_wechat_app_contacts(home)
                .into_iter()
                .find(|c| c.uid == uid)
                .map(|c| c.name)
                .unwrap_or_else(|| uid.to_string())
        };
        let out = Command::new("/var/bin/aginx-android")
            .args(["wechat", "send", &target_name, text])
            .output()
            .map_err(|e| format!("调用 aginx-android wechat send 失败：{e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let sout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Err(if !err.is_empty() {
                err
            } else if !sout.is_empty() {
                sout
            } else {
                "本机微信发送失败".into()
            });
        }
        let _ = jianmu::ensure_channel_chat_meta(home, "wechat", "android", uid, &target_name);
        let _ = jianmu::append_message(
            home,
            &JianmuMessage {
                id: jianmu::new_msg_id(),
                thread_id: thread_id.to_string(),
                transport: jianmu::TRANSPORT_WECHAT_APP.into(),
                peer_uri: format!("wechat://{target_name}"),
                direction: "out".into(),
                sender: "我 (本机)".into(),
                ts: jianmu::now_unix_secs(),
                kind: "text".into(),
                text: text.to_string(),
                status: Some(jianmu::MSG_STATUS_SENT.into()),
                ..Default::default()
            },
        );
        Ok(json!({ "ok": true, "name": target_name }))
    } else if let Some((chan_id, uid)) = thread_id
        .split_once(':')
        .filter(|(c, u)| matches!(*c, "wecom" | "feishu" | "dingtalk") && !u.trim().is_empty())
    {
        if text.is_empty() {
            return Err(format!("{chan_id} 暂仅支持发送文字回复"));
        }
        let meta = jianmu::read_chat_meta(home, thread_id);
        let peer_uri = if meta.peer_uri.trim().is_empty() {
            format!("{chan_id}://{uid}")
        } else {
            meta.peer_uri.clone()
        };
        let bot_id = peer_uri
            .strip_prefix(&format!("{chan_id}://"))
            .and_then(|rest| rest.split_once('/'))
            .map(|(b, _)| b.to_string())
            .filter(|b| !b.is_empty());

        let mut cmd = Command::new("/var/bin/aginx-channels");
        cmd.args(["send", chan_id, uid]);
        if let Some(ref bid) = bot_id {
            cmd.args(["--bot", bid]);
        }
        cmd.arg(text);
        let out = cmd
            .output()
            .map_err(|e| format!("调用 aginx-channels 失败：{e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                format!("{chan_id} 消息发送失败")
            } else {
                err
            });
        }
        let _ = jianmu::append_message(
            home,
            &JianmuMessage {
                id: jianmu::new_msg_id(),
                thread_id: thread_id.to_string(),
                transport: chan_id.to_string(),
                peer_uri,
                direction: "out".into(),
                sender: "我 (本机)".into(),
                ts: jianmu::now_unix_secs(),
                kind: "text".into(),
                text: text.to_string(),
                saved_path: None,
                filename: None,
                size: None,
                status: Some(jianmu::MSG_STATUS_SENT.into()),
                ..Default::default()
            },
        );
        Ok(json!({ "ok": true }))
    } else if let Some(peer_id) = thread_id.strip_prefix("agent:") {
        let peer = jianmu::list_peers(home)
            .into_iter()
            .find(|p| p.id == peer_id)
            .ok_or_else(|| format!("未找到 agent:// 联系人：{peer_id}"))?;
        let _ = jianmu::append_message(
            home,
            &JianmuMessage {
                id: jianmu::new_msg_id(),
                thread_id: thread_id.to_string(),
                transport: TRANSPORT_AGENT_URI.into(),
                peer_uri: peer.uri.clone(),
                direction: "out".into(),
                sender: "我".into(),
                ts: jianmu::now_unix_secs(),
                kind: msg_kind,
                text: text.to_string(),
                saved_path: saved_str,
                filename: fname,
                size: fsize,
                ..Default::default()
            },
        );
        // 1. Native `baize-acp` transport (mandatory TLS — Direct TLS or Relay TLS, zero fork,
        // carries scoped per-peer `token` and receives structured `BaizeCard`s!).
        if !text.is_empty() {
            if let Ok(parsed) = baize_acp::AgentUrl::parse(&peer.uri) {
                let tok = (!peer.token.trim().is_empty()).then_some(peer.token.as_str());
                match baize_acp::block_on_acp(baize_acp::prompt_agent(
                    &parsed,
                    tok,
                    text,
                    Some("jianmu"),
                    None,
                    Duration::from_secs(45),
                )) {
                    Ok(out) => {
                        if !out.text.trim().is_empty() {
                            let _ = jianmu::append_message(
                                home,
                                &JianmuMessage {
                                    id: jianmu::new_msg_id(),
                                    thread_id: thread_id.to_string(),
                                    transport: TRANSPORT_AGENT_URI.into(),
                                    peer_uri: peer.uri.clone(),
                                    direction: "in".into(),
                                    sender: peer.name.clone(),
                                    ts: jianmu::now_unix_secs(),
                                    kind: "text".into(),
                                    text: out.text.clone(),
                                    saved_path: None,
                                    filename: None,
                                    size: None,
                                    ..Default::default()
                                },
                            );
                        }
                        for card in &out.cards {
                            if let Ok(card_json) = serde_json::to_string(card) {
                                let _ = jianmu::append_message(
                                    home,
                                    &JianmuMessage {
                                        id: jianmu::new_msg_id(),
                                        thread_id: thread_id.to_string(),
                                        transport: TRANSPORT_AGENT_URI.into(),
                                        peer_uri: peer.uri.clone(),
                                        direction: "in".into(),
                                        sender: peer.name.clone(),
                                        ts: jianmu::now_unix_secs(),
                                        kind: "card".into(),
                                        text: card_json,
                                        saved_path: None,
                                        filename: None,
                                        size: None,
                                        ..Default::default()
                                    },
                                );
                            }
                        }
                        return Ok(json!({ "ok": true, "delivered": true, "cards": out.cards.len() }));
                    }
                    Err(acp_err) => {
                        // Fall back to `/var/bin/agc` ONLY when peer has no inline token
                        // (legacy relay peer whose token/relay_secret lives in `~/.aginx/agc/`).
                        let agc_bin = Path::new("/var/bin/agc");
                        if peer.token.trim().is_empty() && agc_bin.is_file() {
                            if let Ok(out) = Command::new(agc_bin)
                                .env("HOME", home)
                                .args(build_agc_send_args(&peer.uri, text))
                                .output()
                            {
                                if out.status.success() {
                                    let rep = String::from_utf8_lossy(&out.stdout).trim().to_string();
                                    if !rep.is_empty() {
                                        let _ = jianmu::append_message(
                                            home,
                                            &JianmuMessage {
                                                id: jianmu::new_msg_id(),
                                                thread_id: thread_id.to_string(),
                                                transport: TRANSPORT_AGENT_URI.into(),
                                                peer_uri: peer.uri.clone(),
                                                direction: "in".into(),
                                                sender: peer.name,
                                                ts: jianmu::now_unix_secs(),
                                                kind: "text".into(),
                                                text: rep,
                                                saved_path: None,
                                                filename: None,
                                                size: None,
                                                ..Default::default()
                                            },
                                        );
                                    }
                                    return Ok(json!({ "ok": true, "delivered": true }));
                                }
                            }
                        }
                        let _ = jianmu::append_message(
                            home,
                            &JianmuMessage {
                                id: jianmu::new_msg_id(),
                                thread_id: thread_id.to_string(),
                                transport: TRANSPORT_AGENT_URI.into(),
                                peer_uri: peer.uri.clone(),
                                direction: "in".into(),
                                sender: "建木系统".into(),
                                ts: jianmu::now_unix_secs(),
                                kind: "text".into(),
                                text: format!("（agent:// 投递未达：{acp_err}）"),
                                saved_path: None,
                                filename: None,
                                size: None,
                                ..Default::default()
                            },
                        );
                        return Ok(json!({ "ok": true, "delivered": false }));
                    }
                }
            }
        }
        let _ = jianmu::append_message(
            home,
            &JianmuMessage {
                id: jianmu::new_msg_id(),
                thread_id: thread_id.to_string(),
                transport: TRANSPORT_AGENT_URI.into(),
                peer_uri: peer.uri,
                direction: "in".into(),
                sender: "建木系统".into(),
                ts: jianmu::now_unix_secs(),
                kind: "text".into(),
                text: "（已记入建木账本；配置对端地址与凭证后将通过 agent:// 自动直达）".into(),
                saved_path: None,
                filename: None,
                size: None,
                ..Default::default()
            },
        );
        Ok(json!({ "ok": true, "delivered": false }))
    } else {
        Err(format!("未知会话：{thread_id}"))
    }
}

/// Submit an explicit owner-confirmed `BaizeCard` action receipt to a 商号 over `baize-acp`.
/// Only invoked from Phone Shell local touch confirmation — never autonomously by any LLM.
pub fn jianmu_card_action_blocking(
    home: &Path,
    thread_id: &str,
    card_id: &str,
    action_id: &str,
    label: &str,
) -> Result<Value, String> {
    if let Some(res) = baize_common::jianmu::bus::call_if_available(
        home,
        "jianmu_card_action",
        json!({
            "thread_id": thread_id,
            "card_id": card_id,
            "action_id": action_id,
            "label": label,
        }),
        Duration::from_secs(60),
    ) {
        return res;
    }
    let peer_id = thread_id
        .strip_prefix("agent:")
        .ok_or_else(|| "仅支持对 agent:// 商号卡片提交确认回执".to_string())?;
    let peer = jianmu::list_peers(home)
        .into_iter()
        .find(|p| p.id == peer_id)
        .ok_or_else(|| format!("未找到商号：{peer_id}"))?;
    let cid = card_id.trim();
    if cid.is_empty() {
        return Err("缺少卡片 ID".into());
    }
    // 防重复点击：持久化检查是否已提交过该确认卡
    let acted = jianmu::read_acted_cards(home, thread_id);
    if let Some(prev) = acted.get(cid) {
        return Err(format!(
            "该确认卡已处理（{}），不可重复提交",
            if prev.label.is_empty() { &prev.action_id } else { &prev.label }
        ));
    }
    // 防过期误点：在本地聊天记录中核对原卡片 expiresAt
    let now = jianmu::now_unix_secs();
    for m in jianmu::read_chat_messages(home, thread_id, 200) {
        if m.kind == "card"
            && let Ok(card) = serde_json::from_str::<baize_acp::BaizeCard>(&m.text)
            && card.card_id == cid
            && let Some(exp) = card.expires_at
            && exp > 0
            && now > exp
        {
            return Err("该确认卡已过期，请向商号重新备单".into());
        }
    }

    let parsed = baize_acp::AgentUrl::parse(&peer.uri).map_err(|e| format!("解析商号地址失败：{e}"))?;
    let tok = (!peer.token.trim().is_empty()).then_some(peer.token.as_str());
    let summary = if label.trim().is_empty() {
        format!("已确认操作：{action_id}")
    } else {
        format!("已点击「{}」", label.trim())
    };
    let _ = jianmu::append_message(
        home,
        &JianmuMessage {
            id: jianmu::new_msg_id(),
            thread_id: thread_id.to_string(),
            transport: TRANSPORT_AGENT_URI.into(),
            peer_uri: peer.uri.clone(),
            direction: "out".into(),
            sender: "我（本机确认）".into(),
            ts: jianmu::now_unix_secs(),
            kind: "text".into(),
            text: summary.clone(),
            saved_path: None,
            filename: None,
            size: None,
            ..Default::default()
        },
    );
    let receipt = baize_acp::CardActionReceipt {
        card_id: card_id.to_string(),
        action_id: action_id.to_string(),
        nonce: Some(jianmu::new_msg_id()),
    };
    let out = baize_acp::block_on_acp(baize_acp::prompt_agent(
        &parsed,
        tok,
        &summary,
        Some("jianmu"),
        Some(receipt),
        Duration::from_secs(45),
    ))
    .map_err(|e| format!("商号确认回执发送失败：{e}"))?;
    // 持久化已确认态，重启建木也不会重新激活确认按钮
    let _ = jianmu::mark_card_acted(home, thread_id, cid, action_id, label);
    if !out.text.trim().is_empty() {
        let _ = jianmu::append_message(
            home,
            &JianmuMessage {
                id: jianmu::new_msg_id(),
                thread_id: thread_id.to_string(),
                transport: TRANSPORT_AGENT_URI.into(),
                peer_uri: peer.uri.clone(),
                direction: "in".into(),
                sender: peer.name.clone(),
                ts: jianmu::now_unix_secs(),
                kind: "text".into(),
                text: out.text.clone(),
                saved_path: None,
                filename: None,
                size: None,
                ..Default::default()
            },
        );
    }
    for card in &out.cards {
        if let Ok(card_json) = serde_json::to_string(card) {
            let _ = jianmu::append_message(
                home,
                &JianmuMessage {
                    id: jianmu::new_msg_id(),
                    thread_id: thread_id.to_string(),
                    transport: TRANSPORT_AGENT_URI.into(),
                    peer_uri: peer.uri.clone(),
                    direction: "in".into(),
                    sender: peer.name.clone(),
                    ts: jianmu::now_unix_secs(),
                    kind: "card".into(),
                    text: card_json,
                    saved_path: None,
                    filename: None,
                    size: None,
                    ..Default::default()
                },
            );
        }
    }
    Ok(json!({ "ok": true, "reply": out.text, "cards": out.cards.len() }))
}

/// Ask local `aginx-agent` to draft ONE concise, natural reply based on recent chat messages
/// for the human to review/edit in the composer (never auto-sent).
pub fn draft_reply_blocking(
    home: &Path,
    agent_sock: &Path,
    thread_id: &str,
) -> Result<Value, String> {
    if let Some(res) = baize_common::jianmu::bus::call_if_available(
        home,
        "jianmu_draft_reply",
        json!({
            "thread_id": thread_id,
            "agent_sock": agent_sock.to_string_lossy(),
        }),
        Duration::from_secs(70),
    ) {
        return res;
    }
    let recent = jianmu::read_chat_messages(home, thread_id, 8);
    if recent.is_empty() {
        return Err("当前会话暂无聊天记录，无法拟稿".into());
    }
    let mut transcript = String::new();
    for m in &recent {
        let who = if m.direction == "out" {
            "我"
        } else {
            m.sender.as_str()
        };
        let body = if !m.text.trim().is_empty() {
            m.text.trim().to_string()
        } else if let Some(ref f) = m.filename {
            format!("[{} {}]", m.kind, f)
        } else {
            format!("[{}]", m.kind)
        };
        transcript.push_str(&format!("{who}: {body}\n"));
    }
    let prompt = format!(
        "以下是用户和微信/建木好友最近的对话，请帮用户拟一条简短、自然、得体的回复草稿。要求：只输出回复正文，不要解释、不要引号、不要前缀。\n\n{transcript}"
    );
    let done = send_agent_prompt(
        agent_sock,
        "system",
        "jianmu-draft",
        &prompt,
        Duration::from_secs(60),
        |_| {},
    )?;
    Ok(json!({ "ok": true, "draft": done.reply.trim() }))
}

/// Deliver a 1-on-1 Douyin DM via `aginx-dy dm-send` and persist to `messages.jsonl` ONLY
/// after verified delivery (matching weixin/wecom/feishu/dingtalk; frontend already renders an
/// immediate optimistic bubble and rolls back on error, preventing phantom sent bubbles).
fn send_douyin_dm_with_bin(
    home: &Path,
    dy_bin: &str,
    thread_id: &str,
    uid: &str,
    text: &str,
) -> Result<Value, String> {
    if uid.trim().is_empty() {
        return Err("抖音私信联系人 ID 无效".into());
    }
    if text.is_empty() {
        return Err("抖音私信暂仅支持发送文字消息".into());
    }
    let out = Command::new(dy_bin)
        .args(["dm-send", uid, text])
        .output()
        .map_err(|e| format!("调用 aginx-dy dm-send 失败：{e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout_err = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return Err(if !err.is_empty() {
            err
        } else if !stdout_err.is_empty() {
            stdout_err
        } else {
            "抖音私信发送失败".into()
        });
    }
    let _ = jianmu::append_message(
        home,
        &JianmuMessage {
            id: jianmu::new_msg_id(),
            thread_id: thread_id.to_string(),
            transport: jianmu::TRANSPORT_DOUYIN_DM.into(),
            peer_uri: format!("douyin://{uid}"),
            direction: "out".into(),
            sender: "我 (本机)".into(),
            ts: jianmu::now_unix_secs(),
            kind: "text".into(),
            text: text.to_string(),
            saved_path: None,
            filename: None,
            size: None,
            status: Some(jianmu::MSG_STATUS_SENT.into()),
            ..Default::default()
        },
    );
    Ok(json!({ "ok": true }))
}

#[cfg(test)]
mod tests {
    use super::{build_agc_send_args, send_douyin_dm_with_bin};
    use baize_common::jianmu;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn douyin_send_only_persists_after_verified_delivery() {
        let dir = std::env::temp_dir().join(format!("baize-dy-send-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let fail_bin = dir.join("fake-dy-fail.sh");
        fs::write(&fail_bin, "#!/bin/sh\necho '会话失效' >&2\nexit 1\n").unwrap();
        fs::set_permissions(&fail_bin, fs::Permissions::from_mode(0o755)).unwrap();

        let ok_bin = dir.join("fake-dy-ok.sh");
        fs::write(&ok_bin, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&ok_bin, fs::Permissions::from_mode(0o755)).unwrap();

        let tid = "douyin:c_1122334455667788";
        // Negative: failed delivery MUST NOT leave a phantom outbound bubble in messages.jsonl
        let err = send_douyin_dm_with_bin(&dir, fail_bin.to_str().unwrap(), tid, "c_1122334455667788", "你好")
            .unwrap_err();
        assert!(err.contains("会话失效"), "err={err}");
        assert!(
            jianmu::read_chat_messages(&dir, tid, 10).is_empty(),
            "failed Douyin send must not persist phantom outbound message"
        );

        // Positive: verified delivery appends outbound message cleanly
        let ok = send_douyin_dm_with_bin(&dir, ok_bin.to_str().unwrap(), tid, "c_1122334455667788", "已发送测试")
            .unwrap();
        assert_eq!(ok["ok"], true);
        let msgs = jianmu::read_chat_messages(&dir, tid, 10);
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].direction, "out");
        assert_eq!(msgs[0].text, "已发送测试");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn agc_send_args_use_positional_uri_and_double_dash_guard() {
        // Positive: `agc` takes positional `<URL> -- <MESSAGE>` (never a bogus `send` subcommand)
        let args = build_agc_send_args("agent://box2.relay.aginx.net/system", "你好猎豹2");
        assert_eq!(
            args,
            [
                "--wait-secs",
                "45",
                "agent://box2.relay.aginx.net/system",
                "--",
                "你好猎豹2"
            ]
        );
        // Negative: message starting with `-` is safely isolated after `--` and never parsed as a flag
        let dash_args = build_agc_send_args("agent://box2.relay.aginx.net/system", "-test");
        assert_eq!(dash_args[3], "--");
        assert_eq!(dash_args[4], "-test");
        assert_ne!(dash_args[0], "send");
    }
}

