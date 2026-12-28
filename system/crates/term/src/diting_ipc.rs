//! Low-level `diting` UDS NDJSON IPC, read-only SHM `mmap`, wakeup self-pipe, and `window.baize` preload.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::ui_config::PhoneUiConfig;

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
    var commit = (p && typeof p.commit === "string") ? p.commit : "";
    var pre = (p && typeof p.preedit === "string") ? p.preedit : "";
    var el = document.activeElement;
    if (!el || (el.tagName !== "INPUT" && el.tagName !== "TEXTAREA")) {
      if (commit === "" && pre === "" && _preEl && _preText) {
        el = _preEl;
      } else {
        _preEl = null;
        _preText = "";
        return;
      }
    }
    if (_preEl !== el) {
      _preEl = el;
      _preText = "";
    }
    var v = String(el.value || "");
    if (_preText && v.length >= _preText.length && v.slice(v.length - _preText.length) === _preText) {
      v = v.slice(0, v.length - _preText.length);
    }
    var next = v + commit + pre;
    el.value = next;
    _preText = pre;
    if (!pre && document.activeElement !== el) {
      _preEl = null;
    }
    if (document.activeElement === el && el.setSelectionRange) {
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
    researchSnapshot: function(name, query){ return h.call("research_snapshot", { name: String(name || ""), query: String(query || "") }); },
    researchArchive: function(name, id){ return h.call("research_archive", { name: String(name || ""), id: Number(id || 0) }); },
    researchToggle: function(name, enabled){ return h.call("research_toggle", { name: String(name || ""), enabled: !!enabled }); },
    researchAddQuestion: function(name, question){ return h.call("research_add_question", { name: String(name || ""), question: String(question || "") }); },
    researchRunOnce: function(name){ return h.call("research_run_once", { name: String(name || "") }); },
    mailOverview: function(){ return h.call("mail_overview", {}); },
    mailAuth: function(opts){ return h.call("mail_auth", opts || {}); },
    mailVerify: function(account){ return h.call("mail_verify", { account: String(account || "") }); },
    mailSetPolicy: function(account, policy){ return h.call("mail_set_policy", { account: String(account || ""), policy: String(policy || "confirm") }); },
    mailSetProxy: function(account, proxy){ return h.call("mail_set_proxy", { account: String(account || ""), proxy: String(proxy || "") }); },
    mailRemove: function(account){ return h.call("mail_remove", { account: String(account || "") }); },
    mailInbox: function(account, folder, limit){ return h.call("mail_inbox", { account: String(account || ""), folder: String(folder || "INBOX"), limit: Number(limit || 25) }); },
    mailSearch: function(account, query, limit){ return h.call("mail_search", { account: String(account || ""), query: String(query || ""), limit: Number(limit || 25) }); },
    mailRead: function(account, uid, saveAttachments){ return h.call("mail_read", { account: String(account || ""), uid: Number(uid || 0), save_attachments: !!saveAttachments }); },
    mailSend: function(account, to, cc, subject, body){ return h.call("mail_send", { account: String(account || ""), to: String(to || ""), cc: String(cc || ""), subject: String(subject || ""), body: String(body || "") }); },
    mailApproveDraft: function(draftId){ return h.call("mail_approve_draft", { draft_id: String(draftId || "") }); },
    mailRejectDraft: function(draftId){ return h.call("mail_reject_draft", { draft_id: String(draftId || "") }); },
    gzhOverview: function(){ return h.call("gzh_overview", {}); },
    gzhEgressIp: function(){ return h.call("gzh_egress_ip", {}); },
    gzhAuth: function(opts){ return h.call("gzh_auth", opts || {}); },
    gzhVerify: function(account){ return h.call("gzh_verify", { account: String(account || "") }); },
    gzhSetPolicy: function(account, policy){ return h.call("gzh_set_policy", { account: String(account || ""), policy: String(policy || "draft_only") }); },
    gzhSetProxy: function(account, proxy){ return h.call("gzh_set_proxy", { account: String(account || ""), proxy: String(proxy || "") }); },
    gzhUpdateProfile: function(opts){ return h.call("gzh_update_profile", opts || {}); },
    gzhRemove: function(account){ return h.call("gzh_remove", { account: String(account || "") }); },
    gzhDrafts: function(account, count){ return h.call("gzh_drafts", { account: String(account || ""), count: Number(count || 15) }); },
    gzhDraftGet: function(account, mediaId){ return h.call("gzh_draft_get", { account: String(account || ""), media_id: String(mediaId || "") }); },
    gzhDraftDelete: function(account, mediaId){ return h.call("gzh_draft_delete", { account: String(account || ""), media_id: String(mediaId || "") }); },
    gzhSwapCover: function(account, mediaId, coverPath){ return h.call("gzh_swap_cover", { account: String(account || ""), media_id: String(mediaId || ""), cover_path: String(coverPath || "") }); },
    gzhMaterials: function(account, count){ return h.call("gzh_materials", { account: String(account || ""), count: Number(count || 12) }); },
    gzhPublished: function(account, count){ return h.call("gzh_published", { account: String(account || ""), count: Number(count || 10) }); },
    gzhPublish: function(account, mediaId, title){ return h.call("gzh_publish", { account: String(account || ""), media_id: String(mediaId || ""), title: String(title || "") }); },
    gzhPublishStatus: function(account, publishId){ return h.call("gzh_publish_status", { account: String(account || ""), publish_id: String(publishId || "") }); },
    gzhApproveRequest: function(requestId){ return h.call("gzh_approve_request", { request_id: String(requestId || "") }); },
    gzhRejectRequest: function(requestId){ return h.call("gzh_reject_request", { request_id: String(requestId || "") }); },
    dyOverview: function(){ return h.call("dy_overview", {}); },
    dyTrending: function(limit, filter){ return h.call("dy_trending", { limit: Number(limit || 30), filter: String(filter || "") }); },
    dySearch: function(query, limit){ return h.call("dy_search", { query: String(query || ""), limit: Number(limit || 4) }); },
    dyParse: function(input, download, transcribe){ return h.call("dy_parse", { input: String(input || ""), download: !!download, transcribe: !!transcribe }); },
    dyDownload: function(awemeId){ return h.call("dy_download", { aweme_id: String(awemeId || "") }); },
    dyTranscribe: function(awemeId){ return h.call("dy_transcribe", { aweme_id: String(awemeId || "") }); },
    dyDelete: function(awemeId){ return h.call("dy_delete", { aweme_id: String(awemeId || "") }); },
    dyRadarAdd: function(topic){ return h.call("dy_radar_add", { topic: String(topic || "") }); },
    dyRadarRemove: function(topic){ return h.call("dy_radar_remove", { topic: String(topic || "") }); },
    dyRadarScan: function(topic){ return h.call("dy_radar_scan", { topic: String(topic || "") }); },
    dyCreatorStatus: function(){ return h.call("dy_creator_status", {}); },
    dyCreatorQr: function(force){ return h.call("dy_creator_qr", { force: !!force }); },
    dyCreatorPoll: function(){ return h.call("dy_creator_poll", {}); },
    dyCreator2faSms: function(){ return h.call("dy_creator_2fa_sms", {}); },
    dyCreator2faVerify: function(code){ return h.call("dy_creator_2fa_verify", { code: String(code || "") }); },
    dyCreatorLogout: function(){ return h.call("dy_creator_logout", {}); },
    dyCreatorPersona: function(persona){ return h.call("dy_creator_persona", { persona: String(persona || "") }); },
    dyCreatorBrandKb: function(kb){ return h.call("dy_creator_brand_kb", { kb: String(kb || "") }); },
    dyCreatorVideos: function(count){ return h.call("dy_creator_videos", { count: Number(count || 20) }); },
    dyCommentsSync: function(itemId, count){ return h.call("dy_comments_sync", { item_id: String(itemId || ""), count: Number(count || 30) }); },
    dyCommentDraft: function(commentId, reply, category){ return h.call("dy_comment_draft", { comment_id: String(commentId || ""), reply: String(reply || ""), category: String(category || "") }); },
    dyCommentSend: function(commentId, reply){ return h.call("dy_comment_send", { comment_id: String(commentId || ""), reply: String(reply || "") }); },
    dyCommentIgnore: function(commentId){ return h.call("dy_comment_ignore", { comment_id: String(commentId || "") }); },
    dyPublishPrepare: function(opts){ return h.call("dy_publish_prepare", opts || {}); },
    dyPublishUpdate: function(opts){ return h.call("dy_publish_update", opts || {}); },
    dyPublishSubmit: function(id, mode){ return h.call("dy_publish_submit", { id: String(id || ""), mode: String(mode || "") }); },
    dyPublishCancel: function(id){ return h.call("dy_publish_cancel", { id: String(id || "") }); },
    dyAutoConfig: function(opts){ return h.call("dy_auto_config", opts || {}); },
    dyAutoRun: function(force, dryRun){ return h.call("dy_auto_run", { force: force !== false, dry_run: !!dryRun }); }
  };
})();"#;

