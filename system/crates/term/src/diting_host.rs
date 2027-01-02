//! `baize` → `diting` UI Compositor Host (`docs/DITING-UI-CONTRACT.md` + M3 Web Desktop).
//!
//! Cohesive surface lifecycle, touch routing, live event polling, and compositor coordination:
//! - UDS NDJSON IPC, `ShmMapping` read-only `mmap`, `WakePipe`, and `BAIZE_PRELOAD_JS` live in [`crate::diting_ipc`].
//! - WeChat Mini-Program Top Bar, `• ● • | ◉` capsule, action sheet, and toasts live in [`crate::chrome`].
//! - Domain-partitioned `window.baize` host RPC handlers live in [`crate::diting_rpc`].

use std::io::Write;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use baize_common::is_valid_app_id;
use serde_json::{json, Value};

use crate::apps_host::{discover_apps, resolve_app_entry, try_prepare_tui_app};
use crate::chrome::{paint_mini_menu, paint_toast, paint_top_bar, CapsuleGeom, MiniMenuRects};
use crate::diting_ipc::{
    reader_loop, theme_payload, transpose_xrgb_rot90_cw_scaled_staged,
    AsyncHostReply, SurfaceShared, WakePipe, BAIZE_PRELOAD_JS,
};
use crate::drm::{Drm, ImportedDmaBuf};
use crate::phone_ui::PhoneShellRuntime;
use crate::ui_config::PhoneUiConfig;

pub use crate::chrome::top_bar_height;
pub use crate::diting_ipc::resolve_diting_socket;

/// Default modern Web Desktop embedded directly into `aginx-term` so any fresh device
/// without `/home/ui/home/index.html` auto-seeds the real Web Desktop instead of falling
/// back to a legacy pixel screen.
const DEFAULT_HOME_HTML: &str = include_str!("../../../../seed/ui/home/index.html");

/// Side-effect actions requested by the Web Desktop surface for `main.rs` to perform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostAction {
    VoiceHold(bool),
    ToggleDictation,
    ScanInstall {
        return_app: Option<(String, String)>,
    },
    OpenTuiApp {
        id: String,
        title: String,
        exec: Vec<String>,
        cwd: String,
        env: Vec<(String, String)>,
    },
    OpenVideo {
        path: PathBuf,
        title: String,
        return_app: Option<(String, String)>,
    },
    OpenVideoStream {
        url: String,
        kind: String,
        headers: Vec<(String, String)>,
        title: String,
        return_app: Option<(String, String)>,
        page_url: String,
        ep_url: String,
        ep_title: String,
        resume_ms: u64,
    },
    OpenAndroid {
        package: Option<String>,
        title: Option<String>,
    },
}

/// Incoming external message alert surfaced to `main.rs` for OLED wake + gentle chime + toast.
#[derive(Debug, Clone)]
pub struct InboundAlert {
    pub sender: String,
    pub preview: String,
    pub play_sound: bool,
    pub show_toast: bool,
}

/// Non-blocking UDS + XRGB8888 shm compositor client embedded in `aginx-term`.
pub struct DitingHost {
    socket_path: PathBuf,
    writer: Option<UnixStream>,
    pub(crate) shared: Arc<Mutex<SurfaceShared>>,
    pub(crate) async_replies: Arc<Mutex<Vec<AsyncHostReply>>>,
    pub(crate) wake: Option<Arc<WakePipe>>,
    capsule: CapsuleGeom,
    mini_menu_open: bool,
    mini_menu_rects: MiniMenuRects,
    touch_slots_in_content: u16,
    home_swipe_start: Option<(usize, usize)>,
    home_swipe_cur: (usize, usize),
    home_swipe_fired: bool,
    edge_exit_start: Option<(usize, usize)>,
    active_entry: Option<PathBuf>,
    active_entry_mtime: Option<SystemTime>,
    pub(crate) active_state_path: Option<PathBuf>,
    last_reload_check: Instant,
    pub(crate) home_html_dismissed: bool,
    pub(crate) return_to_home_pending: bool,
    last_home_probe: Instant,
    last_theme_accent: String,
    last_theme_mode: String,
    pub(crate) last_pushed_sys: Option<Value>,
    pub(crate) last_pushed_apps: Option<Vec<Value>>,
    last_apps_scan: Instant,
    last_jianmu_watch: Instant,
    last_jianmu_stamp: (Option<SystemTime>, Option<SystemTime>, Option<SystemTime>, u64),
    last_vault_watch: Instant,
    last_vault_stamp: Option<SystemTime>,
    last_unread_check: Instant,
    pub(crate) last_unread_stamp: (Option<SystemTime>, Option<SystemTime>),
    pub(crate) cached_unread: usize,
    last_alerted_msg_id: Option<String>,
    last_sms_stamp: (Option<SystemTime>, Option<SystemTime>),
    pub(crate) cached_sms_unread: usize,
    last_alerted_sms_id: Option<String>,
    pending_alert: Option<InboundAlert>,
    imported_dmabufs: Vec<ImportedDmaBuf>,
    dmabuf_session: String,
    dmabuf_import_failed: bool,
    dmabuf_scanout_synced: bool,
    dmabuf_stage_src: Vec<u32>,
    dmabuf_stage_strip: Vec<u32>,
    screen_blanked: bool,
    last_scale: f32,
    pub(crate) web_audio: Arc<crate::web_audio::WebAudioHost>,
}

impl DitingHost {
    pub fn new(socket_path: PathBuf) -> Self {
        Self::with_web_audio(
            socket_path,
            Arc::new(crate::web_audio::WebAudioHost::start_platform()),
        )
    }

    pub fn with_web_audio(
        socket_path: PathBuf,
        web_audio: Arc<crate::web_audio::WebAudioHost>,
    ) -> Self {
        Self {
            socket_path,
            writer: None,
            shared: Arc::new(Mutex::new(SurfaceShared::default())),
            async_replies: Arc::new(Mutex::new(Vec::new())),
            wake: WakePipe::new().map(Arc::new),
            capsule: CapsuleGeom::default(),
            mini_menu_open: false,
            mini_menu_rects: MiniMenuRects::default(),
            touch_slots_in_content: 0,
            home_swipe_start: None,
            home_swipe_cur: (0, 0),
            home_swipe_fired: false,
            edge_exit_start: None,
            active_entry: None,
            active_entry_mtime: None,
            active_state_path: None,
            last_reload_check: Instant::now(),
            home_html_dismissed: false,
            return_to_home_pending: false,
            last_home_probe: Instant::now() - Duration::from_secs(10),
            last_theme_accent: String::new(),
            last_theme_mode: String::new(),
            last_pushed_sys: None,
            last_pushed_apps: None,
            last_apps_scan: Instant::now() - Duration::from_secs(10),
            last_jianmu_watch: Instant::now() - Duration::from_secs(10),
            last_jianmu_stamp: (None, None, None, 0),
            last_vault_watch: Instant::now() - Duration::from_secs(10),
            last_vault_stamp: None,
            last_unread_check: Instant::now() - Duration::from_secs(10),
            last_unread_stamp: (None, None),
            cached_unread: 0,
            last_alerted_msg_id: None,
            last_sms_stamp: (None, None),
            cached_sms_unread: 0,
            last_alerted_sms_id: None,
            pending_alert: None,
            imported_dmabufs: Vec::new(),
            dmabuf_session: String::new(),
            dmabuf_import_failed: false,
            dmabuf_scanout_synced: false,
            dmabuf_stage_src: Vec::new(),
            dmabuf_stage_strip: Vec::new(),
            screen_blanked: false,
            last_scale: 1.0,
            web_audio,
        }
    }

    pub fn take_inbound_alert(&mut self) -> Option<InboundAlert> {
        self.pending_alert.take()
    }

    /// Non-blocking wakeup pipe fd signalled whenever `diting` delivers a frame, RPC, or async reply.
    pub fn wake_fd(&self) -> Option<RawFd> {
        self.wake.as_ref().map(|w| w.read_fd())
    }

    /// Drain pending wakeup bytes after `poll()` reports `wake_fd()` readable.
    pub fn drain_wake(&self) {
        if let Some(ref w) = self.wake {
            w.drain();
        }
    }

    pub fn is_mini_menu_open(&self) -> bool {
        self.mini_menu_open
    }

    pub fn has_toast(&self) -> bool {
        self.shared.lock().map(|s| s.toast.is_some()).unwrap_or(false)
    }

    pub fn is_active(&self) -> bool {
        self.shared.lock().map(|s| s.active).unwrap_or(false)
    }

    pub fn active_session(&self) -> String {
        self.shared
            .lock()
            .map(|s| if s.active { s.session.clone() } else { String::new() })
            .unwrap_or_default()
    }

    pub fn is_fullscreen(&self) -> bool {
        self.shared
            .lock()
            .map(|s| s.active && s.fullscreen)
            .unwrap_or(false)
    }

    /// True when a fullscreen non-Home micro-app (e.g. landscape 3D game) is actively open.
    pub fn is_fullscreen_app(&self) -> bool {
        self.shared
            .lock()
            .map(|s| s.active && s.fullscreen && !s.session.is_empty() && s.session != "home")
            .unwrap_or(false)
    }

    pub fn ime_active(&self) -> bool {
        self.shared
            .lock()
            .map(|s| s.active && s.ime_active)
            .unwrap_or(false)
    }

    pub fn ime_input_type(&self) -> String {
        self.shared
            .lock()
            .map(|s| s.ime_input_type.clone())
            .unwrap_or_default()
    }

    pub fn ime_has_text(&self) -> bool {
        self.shared
            .lock()
            .map(|s| {
                s.active
                    && s.ime_active
                    && (!s.ime_value.trim().is_empty() || !s.ime_preedit.is_empty())
            })
            .unwrap_or(false)
    }

    /// Atomically commit composed Chinese text and/or update inline pinyin preedit inside the
    /// currently focused Web `<input>`/`<textarea>` (iOS WeChat inline marked-text UX).
    pub fn send_ime_composition(&mut self, commit: &str, preedit: &str) {
        if !self.is_active() {
            return;
        }
        let sess = self
            .shared
            .lock()
            .ok()
            .filter(|s| s.active && !s.session.is_empty())
            .map(|mut s| {
                if !commit.is_empty() {
                    s.ime_value.push_str(commit);
                }
                s.ime_preedit = preedit.to_string();
                s.session.clone()
            });
        if let Some(sess) = sess {
            self.send_host_event(
                &sess,
                "ime_composition",
                &json!({ "commit": commit, "preedit": preedit }),
            );
        }
    }

    /// Notify the active web surface of the exact overlaid keyboard height so its composer bar
    /// docks pixel-flush above the keyboard on any display geometry (machine-blind, D14).
    /// Converts physical pixels into zoomed CSS pixels so `bottom: h + "px"` aligns 1:1 on
    /// 720p, 1080p, 2K, and landscape panels.
    pub fn notify_ime_shown(&mut self, height: usize) {
        let sess = self
            .shared
            .lock()
            .ok()
            .filter(|s| s.active && !s.session.is_empty())
            .map(|s| s.session.clone());
        if let Some(sess) = sess {
            let scale = if self.last_scale.is_finite() && self.last_scale > 0.1 {
                self.last_scale
            } else {
                1.0
            };
            let css_h = (height as f32 / scale).round() as usize;
            self.send_host_event(
                &sess,
                "ime_shown",
                &json!({ "height": css_h, "physical_height": height }),
            );
        }
    }

    /// Notify the active web surface that the overlaid system keyboard has closed (whether via
    /// host dismiss or `diting` `ime_blur`), so composer bottom insets never stay stuck open.
    pub fn notify_ime_hidden(&mut self) {
        let sess = self
            .shared
            .lock()
            .ok()
            .filter(|s| s.active && !s.session.is_empty())
            .map(|s| s.session.clone());
        if let Some(sess) = sess {
            self.send_host_event(&sess, "ime_dismissed", &json!({}));
        }
    }

    /// Notify the active web surface when the OLED enters or exits DPMS blanking so CSS
    /// animations and high-frequency UI polling pause while the screen is off.
    pub fn set_screen_blanked(&mut self, blanked: bool) {
        self.screen_blanked = blanked;
        if blanked {
            self.release_held_slots_except(0);
        }
        let sess = self
            .shared
            .lock()
            .ok()
            .filter(|s| s.active && !s.session.is_empty())
            .map(|s| s.session.clone());
        if let Some(sess) = sess {
            self.web_audio.set_background(&sess, blanked);
            self.send_host_event(&sess, "screen_power", &json!({ "blanked": blanked }));
        }
    }

    /// Dismiss the overlaid system keyboard locally (e.g. user tapped `∨` / `ESC` or submitted).
    pub fn clear_ime(&mut self) {
        let mut notify_sess: Option<String> = None;
        if let Ok(mut st) = self.shared.lock()
            && st.ime_active
        {
            st.ime_active = false;
            st.ime_value.clear();
            st.ime_preedit.clear();
            st.dirty = true;
            if st.active && !st.session.is_empty() {
                notify_sess = Some(st.session.clone());
            }
        }
        if let Some(sess) = notify_sess {
            self.send_host_event(&sess, "ime_dismissed", &json!({}));
        }
    }

    /// Send composed UTF-8 text (Chinese Pinyin or Latin) directly into the focused `diting` input.
    pub fn send_text_input(&mut self, text: &str, submit: bool) {
        if !self.is_active() {
            return;
        }
        let session = self
            .shared
            .lock()
            .map(|mut s| {
                if submit {
                    s.ime_value.clear();
                } else if !text.is_empty() {
                    s.ime_value.push_str(text);
                }
                s.session.clone()
            })
            .unwrap_or_default();
        let _ = self.send_json(&json!({
            "op": "text_input",
            "session": session,
            "text": text,
            "submit": submit,
        }));
    }

    /// Send a named key press (`"Backspace"`, `"Enter"`, `"Tab"`, `"ArrowLeft"`, ...) to `diting`.
    pub fn send_key(&mut self, key: &str) {
        self.send_key_event("press", key, None, None, 0, false);
    }

    /// Forward a full keyboard event (`phase`: `"down"` | `"up"` | `"press"`) with physical `code`,
    /// optional `text`, modifier bitmask (`Shift=1 | Ctrl=2 | Alt=4 | Meta=8`), and `repeat` flag.
    /// Preserves multi-key concurrency (`W+D`, `Shift+Arrow`), keydown repeat, and keyup release
    /// for 2D web games & rich micro-apps without swallowing events in the host shell.
    pub fn send_key_event(
        &mut self,
        phase: &str,
        key: &str,
        code: Option<&str>,
        text: Option<&str>,
        modifiers: u8,
        repeat: bool,
    ) {
        if !self.is_active() {
            return;
        }
        let session = self
            .shared
            .lock()
            .map(|mut s| {
                if key == "Backspace" && phase != "up" {
                    s.ime_value.pop();
                }
                s.session.clone()
            })
            .unwrap_or_default();
        let mut cmd = json!({
            "op": "key",
            "session": session,
            "phase": phase,
            "key": key,
            "modifiers": modifiers,
            "repeat": repeat,
        });
        if let Some(c) = code {
            cmd["code"] = json!(c);
        }
        if let Some(t) = text {
            cmd["text"] = json!(t);
        }
        let _ = self.send_json(&cmd);
    }

