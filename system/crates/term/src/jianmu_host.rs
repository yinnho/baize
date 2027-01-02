//! Jailed OS-level host RPC handlers for 建木 (`app-jianmu`) and built-in session security.
//!
//! Channel discovery/QR lives in `jianmu_channels.rs`; outbound send/draft lives in `jianmu_send.rs`;
//! Camera hardware lives in `camera_host.rs`; Photos/Files media vault lives in `media_host.rs`.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::SystemTime;

use baize_common::jianmu::{
    self, JianmuMessage, THREAD_SELF_BAIZE, TRANSPORT_AGENT_URI, TRANSPORT_LOCAL_AGENT,
    TRANSPORT_WEIXIN_ILINK,
};
use serde_json::{json, Value};

pub use crate::jianmu_channels::{
    discover_supported_channels, jianmu_channel_code, jianmu_my_card, jianmu_qr_state,
    resolve_my_agent_base_uri, start_channel_qr_login, JIANMU_QR_STATE_PATH,
};
use crate::jianmu_channels::{
    list_external_channel_chats, read_channel_bot_sessions, read_generic_channel_peers,
    read_weixin_accounts,
};
pub use crate::jianmu_send::{
    draft_reply_blocking, jianmu_card_action_blocking, jianmu_send_blocking,
};
use crate::media_host::{list_files, list_photos, resolve_jailed_file};

/// Only built-in OS shell & core apps may access local media, files, and channels.
pub fn is_system_session(session: &str) -> bool {
    matches!(
        session,
        "home"
            | "app-phone"
            | "app-jianmu"
            | "app-camera"
            | "app-photos"
            | "app-video"
            | "app-music"
            | "app-files"
            | "app-sms"
            | "app-mail"
            | "app-gzh"
            | "app-douyin"
            | "app-settings"
            | "app-store"
    )
}

/// Core system app IDs protected from accidental long-press uninstall.
pub fn is_protected_core_app(id: &str) -> bool {
    matches!(
        id,
        "phone"
            | "jianmu"
            | "camera"
            | "photos"
            | "video"
            | "music"
            | "files"
            | "sms"
            | "mail"
            | "gzh"
            | "douyin"
            | "settings"
            | "store"
    )
}

/// never trigger a self-feeding `jianmu_updated` feedback storm.
pub fn jianmu_watch_stamp(
    home: &Path,
) -> (Option<SystemTime>, Option<SystemTime>, Option<SystemTime>) {
    let seq_mt = fs::metadata(jianmu::seq_path(home))
        .and_then(|m| m.modified())
        .ok();
    let qr_mt = fs::metadata("/run/aginx-channels")
        .or_else(|_| fs::metadata(JIANMU_QR_STATE_PATH))
        .and_then(|m| m.modified())
        .ok();
    let ch_mt = fs::metadata(home.join("channels/weixin/senders"))
        .or_else(|_| fs::metadata(home.join("channels")))
        .and_then(|m| m.modified())
        .ok();
    (seq_mt, qr_mt, ch_mt)
}


fn thread_preview(home: &Path, tid: &str, fallback: &str) -> (String, u64, usize) {
    let unread = jianmu::chat_unread_count(home, tid);
    if let Some(m) = jianmu::read_chat_messages(home, tid, 1).pop() {
        let p = match m.kind.as_str() {
            "image" => format!("[图片] {}", m.filename.as_deref().unwrap_or("照片")),
            "video" => format!("[视频] {}", m.filename.as_deref().unwrap_or("视频")),
            "file" => format!("[文件] {}", m.filename.as_deref().unwrap_or("附件")),
            "voice" => {
                if m.text.trim().is_empty() {
                    "[语音消息]".into()
                } else {
                    format!("[语音] {}", m.text.trim())
                }
            }
            "card" => {
                let title = serde_json::from_str::<Value>(&m.text)
                    .ok()
                    .and_then(|v| v.get("title").and_then(|x| x.as_str()).map(str::to_string))
                    .unwrap_or_else(|| "服务卡片".to_string());
                format!("[卡片] {title}")
            }
            _ => m.text.trim().to_string(),
        };
        (p, m.ts, unread)
    } else {
        (fallback.to_string(), 0, unread)
    }
}