pub fn resolve_diting_socket() -> PathBuf {
    if let Ok(v) = std::env::var("DITING_UI_SOCKET")
        && !v.trim().is_empty()
    {
        return PathBuf::from(v);
    }
    PathBuf::from(DEFAULT_DITING_UI_SOCKET)
}

#[derive(Debug, Clone)]
pub(crate) struct PendingHostCall {
    pub session: String,
    pub id: Value,
    pub method: String,
    pub params: Value,
}

#[derive(Debug, Clone)]
pub(crate) struct AsyncHostReply {
    pub session: String,
    pub id: Value,
    pub ok: bool,
    pub payload: Value,
}

#[derive(Debug, Default)]
pub(crate) struct SurfaceShared {
    pub active: bool,
    pub fullscreen: bool,
    pub session: String,
    pub title: String,
    pub shm_path: Option<PathBuf>,
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub pixels: Vec<u32>,
    /// True once at least one `frame_ready` has populated `pixels` (prevents black-frame flash
    /// between `open_surface`/`opened` and the first painted frame).
    pub has_frame: bool,
    pub dirty: bool,
    pub toast: Option<(String, Instant)>,
    pub last_error: Option<String>,
    pub pending_calls: Vec<PendingHostCall>,
    /// Set when an `app-*` surface requests close so `poll_with_host` returns cleanly to Home.
    pub app_closed_by_page: bool,
    /// Set when `session == "home"` itself errors/disconnects so we stay on Safe Shell.
    pub home_crashed: bool,
    /// True while a `<input>` / `<textarea>` inside the active `diting` surface holds focus.
    pub ime_active: bool,
    pub ime_value: String,
    pub ime_preedit: String,
    pub ime_input_type: String,
}

