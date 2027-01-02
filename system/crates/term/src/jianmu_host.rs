//! Thin 建木 (`app-jianmu`) host proxy & OS-shell boundary inside `aginx-term` (Stage 2).
//!
//! All core messaging state, single-writer ledger operations, in-process channel sends, and
//! merchant polling now live in the dedicated `aginx-channels` bus daemon (`/run/aginx-jianmu.sock`),
//! with pure shared logic in `baize_common::jianmu::service`.
//!
//! This module retains ONLY:
//! - Built-in shell session security (`is_system_session`, `is_protected_core_app`)
//! - O(1) bus-first watch/unread probes (`jianmu_watch_stamp`, `unread_and_latest_external`)
//! - Shell-local file vault exports (`save_to_photos_rpc`, `save_to_files_rpc`), app installation
//!   (`install_merchant_app_rpc`), QR camera peer handoff (`add_peer_from_qr_live`), and chime audio
//! - Transparent bus-first RPC wrappers with offline fallback for host unit tests / recovery shells.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use baize_common::jianmu::bus;
#[cfg(test)]
use baize_common::jianmu::service as jm_svc;
use baize_common::jianmu::{self, JianmuMessage};
use serde_json::{json, Value};

pub use baize_common::jianmu::service::{
    chat_media_rpc, clear_chat_rpc, jianmu_channel_code, jianmu_messages_json, jianmu_my_card,
    jianmu_overview, jianmu_qr_state, mark_read_rpc, remove_channel_contact_rpc, set_auto_reply,
    set_channel_contact_rpc, set_owner_weixin_rpc, set_peer_mode_rpc, set_profile_rpc,
    start_channel_qr_login, JIANMU_QR_STATE_PATH,
};
#[cfg(test)]
pub use baize_common::jianmu::service::resolve_my_agent_base_uri;
pub use crate::jianmu_send::{
    draft_reply_blocking, jianmu_card_action_blocking, jianmu_send_blocking,
};
use crate::media_host::resolve_jailed_file;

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
            | "android"
    )
}

/// O(1) stamp watching both the live `aginx-jianmu` bus sequence (`seq`) and filesystem markers
/// (QR state + channel session dir) without scanning chat directories.
pub fn jianmu_watch_stamp(
    home: &Path,
) -> (Option<SystemTime>, Option<SystemTime>, Option<SystemTime>, u64) {
    let bus_seq = bus::query_bus_status(home).map(|s| s.seq).unwrap_or(0);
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
    (seq_mt, qr_mt, ch_mt, bus_seq)
}

/// Fast unread count & latest external inbound message check for Home badge + wake/chime.
/// Queries `aginx-jianmu` bus first (O(1) UDS), falling back to Stage 1 O(N `chat.json`) scan.
pub fn unread_and_latest_external(home: &Path) -> (usize, Option<JianmuMessage>) {
    if let Some(st) = bus::query_bus_status(home) {
        let latest = if !st.latest_ext_id.is_empty() {
            Some(JianmuMessage {
                id: st.latest_ext_id,
                thread_id: st.latest_ext_thread,
                direction: "in".into(),
                sender: st.latest_ext_sender,
                ts: st.latest_ext_ts,
                kind: "text".into(),
                text: st.latest_ext_preview,
                ..Default::default()
            })
        } else {
            None
        };
        return (st.unread_total, latest);
    }
    let _ = jianmu::migrate_legacy_channels_jianmu(home);
    jianmu::scan_all_chats_unread_and_latest_external(home)
}

/// Bus-first RPC forwarder with graceful offline fallback for `aginx-term` (`diting_rpc.rs`).
pub fn proxy_bus_or_local<F>(
    home: &Path,
    method: &str,
    params: Value,
    timeout: Duration,
    fallback: F,
) -> Result<Value, String>
where
    F: FnOnce() -> Result<Value, String>,
{
    if let Some(res) = bus::call_if_available(home, method, params, timeout) {
        return res;
    }
    fallback()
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
            Duration::from_secs(5),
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
    if let Some(Ok(v)) = bus::call_if_available(
        home,
        "jianmu_add_peer",
        json!({
            "name": name,
            "uri": uri,
            "mode": effective_mode,
            "note": "扫码添加",
        }),
        Duration::from_secs(5),
    ) && let Some(pv) = v.get("peer")
        && let Ok(peer) = serde_json::from_value::<jianmu::PeerEntry>(pv.clone())
    {
        return Ok(peer);
    }
    jianmu::add_peer(home, &name, &uri, &effective_mode, "扫码添加")
}