/// Build the unified Jianmu overview: pinned `白泽`, multi-iLink WeChat contacts (sorted by recency),
/// `/home/peers/` (`agent://`), persistent per-chat unread counts, and this device's `agent://` card.
pub fn jianmu_overview(home: &Path, default_nickname: &str) -> Value {
    let _ = jianmu::migrate_legacy_channels_jianmu(home);
    let profile = jianmu::read_profile(home);
    let mut unread_total = 0usize;

    let mut threads: Vec<Value> = Vec::new();

    // 1. Pinned local Baize thread (always #1)
    let (self_prev, self_ts, self_unread) =
        thread_preview(home, THREAD_SELF_BAIZE, "直接打字或语音，也能发图/文件给白泽处理");
    unread_total += self_unread;
    threads.push(json!({
        "id": THREAD_SELF_BAIZE,
        "title": "白泽",
        "subtitle": "本机助手 · 语音/文字/图文直通",
        "transport": TRANSPORT_LOCAL_AGENT,
        "peer_uri": "local://baize",
        "pinned": true,
        "connected": true,
        "preview": self_prev,
        "last_ts": self_ts,
        "unread": self_unread,
    }));

    // Collect non-pinned threads to sort by most recent activity (WeChat style)
    let mut dynamic_threads: Vec<(u64, Value)> = Vec::new();

    // 2. Multi-iLink WeChat contacts (owner's own WeChat + any scanned friends)
    let wx_accounts = read_weixin_accounts(home);
    let mut enriched_wx: Vec<Value> = Vec::new();
    if wx_accounts.is_empty() {
        dynamic_threads.push((
            0,
            json!({
                "id": "weixin:unbound",
                "title": "微信 · 扫码接入",
                "subtitle": "未绑定 · 扫一扫接入自己或好友的微信",
                "transport": TRANSPORT_WEIXIN_ILINK,
                "peer_uri": "weixin://unbound",
                "pinned": false,
                "connected": false,
                "uid": "",
                "mode": jianmu::WX_MODE_ASSISTANT,
                "auto_reply": profile.default_primary_auto_reply,
                "preview": "扫码接入微信聊天，图片与文件按会话归档，按需另存相册或文件",
                "last_ts": 0,
                "unread": 0,
            }),
        ));
    } else {
        for (i, acc) in wx_accounts.iter().enumerate() {
            let uid = acc["uid"].as_str().unwrap_or("");
            let expired = acc["expired"].as_bool().unwrap_or(false);
            let tid = format!("weixin:{uid}");
            let meta = jianmu::read_chat_meta(home, &tid);
            let is_owner = jianmu::is_owner_weixin_uid(home, &profile, uid);
            let alias = jianmu::effective_weixin_alias(home, uid, is_owner, i);
            let mode = jianmu::effective_weixin_mode(home, &profile, uid, is_owner).to_string();
            let note = meta.note.clone();
            let has_custom = jianmu::has_custom_weixin_meta(home, uid);
            let mode_sub = match mode.as_str() {
                jianmu::WX_MODE_ASSISTANT => "微信专线 · 个人助手（主人全权限）",
                jianmu::WX_MODE_PROXY => "微信专线 · 白泽代聊（零工具沙箱）",
                _ => "微信专线 · 本人直聊（无AI执行）",
            };
            let (prev, ts, unread) = thread_preview(
                home,
                &tid,
                if expired {
                    "会话已过期 · 点右上角「···」重扫续期"
                } else if mode == jianmu::WX_MODE_DIRECT {
                    "已连接 · 本人直聊（图/文件归档本会话）"
                } else if mode == jianmu::WX_MODE_PROXY {
                    "已连接 · 白泽代聊（零工具/零记忆沙箱）"
                } else {
                    "已连接 · 个人助手模式（主人全权限应答）"
                },
            );
            unread_total += unread;
            let mut acc_obj = acc.clone();
            if let Some(m) = acc_obj.as_object_mut() {
                m.insert("alias".into(), json!(alias));
                m.insert("mode".into(), json!(mode));
                m.insert("is_owner".into(), json!(is_owner));
                m.insert("note".into(), json!(note));
                m.insert("has_custom".into(), json!(has_custom));
            }
            enriched_wx.push(acc_obj);

            dynamic_threads.push((
                ts,
                json!({
                    "id": tid,
                    "title": alias,
                    "subtitle": if expired { "微信专线 · 会话已过期（需重扫）" } else { mode_sub },
                    "transport": TRANSPORT_WEIXIN_ILINK,
                    "peer_uri": format!("weixin://{uid}"),
                    "pinned": false,
                    "connected": !expired,
                    "expired": expired,
                    "uid": uid,
                    "is_owner": is_owner,
                    "mode": mode,
                    "note": note,
                    "has_custom": has_custom,
                    "auto_reply": mode != jianmu::WX_MODE_DIRECT,
                    "preview": prev,
                    "last_ts": ts,
                    "unread": unread,
                }),
            ));
        }
    }

    // 2b. External channels (`wecom`, `feishu`, `dingtalk`, `douyin`)
    for chan_id in ["wecom", "feishu", "dingtalk", "douyin"] {
        let bots = read_channel_bot_sessions(home, chan_id);
        let bot_connected = if chan_id == "douyin" {
            crate::jianmu_channels::read_douyin_creator_status(home).0
        } else {
            !bots.is_empty()
        };
        let desc = jianmu::channel_descriptor_for(chan_id);
        for meta in list_external_channel_chats(home, chan_id) {
            let mode = jianmu::effective_channel_mode(home, &profile, chan_id, &meta.uid, false)
                .to_string();
            let alias = jianmu::effective_channel_alias(home, chan_id, &meta.uid, &meta.uid);
            let mode_sub = match mode.as_str() {
                jianmu::WX_MODE_ASSISTANT => format!("{} · 个人助手（自动应答）", desc.short_name),
                jianmu::WX_MODE_PROXY => format!("{} · 白泽代聊（零工具沙箱）", desc.short_name),
                _ => format!("{} · 本人直聊", desc.short_name),
            };
            let (prev, ts, unread) = thread_preview(home, &meta.thread_id, &mode_sub);
            unread_total += unread;
            dynamic_threads.push((
                ts,
                json!({
                    "id": meta.thread_id,
                    "channel_id": chan_id,
                    "title": alias,
                    "subtitle": mode_sub,
                    "transport": chan_id,
                    "peer_uri": meta.peer_uri,
                    "pinned": false,
                    "connected": bot_connected,
                    "expired": false,
                    "uid": meta.uid,
                    "is_owner": false,
                    "mode": mode,
                    "note": meta.note,
                    "auto_reply": mode != jianmu::WX_MODE_DIRECT,
                    "preview": prev,
                    "last_ts": ts,
                    "unread": unread,
                }),
            ));
        }
    }

    // 3. External `agent://` (mandatory TLS) peers & 商号 (`/home/peers/*/peer.toml`)
    let peers = jianmu::list_peers(home);
    for p in &peers {
        let tid = format!("agent:{}", p.id);
        let is_merchant = p.kind == "merchant";
        let fallback_sub = if is_merchant {
            if !p.tagline.trim().is_empty() {
                format!("商号 · {}", p.tagline.trim())
            } else {
                format!("商号 · {}", p.uri)
            }
        } else {
            p.uri.clone()
        };
        let (prev, ts, unread) = thread_preview(home, &tid, &fallback_sub);
        unread_total += unread;
        let subtitle = if is_merchant {
            if !p.tagline.trim().is_empty() {
                format!("商号 · {}", p.tagline.trim())
            } else {
                "商号 · agent:// 服务".to_string()
            }
        } else if p.mode == "agent_proxy" {
            "agent:// · 白泽代聊（沙箱）".to_string()
        } else {
            "agent:// · 端到端直聊".to_string()
        };
        dynamic_threads.push((
            ts,
            json!({
                "id": tid,
                "peer_id": p.id,
                "kind": if is_merchant { "merchant" } else { "friend" },
                "title": p.name,
                "subtitle": subtitle,
                "transport": TRANSPORT_AGENT_URI,
                "peer_uri": p.uri,
                "mode": p.mode,
                "note": p.note,
                "tagline": p.tagline,
                "category": p.category,
                "app_id": p.app_id,
                "app_manifest_url": p.app_manifest_url,
                "has_app": !p.app_manifest_url.trim().is_empty(),
                "pinned": false,
                "connected": true,
                "preview": prev,
                "last_ts": ts,
                "unread": unread,
            }),
        ));
    }

    dynamic_threads.sort_by_key(|t| std::cmp::Reverse(t.0));
    for (_, tv) in dynamic_threads {
        threads.push(tv);
    }

    let photos_count = list_photos(home).len();
    let files_count = list_files(home).len();
    let weixin_active = wx_accounts
        .iter()
        .any(|a| a["connected"].as_bool().unwrap_or(false));

    let nick = if !profile.my_nickname.trim().is_empty() {
        profile.my_nickname.trim().to_string()
    } else if !default_nickname.trim().is_empty() {
        default_nickname.trim().to_string()
    } else {
        "小白泽".to_string()
    };
    let my_base_uri = resolve_my_agent_base_uri(home);
    let my_card_uri = jianmu::build_my_agent_card_uri(&my_base_uri, &nick);

    let default_mode_label = if profile.default_primary_auto_reply {
        jianmu::WX_MODE_PROXY
    } else {
        jianmu::WX_MODE_DIRECT
    };
    let mut channels_json: Vec<Value> = Vec::new();
    for desc in discover_supported_channels(home) {
        let (bot_count, bound_count, active_count, chan_peers) = match desc.id.as_str() {
            "weixin" => {
                let bound = enriched_wx.len();
                let active = enriched_wx
                    .iter()
                    .filter(|a| a["connected"].as_bool().unwrap_or(false))
                    .count();
                let list: Vec<Value> = enriched_wx
                    .iter()
                    .map(|a| {
                        let uid = a["uid"].as_str().unwrap_or("");
                        let is_owner = a["is_owner"].as_bool().unwrap_or(false);
                        json!({
                            "id": format!("weixin:{uid}"),
                            "uid": uid,
                            "title": a["alias"].as_str().unwrap_or(uid),
                            "mode": a["mode"].as_str().unwrap_or(default_mode_label),
                            "connected": a["connected"].as_bool().unwrap_or(false),
                            "expired": a["expired"].as_bool().unwrap_or(false),
                            "is_owner": is_owner,
                            "is_primary": is_owner,
                        })
                    })
                    .collect();
                (bound, bound, active, list)
            }
            "agent" => {
                let list: Vec<Value> = peers
                    .iter()
                    .map(|p| {
                        json!({
                            "id": format!("agent:{}", p.id),
                            "peer_id": p.id,
                            "title": p.name,
                            "uri": p.uri,
                            "mode": p.mode,
                            "connected": true,
                            "expired": false,
                        })
                    })
                    .collect();
                (1, list.len(), list.len(), list)
            }
            other => {
                let (bots_n, _bots, list) = read_generic_channel_peers(home, other, &profile);
                (bots_n, bots_n.max(list.len()), bots_n, list)
            }
        };
        channels_json.push(json!({
            "id": desc.id,
            "name": desc.name,
            "short_name": desc.short_name,
            "badge": desc.badge,
            "color": desc.color,
            "join_kind": desc.join_kind,
            "multi_peer": desc.multi_peer,
            "hint": desc.hint,
            "default_mode": default_mode_label,
            "bot_count": bot_count,
            "bound_count": bound_count,
            "active_count": active_count,
            "peers": chan_peers,
        }));
    }

    // Keep overview payload ultra-compact (< 3 KB): heavy SVG QR payloads are fetched on demand
    // via `jianmu_channel_code` / `jianmu_my_card` / `jianmu_qr_state` so V8 never stalls parsing SVGs.
    json!({
        "threads": threads,
        "channels": channels_json,
        "weixin_bound": weixin_active,
        "weixin_accounts": enriched_wx,
        "owner_weixin_uid": profile.owner_weixin_uid,
        "auto_reply": profile.default_primary_auto_reply,
        "notify_sound": profile.notify_sound,
        "unread_total": unread_total,
        "peers_count": peers.len(),
        "my_card": {
            "nickname": nick,
            "uri": my_base_uri,
            "card_uri": my_card_uri,
        },
        "counts": {
            "photos": photos_count,
            "files": files_count,
        }
    })
}