    /// Forward a continuous mouse/pointer event (`phase`: `"down"` | `"move"` | `"up"`) with
    /// content-relative Y translation (subtracting the system top bar height when non-fullscreen).
    #[allow(clippy::too_many_arguments)]
    pub fn send_mouse_event(
        &mut self,
        phase: &str,
        x: usize,
        y: usize,
        screen_h: usize,
        button: Option<&str>,
        buttons: u8,
        click_count: u8,
        modifiers: u8,
    ) {
        if !self.is_active() {
            return;
        }
        let (session, fullscreen, surface_w) = self
            .shared
            .lock()
            .map(|s| (s.session.clone(), s.fullscreen, s.width.max(1)))
            .unwrap_or_default();
        let bar_h = if fullscreen { 0 } else { top_bar_height(surface_w, screen_h) };
        let mut cmd = json!({
            "op": "mouse",
            "session": session,
            "phase": phase,
            "x": x,
            "y": y.saturating_sub(bar_h),
            "buttons": buttons,
            "click_count": click_count,
            "modifiers": modifiers,
        });
        if let Some(b) = button {
            cmd["button"] = json!(b);
        }
        let _ = self.send_json(&cmd);
    }

    /// Forward a smooth mouse wheel / scroll delta to the active `diting` surface.
    pub fn send_wheel(&mut self, x: usize, y: usize, screen_h: usize, dx: f64, dy: f64) {
        if !self.is_active() {
            return;
        }
        let (session, fullscreen, surface_w) = self
            .shared
            .lock()
            .map(|s| (s.session.clone(), s.fullscreen, s.width.max(1)))
            .unwrap_or_default();
        let bar_h = if fullscreen { 0 } else { top_bar_height(surface_w, screen_h) };
        let _ = self.send_json(&json!({
            "op": "wheel",
            "session": session,
            "x": x,
            "y": y.saturating_sub(bar_h),
            "dx": dx,
            "dy": dy,
        }));
    }

    /// Return `(frames_received, frames_coalesced)` for the active session.
    #[allow(dead_code)]
    pub fn frame_metrics(&self) -> (u64, u64) {
        self.shared
            .lock()
            .map(|s| (s.frames_received, s.frames_coalesced))
            .unwrap_or((0, 0))
    }

    #[cfg(test)]
    pub fn last_error(&self) -> Option<String> {
        self.shared.lock().ok().and_then(|s| s.last_error.clone())
    }

    /// Re-arm automatic attachment to `/home/ui/home/index.html` (e.g. after returning from QR camera).
    pub fn resume_home(&mut self) {
        self.home_html_dismissed = false;
        self.return_to_home_pending = true;
    }

    /// True only when `home` explicitly crashed or was dismissed into Safe Shell fallback.
    pub fn is_fallback_shell(&self) -> bool {
        self.home_html_dismissed
    }

    /// Show a floating host toast over the active surface (e.g. after background QR app install).
    pub fn show_toast(&mut self, msg: impl Into<String>) {
        if let Ok(mut st) = self.shared.lock() {
            st.toast = Some((msg.into(), Instant::now() + Duration::from_millis(3200)));
            st.dirty = true;
        }
    }

    /// Force an immediate `apps_changed` push on the next poll cycle.
    pub fn invalidate_apps_cache(&mut self) {
        self.last_pushed_apps = None;
        self.last_apps_scan = Instant::now() - Duration::from_secs(10);
    }

    #[cfg(test)]
    pub fn poll(
        &mut self,
        home_dir: &Path,
        screen_w: usize,
        screen_h: usize,
        cfg: &PhoneUiConfig,
    ) -> bool {
        self.poll_core(home_dir, screen_w, screen_h, cfg, None, "", "", true)
            .0
    }