/// Non-blocking Unix self-pipe used by `reader_loop` and async RPC worker threads
/// to wake `aginx-term`'s main `libc::poll()` loop in <1ms instead of waiting for
/// the idle poll timeout.
pub(crate) struct WakePipe {
    read_fd: RawFd,
    write_fd: RawFd,
}

impl WakePipe {
    pub fn new() -> Option<Self> {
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

    pub fn read_fd(&self) -> RawFd {
        self.read_fd
    }

    pub fn notify(&self) {
        let byte: u8 = 1;
        let _ = unsafe {
            libc::write(
                self.write_fd,
                &byte as *const u8 as *const libc::c_void,
                1,
            )
        };
    }

    pub fn drain(&self) {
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

pub(crate) fn notify_wake(wake: &Option<Arc<WakePipe>>) {
    if let Some(w) = wake {
        w.notify();
    }
}

/// Persistent read-only `mmap` over `diting`'s XRGB8888 SHM file.
/// Eliminates per-frame `open()` + up to 4,418 `seek()`/`read()` syscalls and heap allocations.
pub(crate) struct ShmMapping {
    path: PathBuf,
    ino: u64,
    ptr: *const u8,
    len: usize,
}

impl ShmMapping {
    pub fn open(path: &Path, min_bytes: usize) -> std::io::Result<Self> {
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

    pub fn matches(&self, path: &Path, min_bytes: usize) -> bool {
        if self.path != path || self.len < min_bytes {
            return false;
        }
        std::fs::metadata(path)
            .map(|m| m.ino() == self.ino && (m.len() as usize) >= min_bytes)
            .unwrap_or(false)
    }

    pub fn copy_rects_into(
        &self,
        width: usize,
        height: usize,
        stride: usize,
        dirty_rects: &[(usize, usize, usize, usize)],
        dst: &mut [u32],
    ) -> std::io::Result<()> {
        let min_bytes = height.checked_mul(stride).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "size overflow")
        })?;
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

pub(crate) fn read_state_map(path: &Path) -> Map<String, Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub(crate) fn write_state_map(path: &Path, map: &Map<String, Value>) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_string_pretty(map).unwrap_or_else(|_| "{}".into()),
    )?;
    std::fs::rename(&tmp, path)
}

pub(crate) fn theme_payload(cfg: &PhoneUiConfig) -> Value {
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

pub(crate) fn reader_loop(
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
                if let Ok(mut st) = shared.lock()
                    && st.session == session
                    && st.active
                {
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
                let Some(shm_path) = shm.filter(|_| fmt == "xrgb8888" && rw > 0 && rh > 0) else {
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
                };
                local_shm = Some((shm_path.clone(), rw, rh, stride));
                shm_map = rh
                    .checked_mul(stride)
                    .and_then(|min_bytes| ShmMapping::open(&shm_path, min_bytes).ok());
                if let Ok(mut st) = shared.lock() {
                    st.shm_path = Some(shm_path);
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
                        st.toast = Some((
                            msg.to_string(),
                            Instant::now() + Duration::from_millis(2800),
                        ));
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
                let msg = v
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("diting error");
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
/// gaps between distant updates; falls back to legacy single `dirty` rect or full frame.
pub(crate) fn parse_dirty_rects(v: &Value) -> Vec<(usize, usize, usize, usize)> {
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

pub(crate) fn read_shm_rects_into(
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
