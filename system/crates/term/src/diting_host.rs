//! `baize` → `diting` UI Compositor Host (`docs/DITING-UI-CONTRACT.md` + M3 Web Desktop).
//!
//! `aginx-term` permanently retains DRM Master, `/dev/input/*`, the WeChat-style Mini-Program
//! Top Bar (`clock + net` on punch-hole-safe left, centered title for mini-programs, floating
//! `• ● • | ◉` capsule on top-right) for sandboxed surfaces, and Safe Shell fallback.
//!
//! Two surface modes:
//! - **Fullscreen Web Desktop (`session == "home"`)**: renders `/home/ui/home/index.html`
//!   edge-to-edge (full panel, `bar_h = 0`, `app_root = /home/ui` so `../tokens.css` loads
//!   inside the sandbox). `aginx-term` injects `window.baize` via `preload_js`, serves
//!   controlled RPC calls, handles hardware-level horizontal page swipes (`swipe_page`), and
//!   pushes `sys_update` / `apps_changed` events on state change (0% idle CPU).
//! - **Sandboxed Mini-App / Flow (`session == "app-<id>"`)**: renders
//!   `/home/ui/apps/<id>/index.html` or `/home/workflows/<id>/ui/index.html` below the
//!   host-owned WeChat mini-program top bar (`◉` always closes cleanly back to Desktop).

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use baize_common::{is_valid_app_id, send_agent_prompt};

use crate::apps_host::{
    delete_app_jailed, discover_apps, flow_snapshot, resolve_app_entry, toggle_research,
    try_prepare_tui_app,
};
use crate::fill_rect;
use crate::phone_ui::{
    fill_circle_aa, fill_glass_rect, ui_measure, ui_text, ui_text_centered, PhoneShellRuntime,
    PhoneUiConfig, Rect,
};

pub const DEFAULT_DITING_UI_SOCKET: &str = "/run/diting-ui.sock";

/// Injected via `open.preload_js` before page scripts run; wraps `diting`'s generic
/// `window.__ditingHost` bridge into `baize`'s ergonomic `window.baize` API.
pub const BAIZE_PRELOAD_JS: &str = r#"(function(){
  if (!window.__ditingHost || window.baize) return;
  var h = window.__ditingHost;
  var _evListeners = [];
  var _preEl = null;
  var _preText = "";
  function _applyImeComposition(p) {
    var el = document.activeElement;
    if (!el || (el.tagName !== "INPUT" && el.tagName !== "TEXTAREA")) {
      _preEl = null;
      _preText = "";
      return;
    }
    if (_preEl !== el) {
      _preEl = el;
      _preText = "";
    }
    var v = String(el.value || "");
    if (_preText && v.length >= _preText.length && v.slice(v.length - _preText.length) === _preText) {
      v = v.slice(0, v.length - _preText.length);
    }
    var commit = (p && typeof p.commit === "string") ? p.commit : "";
    var pre = (p && typeof p.preedit === "string") ? p.preedit : "";
    var next = v + commit + pre;
    el.value = next;
    _preText = pre;
    if (el.setSelectionRange) {
      try { el.setSelectionRange(next.length, next.length); } catch (e) {}
    }
    try { el.dispatchEvent(new Event("input", { bubbles: true })); } catch (e) {}
  }
  if (h.onEvent) {
    h.onEvent(function(type, payload) {
      if (type === "ime_composition") {
        _applyImeComposition(payload);
        return;
      }
      if (type === "ime_dismissed" && _preText) {
        _applyImeComposition({ commit: "", preedit: "" });
      }
      for (var i = 0; i < _evListeners.length; i++) {
        try { _evListeners[i](type, payload); } catch (e) {}
      }
    });
  }
  window.baize = {
    theme: h.theme,
    toast: function(m){ if (h.toast) h.toast(String(m)); },
    close: function(){ if (h.close) h.close(); },
    onEvent: function(cb){ if (typeof cb === "function") _evListeners.push(cb); },
    sys: function(){ return h.call("sys", {}); },
    listApps: function(){ return h.call("list_apps", {}); },
    openApp: function(id, title){ return h.call("open_app", { id: String(id || ""), title: title ? String(title) : "" }); },
    deleteApp: function(id){ return h.call("delete_app", { id: String(id || "") }); },
    ask: function(prompt){ return h.call("ask", { prompt: String(prompt || "") }); },
    dismissReply: function(){ return h.call("dismiss_reply", {}); },
    voiceHold: function(active){ return h.call("voice_hold", { active: !!active }); },
    toggleDictation: function(){ return h.call("toggle_dictation", {}); },
    dismissIme: function(){ return h.call("dismiss_ime", {}); },
    scanInstall: function(){ return h.call("scan_install", {}); },
    openSafeShell: function(){ return h.call("open_safe_shell", {}); },
    storage: {
      get: function(k){ return h.call("storage_get", { key: String(k || "") }).then(function(r){ return r ? r.value : null; }); },
      set: function(k, v){ return h.call("storage_set", { key: String(k || ""), value: v }); }
    },
    jianmuOverview: function(){ return h.call("jianmu_overview", {}); },
    jianmuMyCard: function(){ return h.call("jianmu_my_card", {}); },
    jianmuQrState: function(){ return h.call("jianmu_qr_state", {}); },
    jianmuChannelCode: function(channelId, startLogin){ return h.call("jianmu_channel_code", { channel_id: String(channelId || "weixin"), start_login: !!startLogin }); },
    jianmuSetPeerMode: function(id, mode){ return h.call("jianmu_set_peer_mode", { id: String(id || ""), mode: String(mode || "agent_proxy") }); },
    jianmuMessages: function(threadId, limit){ return h.call("jianmu_messages", { thread_id: String(threadId || ""), limit: limit || 80 }); },
    jianmuSend: function(threadId, text, mediaPath, kind){ return h.call("jianmu_send", { thread_id: String(threadId || ""), text: String(text || ""), media_path: mediaPath ? String(mediaPath) : "", kind: kind ? String(kind) : "" }); },
    jianmuWeixinLogin: function(){ return h.call("jianmu_weixin_login", {}); },
    jianmuSetAutoReply: function(enabled){ return h.call("jianmu_set_auto_reply", { enabled: !!enabled }); },
    jianmuSetContact: function(uid, alias, mode, note, channelId){ return h.call("jianmu_set_contact", { uid: String(uid || ""), alias: String(alias || ""), mode: String(mode || "direct"), note: String(note || ""), channel_id: String(channelId || "weixin") }); },
    jianmuRemoveContact: function(uid, channelId){ return h.call("jianmu_remove_contact", { uid: String(uid || ""), channel_id: String(channelId || "weixin") }); },
    jianmuMarkRead: function(threadId){ return h.call("jianmu_mark_read", { thread_id: String(threadId || "") }); },
    jianmuSetProfile: function(nickname, notifySound){ return h.call("jianmu_set_profile", { nickname: nickname === undefined ? null : String(nickname), notify_sound: notifySound === undefined ? null : !!notifySound }); },
    jianmuDraftReply: function(threadId){ return h.call("jianmu_draft_reply", { thread_id: String(threadId || "") }); },
    jianmuAddPeer: function(name, uri, mode, note){ return h.call("jianmu_add_peer", { name: String(name || ""), uri: String(uri || ""), mode: String(mode || "direct"), note: String(note || "") }); },
    jianmuDeletePeer: function(id){ return h.call("jianmu_delete_peer", { id: String(id || "") }); },
    jianmuSaveToPhotos: function(path){ return h.call("jianmu_save_to_photos", { path: String(path || "") }); },
    jianmuSaveToFiles: function(path){ return h.call("jianmu_save_to_files", { path: String(path || "") }); },
    jianmuChatMedia: function(threadId){ return h.call("jianmu_chat_media", { thread_id: String(threadId || "") }); },
    jianmuClearChat: function(threadId){ return h.call("jianmu_clear_chat", { thread_id: String(threadId || "") }); },
    scanQr: function(){ return h.call("scan_install", {}); },
    cameraStart: function(lens){ return h.call("camera_start", { lens: String(lens || "rear") }); },
    cameraFrame: function(sinceMs){ return h.call("camera_frame", { since_ms: Number(sinceMs || 0) }); },
    cameraFocus: function(x, y){
      var p = {};
      if (typeof x === "number" && typeof y === "number") { p.x = x; p.y = y; }
      return h.call("camera_focus", p);
    },
    cameraCapture: function(){ return h.call("camera_capture", {}); },
    cameraStop: function(){ return h.call("camera_stop", {}); },
    photosList: function(){ return h.call("photos_list", {}); },
    filesList: function(){ return h.call("files_list", {}); },
    mediaRead: function(path, maxDim, cropSquare){ return h.call("media_read", { path: String(path || ""), max_dim: Number(maxDim || 0), crop: Boolean(cropSquare) }); },
    filePreview: function(path){ return h.call("file_preview", { path: String(path || "") }); },
    fileDelete: function(path){ return h.call("file_delete", { path: String(path || "") }); },
    playVideo: function(path, title){ return h.call("play_video", { path: String(path || ""), title: title ? String(title) : "" }); },
    audioPlay: function(path, title){ return h.call("audio_play", { path: String(path || ""), title: title ? String(title) : "" }); },
    audioPause: function(paused){ return h.call("audio_pause", { paused: !!paused }); },
    audioStop: function(){ return h.call("audio_stop", {}); },
    audioStatus: function(){ return h.call("audio_status", {}); },
    flowSnapshot: function(flow){ return h.call("flow_snapshot", { flow: String(flow || "") }); },
    researchToggle: function(name, enabled){ return h.call("research_toggle", { name: String(name || ""), enabled: !!enabled }); }
  };
})();"#;