/// Probe an `agent://` URI (bus-first, offline fallback).
pub fn probe_agent_rpc(home: &Path, raw_uri: &str) -> Result<Value, String> {
    proxy_bus_or_local(
        home,
        "jianmu_probe_agent",
        json!({ "uri": raw_uri }),
        Duration::from_secs(18),
        || {
            let parsed = baize_acp::AgentUrl::parse(raw_uri)
                .map_err(|e| format!("无效 agent:// 地址：{e}"))?;
            let card = baize_acp::block_on_acp(baize_acp::describe_agent(
                &parsed,
                Duration::from_secs(12),
            ))
            .map_err(|e| format!("读取商号名片失败：{e}"))?;
            Ok(json!({ "ok": true, "uri": parsed.canonical_base(), "card": card }))
        },
    )
}

/// Add a 商号 (Merchant Agent) via bus-first RPC (falls back to direct ACP when offline).
pub fn add_merchant_rpc(home: &Path, raw_uri: &str, client_name: &str) -> Result<Value, String> {
    proxy_bus_or_local(
        home,
        "jianmu_add_merchant",
        json!({ "uri": raw_uri, "client_name": client_name }),
        Duration::from_secs(25),
        || {
            let parsed = baize_acp::AgentUrl::parse(raw_uri)
                .map_err(|e| format!("无效商号地址：{e}"))?;
            let card = baize_acp::block_on_acp(baize_acp::describe_agent(
                &parsed,
                Duration::from_secs(12),
            ))
            .map_err(|e| format!("读取商号名片失败：{e}"))?;
            let cname = if client_name.trim().is_empty() {
                "baize-phone"
            } else {
                client_name.trim()
            };
            let mut token = String::new();
            let mut auth_status = card.auth_mode.clone();
            if (card.auth_mode == "auto_approve" || card.auth_mode == "consent")
                && let Ok(access) = baize_acp::block_on_acp(baize_acp::request_access(
                    &parsed,
                    cname,
                    Duration::from_secs(12),
                ))
            {
                auth_status = access.status;
                if let Some(t) = access.token {
                    token = t;
                }
            }
            let base_uri = parsed.canonical_base();
            let slug = jianmu::slug_for_agent_uri(&base_uri);
            let existing = jianmu::list_peers(home).into_iter().find(|p| p.id == slug);
            let peer = jianmu::save_peer_entry(
                home,
                jianmu::PeerEntry {
                    id: slug,
                    name: card.title.clone(),
                    uri: base_uri,
                    mode: "direct".to_string(),
                    note: card.tagline.clone(),
                    added_ts: existing
                        .as_ref()
                        .map(|p| p.added_ts)
                        .filter(|&t| t > 0)
                        .unwrap_or_else(jianmu::now_unix_secs),
                    kind: if card.kind.eq_ignore_ascii_case("directory") {
                        "directory".to_string()
                    } else if card.kind == "merchant" {
                        "merchant".to_string()
                    } else {
                        "friend".to_string()
                    },
                    token: if !token.trim().is_empty() {
                        token
                    } else {
                        existing.as_ref().map(|p| p.token.clone()).unwrap_or_default()
                    },
                    app_id: existing
                        .as_ref()
                        .map(|p| p.app_id.clone())
                        .unwrap_or_default(),
                    app_manifest_url: card.app_manifest_url.clone().unwrap_or_default(),
                    tagline: card.tagline.clone(),
                    category: card.category.clone(),
                    events_cursor: existing
                        .as_ref()
                        .map(|p| p.events_cursor.clone())
                        .unwrap_or_default(),
                },
            )?;
            Ok(json!({ "ok": true, "auth_status": auth_status, "peer": peer, "card": card }))
        },
    )
}

/// Install a 商号's paired `baize.app.v1` desktop app via the local App Store pipeline.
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

/// Trigger an on-demand merchant poll over the bus daemon (zero work in `aginx-term` when bus is live).
pub fn poll_merchant_events_rpc(home: &Path) -> Result<Value, String> {
    proxy_bus_or_local(
        home,
        "jianmu_poll_merchants",
        json!({}),
        Duration::from_secs(20),
        || Ok(json!({ "ok": true, "added": 0 })),
    )
}

/// Play a soft, pleasant two-tone jade notification chime (880Hz -> 1175Hz, ~180ms) via `/bin/snd-play`.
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