/// Fast unread count & latest external inbound message check for Home badge + wake/chime.
pub fn unread_and_latest_external(home: &Path) -> (usize, Option<JianmuMessage>) {
    let _ = jianmu::migrate_legacy_channels_jianmu(home);
    jianmu::scan_all_chats_unread_and_latest_external(home)
}

/// Check if a decoded QR payload is an `agent://` friend card.
pub fn is_agent_peer_qr(raw: &str) -> bool {
    jianmu::parse_agent_peer_qr(raw).is_some()
}

/// Add an `agent://` friend or `?kind=merchant` 商号 from a scanned QR payload (offline-safe).
#[cfg(test)]
pub fn add_peer_from_qr(home: &Path, raw: &str) -> Result<jianmu::PeerEntry, String> {
    add_peer_from_qr_inner(home, raw, false)
}

/// Live camera QR scan entry: auto-probes `describeAgent` over mandatory TLS when `kind=` is
/// omitted so any `agent://merchant/shop` QR is seamlessly recognized as a 商号.
pub fn add_peer_from_qr_live(home: &Path, raw: &str) -> Result<jianmu::PeerEntry, String> {
    add_peer_from_qr_inner(home, raw, true)
}

fn add_peer_from_qr_inner(
    home: &Path,
    raw: &str,
    probe_if_unspecified: bool,
) -> Result<jianmu::PeerEntry, String> {
    let (uri, name, parsed_mode) = jianmu::parse_agent_peer_qr(raw)
        .ok_or_else(|| "二维码不是有效的 agent:// 白泽名片或商号码".to_string())?;
    let mut is_merchant_qr = raw.contains("kind=merchant") || raw.contains("kind=directory");
    if !is_merchant_qr
        && probe_if_unspecified
        && !raw.contains("kind=personal")
        && let Ok(parsed) = baize_acp::AgentUrl::parse(raw)
        && let Ok(card) = baize_acp::block_on_acp(baize_acp::describe_agent(
            &parsed,
            std::time::Duration::from_secs(5),
        ))
        && (card.kind.eq_ignore_ascii_case("merchant")
            || card.kind.eq_ignore_ascii_case("directory"))
    {
        is_merchant_qr = true;
    }
    if is_merchant_qr {
        if let Ok(res) = add_merchant_rpc(home, raw, "baize-phone")
            && let Some(peer_v) = res.get("peer")
            && let Ok(peer) = serde_json::from_value::<jianmu::PeerEntry>(peer_v.clone())
        {
            return Ok(peer);
        }
        return jianmu::save_peer_entry(
            home,
            jianmu::PeerEntry {
                id: jianmu::slug_for_agent_uri(&uri),
                name,
                uri,
                mode: "direct".to_string(),
                note: "扫码添加商号".to_string(),
                added_ts: jianmu::now_unix_secs(),
                kind: "merchant".to_string(),
                token: String::new(),
                app_id: String::new(),
                app_manifest_url: String::new(),
                tagline: String::new(),
                category: String::new(),
                events_cursor: String::new(),
            },
        );
    }
    let explicit_mode = raw.contains("mode=direct") || raw.contains("mode=agent_proxy");
    let effective_mode = if explicit_mode {
        parsed_mode
    } else if jianmu::read_profile(home).default_primary_auto_reply {
        "agent_proxy".to_string()
    } else {
        "direct".to_string()
    };
    jianmu::add_peer(home, &name, &uri, &effective_mode, "扫码添加")
}

pub fn set_peer_mode_rpc(home: &Path, id: &str, mode: &str) -> Result<Value, String> {
    let entry = jianmu::update_peer_mode(home, id, mode)?;
    Ok(json!({ "ok": true, "peer": entry }))
}