pub fn resolve_diting_socket() -> PathBuf {
    if let Ok(v) = std::env::var("DITING_UI_SOCKET") {
        if !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    }
    PathBuf::from(DEFAULT_DITING_UI_SOCKET)
}

/// System top bar height owned exclusively by `aginx-term` while compositing a mini-app surface.
/// Houses Pixel 5's top-left punch-hole cutout cleanly while giving the WeChat-style `236×82`
/// top-right capsule (`• ● • | ◉`) full 1:1 native height and easy thumb reachability.
pub fn top_bar_height(screen_h: usize) -> usize {
    (screen_h * 56 / 1000).clamp(100, 132)
}

/// Canonical WeChat Mini-Program top-right capsule width and right margin at 1080px reference width.
pub const MINI_CAPSULE_BASE_W: f32 = 236.0;
pub const MINI_CAPSULE_RIGHT_PAD: f32 = 22.0;

/// First-party OS apps that own their own header directly beneath the seamless system status bar
/// (no duplicate center title and no hard horizontal divider line).
pub fn is_seamless_core_session(session: &str) -> bool {
    matches!(
        session,
        "app-jianmu" | "app-camera" | "app-photos" | "app-files"
    )
}

/// Hit-test geometry for the WeChat Mini-Program top-right floating capsule (`• ● • | ◉`).
#[derive(Debug, Clone, Copy, Default)]
pub struct CapsuleGeom {
    #[allow(dead_code)]
    pub rect: Rect,
    pub menu_rect: Rect,
    pub close_rect: Rect,
}

impl CapsuleGeom {
    pub fn hit_menu(&self, x: usize, y: usize) -> bool {
        let pad = 20usize;
        self.menu_rect.w > 0
            && x >= self.menu_rect.x.saturating_sub(pad)
            && x <= self.menu_rect.x + self.menu_rect.w + 4
            && y >= self.menu_rect.y.saturating_sub(pad)
            && y <= self.menu_rect.y + self.menu_rect.h + pad
    }

    pub fn hit_close(&self, x: usize, y: usize) -> bool {
        let pad = 20usize;
        self.close_rect.w > 0
            && x >= self.close_rect.x.saturating_sub(4)
            && x <= self.close_rect.x + self.close_rect.w + pad
            && y >= self.close_rect.y.saturating_sub(pad)
            && y <= self.close_rect.y + self.close_rect.h + pad
    }
}

/// Draw the WeChat Mini-Program floating top-right capsule (`• ● • | ◉`) matching the native
/// rounded-pill proportions: left 3-dot rhythm menu (`• ● •`), center hairline divider, and
/// right double-ring target close button (`◉`). Shared across mini-programs, core apps, and
/// the native fullscreen video player.
pub fn draw_mini_capsule(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    bar_h: usize,
    sf: f32,
    dark: bool,
) -> CapsuleGeom {
    let top_inset = (bar_h * 24 / 100).min(34);
    let usable_h = bar_h.saturating_sub(top_inset);
    let cap_h = (82.0 * sf).round().min(usable_h.saturating_sub(10).max(48) as f32) as usize;
    let cap_w = (MINI_CAPSULE_BASE_W * sf).round() as usize;
    let right_pad = (MINI_CAPSULE_RIGHT_PAD * sf).round() as usize;
    let cap_x = w.saturating_sub(right_pad + cap_w);
    let cap_y = top_inset + usable_h.saturating_sub(cap_h) / 2;
    let rect = Rect {
        x: cap_x,
        y: cap_y,
        w: cap_w,
        h: cap_h,
    };
    let half_w = cap_w / 2;
    let menu_rect = Rect {
        x: cap_x,
        y: cap_y,
        w: half_w,
        h: cap_h,
    };
    let close_rect = Rect {
        x: cap_x + half_w,
        y: cap_y,
        w: cap_w.saturating_sub(half_w),
        h: cap_h,
    };

    let (fill_bg, border_col, div_col, fg_ink, alpha) = if dark {
        (0x001E_2128u32, 0x004A_4F5C, 0x004A_4F5C, 0x00FF_FFFF, 224u32)
    } else {
        (0x00FF_FFFFu32, 0x00D4_D8E0, 0x00D4_D8E0, 0x0019_1919, 244u32)
    };

    fill_glass_rect(
        pix,
        pitch,
        w,
        h,
        rect,
        cap_h / 2,
        fill_bg,
        fill_bg,
        border_col,
        border_col,
        alpha,
        None,
    );

    // Center vertical hairline divider
    let div_h = ((cap_h as f32) * 0.52).round().max(22.0) as i32;
    let div_y = (cap_y + (cap_h.saturating_sub(div_h as usize)) / 2) as i32;
    let div_w = (2.2 * sf).round().max(1.0) as i32;
    fill_rect(
        pix,
        pitch,
        w,
        h,
        (cap_x + half_w) as i32,
        div_y,
        div_w,
        div_h,
        div_col,
    );

    let cy = cap_y as f32 + cap_h as f32 * 0.5;

    // Left half: WeChat 3-dot rhythm `• ● •` (1:1 scaled for 236×82 capsule)
    let left_cx = cap_x as f32 + half_w as f32 * 0.52;
    let dot_gap = 19.0 * sf;
    fill_circle_aa(pix, pitch, w, h, left_cx - dot_gap, cy, 4.5 * sf, fg_ink, 255);
    fill_circle_aa(pix, pitch, w, h, left_cx, cy, 6.6 * sf, fg_ink, 255);
    fill_circle_aa(pix, pitch, w, h, left_cx + dot_gap, cy, 4.5 * sf, fg_ink, 255);

    // Right half: WeChat concentric target close icon `◉` (crisp 41px outer diameter)
    let right_cx = (cap_x + half_w) as f32 + (cap_w - half_w) as f32 * 0.48;
    fill_circle_aa(pix, pitch, w, h, right_cx, cy, 20.5 * sf, fg_ink, 255);
    fill_circle_aa(pix, pitch, w, h, right_cx, cy, 15.4 * sf, fill_bg, 255);
    fill_circle_aa(pix, pitch, w, h, right_cx, cy, 7.2 * sf, fg_ink, 255);

    CapsuleGeom {
        rect,
        menu_rect,
        close_rect,
    }
}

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
}

/// Incoming external message alert surfaced to `main.rs` for OLED wake + gentle chime + toast.
#[derive(Debug, Clone)]
pub struct InboundAlert {
    pub sender: String,
    pub preview: String,
    pub play_sound: bool,
    pub show_toast: bool,
}

#[derive(Debug, Clone)]
struct PendingHostCall {
    session: String,
    id: Value,
    method: String,
    params: Value,
}

#[derive(Debug, Clone)]
struct AsyncHostReply {
    session: String,
    id: Value,
    ok: bool,
    payload: Value,
}

#[derive(Debug, Default)]
struct SurfaceShared {
    active: bool,
    fullscreen: bool,
    session: String,
    title: String,
    shm_path: Option<PathBuf>,
    width: usize,
    height: usize,
    stride: usize,
    pixels: Vec<u32>,
    /// True once at least one `frame_ready` has populated `pixels` (prevents black-frame flash
    /// between `open_surface`/`opened` and the first painted frame).
    has_frame: bool,
    dirty: bool,
    toast: Option<(String, Instant)>,
    last_error: Option<String>,
    pending_calls: Vec<PendingHostCall>,
    /// Set when an `app-*` surface requests close so `poll_with_host` returns cleanly to Home.
    app_closed_by_page: bool,
    /// Set when `session == "home"` itself errors/disconnects so we stay on Safe Shell.
    home_crashed: bool,
    /// True while a `<input>` / `<textarea>` inside the active `diting` surface holds focus.
    ime_active: bool,
    ime_value: String,
    ime_preedit: String,
    ime_input_type: String,
}

/// Non-blocking Unix self-pipe used by `reader_loop` and async RPC worker threads
/// to wake `aginx-term`'s main `libc::poll()` loop in <1ms instead of waiting for
/// the idle poll timeout.
struct WakePipe {
    read_fd: RawFd,
    write_fd: RawFd,
}

impl WakePipe {
    fn new() -> Option<Self> {
        let mut fds = [-1 as libc::c_int; 2];
        if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
            return None;
        }
        for &fd in &fds {
            unsafe {
                let fl = libc::fcntl(fd, libc::F_GETFL);
                if fl >= 0 {
                    libc::fcntl(fd, libc::F_SETFL, fl | libc::O_NONBLOCK);
                }
                let fdfl = libc::fcntl(fd, libc::F_GETFD);
                if fdfl >= 0 {
                    libc::fcntl(fd, libc::F_SETFD, fdfl | libc::FD_CLOEXEC);
                }
            }
        }
        Some(Self {
            read_fd: fds[0],
            write_fd: fds[1],
        })
    }

    fn read_fd(&self) -> RawFd {
        self.read_fd
    }

    fn notify(&self) {
        let byte: u8 = 1;
        let _ = unsafe {
            libc::write(
                self.write_fd,
                &byte as *const u8 as *const libc::c_void,
                1,
            )
        };
    }

    fn drain(&self) {
        let mut buf = [0u8; 64];
        loop {
            let n = unsafe {
                libc::read(
                    self.read_fd,
                    buf.as_mut_ptr() as *mut libc::c_void,
                    buf.len(),
                )
            };
            if n <= 0 {
                break;
            }
        }
    }
}

