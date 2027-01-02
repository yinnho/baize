//! Domain-partitioned `window.__ditingHost.call(...)` RPC dispatcher for [`DitingHost`].
//!
//! Splits the former 900-line monolithic `match` into clean domain handlers:
//! - Desktop / shell / storage (`sys`, `list_apps`, `open_app`, `delete_app`, `ask`, `storage_*`)
//! - Jailed system-session Jianmu & media vault (`jianmu_*`, `camera_*`, `photos_*`, `files_*`)
//! - Media playback (`play_video`, `audio_*`) and Flow/research apps (`flow_snapshot`, `research_toggle`).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use baize_common::send_agent_prompt;
use serde_json::{json, Value};

use crate::apps_host::{
    app_exec_jailed, delete_app_jailed, discover_apps, flow_snapshot, toggle_research,
    try_prepare_tui_app,
};
use crate::diting_host::{DitingHost, HostAction};
use crate::diting_ipc::{
    notify_wake, read_state_map, write_state_map, AsyncHostReply, PendingHostCall,
};
use crate::phone_ui::PhoneShellRuntime;
use crate::ui_config::PhoneUiConfig;

/// `(did_change, optional_host_action, closed_surface, switched_surface)`
pub(crate) type RpcOutcome = (bool, Option<HostAction>, bool, bool);

const NOOP: RpcOutcome = (false, None, false, false);

/// Derive the isolated per-session `state.json` path directly from `call.session`
/// rather than relying on mutable `self.active_state_path` (prevents cross-app leakage
/// when a pending RPC drains right after switching apps).
fn session_state_path(home_dir: &Path, session: &str) -> Option<PathBuf> {
    if session == "home" {
        return Some(home_dir.join("ui/home/state.json"));
    }
    let app_id = session.strip_prefix("app-")?;
    if !baize_common::is_valid_app_id(app_id) {
        return None;
    }
    let ui_dir = home_dir.join("ui/apps").join(app_id);
    if ui_dir.is_dir() {
        return Some(ui_dir.join("state.json"));
    }
    let wf_ui_dir = home_dir.join("workflows").join(app_id).join("ui");
    if wf_ui_dir.is_dir() {
        return Some(wf_ui_dir.join("state.json"));
    }
    Some(ui_dir.join("state.json"))
}

impl DitingHost {
    fn reply_result(&mut self, call: &PendingHostCall, res: Result<Value, String>) {
        match res {
            Ok(v) => {
                let _ = self.send_host_reply(&call.session, &call.id, true, v);
            }
            Err(e) => {
                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
            }
        }
    }

    fn spawn_async_reply<F>(&self, call: &PendingHostCall, job: F)
    where
        F: FnOnce() -> Result<Value, String> + Send + 'static,
    {
        let replies = Arc::clone(&self.async_replies);
        let wake = self.wake.clone();
        let sess = call.session.clone();
        let req_id = call.id.clone();
        std::thread::spawn(move || {
            let rep = match job() {
                Ok(payload) => AsyncHostReply {
                    session: sess,
                    id: req_id,
                    ok: true,
                    payload,
                },
                Err(e) => AsyncHostReply {
                    session: sess,
                    id: req_id,
                    ok: false,
                    payload: json!(e),
                },
            };
            if let Ok(mut q) = replies.lock() {
                q.push(rep);
            }
            notify_wake(&wake);
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn dispatch_host_call(
        &mut self,
        call: PendingHostCall,
        home_dir: &Path,
        screen_w: usize,
        screen_h: usize,
        cfg: &PhoneUiConfig,
        phone_shell: Option<&mut PhoneShellRuntime>,
        time: &str,
        date: &str,
        boot_net_ok: bool,
    ) -> RpcOutcome {
        let m = call.method.as_str();
        if m.starts_with("jianmu_")
            || m.starts_with("camera_")
            || matches!(
                m,
                "photos_list"
                    | "files_list"
                    | "videos_list"
                    | "audios_list"
                    | "media_read"
                    | "file_preview"
                    | "file_delete"
            )
        {
            return self.rpc_system_apps(call, home_dir, cfg, phone_shell);
        }
        if matches!(
            m,
            "play_video"
                | "play_video_stream"
                | "video_web_resolve"
                | "video_web_resolve_stream"
                | "video_web_history"
                | "video_web_history_delete"
                | "audio_play"
                | "audio_pause"
                | "web_audio_set_gain"
                | "web_audio_set_muted"
                | "web_audio_play_tone"
                | "web_audio_metrics"
                | "audio_seek"
                | "audio_volume"
                | "audio_mute"
                | "audio_stop"
                | "audio_status"
        ) {
            return self.rpc_media_playback(call, home_dir);
        }
        if m.starts_with("mail_") {
            return self.rpc_mail(call, home_dir);
        }
        if m.starts_with("gzh_") {
            return self.rpc_gzh(call, home_dir);
        }
        if m.starts_with("dy_") {
            return self.rpc_dy(call, home_dir);
        }
        if m.starts_with("shop_") {
            return self.rpc_shop(call, home_dir);
        }
        if m.starts_with("settings_") {
            return self.rpc_settings(call, home_dir);
        }
        if m.starts_with("sms_") {
            return self.rpc_sms(call, home_dir);
        }
        if m.starts_with("phone_") {
            return self.rpc_phone(call, home_dir);
        }
        if m.starts_with("store_") {
            return self.rpc_store(call, home_dir);
        }
        if m.starts_with("taixu_") {
            return self.rpc_taixu(call, home_dir);
        }
        if m == "flow_snapshot" || m.starts_with("research_") {
            return self.rpc_flow(call, home_dir);
        }
        self.rpc_shell_and_apps(
            call,
            home_dir,
            screen_w,
            screen_h,
            cfg,
            phone_shell,
            time,
            date,
            boot_net_ok,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn rpc_shell_and_apps(
        &mut self,
        call: PendingHostCall,
        home_dir: &Path,
        screen_w: usize,
        screen_h: usize,
        cfg: &PhoneUiConfig,
        phone_shell: Option<&mut PhoneShellRuntime>,
        time: &str,
        date: &str,
        boot_net_ok: bool,
    ) -> RpcOutcome {
        match call.method.as_str() {
            "sys" => {
                let mut snap = match phone_shell {
                    Some(ps) => ps.web_sys_snapshot(time, date, boot_net_ok),
                    None => json!({
                        "time": time,
                        "date": date,
                        "net": boot_net_ok,
                        "persona_label": cfg.theme.title,
                        "wake_word": cfg.theme.title,
                        "voice_state": "standby",
                        "voice_mode": "wake",
                        "busy": false,
                    }),
                };
                if let Some(obj) = snap.as_object_mut() {
                    obj.insert("jianmu_unread".into(), json!(self.cached_unread));
                    obj.insert("sms_unread".into(), json!(self.cached_sms_unread));
                }
                self.last_pushed_sys = Some(snap.clone());
                let _ = self.send_host_reply(&call.session, &call.id, true, snap);
                NOOP
            }
            "list_apps" => {
                if call.session != "home"
                    && !crate::jianmu_host::is_system_session(&call.session)
                    && call.session != "app-taixu"
                {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：仅系统桌面与应用商店可列出已装应用"),
                    );
                    return NOOP;
                }
                let apps = discover_apps(home_dir);
                self.last_pushed_apps = Some(apps.clone());
                let _ =
                    self.send_host_reply(&call.session, &call.id, true, json!({ "apps": apps }));
                NOOP
            }
            "open_app" => {
                if call.session != "home"
                    && !crate::jianmu_host::is_system_session(&call.session)
                    && call.session != "app-taixu"
                {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：三方微应用无权拉起其他应用"),
                    );
                    return NOOP;
                }
                let id = call
                    .params
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                let title = call
                    .params
                    .get("title")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(id);
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                if id == "android" {
                    self.home_html_dismissed = true;
                    self.return_to_home_pending = false;
                    self.close();
                    return (
                        true,
                        Some(HostAction::OpenAndroid {
                            package: None,
                            title: None,
                        }),
                        true,
                        false,
                    );
                }
                if let Some(pkg) = crate::apps_host::parse_android_app_id(id) {
                    self.home_html_dismissed = true;
                    self.return_to_home_pending = false;
                    self.close();
                    return (
                        true,
                        Some(HostAction::OpenAndroid {
                            package: Some(pkg.to_string()),
                            title: Some(title.to_string()),
                        }),
                        true,
                        false,
                    );
                }
                if let Some(tui_res) = try_prepare_tui_app(id, title, home_dir) {
                    return match tui_res {
                        Ok(act) => {
                            self.home_html_dismissed = true;
                            self.return_to_home_pending = false;
                            self.close();
                            (true, Some(act), true, false)
                        }
                        Err(e) => {
                            self.show_toast(e);
                            (true, None, false, false)
                        }
                    };
                }
                match self.open_app(id, title, home_dir, screen_w, screen_h, cfg) {
                    Ok(()) => (true, None, false, true),
                    Err(e) => {
                        self.show_toast(e);
                        (true, None, false, false)
                    }
                }
            }
            "delete_app" => {
                if call.session != "home" && call.session != "app-store" {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：仅桌面与应用商店可卸载应用"),
                    );
                    return NOOP;
                }
                let id = call
                    .params
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                match delete_app_jailed(home_dir, id) {
                    Ok(apps) => {
                        self.last_pushed_apps = Some(apps.clone());
                        if let Some(ps) = phone_shell {
                            ps.reload_ui_config();
                        }
                        let _ = self.send_host_reply(
                            &call.session,
                            &call.id,
                            true,
                            json!({ "ok": true, "apps": apps }),
                        );
                        (true, None, false, false)
                    }
                    Err(err) => {
                        let _ = self.send_host_reply(&call.session, &call.id, false, json!(err));
                        NOOP
                    }
                }
            }
            "ask" => {
                let prompt = call
                    .params
                    .get("prompt")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if prompt.is_empty() {
                    let _ =
                        self.send_host_reply(&call.session, &call.id, false, json!("empty prompt"));
                    return NOOP;
                }
                if call.session == "home" {
                    if let Some(ps) = phone_shell {
                        ps.trigger_voice_prompt(&prompt);
                    }
                    let _ =
                        self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                    (true, None, false, false)
                } else {
                    let sock = phone_shell
                        .map(|ps| ps.socket_path.clone())
                        .unwrap_or_else(|| PathBuf::from(baize_common::DEFAULT_AGENT_SOCKET));
                    let conv_key = format!("phone-app:{}", call.session);
                    // Non-home apps run through the zero-tool `guest_proxy` sandbox so a
                    // compromised third-party micro-app cannot execute host bash/files via `system`.
                    let agent_id = if crate::jianmu_host::is_system_session(&call.session) {
                        "system"
                    } else {
                        baize_common::jianmu::GUEST_PROXY_AGENT
                    };
                    self.spawn_async_reply(&call, move || {
                        send_agent_prompt(
                            &sock,
                            agent_id,
                            &conv_key,
                            &prompt,
                            Duration::from_secs(180),
                            |_| {},
                        )
                        .map(|reply| json!({ "reply": reply.reply }))
                    });
                    NOOP
                }
            }
            "dismiss_reply" => {
                if call.session != "home" {
                    let _ = self.send_host_reply(&call.session, &call.id, false, json!("权限拒绝"));
                    return NOOP;
                }
                if let Some(ps) = phone_shell {
                    ps.dismiss_reply();
                }
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                (true, None, false, false)
            }
            "voice_hold" => {
                if call.session != "home" && !crate::jianmu_host::is_system_session(&call.session) {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：三方微应用无权劫持语音按键"),
                    );
                    return NOOP;
                }
                let active = call
                    .params
                    .get("active")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                (true, Some(HostAction::VoiceHold(active)), false, false)
            }
            "toggle_dictation" => {
                if call.session != "home" && !crate::jianmu_host::is_system_session(&call.session) {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：三方微应用无权切换语音听写"),
                    );
                    return NOOP;
                }
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                (true, Some(HostAction::ToggleDictation), false, false)
            }
            "dismiss_ime" => {
                self.clear_ime();
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                (true, None, false, false)
            }
            "scan_install" => {
                if call.session != "home" && !crate::jianmu_host::is_system_session(&call.session) {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：仅系统桌面、相机与建木可启动扫码"),
                    );
                    return NOOP;
                }
                let return_app = if call.session == "app-jianmu" {
                    Some(("jianmu".to_string(), "建木".to_string()))
                } else if call.session == "app-camera" {
                    Some(("camera".to_string(), "相机".to_string()))
                } else {
                    None
                };
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                (
                    true,
                    Some(HostAction::ScanInstall { return_app }),
                    false,
                    false,
                )
            }
            "app_exec" => {
                let args: Vec<String> = call
                    .params
                    .get("args")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                let stdin_str = call
                    .params
                    .get("stdin")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                let timeout_secs = call.params.get("timeout_secs").and_then(|v| v.as_u64());
                let home = home_dir.to_path_buf();
                let sess = call.session.clone();
                self.spawn_async_reply(&call, move || {
                    app_exec_jailed(&home, &sess, &args, stdin_str.as_deref(), timeout_secs)
                });
                NOOP
            }
            "storage_get" => {
                let key = call
                    .params
                    .get("key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let state_path = session_state_path(home_dir, &call.session);
                let val = state_path
                    .as_deref()
                    .and_then(|p| read_state_map(p).remove(key))
                    .unwrap_or(Value::Null);
                let _ =
                    self.send_host_reply(&call.session, &call.id, true, json!({ "value": val }));
                NOOP
            }
            "storage_set" => {
                let key = call
                    .params
                    .get("key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let value = call.params.get("value").cloned().unwrap_or(Value::Null);
                if let Some(p) = session_state_path(home_dir, &call.session) {
                    let mut map = read_state_map(&p);
                    if value.is_null() {
                        map.remove(&key);
                    } else {
                        map.insert(key, value);
                    }
                    let _ = write_state_map(&p, &map);
                    let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                } else {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("非法会话存储路径"),
                    );
                }
                NOOP
            }
            other => {
                let _ = self.send_host_reply(
                    &call.session,
                    &call.id,
                    false,
                    json!(format!("unknown host_call method: {other}")),
                );
                NOOP
            }
        }
    }