/// Probe an `agent://` URI over mandatory TLS via unauthenticated `describeAgent` (ACP v1.1 §10.2)
/// so the user can inspect a 商号 card (and optional `baize.app.v1` app link) BEFORE adding it.
pub fn probe_agent_rpc(raw_uri: &str) -> Result<Value, String> {
    let parsed = baize_acp::AgentUrl::parse(raw_uri).map_err(|e| format!("无效 agent:// 地址：{e}"))?;
    let card = baize_acp::block_on_acp(baize_acp::describe_agent(
        &parsed,
        std::time::Duration::from_secs(12),
    ))
    .map_err(|e| format!("读取商号名片失败：{e}"))?;
    Ok(json!({
        "ok": true,
        "uri": parsed.canonical_base(),
        "card": card,
    }))
}

/// Add a 商号 (Merchant Agent) by probing its `[card]` and auto-requesting a scoped `ac-` token
/// via `requestAccess` (ACP v1.1 §10.2 & §10.3).
pub fn add_merchant_rpc(home: &Path, raw_uri: &str, client_name: &str) -> Result<Value, String> {
    let parsed = baize_acp::AgentUrl::parse(raw_uri).map_err(|e| format!("无效商号地址：{e}"))?;
    let card = baize_acp::block_on_acp(baize_acp::describe_agent(
        &parsed,
        std::time::Duration::from_secs(12),
    ))
    .map_err(|e| format!("读取商号名片失败：{e}"))?;

    let cname = if client_name.trim().is_empty() {
        "baize-phone"
    } else {
        client_name.trim()
    };
    let mut token = String::new();
    let mut auth_status = card.auth_mode.clone();
    if card.auth_mode == "auto_approve" || card.auth_mode == "consent" {
        if let Ok(access) = baize_acp::block_on_acp(baize_acp::request_access(
            &parsed,
            cname,
            std::time::Duration::from_secs(12),
        )) {
            auth_status = access.status;
            if let Some(t) = access.token {
                token = t;
            }
        }
    }

    let base_uri = parsed.canonical_base();
    let slug = jianmu::slug_for_agent_uri(&base_uri);
    // 重扫已有商号时保留历史 token（除非拿到新非空 token）、已装 app_id、events_cursor 与 added_ts
    let existing = jianmu::list_peers(home).into_iter().find(|p| p.id == slug);
    let preserved_token = if !token.trim().is_empty() {
        token
    } else {
        existing.as_ref().map(|p| p.token.clone()).unwrap_or_default()
    };
    let preserved_app_id = existing.as_ref().map(|p| p.app_id.clone()).unwrap_or_default();
    let preserved_cursor = existing.as_ref().map(|p| p.events_cursor.clone()).unwrap_or_default();
    let preserved_added = existing
        .as_ref()
        .map(|p| p.added_ts)
        .filter(|&t| t > 0)
        .unwrap_or_else(jianmu::now_unix_secs);
    let peer = jianmu::save_peer_entry(
        home,
        jianmu::PeerEntry {
            id: slug,
            name: card.title.clone(),
            uri: base_uri,
            mode: "direct".to_string(),
            note: card.tagline.clone(),
            added_ts: preserved_added,
            kind: if card.kind.eq_ignore_ascii_case("directory") {
                "directory".to_string()
            } else if card.kind == "merchant" {
                "merchant".to_string()
            } else {
                "friend".to_string()
            },
            token: preserved_token,
            app_id: preserved_app_id,
            app_manifest_url: card.app_manifest_url.clone().unwrap_or_default(),
            tagline: card.tagline.clone(),
            category: card.category.clone(),
            events_cursor: preserved_cursor,
        },
    )?;

    Ok(json!({
        "ok": true,
        "auth_status": auth_status,
        "peer": peer,
        "card": card,
    }))
}

/// Install a 商号's paired `baize.app.v1` desktop app (一码双态) via the same SHA-256 +
/// tar-jail + `diting ui-check` pipeline used by the App Store, then bind `peer.app_id`.
pub fn install_merchant_app_rpc(home: &Path, peer_id: &str) -> Result<Value, String> {
    let pid = peer_id.trim();
    let mut peer = jianmu::list_peers(home)
        .into_iter()
        .find(|p| p.id == pid)
        .ok_or_else(|| format!("未找到商号：{pid}"))?;
    let manifest_url = peer.app_manifest_url.trim().to_string();
    if manifest_url.is_empty() {
        return Err("该商号暂未声明配套桌面应用包".into());
    }
    let (pkg_url, sha256) = crate::store_host::fetch_merchant_app_manifest(&manifest_url)?;
    let installed = crate::store_host::store_install(home, &pkg_url, &sha256)?;
    let app_id = installed
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let title = installed
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or(&peer.name)
        .to_string();
    if !app_id.is_empty() {
        peer.app_id = app_id.clone();
        let _ = jianmu::save_peer_entry(home, peer);
    }
    Ok(json!({
        "ok": true,
        "peer_id": pid,
        "app_id": app_id,
        "title": title,
    }))
}