impl Drop for WakePipe {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.read_fd);
            libc::close(self.write_fd);
        }
    }
}

fn notify_wake(wake: &Option<Arc<WakePipe>>) {
    if let Some(w) = wake {
        w.notify();
    }
}

/// Persistent read-only `mmap` over `diting`'s XRGB8888 SHM file.
/// Eliminates per-frame `open()` + up to 4,418 `seek()`/`read()` syscalls and heap allocations.
struct ShmMapping {
    path: PathBuf,
    ino: u64,
    ptr: *const u8,
    len: usize,
}

impl ShmMapping {
    fn open(path: &Path, min_bytes: usize) -> std::io::Result<Self> {
        if min_bytes == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "empty shm mapping",
            ));
        }
        let file = File::open(path)?;
        let meta = file.metadata()?;
        let len = usize::try_from(meta.len()).unwrap_or(0);
        if len < min_bytes {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                format!("shm too small: {len} < {min_bytes}"),
            ));
        }
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if ptr == libc::MAP_FAILED || ptr.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self {
            path: path.to_path_buf(),
            ino: meta.ino(),
            ptr: ptr as *const u8,
            len,
        })
    }

    fn matches(&self, path: &Path, min_bytes: usize) -> bool {
        if self.path != path || self.len < min_bytes {
            return false;
        }
        std::fs::metadata(path)
            .map(|m| m.ino() == self.ino && (m.len() as usize) >= min_bytes)
            .unwrap_or(false)
    }

    fn copy_rects_into(
        &self,
        width: usize,
        height: usize,
        stride: usize,
        dirty_rects: &[(usize, usize, usize, usize)],
        dst: &mut [u32],
    ) -> std::io::Result<()> {
        let min_bytes = height
            .checked_mul(stride)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "size overflow"))?;
        if self.len < min_bytes || dst.len() < width.saturating_mul(height) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "shm mapping or dst buffer too small",
            ));
        }
        let raw_all = unsafe { std::slice::from_raw_parts(self.ptr, self.len) };
        let full = [(0, 0, width, height)];
        let rects: &[(usize, usize, usize, usize)] = if dirty_rects.is_empty() {
            &full
        } else {
            dirty_rects
        };
        for &(dx, dy, dw, dh) in rects {
            let x0 = dx.min(width);
            let y0 = dy.min(height);
            let x1 = dx.saturating_add(dw).min(width);
            let y1 = dy.saturating_add(dh).min(height);
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            let row_px = x1 - x0;
            let row_bytes = row_px * 4;
            for y in y0..y1 {
                let src_off = y * stride + x0 * 4;
                if src_off + row_bytes > raw_all.len() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "shm row out of bounds",
                    ));
                }
                let src_row = &raw_all[src_off..src_off + row_bytes];
                let dst_off = y * width + x0;
                let dst_slice = &mut dst[dst_off..dst_off + row_px];
                let (chunks, _) = src_row.as_chunks::<4>();
                for (d, c) in dst_slice.iter_mut().zip(chunks.iter()) {
                    *d = u32::from_le_bytes(*c) & 0x00FF_FFFF;
                }
            }
        }
        Ok(())
    }
}

impl Drop for ShmMapping {
    fn drop(&mut self) {
        if !self.ptr.is_null() && self.len > 0 {
            unsafe {
                libc::munmap(self.ptr as *mut libc::c_void, self.len);
            }
        }
    }
}

/// Non-blocking UDS + XRGB8888 shm compositor client embedded in `aginx-term`.
pub struct DitingHost {
    socket_path: PathBuf,
    writer: Option<UnixStream>,
    shared: Arc<Mutex<SurfaceShared>>,
    async_replies: Arc<Mutex<Vec<AsyncHostReply>>>,
    wake: Option<Arc<WakePipe>>,
    capsule: CapsuleGeom,
    mini_menu_open: bool,
    menu_reload_rect: Rect,
    menu_close_rect: Rect,
    menu_cancel_rect: Rect,
    touch_in_content: bool,
    home_swipe_start: Option<(usize, usize)>,
    home_swipe_cur: (usize, usize),
    home_swipe_fired: bool,
    active_entry: Option<PathBuf>,
    active_entry_mtime: Option<SystemTime>,
    active_state_path: Option<PathBuf>,
    last_reload_check: Instant,
    home_html_dismissed: bool,
    return_to_home_pending: bool,
    last_home_probe: Instant,
    last_theme_accent: String,
    last_theme_mode: String,
    last_pushed_sys: Option<Value>,
    last_pushed_apps: Option<Vec<Value>>,
    last_apps_scan: Instant,
    last_jianmu_watch: Instant,
    last_jianmu_stamp: (Option<SystemTime>, Option<SystemTime>, Option<SystemTime>),
    last_vault_watch: Instant,
    last_vault_stamp: Option<SystemTime>,
    last_unread_check: Instant,
    last_unread_stamp: (Option<SystemTime>, Option<SystemTime>),
    cached_unread: usize,
    last_alerted_msg_id: Option<String>,
    pending_alert: Option<InboundAlert>,
}