    fn rpc_system_apps(
        &mut self,
        call: PendingHostCall,
        home_dir: &Path,
        cfg: &PhoneUiConfig,
        phone_shell: Option<&mut PhoneShellRuntime>,
    ) -> RpcOutcome {
        if !crate::jianmu_host::is_system_session(&call.session) {
            let _ = self.send_host_reply(
                &call.session,
                &call.id,
                false,
                json!("权限拒绝：仅系统内置应用可访问建木、相册与文件"),
            );
            return NOOP;
        }
        let def_nick = || {
            phone_shell
                .as_deref()
                .and_then(|ps| ps.voice_status.as_ref().map(|v| v.wake_word.as_str()))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&cfg.theme.title)
        };
        let pstr = |k: &str, def: &'static str| -> &str {
            call.params.get(k).and_then(|v| v.as_str()).unwrap_or(def)
        };
        match call.method.as_str() {
            "jianmu_bus_status" => {
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_bus_status",
                    json!({}),
                    Duration::from_secs(2),
                    || {
                        let (unread, _) = crate::jianmu_host::unread_and_latest_external(home_dir);
                        Ok(json!({ "seq": 0, "unread_total": unread }))
                    },
                );
                self.reply_result(&call, res);
            }
            "jianmu_events" => {
                let since = call
                    .params
                    .get("since_seq")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_events",
                    json!({ "since_seq": since }),
                    Duration::from_secs(2),
                    || Ok(json!({ "ok": true, "seq": 0, "events": [] })),
                );
                self.reply_result(&call, res);
            }
            "jianmu_overview" => {
                let nick = def_nick();
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_overview",
                    json!({ "default_nickname": nick }),
                    Duration::from_secs(5),
                    || Ok(crate::jianmu_host::jianmu_overview(home_dir, nick)),
                );
                self.reply_result(&call, res);
            }
            "jianmu_my_card" => {
                let nick = def_nick();
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_my_card",
                    json!({ "default_nickname": nick }),
                    Duration::from_secs(5),
                    || Ok(crate::jianmu_host::jianmu_my_card(home_dir, nick)),
                );
                self.reply_result(&call, res);
            }
            "jianmu_qr_state" => {
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_qr_state",
                    json!({}),
                    Duration::from_secs(3),
                    || Ok(crate::jianmu_host::jianmu_qr_state()),
                );
                self.reply_result(&call, res);
            }
            "jianmu_channel_code" => {
                let cid = pstr("channel_id", "weixin");
                let start = call
                    .params
                    .get("start_login")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let nick = def_nick();
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_channel_code",
                    json!({
                        "default_nickname": nick,
                        "channel_id": cid,
                        "start_login": start,
                    }),
                    Duration::from_secs(5),
                    || crate::jianmu_host::jianmu_channel_code(home_dir, nick, cid, start),
                );
                self.reply_result(&call, res);
            }
            "jianmu_set_peer_mode" => {
                let id = pstr("id", "");
                let mode = pstr("mode", "agent_proxy");
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_set_peer_mode",
                    json!({ "id": id, "mode": mode }),
                    Duration::from_secs(5),
                    || crate::jianmu_host::set_peer_mode_rpc(home_dir, id, mode),
                );
                self.reply_result(&call, res);
            }
            "jianmu_messages" => {
                let tid = pstr("thread_id", baize_common::jianmu::THREAD_SELF_BAIZE);
                let lim = call
                    .params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(80) as usize;
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_messages",
                    json!({ "thread_id": tid, "limit": lim }),
                    Duration::from_secs(5),
                    || Ok(crate::jianmu_host::jianmu_messages_json(home_dir, tid, lim)),
                );
                self.reply_result(&call, res);
            }
            "jianmu_send" => {
                let tid = pstr("thread_id", "").to_string();
                let text = pstr("text", "").to_string();
                let media_path = call
                    .params
                    .get("media_path")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .filter(|s| !s.trim().is_empty());
                let kind_hint = call
                    .params
                    .get("kind")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .filter(|s| !s.trim().is_empty());
                let sock = phone_shell
                    .map(|ps| ps.socket_path.clone())
                    .unwrap_or_else(|| PathBuf::from(baize_common::DEFAULT_AGENT_SOCKET));
                let home_owned = home_dir.to_path_buf();
                self.spawn_async_reply(&call, move || {
                    crate::jianmu_host::jianmu_send_blocking(
                        &home_owned,
                        &sock,
                        &tid,
                        &text,
                        media_path.as_deref(),
                        kind_hint.as_deref(),
                    )
                });
            }
            "jianmu_weixin_login" => {
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_weixin_login",
                    json!({}),
                    Duration::from_secs(5),
                    || crate::jianmu_host::start_channel_qr_login("weixin"),
                );
                self.reply_result(&call, res);
            }
            "jianmu_set_auto_reply" => {
                let enabled = call
                    .params
                    .get("enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_set_auto_reply",
                    json!({ "enabled": enabled }),
                    Duration::from_secs(5),
                    || crate::jianmu_host::set_auto_reply(home_dir, enabled),
                );
                self.reply_result(&call, res);
            }
            "jianmu_set_contact" => {
                let cid = pstr("channel_id", "weixin");
                let uid = pstr("uid", "");
                let alias = pstr("alias", "");
                let mode = pstr("mode", "direct");
                let note = pstr("note", "");
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_set_contact",
                    json!({
                        "channel_id": cid,
                        "uid": uid,
                        "alias": alias,
                        "mode": mode,
                        "note": note,
                    }),
                    Duration::from_secs(5),
                    || crate::jianmu_host::set_channel_contact_rpc(home_dir, cid, uid, alias, mode, note),
                );
                self.reply_result(&call, res);
            }
            "jianmu_set_owner_weixin" => {
                let uid = pstr("uid", "");
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_set_owner_weixin",
                    json!({ "uid": uid }),
                    Duration::from_secs(5),
                    || crate::jianmu_host::set_owner_weixin_rpc(home_dir, uid),
                );
                self.reply_result(&call, res);
            }
            "jianmu_remove_contact" => {
                let cid = pstr("channel_id", "weixin");
                let uid = pstr("uid", "");
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_remove_contact",
                    json!({ "channel_id": cid, "uid": uid }),
                    Duration::from_secs(5),
                    || crate::jianmu_host::remove_channel_contact_rpc(home_dir, cid, uid),
                );
                self.reply_result(&call, res);
            }
            "jianmu_mark_read" => {
                let tid = pstr("thread_id", "");
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_mark_read",
                    json!({ "thread_id": tid }),
                    Duration::from_secs(5),
                    || crate::jianmu_host::mark_read_rpc(home_dir, tid),
                );
                if res.is_ok() {
                    self.last_unread_stamp = (None, None);
                }
                self.reply_result(&call, res);
            }
            "jianmu_set_profile" => {
                let nick = call.params.get("nickname").and_then(|v| v.as_str());
                let snd = call.params.get("notify_sound").and_then(|v| v.as_bool());
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_set_profile",
                    json!({ "nickname": nick, "notify_sound": snd }),
                    Duration::from_secs(5),
                    || crate::jianmu_host::set_profile_rpc(home_dir, nick, snd),
                );
                self.reply_result(&call, res);
            }
            "jianmu_draft_reply" => {
                let tid = pstr("thread_id", "").to_string();
                let sock = phone_shell
                    .map(|ps| ps.socket_path.clone())
                    .unwrap_or_else(|| PathBuf::from(baize_common::DEFAULT_AGENT_SOCKET));
                let home_owned = home_dir.to_path_buf();
                self.spawn_async_reply(&call, move || {
                    crate::jianmu_host::draft_reply_blocking(&home_owned, &sock, &tid)
                });
            }
            "jianmu_add_peer" => {
                let name = pstr("name", "");
                let uri = pstr("uri", "");
                let mode = pstr("mode", "direct");
                let note = pstr("note", "");
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_add_peer",
                    json!({ "name": name, "uri": uri, "mode": mode, "note": note }),
                    Duration::from_secs(5),
                    || {
                        baize_common::jianmu::add_peer(home_dir, name, uri, mode, note)
                            .map(|peer| json!({ "ok": true, "peer": peer }))
                    },
                );
                self.reply_result(&call, res);
            }
            "jianmu_probe_agent" => {
                let uri = pstr("uri", "").to_string();
                let home_owned = home_dir.to_path_buf();
                self.spawn_async_reply(&call, move || {
                    crate::jianmu_host::probe_agent_rpc(&home_owned, &uri)
                });
            }
            "jianmu_add_merchant" => {
                let uri = pstr("uri", "").to_string();
                let cname = pstr("client_name", "baize-phone").to_string();
                let home_owned = home_dir.to_path_buf();
                self.spawn_async_reply(&call, move || {
                    crate::jianmu_host::add_merchant_rpc(&home_owned, &uri, &cname)
                });
            }
            "jianmu_card_action" => {
                let tid = pstr("thread_id", "").to_string();
                let cid = pstr("card_id", "").to_string();
                let aid = pstr("action_id", "").to_string();
                let lbl = pstr("label", "").to_string();
                let home_owned = home_dir.to_path_buf();
                self.spawn_async_reply(&call, move || {
                    crate::jianmu_host::jianmu_card_action_blocking(&home_owned, &tid, &cid, &aid, &lbl)
                });
            }
            "jianmu_install_merchant_app" => {
                let pid = pstr("peer_id", "").to_string();
                let home_owned = home_dir.to_path_buf();
                self.spawn_async_reply(&call, move || {
                    crate::jianmu_host::install_merchant_app_rpc(&home_owned, &pid)
                });
            }
            "jianmu_poll_merchants" => {
                let home_owned = home_dir.to_path_buf();
                self.spawn_async_reply(&call, move || {
                    crate::jianmu_host::poll_merchant_events_rpc(&home_owned)
                });
            }
            "jianmu_wechat_sync_contacts" => {
                let home_owned = home_dir.to_path_buf();
                let max_pages = call
                    .params
                    .get("max_pages")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(30);
                self.spawn_async_reply(&call, move || {
                    crate::jianmu_host::proxy_bus_or_local(
                        &home_owned,
                        "jianmu_wechat_sync_contacts",
                        json!({ "max_pages": max_pages }),
                        Duration::from_secs(180),
                        || Err("建木总线服务未启动，无法同步微信好友".into()),
                    )
                });
            }
            "jianmu_delete_peer" => {
                let id = pstr("id", "");
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_delete_peer",
                    json!({ "id": id }),
                    Duration::from_secs(5),
                    || baize_common::jianmu::delete_peer(home_dir, id).map(|()| json!({ "ok": true })),
                );
                self.reply_result(&call, res);
            }
            "jianmu_save_to_photos" => {
                let res = crate::jianmu_host::save_to_photos_rpc(home_dir, pstr("path", ""));
                self.reply_result(&call, res);
            }
            "jianmu_save_to_files" => {
                let res = crate::jianmu_host::save_to_files_rpc(home_dir, pstr("path", ""));
                self.reply_result(&call, res);
            }
            "jianmu_chat_media" => {
                let tid = pstr("thread_id", "");
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_chat_media",
                    json!({ "thread_id": tid }),
                    Duration::from_secs(5),
                    || Ok(crate::jianmu_host::chat_media_rpc(home_dir, tid)),
                );
                self.reply_result(&call, res);
            }
            "jianmu_clear_chat" => {
                let tid = pstr("thread_id", "");
                let res = crate::jianmu_host::proxy_bus_or_local(
                    home_dir,
                    "jianmu_clear_chat",
                    json!({ "thread_id": tid }),
                    Duration::from_secs(5),
                    || crate::jianmu_host::clear_chat_rpc(home_dir, tid),
                );
                if res.is_ok() {
                    self.last_unread_stamp = (None, None);
                }
                self.reply_result(&call, res);
            }
            "camera_start" => {
                let res = crate::camera_host::camera_start(pstr("lens", "rear"));
                self.reply_result(&call, res);
            }
            "camera_frame" => {
                let since = call
                    .params
                    .get("since_ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let v = crate::camera_host::camera_frame(since);
                let _ = self.send_host_reply(&call.session, &call.id, true, v);
            }
            "camera_focus" => {
                let nx = call.params.get("x").and_then(|v| v.as_f64());
                let ny = call.params.get("y").and_then(|v| v.as_f64());
                let res = crate::camera_host::camera_focus(nx, ny);
                self.reply_result(&call, res);
            }
            "camera_capture" => {
                let res = crate::camera_host::camera_capture(home_dir);
                self.reply_result(&call, res);
            }
            "camera_stop" => {
                crate::camera_host::camera_stop();
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
            }
            "photos_list" => {
                let photos = crate::media_host::list_photos(home_dir);
                let _ = self.send_host_reply(
                    &call.session,
                    &call.id,
                    true,
                    json!({ "photos": photos }),
                );
            }
            "files_list" => {
                let files = crate::media_host::list_files(home_dir);
                let _ = self.send_host_reply(
                    &call.session,
                    &call.id,
                    true,
                    json!({ "files": files }),
                );
            }
            "videos_list" => {
                let videos = crate::media_host::list_videos(home_dir);
                let _ = self.send_host_reply(
                    &call.session,
                    &call.id,
                    true,
                    json!({ "videos": videos }),
                );
            }
            "audios_list" => {
                let audios = crate::media_host::list_audios(home_dir);
                let _ = self.send_host_reply(
                    &call.session,
                    &call.id,
                    true,
                    json!({ "audios": audios }),
                );
            }
            "media_read" => {
                let max_dim = call
                    .params
                    .get("max_dim")
                    .and_then(|v| v.as_u64())
                    .filter(|&d| d > 0)
                    .map(|d| d as u32);
                let crop = call
                    .params
                    .get("crop")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let res = crate::media_host::read_media_data_url(
                    home_dir,
                    pstr("path", ""),
                    max_dim,
                    crop,
                );
                self.reply_result(&call, res);
            }
            "file_preview" => {
                let res = crate::media_host::preview_file(home_dir, pstr("path", ""));
                self.reply_result(&call, res);
            }
            "file_delete" => {
                let res = crate::media_host::delete_jailed_file(home_dir, pstr("path", ""));
                self.reply_result(&call, res);
            }
            _ => {}
        }
        NOOP
    }

    fn rpc_media_playback(&mut self, call: PendingHostCall, home_dir: &Path) -> RpcOutcome {
        match call.method.as_str() {
            "play_video" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：仅系统相册、文件与建木可打开视频播放器"),
                    );
                    return NOOP;
                }
                let raw_path = call
                    .params
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                match crate::media_host::resolve_jailed_file(home_dir, raw_path, true, true, true) {
                    Ok(target) => {
                        let name = target
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "视频".into());
                        if !crate::media_player::is_video_filename(&name) {
                            let _ = self.send_host_reply(
                                &call.session,
                                &call.id,
                                false,
                                json!("仅支持播放 MP4 / M4V / MOV 视频"),
                            );
                            return NOOP;
                        }
                        let title = call
                            .params
                            .get("title")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                            .unwrap_or(name);
                        let return_app = match call.session.as_str() {
                            "app-video" => Some(("video".to_string(), "视频".to_string())),
                            "app-photos" => Some(("photos".to_string(), "相册".to_string())),
                            "app-files" => Some(("files".to_string(), "文件".to_string())),
                            "app-jianmu" => Some(("jianmu".to_string(), "建木".to_string())),
                            _ => None,
                        };
                        let _ = self.send_host_reply(
                            &call.session,
                            &call.id,
                            true,
                            json!({ "ok": true }),
                        );
                        self.home_html_dismissed = true;
                        self.return_to_home_pending = false;
                        self.close();
                        (
                            true,
                            Some(HostAction::OpenVideo {
                                path: target,
                                title,
                                return_app,
                            }),
                            true,
                            false,
                        )
                    }
                    Err(e) => {
                        let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                        NOOP
                    }
                }
            }
            "video_web_resolve" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(&call.session, &call.id, false, json!("权限拒绝"));
                    return NOOP;
                }
                let url = call
                    .params
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let home = home_dir.to_path_buf();
                self.spawn_async_reply(&call, move || {
                    crate::web_video::resolve_web_page(&home, &url)
                        .map(|page| json!({ "ok": true, "page": page }))
                });
                NOOP
            }
            "video_web_resolve_stream" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(&call.session, &call.id, false, json!("权限拒绝"));
                    return NOOP;
                }
                let play_url = call
                    .params
                    .get("play_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let page_url = call
                    .params
                    .get("page_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                self.spawn_async_reply(&call, move || {
                    crate::web_video::resolve_episode_stream(&play_url, &page_url)
                        .map(|stream| json!({ "ok": true, "stream": stream }))
                });
                NOOP
            }
            "video_web_history" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(&call.session, &call.id, false, json!("权限拒绝"));
                    return NOOP;
                }
                let items = crate::web_video::list_web_history(home_dir);
                let _ = self.send_host_reply(
                    &call.session,
                    &call.id,
                    true,
                    json!({ "ok": true, "history": items }),
                );
                NOOP
            }
            "video_web_history_delete" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(&call.session, &call.id, false, json!("权限拒绝"));
                    return NOOP;
                }
                let page_url = call
                    .params
                    .get("page_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let items = crate::web_video::delete_web_history(home_dir, page_url);
                let _ = self.send_host_reply(
                    &call.session,
                    &call.id,
                    true,
                    json!({ "ok": true, "history": items }),
                );
                NOOP
            }
            "play_video_stream" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(&call.session, &call.id, false, json!("权限拒绝"));
                    return NOOP;
                }
                let stream_url = call
                    .params
                    .get("stream_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !stream_url.starts_with("http://") && !stream_url.starts_with("https://") {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("无效的视频流地址"),
                    );
                    return NOOP;
                }
                let kind = call
                    .params
                    .get("stream_kind")
                    .and_then(|v| v.as_str())
                    .unwrap_or("http_range")
                    .to_string();
                let headers: Vec<(String, String)> = call
                    .params
                    .get("headers")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|pair| {
                                let p = pair.as_array()?;
                                Some((p.first()?.as_str()?.to_string(), p.get(1)?.as_str()?.to_string()))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let title = call
                    .params
                    .get("title")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("在线视频")
                    .to_string();
                let page_url = call
                    .params
                    .get("page_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let ep_url = call
                    .params
                    .get("ep_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let ep_title = call
                    .params
                    .get("ep_title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let resume_ms = call
                    .params
                    .get("resume_ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let return_app = match call.session.as_str() {
                    "app-video" => Some(("video".to_string(), "视频".to_string())),
                    "app-jianmu" => Some(("jianmu".to_string(), "建木".to_string())),
                    _ => None,
                };
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                self.home_html_dismissed = true;
                self.return_to_home_pending = false;
                self.close();
                (
                    true,
                    Some(HostAction::OpenVideoStream {
                        url: stream_url,
                        kind,
                        headers,
                        title,
                        return_app,
                        page_url,
                        ep_url,
                        ep_title,
                        resume_ms,
                    }),
                    true,
                    false,
                )
            }
            "audio_play" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：仅系统应用可播放音频"),
                    );
                    return NOOP;
                }
                let raw_path = call
                    .params
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                match crate::media_host::resolve_jailed_file(home_dir, raw_path, true, true, true) {
                    Ok(target) => {
                        let name = target
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "音频".into());
                        if !crate::media_player::is_audio_filename(&name)
                            && !crate::media_player::is_video_filename(&name)
                        {
                            let _ = self.send_host_reply(
                                &call.session,
                                &call.id,
                                false,
                                json!("不支持的音频格式"),
                            );
                            return NOOP;
                        }
                        let title = call
                            .params
                            .get("title")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&name);
                        let st = crate::media_player::bg_audio_play(&target, title);
                        let _ = self.send_host_reply(&call.session, &call.id, true, st);
                        (true, None, false, false)
                    }
                    Err(e) => {
                        let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                        NOOP
                    }
                }
            }
            "audio_pause" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(&call.session, &call.id, false, json!("权限拒绝"));
                    return NOOP;
                }
                let paused = call
                    .params
                    .get("paused")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let st = crate::media_player::bg_audio_pause(paused);
                let _ = self.send_host_reply(&call.session, &call.id, true, st);
                NOOP
            }
            "web_audio_set_gain" => {
                let gain = call
                    .params
                    .get("gain")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0) as f32;
                self.web_audio.set_gain(&call.session, gain);
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "gain": gain.clamp(0.0, 1.0) }));
                NOOP
            }
            "web_audio_set_muted" => {
                let muted = call
                    .params
                    .get("muted")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                self.web_audio.set_muted(&call.session, muted);
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "muted": muted }));
                NOOP
            }
            "web_audio_play_tone" => {
                let freq_start = call
                    .params
                    .get("freq_start")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(440.0) as f32;
                let freq_end = call
                    .params
                    .get("freq_end")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(freq_start as f64) as f32;
                let dur_ms = call
                    .params
                    .get("dur_ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(80) as u32;
                let wave = crate::web_audio::ToneWave::from_str(
                    call.params
                        .get("wave")
                        .and_then(|v| v.as_str())
                        .unwrap_or("sine"),
                );
                let gain = call
                    .params
                    .get("gain")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.35) as f32;
                self.web_audio
                    .play_tone(&call.session, freq_start, freq_end, dur_ms, wave, gain);
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                NOOP
            }
            "web_audio_metrics" => {
                let m = self.web_audio.metrics();
                let _ = self.send_host_reply(
                    &call.session,
                    &call.id,
                    true,
                    json!({
                        "blocks_mixed": m.blocks_mixed,
                        "total_underruns": m.total_underruns,
                        "recover_count": m.recover_count,
                        "active_sessions": m.active_sessions,
                        "max_buffered_ms": m.max_buffered_ms,
                    }),
                );
                NOOP
            }
            "audio_seek" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(&call.session, &call.id, false, json!("权限拒绝"));
                    return NOOP;
                }
                let pos_ms = call
                    .params
                    .get("pos_ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                let st = crate::media_player::bg_audio_seek(pos_ms);
                let _ = self.send_host_reply(&call.session, &call.id, true, st);
                NOOP
            }
            "audio_volume" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(&call.session, &call.id, false, json!("权限拒绝"));
                    return NOOP;
                }
                let vol = call
                    .params
                    .get("volume")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(52)
                    .min(72) as u8;
                let st = crate::media_player::bg_audio_set_volume_status(vol);
                let _ = self.send_host_reply(&call.session, &call.id, true, st);
                NOOP
            }
            "audio_mute" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(&call.session, &call.id, false, json!("权限拒绝"));
                    return NOOP;
                }
                let muted = call
                    .params
                    .get("muted")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let st = crate::media_player::bg_audio_set_muted(muted);
                let _ = self.send_host_reply(&call.session, &call.id, true, st);
                NOOP
            }
            "audio_stop" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(&call.session, &call.id, false, json!("权限拒绝"));
                    return NOOP;
                }
                crate::media_player::bg_audio_stop();
                let _ = self.send_host_reply(
                    &call.session,
                    &call.id,
                    true,
                    json!({ "playing": false }),
                );
                NOOP
            }
            "audio_status" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(&call.session, &call.id, false, json!("权限拒绝"));
                    return NOOP;
                }
                let st = crate::media_player::bg_audio_status();
                let _ = self.send_host_reply(&call.session, &call.id, true, st);
                NOOP
            }
            _ => NOOP,
        }
    }

    fn rpc_flow(&mut self, call: PendingHostCall, home_dir: &Path) -> RpcOutcome {
        let home = home_dir.to_path_buf();
        match call.method.as_str() {
            "flow_snapshot" => {
                let flow = call
                    .params
                    .get("flow")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let allowed = call.session == "home"
                    || call.session == format!("app-{flow}")
                    || crate::research_host::resolve_project(home_dir, &flow)
                        .map(|s| crate::research_host::is_session_allowed(&call.session, &s, false))
                        .unwrap_or(false);
                if !allowed {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：跨小程序禁止读取其他 Flow 数据"),
                    );
                    return NOOP;
                }
                self.spawn_async_reply(&call, move || flow_snapshot(&home, &flow));
                NOOP
            }
            "research_snapshot" => {
                let name = call
                    .params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let query = call
                    .params
                    .get("query")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let Some(spec) = crate::research_host::resolve_project(home_dir, &name) else {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!(format!("未知研究项目: {name}")),
                    );
                    return NOOP;
                };
                if !crate::research_host::is_session_allowed(&call.session, &spec, false) {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：跨小程序禁止读取其他研究项目数据"),
                    );
                    return NOOP;
                }
                self.spawn_async_reply(&call, move || {
                    crate::research_host::research_snapshot(&home, &name, &query)
                });
                NOOP
            }
            "research_archive" => {
                let name = call
                    .params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let id = call
                    .params
                    .get("id")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                let Some(spec) = crate::research_host::resolve_project(home_dir, &name) else {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!(format!("未知研究项目: {name}")),
                    );
                    return NOOP;
                };
                if !crate::research_host::is_session_allowed(&call.session, &spec, true) {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：仅对应研究小程序可查阅全文档案"),
                    );
                    return NOOP;
                }
                self.spawn_async_reply(&call, move || {
                    crate::research_host::research_archive_detail(&home, &name, id)
                });
                NOOP
            }
            "research_toggle" => {
                let name = call
                    .params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                let enabled = call
                    .params
                    .get("enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let Some(spec) = crate::research_host::resolve_project(home_dir, name) else {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!(format!("未知研究项目: {name}")),
                    );
                    return NOOP;
                };
                if !crate::research_host::is_session_allowed(&call.session, &spec, true) {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：仅对应研究小程序可启停该任务"),
                    );
                    return NOOP;
                }
                let res = toggle_research(home_dir, name, enabled);
                self.reply_result(&call, res);
                (true, None, false, false)
            }
            "research_add_question" => {
                let name = call
                    .params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let question = call
                    .params
                    .get("question")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let Some(spec) = crate::research_host::resolve_project(home_dir, &name) else {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!(format!("未知研究项目: {name}")),
                    );
                    return NOOP;
                };
                if !crate::research_host::is_session_allowed(&call.session, &spec, true) {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：仅对应研究小程序可添加课题"),
                    );
                    return NOOP;
                }
                self.spawn_async_reply(&call, move || {
                    crate::research_host::research_add_question(&home, &name, &question)
                });
                NOOP
            }
            "research_run_once" => {
                let name = call
                    .params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let Some(spec) = crate::research_host::resolve_project(home_dir, &name) else {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!(format!("未知研究项目: {name}")),
                    );
                    return NOOP;
                };
                if !crate::research_host::is_session_allowed(&call.session, &spec, true) {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：仅对应研究小程序可手动启动单轮研究"),
                    );
                    return NOOP;
                }
                self.spawn_async_reply(&call, move || {
                    crate::research_host::research_run_once(&home, &name)
                });
                NOOP
            }
            _ => NOOP,
        }
    }

    fn rpc_mail(&mut self, call: PendingHostCall, home_dir: &Path) -> RpcOutcome {
        if call.session != "app-mail" {
            let _ = self.send_host_reply(
                &call.session,
                &call.id,
                false,
                json!("权限拒绝：仅系统邮箱应用可访问邮箱授权与邮件"),
            );
            return NOOP;
        }
        let pstr = |k: &str, def: &str| {
            call.params
                .get(k)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or(def)
                .to_string()
        };
        let home = home_dir.to_path_buf();
        match call.method.as_str() {
            "mail_overview" => {
                let res = crate::mail_host::mail_overview(&home);
                let _ = self.send_host_reply(&call.session, &call.id, true, res);
            }
            "mail_auth" => {
                let params = call.params.clone();
                self.spawn_async_reply(&call, move || crate::mail_host::mail_auth(&home, &params));
            }
            "mail_verify" => {
                let acc = pstr("account", "");
                self.spawn_async_reply(&call, move || crate::mail_host::mail_verify(&home, &acc));
            }
            "mail_set_policy" => {
                let acc = pstr("account", "");
                let pol = pstr("policy", "confirm");
                let res = crate::mail_host::mail_set_policy(&home, &acc, &pol);
                self.reply_result(&call, res);
            }
            "mail_set_proxy" => {
                let acc = pstr("account", "");
                let proxy = pstr("proxy", "");
                let res = crate::mail_host::mail_set_proxy(&home, &acc, &proxy);
                self.reply_result(&call, res);
            }
            "mail_remove" => {
                let acc = pstr("account", "");
                let res = crate::mail_host::mail_remove(&home, &acc);
                self.reply_result(&call, res);
            }
            "mail_inbox" => {
                let acc = pstr("account", "");
                let folder = pstr("folder", "INBOX");
                let limit = call
                    .params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(25)
                    .clamp(1, 50) as usize;
                self.spawn_async_reply(&call, move || {
                    crate::mail_host::mail_inbox(&home, &acc, &folder, limit)
                });
            }
            "mail_search" => {
                let acc = pstr("account", "");
                let folder = pstr("folder", "INBOX");
                let query = pstr("query", "");
                let limit = call
                    .params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(25)
                    .clamp(1, 50) as usize;
                self.spawn_async_reply(&call, move || {
                    crate::mail_host::mail_search(&home, &acc, &folder, &query, limit)
                });
            }
            "mail_read" => {
                let acc = pstr("account", "");
                let folder = pstr("folder", "INBOX");
                let uid = call.params.get("uid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let save_att = call
                    .params
                    .get("save_attachments")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                self.spawn_async_reply(&call, move || {
                    crate::mail_host::mail_read(&home, &acc, &folder, uid, save_att)
                });
            }
            "mail_send" => {
                let acc = pstr("account", "");
                let to = pstr("to", "");
                let cc = pstr("cc", "");
                let subject = pstr("subject", "");
                let body = call
                    .params
                    .get("body")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                self.spawn_async_reply(&call, move || {
                    crate::mail_host::mail_send_owner(&home, &acc, &to, &cc, &subject, &body)
                });
            }
            "mail_approve_draft" => {
                let draft_id = pstr("draft_id", "");
                self.spawn_async_reply(&call, move || {
                    crate::mail_host::mail_approve_draft(&home, &draft_id)
                });
            }
            "mail_reject_draft" => {
                let draft_id = pstr("draft_id", "");
                let res = crate::mail_host::mail_reject_draft(&home, &draft_id);
                self.reply_result(&call, res);
            }
            _ => {}
        }
        NOOP
    }

    fn rpc_gzh(&mut self, call: PendingHostCall, home_dir: &Path) -> RpcOutcome {
        if call.session != "app-gzh" {
            let _ = self.send_host_reply(
                &call.session,
                &call.id,
                false,
                json!("权限拒绝：仅系统公众号助手可访问公众号凭据与草稿箱"),
            );
            return NOOP;
        }
        let pstr = |k: &str, def: &str| {
            call.params
                .get(k)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or(def)
                .to_string()
        };
        let home = home_dir.to_path_buf();
        match call.method.as_str() {
            "gzh_overview" => {
                let res = crate::gzh_host::gzh_overview(&home);
                let _ = self.send_host_reply(&call.session, &call.id, true, res);
            }
            "gzh_egress_ip" => {
                self.spawn_async_reply(&call, move || Ok(crate::gzh_host::gzh_egress_ip()));
            }
            "gzh_auth" => {
                let params = call.params.clone();
                self.spawn_async_reply(&call, move || crate::gzh_host::gzh_auth(&home, &params));
            }
            "gzh_verify" => {
                let acc = pstr("account", "");
                self.spawn_async_reply(&call, move || crate::gzh_host::gzh_verify(&home, &acc));
            }
            "gzh_set_policy" => {
                let acc = pstr("account", "");
                let pol = pstr("policy", "draft_only");
                let res = crate::gzh_host::gzh_set_policy(&home, &acc, &pol);
                self.reply_result(&call, res);
            }
            "gzh_set_proxy" => {
                let acc = pstr("account", "");
                let proxy = pstr("proxy", "");
                let res = crate::gzh_host::gzh_set_proxy(&home, &acc, &proxy);
                self.reply_result(&call, res);
            }
            "gzh_update_profile" => {
                let params = call.params.clone();
                let res = crate::gzh_host::gzh_update_profile(&home, &params);
                self.reply_result(&call, res);
            }
            "gzh_remove" => {
                let acc = pstr("account", "");
                let res = crate::gzh_host::gzh_remove(&home, &acc);
                self.reply_result(&call, res);
            }
            "gzh_drafts" => {
                let acc = pstr("account", "");
                let count = call
                    .params
                    .get("count")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(15)
                    .clamp(1, 20) as usize;
                self.spawn_async_reply(&call, move || crate::gzh_host::gzh_drafts(&home, &acc, count));
            }
            "gzh_draft_get" => {
                let acc = pstr("account", "");
                let mid = pstr("media_id", "");
                self.spawn_async_reply(&call, move || {
                    crate::gzh_host::gzh_draft_get(&home, &acc, &mid)
                });
            }
            "gzh_draft_delete" => {
                let acc = pstr("account", "");
                let mid = pstr("media_id", "");
                self.spawn_async_reply(&call, move || {
                    crate::gzh_host::gzh_draft_delete(&home, &acc, &mid)
                });
            }
            "gzh_swap_cover" => {
                let acc = pstr("account", "");
                let mid = pstr("media_id", "");
                let cover = pstr("cover_path", "");
                self.spawn_async_reply(&call, move || {
                    crate::gzh_host::gzh_swap_cover(&home, &acc, &mid, &cover)
                });
            }
            "gzh_materials" => {
                let acc = pstr("account", "");
                let count = call
                    .params
                    .get("count")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(12)
                    .clamp(1, 20) as usize;
                self.spawn_async_reply(&call, move || {
                    crate::gzh_host::gzh_materials(&home, &acc, count)
                });
            }
            "gzh_published" => {
                let acc = pstr("account", "");
                let count = call
                    .params
                    .get("count")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(10)
                    .clamp(1, 20) as usize;
                self.spawn_async_reply(&call, move || {
                    crate::gzh_host::gzh_published(&home, &acc, count)
                });
            }
            "gzh_publish" => {
                let acc = pstr("account", "");
                let mid = pstr("media_id", "");
                let title = pstr("title", "");
                self.spawn_async_reply(&call, move || {
                    crate::gzh_host::gzh_publish_owner(&home, &acc, &mid, &title)
                });
            }
            "gzh_publish_status" => {
                let acc = pstr("account", "");
                let pid = pstr("publish_id", "");
                self.spawn_async_reply(&call, move || {
                    crate::gzh_host::gzh_publish_status(&home, &acc, &pid)
                });
            }
            "gzh_approve_request" => {
                let rid = pstr("request_id", "");
                self.spawn_async_reply(&call, move || {
                    crate::gzh_host::gzh_approve_request(&home, &rid)
                });
            }
            "gzh_reject_request" => {
                let rid = pstr("request_id", "");
                let res = crate::gzh_host::gzh_reject_request(&home, &rid);
                self.reply_result(&call, res);
            }
            _ => {}
        }
        NOOP
    }

    fn rpc_dy(&mut self, call: PendingHostCall, home_dir: &Path) -> RpcOutcome {
        if call.session != "app-douyin" {
            let _ = self.send_host_reply(
                &call.session,
                &call.id,
                false,
                json!("权限拒绝：仅系统抖音助手可访问抖音解析与拆解库"),
            );
            return NOOP;
        }
        let pstr = |k: &str, def: &str| {
            call.params
                .get(k)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or(def)
                .to_string()
        };
        let home = home_dir.to_path_buf();
        match call.method.as_str() {
            "dy_overview" => {
                let res = crate::dy_host::dy_overview(&home);
                let _ = self.send_host_reply(&call.session, &call.id, true, res);
            }
            "dy_trending" => {
                let limit = call
                    .params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(30)
                    .clamp(1, 50) as usize;
                let filter = pstr("filter", "");
                self.spawn_async_reply(&call, move || {
                    crate::dy_host::dy_trending(&home, limit, &filter)
                });
            }
            "dy_search" => {
                let query = pstr("query", "");
                let limit = call
                    .params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(4)
                    .clamp(1, 6) as usize;
                self.spawn_async_reply(&call, move || crate::dy_host::dy_search(&query, limit));
            }
            "dy_parse" => {
                let input = pstr("input", "");
                let download = call
                    .params
                    .get("download")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let transcribe = call
                    .params
                    .get("transcribe")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                self.spawn_async_reply(&call, move || {
                    crate::dy_host::dy_parse(&home, &input, download, transcribe)
                });
            }
            "dy_download" => {
                let id = pstr("aweme_id", "");
                self.spawn_async_reply(&call, move || crate::dy_host::dy_download(&home, &id));
            }
            "dy_transcribe" => {
                let id = pstr("aweme_id", "");
                self.spawn_async_reply(&call, move || crate::dy_host::dy_transcribe(&home, &id));
            }
            "dy_delete" => {
                let id = pstr("aweme_id", "");
                let res = crate::dy_host::dy_delete(&home, &id);
                self.reply_result(&call, res);
            }
            "dy_radar_add" => {
                let topic = pstr("topic", "");
                let res = crate::dy_host::dy_radar_add(&home, &topic);
                self.reply_result(&call, res);
            }
            "dy_radar_remove" => {
                let topic = pstr("topic", "");
                let res = crate::dy_host::dy_radar_remove(&home, &topic);
                self.reply_result(&call, res);
            }
            "dy_radar_scan" => {
                let topic = pstr("topic", "");
                self.spawn_async_reply(&call, move || {
                    crate::dy_host::dy_radar_scan(&home, &topic)
                });
            }
            "dy_creator_status" => {
                self.spawn_async_reply(&call, move || crate::dy_host::dy_creator_status(&home));
            }
            "dy_creator_qr" => {
                let force = call
                    .params
                    .get("force")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                self.spawn_async_reply(&call, move || crate::dy_host::dy_creator_qr(&home, force));
            }
            "dy_creator_poll" => {
                self.spawn_async_reply(&call, move || crate::dy_host::dy_creator_poll(&home));
            }
            "dy_creator_2fa_sms" => {
                self.spawn_async_reply(&call, move || crate::dy_host::dy_creator_2fa_sms(&home));
            }
            "dy_creator_2fa_verify" => {
                let code = pstr("code", "");
                self.spawn_async_reply(&call, move || {
                    crate::dy_host::dy_creator_2fa_verify(&home, &code)
                });
            }
            "dy_creator_logout" => {
                self.spawn_async_reply(&call, move || crate::dy_host::dy_creator_logout(&home));
            }
            "dy_creator_persona" => {
                let persona = pstr("persona", "");
                let res = crate::dy_host::dy_creator_persona(&home, &persona);
                self.reply_result(&call, res);
            }
            "dy_creator_brand_kb" => {
                let kb = pstr("kb", "");
                let res = crate::dy_host::dy_creator_brand_kb(&home, &kb);
                self.reply_result(&call, res);
            }
            "dy_creator_videos" => {
                let count = call
                    .params
                    .get("count")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(20)
                    .clamp(1, 50) as usize;
                self.spawn_async_reply(&call, move || {
                    crate::dy_host::dy_creator_videos(&home, count)
                });
            }
            "dy_comments_sync" => {
                let item_id = pstr("item_id", "");
                let count = call
                    .params
                    .get("count")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(30)
                    .clamp(1, 60) as usize;
                self.spawn_async_reply(&call, move || {
                    crate::dy_host::dy_comments_sync(&home, &item_id, count)
                });
            }
            "dy_comment_draft" => {
                let comment_id = pstr("comment_id", "");
                let reply = pstr("reply", "");
                let category = pstr("category", "");
                let res = crate::dy_host::dy_comment_draft(&home, &comment_id, &reply, &category);
                self.reply_result(&call, res);
            }
            "dy_comment_send" => {
                let comment_id = pstr("comment_id", "");
                let reply = pstr("reply", "");
                self.spawn_async_reply(&call, move || {
                    crate::dy_host::dy_comment_send(&home, &comment_id, &reply)
                });
            }
            "dy_comment_ignore" => {
                let comment_id = pstr("comment_id", "");
                let res = crate::dy_host::dy_comment_ignore(&home, &comment_id);
                self.reply_result(&call, res);
            }
            "dy_publish_prepare" => {
                let video_path = pstr("video_path", "");
                let title = pstr("title", "");
                let description = pstr("description", "");
                let mode = pstr("mode", "draft");
                let hashtags: Vec<String> = call
                    .params
                    .get("hashtags")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_else(|| {
                        let s = pstr("tags", "");
                        if s.is_empty() { Vec::new() } else { vec![s] }
                    });
                let res = crate::dy_host::dy_publish_prepare(
                    &home,
                    &video_path,
                    &title,
                    &description,
                    &hashtags,
                    &mode,
                );
                self.reply_result(&call, res);
            }
            "dy_publish_update" => {
                let id = pstr("id", "");
                let title = call.params.get("title").and_then(|v| v.as_str());
                let description = call.params.get("description").and_then(|v| v.as_str());
                let mode = call.params.get("mode").and_then(|v| v.as_str());
                let tags_vec: Option<Vec<String>> = call
                    .params
                    .get("hashtags")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect()
                    })
                    .or_else(|| {
                        call.params
                            .get("tags")
                            .and_then(|v| v.as_str())
                            .map(|s| vec![s.to_string()])
                    });
                let res = crate::dy_host::dy_publish_update(
                    &home,
                    &id,
                    title,
                    description,
                    tags_vec.as_deref(),
                    mode,
                );
                self.reply_result(&call, res);
            }
            "dy_publish_submit" => {
                let id = pstr("id", "");
                let mode = pstr("mode", "");
                self.spawn_async_reply(&call, move || {
                    crate::dy_host::dy_publish_submit(&home, &id, &mode)
                });
            }
            "dy_publish_cancel" => {
                let id = pstr("id", "");
                let res = crate::dy_host::dy_publish_cancel(&home, &id);
                self.reply_result(&call, res);
            }
            "dy_auto_config" => {
                let enabled = call.params.get("enabled").and_then(|v| v.as_bool());
                let mode = call.params.get("mode").and_then(|v| v.as_str());
                let max_per_run = call
                    .params
                    .get("max_per_run")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize);
                let daily_limit = call
                    .params
                    .get("daily_limit")
                    .and_then(|v| v.as_u64())
                    .map(|n| n as usize);
                let notify = call.params.get("notify").and_then(|v| v.as_str());
                let res = crate::dy_host::dy_auto_config(
                    &home,
                    enabled,
                    mode,
                    max_per_run,
                    daily_limit,
                    notify,
                );
                self.reply_result(&call, res);
            }
            "dy_auto_run" => {
                let force = call
                    .params
                    .get("force")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let dry_run = call
                    .params
                    .get("dry_run")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                self.spawn_async_reply(&call, move || {
                    crate::dy_host::dy_auto_run(&home, force, dry_run)
                });
            }
            _ => {}
        }
        NOOP
    }

    /// Jailed host RPCs for the built-in 购物助手 (`app-shop`) mini-app.
    fn rpc_shop(&mut self, call: PendingHostCall, home_dir: &Path) -> RpcOutcome {
        if call.session != "app-shop" {
            let _ = self.send_host_reply(
                &call.session,
                &call.id,
                false,
                json!("PermissionDenied: shop_* RPCs are restricted to the built-in 购物 app"),
            );
            return NOOP;
        }
        let home = home_dir.to_path_buf();
        let pstr = |k: &str, def: &str| -> String {
            call.params
                .get(k)
                .and_then(|v| v.as_str())
                .unwrap_or(def)
                .to_string()
        };
        match call.method.as_str() {
            "shop_overview" => {
                self.spawn_async_reply(&call, move || Ok(crate::shop_host::shop_overview(&home)));
            }
            "shop_qr" => {
                let platform = pstr("platform", "jd");
                let force = call.params.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
                self.spawn_async_reply(&call, move || {
                    crate::shop_host::shop_qr(&home, &platform, force)
                });
            }
            "shop_poll" => {
                let platform = pstr("platform", "jd");
                self.spawn_async_reply(&call, move || crate::shop_host::shop_poll(&home, &platform));
            }
            "shop_import" => {
                let platform = pstr("platform", "jd");
                let input = pstr("input", "");
                self.spawn_async_reply(&call, move || {
                    crate::shop_host::shop_import(&home, &platform, &input)
                });
            }
            "shop_logout" => {
                let platform = pstr("platform", "jd");
                self.spawn_async_reply(&call, move || {
                    crate::shop_host::shop_logout(&home, &platform)
                });
            }
            "shop_search" => {
                let platform = pstr("platform", "all");
                let query = pstr("query", "");
                let limit = call
                    .params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(8) as usize;
                self.spawn_async_reply(&call, move || {
                    crate::shop_host::shop_search(&home, &platform, &query, limit)
                });
            }
            "shop_detail" => {
                let platform = pstr("platform", "jd");
                let sku = pstr("sku_or_url", "");
                self.spawn_async_reply(&call, move || {
                    crate::shop_host::shop_detail(&home, &platform, &sku)
                });
            }
            "shop_cart" => {
                let platform = pstr("platform", "all");
                self.spawn_async_reply(&call, move || crate::shop_host::shop_cart(&home, &platform));
            }
            "shop_cart_add" => {
                let platform = pstr("platform", "jd");
                let sku = pstr("sku_or_url", "");
                let qty = call.params.get("qty").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                self.spawn_async_reply(&call, move || {
                    crate::shop_host::shop_cart_add(&home, &platform, &sku, qty)
                });
            }
            "shop_orders" => {
                let platform = pstr("platform", "all");
                self.spawn_async_reply(&call, move || {
                    crate::shop_host::shop_orders(&home, &platform)
                });
            }
            "shop_buy_prepare" => {
                let platform = pstr("platform", "jd");
                let sku = pstr("sku", "");
                let title = pstr("title", "");
                let spec = pstr("spec", "");
                let qty = call.params.get("qty").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                let price = pstr("price", "");
                let reason = pstr("reason", "");
                let res = crate::shop_host::shop_buy_prepare(
                    &home, &platform, &sku, &title, &spec, qty, &price, &reason,
                );
                self.reply_result(&call, res);
            }
            "shop_buy_execute" => {
                let id = pstr("draft_id", "");
                let cart_only = call
                    .params
                    .get("cart_only")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                self.spawn_async_reply(&call, move || {
                    crate::shop_host::shop_buy_execute(&home, &id, cart_only)
                });
            }
            "shop_buy_cancel" => {
                let id = pstr("draft_id", "");
                let res = crate::shop_host::shop_buy_cancel(&home, &id);
                self.reply_result(&call, res);
            }
            "shop_watch_add" => {
                let platform = pstr("platform", "jd");
                let sku = pstr("sku", "");
                let title = pstr("title", "");
                let tp = pstr("target_price", "");
                let cp = pstr("current_price", "");
                let res = crate::shop_host::shop_watch_add(&home, &platform, &sku, &title, &tp, &cp);
                self.reply_result(&call, res);
            }
            "shop_watch_remove" => {
                let id = pstr("id", "");
                let res = crate::shop_host::shop_watch_remove(&home, &id);
                self.reply_result(&call, res);
            }
            _ => {}
        }
        NOOP
    }

    /// Jailed host RPCs for the built-in 设置 (`app-settings`) mini-app.
    fn rpc_settings(&mut self, call: PendingHostCall, home_dir: &Path) -> RpcOutcome {
        if call.session != "app-settings" {
            let _ = self.send_host_reply(
                &call.session,
                &call.id,
                false,
                json!("PermissionDenied: settings_* RPCs are restricted to the built-in 设置 app"),
            );
            return NOOP;
        }
        let home = home_dir.to_path_buf();
        let pstr = |k: &str, def: &str| -> String {
            call.params
                .get(k)
                .and_then(|v| v.as_str())
                .unwrap_or(def)
                .to_string()
        };
        let env_path = PathBuf::from(crate::settings_host::ENV_FILE_PATH);
        let cfg_path = PathBuf::from(crate::settings_host::CONFIG_TOML_PATH);
        let ch_path = PathBuf::from(crate::settings_host::UPDATE_CHANNEL_PATH);
        match call.method.as_str() {
            "settings_overview" => {
                self.spawn_async_reply(&call, move || Ok(crate::settings_host::settings_overview(&home)));
            }
            "settings_power_save" => {
                let brightness_pct = call
                    .params
                    .get("brightness_pct")
                    .and_then(|v| v.as_u64())
                    .map(|n| n.min(255) as u8);
                let idle_blank_secs = call
                    .params
                    .get("idle_blank_secs")
                    .and_then(|v| v.as_u64())
                    .map(|n| n.min(u32::MAX as u64) as u32);
                let low_battery_guard = call
                    .params
                    .get("low_battery_guard")
                    .and_then(|v| v.as_bool());
                let typec_prefer_sink = call
                    .params
                    .get("typec_prefer_sink")
                    .and_then(|v| v.as_bool());
                let res = crate::power_host::settings_save_power(
                    &home,
                    brightness_pct,
                    idle_blank_secs,
                    low_battery_guard,
                    typec_prefer_sink,
                );
                self.reply_result(&call, res);
            }
            "settings_save_relay" => {
                let mode = pstr("mode", "off");
                let direct_host = pstr("direct_host", "");
                let domain = pstr("domain", "");
                let device_id = pstr("id", "");
                let device_secret = call
                    .params
                    .get("device_secret")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                self.spawn_async_reply(&call, move || {
                    crate::settings_host::settings_save_relay(
                        &cfg_path,
                        &mode,
                        &direct_host,
                        &domain,
                        &device_id,
                        device_secret.as_deref(),
                        true,
                    )
                });
            }
            "settings_save_gh_mirror" => {
                let mirror = pstr("mirror", "");
                let res = crate::settings_host::settings_save_gh_mirror(&env_path, &mirror);
                self.reply_result(&call, res);
            }
            "settings_update_platform_direct" => {
                let url = call
                    .params
                    .get("url")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                let sha256 = call
                    .params
                    .get("sha256")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                self.spawn_async_reply(&call, move || {
                    crate::settings_host::settings_update_platform_direct(
                        Path::new("/"),
                        &home,
                        &env_path,
                        url.as_deref(),
                        sha256.as_deref(),
                        true,
                    )
                });
            }
            "settings_update_diting_direct" => {
                let url = call
                    .params
                    .get("url")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                let sha256 = call
                    .params
                    .get("sha256")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                let allow_cpu = call
                    .params
                    .get("allow_cpu_fallback")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                self.spawn_async_reply(&call, move || {
                    crate::settings_host::settings_update_diting_direct(
                        Path::new("/"),
                        &env_path,
                        url.as_deref(),
                        sha256.as_deref(),
                        allow_cpu,
                        true,
                    )
                });
            }
            "settings_save_llm" => {
                let base_url = pstr("base_url", "");
                let model = pstr("model", "");
                let fast_model = pstr("fast_model", "");
                let api_key = call.params.get("api_key").and_then(|v| v.as_str()).map(str::to_string);
                self.spawn_async_reply(&call, move || {
                    crate::settings_host::settings_save_llm(
                        &env_path,
                        &base_url,
                        &model,
                        &fast_model,
                        api_key.as_deref(),
                        true,
                    )
                });
            }
            "settings_test_llm" => {
                let base_url = pstr("base_url", "");
                let model = pstr("model", "");
                let api_key = call.params.get("api_key").and_then(|v| v.as_str()).map(str::to_string);
                self.spawn_async_reply(&call, move || {
                    crate::settings_host::settings_test_llm(
                        &env_path,
                        &base_url,
                        &model,
                        api_key.as_deref(),
                    )
                });
            }
            "settings_save_voice" => {
                let asr_provider = pstr("asr_provider", "auto");
                let sf = call.params.get("siliconflow_key").and_then(|v| v.as_str()).map(str::to_string);
                let gq = call.params.get("groq_key").and_then(|v| v.as_str()).map(str::to_string);
                self.spawn_async_reply(&call, move || {
                    crate::settings_host::settings_save_voice(
                        &home,
                        &env_path,
                        &asr_provider,
                        sf.as_deref(),
                        gq.as_deref(),
                    )
                });
            }
            "settings_wifi_scan" => {
                self.spawn_async_reply(&call, || {
                    crate::settings_wifi::settings_wifi_scan(Path::new(
                        crate::settings_wifi::WIFI_CONF_PATH,
                    ))
                });
            }
            "settings_wifi_connect" => {
                let ssid = pstr("ssid", "");
                let psk = pstr("psk", "");
                let use_saved = call
                    .params
                    .get("use_saved")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                self.spawn_async_reply(&call, move || {
                    crate::settings_wifi::settings_wifi_connect(
                        Path::new(crate::settings_wifi::WIFI_CONF_PATH),
                        &ssid,
                        &psk,
                        use_saved,
                    )
                });
            }
            "settings_wifi_forget" => {
                let ssid = pstr("ssid", "");
                let res = crate::settings_wifi::settings_wifi_forget(
                    Path::new(crate::settings_wifi::WIFI_CONF_PATH),
                    &ssid,
                );
                self.reply_result(&call, res);
            }
            "settings_wifi_toggle" => {
                let enable = call
                    .params
                    .get("enable")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                self.spawn_async_reply(&call, move || {
                    crate::settings_wifi::settings_wifi_toggle(
                        Path::new(crate::settings_wifi::WIFI_CONF_PATH),
                        Path::new(crate::settings_wifi::WIFI_DISABLED_PATH),
                        enable,
                    )
                });
            }
            "settings_cellular_status" => {
                self.spawn_async_reply(&call, || {
                    Ok(crate::settings_cellular::cellular_status_json(Path::new(
                        crate::settings_cellular::CELLULAR_CONF_PATH,
                    )))
                });
            }
            "settings_cellular_toggle" => {
                let enable = call
                    .params
                    .get("enable")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                self.spawn_async_reply(&call, move || {
                    crate::settings_cellular::settings_cellular_toggle(
                        Path::new(crate::settings_cellular::CELLULAR_CONF_PATH),
                        enable,
                    )
                });
            }
            "settings_cellular_save_apn" => {
                let apn = pstr("apn", "");
                let username = pstr("username", "");
                let password = call
                    .params
                    .get("password")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                self.spawn_async_reply(&call, move || {
                    crate::settings_cellular::settings_cellular_save_apn(
                        Path::new(crate::settings_cellular::CELLULAR_CONF_PATH),
                        &apn,
                        &username,
                        password.as_deref(),
                    )
                });
            }
            "settings_cellular_test" => {
                self.spawn_async_reply(&call, || {
                    crate::settings_cellular::settings_cellular_test(Path::new(
                        crate::settings_cellular::CELLULAR_CONF_PATH,
                    ))
                });
            }
            "settings_cellular_sms_list" => {
                let limit = call
                    .params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .map(|n| (n as usize).clamp(1, 100))
                    .unwrap_or(30);
                self.spawn_async_reply(&call, move || {
                    Ok(crate::cellular_sms::sms_list_json(
                        Path::new(crate::cellular_sms::SMS_INBOX_PATH),
                        limit,
                    ))
                });
            }
            "settings_cellular_sms_clear" => {
                self.spawn_async_reply(&call, || {
                    crate::cellular_sms::settings_cellular_sms_clear(Path::new(
                        crate::cellular_sms::SMS_INBOX_PATH,
                    ))
                });
            }
            "settings_save_proxy" => {
                let url = pstr("url", "");
                let no_proxy = pstr("no_proxy", "");
                let for_llm = call.params.get("for_llm").and_then(|v| v.as_bool()).unwrap_or(true);
                self.spawn_async_reply(&call, move || {
                    crate::settings_host::settings_save_proxy(
                        &env_path,
                        &url,
                        &no_proxy,
                        for_llm,
                        true,
                    )
                });
            }
            "settings_test_proxy" => {
                let url = pstr("url", "");
                self.spawn_async_reply(&call, move || {
                    crate::settings_host::settings_test_proxy(&env_path, &url)
                });
            }
            "settings_update_check" => {
                self.spawn_async_reply(&call, crate::settings_host::settings_update_check);
            }
            "settings_update_channel_save" => {
                let url = pstr("url", "");
                let res = crate::settings_host::settings_update_channel_save(&ch_path, &url);
                self.reply_result(&call, res);
            }
            "settings_update_apply" => {
                self.spawn_async_reply(&call, crate::settings_host::settings_update_apply);
            }
            "settings_hwcheck" => {
                self.spawn_async_reply(&call, crate::settings_host::settings_hwcheck);
            }
            "settings_restart_service" => {
                let name = pstr("name", "");
                self.spawn_async_reply(&call, move || {
                    crate::settings_host::settings_restart_service(&name)
                });
            }
            "settings_reboot" => {
                let confirm = call.params.get("confirm").and_then(|v| v.as_bool()).unwrap_or(false);
                let res = crate::settings_host::settings_reboot(confirm);
                self.reply_result(&call, res);
            }
            _ => {}
        }
        NOOP
    }

    fn rpc_store(&mut self, call: PendingHostCall, home_dir: &Path) -> RpcOutcome {
        if call.session != "app-store" {
            self.reply_result(
                &call,
                Err("权限拒绝：仅系统应用商店可调用 store_* 接口".into()),
            );
            return NOOP;
        }
        let home = home_dir.to_path_buf();
        let pstr = |k: &str, d: &str| -> String {
            call.params
                .get(k)
                .and_then(|v| v.as_str())
                .unwrap_or(d)
                .to_string()
        };
        match call.method.as_str() {
            "store_catalog" => {
                self.spawn_async_reply(&call, move || crate::store_host::store_catalog(&home));
            }
            "store_install" => {
                let url = pstr("url", "");
                let sha256 = pstr("sha256", "");
                self.spawn_async_reply(&call, move || {
                    crate::store_host::store_install(&home, &url, &sha256)
                });
            }
            "store_remove" => {
                let id = pstr("id", "");
                let res = crate::store_host::store_remove(&home, &id);
                if let Ok(ref v) = res
                    && let Some(apps) = v.get("apps").and_then(|a| a.as_array())
                {
                    self.last_pushed_apps = Some(apps.clone());
                }
                self.reply_result(&call, res);
            }
            "store_sources_save" => {
                let sources: Vec<crate::store_host::StoreSource> = call
                    .params
                    .get("sources")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                let res = crate::store_host::store_sources_save(&home, &sources);
                self.reply_result(&call, res);
            }
            _ => {
                self.reply_result(&call, Err(format!("未知商店接口：{}", call.method)));
            }
        }
        NOOP
    }

    fn rpc_taixu(&mut self, call: PendingHostCall, home_dir: &Path) -> RpcOutcome {
        if call.session != "app-taixu" {
            self.reply_result(
                &call,
                Err("权限拒绝：仅「太虚」应用可调用 taixu_* 接口".into()),
            );
            return NOOP;
        }
        let home = home_dir.to_path_buf();
        let pstr = |k: &str, d: &str| -> String {
            call.params
                .get(k)
                .and_then(|v| v.as_str())
                .unwrap_or(d)
                .to_string()
        };
        let pbool = |k: &str, d: bool| -> bool {
            call.params
                .get(k)
                .and_then(|v| v.as_bool())
                .unwrap_or(d)
        };
        match call.method.as_str() {
            "taixu_status" => {
                self.spawn_async_reply(&call, move || crate::taixu_host::taixu_status(&home));
            }
            "taixu_setup_start" => {
                let keep_alive = pbool("keep_alive", true);
                let res = crate::taixu_host::taixu_setup_start(keep_alive);
                self.reply_result(&call, res);
            }
            "taixu_action" => {
                let action = pstr("action", "");
                self.spawn_async_reply(&call, move || {
                    crate::taixu_host::taixu_action(&home, &action)
                });
            }
            "taixu_set_keep_alive" => {
                let enabled = pbool("enabled", true);
                let res = crate::taixu_host::taixu_set_keep_alive(&home, enabled);
                self.reply_result(&call, res);
            }
            "taixu_install_apk" => {
                let path = pstr("path", "");
                self.spawn_async_reply(&call, move || {
                    crate::taixu_host::taixu_install_apk(&home, &path)
                });
            }
            "taixu_uninstall_app" => {
                let package = pstr("package", "");
                self.spawn_async_reply(&call, move || {
                    crate::taixu_host::taixu_uninstall_app(&home, &package)
                });
            }
            "taixu_uninstall_runtime" => {
                let purge_data = pbool("purge_data", false);
                self.spawn_async_reply(&call, move || {
                    crate::taixu_host::taixu_uninstall_runtime(&home, purge_data)
                });
            }
            _ => {
                self.reply_result(&call, Err(format!("未知太虚接口：{}", call.method)));
            }
        }
        NOOP
    }

    /// Jailed host RPCs for the built-in 短信 (`app-sms`) and 设置 (`app-settings`) apps.
    fn rpc_sms(&mut self, call: PendingHostCall, home_dir: &Path) -> RpcOutcome {
        if !matches!(call.session.as_str(), "app-sms" | "app-settings") {
            let _ = self.send_host_reply(
                &call.session,
                &call.id,
                false,
                json!("PermissionDenied: sms_* RPCs are restricted to built-in 短信/设置 apps"),
            );
            return NOOP;
        }
        let inbox = crate::cellular_sms::sms_inbox_path(home_dir);
        let pstr = |k: &str| -> String {
            call.params
                .get(k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        match call.method.as_str() {
            "sms_list" => {
                let limit = call
                    .params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .map(|n| (n as usize).clamp(1, 200))
                    .unwrap_or(100);
                self.spawn_async_reply(&call, move || {
                    Ok(crate::cellular_sms::sms_list_json(&inbox, limit))
                });
            }
            "sms_mark_read" => {
                let res = crate::cellular_sms::mark_sms_read(&inbox).map(|read_at| {
                    self.cached_sms_unread = crate::cellular_sms::sms_unread_count(&inbox);
                    self.last_pushed_sys = None;
                    json!({ "ok": true, "read_at": read_at, "unread_count": self.cached_sms_unread })
                });
                self.reply_result(&call, res);
            }
            "sms_delete" => {
                let id = pstr("id");
                let res = crate::cellular_sms::delete_sms_message(&inbox, &id).map(|removed| {
                    self.cached_sms_unread = crate::cellular_sms::sms_unread_count(&inbox);
                    self.last_pushed_sys = None;
                    let mut out = crate::cellular_sms::sms_list_json(&inbox, 100);
                    if let Some(obj) = out.as_object_mut() {
                        obj.insert("removed".into(), json!(removed));
                    }
                    out
                });
                self.reply_result(&call, res);
            }
            "sms_delete_thread" => {
                let from = pstr("from");
                let res = crate::cellular_sms::delete_sms_thread(&inbox, &from).map(|removed| {
                    self.cached_sms_unread = crate::cellular_sms::sms_unread_count(&inbox);
                    self.last_pushed_sys = None;
                    let mut out = crate::cellular_sms::sms_list_json(&inbox, 100);
                    if let Some(obj) = out.as_object_mut() {
                        obj.insert("removed".into(), json!(removed));
                    }
                    out
                });
                self.reply_result(&call, res);
            }
            "sms_clear" => {
                let res = crate::cellular_sms::settings_cellular_sms_clear(&inbox).map(|out| {
                    self.cached_sms_unread = 0;
                    self.last_pushed_sys = None;
                    out
                });
                self.reply_result(&call, res);
            }
            "sms_send" => {
                let number = pstr("number");
                let text = pstr("text");
                self.spawn_async_reply(&call, move || {
                    crate::cellular_sms::send_sms(&number, &text)
                });
            }
            _ => {
                self.reply_result(&call, Err(format!("未知短信接口：{}", call.method)));
            }
        }
        NOOP
    }

    /// Jailed host RPCs for the built-in 电话 (`app-phone`) app (plus read-only status for `home`).
    fn rpc_phone(&mut self, call: PendingHostCall, home_dir: &Path) -> RpcOutcome {
        let is_read_only = matches!(call.method.as_str(), "phone_status" | "phone_recents");
        let allowed = call.session == "app-phone"
            || (is_read_only && matches!(call.session.as_str(), "home" | "app-settings"));
        if !allowed {
            let _ = self.send_host_reply(
                &call.session,
                &call.id,
                false,
                json!("PermissionDenied: phone_* RPCs are restricted to built-in 电话 app"),
            );
            return NOOP;
        }
        let home = home_dir.to_path_buf();
        let pstr = |k: &str| -> String {
            call.params
                .get(k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        match call.method.as_str() {
            "phone_status" => {
                self.spawn_async_reply(&call, move || {
                    Ok(crate::cellular_voice::phone_status_json(&home))
                });
            }
            "phone_dial" => {
                let number = pstr("number");
                let ai_mode = call
                    .params
                    .get("ai_mode")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                self.spawn_async_reply(&call, move || {
                    crate::cellular_voice::phone_dial(&home, &number, ai_mode)
                });
            }
            "phone_answer" => {
                let cid = pstr("call_id");
                self.spawn_async_reply(&call, move || {
                    crate::cellular_voice::phone_answer(&home, &cid)
                });
            }
            "phone_hangup" => {
                let cid = pstr("call_id");
                self.spawn_async_reply(&call, move || {
                    crate::cellular_voice::phone_hangup(&home, &cid)
                });
            }
            "phone_silence" => {
                let cid = pstr("call_id");
                self.spawn_async_reply(&call, move || {
                    Ok(crate::cellular_voice::phone_silence_ringtone(&cid))
                });
            }
            "phone_dtmf" => {
                let cid = pstr("call_id");
                let tone = pstr("tone");
                self.spawn_async_reply(&call, move || {
                    crate::cellular_voice::phone_dtmf(&cid, &tone)
                });
            }
            "phone_recents" => {
                let limit = call
                    .params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .map(|n| (n as usize).clamp(1, 100))
                    .unwrap_or(50);
                self.spawn_async_reply(&call, move || {
                    Ok(crate::cellular_voice::phone_recents_json(&home, limit))
                });
            }
            _ => {
                self.reply_result(&call, Err(format!("未知电话接口：{}", call.method)));
            }
        }
        NOOP
    }
}