/// Poll proactive notifications (`events/poll`, zero inbound ports) from every registered 商号.
/// Polls in bounded parallel batches (max 4 concurrent, 5s timeout each) so one offline merchant
/// never stalls others, and enforces a 20-event / 4KB-text cap per merchant per cycle.
pub fn poll_merchant_events_once(home: &Path) -> usize {
    const MAX_EVENTS_PER_POLL: usize = 20;
    const MAX_EVENT_TEXT_CHARS: usize = 4096;

    let merchants: Vec<jianmu::PeerEntry> = jianmu::list_peers(home)
        .into_iter()
        .filter(|p| p.kind == "merchant")
        .collect();
    if merchants.is_empty() {
        return 0;
    }
    let mut total_new = 0usize;
    for chunk in merchants.chunks(4) {
        let results: Vec<(jianmu::PeerEntry, Option<baize_acp::EventsPollResult>)> =
            std::thread::scope(|s| {
                let handles: Vec<_> = chunk
                    .iter()
                    .cloned()
                    .map(|peer| {
                        s.spawn(move || {
                            let Ok(parsed) = baize_acp::AgentUrl::parse(&peer.uri) else {
                                return (peer, None);
                            };
                            let tok = (!peer.token.trim().is_empty()).then_some(peer.token.as_str());
                            let cursor = (!peer.events_cursor.trim().is_empty())
                                .then_some(peer.events_cursor.as_str());
                            let res = baize_acp::block_on_acp(baize_acp::poll_events(
                                &parsed,
                                tok,
                                cursor,
                                0,
                                std::time::Duration::from_secs(5),
                            ))
                            .ok();
                            (peer, res)
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .filter_map(|h| h.join().ok())
                    .collect()
            });

        for (mut peer, maybe_res) in results {
            let Some(res) = maybe_res else {
                continue;
            };
            if res.events.is_empty() {
                continue;
            }
            let tid = format!("agent:{}", peer.id);
            for ev in res.events.iter().take(MAX_EVENTS_PER_POLL) {
                let ts = if ev.ts > 0 { ev.ts } else { jianmu::now_unix_secs() };
                if !ev.text.trim().is_empty() {
                    let capped_text: String = ev.text.chars().take(MAX_EVENT_TEXT_CHARS).collect();
                    let _ = jianmu::append_message(
                        home,
                        &JianmuMessage {
                            id: jianmu::new_msg_id(),
                            thread_id: tid.clone(),
                            transport: TRANSPORT_AGENT_URI.into(),
                            peer_uri: peer.uri.clone(),
                            direction: "in".into(),
                            sender: peer.name.clone(),
                            ts,
                            kind: "text".into(),
                            text: capped_text,
                            saved_path: None,
                            filename: None,
                            size: None,
                        },
                    );
                }
                if let Some(ref card) = ev.card
                    && let Ok(card_json) = serde_json::to_string(card)
                {
                    let _ = jianmu::append_message(
                        home,
                        &JianmuMessage {
                            id: jianmu::new_msg_id(),
                            thread_id: tid.clone(),
                            transport: TRANSPORT_AGENT_URI.into(),
                            peer_uri: peer.uri.clone(),
                            direction: "in".into(),
                            sender: peer.name.clone(),
                            ts,
                            kind: "card".into(),
                            text: card_json,
                            saved_path: None,
                            filename: None,
                            size: None,
                        },
                    );
                }
                total_new += 1;
            }
            if !res.cursor.trim().is_empty() && res.cursor != peer.events_cursor {
                peer.events_cursor = res.cursor;
                let _ = jianmu::save_peer_entry(home, peer);
            }
        }
    }
    total_new
}

/// Spawn a lightweight background poller for proactive 商号 notifications (`events/poll`).
/// Performs zero network I/O when no `kind == "merchant"` peers exist.
pub fn spawn_merchant_event_poller(home: std::path::PathBuf) {
    std::thread::Builder::new()
        .name("jianmu-merchant-poll".into())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(12));
            loop {
                let added = poll_merchant_events_once(&home);
                if added > 0 && jianmu::read_profile(&home).notify_sound {
                    play_notify_chime();
                }
                std::thread::sleep(std::time::Duration::from_secs(30));
            }
        })
        .ok();
}

/// Play a soft, pleasant two-tone jade notification chime (880Hz -> 1175Hz, ~180ms) via `/bin/snd-play`.
/// Non-blocking fire-and-forget on a background thread; silently no-ops if audio hardware is absent.
pub fn play_notify_chime() {
    if !Path::new("/bin/snd-play").is_file() {
        return;
    }
    std::thread::spawn(|| {
        let Ok(dev) = hwd::from_path(&hwd::default_path()) else {
            return;
        };
        let rate = dev.audio.rate.max(16_000) as usize;
        let chans = dev.audio.playback_channels.max(1) as usize;
        let dur_ms = 180usize;
        let total_frames = rate * dur_ms / 1000;
        let expected_len = (total_frames * chans * 2) as u64;
        let raw_path = "/tmp/aginx-jianmu-chime.raw";
        let cached_ok = fs::metadata(raw_path).is_ok_and(|m| m.len() == expected_len);
        if !cached_ok {
            let mut pcm = Vec::with_capacity(expected_len as usize);
            let split = total_frames * 45 / 100;
            for i in 0..total_frames {
                let t = i as f32 / rate as f32;
                let (freq, local_pos, local_len) = if i < split {
                    (880.0f32, i as f32, split as f32)
                } else {
                    (1174.66f32, (i - split) as f32, (total_frames - split) as f32)
                };
                // Smooth raised-cosine attack + exponential decay for gentle glass-chime timbre
                let env = (local_pos / (rate as f32 * 0.008)).min(1.0)
                    * (-3.8f32 * (local_pos / local_len.max(1.0))).exp();
                let s = (2.0 * std::f32::consts::PI * freq * t).sin() * env * 9000.0;
                let sample = (s.clamp(-32767.0, 32767.0)) as i16;
                let bytes = sample.to_le_bytes();
                for _ in 0..chans {
                    pcm.extend_from_slice(&bytes);
                }
            }
            if fs::write(raw_path, &pcm).is_err() {
                return;
            }
        }
        let vol = dev.audio.volume_min.clamp(55, 72).to_string();
        let _ = Command::new("/bin/snd-play")
            .args([
                dev.audio.playback_pcm.as_str(),
                raw_path,
                &rate.to_string(),
                &chans.to_string(),
                &vol,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

pub fn jianmu_messages_json(home: &Path, thread_id: &str, limit: usize) -> Value {
    let _ = jianmu::migrate_legacy_channels_jianmu(home);
    let msgs = jianmu::read_chat_messages(home, thread_id, limit.clamp(1, 200));
    let items: Vec<Value> = msgs
        .into_iter()
        .map(|m| {
            let exists = m
                .saved_path
                .as_deref()
                .map(|p| Path::new(p).is_file())
                .unwrap_or(false);
            json!({
                "id": m.id,
                "thread_id": m.thread_id,
                "transport": m.transport,
                "peer_uri": m.peer_uri,
                "direction": m.direction,
                "sender": m.sender,
                "ts": m.ts,
                "kind": m.kind,
                "text": m.text,
                "saved_path": m.saved_path,
                "filename": m.filename,
                "size": m.size,
                "file_exists": exists,
            })
        })
        .collect();
    let acted_cards = jianmu::read_acted_cards(home, thread_id);
    json!({
        "thread_id": thread_id,
        "messages": items,
        "acted_cards": acted_cards,
    })
}


pub fn set_auto_reply(home: &Path, enabled: bool) -> Result<Value, String> {
    let mut profile = jianmu::read_profile(home);
    profile.default_primary_auto_reply = enabled;
    jianmu::write_profile(home, &profile)?;
    Ok(json!({ "ok": true, "weixin_auto_reply": enabled }))
}

pub fn set_channel_contact_rpc(
    home: &Path,
    channel_id: &str,
    uid: &str,
    alias: &str,
    mode: &str,
    note: &str,
) -> Result<Value, String> {
    let cid = if channel_id.trim().is_empty() {
        "weixin"
    } else {
        channel_id.trim()
    };
    let meta = jianmu::set_channel_contact(home, cid, uid, alias, mode, note)?;
    Ok(json!({ "ok": true, "channel_id": cid, "uid": uid.trim(), "contact": meta }))
}

pub fn set_owner_weixin_rpc(home: &Path, uid: &str) -> Result<Value, String> {
    let profile = jianmu::set_owner_weixin_uid(home, uid)?;
    Ok(json!({
        "ok": true,
        "owner_weixin_uid": profile.owner_weixin_uid,
    }))
}

pub fn remove_channel_contact_rpc(
    home: &Path,
    channel_id: &str,
    uid: &str,
) -> Result<Value, String> {
    let cid = if channel_id.trim().is_empty() {
        "weixin"
    } else {
        channel_id.trim()
    };
    let uid = uid.trim();
    if uid.is_empty() || uid == "." || uid == ".." || uid.contains('/') || uid.contains('\\') {
        return Err("无效联系人标识".into());
    }
    if cid == "weixin" {
        let session_file = home.join("channels/weixin/senders").join(uid).join("session.json");
        if session_file.is_file() {
            let _ = fs::remove_file(&session_file);
        }
        let profile = jianmu::read_profile(home);
        if profile.owner_weixin_uid.trim() == uid {
            let _ = jianmu::set_owner_weixin_uid(home, "");
        }
    }
    jianmu::delete_chat_dir(home, &format!("{cid}:{uid}"))?;
    Ok(json!({ "ok": true, "channel_id": cid, "removed": uid }))
}

pub fn mark_read_rpc(home: &Path, thread_id: &str) -> Result<Value, String> {
    let tid = thread_id.trim();
    if tid.is_empty() {
        return Err("无效会话 ID".into());
    }
    let latest_ts = jianmu::read_chat_messages(home, tid, 1)
        .last()
        .map(|m| m.ts)
        .unwrap_or(0);
    let ts = jianmu::mark_thread_read(home, tid, latest_ts)?;
    Ok(json!({ "ok": true, "thread_id": tid, "ts": ts }))
}

pub fn set_profile_rpc(
    home: &Path,
    nickname: Option<&str>,
    notify_sound: Option<bool>,
) -> Result<Value, String> {
    let mut profile = jianmu::read_profile(home);
    if let Some(n) = nickname {
        profile.my_nickname = n.trim().chars().take(24).collect();
    }
    if let Some(snd) = notify_sound {
        profile.notify_sound = snd;
    }
    jianmu::write_profile(home, &profile)?;
    Ok(json!({
        "ok": true,
        "my_nickname": profile.my_nickname,
        "notify_sound": profile.notify_sound,
    }))
}

/// Explicitly export ("保存到相册") a jailed chat image into `/home/photos/`.
pub fn save_to_photos_rpc(home: &Path, raw_path: &str) -> Result<Value, String> {
    let target = resolve_jailed_file(home, raw_path, true, true, true)?;
    let (dest, name) = jianmu::copy_to_system_photos(home, &target)?;
    Ok(json!({
        "ok": true,
        "name": name,
        "path": dest.to_string_lossy(),
    }))
}

/// Explicitly export ("另存到文件") a jailed chat file into `/home/files/`.
pub fn save_to_files_rpc(home: &Path, raw_path: &str) -> Result<Value, String> {
    let target = resolve_jailed_file(home, raw_path, true, true, true)?;
    let (dest, name) = jianmu::copy_to_system_files(home, &target)?;
    Ok(json!({
        "ok": true,
        "name": name,
        "path": dest.to_string_lossy(),
    }))
}

/// List all images & files archived inside one chat's `Image/` + `File/` folders (WeChat style).
pub fn chat_media_rpc(home: &Path, thread_id: &str) -> Value {
    let items = jianmu::list_chat_media(home, thread_id);
    json!({
        "thread_id": thread_id,
        "items": items,
    })
}

/// Clear chat messages & per-chat media for one thread (never touches `/home/photos` or `/home/files`).
pub fn clear_chat_rpc(home: &Path, thread_id: &str) -> Result<Value, String> {
    let tid = thread_id.trim();
    if tid.is_empty() {
        return Err("无效会话 ID".into());
    }
    jianmu::clear_chat_history(home, tid)?;
    Ok(json!({ "ok": true, "thread_id": tid }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use crate::media_host::{
        delete_jailed_file, list_files, list_photos, preview_file, read_media_data_url,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(1);

    fn tmp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "baize-jmhost-{}-{}-{}",
            tag,
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(p.join("photos")).unwrap();
        fs::create_dir_all(p.join("files")).unwrap();
        fs::create_dir_all(p.join("knowledge")).unwrap();
        p
    }

    #[test]
    fn system_session_allowlist_blocks_third_party_apps() {
        assert!(is_system_session("home"));
        assert!(is_system_session("app-jianmu"));
        assert!(is_system_session("app-photos"));
        assert!(is_system_session("app-files"));
        assert!(is_system_session("app-video"));
        assert!(is_system_session("app-music"));
        assert!(is_system_session("app-phone"));
        assert!(is_system_session("app-sms"));
        assert!(!is_system_session("app-sudoku"));
        assert!(!is_system_session("app-racing"));
        assert!(is_protected_core_app("phone"));
        assert!(is_protected_core_app("jianmu"));
        assert!(is_protected_core_app("sms"));
        assert!(is_protected_core_app("video"));
        assert!(is_protected_core_app("music"));
        assert!(is_protected_core_app("store"));
        assert!(!is_protected_core_app("sudoku"));
    }

    #[test]
    fn jailed_file_ops_block_escape_and_allow_jianmu_save_as() {
        let h = tmp_home("jail");
        let secret = h.join("knowledge/secret.md");
        fs::write(&secret, "top-secret").unwrap();
        let file = h.join("files/auth.json");
        fs::write(&file, r#"{"token":"ok"}"#).unwrap();
        let photo = h.join("photos/cam_1.png");
        fs::write(&photo, [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0]).unwrap();

        // Chat-local image & file under /home/jianmu/chats/wx-u1/
        let (chat_img, _) = jianmu::save_chat_image(
            &h,
            "weixin:u1",
            "wx",
            &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 9],
        )
        .unwrap();
        let (chat_vid, chat_vid_name) = jianmu::save_chat_video(
            &h,
            "weixin:u1",
            "wx",
            b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isommp41",
        )
        .unwrap();
        let (chat_pdf, _) = jianmu::save_chat_file(&h, "weixin:u1", "plan.pdf", b"%PDF-1.7").unwrap();

        // Negative: escape outside photos/files/chats MUST fail
        assert!(resolve_jailed_file(&h, &secret.to_string_lossy(), true, true, true).is_err());
        assert!(save_to_photos_rpc(&h, &secret.to_string_lossy()).is_err());
        assert!(save_to_files_rpc(&h, &secret.to_string_lossy()).is_err());
        assert!(delete_jailed_file(&h, &secret.to_string_lossy()).is_err());
        // Negative: delete_jailed_file MUST NOT delete files inside /home/jianmu/chats/
        assert!(delete_jailed_file(&h, &chat_pdf.to_string_lossy()).is_err());
        assert!(secret.is_file());
        assert!(chat_pdf.is_file());

        // Positive: preview & media_read work across /home/photos, /home/files, AND /home/jianmu/chats
        assert_eq!(list_files(&h).len(), 1);
        assert_eq!(list_photos(&h).len(), 1);
        assert_eq!(chat_media_rpc(&h, "weixin:u1")["items"].as_array().unwrap().len(), 3);
        let prev = preview_file(&h, &file.to_string_lossy()).unwrap();
        assert_eq!(prev["kind"], "text");
        assert_eq!(prev["category"], "credential");
        let img = read_media_data_url(&h, &chat_img.to_string_lossy(), Some(480), false).unwrap();
        assert!(img["data_url"].as_str().unwrap().starts_with("data:image/png;base64,"));

        // Positive: explicit Save-As exports chat image & video to /home/photos, and file to /home/files
        let exp_p = save_to_photos_rpc(&h, &chat_img.to_string_lossy()).unwrap();
        let exp_v = save_to_photos_rpc(&h, &chat_vid.to_string_lossy()).unwrap();
        let exp_f = save_to_files_rpc(&h, &chat_pdf.to_string_lossy()).unwrap();
        assert_eq!(exp_v["name"].as_str().unwrap(), chat_vid_name);
        let photos_now = list_photos(&h);
        assert_eq!(photos_now.len(), 3);
        assert!(photos_now.iter().any(|p| p["kind"] == "video" && p["name"] == chat_vid_name));
        assert_eq!(list_files(&h).len(), 2);
        assert!(Path::new(exp_p["path"].as_str().unwrap()).is_file());
        assert!(Path::new(exp_v["path"].as_str().unwrap()).is_file());
        assert!(Path::new(exp_f["path"].as_str().unwrap()).is_file());

        // Positive: video message preview renders as "[视频] ..."
        jianmu::append_message(
            &h,
            &JianmuMessage {
                id: "jm_vid_1".into(),
                thread_id: "weixin:u1".into(),
                transport: TRANSPORT_WEIXIN_ILINK.into(),
                peer_uri: "weixin://u1".into(),
                direction: "in".into(),
                sender: "好友".into(),
                ts: 1798369100,
                kind: "video".into(),
                text: String::new(),
                saved_path: Some(chat_vid.to_string_lossy().to_string()),
                filename: Some(chat_vid_name.clone()),
                size: Some(24),
            },
        )
        .unwrap();
        let (vprev, _, _) = thread_preview(&h, "weixin:u1", "");
        assert!(vprev.starts_with("[视频] "), "{vprev}");

        // Clearing chat removes chat files (incl. Video/), leaves explicitly exported photos/files intact!
        clear_chat_rpc(&h, "weixin:u1").unwrap();
        assert!(!chat_img.exists() && !chat_vid.exists() && !chat_pdf.exists());
        assert_eq!(list_photos(&h).len(), 3);
        assert_eq!(list_files(&h).len(), 2);

        delete_jailed_file(&h, &file.to_string_lossy()).unwrap();
        assert!(!file.exists());
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn jianmu_overview_combines_self_weixin_and_agent_peers() {
        let h = tmp_home("overview");
        jianmu::add_peer(&h, "张三的白泽", "agent://zhang.relay.aginx.net/system", "direct", "")
            .unwrap();
        let ov = jianmu_overview(&h, "小白泽");
        let threads = ov["threads"].as_array().unwrap();
        assert_eq!(threads.len(), 3);
        assert_eq!(threads[0]["id"], THREAD_SELF_BAIZE);
        assert_eq!(ov["my_card"]["nickname"], "小白泽");
        assert!(ov["my_card"].get("svg").is_none(), "overview must stay slim without inline SVG");
        let card_unconf = jianmu_my_card(&h, "小白泽");
        assert_eq!(card_unconf["configured"], false);
        assert_eq!(card_unconf["svg"], "");
        // Once user configures their own static IP or relay, card emits a valid SVG QR
        fs::create_dir_all(h.join("aginx")).unwrap();
        fs::write(
            h.join("aginx/config.toml"),
            "[relay]\nmode = \"direct\"\nagent_uri = \"agent://203.0.113.10:7788/system\"\n",
        )
        .unwrap();
        let card = jianmu_my_card(&h, "小白泽");
        assert_eq!(card["configured"], true);
        assert!(card["svg"].as_str().unwrap().starts_with("<svg "));
        assert!(is_agent_peer_qr(card["card_uri"].as_str().unwrap()));
        let _ = fs::remove_file(h.join("aginx/config.toml"));
        let added = add_peer_from_qr(&h, "agent://lisi.relay.aginx.net/system?name=%E6%9D%8E%E5%9B%9B").unwrap();
        assert_eq!(added.name, "李四");
        assert_eq!(added.uri, "agent://lisi.relay.aginx.net/system");
        assert_eq!(added.mode, "agent_proxy", "newly scanned agent peer defaults to 白泽代聊");

        // Owner can safely toggle peer mode to direct anytime
        let toggled = set_peer_mode_rpc(&h, &added.id, "direct").unwrap();
        assert_eq!(toggled["peer"]["mode"], "direct");

        // Multi-channel catalog: all 5 channels (weixin, wecom, feishu, dingtalk, agent)
        let chans = ov["channels"].as_array().unwrap();
        assert!(chans.iter().any(|c| c["id"] == "weixin" && c["join_kind"] == "qr_login"));
        assert!(chans.iter().any(|c| c["id"] == "wecom" && c["join_kind"] == "qr_login"));
        assert!(chans.iter().any(|c| c["id"] == "feishu" && c["join_kind"] == "qr_login"));
        assert!(chans.iter().any(|c| c["id"] == "dingtalk" && c["join_kind"] == "qr_login"));
        assert!(chans.iter().any(|c| c["id"] == "agent" && c["join_kind"] == "static_qr"));
        assert_eq!(chans[0]["default_mode"], "proxy");

        // Inbound Feishu chat + bound bot session surface in threads & channels[feishu].peers with proxy default
        fs::create_dir_all(h.join("channels/feishu/senders/cli_bot1")).unwrap();
        fs::write(
            h.join("channels/feishu/senders/cli_bot1/session.json"),
            r#"{"channel":"feishu","app_id":"cli_bot1","app_secret":"sec","brand":"feishu"}"#,
        )
        .unwrap();
        jianmu::ensure_channel_chat_meta(&h, "feishu", "cli_bot1", "ou_alice", "Alice").unwrap();
        let ov_fs = jianmu_overview(&h, "小白泽");
        assert!(ov_fs["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == "feishu:ou_alice" && t["mode"] == "proxy" && t["connected"] == true));
        set_channel_contact_rpc(&h, "feishu", "ou_alice", "Alice 飞书", "direct", "").unwrap();
        let ov_fs2 = jianmu_overview(&h, "小白泽");
        assert!(ov_fs2["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == "feishu:ou_alice" && t["mode"] == "direct" && t["title"] == "Alice 飞书"));

        // Relay URI resolution: unconfigured -> empty (zero hardcoded third-party relay),
        // custom static IP -> agent://<ip>/system, custom domain -> agent://<id>.<domain>/system,
        // legacy id-only -> agent://<id>.relay.aginx.net/system.
        let missing_sys = h.join("nonexistent-sys-config.toml");
        assert_eq!(
            crate::jianmu_channels::resolve_my_agent_base_uri_with_sys(&h, &missing_sys),
            ""
        );
        fs::create_dir_all(h.join("aginx")).unwrap();
        fs::write(
            h.join("aginx/config.toml"),
            "[relay]\nmode = \"direct\"\nagent_uri = \"agent://203.0.113.10:7788/system\"\n",
        )
        .unwrap();
        assert_eq!(
            crate::jianmu_channels::resolve_my_agent_base_uri_with_sys(&h, &missing_sys),
            "agent://203.0.113.10:7788/system"
        );
        fs::write(
            h.join("aginx/config.toml"),
            "[relay]\nmode = \"relay\"\nid = \"phone1\"\ndomain = \"relay.example.com\"\n",
        )
        .unwrap();
        assert_eq!(
            crate::jianmu_channels::resolve_my_agent_base_uri_with_sys(&h, &missing_sys),
            "agent://phone1.relay.example.com/system"
        );
        fs::write(h.join("aginx/config.toml"), "[relay]\nid = \"phone1\"\n").unwrap();
        assert_eq!(
            resolve_my_agent_base_uri(&h),
            "agent://phone1.relay.aginx.net/system"
        );

        // Adding a new channel directory WITH join_uri (e.g. telegram) automatically adds a 3rd channel & QR code,
        // while a publish-only directory WITHOUT join_uri (e.g. weixin-oa) MUST NOT leak into scannable channels!
        let tg_dir = h.join("channels/telegram");
        fs::create_dir_all(&tg_dir).unwrap();
        fs::write(
            tg_dir.join("channel.toml"),
            "type = \"telegram\"\njoin_uri = \"https://t.me/baize_demo_bot\"\n",
        )
        .unwrap();
        let oa_dir = h.join("channels/weixin-oa");
        fs::create_dir_all(&oa_dir).unwrap();
        fs::write(oa_dir.join("channel.toml"), "type = \"weixin-oa\"\n").unwrap();
        let ov2 = jianmu_overview(&h, "小白泽");
        let chans2 = ov2["channels"].as_array().unwrap();
        assert!(chans2.iter().any(|c| c["id"] == "telegram" && c["join_kind"] == "static_qr"));
        assert!(
            !chans2.iter().any(|c| c["id"] == "weixin-oa"),
            "publish-only channel without join_uri must not appear as scannable QR channel"
        );
        let tg_qr = jianmu_channel_code(&h, "小白泽", "telegram", false).unwrap();
        assert_eq!(tg_qr["status"], "qr");
        assert!(tg_qr["svg"].as_str().unwrap().starts_with("<svg "));
        let ag_qr = jianmu_channel_code(&h, "小白泽", "agent", false).unwrap();
        assert!(ag_qr["svg"].as_str().unwrap().starts_with("<svg "));

        // Negative: unknown or traversal channel ID must be rejected
        assert!(jianmu_channel_code(&h, "小白泽", "../etc", false).is_err());
        assert!(jianmu_channel_code(&h, "小白泽", "nonexistent_channel", false).is_err());

        // Owner isolation in Jianmu host RPC & overview:
        // Alphabetically-first guest (`a_guest`) MUST NOT get `is_owner: true` or `assistant`!
        for uid in ["a_guest@im.wechat", "z_owner@im.wechat"] {
            let dir = h.join("channels/weixin/senders").join(uid);
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                dir.join("session.json"),
                format!(r#"{{"bot_token":"tok-{uid}","bot_id":"b","user_id":"{uid}"}}"#),
            )
            .unwrap();
        }
        set_owner_weixin_rpc(&h, "z_owner@im.wechat").unwrap();
        assert!(
            set_channel_contact_rpc(&h, "weixin", "a_guest@im.wechat", "外部好友", "assistant", "")
                .is_err(),
            "host RPC must forbid enabling assistant mode for non-owner peer"
        );
        set_channel_contact_rpc(&h, "weixin", "z_owner@im.wechat", "我的微信", "assistant", "")
            .unwrap();
        let ov_iso = jianmu_overview(&h, "小白泽");
        assert_eq!(ov_iso["owner_weixin_uid"], "z_owner@im.wechat");
        let wx_list = ov_iso["weixin_accounts"].as_array().unwrap();
        let guest_acc = wx_list.iter().find(|a| a["uid"] == "a_guest@im.wechat").unwrap();
        let owner_acc = wx_list.iter().find(|a| a["uid"] == "z_owner@im.wechat").unwrap();
        assert_eq!(guest_acc["is_owner"], false);
        assert_ne!(guest_acc["mode"], "assistant");
        assert_eq!(owner_acc["is_owner"], true);
        assert_eq!(owner_acc["mode"], "assistant");

        // Douyin `creator_reuse` channel status & code flow:
        // 1. Negative: before creator login (or logged_in=false), bot_count=0, connected=false,
        //    and jianmu_channel_code("douyin", true) returns `unconfigured` without invoking aginx-channels.
        fs::create_dir_all(h.join("dy")).unwrap();
        fs::write(h.join("dy/creator.json"), r#"{"logged_in":false,"state":"idle"}"#).unwrap();
        jianmu::ensure_channel_chat_meta(&h, "douyin", "douyin", "c_abcd1234", "抖音好友").unwrap();
        let ov_dy_off = jianmu_overview(&h, "小白泽");
        let dy_chan_off = ov_dy_off["channels"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "douyin")
            .unwrap();
        assert_eq!(dy_chan_off["bot_count"], 0);
        assert_eq!(dy_chan_off["active_count"], 0);
        assert!(ov_dy_off["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == "douyin:c_abcd1234" && t["connected"] == false));
        let dy_code_off = jianmu_channel_code(&h, "小白泽", "douyin", true).unwrap();
        assert_eq!(dy_code_off["join_kind"], "creator_reuse");
        assert_eq!(dy_code_off["status"], "unconfigured");
        assert_eq!(dy_code_off["connected"], false);

        // 2. Positive: once creator.json has logged_in=true, bot_count=1, thread & peer connected=true,
        //    and jianmu_channel_code returns status="connected" with creator nickname.
        fs::write(
            h.join("dy/creator.json"),
            r#"{"logged_in":true,"state":"logged_in","nickname":"测试创作者","douyin_id":"demo_dy"}"#,
        )
        .unwrap();
        let ov_dy_on = jianmu_overview(&h, "小白泽");
        let dy_chan_on = ov_dy_on["channels"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "douyin")
            .unwrap();
        assert_eq!(dy_chan_on["bot_count"], 1);
        assert_eq!(dy_chan_on["active_count"], 1);
        assert_eq!(dy_chan_on["peers"][0]["connected"], true);
        assert!(ov_dy_on["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == "douyin:c_abcd1234" && t["connected"] == true));
        let dy_code_on = jianmu_channel_code(&h, "小白泽", "douyin", false).unwrap();
        assert_eq!(dy_code_on["status"], "connected");
        assert_eq!(dy_code_on["connected"], true);
        assert_eq!(dy_code_on["nickname"], "测试创作者");

        let _ = fs::remove_dir_all(&h);
    }
}