impl DitingHost {
    pub fn new(socket_path: PathBuf) -> Self {
        Self {
            socket_path,
            writer: None,
            shared: Arc::new(Mutex::new(SurfaceShared::default())),
            async_replies: Arc::new(Mutex::new(Vec::new())),
            wake: WakePipe::new().map(Arc::new),
            capsule: CapsuleGeom::default(),
            mini_menu_open: false,
            menu_reload_rect: Rect::default(),
            menu_close_rect: Rect::default(),
            menu_cancel_rect: Rect::default(),
            touch_in_content: false,
            home_swipe_start: None,
            home_swipe_cur: (0, 0),
            home_swipe_fired: false,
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
            last_jianmu_stamp: (None, None, None),
            last_vault_watch: Instant::now() - Duration::from_secs(10),
            last_vault_stamp: None,
            last_unread_check: Instant::now() - Duration::from_secs(10),
            last_unread_stamp: (None, None),
            cached_unread: 0,
            last_alerted_msg_id: None,
            pending_alert: None,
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

    pub fn is_fullscreen(&self) -> bool {
        self.shared.lock().map(|s| s.active && s.fullscreen).unwrap_or(false)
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
    pub fn notify_ime_shown(&mut self, height: usize) {
        let sess = self
            .shared
            .lock()
            .ok()
            .filter(|s| s.active && !s.session.is_empty())
            .map(|s| s.session.clone());
        if let Some(sess) = sess {
            self.send_host_event(&sess, "ime_shown", &json!({ "height": height }));
        }
    }

    /// Dismiss the overlaid system keyboard locally (e.g. user tapped `∨` / `ESC` or submitted).
    pub fn clear_ime(&mut self) {
        let mut notify_sess: Option<String> = None;
        if let Ok(mut st) = self.shared.lock() {
            if st.ime_active {
                st.ime_active = false;
                st.ime_value.clear();
                st.ime_preedit.clear();
                st.dirty = true;
                if st.active && !st.session.is_empty() {
                    notify_sess = Some(st.session.clone());
                }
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

    /// Send a named key (`"Backspace"`, `"Enter"`, `"Tab"`, `"ArrowLeft"`, ...) to `diting`.
    pub fn send_key(&mut self, key: &str) {
        if !self.is_active() {
            return;
        }
        let session = self
            .shared
            .lock()
            .map(|mut s| {
                if key == "Backspace" {
                    s.ime_value.pop();
                }
                s.session.clone()
            })
            .unwrap_or_default();
        let _ = self.send_json(&json!({
            "op": "key",
            "session": session,
            "key": key,
        }));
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

    /// True only when `home` explicitly crashed or was dismissed into Safe Shell fallback —
    /// prevents transient TUI-exit or boot ticks from flashing the legacy native shell.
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

    /// Lightweight poll (used by standalone tests without a full `PhoneShellRuntime`).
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

    /// Full host poll wired into `aginx-term`'s event loop: serves `window.baize` RPC calls,
    /// pushes live `sys_update` + `apps_changed` events on change (0% idle CPU), consumes
    /// `/home/ui/.open_app`, and returns side-effect actions (`VoiceHold`, `ScanInstall`).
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
        let mut cur_session = String::new();
        let mut calls = Vec::new();
        let mut app_closed_by_page = false;
        let mut home_crashed = false;

        if let Ok(mut st) = self.shared.lock() {
            if st.dirty {
                st.dirty = false;
                changed = true;
            }
            if let Some((_, exp)) = &st.toast {
                if Instant::now() >= *exp {
                    st.toast = None;
                    changed = true;
                }
            }
            active_now = st.active;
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

        if home_crashed {
            self.home_html_dismissed = true;
            self.return_to_home_pending = false;
        }
        if app_closed_by_page {
            self.return_to_home_pending = true;
            self.home_html_dismissed = false;
        }

        // Drain async background `host_reply` completions (e.g. `ask` from mini-apps)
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

        // Process inbound `window.__ditingHost.call(...)` RPCs from the active surface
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

        // Consume atomic app open/close requests emitted by `aginx-agent` (`ui_write`),
        // QR app installer, or 0-LLM voice fast-path (`/home/ui/.open_app`).
        let open_sig = home_dir.join("ui/.open_app");
        if open_sig.exists() {
            let claimed = home_dir.join("ui/.open_app.reading");
            if std::fs::rename(&open_sig, &claimed).is_ok() {
                let raw = std::fs::read_to_string(&claimed).ok();
                let _ = std::fs::remove_file(&claimed);
                if let Some(v) = raw.and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
                    if let Some(toast_msg) = v.get("toast").and_then(|s| s.as_str()) {
                        if !toast_msg.trim().is_empty() {
                            self.show_toast(toast_msg);
                            changed = true;
                        }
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
                    } else if let Some(app_id) = v.get("app").and_then(|s| s.as_str()).map(str::trim)
                    {
                        if !app_id.is_empty() {
                            let title = v
                                .get("title")
                                .and_then(|s| s.as_str())
                                .filter(|s| !s.trim().is_empty())
                                .unwrap_or(app_id);
                            if let Some(tui_res) = try_prepare_tui_app(app_id, title, home_dir) {
                                match tui_res {
                                    Ok(act) => {
                                        // Suppress auto-reattach of fullscreen `home` at the bottom of
                                        // `poll_core` while the native TUI owns the panel; `main.rs`
                                        // calls `diting.resume_home()` when exiting the TUI.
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
                                match self.open_app(app_id, title, home_dir, screen_w, screen_h, cfg)
                                {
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
        }

        // Auto hot-reload currently open surface if its `index.html` was updated on disk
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

        // Propagate live theme hot-reloads to active `diting` surface per contract §1.2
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
                let first_init = self.last_unread_stamp == (None, None) && self.last_alerted_msg_id.is_none();
                self.last_unread_stamp = cur_stamp;
                let (unread, latest_ext) = crate::jianmu_host::unread_and_latest_external(home_dir);
                self.cached_unread = unread;
                if let Some(m) = latest_ext {
                    if first_init {
                        // Seed baseline on boot without chiming for historical messages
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
        }

        // Zero-idle-CPU state push to fullscreen Web Desktop (`session == "home"`)
        if active_now && cur_session == "home" {
            if let Some(ps) = phone_shell.as_deref() {
                let mut snap = ps.web_sys_snapshot(time, date, boot_net_ok);
                if let Some(obj) = snap.as_object_mut() {
                    obj.insert("jianmu_unread".into(), json!(self.cached_unread));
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

        // Zero-idle-CPU live push for 建木 (`app-jianmu`): watch `/home/jianmu/.seq` + QR login + WeChat bindings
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
                    &json!({ "ts": baize_common::jianmu::now_unix_secs() }),
                );
                changed = true;
            }
        }

        // Zero-idle-CPU live directory mtime watch for 相册 (`app-photos`) and 文件 (`app-files`)
        if active_now
            && (cur_session == "app-photos" || cur_session == "app-files")
            && self.last_vault_watch.elapsed() >= Duration::from_millis(500)
        {
            self.last_vault_watch = Instant::now();
            let dir = if cur_session == "app-photos" {
                baize_common::jianmu::photos_dir(home_dir)
            } else {
                baize_common::jianmu::files_dir(home_dir)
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
            if home_entry.is_file() && self.socket_path.exists() {
                // `app_root = /home/ui` so `/home/ui/home/index.html` can load `../tokens.css` inside sandbox!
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

    #[allow(clippy::too_many_arguments)]
    fn dispatch_host_call(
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
    ) -> (bool, Option<HostAction>, bool, bool) {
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
                }
                self.last_pushed_sys = Some(snap.clone());
                let _ = self.send_host_reply(&call.session, &call.id, true, snap);
                (false, None, false, false)
            }
            "list_apps" => {
                let apps = discover_apps(home_dir);
                self.last_pushed_apps = Some(apps.clone());
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "apps": apps }));
                (false, None, false, false)
            }
            "open_app" => {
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
                if let Some(tui_res) = try_prepare_tui_app(id, title, home_dir) {
                    match tui_res {
                        Ok(act) => {
                            self.home_html_dismissed = true;
                            self.return_to_home_pending = false;
                            self.close();
                            return (true, Some(act), true, false);
                        }
                        Err(e) => {
                            self.show_toast(e);
                            return (true, None, false, false);
                        }
                    }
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
                        (false, None, false, false)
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
                    let _ = self.send_host_reply(&call.session, &call.id, false, json!("empty prompt"));
                    return (false, None, false, false);
                }
                if call.session == "home" {
                    if let Some(ps) = phone_shell {
                        ps.trigger_voice_prompt(&prompt);
                    }
                    let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                    (true, None, false, false)
                } else {
                    // Mini-app `window.baize.ask(...)` (e.g. Sudoku "问白泽"): run non-blocking on worker
                    // thread against `aginx-agent.sock` and deliver `{ reply }` via `host_reply`.
                    let sock = phone_shell
                        .map(|ps| ps.socket_path.clone())
                        .unwrap_or_else(|| PathBuf::from("/run/aginx-agent.sock"));
                    let replies = Arc::clone(&self.async_replies);
                    let wake = self.wake.clone();
                    let sess = call.session.clone();
                    let req_id = call.id.clone();
                    std::thread::spawn(move || {
                        let res = send_agent_prompt(
                            &sock,
                            "baize",
                            "phone-app",
                            &prompt,
                            Duration::from_secs(120),
                            |_| {},
                        );
                        let rep = match res {
                            Ok(reply) => AsyncHostReply {
                                session: sess,
                                id: req_id,
                                ok: true,
                                payload: json!({ "reply": reply.reply }),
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
                    (false, None, false, false)
                }
            }
            "dismiss_reply" => {
                if let Some(ps) = phone_shell {
                    ps.dismiss_reply();
                }
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                (true, None, false, false)
            }
            "voice_hold" => {
                let active = call
                    .params
                    .get("active")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                (true, Some(HostAction::VoiceHold(active)), false, false)
            }
            "toggle_dictation" => {
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                (true, Some(HostAction::ToggleDictation), false, false)
            }
            "dismiss_ime" => {
                self.clear_ime();
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                (true, None, false, false)
            }
            "scan_install" => {
                let return_app = if call.session == "app-jianmu" {
                    Some(("jianmu".to_string(), "建木".to_string()))
                } else if call.session == "app-camera" {
                    Some(("camera".to_string(), "相机".to_string()))
                } else {
                    None
                };
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                (true, Some(HostAction::ScanInstall { return_app }), false, false)
            }
            "open_safe_shell" => {
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                self.home_html_dismissed = true;
                self.return_to_home_pending = false;
                self.close();
                (true, None, true, false)
            }
            "storage_get" => {
                let key = call
                    .params
                    .get("key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let val = self
                    .active_state_path
                    .as_deref()
                    .and_then(|p| read_state_map(p).remove(key))
                    .unwrap_or(Value::Null);
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "value": val }));
                (false, None, false, false)
            }
            "storage_set" => {
                let key = call
                    .params
                    .get("key")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let value = call.params.get("value").cloned().unwrap_or(Value::Null);
                if let Some(ref p) = self.active_state_path {
                    let mut map = read_state_map(p);
                    if value.is_null() {
                        map.remove(&key);
                    } else {
                        map.insert(key, value);
                    }
                    let _ = write_state_map(p, &map);
                }
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "ok": true }));
                (false, None, false, false)
            }
            "jianmu_overview"
            | "jianmu_my_card"
            | "jianmu_qr_state"
            | "jianmu_channel_code"
            | "jianmu_set_peer_mode"
            | "jianmu_messages"
            | "jianmu_send"
            | "jianmu_weixin_login"
            | "jianmu_set_auto_reply"
            | "jianmu_set_contact"
            | "jianmu_remove_contact"
            | "jianmu_mark_read"
            | "jianmu_set_profile"
            | "jianmu_draft_reply"
            | "jianmu_add_peer"
            | "jianmu_delete_peer"
            | "jianmu_save_to_photos"
            | "jianmu_save_to_files"
            | "jianmu_chat_media"
            | "jianmu_clear_chat"
            | "camera_start"
            | "camera_frame"
            | "camera_focus"
            | "camera_capture"
            | "camera_stop"
            | "photos_list"
            | "files_list"
            | "media_read"
            | "file_preview"
            | "file_delete" => {
                if !crate::jianmu_host::is_system_session(&call.session) {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：仅系统内置应用可访问建木、相册与文件"),
                    );
                    return (false, None, false, false);
                }
                match call.method.as_str() {
                    "jianmu_overview" => {
                        let def_nick = phone_shell
                            .as_deref()
                            .and_then(|ps| ps.voice_status.as_ref().map(|v| v.wake_word.as_str()))
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(&cfg.theme.title);
                        let ov = crate::jianmu_host::jianmu_overview(home_dir, def_nick);
                        let _ = self.send_host_reply(&call.session, &call.id, true, ov);
                    }
                    "jianmu_my_card" => {
                        let def_nick = phone_shell
                            .as_deref()
                            .and_then(|ps| ps.voice_status.as_ref().map(|v| v.wake_word.as_str()))
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(&cfg.theme.title);
                        let card = crate::jianmu_host::jianmu_my_card(home_dir, def_nick);
                        let _ = self.send_host_reply(&call.session, &call.id, true, card);
                    }
                    "jianmu_qr_state" => {
                        let qs = crate::jianmu_host::jianmu_qr_state();
                        let _ = self.send_host_reply(&call.session, &call.id, true, qs);
                    }
                    "jianmu_channel_code" => {
                        let def_nick = phone_shell
                            .as_deref()
                            .and_then(|ps| ps.voice_status.as_ref().map(|v| v.wake_word.as_str()))
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(&cfg.theme.title);
                        let cid = call
                            .params
                            .get("channel_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("weixin");
                        let start = call
                            .params
                            .get("start_login")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        match crate::jianmu_host::jianmu_channel_code(home_dir, def_nick, cid, start) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "jianmu_set_peer_mode" => {
                        let id = call.params.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let mode = call.params.get("mode").and_then(|v| v.as_str()).unwrap_or("agent_proxy");
                        match crate::jianmu_host::set_peer_mode_rpc(home_dir, id, mode) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "jianmu_messages" => {
                        let tid = call
                            .params
                            .get("thread_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or(baize_common::jianmu::THREAD_SELF_BAIZE);
                        let lim = call
                            .params
                            .get("limit")
                            .and_then(|v| v.as_u64())
                            .unwrap_or(80) as usize;
                        let out = crate::jianmu_host::jianmu_messages_json(home_dir, tid, lim);
                        let _ = self.send_host_reply(&call.session, &call.id, true, out);
                    }
                    "jianmu_send" => {
                        let tid = call
                            .params
                            .get("thread_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let text = call
                            .params
                            .get("text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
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
                        let replies = Arc::clone(&self.async_replies);
                        let wake = self.wake.clone();
                        let sess = call.session.clone();
                        let req_id = call.id.clone();
                        std::thread::spawn(move || {
                            let res = crate::jianmu_host::jianmu_send_blocking(
                                &home_owned,
                                &sock,
                                &tid,
                                &text,
                                media_path.as_deref(),
                                kind_hint.as_deref(),
                            );
                            let rep = match res {
                                Ok(v) => AsyncHostReply {
                                    session: sess,
                                    id: req_id,
                                    ok: true,
                                    payload: v,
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
                    "jianmu_weixin_login" => {
                        match crate::jianmu_host::start_channel_qr_login("weixin") {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "jianmu_set_auto_reply" => {
                        let enabled = call
                            .params
                            .get("enabled")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true);
                        match crate::jianmu_host::set_auto_reply(home_dir, enabled) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "jianmu_set_contact" => {
                        let cid = call.params.get("channel_id").and_then(|v| v.as_str()).unwrap_or("weixin");
                        let uid = call.params.get("uid").and_then(|v| v.as_str()).unwrap_or("");
                        let alias = call.params.get("alias").and_then(|v| v.as_str()).unwrap_or("");
                        let mode = call.params.get("mode").and_then(|v| v.as_str()).unwrap_or("direct");
                        let note = call.params.get("note").and_then(|v| v.as_str()).unwrap_or("");
                        match crate::jianmu_host::set_channel_contact_rpc(home_dir, cid, uid, alias, mode, note) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "jianmu_remove_contact" => {
                        let cid = call.params.get("channel_id").and_then(|v| v.as_str()).unwrap_or("weixin");
                        let uid = call.params.get("uid").and_then(|v| v.as_str()).unwrap_or("");
                        match crate::jianmu_host::remove_channel_contact_rpc(home_dir, cid, uid) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "jianmu_mark_read" => {
                        let tid = call.params.get("thread_id").and_then(|v| v.as_str()).unwrap_or("");
                        match crate::jianmu_host::mark_read_rpc(home_dir, tid) {
                            Ok(v) => {
                                self.last_unread_stamp = (None, None);
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "jianmu_set_profile" => {
                        let nick = call.params.get("nickname").and_then(|v| v.as_str());
                        let snd = call.params.get("notify_sound").and_then(|v| v.as_bool());
                        match crate::jianmu_host::set_profile_rpc(home_dir, nick, snd) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "jianmu_draft_reply" => {
                        let tid = call
                            .params
                            .get("thread_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let sock = phone_shell
                            .map(|ps| ps.socket_path.clone())
                            .unwrap_or_else(|| PathBuf::from(baize_common::DEFAULT_AGENT_SOCKET));
                        let home_owned = home_dir.to_path_buf();
                        let replies = Arc::clone(&self.async_replies);
                        let wake = self.wake.clone();
                        let sess = call.session.clone();
                        let req_id = call.id.clone();
                        std::thread::spawn(move || {
                            let res = crate::jianmu_host::draft_reply_blocking(&home_owned, &sock, &tid);
                            let rep = match res {
                                Ok(v) => AsyncHostReply {
                                    session: sess,
                                    id: req_id,
                                    ok: true,
                                    payload: v,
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
                    "jianmu_add_peer" => {
                        let name = call.params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        let uri = call.params.get("uri").and_then(|v| v.as_str()).unwrap_or("");
                        let mode = call.params.get("mode").and_then(|v| v.as_str()).unwrap_or("direct");
                        let note = call.params.get("note").and_then(|v| v.as_str()).unwrap_or("");
                        match baize_common::jianmu::add_peer(home_dir, name, uri, mode, note) {
                            Ok(peer) => {
                                let _ = self.send_host_reply(
                                    &call.session,
                                    &call.id,
                                    true,
                                    json!({ "ok": true, "peer": peer }),
                                );
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "jianmu_delete_peer" => {
                        let id = call.params.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        match baize_common::jianmu::delete_peer(home_dir, id) {
                            Ok(()) => {
                                let _ = self.send_host_reply(
                                    &call.session,
                                    &call.id,
                                    true,
                                    json!({ "ok": true }),
                                );
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "jianmu_save_to_photos" => {
                        let p = call.params.get("path").and_then(|v| v.as_str()).unwrap_or("");
                        match crate::jianmu_host::save_to_photos_rpc(home_dir, p) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "jianmu_save_to_files" => {
                        let p = call.params.get("path").and_then(|v| v.as_str()).unwrap_or("");
                        match crate::jianmu_host::save_to_files_rpc(home_dir, p) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "jianmu_chat_media" => {
                        let tid = call
                            .params
                            .get("thread_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let v = crate::jianmu_host::chat_media_rpc(home_dir, tid);
                        let _ = self.send_host_reply(&call.session, &call.id, true, v);
                    }
                    "jianmu_clear_chat" => {
                        let tid = call
                            .params
                            .get("thread_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        match crate::jianmu_host::clear_chat_rpc(home_dir, tid) {
                            Ok(v) => {
                                self.last_unread_stamp = (None, None);
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "camera_start" => {
                        let lens = call.params.get("lens").and_then(|v| v.as_str()).unwrap_or("rear");
                        match crate::camera_host::camera_start(lens) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "camera_frame" => {
                        let since = call.params.get("since_ms").and_then(|v| v.as_u64()).unwrap_or(0);
                        let v = crate::camera_host::camera_frame(since);
                        let _ = self.send_host_reply(&call.session, &call.id, true, v);
                    }
                    "camera_focus" => {
                        let nx = call.params.get("x").and_then(|v| v.as_f64());
                        let ny = call.params.get("y").and_then(|v| v.as_f64());
                        match crate::camera_host::camera_focus(nx, ny) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "camera_capture" => {
                        match crate::camera_host::camera_capture(home_dir) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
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
                    "media_read" => {
                        let p = call.params.get("path").and_then(|v| v.as_str()).unwrap_or("");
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
                        match crate::media_host::read_media_data_url(home_dir, p, max_dim, crop) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "file_preview" => {
                        let p = call.params.get("path").and_then(|v| v.as_str()).unwrap_or("");
                        match crate::media_host::preview_file(home_dir, p) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    "file_delete" => {
                        let p = call.params.get("path").and_then(|v| v.as_str()).unwrap_or("");
                        match crate::media_host::delete_jailed_file(home_dir, p) {
                            Ok(v) => {
                                let _ = self.send_host_reply(&call.session, &call.id, true, v);
                            }
                            Err(e) => {
                                let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                            }
                        }
                    }
                    _ => {}
                }
                (false, None, false, false)
            }
            "play_video" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：仅系统相册、文件与建木可打开视频播放器"),
                    );
                    return (false, None, false, false);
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
                            return (false, None, false, false);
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
                        (false, None, false, false)
                    }
                }
            }
            "audio_play" => {
                if !crate::jianmu_host::is_system_session(&call.session) && call.session != "home" {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：仅系统应用可播放音频"),
                    );
                    return (false, None, false, false);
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
                            return (false, None, false, false);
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
                        (false, None, false, false)
                    }
                }
            }
            "audio_pause" => {
                let paused = call
                    .params
                    .get("paused")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let st = crate::media_player::bg_audio_pause(paused);
                let _ = self.send_host_reply(&call.session, &call.id, true, st);
                (false, None, false, false)
            }
            "audio_stop" => {
                crate::media_player::bg_audio_stop();
                let _ = self.send_host_reply(&call.session, &call.id, true, json!({ "playing": false }));
                (false, None, false, false)
            }
            "audio_status" => {
                let st = crate::media_player::bg_audio_status();
                let _ = self.send_host_reply(&call.session, &call.id, true, st);
                (false, None, false, false)
            }
            "flow_snapshot" => {
                let flow = call
                    .params
                    .get("flow")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                let allowed = call.session == "home" || call.session == format!("app-{flow}");
                if !allowed {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：跨小程序禁止读取其他 Flow 数据"),
                    );
                    return (false, None, false, false);
                }
                match flow_snapshot(home_dir, flow) {
                    Ok(v) => {
                        let _ = self.send_host_reply(&call.session, &call.id, true, v);
                    }
                    Err(e) => {
                        let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                    }
                }
                (false, None, false, false)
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
                if call.session != format!("app-{name}") {
                    let _ = self.send_host_reply(
                        &call.session,
                        &call.id,
                        false,
                        json!("权限拒绝：仅对应研究小程序可启停该任务"),
                    );
                    return (false, None, false, false);
                }
                match toggle_research(home_dir, name, enabled) {
                    Ok(v) => {
                        let _ = self.send_host_reply(&call.session, &call.id, true, v);
                    }
                    Err(e) => {
                        let _ = self.send_host_reply(&call.session, &call.id, false, json!(e));
                    }
                }
                (true, None, false, false)
            }
            other => {
                let _ = self.send_host_reply(
                    &call.session,
                    &call.id,
                    false,
                    json!(format!("unknown host_call method: {other}")),
                );
                (false, None, false, false)
            }
        }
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
        self.home_html_dismissed = false;
        self.open_surface(
            &format!("app-{app_id}"),
            title,
            &entry,
            &app_root,
            &state_path,
            screen_w,
            screen_h,
            cfg,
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
        self.close();
        let stream = UnixStream::connect(&self.socket_path).map_err(|e| {
            format!(
                "diting UI 引擎未就绪 ({}): {e}",
                self.socket_path.display()
            )
        })?;
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let read_stream = stream.try_clone().map_err(|e| e.to_string())?;

        let fullscreen = session == "home";
        let bar_h = if fullscreen { 0 } else { top_bar_height(screen_h) };
        let content_h = screen_h.saturating_sub(bar_h).max(100);
        if let Ok(mut st) = self.shared.lock() {
            st.active = true;
            st.fullscreen = fullscreen;
            st.session = session.to_string();
            st.title = title.to_string();
            st.shm_path = None;
            st.width = screen_w;
            st.height = content_h;
            st.stride = screen_w * 4;
            st.pixels.clear();
            st.has_frame = false;
            st.dirty = false;
            st.last_error = None;
            st.pending_calls.clear();
            st.app_closed_by_page = false;
            st.home_crashed = false;
            st.ime_active = false;
            st.ime_value.clear();
            st.ime_preedit.clear();
            st.ime_input_type.clear();
        }
        self.writer = Some(stream);
        self.active_entry = Some(entry.to_path_buf());
        self.active_entry_mtime = std::fs::metadata(entry).and_then(|m| m.modified()).ok();
        self.active_state_path = Some(state_path.to_path_buf());
        self.last_theme_accent = cfg.theme.accent.clone();
        self.last_theme_mode = cfg.theme.mode.clone();
        if fullscreen {
            self.last_pushed_sys = None;
            self.last_pushed_apps = None;
            self.last_apps_scan = Instant::now() - Duration::from_secs(10);
        }

        let open_cmd = json!({
            "op": "open",
            "session": session,
            "entry": entry.to_string_lossy(),
            "width": screen_w,
            "height": content_h,
            "sandbox": true,
            "app_root": app_root.to_string_lossy(),
            "state_path": state_path.to_string_lossy(),
            "theme": theme_payload(cfg),
            "preload_js": BAIZE_PRELOAD_JS,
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
        std::thread::spawn(move || {
            reader_loop(read_stream, shared, sess_owned, wake);
        });
        Ok(())
    }

    /// Forward touch event; handles WeChat mini-program top-right capsule (`• ● • | ◉`),
    /// native mini-menu sheet, hardware-assisted horizontal page swipes on fullscreen Home,
    /// and forwards normal content touches to `diting`.
    pub fn handle_touch(&mut self, phase: &str, x: usize, y: usize, screen_h: usize) -> bool {
        if !self.is_active() {
            self.touch_in_content = false;
            self.home_swipe_start = None;
            self.home_swipe_fired = false;
            return false;
        }
        let fullscreen = self.is_fullscreen();
        let bar_h = if fullscreen { 0 } else { top_bar_height(screen_h) };

        // Native `• ● •` mini-menu bottom sheet intercepts touches while open
        if self.mini_menu_open {
            if phase == "down" {
                self.touch_in_content = false;
                if self.menu_reload_rect.contains(x, y) {
                    self.mini_menu_open = false;
                    self.send_reload();
                    self.show_toast("已重新加载");
                } else if self.menu_close_rect.contains(x, y) {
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
                if bar_h > 0 && y < bar_h + 24 {
                    self.touch_in_content = false;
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
                self.touch_in_content = true;
                if fullscreen {
                    // Track horizontal swipes anywhere above the bottom Dock so Page 0 <-> Page 1
                    // flipping is 100% deterministic at the input-host layer.
                    let dock_guard = (screen_h * 11 / 100).clamp(180, 270);
                    if y < screen_h.saturating_sub(dock_guard) {
                        self.home_swipe_start = Some((x, y));
                        self.home_swipe_cur = (x, y);
                        self.home_swipe_fired = false;
                    } else {
                        self.home_swipe_start = None;
                        self.home_swipe_fired = false;
                    }
                }
            }
            "move" => {
                if !self.touch_in_content {
                    return true;
                }
                if fullscreen {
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
                }
            }
            "up" | "cancel" => {
                if !self.touch_in_content {
                    // Ignore orphan lift from the launcher tap that just opened this surface.
                    return true;
                }
                self.touch_in_content = false;
                if fullscreen {
                    let start = self.home_swipe_start.take();
                    let already = self.home_swipe_fired;
                    self.home_swipe_fired = false;
                    if already {
                        return true;
                    }
                    if phase == "up" {
                        if let Some((sx, sy)) = start {
                            let dx = x as isize - sx as isize;
                            let dy = y as isize - sy as isize;
                            if dx.abs() >= 64 && dx.abs() * 4 > dy.abs() * 5 {
                                self.emit_home_swipe(if dx < 0 { 1 } else { -1 }, x, y);
                                return true;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        let session = self
            .shared
            .lock()
            .map(|s| s.session.clone())
            .unwrap_or_default();
        let ts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let cmd = json!({
            "op": "touch",
            "session": session,
            "phase": phase,
            "x": x,
            "y": y.saturating_sub(bar_h),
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
            // Returning from a mini-program goes seamlessly back to Web Desktop!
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
        // Cancel any in-flight tap inside `diting` before flipping desktop page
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

    fn send_host_reply(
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
        self.touch_in_content = false;
        self.mini_menu_open = false;
        self.home_swipe_start = None;
        self.home_swipe_fired = false;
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
                s.ime_active = false;
                s.dirty = true;
                s.pending_calls.clear();
                s.session.clone()
            })
            .unwrap_or_default();
        if session == "app-camera" {
            crate::camera_host::camera_stop();
        }
        if self.writer.is_some() && !session.is_empty() {
            let _ = self.send_json(&json!({ "op": "close", "session": session }));
        }
        // Explicitly shut down both halves of the UDS so the peer receives EOF cleanly AND
        // our own cloned `reader_loop` wakes immediately, exits, and unmaps its `ShmMapping`
        // instead of leaking a blocked thread + socket FD + 10MB deleted tmpfs mapping per switch!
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

    /// Composite optional System Top Bar (`bar_h = 0` for fullscreen Home) + `diting` XRGB8888 surface.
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

    /// Like [`Self::composite`], optionally skipping surface blit rows at or below `clip_bottom`
    /// (e.g. when the opaque IME keyboard covers the bottom ~43% of the display).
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
        let sf = (w as f32 / 1080.0).clamp(0.62, 1.25); // D14-exempt: reference scale basis

        // Single lock acquisition: read surface metadata AND blit XRGB8888 surface into rows
        // `[bar_h .. blit_limit]` (completely disjoint from the top bar `[0 .. bar_h]`).
        // While `!st.has_frame`, preserve the previous frame cleanly instead of flashing black.
        let (bar_h, session, title, toast) = if let Ok(st) = self.shared.lock() {
            let fullscreen = st.active && st.fullscreen;
            let bar_h = if fullscreen { 0 } else { top_bar_height(h) };
            let blit_limit = clip_bottom.map(|c| c.min(h)).unwrap_or(h);
            if st.has_frame && !st.pixels.is_empty() && st.width > 0 && st.height > 0 && blit_limit > bar_h {
                let copy_h = st.height.min(blit_limit - bar_h);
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
                        if src_off + copy_w <= st.pixels.len() && dst_off + copy_w <= pix.len() {
                            pix[dst_off..dst_off + copy_w]
                                .copy_from_slice(&st.pixels[src_off..src_off + copy_w]);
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
            (top_bar_height(h), String::new(), String::new(), None)
        };

        // Unified WeChat Mini-Program Top Bar (NO left back button — instant top-right `• ● • | ◉`):
        // - Left (punch-hole-safe `x >= 124*sf`): clean status clock + tiny online indicator dot.
        // - Center: mini-program title for Web/Flow mini-programs; omitted on first-party seamless
        //   apps (`app-jianmu`, `app-camera`, `app-photos`, `app-files`) that paint their own header.
        // - Right: floating WeChat mini-program capsule (`• ● • | ◉`).
        let seamless_core = is_seamless_core_session(&session);
        let is_dark_app = session == "app-camera";
        let (bar_bg, bar_div, title_ink, time_ink, net_dot) = if is_dark_app {
            (
                0x0000_0000u32,
                0x001C_1C1E,
                0x00FF_FFFF,
                0x00D1_D1D6,
                if net { 0x0034_C759 } else { 0x00FF_453A },
            )
        } else if session == "app-jianmu" {
            (
                0x00ED_EDED,
                0x00DC_DCDC,
                0x0019_1919,
                0x003A_3A3C,
                if net { 0x0007_C160 } else { 0x00FA_5151 },
            )
        } else {
            (
                0x00FF_FFFF,
                0x00E5_E5EA,
                0x0019_1919,
                0x003A_3A3C,
                if net { 0x0034_C759 } else { 0x00FF_3B30 },
            )
        };

        // 1. WeChat Mini-Program Top Bar (only for sandboxed apps; skipped in fullscreen Home!)
        if bar_h > 0 {
            fill_rect(pix, pitch, w, h, 0, 0, w as i32, bar_h as i32, bar_bg);
            if !seamless_core {
                fill_rect(
                    pix,
                    pitch,
                    w,
                    h,
                    0,
                    bar_h.saturating_sub(1) as i32,
                    w as i32,
                    1,
                    bar_div,
                );
            }

            let top_inset = (bar_h * 24 / 100).min(34);
            let usable_h = bar_h.saturating_sub(top_inset);
            let row_cy = top_inset + usable_h / 2;

            // Left: punch-hole-safe clock + subtle online dot (zero back button!)
            let left_x = if w >= 900 {
                (126.0 * sf).round() as usize
            } else {
                (26.0 * sf).round() as usize
            };
            ui_text(
                pix,
                pitch,
                w,
                h,
                font,
                left_x as i32,
                (row_cy as f32 - 18.0 * sf) as i32,
                time,
                36.0 * sf,
                0,
                true,
                time_ink,
            );
            let tw = ui_measure(time, 36.0 * sf, 0) as usize;
            fill_circle_aa(
                pix,
                pitch,
                w,
                h,
                (left_x + tw + (16.0 * sf) as usize) as f32,
                row_cy as f32,
                5.8 * sf,
                net_dot,
                255,
            );

            // Center: mini-program title (suppressed on seamless core apps)
            if !seamless_core {
                ui_text_centered(
                    pix,
                    pitch,
                    w,
                    h,
                    font,
                    w as i32 / 2,
                    (row_cy as f32 - 18.0 * sf) as i32,
                    &title,
                    36.0 * sf,
                    0,
                    true,
                    title_ink,
                );
            }

            // Right: WeChat Mini-Program Capsule (`• ● • | ◉`)
            self.capsule = draw_mini_capsule(pix, pitch, w, h, bar_h, sf, is_dark_app);
        }

        // 3. Optional WeChat Mini-Program `• ● •` action sheet overlay
        if self.mini_menu_open {
            // Subtle dim scrim over content area
            for row in bar_h..h {
                let off = row * pitch;
                for col in 0..w {
                    if off + col < pix.len() {
                        let p = pix[off + col];
                        let r = ((p >> 16) & 0xFF) * 55 / 100;
                        let g = ((p >> 8) & 0xFF) * 55 / 100;
                        let b = (p & 0xFF) * 55 / 100;
                        pix[off + col] = (r << 16) | (g << 8) | b;
                    }
                }
            }
            let pad_x = (36.0 * sf) as usize;
            let btn_w = w.saturating_sub(pad_x * 2);
            let btn_h = (92.0 * sf) as usize;
            let gap = (16.0 * sf) as usize;
            let sheet_h = btn_h * 3 + gap * 4 + (76.0 * sf) as usize;
            let sheet_r = Rect {
                x: (16.0 * sf) as usize,
                y: h.saturating_sub(sheet_h + (24.0 * sf) as usize),
                w: w.saturating_sub((32.0 * sf) as usize),
                h: sheet_h,
            };
            fill_glass_rect(
                pix,
                pitch,
                w,
                h,
                sheet_r,
                (38.0 * sf) as usize,
                0x00F6_F7FA,
                0x00EE_F0F5,
                0x00DF_E2EA,
                0x00DF_E2EA,
                250,
                None,
            );
            let hdr_title = if title.is_empty() {
                "小程序选项".to_string()
            } else {
                format!("{} · 小程序", title)
            };
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                w as i32 / 2,
                (sheet_r.y + (26.0 * sf) as usize) as i32,
                &hdr_title,
                25.0 * sf,
                0,
                true,
                0x006E_6E73,
            );

            let y1 = sheet_r.y + (76.0 * sf) as usize;
            self.menu_reload_rect = Rect {
                x: pad_x,
                y: y1,
                w: btn_w,
                h: btn_h,
            };
            self.menu_close_rect = Rect {
                x: pad_x,
                y: y1 + btn_h + gap,
                w: btn_w,
                h: btn_h,
            };
            self.menu_cancel_rect = Rect {
                x: pad_x,
                y: y1 + (btn_h + gap) * 2 + gap / 2,
                w: btn_w,
                h: btn_h,
            };
            for (r, lbl, fg) in [
                (self.menu_reload_rect, "重新进入小程序", 0x0019_1919u32),
                (self.menu_close_rect, "关闭并返回桌面", 0x00FA_5151u32),
                (self.menu_cancel_rect, "取消", 0x0057_5757u32),
            ] {
                fill_glass_rect(
                    pix,
                    pitch,
                    w,
                    h,
                    r,
                    (24.0 * sf) as usize,
                    0x00FF_FFFF,
                    0x00FF_FFFF,
                    0x00E5_E7EB,
                    0x00E5_E7EB,
                    255,
                    None,
                );
                ui_text_centered(
                    pix,
                    pitch,
                    w,
                    h,
                    font,
                    (r.x + r.w / 2) as i32,
                    (r.y as f32 + (r.h as f32 - 28.0 * sf) * 0.44) as i32,
                    lbl,
                    28.0 * sf,
                    0,
                    true,
                    fg,
                );
            }
        }

        // 4. Optional floating toast overlay (clean iOS frosted dark pill)
        if let Some(msg) = toast {
            let tw = ui_measure(&msg, 23.0 * sf, 0) as usize;
            let pw = (tw + (52.0 * sf) as usize).min(w.saturating_sub(48));
            let ph = (58.0 * sf).round() as usize;
            let prect = Rect {
                x: (w.saturating_sub(pw)) / 2,
                y: h.saturating_sub(ph + (60.0 * sf) as usize),
                w: pw,
                h: ph,
            };
            fill_glass_rect(
                pix,
                pitch,
                w,
                h,
                prect,
                ph / 2,
                0x001C_1C1E,
                0x001C_1C1E,
                0x0038_383A,
                0x0038_383A,
                238,
                None,
            );
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                w as i32 / 2,
                (prect.y as f32 + (ph as f32 - 23.0 * sf) * 0.44) as i32,
                &msg,
                23.0 * sf,
                0,
                false,
                0x00FF_FFFF,
            );
        }
    }
}

fn read_state_map(path: &Path) -> Map<String, Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn write_state_map(path: &Path, map: &Map<String, Value>) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(map).unwrap_or_else(|_| "{}".into()))?;
    std::fs::rename(&tmp, path)
}

fn theme_payload(cfg: &PhoneUiConfig) -> Value {
    let p = cfg.palette();
    let hex = |c: u32| format!("#{:06x}", c & 0x00FF_FFFF);
    json!({
        "mode": cfg.theme.mode,
        "bg": hex(p.bg),
        "card": hex(p.card_top),
        "ink": hex(p.ink),
        "dim": hex(p.dim),
        "accent": hex(p.accent),
    })
}

fn reader_loop(
    stream: UnixStream,
    shared: Arc<Mutex<SurfaceShared>>,
    session: String,
    wake: Option<Arc<WakePipe>>,
) {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let mut local_shm: Option<(PathBuf, usize, usize, usize)> = None;
    let mut shm_map: Option<ShmMapping> = None;
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => {
                if let Ok(mut st) = shared.lock() {
                    if st.session == session && st.active {
                        st.active = false;
                        st.fullscreen = false;
                        st.ime_active = false;
                        if session == "home" {
                            st.home_crashed = true;
                        } else if session.starts_with("app-") {
                            st.app_closed_by_page = true;
                        }
                        st.last_error = Some("diting 连接断开，已退回安全壳".into());
                        st.dirty = true;
                    }
                }
                notify_wake(&wake);
                break;
            }
            Ok(_) => {}
        }
        let Ok(v) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if v.get("session").and_then(|s| s.as_str()).unwrap_or(&session) != session {
            continue;
        }
        match v.get("event").and_then(|e| e.as_str()).unwrap_or("") {
            "opened" => {
                let fmt = v.get("format").and_then(|f| f.as_str()).unwrap_or("xrgb8888");
                let shm = v.get("shm_path").and_then(|s| s.as_str()).map(PathBuf::from);
                let rw = v.get("width").and_then(|n| n.as_u64()).unwrap_or(0) as usize;
                let rh = v.get("height").and_then(|n| n.as_u64()).unwrap_or(0) as usize;
                let stride = v
                    .get("stride")
                    .and_then(|n| n.as_u64())
                    .unwrap_or((rw * 4) as u64) as usize;
                if fmt != "xrgb8888" || shm.is_none() || rw == 0 || rh == 0 {
                    if let Ok(mut st) = shared.lock() {
                        st.active = false;
                        st.fullscreen = false;
                        if session == "home" {
                            st.home_crashed = true;
                        }
                        st.last_error = Some("diting opened 参数无效，已退回安全壳".into());
                        st.dirty = true;
                    }
                    notify_wake(&wake);
                    break;
                }
                let shm_path = shm.clone().unwrap();
                local_shm = Some((shm_path.clone(), rw, rh, stride));
                shm_map = rh
                    .checked_mul(stride)
                    .and_then(|min_bytes| ShmMapping::open(&shm_path, min_bytes).ok());
                if let Ok(mut st) = shared.lock() {
                    st.shm_path = shm;
                    st.width = rw;
                    st.height = rh;
                    st.stride = stride;
                    st.pixels = vec![0u32; rw * rh];
                    st.has_frame = false;
                }
            }
            "frame_ready" => {
                let dirty_rects = parse_dirty_rects(&v);
                if let Some((ref shm_path, rw, rh, stride)) = local_shm {
                    let min_bytes = rh.saturating_mul(stride);
                    // Ensure read-only mmap OUTSIDE `shared.lock()` so file open/mmap never stalls UI.
                    let map_valid = shm_map
                        .as_ref()
                        .is_some_and(|m| m.matches(shm_path, min_bytes));
                    if !map_valid {
                        shm_map = ShmMapping::open(shm_path, min_bytes).ok();
                    }
                    let mut updated = false;
                    if let Ok(mut st) = shared.lock() {
                        let ok = if let Some(ref map) = shm_map {
                            map.copy_rects_into(rw, rh, stride, &dirty_rects, &mut st.pixels)
                                .is_ok()
                        } else {
                            read_shm_rects_into(
                                shm_path,
                                rw,
                                rh,
                                stride,
                                &dirty_rects,
                                &mut st.pixels,
                            )
                            .is_ok()
                        };
                        if ok {
                            st.has_frame = true;
                            st.dirty = true;
                            updated = true;
                        }
                    }
                    if updated {
                        notify_wake(&wake);
                    }
                }
            }
            "host_call" => {
                let id = v.get("id").cloned().unwrap_or(Value::Null);
                let method = v
                    .get("method")
                    .and_then(|m| m.as_str())
                    .unwrap_or("")
                    .to_string();
                let params = v.get("params").cloned().unwrap_or_else(|| json!({}));
                if !method.is_empty() {
                    if let Ok(mut st) = shared.lock() {
                        st.pending_calls.push(PendingHostCall {
                            session: session.clone(),
                            id,
                            method,
                            params,
                        });
                        st.dirty = true;
                    }
                    notify_wake(&wake);
                }
            }
            "toast" => {
                if let Some(msg) = v.get("message").and_then(|m| m.as_str()) {
                    if let Ok(mut st) = shared.lock() {
                        st.toast = Some((msg.to_string(), Instant::now() + Duration::from_millis(2800)));
                        st.dirty = true;
                    }
                    notify_wake(&wake);
                }
            }
            "ime_focus" => {
                if let Ok(mut st) = shared.lock() {
                    st.ime_active = true;
                    st.ime_value = v
                        .get("value")
                        .and_then(|s| s.as_str())
                        .unwrap_or("")
                        .to_string();
                    st.ime_preedit.clear();
                    st.ime_input_type = v
                        .get("input_type")
                        .and_then(|s| s.as_str())
                        .unwrap_or("text")
                        .to_string();
                    st.dirty = true;
                }
                notify_wake(&wake);
            }
            "ime_blur" => {
                if let Ok(mut st) = shared.lock() {
                    st.ime_active = false;
                    st.ime_preedit.clear();
                    st.dirty = true;
                }
                notify_wake(&wake);
            }
            "close_request" => {
                if let Ok(mut st) = shared.lock() {
                    st.active = false;
                    st.fullscreen = false;
                    st.ime_active = false;
                    if session.starts_with("app-") {
                        st.app_closed_by_page = true;
                    }
                    st.dirty = true;
                }
                notify_wake(&wake);
                break;
            }
            "error" => {
                let code = v.get("code").and_then(|c| c.as_str()).unwrap_or("error");
                let msg = v.get("message").and_then(|m| m.as_str()).unwrap_or("diting error");
                eprintln!("aginx-term: diting surface '{session}' error ({code}): {msg}");
                if let Ok(mut st) = shared.lock() {
                    st.active = false;
                    st.fullscreen = false;
                    st.ime_active = false;
                    if session == "home" {
                        st.home_crashed = true;
                    } else if session.starts_with("app-") {
                        st.app_closed_by_page = true;
                        st.toast = Some((
                            "应用响应超时，已返回桌面".to_string(),
                            Instant::now() + Duration::from_millis(2400),
                        ));
                    }
                    st.last_error = Some(format!("diting 异常 ({code}): {msg}，已切回安全壳"));
                    st.dirty = true;
                }
                notify_wake(&wake);
                break;
            }
            _ => {}
        }
    }
}

fn parse_one_rect(d: &Value) -> Option<(usize, usize, usize, usize)> {
    Some((
        d.get("x")?.as_u64()? as usize,
        d.get("y")?.as_u64()? as usize,
        d.get("w")?.as_u64()? as usize,
        d.get("h")?.as_u64()? as usize,
    ))
}

/// Prefer `diting 2de225df+`'s disjoint `dirty_rects` array so SHM reads skip untouched
/// gaps between distant updates (e.g. top HUD score + bottom moving sprite); falls back
/// to legacy single `dirty` rect or full frame when absent.
fn parse_dirty_rects(v: &Value) -> Vec<(usize, usize, usize, usize)> {
    if let Some(arr) = v.get("dirty_rects").and_then(|d| d.as_array()) {
        let rects: Vec<_> = arr.iter().filter_map(parse_one_rect).collect();
        if !rects.is_empty() {
            return rects;
        }
    }
    if let Some(one) = v.get("dirty").and_then(parse_one_rect) {
        return vec![one];
    }
    Vec::new()
}

fn read_shm_rects_into(
    path: &Path,
    width: usize,
    height: usize,
    stride: usize,
    dirty_rects: &[(usize, usize, usize, usize)],
    dst: &mut [u32],
) -> std::io::Result<()> {
    let mut f = File::open(path)?;
    let full = [(0, 0, width, height)];
    let rects: &[(usize, usize, usize, usize)] = if dirty_rects.is_empty() {
        &full
    } else {
        dirty_rects
    };
    let mut raw: Vec<u8> = Vec::new();
    for &(dx, dy, dw, dh) in rects {
        let x0 = dx.min(width);
        let y0 = dy.min(height);
        let x1 = dx.saturating_add(dw).min(width);
        let y1 = dy.saturating_add(dh).min(height);
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        let row_bytes = (x1 - x0) * 4;
        if raw.len() != row_bytes {
            raw.resize(row_bytes, 0);
        }
        for y in y0..y1 {
            let off = (y * stride + x0 * 4) as u64;
            f.seek(SeekFrom::Start(off))?;
            f.read_exact(&mut raw)?;
            let dst_row = y * width + x0;
            let (chunks, _) = raw.as_chunks::<4>();
            for (d, c) in dst[dst_row..dst_row + chunks.len()].iter_mut().zip(chunks.iter()) {
                *d = u32::from_le_bytes(*c) & 0x00FF_FFFF;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps_host::{install_app_from_qr, is_app_install_qr};
    use std::fs;
    use std::os::unix::net::UnixListener;

    #[test]
    fn core_app_top_bar_is_seamless_and_draws_wechat_capsule_on_right() {
        let cfg = PhoneUiConfig::load(Path::new("/nonexistent-baize-cfg"));
        let font = [[0u8; 8]; 128];
        let (w, h) = (1080usize, 2340usize);
        let bar_h = top_bar_height(h);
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
        let bar_h = top_bar_height(h);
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
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if v.get("op").and_then(|o| o.as_str()) == Some("host_reply") {
                        replies.push(v);
                        if replies.len() == 3 {
                            break;
                        }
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
        read_shm_rects_into(&shm, w, h, w * 4, &rects, &mut dst).unwrap();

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
        map.copy_rects_into(w, h, w * 4, &rects, &mut dst_mmap)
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
        let bar_h = top_bar_height(h);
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

            // Emit ime_blur, then keep socket open until host closes cleanly
            writeln!(s, "{}", json!({ "event": "ime_blur", "session": sess })).unwrap();
            s.flush().unwrap();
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
        let (w, h) = (1080usize, 2340usize);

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
                    {
                        if let Some(d) = v["payload"]["delta"].as_i64() {
                            swipe_deltas.push(d);
                        }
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
        fs::create_dir_all(dir.join("research/duanju/assets")).unwrap();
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
        fs::write(dir.join("research/duanju/program.md.off"), "# 短剧研究\n").unwrap();
        fs::write(dir.join("research/logs/duanju.log"), "line1\nline2\n").unwrap();

        // Positive: Flow discovered and resolvable by `resolve_app_entry`
        let apps = discover_apps(&dir);
        let mr = apps
            .iter()
            .find(|a| a["id"] == "morning-report")
            .expect("morning-report flow discovered");
        assert_eq!(mr["kind"], "flow");
        assert_eq!(mr["title"], "晨报");
        assert!(resolve_app_entry(&dir, "morning-report").is_some());

        // Positive: flow_snapshot reads morning-report output and duanju paused state
        let snap_mr = flow_snapshot(&dir, "morning-report").unwrap();
        assert_eq!(snap_mr["reports"].as_array().unwrap().len(), 1);
        let snap_dj = flow_snapshot(&dir, "duanju").unwrap();
        assert_eq!(snap_dj["running"], false);
        assert_eq!(snap_dj["paused"], true);

        // Positive: toggle_research enables then pauses cleanly
        let r_on = toggle_research(&dir, "duanju", true).unwrap();
        assert_eq!(r_on["running"], true);
        assert!(dir.join("research/duanju/program.md").is_file());
        let r_off = toggle_research(&dir, "duanju", false).unwrap();
        assert_eq!(r_off["running"], false);
        assert!(dir.join("research/duanju/program.md.off").is_file());

        // Negative: invalid flow / path-traversal research name rejected
        assert!(flow_snapshot(&dir, "../etc").is_err());
        assert!(toggle_research(&dir, "../etc", true).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