/// Explicitly export ("保存到相册") a jailed chat image/video into `/home/photos/`.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media_host::{
        delete_jailed_file, list_files, list_photos, preview_file, read_media_data_url,
    };
    use baize_common::jianmu::{THREAD_SELF_BAIZE, TRANSPORT_WEIXIN_ILINK};
    use std::path::PathBuf;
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
        let (chat_pdf, _) =
            jianmu::save_chat_file(&h, "weixin:u1", "plan.pdf", b"%PDF-1.7").unwrap();

        assert!(resolve_jailed_file(&h, &secret.to_string_lossy(), true, true, true).is_err());
        assert!(save_to_photos_rpc(&h, &secret.to_string_lossy()).is_err());
        assert!(save_to_files_rpc(&h, &secret.to_string_lossy()).is_err());
        assert!(delete_jailed_file(&h, &secret.to_string_lossy()).is_err());
        assert!(delete_jailed_file(&h, &chat_pdf.to_string_lossy()).is_err());
        assert!(secret.is_file());
        assert!(chat_pdf.is_file());

        assert_eq!(list_files(&h).len(), 1);
        assert_eq!(list_photos(&h).len(), 1);
        assert_eq!(
            chat_media_rpc(&h, "weixin:u1")["items"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        let prev = preview_file(&h, &file.to_string_lossy()).unwrap();
        assert_eq!(prev["kind"], "text");
        assert_eq!(prev["category"], "credential");
        let img = read_media_data_url(&h, &chat_img.to_string_lossy(), Some(480), false).unwrap();
        assert!(img["data_url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));

        let exp_p = save_to_photos_rpc(&h, &chat_img.to_string_lossy()).unwrap();
        let exp_v = save_to_photos_rpc(&h, &chat_vid.to_string_lossy()).unwrap();
        let exp_f = save_to_files_rpc(&h, &chat_pdf.to_string_lossy()).unwrap();
        assert_eq!(exp_v["name"].as_str().unwrap(), chat_vid_name);
        let photos_now = list_photos(&h);
        assert_eq!(photos_now.len(), 3);
        assert!(photos_now
            .iter()
            .any(|p| p["kind"] == "video" && p["name"] == chat_vid_name));
        assert_eq!(list_files(&h).len(), 2);
        assert!(Path::new(exp_p["path"].as_str().unwrap()).is_file());
        assert!(Path::new(exp_v["path"].as_str().unwrap()).is_file());
        assert!(Path::new(exp_f["path"].as_str().unwrap()).is_file());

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
                filename: Some(chat_vid_name),
                size: Some(24),
                ..Default::default()
            },
        )
        .unwrap();
        let sum = jianmu::thread_summary(&h, "weixin:u1");
        assert!(sum.last_msg_preview.starts_with("[视频] "), "{}", sum.last_msg_preview);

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
        jianmu::add_peer(
            &h,
            "张三的白泽",
            "agent://zhang.relay.aginx.net/system",
            "direct",
            "",
        )
        .unwrap();
        let ov = jianmu_overview(&h, "小白泽");
        let threads = ov["threads"].as_array().unwrap();
        assert_eq!(threads.len(), 3);
        assert_eq!(threads[0]["id"], THREAD_SELF_BAIZE);
        assert_eq!(ov["my_card"]["nickname"], "小白泽");
        assert!(ov["my_card"].get("svg").is_none());
        let card_unconf = jianmu_my_card(&h, "小白泽");
        assert_eq!(card_unconf["configured"], false);
        assert_eq!(card_unconf["svg"], "");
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
        let added = add_peer_from_qr(
            &h,
            "agent://lisi.relay.aginx.net/system?name=%E6%9D%8E%E5%9B%9B",
        )
        .unwrap();
        assert_eq!(added.name, "李四");
        assert_eq!(added.uri, "agent://lisi.relay.aginx.net/system");
        assert_eq!(added.mode, "agent_proxy");

        let toggled = set_peer_mode_rpc(&h, &added.id, "direct").unwrap();
        assert_eq!(toggled["peer"]["mode"], "direct");

        let chans = ov["channels"].as_array().unwrap();
        assert!(chans
            .iter()
            .any(|c| c["id"] == "weixin" && c["join_kind"] == "qr_login"));
        assert!(chans
            .iter()
            .any(|c| c["id"] == "wecom" && c["join_kind"] == "qr_login"));
        assert!(chans
            .iter()
            .any(|c| c["id"] == "feishu" && c["join_kind"] == "qr_login"));
        assert!(chans
            .iter()
            .any(|c| c["id"] == "dingtalk" && c["join_kind"] == "qr_login"));
        assert!(chans
            .iter()
            .any(|c| c["id"] == "agent" && c["join_kind"] == "static_qr"));
        assert_eq!(chans[0]["default_mode"], "proxy");
        assert_eq!(chans[0]["capabilities"]["can_send_image"], true);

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

        let missing_sys = h.join("nonexistent-sys-config.toml");
        assert_eq!(
            jm_svc::resolve_my_agent_base_uri_with_sys(&h, &missing_sys),
            ""
        );
        fs::create_dir_all(h.join("aginx")).unwrap();
        fs::write(
            h.join("aginx/config.toml"),
            "[relay]\nmode = \"direct\"\nagent_uri = \"agent://203.0.113.10:7788/system\"\n",
        )
        .unwrap();
        assert_eq!(
            jm_svc::resolve_my_agent_base_uri_with_sys(&h, &missing_sys),
            "agent://203.0.113.10:7788/system"
        );
        fs::write(
            h.join("aginx/config.toml"),
            "[relay]\nmode = \"relay\"\nid = \"phone1\"\ndomain = \"relay.example.com\"\n",
        )
        .unwrap();
        assert_eq!(
            jm_svc::resolve_my_agent_base_uri_with_sys(&h, &missing_sys),
            "agent://phone1.relay.example.com/system"
        );
        fs::write(h.join("aginx/config.toml"), "[relay]\nid = \"phone1\"\n").unwrap();
        assert_eq!(
            resolve_my_agent_base_uri(&h),
            "agent://phone1.relay.aginx.net/system"
        );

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
        assert!(chans2
            .iter()
            .any(|c| c["id"] == "telegram" && c["join_kind"] == "static_qr"));
        assert!(!chans2.iter().any(|c| c["id"] == "weixin-oa"));
        let tg_qr = jianmu_channel_code(&h, "小白泽", "telegram", false).unwrap();
        assert_eq!(tg_qr["status"], "qr");
        assert!(tg_qr["svg"].as_str().unwrap().starts_with("<svg "));
        let ag_qr = jianmu_channel_code(&h, "小白泽", "agent", false).unwrap();
        assert!(ag_qr["svg"].as_str().unwrap().starts_with("<svg "));

        assert!(jianmu_channel_code(&h, "小白泽", "../etc", false).is_err());
        assert!(jianmu_channel_code(&h, "小白泽", "nonexistent_channel", false).is_err());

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
        assert!(set_channel_contact_rpc(
            &h,
            "weixin",
            "a_guest@im.wechat",
            "外部好友",
            "assistant",
            ""
        )
        .is_err());
        set_channel_contact_rpc(&h, "weixin", "z_owner@im.wechat", "我的微信", "assistant", "")
            .unwrap();
        let ov_iso = jianmu_overview(&h, "小白泽");
        assert_eq!(ov_iso["owner_weixin_uid"], "z_owner@im.wechat");
        let wx_list = ov_iso["weixin_accounts"].as_array().unwrap();
        let guest_acc = wx_list
            .iter()
            .find(|a| a["uid"] == "a_guest@im.wechat")
            .unwrap();
        let owner_acc = wx_list
            .iter()
            .find(|a| a["uid"] == "z_owner@im.wechat")
            .unwrap();
        assert_eq!(guest_acc["is_owner"], false);
        assert_ne!(guest_acc["mode"], "assistant");
        assert_eq!(owner_acc["is_owner"], true);
        assert_eq!(owner_acc["mode"], "assistant");

        fs::create_dir_all(h.join("dy")).unwrap();
        fs::write(
            h.join("dy/creator.json"),
            r#"{"logged_in":false,"state":"idle"}"#,
        )
        .unwrap();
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
        assert_eq!(dy_chan_off["capabilities"]["can_send_image"], false);
        assert!(ov_dy_off["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == "douyin:c_abcd1234" && t["connected"] == false));
        let dy_code_off = jianmu_channel_code(&h, "小白泽", "douyin", true).unwrap();
        assert_eq!(dy_code_off["join_kind"], "creator_reuse");
        assert_eq!(dy_code_off["status"], "unconfigured");
        assert_eq!(dy_code_off["connected"], false);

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