    #[allow(clippy::too_many_arguments)]
    pub fn poll_with_host(
        &mut self,
        phone_shell: &mut PhoneShellRuntime,
        time: &str,
        date: &str,
        boot_net_ok: bool,
        screen_w: usize,
        screen_h: usize,
    ) -> (bool, Vec<HostAction>) {
        let home_dir = phone_shell.home_dir.clone();
        let cfg = phone_shell.cfg.clone();
        self.poll_core(
            &home_dir,
            screen_w,
            screen_h,
            &cfg,
            Some(phone_shell),
            time,
            date,
            boot_net_ok,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn poll_core(
        &mut self,
        home_dir: &Path,
        screen_w: usize,
        screen_h: usize,
        cfg: &PhoneUiConfig,
        mut phone_shell: Option<&mut PhoneShellRuntime>,
        time: &str,
        date: &str,
        boot_net_ok: bool,
    ) -> (bool, Vec<HostAction>) {
        let mut changed = false;
        let mut actions = Vec::new();
        let mut active_now = false;
        let mut dmabuf_now = false;
        let mut cur_session = String::new();
        let mut calls = Vec::new();
        let mut app_closed_by_page = false;
        let mut home_crashed = false;

        if let Ok(mut st) = self.shared.lock() {
            if st.dirty {
                st.dirty = false;
                changed = true;
            }
            if let Some((_, exp)) = &st.toast
                && Instant::now() >= *exp
            {
                st.toast = None;
                changed = true;
            }
            active_now = st.active;
            dmabuf_now = st.dmabuf_active;
            cur_session = st.session.clone();
            if !st.pending_calls.is_empty() {
                std::mem::swap(&mut calls, &mut st.pending_calls);
            }
            if st.app_closed_by_page {
                st.app_closed_by_page = false;
                app_closed_by_page = true;
            }
            if st.home_crashed {
                st.home_crashed = false;
                home_crashed = true;
            }
        }
        if self.screen_blanked || !dmabuf_now {
            self.release_held_slots_except(0);
        }

        if home_crashed {
            self.home_html_dismissed = true;
            self.return_to_home_pending = false;
        }
        if app_closed_by_page {
            self.return_to_home_pending = true;
            self.home_html_dismissed = false;
        }

        let pending_async: Vec<AsyncHostReply> = self
            .async_replies
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        for rep in pending_async {
            if active_now && rep.session == cur_session {
                let _ = self.send_host_reply(&rep.session, &rep.id, rep.ok, rep.payload);
                changed = true;
            }
        }

        for call in calls {
            if !active_now || call.session != cur_session {
                continue;
            }
            let (did_change, maybe_act, closed_surface, switched_surface) = self.dispatch_host_call(
                call,
                home_dir,
                screen_w,
                screen_h,
                cfg,
                phone_shell.as_deref_mut(),
                time,
                date,
                boot_net_ok,
            );
            if did_change {
                changed = true;
            }
            if let Some(act) = maybe_act {
                actions.push(act);
            }
            if closed_surface {
                active_now = false;
                cur_session.clear();
            } else if switched_surface {
                active_now = self.is_active();
                cur_session = self
                    .shared
                    .lock()
                    .map(|s| s.session.clone())
                    .unwrap_or_default();
            }
        }

        // Consume atomic app open/close requests (`/home/ui/.open_app`)
        let open_sig = home_dir.join("ui/.open_app");
        if open_sig.exists() {
            let claimed = home_dir.join("ui/.open_app.reading");
            if std::fs::rename(&open_sig, &claimed).is_ok() {
                let raw = std::fs::read_to_string(&claimed).ok();
                let _ = std::fs::remove_file(&claimed);
                if let Some(v) = raw.and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
                    if let Some(toast_msg) = v.get("toast").and_then(|s| s.as_str())
                        && !toast_msg.trim().is_empty()
                    {
                        self.show_toast(toast_msg);
                        changed = true;
                    }
                    if v.get("refresh_apps").and_then(|b| b.as_bool()) == Some(true) {
                        self.invalidate_apps_cache();
                        if let Some(ps) = phone_shell.as_deref_mut() {
                            ps.reload_ui_config();
                        }
                    }
                    if v.get("close").and_then(|b| b.as_bool()) == Some(true) {
                        if active_now {
                            let was_app = cur_session.starts_with("app-");
                            self.close();
                            active_now = false;
                            if was_app && home_dir.join("ui/home/index.html").is_file() {
                                self.home_html_dismissed = false;
                                self.return_to_home_pending = true;
                            } else {
                                self.home_html_dismissed = true;
                            }
                            changed = true;
                        }
                    } else if let Some(app_id) =
                        v.get("app").and_then(|s| s.as_str()).map(str::trim)
                        && !app_id.is_empty()
                    {
                        let title = v
                            .get("title")
                            .and_then(|s| s.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(app_id);
                        if app_id == "android" {
                            self.home_html_dismissed = true;
                            self.return_to_home_pending = false;
                            self.close();
                            active_now = false;
                            cur_session.clear();
                            actions.push(HostAction::OpenAndroid {
                                package: None,
                                title: None,
                            });
                            changed = true;
                        } else if let Some(pkg) = crate::apps_host::parse_android_app_id(app_id) {
                            self.home_html_dismissed = true;
                            self.return_to_home_pending = false;
                            self.close();
                            active_now = false;
                            cur_session.clear();
                            actions.push(HostAction::OpenAndroid {
                                package: Some(pkg.to_string()),
                                title: Some(title.to_string()),
                            });
                            changed = true;
                        } else if let Some(tui_res) = try_prepare_tui_app(app_id, title, home_dir) {
                            match tui_res {
                                Ok(act) => {
                                    self.home_html_dismissed = true;
                                    self.return_to_home_pending = false;
                                    self.close();
                                    active_now = false;
                                    cur_session.clear();
                                    self.invalidate_apps_cache();
                                    actions.push(act);
                                    changed = true;
                                }
                                Err(e) => {
                                    eprintln!("aginx-term: .open_app TUI '{app_id}' failed: {e}");
                                    self.show_toast(e);
                                    changed = true;
                                }
                            }
                        } else {
                            match self.open_app(app_id, title, home_dir, screen_w, screen_h, cfg) {
                                Ok(()) => {
                                    active_now = true;
                                    cur_session = format!("app-{app_id}");
                                    self.invalidate_apps_cache();
                                    changed = true;
                                }
                                Err(e) => {
                                    eprintln!("aginx-term: .open_app '{app_id}' failed: {e}");
                                }
                            }
                        }
                    }
                }
            }
        }

        // Auto hot-reload active surface when `index.html` changes on disk
        if active_now && self.last_reload_check.elapsed() >= Duration::from_millis(600) {
            self.last_reload_check = Instant::now();
            if let Some(ref p) = self.active_entry {
                let cur_mtime = std::fs::metadata(p).and_then(|m| m.modified()).ok();
                if cur_mtime.is_some() && cur_mtime != self.active_entry_mtime {
                    self.active_entry_mtime = cur_mtime;
                    self.send_reload();
                    changed = true;
                }
            }
        }

        if active_now
            && (cfg.theme.accent != self.last_theme_accent || cfg.theme.mode != self.last_theme_mode)
        {
            self.send_theme_update(cfg);
        }

        // Zero-idle-CPU unread & external message watcher (O(1) stat on `/home/jianmu/.seq`)
        if self.last_unread_check.elapsed() >= Duration::from_millis(450) {
            self.last_unread_check = Instant::now();
            let seq_mt = std::fs::metadata(baize_common::jianmu::seq_path(home_dir))
                .and_then(|m| m.modified())
                .ok();
            let chats_mt = std::fs::metadata(baize_common::jianmu::chats_root(home_dir))
                .and_then(|m| m.modified())
                .ok();
            let cur_stamp = (seq_mt, chats_mt);
            if cur_stamp != self.last_unread_stamp {
                let first_init =
                    self.last_unread_stamp == (None, None) && self.last_alerted_msg_id.is_none();
                self.last_unread_stamp = cur_stamp;
                let (unread, latest_ext) = crate::jianmu_host::unread_and_latest_external(home_dir);
                self.cached_unread = unread;
                if let Some(m) = latest_ext {
                    if first_init {
                        self.last_alerted_msg_id = Some(m.id);
                    } else if self.last_alerted_msg_id.as_deref() != Some(m.id.as_str()) {
                        self.last_alerted_msg_id = Some(m.id.clone());
                        let prof = baize_common::jianmu::read_profile(home_dir);
                        let preview = match m.kind.as_str() {
                            "image" => "[图片]".to_string(),
                            "video" => "[视频]".to_string(),
                            "file" => format!("[文件] {}", m.filename.as_deref().unwrap_or("")),
                            _ => m.text.chars().take(28).collect(),
                        };
                        self.pending_alert = Some(InboundAlert {
                            sender: m.sender,
                            preview,
                            play_sound: prof.notify_sound,
                            show_toast: cur_session != "app-jianmu",
                        });
                    }
                }
            }

            let sms_inbox = crate::cellular_sms::sms_inbox_path(home_dir);
            let cur_sms_stamp = crate::cellular_sms::sms_inbox_watch_stamp(&sms_inbox);
            if cur_sms_stamp != self.last_sms_stamp {
                let first_sms_init =
                    self.last_sms_stamp == (None, None) && self.last_alerted_sms_id.is_none();
                self.last_sms_stamp = cur_sms_stamp;
                self.cached_sms_unread = crate::cellular_sms::sms_unread_count(&sms_inbox);
                if let Some(m) = crate::cellular_sms::load_sms_inbox(&sms_inbox, 1).pop() {
                    if first_sms_init {
                        self.last_alerted_sms_id = Some(m.id);
                    } else if self.last_alerted_sms_id.as_deref() != Some(m.id.as_str()) {
                        self.last_alerted_sms_id = Some(m.id.clone());
                        let prof = baize_common::jianmu::read_profile(home_dir);
                        let preview = match m.otp.as_deref() {
                            Some(code) if !code.is_empty() => {
                                let snip: String = m.text.chars().take(18).collect();
                                format!("验证码 {code} · {snip}")
                            }
                            _ => m.text.chars().take(28).collect(),
                        };
                        self.pending_alert = Some(InboundAlert {
                            sender: format!("短信 · {}", m.from),
                            preview,
                            play_sound: prof.notify_sound,
                            show_toast: cur_session != "app-sms",
                        });
                    }
                }
                if active_now && cur_session == "app-sms" {
                    self.send_host_event(
                        "app-sms",
                        "sms_updated",
                        &json!({ "ts": baize_common::jianmu::now_unix_secs() }),
                    );
                    changed = true;
                }
            }
        }

        // Zero-idle-CPU state push to fullscreen Web Desktop (`session == "home"`)
        if active_now && cur_session == "home" {
            if let Some(ps) = phone_shell.as_deref() {
                let mut snap = ps.web_sys_snapshot(time, date, boot_net_ok);
                if let Some(obj) = snap.as_object_mut() {
                    obj.insert("jianmu_unread".into(), json!(self.cached_unread));
                    obj.insert("sms_unread".into(), json!(self.cached_sms_unread));
                }
                if self.last_pushed_sys.as_ref() != Some(&snap) {
                    self.send_host_event("home", "sys_update", &snap);
                    self.last_pushed_sys = Some(snap);
                }
            }
            if self.last_apps_scan.elapsed() >= Duration::from_millis(1500) {
                self.last_apps_scan = Instant::now();
                let apps = discover_apps(home_dir);
                if self.last_pushed_apps.as_ref() != Some(&apps) {
                    self.send_host_event("home", "apps_changed", &json!({ "apps": apps }));
                    self.last_pushed_apps = Some(apps);
                }
            }
        }

        // Live push for 建木 (`app-jianmu`)
        if active_now
            && cur_session == "app-jianmu"
            && self.last_jianmu_watch.elapsed() >= Duration::from_millis(350)
        {
            self.last_jianmu_watch = Instant::now();
            let stamp = crate::jianmu_host::jianmu_watch_stamp(home_dir);
            if stamp != self.last_jianmu_stamp {
                self.last_jianmu_stamp = stamp;
                self.send_host_event(
                    "app-jianmu",
                    "jianmu_updated",
                    &json!({ "ts": baize_common::jianmu::now_unix_secs(), "seq": stamp.3 }),
                );
                changed = true;
            }
        }

        // Live directory mtime watch for 相册 (`app-photos`), 视频 (`app-video`), 音乐 (`app-music`), and 文件 (`app-files`)
        if active_now
            && matches!(
                cur_session.as_str(),
                "app-photos" | "app-files" | "app-video" | "app-music"
            )
            && self.last_vault_watch.elapsed() >= Duration::from_millis(500)
        {
            self.last_vault_watch = Instant::now();
            let dir = match cur_session.as_str() {
                "app-photos" => baize_common::jianmu::photos_dir(home_dir),
                "app-video" => crate::media_host::videos_dir(home_dir),
                "app-music" => crate::media_host::music_dir(home_dir),
                _ => baize_common::jianmu::files_dir(home_dir),
            };
            let mt = std::fs::metadata(&dir).and_then(|m| m.modified()).ok();
            if mt != self.last_vault_stamp {
                let first = self.last_vault_stamp.is_none();
                self.last_vault_stamp = mt;
                if !first {
                    self.send_host_event(
                        &cur_session,
                        "vault_updated",
                        &json!({ "ts": baize_common::jianmu::now_unix_secs() }),
                    );
                    changed = true;
                }
            }
        }

        // Auto-attach fullscreen `/home/ui/home/index.html` when diting-ui socket is live
        let should_probe_home = self.return_to_home_pending
            || self.last_home_probe.elapsed() >= Duration::from_secs(3);
        if !active_now && !self.home_html_dismissed && should_probe_home {
            self.return_to_home_pending = false;
            self.last_home_probe = Instant::now();
            let home_entry = home_dir.join("ui/home/index.html");
            if !home_entry.is_file() && self.socket_path.exists() {
                if let Some(parent) = home_entry.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&home_entry, DEFAULT_HOME_HTML);
            }
            if home_entry.is_file() && self.socket_path.exists() {
                let app_root = home_dir.join("ui");
                let state_path = home_dir.join("ui/home/state.json");
                if self
                    .open_surface(
                        "home",
                        &cfg.theme.title,
                        &home_entry,
                        &app_root,
                        &state_path,
                        screen_w,
                        screen_h,
                        cfg,
                    )
                    .is_ok()
                {
                    active_now = true;
                    changed = true;
                }
            }
        }

        if !active_now && self.writer.is_some() {
            self.writer = None;
        }
        (changed, actions)
    }

    /// Launch an on-demand sandboxed mini-program from `/home/ui/apps/<app_id>/index.html`
    /// or `/home/workflows/<app_id>/ui/index.html`.
    pub fn open_app(
        &mut self,
        app_id: &str,
        title: &str,
        home_dir: &Path,
        screen_w: usize,
        screen_h: usize,
        cfg: &PhoneUiConfig,
    ) -> Result<(), String> {
        if !is_valid_app_id(app_id) {
            return Err("invalid app id".into());
        }
        let Some((entry, app_root)) = resolve_app_entry(home_dir, app_id) else {
            return Err(format!("未找到小程序入口: {app_id}"));
        };
        let state_path = app_root.join("state.json");
        let mode = crate::apps_host::parse_app_display_mode(&app_root);
        self.home_html_dismissed = false;
        self.open_surface_with_mode(
            &format!("app-{app_id}"),
            title,
            &entry,
            &app_root,
            &state_path,
            screen_w,
            screen_h,
            cfg,
            mode.fullscreen,
            mode.landscape,
            mode.render_scale,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open_surface(
        &mut self,
        session: &str,
        title: &str,
        entry: &Path,
        app_root: &Path,
        state_path: &Path,
        screen_w: usize,
        screen_h: usize,
        cfg: &PhoneUiConfig,
    ) -> Result<(), String> {
        self.open_surface_with_mode(
            session,
            title,
            entry,
            app_root,
            state_path,
            screen_w,
            screen_h,
            cfg,
            session == "home",
            false,
            1.0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open_surface_with_mode(
        &mut self,
        session: &str,
        title: &str,
        entry: &Path,
        app_root: &Path,
        state_path: &Path,
        screen_w: usize,
        screen_h: usize,
        cfg: &PhoneUiConfig,
        req_fullscreen: bool,
        req_landscape: bool,
        req_render_scale: f32,
    ) -> Result<(), String> {
        self.close();
        let stream = UnixStream::connect(&self.socket_path).map_err(|e| {
            format!(
                "diting UI 引擎未就绪 ({}): {e}",
                self.socket_path.display()
            )
        })?;
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let read_stream = stream.try_clone().map_err(|e| e.to_string())?;

        let landscape = req_landscape && screen_w < screen_h;
        let fullscreen = session == "home" || req_fullscreen || landscape;
        let bar_h = if fullscreen { 0 } else { top_bar_height(screen_w, screen_h) };
        let (base_w, base_h) = if landscape {
            (screen_h, screen_w)
        } else {
            (screen_w, screen_h.saturating_sub(bar_h).max(100))
        };
        let surf_w = crate::apps_host::scale_surface_dim(base_w, req_render_scale);
        let surf_h = crate::apps_host::scale_surface_dim(base_h, req_render_scale);
        let scale = crate::chrome::ui_scale(surf_w, surf_h);
        let cutout = crate::chrome::display_cutout();
        let safe_left_ref = if cutout.left_ref_px > 0 {
            cutout.left_ref_px
        } else {
            42
        };
        let safe_top_ref = cutout.top_ref_px;
        self.last_scale = scale;
        let surface_gen = if let Ok(mut st) = self.shared.lock() {
            st.surface_gen = st.surface_gen.wrapping_add(1);
            st.active = true;
            st.fullscreen = fullscreen;
            st.landscape = landscape;
            st.session = session.to_string();
            st.title = title.to_string();
            st.shm_path = None;
            st.width = surf_w;
            st.height = surf_h;
            st.stride = surf_w * 4;
            st.pixels.clear();
            st.dmabuf_active = false;
            st.active_dmabuf_slot = 0;
            st.held_slots_mask = 0;
            st.pending_dmabuf = None;
            st.dmabuf_maps.clear();
            st.has_frame = false;
            st.dirty = false;
            st.frames_received = 0;
            st.frames_coalesced = 0;
            st.last_error = None;
            st.pending_calls.clear();
            st.app_closed_by_page = false;
            st.home_crashed = false;
            st.ime_active = false;
            st.ime_value.clear();
            st.ime_preedit.clear();
            st.ime_input_type.clear();
            st.surface_gen
        } else {
            0
        };
        self.writer = Some(stream);
        self.active_entry = Some(entry.to_path_buf());
        self.active_entry_mtime = std::fs::metadata(entry).and_then(|m| m.modified()).ok();
        self.active_state_path = Some(state_path.to_path_buf());
        self.last_theme_accent = cfg.theme.accent.clone();
        self.last_theme_mode = cfg.theme.mode.clone();
        if session == "home" {
            self.last_pushed_sys = None;
            self.last_pushed_apps = None;
            self.last_apps_scan = Instant::now() - Duration::from_secs(10);
        }

        let disp_json = json!({
            "width": surf_w,
            "height": surf_h,
            "screenWidth": screen_w,
            "screenHeight": screen_h,
            "orientation": if landscape { "landscape" } else { "portrait" },
            "fullscreen": fullscreen,
            "scale": ((scale as f64) * 10000.0).round() / 10000.0,
            "safeLeft": safe_left_ref,
            "safeTop": safe_top_ref,
            "barHeight": bar_h,
            "cssWidth": (surf_w as f32 / scale).round() as usize,
            "cssHeight": (surf_h as f32 / scale).round() as usize,
        });
        let preload_js = format!("window.__baizeDisplay={disp_json};\n{BAIZE_PRELOAD_JS}");
        let open_cmd = json!({
            "op": "open",
            "session": session,
            "entry": entry.to_string_lossy(),
            "width": surf_w,
            "height": surf_h,
            "sandbox": true,
            "app_root": app_root.to_string_lossy(),
            "state_path": state_path.to_string_lossy(),
            "theme": theme_payload(cfg),
            "preload_js": preload_js,
            "dmabuf": fullscreen,
            "double_buffer": true,
            "watchdog_load_ms": if fullscreen && session != "home" { 5000 } else { 1500 },
            "watchdog_interact_ms": if fullscreen && session != "home" { 2000 } else { 200 },
            "heap_cap_mb": if fullscreen && session != "home" { 256 } else { 128 },
        });
        if let Err(e) = self.send_json(&open_cmd) {
            if let Ok(mut st) = self.shared.lock() {
                st.active = false;
                st.fullscreen = false;
                st.last_error = Some(e.clone());
            }
            self.writer = None;
            return Err(e);
        }

        let shared = Arc::clone(&self.shared);
        let sess_owned = session.to_string();
        let wake = self.wake.clone();
        let web_audio = Arc::clone(&self.web_audio);
        std::thread::spawn(move || {
            reader_loop(read_stream, shared, sess_owned, surface_gen, wake, web_audio);
        });
        Ok(())
    }

    /// Map physical portrait touch coordinates into surface coordinates (accounting for top bar,
    /// 90° CW hardware landscape rotation, and optional `render_scale < 1.0`).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn map_touch_coords_scaled(
        x: usize,
        y: usize,
        screen_w: usize,
        screen_h: usize,
        bar_h: usize,
        landscape: bool,
        surf_w: usize,
        surf_h: usize,
    ) -> (usize, usize) {
        if landscape {
            let lx = y.min(screen_h.saturating_sub(1));
            let ly = screen_w.saturating_sub(1).saturating_sub(x);
            if surf_w > 0 && surf_h > 0 && (surf_w != screen_h || surf_h != screen_w) {
                let tx = (lx * surf_w / screen_h.max(1)).min(surf_w.saturating_sub(1));
                let ty = (ly * surf_h / screen_w.max(1)).min(surf_h.saturating_sub(1));
                (tx, ty)
            } else {
                (lx, ly)
            }
        } else {
            let cy = y.saturating_sub(bar_h);
            let avail_h = screen_h.saturating_sub(bar_h).max(1);
            if surf_w > 0 && surf_h > 0 && (surf_w != screen_w || surf_h != avail_h) {
                let tx = (x * surf_w / screen_w.max(1)).min(surf_w.saturating_sub(1));
                let ty = (cy * surf_h / avail_h).min(surf_h.saturating_sub(1));
                (tx, ty)
            } else {
                (x, cy)
            }
        }
    }

    #[allow(dead_code)]
    pub(crate) fn map_touch_coords(
        x: usize,
        y: usize,
        screen_w: usize,
        screen_h: usize,
        bar_h: usize,
        landscape: bool,
    ) -> (usize, usize) {
        let (sw, sh) = if landscape {
            (screen_h, screen_w)
        } else {
            (screen_w, screen_h.saturating_sub(bar_h).max(1))
        };
        Self::map_touch_coords_scaled(x, y, screen_w, screen_h, bar_h, landscape, sw, sh)
    }

    /// Forward touch event for slot 0 (legacy single-slot wrapper).
    pub fn handle_touch(&mut self, phase: &str, x: usize, y: usize, screen_h: usize) -> bool {
        let surface_w = self
            .shared
            .lock()
            .map(|s| if s.landscape { s.height } else { s.width }.max(1))
            .unwrap_or_else(|_| screen_h.max(1));
        self.handle_touch_slot(0, phase, x, y, surface_w, screen_h)
    }

    /// Forward multi-touch event (`slot: 0..10`) to `diting` with `id: slot`, automatic landscape
    /// coordinate transpose + `render_scale` scaling, isolated per-slot tracking, and edge-swipe exit.
    pub fn handle_touch_slot(
        &mut self,
        slot: u8,
        phase: &str,
        x: usize,
        y: usize,
        screen_w: usize,
        screen_h: usize,
    ) -> bool {
        if !self.is_active() {
            self.touch_slots_in_content = 0;
            self.home_swipe_start = None;
            self.home_swipe_fired = false;
            self.edge_exit_start = None;
            return false;
        }
        let slot_bit = 1u16 << (slot.min(15));
        let (fullscreen, landscape, session, surf_w, surf_h) = self
            .shared
            .lock()
            .map(|s| {
                (
                    s.active && s.fullscreen,
                    s.active && s.landscape,
                    s.session.clone(),
                    s.width.max(1),
                    s.height.max(1),
                )
            })
            .unwrap_or((false, false, String::new(), screen_w.max(1), screen_h.max(1)));
        let is_home = session == "home";
        let bar_h = if fullscreen { 0 } else { top_bar_height(screen_w.max(1), screen_h) };

        if self.mini_menu_open {
            if slot == 0 && phase == "down" {
                self.touch_slots_in_content &= !slot_bit;
                if self.mini_menu_rects.reload.contains(x, y) {
                    self.mini_menu_open = false;
                    self.send_reload();
                    self.show_toast("已重新加载");
                } else if self.mini_menu_rects.close.contains(x, y) {
                    self.mini_menu_open = false;
                    self.close_current_app_to_home();
                } else {
                    self.mini_menu_open = false;
                    if let Ok(mut st) = self.shared.lock() {
                        st.dirty = true;
                    }
                }
            }
            return true;
        }

        match phase {
            "down" => {
                if slot == 0 && bar_h > 0 && y < bar_h + 24 {
                    self.touch_slots_in_content &= !slot_bit;
                    if self.capsule.hit_close(x, y) {
                        self.close_current_app_to_home();
                    } else if self.capsule.hit_menu(x, y) {
                        self.mini_menu_open = true;
                        if let Ok(mut st) = self.shared.lock() {
                            st.dirty = true;
                        }
                    }
                    return true;
                }
                self.touch_slots_in_content |= slot_bit;
                if slot == 0 && is_home {
                    let dock_guard = (screen_h * 11 / 100).clamp(180, 270);
                    if y < screen_h.saturating_sub(dock_guard) {
                        self.home_swipe_start = Some((x, y));
                        self.home_swipe_cur = (x, y);
                        self.home_swipe_fired = false;
                    } else {
                        self.home_swipe_start = None;
                        self.home_swipe_fired = false;
                    }
                } else if slot == 0 && fullscreen && !is_home {
                    let on_edge = if landscape { y < 32 } else { x < 32 };
                    self.edge_exit_start = if on_edge { Some((x, y)) } else { None };
                }
            }
            "move" => {
                if (self.touch_slots_in_content & slot_bit) == 0 {
                    return true;
                }
                if slot == 0 && is_home {
                    self.home_swipe_cur = (x, y);
                    if self.home_swipe_fired {
                        return true;
                    }
                    if let Some((sx, sy)) = self.home_swipe_start {
                        let dx = x as isize - sx as isize;
                        let dy = y as isize - sy as isize;
                        if dx.abs() >= 76 && dx.abs() * 2 > dy.abs() * 3 {
                            self.home_swipe_fired = true;
                            self.emit_home_swipe(if dx < 0 { 1 } else { -1 }, x, y);
                            return true;
                        }
                    }
                } else if slot == 0 && fullscreen && !is_home
                    && let Some((sx, sy)) = self.edge_exit_start
                {
                    let inward = if landscape {
                        y as isize - sy as isize
                    } else {
                        x as isize - sx as isize
                    };
                    if inward >= 130 {
                        self.edge_exit_start = None;
                        self.close_current_app_to_home();
                        return true;
                    }
                }
            }
            "up" | "cancel" => {
                if (self.touch_slots_in_content & slot_bit) == 0 {
                    return true;
                }
                self.touch_slots_in_content &= !slot_bit;
                if slot == 0 {
                    self.edge_exit_start = None;
                }
                if slot == 0 && is_home {
                    let start = self.home_swipe_start.take();
                    let already = self.home_swipe_fired;
                    self.home_swipe_fired = false;
                    if already {
                        return true;
                    }
                    if phase == "up"
                        && let Some((sx, sy)) = start
                    {
                        let dx = x as isize - sx as isize;
                        let dy = y as isize - sy as isize;
                        if dx.abs() >= 64 && dx.abs() * 4 > dy.abs() * 5 {
                            self.emit_home_swipe(if dx < 0 { 1 } else { -1 }, x, y);
                            return true;
                        }
                    }
                }
            }
            _ => {}
        }
        let (tx, ty) = Self::map_touch_coords_scaled(
            x, y, screen_w, screen_h, bar_h, landscape, surf_w, surf_h,
        );
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let cmd = json!({
            "op": "touch",
            "session": session,
            "phase": phase,
            "id": slot,
            "x": tx,
            "y": ty,
            "ts_ms": ts_ms,
        });
        if self.send_json(&cmd).is_err() {
            self.close();
        }
        true
    }

    fn close_current_app_to_home(&mut self) {
        let was_app = self
            .shared
            .lock()
            .map(|s| s.session.starts_with("app-"))
            .unwrap_or(false);
        self.close();
        if was_app {
            self.home_html_dismissed = false;
            self.return_to_home_pending = true;
        } else {
            self.home_html_dismissed = true;
        }
    }

    fn emit_home_swipe(&mut self, delta: i32, x: usize, y: usize) {
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let _ = self.send_json(&json!({
            "op": "touch",
            "session": "home",
            "phase": "cancel",
            "x": x,
            "y": y,
            "ts_ms": ts_ms,
        }));
        self.send_host_event("home", "swipe_page", &json!({ "delta": delta }));
    }

    pub fn send_theme_update(&mut self, cfg: &PhoneUiConfig) {
        if !self.is_active() {
            return;
        }
        let session = self
            .shared
            .lock()
            .map(|s| s.session.clone())
            .unwrap_or_default();
        let cmd = json!({
            "op": "theme_update",
            "session": session,
            "theme": theme_payload(cfg),
        });
        self.last_theme_accent = cfg.theme.accent.clone();
        self.last_theme_mode = cfg.theme.mode.clone();
        let _ = self.send_json(&cmd);
    }

    pub fn send_reload(&mut self) {
        if !self.is_active() {
            return;
        }
        let session = self
            .shared
            .lock()
            .map(|s| s.session.clone())
            .unwrap_or_default();
        let _ = self.send_json(&json!({ "op": "reload", "session": session }));
    }

    pub(crate) fn send_host_reply(
        &mut self,
        session: &str,
        id: &Value,
        ok: bool,
        payload: Value,
    ) -> Result<(), String> {
        let msg = if ok {
            json!({
                "op": "host_reply",
                "session": session,
                "id": id,
                "ok": true,
                "result": payload,
            })
        } else {
            let err_str = payload
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| payload.to_string());
            json!({
                "op": "host_reply",
                "session": session,
                "id": id,
                "ok": false,
                "error": err_str,
            })
        };
        self.send_json(&msg)
    }

    fn send_host_event(&mut self, session: &str, ev_type: &str, payload: &Value) {
        let _ = self.send_json(&json!({
            "op": "host_event",
            "session": session,
            "type": ev_type,
            "payload": payload,
        }));
    }

    pub fn close(&mut self) {
        self.touch_slots_in_content = 0;
        self.mini_menu_open = false;
        self.home_swipe_start = None;
        self.home_swipe_fired = false;
        self.edge_exit_start = None;
        self.active_entry = None;
        self.active_entry_mtime = None;
        self.active_state_path = None;
        self.last_vault_stamp = None;
        let session = self
            .shared
            .lock()
            .map(|mut s| {
                s.active = false;
                s.fullscreen = false;
                s.landscape = false;
                s.ime_active = false;
                s.dmabuf_active = false;
                s.held_slots_mask = 0;
                s.pending_dmabuf = None;
                s.dmabuf_maps.clear();
                s.dirty = true;
                s.pending_calls.clear();
                s.session.clone()
            })
            .unwrap_or_default();
        if !session.is_empty() {
            self.web_audio.close_session(&session);
        }
        if session == "app-camera" {
            crate::camera_host::camera_stop();
        }
        if self.writer.is_some() && !session.is_empty() {
            let _ = self.send_json(&json!({ "op": "close", "session": session }));
        }
        if let Some(ref w) = self.writer {
            let _ = w.shutdown(std::net::Shutdown::Both);
        }
        self.writer = None;
    }

    fn send_json(&mut self, val: &Value) -> Result<(), String> {
        let Some(ref mut w) = self.writer else {
            return Err("diting socket not connected".into());
        };
        let mut line = serde_json::to_string(val).map_err(|e| e.to_string())?;
        line.push('\n');
        w.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
        w.flush().map_err(|e| e.to_string())
    }

    /// Acknowledge release of all delivered swapchain slots except those in `keep_mask` back to
    /// `diting` (`{"op":"frame_released"}`) when zero-copy DRM scanout is active.
    /// When falling back to CPU-mapped blits (`!dmabuf_scanout_synced`), DRM never scans out
    /// `diting`'s DMA-BUF fds directly, so we clear `held_slots_mask` locally without enabling
    /// `diting`'s `SlotSyncState` UDS round-trip throttle.
    pub(crate) fn release_held_slots_except(&mut self, keep_mask: u8) {
        if !self.dmabuf_scanout_synced {
            if let Ok(mut st) = self.shared.lock() {
                st.held_slots_mask &= keep_mask;
            }
            return;
        }
        let (session, to_release) = if let Ok(mut st) = self.shared.lock() {
            if !st.active || st.session.is_empty() {
                st.held_slots_mask = 0;
                return;
            }
            let rel = st.held_slots_mask & !keep_mask;
            st.held_slots_mask &= keep_mask;
            (st.session.clone(), rel)
        } else {
            return;
        };
        if to_release == 0 {
            return;
        }
        for slot in 0..8u8 {
            if (to_release & (1u8 << slot)) != 0 {
                let _ = self.send_json(&json!({
                    "op": "frame_released",
                    "session": session,
                    "slot": slot,
                }));
            }
        }
    }

    /// Import any pending `SCM_RIGHTS` DMA-BUF fd set into DRM (`PRIME_FD_TO_HANDLE` + `ADDFB2`),
    /// or release stale DRM FBs when the surface closes or changes session.
    pub fn sync_dmabuf_with_drm(&mut self, drm: &mut Drm) {
        if self.screen_blanked {
            self.release_held_slots_except(0);
        }
        let (active, cur_session, pending) = if let Ok(mut st) = self.shared.lock() {
            (st.active, st.session.clone(), st.pending_dmabuf.take())
        } else {
            return;
        };
        if !active || (!self.dmabuf_session.is_empty() && self.dmabuf_session != cur_session) {
            self.release_dmabuf_on_drm(drm);
        }
        let Some(p) = pending else {
            return;
        };
        self.release_dmabuf_on_drm(drm);
        self.dmabuf_session = p.session.clone();
        self.dmabuf_import_failed = false;

        let native_match = (p.width == drm.width && p.height == drm.height)
            || (p.width == drm.height && p.height == drm.width);
        if !native_match {
            eprintln!(
                "aginx-term: dmabuf scaled surface (session={} {}x{} -> panel {}x{}) using L2 rotate-upscale path",
                p.session,
                p.width,
                p.height,
                drm.width,
                drm.height
            );
            return;
        }

        let mut imported = Vec::with_capacity(p.fds.len());
        for fd in &p.fds {
            match drm.import_dmabuf(fd.as_raw_fd(), p.width, p.height, p.stride, p.modifier) {
                Ok(fb) => imported.push(fb),
                Err(e) => {
                    eprintln!(
                        "aginx-term: dmabuf DRM import failed ({e}) — falling back to CPU map"
                    );
                    for partial in imported {
                        drm.destroy_dmabuf(partial);
                    }
                    self.dmabuf_import_failed = true;
                    return;
                }
            }
        }
        eprintln!(
            "aginx-term: dmabuf zero-copy ready (session={} {}x{} stride={} mod={:#x} slots={})",
            p.session,
            p.width,
            p.height,
            p.stride,
            p.modifier,
            imported.len()
        );
        self.imported_dmabufs = imported;
    }

    /// Release all imported DMA-BUF framebuffers from DRM cleanly.
    pub fn release_dmabuf_on_drm(&mut self, drm: &mut Drm) {
        let old = std::mem::take(&mut self.imported_dmabufs);
        for fb in old {
            drm.destroy_dmabuf(fb);
        }
        self.dmabuf_session.clear();
        self.dmabuf_import_failed = false;
        self.dmabuf_scanout_synced = false;
    }

    /// Zero-copy fast path: when rendering fullscreen Home with no native overlays (IME / toast /
    /// mini-menu), flip the CRTC directly to the imported DMA-BUF framebuffer for the active slot.
    pub fn try_present_dmabuf(&mut self, drm: &mut Drm) -> bool {
        if self.dmabuf_import_failed
            || self.imported_dmabufs.is_empty()
            || self.mini_menu_open
        {
            return false;
        }
        let (slot, landscape, fb_w, fb_h) = match self.shared.lock() {
            Ok(st) => {
                if !st.active
                    || !st.fullscreen
                    || !st.dmabuf_active
                    || !st.has_frame
                    || st.ime_active
                    || st.toast.is_some()
                {
                    return false;
                }
                (
                    st.active_dmabuf_slot,
                    st.landscape,
                    st.width as u32,
                    st.height as u32,
                )
            }
            Err(_) => return false,
        };
        let slot_idx = slot % self.imported_dmabufs.len();
        let fb = self.imported_dmabufs[slot_idx];
        let expected_match = if landscape {
            fb_w == drm.height && fb_h == drm.width
        } else {
            fb_w == drm.width && fb_h == drm.height
        };
        if !expected_match {
            return false;
        }
        let res = if landscape {
            drm.present_external_fb_rot90(fb.fb_id, fb_w, fb_h)
        } else {
            drm.present_external_fb(fb.fb_id)
        };
        match res {
            Ok(()) => {
                self.dmabuf_scanout_synced = true;
                let keep = if slot_idx < 8 { 1u8 << (slot_idx as u8) } else { 0 };
                self.release_held_slots_except(keep);
                true
            }
            Err(e) => {
                eprintln!("aginx-term: dmabuf page flip failed ({e}) — falling back to CPU map");
                self.dmabuf_import_failed = true;
                if self.dmabuf_scanout_synced {
                    self.release_held_slots_except(0);
                    self.dmabuf_scanout_synced = false;
                }
                false
            }
        }
    }

    /// Copy the active DMA-BUF slot into an XRGB8888 canvas (for on-demand screenshot dumps
    /// `/run/aginx-term.dump` or screen recording while zero-copy scanout is active).
    pub fn copy_active_dmabuf_to(&self, pix: &mut [u32], pitch: usize, w: usize, h: usize) -> bool {
        if let Ok(st) = self.shared.lock()
            && st.dmabuf_active
            && st.has_frame
            && !st.dmabuf_maps.is_empty()
        {
            let map = &st.dmabuf_maps[st.active_dmabuf_slot % st.dmabuf_maps.len()];
            if st.landscape && st.width > st.height && w < h {
                map.copy_rot90_cw_into_xrgb(pix, pitch, w, h, h);
            } else {
                map.copy_into_xrgb(pix, pitch, w, 0, h);
            }
            return true;
        }
        false
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub fn composite(
        &mut self,
        pix: &mut [u32],
        pitch: usize,
        w: usize,
        h: usize,
        font: &[[u8; 8]; 128],
        cfg: &PhoneUiConfig,
        time: &str,
        net: bool,
    ) {
        self.composite_clipped(pix, pitch, w, h, font, cfg, time, net, None);
    }

    /// Composite optional System Top Bar (`bar_h = 0` for fullscreen Home) + `diting` XRGB8888
    /// surface + optional mini-menu / toast overlays. When `clip_bottom` is `Some(y)`, skips
    /// surface blit rows at or below `y` (e.g. occluded beneath the opaque IME keyboard).
    #[allow(clippy::too_many_arguments)]
    pub fn composite_clipped(
        &mut self,
        pix: &mut [u32],
        pitch: usize,
        w: usize,
        h: usize,
        font: &[[u8; 8]; 128],
        _cfg: &PhoneUiConfig,
        time: &str,
        net: bool,
        clip_bottom: Option<usize>,
    ) {
        let sf = crate::chrome::ui_scale(w, h);

        let blit_limit = clip_bottom.map(|c| c.min(h)).unwrap_or(h);
        let mut staged_rot90: Option<(usize, usize)> = None;

        let (bar_h, session, title, toast) = if let Ok(st) = self.shared.lock() {
            let fullscreen = st.active && st.fullscreen;
            let bar_h = if fullscreen { 0 } else { top_bar_height(w, h) };
            if st.has_frame && st.width > 0 && st.height > 0 && blit_limit > bar_h {
                if st.landscape && st.width > st.height && w < h {
                    // Sequential burst snapshot (~1.2 ms) under lock + DMA_BUF_IOCTL_SYNC,
                    // followed by L1D-tiled + L2-strip transpose outside lock after releasing slot.
                    if st.dmabuf_active && !st.dmabuf_maps.is_empty() {
                        let map = &st.dmabuf_maps[st.active_dmabuf_slot % st.dmabuf_maps.len()];
                        let (sw, sh) =
                            map.snapshot_xrgb_into(&mut self.dmabuf_stage_src, st.width, st.height);
                        if sw > 0 && sh > 0 {
                            staged_rot90 = Some((sw, sh));
                        }
                    } else if !st.pixels.is_empty() {
                        transpose_xrgb_rot90_cw_scaled_staged(
                            &st.pixels,
                            st.width,
                            st.height,
                            &mut self.dmabuf_stage_strip,
                            pix,
                            pitch,
                            w,
                            h,
                            blit_limit,
                        );
                    }
                } else {
                    let copy_h = st.height.min(blit_limit - bar_h);
                    if st.dmabuf_active && !st.dmabuf_maps.is_empty() {
                        let map = &st.dmabuf_maps[st.active_dmabuf_slot % st.dmabuf_maps.len()];
                        map.copy_into_xrgb(pix, pitch, w, bar_h, copy_h);
                    } else if !st.pixels.is_empty() {
                        let copy_w = st.width.min(w);
                        if pitch == w && st.width == w && copy_w == w {
                            let dst_start = bar_h * pitch;
                            let total_px = copy_h * w;
                            if total_px <= st.pixels.len() && dst_start + total_px <= pix.len() {
                                pix[dst_start..dst_start + total_px]
                                    .copy_from_slice(&st.pixels[..total_px]);
                            }
                        } else {
                            for row in 0..copy_h {
                                let src_off = row * st.width;
                                let dst_off = (bar_h + row) * pitch;
                                if src_off + copy_w <= st.pixels.len()
                                    && dst_off + copy_w <= pix.len()
                                {
                                    pix[dst_off..dst_off + copy_w]
                                        .copy_from_slice(&st.pixels[src_off..src_off + copy_w]);
                                }
                            }
                        }
                    }
                }
            }
            (
                bar_h,
                st.session.clone(),
                st.title.clone(),
                st.toast.as_ref().map(|(m, _)| m.clone()),
            )
        } else {
            (top_bar_height(w, h), String::new(), String::new(), None)
        };

        // Release swapchain slot back to diting immediately so GPU rendering of frame N+1
        // overlaps our cached L1D/L2 rotation write into drm.back_buf().
        self.release_held_slots_except(0);

        if let Some((sw, sh)) = staged_rot90 {
            transpose_xrgb_rot90_cw_scaled_staged(
                &self.dmabuf_stage_src,
                sw,
                sh,
                &mut self.dmabuf_stage_strip,
                pix,
                pitch,
                w,
                h,
                blit_limit,
            );
        }

        if bar_h > 0 {
            self.capsule =
                paint_top_bar(pix, pitch, w, h, bar_h, font, &session, &title, time, net, sf);
        }
        if self.mini_menu_open {
            self.mini_menu_rects = paint_mini_menu(pix, pitch, w, h, bar_h, font, &title, sf);
        }
        if let Some(msg) = toast {
            paint_toast(pix, pitch, w, h, font, &msg, sf);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps_host::{
        delete_app_jailed, flow_snapshot, install_app_from_qr, is_app_install_qr, toggle_research,
    };
    use crate::diting_ipc::{parse_dirty_rects, read_shm_rects_into, ShmMapping, WakePipe};
    use std::io::{BufRead, BufReader};
    use std::fs;
    use std::os::unix::net::UnixListener;

    #[test]
    fn core_app_top_bar_is_seamless_and_draws_wechat_capsule_on_right() {
        let cfg = PhoneUiConfig::load(Path::new("/nonexistent-baize-cfg"));
        let font = [[0u8; 8]; 128];
        let (w, h) = (1080usize, 2340usize); // D14-exempt: test viewport basis
        let bar_h = top_bar_height(w, h);
        assert!((120..=134).contains(&bar_h), "bar_h={bar_h}");

        // Positive: first-party core app (`app-jianmu`) has seamless `#EDEDED` bottom edge (no divider)
        // and places the WeChat `• ● • | ◉` capsule at top-right (well clear of Pixel 5's left camera).
        let mut host = DitingHost::new(PathBuf::from("/tmp/unused-test.sock"));
        if let Ok(mut st) = host.shared.lock() {
            st.active = true;
            st.fullscreen = false;
            st.session = "app-jianmu".into();
            st.title = "建木".into();
        }
        let mut pix = vec![0u32; w * h];
        host.composite(&mut pix, w, w, h, &font, &cfg, "15:11", true);
        assert!(
            host.capsule.rect.x > w / 2 && host.capsule.rect.w >= 220 && host.capsule.rect.h >= 76,
            "capsule={:?} must match 1:1 WeChat top-right size",
            host.capsule.rect
        );
        assert!(host.capsule.hit_menu(
            host.capsule.menu_rect.x + host.capsule.menu_rect.w / 2,
            host.capsule.menu_rect.y + host.capsule.menu_rect.h / 2
        ));
        assert!(host.capsule.hit_close(
            host.capsule.close_rect.x + host.capsule.close_rect.w / 2,
            host.capsule.close_rect.y + host.capsule.close_rect.h / 2
        ));
        assert!(
            !host.capsule.hit_close(100, host.capsule.rect.y + 10),
            "left corner must NOT trigger close"
        );
        assert_eq!(pix[(bar_h - 1) * w + w / 2], 0x00ED_EDED, "seamless core bar must not draw a divider");

        // Negative: third-party mini-program (`app-sudoku`) keeps hairline divider at bottom of top bar
        if let Ok(mut st) = host.shared.lock() {
            st.session = "app-sudoku".into();
            st.title = "数独".into();
        }
        pix.fill(0);
        host.composite(&mut pix, w, w, h, &font, &cfg, "15:11", true);
        assert_eq!(pix[(bar_h - 1) * w + w / 2], 0x00E5_E5EA, "mini-program bar must keep hairline divider");
    }

    /// Positive: real mock `diting` UDS server + XRGB8888 shm frame -> composite below top bar,
    /// translate touch coordinates `(x, y - top_bar_h)`, inject `preload_js`, and close on `< 返回`.
    #[test]
    fn diting_host_composites_xrgb_shm_routes_touch_and_closes_cleanly() {
        let dir = std::env::temp_dir().join(format!("baize-diting-host-ok-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/apps/sudoku")).unwrap();
        fs::write(dir.join("ui/apps/sudoku/index.html"), "<html><body>sudoku</body></html>")
            .unwrap();

        let sock = dir.join("diting-ui.sock");
        let shm_file = dir.join("surface.raw");
        let listener = UnixListener::bind(&sock).unwrap();

        let (w, h) = (720usize, 1280usize);
        let bar_h = top_bar_height(w, h);
        let content_h = h - bar_h;
        let test_color: u32 = 0x001A_B2C3;

        let shm_srv = shm_file.clone();
        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();

            // 1. Expect `open` with preload_js
            r.read_line(&mut line).unwrap();
            let open_msg: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(open_msg["op"], "open");
            assert_eq!(open_msg["sandbox"], true);
            assert_eq!(open_msg["width"], w);
            assert_eq!(open_msg["height"], content_h);
            assert!(open_msg["preload_js"]
                .as_str()
                .unwrap_or("")
                .contains("window.baize"));

            // Paint a real XRGB8888 shared-memory frame
            let mut raw = Vec::with_capacity(w * content_h * 4);
            let px_bytes = test_color.to_le_bytes();
            for _ in 0..(w * content_h) {
                raw.extend_from_slice(&px_bytes);
            }
            fs::write(&shm_srv, &raw).unwrap();

            writeln!(
                s,
                "{}",
                json!({
                    "event": "opened",
                    "session": open_msg["session"],
                    "shm_path": shm_srv.to_string_lossy(),
                    "width": w,
                    "height": content_h,
                    "stride": w * 4,
                    "format": "xrgb8888"
                })
            )
            .unwrap();
            writeln!(
                s,
                "{}",
                json!({
                    "event": "frame_ready",
                    "session": open_msg["session"],
                    "seq": 1,
                    "dirty": { "x": 0, "y": 0, "w": w, "h": content_h },
                    "render_ms": 6
                })
            )
            .unwrap();
            s.flush().unwrap();

            // 2. Expect content-relative `touch` down AND up (orphan up before down suppressed!)
            line.clear();
            r.read_line(&mut line).unwrap();
            let touch_msg: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(touch_msg["op"], "touch");
            assert_eq!(touch_msg["phase"], "down");
            assert_eq!(touch_msg["x"], 360);
            assert_eq!(touch_msg["y"], 400 - bar_h);

            line.clear();
            r.read_line(&mut line).unwrap();
            let up_msg: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(up_msg["op"], "touch");
            assert_eq!(up_msg["phase"], "up");
            assert_eq!(up_msg["x"], 360);
            assert_eq!(up_msg["y"], 400 - bar_h);

            // 3. Expect `close` when `< 返回` is tapped
            line.clear();
            r.read_line(&mut line).unwrap();
            let close_msg: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(close_msg["op"], "close");
        });

        let cfg = PhoneUiConfig::load(&dir);
        let mut host = DitingHost::new(sock.clone());
        host.open_app("sudoku", "数独", &dir, w, h, &cfg).unwrap();
        assert!(host.is_active());
        assert!(!host.is_fullscreen());

        for _ in 0..80 {
            if host.poll(&dir, w, h, &cfg) {
                let ready = host.shared.lock().map(|s| !s.pixels.is_empty()).unwrap_or(false);
                if ready {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        let mut pix = vec![0u32; w * h];
        let font = [[0u8; 8]; 128];
        host.composite(&mut pix, w, w, h, &font, &cfg, "10:35", true);
        assert_eq!(pix[(bar_h + 20) * w + 100], test_color);
        assert_ne!(pix[10 * w + 10], test_color);

        // Negative: orphan `up` right after opening must NOT forward
        assert!(host.handle_touch("up", 360, 400, h));
        // Positive: real tap (`down` + `up`) in content area
        assert!(host.handle_touch("down", 360, 400, h));
        assert!(host.handle_touch("up", 360, 400, h));
        // Negative: tapping empty left top bar does NOT close mini-program
        assert!(host.handle_touch("down", 60, host.capsule.rect.y + 10, h));
        assert!(host.is_active());
        // Positive: tapping WeChat top-right close `◉` closes mini-program
        assert!(host.handle_touch(
            "down",
            host.capsule.close_rect.x + host.capsule.close_rect.w / 2,
            host.capsule.close_rect.y + host.capsule.close_rect.h / 2,
            h
        ));
        assert!(!host.is_active());

        srv.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    /// Positive + Negative: Fullscreen Web Desktop (`session == "home"`) renders full `w × h`
    /// edge-to-edge (`bar_h = 0`), handles `host_call("list_apps")` + `host_call("delete_app")`,
    /// and strictly rejects path traversal (`../knowledge`) without deleting anything outside `ui/apps/`.
    #[test]
    fn diting_host_fullscreen_home_and_jailed_delete_app() {
        let dir = std::env::temp_dir().join(format!("baize-diting-home-rpc-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/home")).unwrap();
        fs::create_dir_all(dir.join("ui/apps/demo")).unwrap();
        fs::create_dir_all(dir.join("knowledge")).unwrap();
        fs::write(dir.join("ui/tokens.css"), ":root { --bg: #070a10; }").unwrap();
        fs::write(dir.join("ui/home/index.html"), "<html><title>桌面</title></html>").unwrap();
        fs::write(dir.join("ui/apps/demo/index.html"), "<html><title>示例 · baize</title></html>")
            .unwrap();
        fs::write(dir.join("knowledge/sacred.md"), "do not delete").unwrap();

        let sock = dir.join("diting-ui.sock");
        let shm_file = dir.join("home.raw");
        let listener = UnixListener::bind(&sock).unwrap();

        let (w, h) = (720usize, 1280usize);
        let fill_col: u32 = 0x0007_0A10;
        let shm_srv = shm_file.clone();

        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();

            // 1. Expect fullscreen `open` (`width == w`, `height == h`, `app_root` ends with `/ui`)
            r.read_line(&mut line).unwrap();
            let open_msg: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(open_msg["session"], "home");
            assert_eq!(open_msg["width"], w);
            assert_eq!(open_msg["height"], h);
            assert!(open_msg["app_root"].as_str().unwrap_or("").ends_with("/ui"));

            // Write fullscreen XRGB8888 frame
            let mut raw = Vec::with_capacity(w * h * 4);
            let px = fill_col.to_le_bytes();
            for _ in 0..(w * h) {
                raw.extend_from_slice(&px);
            }
            fs::write(&shm_srv, &raw).unwrap();

            writeln!(
                s,
                "{}",
                json!({
                    "event": "opened",
                    "session": "home",
                    "shm_path": shm_srv.to_string_lossy(),
                    "width": w,
                    "height": h,
                    "stride": w * 4,
                    "format": "xrgb8888"
                })
            )
            .unwrap();
            writeln!(
                s,
                "{}",
                json!({
                    "event": "frame_ready",
                    "session": "home",
                    "dirty": { "x": 0, "y": 0, "w": w, "h": h }
                })
            )
            .unwrap();
            // Send 3 host_calls: list_apps, malicious traversal delete_app, legitimate delete_app
            writeln!(
                s,
                "{}",
                json!({ "event": "host_call", "session": "home", "id": 1, "method": "list_apps", "params": {} })
            )
            .unwrap();
            writeln!(
                s,
                "{}",
                json!({ "event": "host_call", "session": "home", "id": 2, "method": "delete_app", "params": { "id": "../../knowledge" } })
            )
            .unwrap();
            writeln!(
                s,
                "{}",
                json!({ "event": "host_call", "session": "home", "id": 3, "method": "delete_app", "params": { "id": "demo" } })
            )
            .unwrap();
            s.flush().unwrap();

            let mut replies = Vec::new();
            for _ in 0..10 {
                line.clear();
                if r.read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                if let Ok(v) = serde_json::from_str::<Value>(&line)
                    && v.get("op").and_then(|o| o.as_str()) == Some("host_reply") {
                        replies.push(v);
                        if replies.len() == 3 {
                            break;
                        }
                    }
            }
            assert_eq!(replies.len(), 3);
            assert_eq!(replies[0]["id"], 1);
            assert_eq!(replies[0]["ok"], true);
            assert_eq!(replies[0]["result"]["apps"][0]["id"], "demo");
            assert_eq!(replies[0]["result"]["apps"][0]["title"], "示例");

            // Negative: path traversal MUST fail with ok=false
            assert_eq!(replies[1]["id"], 2);
            assert_eq!(replies[1]["ok"], false);

            // Positive: valid app delete MUST succeed and return empty apps list
            assert_eq!(replies[2]["id"], 3);
            assert_eq!(replies[2]["ok"], true);
            assert_eq!(replies[2]["result"]["apps"].as_array().unwrap().len(), 0);

            // Keep socket open until client finishes compositing and drops `host`.
            line.clear();
            let _ = r.read_line(&mut line);
        });

        let cfg = PhoneUiConfig::load(&dir);
        let mut host = DitingHost::new(sock.clone());
        assert!(host.poll(&dir, w, h, &cfg));
        assert!(host.is_active());
        assert!(host.is_fullscreen());

        for _ in 0..100 {
            host.poll(&dir, w, h, &cfg);
            if !dir.join("ui/apps/demo").exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        // Verify fullscreen blit painted top-left pixel (row 10, col 10) with ZERO Rust top bar!
        let mut pix = vec![0u32; w * h];
        let font = [[0u8; 8]; 128];
        host.composite(&mut pix, w, w, h, &font, &cfg, "12:00", true);
        assert_eq!(pix[10 * w + 10], fill_col);

        // Verify sacred knowledge survived traversal attempt while `demo` was deleted!
        assert!(dir.join("knowledge/sacred.md").is_file());
        assert!(!dir.join("ui/apps/demo").exists());

        drop(host);
        srv.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    /// Positive + Negative: QR offline app install (`BAIZEAPP1:`) installs valid app + rejects bad ID.
    #[test]
    fn qr_install_app_positive_and_negative() {
        let dir = std::env::temp_dir().join(format!("baize-qr-install-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/apps")).unwrap();

        // Point DITING_BIN at nonexistent path so host unit test exercises pure staging/parsing
        unsafe { std::env::set_var("DITING_BIN", "/nonexistent/diting-test-skip") };

        // Positive: valid base64 HTML payload ("<html><title>2048</title><body>hi</body></html>")
        let payload = "BAIZEAPP1:game2048:2048方块:PGh0bWw+PHRpdGxlPjIwNDg8L3RpdGxlPjxib2R5PmhpPC9ib2R5PjwvaHRtbD4=";
        assert!(is_app_install_qr(payload));
        let (id, title) = install_app_from_qr(&dir, payload).unwrap();
        assert_eq!(id, "game2048");
        assert_eq!(title, "2048方块");
        assert!(dir.join("ui/apps/game2048/index.html").is_file());
        assert!(dir.join("ui/apps/game2048/app.json").is_file());

        // Negative: path-traversal ID MUST be rejected
        let bad = "BAIZEAPP1:../escape:恶意:PGh0bWw+PC9odG1sPg==";
        assert!(install_app_from_qr(&dir, bad).is_err());
        assert!(!dir.join("ui/escape").exists());

        unsafe { std::env::remove_var("DITING_BIN") };
        let _ = fs::remove_dir_all(&dir);
    }

    /// Negative: JS timeout error from `diting` must immediately fall back to Safe Shell.
    #[test]
    fn diting_host_js_timeout_falls_back_to_safe_shell() {
        let dir = std::env::temp_dir().join(format!("baize-diting-host-err-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/apps/bad")).unwrap();
        fs::write(dir.join("ui/apps/bad/index.html"), "<script>while(1){}</script>").unwrap();

        let sock = dir.join("diting-ui.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let open_msg: Value = serde_json::from_str(&line).unwrap();
            writeln!(
                s,
                "{}",
                json!({
                    "event": "error",
                    "session": open_msg["session"],
                    "code": "js_timeout",
                    "message": "onclick exceeded 50ms limit"
                })
            )
            .unwrap();
            s.flush().unwrap();
        });

        let cfg = PhoneUiConfig::load(&dir);
        let mut host = DitingHost::new(sock.clone());
        host.open_app("bad", "异常页", &dir, 720, 1280, &cfg).unwrap();

        for _ in 0..80 {
            host.poll(&dir, 720, 1280, &cfg);
            if !host.is_active() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        srv.join().unwrap();
        assert!(!host.is_active());
        assert!(host.last_error().unwrap_or_default().contains("js_timeout"));

        let _ = fs::remove_dir_all(&dir);
    }

    /// Positive: `.open_app` signal file triggers immediate app launch & `.open_app` close signal exits cleanly.
    #[test]
    fn diting_host_poll_consumes_open_and_close_app_signals() {
        let dir = std::env::temp_dir().join(format!("baize-diting-sig-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/apps/demo")).unwrap();
        fs::write(dir.join("ui/apps/demo/index.html"), "<html><title>示例</title></html>").unwrap();

        let sock = dir.join("diting-ui.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let srv = std::thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let open_msg: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(open_msg["op"], "open");
            assert_eq!(open_msg["session"], "app-demo");
            line.clear();
            r.read_line(&mut line).unwrap();
            let close_msg: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(close_msg["op"], "close");
        });

        let cfg = PhoneUiConfig::load(&dir);
        let mut host = DitingHost::new(sock.clone());
        fs::write(dir.join("ui/.open_app"), r#"{"app":"demo","title":"示例"}"#).unwrap();
        assert!(host.poll(&dir, 720, 1280, &cfg));
        assert!(host.is_active());
        assert!(!dir.join("ui/.open_app").exists());

        fs::write(dir.join("ui/.open_app"), r#"{"close":true}"#).unwrap();
        assert!(host.poll(&dir, 720, 1280, &cfg));
        assert!(!host.is_active());

        srv.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    /// Positive + Negative: `dirty_rects` updates ONLY the disjoint dirty sub-rects (preserving
    /// untouched pixels in the gap between them) and safely clamps out-of-bounds/empty rects.
    #[test]
    fn dirty_rects_reads_only_disjoint_regions_and_clamps_oob() {
        let dir = std::env::temp_dir().join(format!("baize-dirty-rects-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let (w, h) = (160usize, 240usize);
        let shm = dir.join("frame.raw");
        let new_col: u32 = 0x0022_D3EE;
        let bg_col: u32 = 0x0011_2233;

        // Paint entire SHM file with `new_col`
        let mut raw = Vec::with_capacity(w * h * 4);
        let px = new_col.to_le_bytes();
        for _ in 0..(w * h) {
            raw.extend_from_slice(&px);
        }
        fs::write(&shm, &raw).unwrap();

        // Start destination buffer filled with `bg_col`
        let mut dst = vec![bg_col; w * h];

        // Positive: disjoint top HUD rect + bottom sprite rect; union would have overwritten (50, 100)
        let msg = json!({
            "event": "frame_ready",
            "dirty": { "x": 10, "y": 10, "w": 120, "h": 210 },
            "dirty_rects": [
                { "x": 10, "y": 10, "w": 20, "h": 15 },
                { "x": 100, "y": 190, "w": 30, "h": 30 },
                { "x": 9999, "y": 9999, "w": 50, "h": 50 },
                { "x": 0, "y": 0, "w": 0, "h": 20 }
            ]
        });
        let rects = parse_dirty_rects(&msg);
        assert_eq!(rects.len(), 4);
        read_shm_rects_into(&shm, w, h, w * 4, 0, &rects, &mut dst).unwrap();

        // Both valid dirty sub-rects updated from SHM
        assert_eq!(dst[15 * w + 15], new_col);
        assert_eq!(dst[200 * w + 115], new_col);
        // Untouched gap inside the bounding union MUST NOT be overwritten!
        assert_eq!(dst[100 * w + 50], bg_col);
        // Untouched corner outside all rects preserved
        assert_eq!(dst[0], bg_col);

        // Negative: empty dirty_rects falls back cleanly to legacy single `dirty` rect
        let legacy_msg = json!({
            "event": "frame_ready",
            "dirty": { "x": 0, "y": 0, "w": 4, "h": 4 },
            "dirty_rects": []
        });
        assert_eq!(parse_dirty_rects(&legacy_msg), vec![(0, 0, 4, 4)]);

        // Positive: persistent read-only mmap path matches dirty_rects identically
        let mut dst_mmap = vec![bg_col; w * h];
        let map = ShmMapping::open(&shm, w * h * 4).expect("mmap shm");
        assert!(map.matches(&shm, w * h * 4));
        map.copy_rects_into(w, h, w * 4, 0, &rects, &mut dst_mmap)
            .expect("mmap copy");
        assert_eq!(dst_mmap, dst);

        // Negative: undersized SHM file rejected safely by ShmMapping::open (no SIGBUS/UB)
        assert!(ShmMapping::open(&shm, w * h * 4 + 4096).is_err());
        assert!(ShmMapping::open(&dir.join("nonexistent.raw"), 64).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    /// Positive + Negative: WakePipe signals poll() immediately & drains cleanly;
    /// composite_clipped skips rows >= clip_bottom (IME occlusion fast path).
    #[test]
    fn wake_pipe_and_composite_clipped_behave_accurately() {
        let wp = WakePipe::new().expect("pipe");
        let mut pfd = libc::pollfd {
            fd: wp.read_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // Negative: idle pipe is not readable
        assert_eq!(unsafe { libc::poll(&mut pfd, 1, 0) }, 0);
        // Positive: notify makes pipe immediately readable, drain clears it
        wp.notify();
        assert_eq!(unsafe { libc::poll(&mut pfd, 1, 50) }, 1);
        wp.drain();
        assert_eq!(unsafe { libc::poll(&mut pfd, 1, 0) }, 0);

        // Positive: composite_clipped blits above clip_bottom and leaves rows at/below untouched
        let (w, h) = (120usize, 200usize);
        let mut host = DitingHost::new(PathBuf::from("/nonexistent.sock"));
        let bar_h = top_bar_height(w, h);
        let content_h = h - bar_h;
        {
            let mut st = host.shared.lock().unwrap();
            st.active = true;
            st.fullscreen = false;
            st.session = "app-jianmu".into();
            st.width = w;
            st.height = content_h;
            st.stride = w * 4;
            st.pixels = vec![0x0011_AA55; w * content_h];
            st.has_frame = true;
        }
        let sentinel = 0x00DE_ADBE;
        let mut pix = vec![sentinel; w * h];
        let font = [[0u8; 8]; 128];
        let cfg = PhoneUiConfig::load(Path::new("/nonexistent-baize-test"));
        let clip_y = bar_h + 40;
        host.composite_clipped(&mut pix, w, w, h, &font, &cfg, "12:00", true, Some(clip_y));
        assert_eq!(pix[(bar_h + 10) * w + 10], 0x0011_AA55);
        assert_eq!(pix[clip_y * w + 10], sentinel);
        assert_eq!(pix[(h - 1) * w + 10], sentinel);
    }

    /// Positive + Negative: Unified `web` + `tui` desktop apps discover, launch via `HostAction::OpenTuiApp`,
    /// reject missing binaries safely, and enforce `managed_bin` jail strictly inside `<home>/apps/bin/`.
    #[test]
    fn unified_web_and_tui_apps_discover_launch_and_jailed_uninstall() {
        let dir = std::env::temp_dir().join(format!("baize-tui-apps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/apps/sudoku")).unwrap();
        fs::create_dir_all(dir.join("ui/apps/claude")).unwrap();
        fs::create_dir_all(dir.join("ui/apps/broken")).unwrap();
        fs::create_dir_all(dir.join("ui/apps/evil")).unwrap();
        fs::create_dir_all(dir.join("apps/bin")).unwrap();

        let managed = dir.join("apps/bin/claude-demo");
        let sacred_outside = dir.join("sacred-system-bin");
        fs::write(&managed, "#!/bin/sh\necho claude\n").unwrap();
        fs::write(&sacred_outside, "do-not-delete").unwrap();

        fs::write(dir.join("ui/apps/sudoku/index.html"), "<html><title>数独</title></html>")
            .unwrap();
        fs::write(
            dir.join("ui/apps/claude/app.json"),
            json!({
                "name": "Claude Code",
                "kind": "tui",
                "exec": ["claude-demo", "--version"],
                "cwd": "/home",
                "icon": "claude",
                "managed_bin": managed.to_string_lossy(),
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            dir.join("ui/apps/broken/app.json"),
            json!({
                "name": "幽灵软件",
                "kind": "tui",
                "exec": ["/nonexistent/definitely-missing-bin"],
            })
            .to_string(),
        )
        .unwrap();
        fs::write(
            dir.join("ui/apps/evil/app.json"),
            json!({
                "name": "越界测试",
                "kind": "tui",
                "exec": ["claude-demo"],
                "managed_bin": sacred_outside.to_string_lossy(),
            })
            .to_string(),
        )
        .unwrap();

        // Positive 1: discover_apps unifies both web and tui apps with explicit `kind` & `icon`
        let apps = discover_apps(&dir);
        let sudoku = apps.iter().find(|a| a["id"] == "sudoku").expect("web app found");
        assert_eq!(sudoku["kind"], "web");
        assert_eq!(sudoku["title"], "数独");
        let claude = apps.iter().find(|a| a["id"] == "claude").expect("tui app found");
        assert_eq!(claude["kind"], "tui");
        assert_eq!(claude["title"], "Claude Code");
        assert_eq!(claude["icon"], "claude");

        // Positive 2: try_prepare_tui_app resolves bare binary from `<home>/apps/bin` into OpenTuiApp
        let act = try_prepare_tui_app("claude", "Claude Code", &dir)
            .expect("recognized as TUI")
            .expect("binary resolved");
        assert_eq!(
            act,
            HostAction::OpenTuiApp {
                id: "claude".into(),
                title: "Claude Code".into(),
                exec: vec![managed.to_string_lossy().into_owned(), "--version".into()],
                cwd: "/home".into(),
                env: Vec::new(),
            }
        );

        // Positive 3: `.open_app` signal for TUI app emits OpenTuiApp AND MUST NOT auto-reattach `home`!
        fs::create_dir_all(dir.join("ui/home")).unwrap();
        fs::write(dir.join("ui/home/index.html"), "<html><title>home</title></html>").unwrap();
        let sock = dir.join("tui-no-reattach.sock");
        let _listener = UnixListener::bind(&sock).unwrap();
        let cfg = PhoneUiConfig::load(&dir);
        let mut host = DitingHost::new(sock);
        fs::write(dir.join("ui/.open_app"), r#"{"app":"claude"}"#).unwrap();
        let (changed, acts) = host.poll_core(&dir, 720, 1280, &cfg, None, "12:00", "today", true);
        assert!(changed);
        assert_eq!(acts, vec![act]);
        assert!(
            !host.is_active(),
            "diting MUST stay closed after launching a TUI app (must not auto-reattach home)"
        );

        // Negative 1: missing TUI binary returns clean Err without crashing
        let missing = try_prepare_tui_app("broken", "幽灵软件", &dir).expect("recognized as TUI");
        assert!(missing.is_err());

        // Negative 2: jailed uninstall MUST NOT delete `managed_bin` outside `<home>/apps/bin/`
        delete_app_jailed(&dir, "evil").unwrap();
        assert!(!dir.join("ui/apps/evil").exists());
        assert!(
            sacred_outside.is_file(),
            "file outside <home>/apps/bin/ MUST survive uninstall"
        );

        // Positive 4: jailed uninstall DOES remove legitimate `managed_bin` inside `<home>/apps/bin/`
        delete_app_jailed(&dir, "claude").unwrap();
        assert!(!dir.join("ui/apps/claude").exists());
        assert!(!managed.exists(), "managed_bin inside <home>/apps/bin/ cleaned up");

        let _ = fs::remove_dir_all(&dir);
    }

    /// Positive + Negative: `ime_focus` arms system keyboard overlay, `send_text_input` / `send_key`
    /// forward wire ops, `ime_blur` disarms, and `clear_ime` force-dismisses locally.
    #[test]
    fn diting_host_ime_focus_text_input_key_and_blur() {
        let dir = std::env::temp_dir().join(format!("baize-diting-ime-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/apps/note")).unwrap();
        fs::write(dir.join("ui/apps/note/index.html"), "<html><input/></html>").unwrap();

        let sock = dir.join("diting-ui.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let open_msg: Value = serde_json::from_str(&line).unwrap();
            let sess = open_msg["session"].as_str().unwrap().to_string();

            // Emit ime_focus
            writeln!(
                s,
                "{}",
                json!({
                    "event": "ime_focus",
                    "session": sess,
                    "input_type": "text",
                    "value": ""
                })
            )
            .unwrap();
            s.flush().unwrap();

            // Expect text_input + key(Backspace) + text_input(submit:true)
            line.clear();
            r.read_line(&mut line).unwrap();
            let m1: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(m1["op"], "text_input");
            assert_eq!(m1["text"], "白泽");
            assert_eq!(m1["submit"], false);

            line.clear();
            r.read_line(&mut line).unwrap();
            let m2: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(m2["op"], "key");
            assert_eq!(m2["key"], "Backspace");

            line.clear();
            r.read_line(&mut line).unwrap();
            let m3: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(m3["op"], "text_input");
            assert_eq!(m3["submit"], true);

            // Emit ime_blur, verify host notifies page `ime_dismissed`, then wait for close
            writeln!(s, "{}", json!({ "event": "ime_blur", "session": sess })).unwrap();
            s.flush().unwrap();
            line.clear();
            r.read_line(&mut line).unwrap();
            let m4: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(m4["op"], "host_event");
            assert_eq!(m4["type"], "ime_dismissed");
            line.clear();
            let _ = r.read_line(&mut line);
        });

        let cfg = PhoneUiConfig::load(&dir);
        let mut host = DitingHost::new(sock.clone());
        host.open_app("note", "便签", &dir, 720, 1280, &cfg).unwrap();
        assert!(!host.ime_active());

        for _ in 0..80 {
            host.poll(&dir, 720, 1280, &cfg);
            if host.ime_active() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(host.ime_active());
        assert_eq!(host.ime_input_type(), "text");

        host.send_text_input("白泽", false);
        host.send_key("Backspace");
        host.send_text_input("", true);

        for _ in 0..80 {
            host.poll(&dir, 720, 1280, &cfg);
            if !host.ime_active() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(host.is_active());
        assert!(!host.ime_active(), "ime_blur must dismiss keyboard");
        host.notify_ime_hidden();

        // Negative: local clear_ime() dismisses keyboard immediately even without blur
        if let Ok(mut st) = host.shared.lock() {
            st.ime_active = true;
        }
        assert!(host.ime_active());
        host.clear_ime();
        assert!(!host.ime_active());
        host.close();

        srv.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    /// Positive + Negative: Hardware horizontal swipe on fullscreen Home emits `swipe_page`
    /// (with `touch cancel`), while vertical drags and Dock touches do NOT trigger swipe.
    #[test]
    fn home_horizontal_swipe_emits_swipe_page_and_ignores_vertical_or_dock() {
        let dir = std::env::temp_dir().join(format!("baize-diting-swipe-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/home")).unwrap();
        fs::write(dir.join("ui/home/index.html"), "<html><title>home</title></html>").unwrap();

        let sock = dir.join("diting-ui.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let (w, h) = (1080usize, 2340usize); // D14-exempt: test viewport basis

        let srv = std::thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
            let mut r = BufReader::new(s);
            let mut line = String::new();
            let mut swipe_deltas = Vec::new();
            while r.read_line(&mut line).unwrap_or(0) > 0 {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if v.get("op").and_then(|o| o.as_str()) == Some("host_event")
                        && v.get("type").and_then(|t| t.as_str()) == Some("swipe_page")
                        && let Some(d) = v["payload"]["delta"].as_i64() {
                            swipe_deltas.push(d);
                        }
                    if v.get("op").and_then(|o| o.as_str()) == Some("close") {
                        break;
                    }
                }
                line.clear();
            }
            swipe_deltas
        });

        let cfg = PhoneUiConfig::load(&dir);
        let mut host = DitingHost::new(sock.clone());
        assert!(host.poll(&dir, w, h, &cfg));
        assert!(host.is_fullscreen());

        // Positive 1: left swipe in center emits delta = +1
        assert!(host.handle_touch("down", 800, 900, h));
        assert!(host.handle_touch("move", 680, 910, h));
        assert!(host.handle_touch("up", 650, 912, h));

        // Positive 2: right swipe emits delta = -1
        assert!(host.handle_touch("down", 240, 900, h));
        assert!(host.handle_touch("move", 420, 905, h));
        assert!(host.handle_touch("up", 460, 905, h));

        // Negative 1: vertical drag must NOT emit swipe_page
        assert!(host.handle_touch("down", 540, 800, h));
        assert!(host.handle_touch("move", 550, 1100, h));
        assert!(host.handle_touch("up", 552, 1120, h));

        // Negative 2: horizontal drag inside bottom Dock (y = 2240) must NOT emit swipe_page
        assert!(host.handle_touch("down", 800, 2240, h));
        assert!(host.handle_touch("move", 400, 2240, h));
        assert!(host.handle_touch("up", 380, 2240, h));

        host.close();
        let deltas = srv.join().unwrap();
        assert_eq!(deltas, vec![1, -1]);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Positive + Negative: Flow mini-programs under `workflows/<id>/ui/index.html` are discovered,
    /// `flow_snapshot` reads real reports, and `toggle_research` safely renames `program.md` <-> `.off`.
    #[test]
    fn flow_mini_program_discovery_snapshot_and_research_toggle() {
        let dir = std::env::temp_dir().join(format!("baize-flow-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("workflows/morning-report/ui")).unwrap();
        fs::create_dir_all(dir.join("workflows/morning-report/output")).unwrap();
        fs::create_dir_all(dir.join("research/demo_topic/assets")).unwrap();
        fs::create_dir_all(dir.join("research/logs")).unwrap();

        fs::write(
            dir.join("workflows/morning-report/ui/index.html"),
            "<html><title>晨报</title></html>",
        )
        .unwrap();
        fs::write(
            dir.join("workflows/morning-report/output/晨报-2026年12月27日.md"),
            "# 晨报\n今日机身状态正常。",
        )
        .unwrap();
        fs::write(dir.join("research/demo_topic/program.md.off"), "# 样例研究\n").unwrap();
        fs::write(dir.join("research/logs/demo_topic.log"), "line1\nline2\n").unwrap();

        // Positive: Flow discovered and resolvable by `resolve_app_entry`
        let apps = discover_apps(&dir);
        let mr = apps
            .iter()
            .find(|a| a["id"] == "morning-report")
            .expect("morning-report flow discovered");
        assert_eq!(mr["kind"], "flow");
        assert_eq!(mr["title"], "晨报");
        assert!(resolve_app_entry(&dir, "morning-report").is_some());

        // Positive: flow_snapshot reads morning-report output and demo_topic paused state
        let snap_mr = flow_snapshot(&dir, "morning-report").unwrap();
        assert_eq!(snap_mr["reports"].as_array().unwrap().len(), 1);
        let snap_dj = flow_snapshot(&dir, "demo_topic").unwrap();
        assert_eq!(snap_dj["running"], false);
        assert_eq!(snap_dj["paused"], true);

        // Positive: toggle_research enables then pauses cleanly
        let r_on = toggle_research(&dir, "demo_topic", true).unwrap();
        assert_eq!(r_on["running"], true);
        assert!(dir.join("research/demo_topic/program.md").is_file());
        let r_off = toggle_research(&dir, "demo_topic", false).unwrap();
        assert_eq!(r_off["running"], false);
        assert!(dir.join("research/demo_topic/program.md.off").is_file());

        // Negative: invalid flow / path-traversal research name rejected
        assert!(flow_snapshot(&dir, "../etc").is_err());
        assert!(toggle_research(&dir, "../etc", true).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    /// Positive: fresh device with missing `/home/ui/home/index.html` auto-seeds the modern
    /// Web Desktop and attaches `"home"` directly without falling back to any legacy grid.
    #[test]
    fn diting_host_auto_seeds_default_home_when_missing() {
        let dir = std::env::temp_dir().join(format!("baize-autoseed-home-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(!dir.join("ui/home/index.html").exists());

        let sock = dir.join("diting-ui.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let srv = std::thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
            let mut r = BufReader::new(s);
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            serde_json::from_str::<Value>(&line).unwrap()
        });

        let mut ps = PhoneShellRuntime::new(dir.clone(), dir.join("missing.sock"));
        let mut host = DitingHost::new(sock.clone());
        let (changed, _) = host.poll_with_host(&mut ps, "08:30", "12月29日", true, 720, 1280);
        assert!(changed);
        assert!(dir.join("ui/home/index.html").is_file());
        let seeded = fs::read_to_string(dir.join("ui/home/index.html")).unwrap();
        assert!(seeded.contains("<!DOCTYPE html>"));
        assert!(!seeded.contains("openSafeShell"));

        let open_msg = srv.join().unwrap();
        assert_eq!(open_msg["op"], "open");
        assert_eq!(open_msg["session"], "home");

        host.close();
        let _ = fs::remove_dir_all(&dir);
    }

    /// Positive + Negative: fullscreen `home` requests `dmabuf: true, double_buffer: true`,
    /// receives 2 `SCM_RIGHTS` fds with `opened`, switches active slots `0 -> 1` on `frame_ready`
    /// with zero per-frame copy, and copies exact slot pixels on demand for overlays/dumps.
    #[test]
    fn diting_host_dmabuf_opened_and_slot_switch_zero_copy() {
        let dir = std::env::temp_dir().join(format!("baize-dmabuf-host-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/home")).unwrap();
        fs::write(dir.join("ui/home/index.html"), "<html><title>home</title></html>").unwrap();

        let w = 8usize;
        let h = 4usize;
        let stride = w * 4;
        let slot0_path = dir.join("dmabuf0.raw");
        let slot1_path = dir.join("dmabuf1.raw");
        let mut raw0 = Vec::with_capacity(stride * h);
        let mut raw1 = Vec::with_capacity(stride * h);
        for _ in 0..(w * h) {
            raw0.extend_from_slice(&0x00FF_0000u32.to_le_bytes()); // red
            raw1.extend_from_slice(&0x0000_00FFu32.to_le_bytes()); // blue
        }
        fs::write(&slot0_path, &raw0).unwrap();
        fs::write(&slot1_path, &raw1).unwrap();

        let sock = dir.join("diting-ui.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let s0_c = slot0_path.clone();
        let s1_c = slot1_path.clone();

        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let open_msg: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(open_msg["op"], "open");
            assert_eq!(open_msg["dmabuf"], true);
            assert_eq!(open_msg["double_buffer"], true);

            let f0 = std::fs::File::open(&s0_c).unwrap();
            let f1 = std::fs::File::open(&s1_c).unwrap();
            let opened = format!(
                "{}\n",
                json!({
                    "event": "opened",
                    "session": "home",
                    "width": w,
                    "height": h,
                    "stride": stride,
                    "format": "xrgb8888",
                    "slots": 2,
                    "dmabuf": { "fourcc": "XR24", "modifier": 0, "stride": stride, "slots": 2 }
                })
            );
            crate::diting_ipc::send_bytes_with_fds(
                s.as_raw_fd(),
                opened.as_bytes(),
                &[f0.as_raw_fd(), f1.as_raw_fd()],
            )
            .unwrap();
            writeln!(
                s,
                "{}",
                json!({ "event": "frame_ready", "session": "home", "seq": 1, "slot": 0, "render_ms": 2 })
            )
            .unwrap();
            s.flush().unwrap();
            std::thread::sleep(Duration::from_millis(80));
            writeln!(
                s,
                "{}",
                json!({ "event": "frame_ready", "session": "home", "seq": 2, "slot": 1, "render_ms": 1 })
            )
            .unwrap();
            s.flush().unwrap();
            std::thread::sleep(Duration::from_millis(120));
        });

        let mut ps = PhoneShellRuntime::new(dir.clone(), dir.join("missing.sock"));
        let mut host = DitingHost::new(sock.clone());
        let (changed, _) = host.poll_with_host(&mut ps, "09:00", "12月29日", true, w, h);
        assert!(changed);

        // Wait for slot 0 frame_ready
        let mut seen_slot0 = false;
        for _ in 0..50 {
            let mut out = vec![0u32; w * h];
            if host.copy_active_dmabuf_to(&mut out, w, w, h) && out[0] == 0x00FF_0000 {
                seen_slot0 = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(seen_slot0, "expected red slot 0 frame");
        assert!(host.shared.lock().unwrap().pending_dmabuf.is_some());

        // Wait for slot 1 switch (zero CPU copy in reader_loop, reads blue on demand)
        let mut seen_slot1 = false;
        for _ in 0..80 {
            let mut out = vec![0u32; w * h];
            if host.copy_active_dmabuf_to(&mut out, w, w, h) && out[0] == 0x0000_00FF {
                seen_slot1 = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(seen_slot1, "expected blue slot 1 frame");
        assert!(host.shared.lock().unwrap().pixels.is_empty());

        host.close();
        srv.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn diting_host_injects_display_scale_and_converts_ime_height_to_css_px() {
        let dir = std::env::temp_dir().join(format!(
            "baize-diting-scale-ime-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/home")).unwrap();
        fs::write(dir.join("ui/home/index.html"), "<html><body>ok</body></html>").unwrap();
        let sock = dir.join("diting-ui.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        let srv = std::thread::spawn(move || {
            let mut captured = Vec::new();
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream);
                let mut lines = Vec::new();
                for _ in 0..2 {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        break;
                    }
                    lines.push(serde_json::from_str::<Value>(&line).unwrap());
                }
                captured.push(lines);
            }
            captured
        });

        let cfg = PhoneUiConfig::load(&dir);
        let mut host = DitingHost::new(sock.clone());

        // 1. 720p portrait phone: scale=0.6667, phys keyboard 500px -> css 750px
        host.open_surface(
            "home",
            "baize",
            &dir.join("ui/home/index.html"),
            &dir.join("ui"),
            &dir.join("ui/home/state.json"),
            720,
            1280,
            &cfg,
        )
        .unwrap();
        host.notify_ime_shown(500);
        host.close();

        // 2. 2K portrait phone (1440x3120): scale=1.3333, phys keyboard 800px -> css 600px
        host.open_surface(
            "home",
            "baize",
            &dir.join("ui/home/index.html"),
            &dir.join("ui"),
            &dir.join("ui/home/state.json"),
            1440,
            3120,
            &cfg,
        )
        .unwrap();
        host.notify_ime_shown(800);
        host.close();

        let captured = srv.join().unwrap();
        assert_eq!(captured.len(), 2);

        let open720 = &captured[0][0];
        let p720 = open720["preload_js"].as_str().unwrap();
        assert!(p720.contains("\"scale\":0.6667"), "preload720={p720}");
        assert!(p720.contains("\"cssWidth\":1080"), "preload720={p720}");
        let ime720 = &captured[0][1];
        assert_eq!(ime720["op"], "host_event");
        assert_eq!(ime720["type"], "ime_shown");
        assert_eq!(ime720["payload"]["height"], 750);
        assert_eq!(ime720["payload"]["physical_height"], 500);

        let open2k = &captured[1][0];
        let p2k = open2k["preload_js"].as_str().unwrap();
        assert!(p2k.contains("\"scale\":1.3333"), "preload2k={p2k}");
        assert!(p2k.contains("\"cssWidth\":1080"), "preload2k={p2k}");
        let ime2k = &captured[1][1];
        assert_eq!(ime2k["payload"]["height"], 600);
        assert_eq!(ime2k["payload"]["physical_height"], 800);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn diting_host_forwards_multikey_repeat_keyup_mouse_and_wheel_without_swallow() {
        let dir = std::env::temp_dir().join(format!("baize-input-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/apps/game")).unwrap();
        fs::write(dir.join("ui/apps/game/index.html"), "<html></html>").unwrap();
        let sock = dir.join("diting-ui.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        let srv = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut br = BufReader::new(stream);
            let mut msgs = Vec::new();
            let mut line = String::new();
            while br.read_line(&mut line).unwrap_or(0) > 0 {
                if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                    let is_close = v.get("op").and_then(|o| o.as_str()) == Some("close");
                    msgs.push(v);
                    if is_close {
                        break;
                    }
                }
                line.clear();
            }
            msgs
        });

        let mut host = DitingHost::new(sock.clone());
        let cfg = PhoneUiConfig::default();
        host.open_surface(
            "app-game",
            "Game",
            &dir.join("ui/apps/game/index.html"),
            &dir.join("ui/apps/game"),
            &dir.join("ui/apps/game/state.json"),
            1080,
            2340,
            &cfg,
        )
        .unwrap();
        let bar_h = top_bar_height(1080, 2340);

        // Concurrent W + D hold, Shift+ArrowRight repeat, W keyup, continuous mousemove, wheel
        host.send_key_event("down", "w", Some("KeyW"), Some("w"), 0, false);
        host.send_key_event("down", "d", Some("KeyD"), Some("d"), 0, false);
        host.send_key_event("down", "ArrowRight", Some("ArrowRight"), None, 1, true);
        host.send_key_event("up", "w", Some("KeyW"), None, 0, false);
        host.send_mouse_event("move", 320, bar_h + 200, 2340, None, 1, 0, 0);
        host.send_wheel(320, bar_h + 200, 2340, 0.0, 120.0);
        host.close();

        let msgs = srv.join().unwrap();
        assert_eq!(msgs[1]["op"], "key");
        assert_eq!(msgs[1]["phase"], "down");
        assert_eq!(msgs[1]["key"], "w");
        assert_eq!(msgs[1]["code"], "KeyW");
        assert_eq!(msgs[1]["repeat"], false);

        assert_eq!(msgs[2]["phase"], "down");
        assert_eq!(msgs[2]["key"], "d");

        assert_eq!(msgs[3]["key"], "ArrowRight");
        assert_eq!(msgs[3]["modifiers"], 1);
        assert_eq!(msgs[3]["repeat"], true);

        assert_eq!(msgs[4]["phase"], "up");
        assert_eq!(msgs[4]["key"], "w");

        assert_eq!(msgs[5]["op"], "mouse");
        assert_eq!(msgs[5]["phase"], "move");
        assert_eq!(msgs[5]["x"], 320);
        assert_eq!(msgs[5]["y"], 200);
        assert_eq!(msgs[5]["buttons"], 1);

        assert_eq!(msgs[6]["op"], "wheel");
        assert_eq!(msgs[6]["dy"], 120.0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn diting_host_audio_open_memfd_spsc_and_audio_block_b64_and_close_end_to_end() {
        use crate::web_audio::{
            decode_pcm_f32_b64, generate_sine_block, AudioSink, MemfdRingHeader, WebAudioHost,
            MEMFD_RING_HEADER_BYTES, RING_CAP_SAMPLES, WEB_AUDIO_BLOCK_SAMPLES,
        };
        use std::os::fd::AsRawFd;
        use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

        struct CountingSink {
            blocks: Arc<AtomicU64>,
            max_delta: Arc<AtomicU32>,
            last_l: f32,
        }
        impl AudioSink for CountingSink {
            fn write_block(&mut self, interleaved_f32: &[f32]) -> Result<(), String> {
                for f in 0..(interleaved_f32.len() / 2) {
                    let l = interleaved_f32[f * 2];
                    let d = (l - self.last_l).abs();
                    let cur = f32::from_bits(self.max_delta.load(Ordering::Relaxed));
                    if d > cur {
                        self.max_delta.store(d.to_bits(), Ordering::Relaxed);
                    }
                    self.last_l = l;
                }
                self.blocks.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
        }

        // Negative test: malformed base64 must fail cleanly
        let mut bad_out = Vec::new();
        assert!(decode_pcm_f32_b64("!!!not-b64!!!", &mut bad_out).is_err());

        let dir = std::env::temp_dir().join(format!("baize-audio-ipc-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/apps/game")).unwrap();
        fs::write(dir.join("ui/apps/game/index.html"), "<html></html>").unwrap();
        let sock = dir.join("diting-ui.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        // Create shared ring file following WEB-AUDIO-CONTRACT.md §2.1
        let shm_path = dir.join("audio-ring.bin");
        let ring_bytes = MEMFD_RING_HEADER_BYTES + RING_CAP_SAMPLES * std::mem::size_of::<f32>();
        let shm_file = fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(true)
            .open(&shm_path)
            .unwrap();
        shm_file.set_len(ring_bytes as u64).unwrap();
        let map_ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                ring_bytes,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                shm_file.as_raw_fd(),
                0,
            )
        };
        assert_ne!(map_ptr, libc::MAP_FAILED);
        unsafe {
            let hdr = &mut *(map_ptr as *mut MemfdRingHeader);
            hdr.head.store(0, Ordering::Relaxed);
            hdr.tail.store(0, Ordering::Relaxed);
            hdr.cap_samples = RING_CAP_SAMPLES as u32;
            hdr.flags.store(0, Ordering::Relaxed);
        }

        let blocks = Arc::new(AtomicU64::new(0));
        let max_delta = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let web_audio = Arc::new(WebAudioHost::start_with_sink(
            CountingSink {
                blocks: Arc::clone(&blocks),
                max_delta: Arc::clone(&max_delta),
                last_l: 0.0,
            },
            false,
        ));

        let shm_fd = shm_file.as_raw_fd();
        let map_addr = map_ptr as usize;
        let srv = std::thread::spawn(move || {
            let map_ptr = map_addr as *mut libc::c_void;
            let (mut stream, _) = listener.accept().unwrap();
            let mut br = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            br.read_line(&mut first).unwrap();

            // 1. Send audio_open with SCM_RIGHTS shared ring fd
            let open_msg = b"{\"event\":\"audio_open\",\"session\":\"app-game\",\"transport\":\"memfd_spsc\",\"background_policy\":\"duck\"}\n";
            crate::diting_ipc::send_bytes_with_fds(stream.as_raw_fd(), open_msg, &[shm_fd]).unwrap();

            // Write 4 × 20ms sine blocks into the shared memfd ring (zero-copy producer)
            let mut phase = 0.0f64;
            let mut block = vec![0.0f32; WEB_AUDIO_BLOCK_SAMPLES];
            for _ in 0..4 {
                generate_sine_block(440.0, 0.5, &mut phase, &mut block);
                unsafe {
                    let hdr = &*(map_ptr as *const MemfdRingHeader);
                    let data = std::slice::from_raw_parts_mut(
                        (map_ptr as *mut u8).add(MEMFD_RING_HEADER_BYTES) as *mut f32,
                        RING_CAP_SAMPLES,
                    );
                    let mask = RING_CAP_SAMPLES - 1;
                    loop {
                        let h = hdr.head.load(Ordering::Acquire);
                        let t = hdr.tail.load(Ordering::Relaxed);
                        let free = RING_CAP_SAMPLES.saturating_sub(t.wrapping_sub(h) as usize);
                        if free >= WEB_AUDIO_BLOCK_SAMPLES {
                            let start = (t as usize) & mask;
                            let first_n = WEB_AUDIO_BLOCK_SAMPLES.min(RING_CAP_SAMPLES - start);
                            data[start..start + first_n].copy_from_slice(&block[..first_n]);
                            if WEB_AUDIO_BLOCK_SAMPLES > first_n {
                                data[..WEB_AUDIO_BLOCK_SAMPLES - first_n]
                                    .copy_from_slice(&block[first_n..]);
                            }
                            hdr.tail
                                .store(t.wrapping_add(WEB_AUDIO_BLOCK_SAMPLES as u32), Ordering::Release);
                            break;
                        }
                        std::thread::yield_now();
                    }
                }
            }
            // Wait briefly for consumer to drain memfd ring
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_secs(1) {
                let pending = unsafe {
                    let hdr = &*(map_ptr as *const MemfdRingHeader);
                    hdr.tail.load(Ordering::Acquire).wrapping_sub(hdr.head.load(Ordering::Acquire))
                };
                if pending == 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }

            // 2. Send audio_close and verify clean reclaim
            stream
                .write_all(b"{\"event\":\"audio_close\",\"session\":\"app-game\"}\n")
                .unwrap();
            stream.flush().unwrap();

            // Wait for host.close()
            let mut rest = String::new();
            let _ = br.read_line(&mut rest);
        });

        let mut host = DitingHost::with_web_audio(sock.clone(), Arc::clone(&web_audio));
        let cfg = PhoneUiConfig::default();
        host.open_surface(
            "app-game",
            "Game",
            &dir.join("ui/apps/game/index.html"),
            &dir.join("ui/apps/game"),
            &dir.join("state.json"),
            1080,
            2340,
            &cfg,
        )
        .unwrap();

        let wait_t0 = Instant::now();
        while blocks.load(Ordering::Relaxed) < 4 && wait_t0.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            blocks.load(Ordering::Relaxed) >= 4,
            "expected >=4 mixed memfd_spsc blocks, got {}",
            blocks.load(Ordering::Relaxed)
        );
        let worst = f32::from_bits(max_delta.load(Ordering::Relaxed));
        assert!(worst < 0.12, "memfd_spsc pop detected: worst_delta={worst}");

        // Wait for audio_close to reclaim session slot
        let close_t0 = Instant::now();
        while web_audio.metrics().active_sessions > 0
            && close_t0.elapsed() < Duration::from_secs(2)
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(web_audio.metrics().active_sessions, 0);

        host.close();
        srv.join().unwrap();
        unsafe { libc::munmap(map_ptr, ring_bytes) };
        drop(shm_file);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn diting_host_fullscreen_landscape_game_dmabuf_multitouch_and_edge_exit() {
        let dir = std::env::temp_dir().join(format!("baize-3d-p0-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let app_dir = dir.join("ui/apps/moba3d");
        fs::create_dir_all(&app_dir).unwrap();
        fs::write(app_dir.join("index.html"), "<html></html>").unwrap();

        // Negative: missing app.json -> portrait, non-fullscreen
        let def = crate::apps_host::parse_app_display_mode(&app_dir);
        assert!(!def.fullscreen && !def.landscape);

        // Negative: invalid orientation -> landscape=false
        fs::write(app_dir.join("app.json"), r#"{"orientation":"diagonal"}"#).unwrap();
        let bad = crate::apps_host::parse_app_display_mode(&app_dir);
        assert!(!bad.fullscreen && !bad.landscape);

        // Positive: landscape orientation enables both landscape and fullscreen DMA-BUF
        fs::write(
            app_dir.join("app.json"),
            r#"{"schema":"baize.app.v1","id":"moba3d","orientation":"landscape"}"#,
        )
        .unwrap();
        let ok = crate::apps_host::parse_app_display_mode(&app_dir);
        assert!(ok.fullscreen && ok.landscape);

        let sock = dir.join("diting-ui.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let srv = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut br = BufReader::new(stream);
            let mut msgs = Vec::new();
            let mut line = String::new();
            while br.read_line(&mut line).unwrap_or(0) > 0 {
                if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                    let is_close = v.get("op").and_then(|o| o.as_str()) == Some("close");
                    msgs.push(v);
                    if is_close {
                        break;
                    }
                }
                line.clear();
            }
            msgs
        });

        let mut host = DitingHost::new(sock.clone());
        let cfg = PhoneUiConfig::default();
        host.open_app("moba3d", "MOBA 3D", &dir, 1080, 2340, &cfg).unwrap();

        // Simultaneous multi-touch: slot 0 (left joystick) + slot 1 (right skill tap)
        host.handle_touch_slot(0, "down", 200, 300, 1080, 2340);
        host.handle_touch_slot(1, "down", 180, 2000, 1080, 2340);
        host.handle_touch_slot(1, "up", 180, 2000, 1080, 2340);
        // Lifting slot 1 must NOT drop slot 0's subsequent drag!
        host.handle_touch_slot(0, "move", 250, 360, 1080, 2340);
        host.handle_touch_slot(0, "up", 250, 360, 1080, 2340);

        // Edge-swipe exit from top edge (y=10 -> y=160 in landscape) must close app cleanly
        host.handle_touch_slot(0, "down", 500, 10, 1080, 2340);
        host.handle_touch_slot(0, "move", 500, 160, 1080, 2340);
        assert!(!host.is_active(), "edge-swipe exit must close fullscreen game app");
        assert!(host.return_to_home_pending);

        let msgs = srv.join().unwrap();
        // Verify landscape open dimensions & dmabuf=true
        assert_eq!(msgs[0]["op"], "open");
        assert_eq!(msgs[0]["width"], 2340);
        assert_eq!(msgs[0]["height"], 1080);
        assert_eq!(msgs[0]["dmabuf"], true);

        // Verify slot 0 down transposed: (x=200, y=300) -> (lx=300, ly=1079-200=879)
        assert_eq!(msgs[1]["op"], "touch");
        assert_eq!(msgs[1]["id"], 0);
        assert_eq!(msgs[1]["x"], 300);
        assert_eq!(msgs[1]["y"], 879);

        // Verify slot 1 down/up forwarded independently
        assert_eq!(msgs[2]["id"], 1);
        assert_eq!(msgs[2]["phase"], "down");
        assert_eq!(msgs[2]["x"], 2000);
        assert_eq!(msgs[2]["y"], 899);
        assert_eq!(msgs[3]["id"], 1);
        assert_eq!(msgs[3]["phase"], "up");

        // Verify slot 0 move still arrived after slot 1 lifted
        assert_eq!(msgs[4]["id"], 0);
        assert_eq!(msgs[4]["phase"], "move");
        assert_eq!(msgs[4]["x"], 360);
        assert_eq!(msgs[4]["y"], 829);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dmabuf_release_held_slots_protocol_and_landscape_composite_rot90() {
        let (tx, rx) = UnixStream::pair().unwrap();
        let mut host = DitingHost::new(PathBuf::from("/tmp/unused-slot-rel.sock"));
        host.writer = Some(tx);
        if let Ok(mut st) = host.shared.lock() {
            st.active = true;
            st.fullscreen = true;
            st.landscape = true;
            st.dmabuf_active = true;
            st.session = "app-moba-3d".into();
            st.held_slots_mask = (1 << 0) | (1 << 1);
        }
        // Negative: CPU-mapped fallback (!dmabuf_scanout_synced) clears local mask without sending frame_released
        host.release_held_slots_except(0);
        assert_eq!(host.shared.lock().unwrap().held_slots_mask, 0);

        // Positive: Zero-copy DRM scanout (dmabuf_scanout_synced) emits exact frame_released ops
        host.dmabuf_scanout_synced = true;
        host.shared.lock().unwrap().held_slots_mask = (1 << 0) | (1 << 1);
        host.release_held_slots_except(1 << 1);
        assert_eq!(host.shared.lock().unwrap().held_slots_mask, 1 << 1);
        host.set_screen_blanked(true);
        assert_eq!(host.shared.lock().unwrap().held_slots_mask, 0);
        host.writer = None;

        let br = BufReader::new(rx);
        let rels: Vec<Value> = br
            .lines()
            .map(|l| serde_json::from_str::<Value>(&l.unwrap()).unwrap())
            .filter(|v| v.get("op").and_then(|o| o.as_str()) == Some("frame_released"))
            .collect();
        assert_eq!(rels.len(), 2);
        assert_eq!(rels[0]["session"], "app-moba-3d");
        assert_eq!(rels[0]["slot"], 0);
        assert_eq!(rels[1]["slot"], 1);
    }

    #[test]
    fn diting_host_scaled_landscape_game_scales_surface_and_touch_coords() {
        let dir = std::env::temp_dir().join(format!("baize-3d-scaled-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let app_dir = dir.join("ui/apps/moba3d");
        fs::create_dir_all(&app_dir).unwrap();
        fs::write(app_dir.join("index.html"), "<html></html>").unwrap();
        fs::write(
            app_dir.join("app.json"),
            r#"{"schema":"baize.app.v1","id":"moba3d","orientation":"landscape","render_scale":0.43}"#,
        )
        .unwrap();

        let sock = dir.join("diting-ui.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let srv = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut br = BufReader::new(stream);
            let mut msgs = Vec::new();
            let mut line = String::new();
            while br.read_line(&mut line).unwrap_or(0) > 0 {
                if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                    let is_close = v.get("op").and_then(|o| o.as_str()) == Some("close");
                    msgs.push(v);
                    if is_close {
                        break;
                    }
                }
                line.clear();
            }
            msgs
        });

        let mut host = DitingHost::new(sock.clone());
        let cfg = PhoneUiConfig::default();
        host.open_app("moba3d", "MOBA 3D", &dir, 1080, 2340, &cfg).unwrap();

        // Tap portrait (x=200, y=1170) -> landscape unscaled (lx=1170, ly=879)
        // Scaled to 1006x464: tx = 1170 * 1006 / 2340 = 503, ty = 879 * 464 / 1080 = 377
        host.handle_touch_slot(0, "down", 200, 1170, 1080, 2340);
        host.handle_touch_slot(0, "up", 200, 1170, 1080, 2340);
        host.close();

        let msgs = srv.join().unwrap();
        assert_eq!(msgs[0]["op"], "open");
        assert_eq!(msgs[0]["width"], 1006);
        assert_eq!(msgs[0]["height"], 464);
        assert_eq!(msgs[1]["op"], "touch");
        assert_eq!(msgs[1]["x"], 503);
        assert_eq!(msgs[1]["y"], 377);
        assert_eq!(msgs[2]["phase"], "up");
        assert_eq!(msgs[2]["x"], 503);
        assert_eq!(msgs[2]["y"], 377);

        let _ = fs::remove_dir_all(&dir);
    }
}
