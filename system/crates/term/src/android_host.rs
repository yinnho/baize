//! Built-in Android Container (`Mode::Android`) DRM surface + multi-touch bridge for `aginx-term` (M2).
//!
//! - Zero-copy reads the double-buffered `XRGB8888` framebuffer `mmap`'d at
//!   `/run/baize-android/fb.bin` published by `aginx-android`'s pure-Rust Wayland bridge.
//! - Forwards full multi-touch (`D`/`M`/`U`) over Unix datagram socket `/run/baize-android/input.sock`.
//! - Supports Baize system gestures:
//!   - Bottom-edge swipe up -> return to Baize Desktop (auto-freezes Android to 0% CPU).
//!   - Left-edge swipe right -> Android `KEYCODE_BACK` (4).

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixDatagram, UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::gfx::{blend_rgb, fill_rect, ui_text_centered};
use crate::ime_ui::KeyboardMode;
use crate::input::{Dir, InputEvent, KeyEvent};
use crate::pinyin;

pub const ANDROID_BIN: &str = "/var/bin/aginx-android";
pub const ANDROID_FB_PATH: &str = "/run/baize-android/fb.bin";
pub const ANDROID_INPUT_SOCK: &str = "/run/baize-android/input.sock";
pub const ANDROID_SHELL_SOCK: &str = "/run/baize-android/xdg/shell.sock";
pub const ANDROID_IME_SOCK: &str = "/run/baize-android/xdg/ime.sock";
pub const ANDROID_CAPSULE_UID_FILE: &str = "/run/baize-android/capsule.uid";
const ANDROID_PACKAGES_LIST: &str = "/var/lib/baize-android/runtime/rootfs/data/system/packages.list";
pub const ANDROID_INIT_PID: &str = "/run/baize-android/init.pid";
pub const ANDROID_FOREGROUND_LOCK: &str = "/run/baize-android/foreground.lock";
pub const ANDROID_KEEP_ALIVE_FLAG: &str = "/home/android/keep_alive";
const FB_MAGIC: u32 = 0x425A_4146; // "BZAF"
const FB_HEADER_BYTES: usize = 64;
const MAX_IME_TX_QUEUE: usize = 128;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CapsuleBridgePoll {
    pub redraw: bool,
    pub exit_to_desktop: bool,
    pub ime_just_shown: bool,
    pub ime_reconfigured: bool,
    pub ime_just_hidden: bool,
}

fn parse_capsule_uid_from_packages_list(raw: &str) -> Option<u32> {
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        if parts.next() == Some("com.baize.capsule") {
            if let Some(uid) = parts.next().and_then(|s| s.parse::<u32>().ok()) {
                if uid >= 10_000 {
                    return Some(uid);
                }
            }
        }
    }
    None
}

fn resolve_expected_capsule_uid() -> Option<u32> {
    if let Ok(raw) = std::fs::read_to_string(ANDROID_CAPSULE_UID_FILE) {
        if let Ok(uid) = raw.trim().parse::<u32>() {
            if uid >= 10_000 {
                return Some(uid);
            }
        }
    }
    std::fs::read_to_string(ANDROID_PACKAGES_LIST)
        .ok()
        .and_then(|raw| parse_capsule_uid_from_packages_list(&raw))
}

#[cfg(target_os = "linux")]
fn unix_stream_peer_cred(stream: &UnixStream) -> Option<(u32, i32)> {
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    if rc == 0 {
        Some((cred.uid, cred.pid))
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn is_host_pid_namespace(peer_pid: i32) -> bool {
    if peer_pid <= 0 {
        return false;
    }
    let self_ns = std::fs::read_link("/proc/self/ns/pid").ok();
    let peer_ns = std::fs::read_link(format!("/proc/{peer_pid}/ns/pid")).ok();
    matches!((self_ns, peer_ns), (Some(a), Some(b)) if a == b)
}

#[cfg(target_os = "macos")]
fn unix_stream_peer_cred(stream: &UnixStream) -> Option<(u32, i32)> {
    let mut euid: libc::uid_t = 0;
    let mut egid: libc::gid_t = 0;
    let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut euid, &mut egid) };
    if rc == 0 {
        Some((euid, 0))
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
fn is_host_pid_namespace(_peer_pid: i32) -> bool {
    true
}

pub(crate) fn is_authorized_capsule_peer(
    peer_uid: u32,
    same_pid_ns: bool,
    capsule_uid: Option<u32>,
    host_euid: u32,
) -> bool {
    // Container processes run in a separate PID namespace; never grant host-euid trust
    // to a containerized uid=0 process (e.g. Android adbd/init).
    if peer_uid == host_euid {
        same_pid_ns
    } else {
        capsule_uid == Some(peer_uid)
    }
}

fn verify_peer_stream(stream: &UnixStream) -> bool {
    let Some((peer_uid, peer_pid)) = unix_stream_peer_cred(stream) else {
        return false;
    };
    let host_euid = unsafe { libc::geteuid() as u32 };
    let cap_uid = resolve_expected_capsule_uid();
    let same_ns = peer_uid == host_euid && is_host_pid_namespace(peer_pid);
    let ok = is_authorized_capsule_peer(peer_uid, same_ns, cap_uid, host_euid);
    if !ok {
        eprintln!(
            "aginx-term: rejected unauthorized Android bridge peer uid={peer_uid} pid={peer_pid} (expected={cap_uid:?})"
        );
    }
    ok
}

fn bind_world_uds(path: &Path) -> Option<UnixListener> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
        // Sticky bit (1777) prevents unprivileged container UIDs from unlinking/spoofing
        // root-owned sockets while still letting com.baize.capsule (UID 10xxx) connect.
        let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o1777));
    }
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path).ok()?;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o666));
    let _ = listener.set_nonblocking(true);
    Some(listener)
}

/// Non-blocking, kernel `SO_PEERCRED`-authenticated host bridge for `com.baize.capsule`
/// (`/run/baize-android/xdg/{shell,ime}.sock`).
struct CapsuleBridge {
    shell_path: PathBuf,
    ime_path: PathBuf,
    shell_listener: Option<UnixListener>,
    ime_listener: Option<UnixListener>,
    ime_client: Option<UnixStream>,
    ime_rx_buf: Vec<u8>,
    ime_tx_queue: VecDeque<Vec<u8>>,
    ime_tx_offset: usize,
    last_sent_height_px: usize,
    ime_visible: bool,
    ime_single_line: bool,
    ime_password: bool,
    ime_number: bool,
    ime_has_text: bool,
}

impl CapsuleBridge {
    fn bind(shell_path: PathBuf, ime_path: PathBuf) -> Self {
        let shell_listener = bind_world_uds(&shell_path);
        let ime_listener = bind_world_uds(&ime_path);
        Self {
            shell_path,
            ime_path,
            shell_listener,
            ime_listener,
            ime_client: None,
            ime_rx_buf: Vec::new(),
            ime_tx_queue: VecDeque::new(),
            ime_tx_offset: 0,
            last_sent_height_px: 0,
            ime_visible: false,
            ime_single_line: true,
            ime_password: false,
            ime_number: false,
            ime_has_text: false,
        }
    }

    #[cfg(test)]
    fn disabled() -> Self {
        Self {
            shell_path: PathBuf::new(),
            ime_path: PathBuf::new(),
            shell_listener: None,
            ime_listener: None,
            ime_client: None,
            ime_rx_buf: Vec::new(),
            ime_tx_queue: VecDeque::new(),
            ime_tx_offset: 0,
            last_sent_height_px: 0,
            ime_visible: false,
            ime_single_line: true,
            ime_password: false,
            ime_number: false,
            ime_has_text: false,
        }
    }

    fn drop_ime_client(&mut self) {
        self.ime_client = None;
        self.ime_rx_buf.clear();
        self.ime_tx_queue.clear();
        self.ime_tx_offset = 0;
        self.last_sent_height_px = 0;
    }

    /// Flush queued outbound JSON lines without blocking DRM frames (survives `WouldBlock`).
    fn flush_ime_tx(&mut self) {
        while let Some(front) = self.ime_tx_queue.front() {
            let Some(ref mut stream) = self.ime_client else {
                self.ime_tx_queue.clear();
                self.ime_tx_offset = 0;
                return;
            };
            let slice = &front[self.ime_tx_offset..];
            match stream.write(slice) {
                Ok(0) => {
                    self.drop_ime_client();
                    return;
                }
                Ok(n) => {
                    self.ime_tx_offset += n;
                    if self.ime_tx_offset >= front.len() {
                        self.ime_tx_queue.pop_front();
                        self.ime_tx_offset = 0;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    self.drop_ime_client();
                    return;
                }
            }
        }
    }

    fn send_ime_json(&mut self, val: &Value) {
        if self.ime_client.is_none() {
            return;
        }
        let mut line = match serde_json::to_string(val) {
            Ok(s) => s.into_bytes(),
            Err(_) => return,
        };
        line.push(b'\n');
        if self.ime_tx_queue.len() >= MAX_IME_TX_QUEUE {
            self.ime_tx_queue.pop_front();
            self.ime_tx_offset = 0;
        }
        self.ime_tx_queue.push_back(line);
        self.flush_ime_tx();
    }

    fn sync_height_if_needed(&mut self, kb_height_px: usize) {
        if kb_height_px >= 200
            && self.ime_client.is_some()
            && self.last_sent_height_px != kb_height_px
        {
            self.last_sent_height_px = kb_height_px;
            self.send_ime_json(&json!({ "cmd": "height", "px": kb_height_px }));
        }
    }

    fn poll(&mut self, kb_height_px: usize) -> CapsuleBridgePoll {
        let mut out = CapsuleBridgePoll::default();

        // 1. Poll one-shot `shell.sock` connections from `BaizeHomeActivity` (auth + 5ms cap)
        if let Some(ref listener) = self.shell_listener {
            for _ in 0..4 {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        if !verify_peer_stream(&stream) {
                            continue;
                        }
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(5)));
                        let mut buf = [0u8; 512];
                        if let Ok(n) = stream.read(&mut buf) {
                            if n > 0 {
                                let text = String::from_utf8_lossy(&buf[..n]);
                                for line in text.lines() {
                                    if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                                        // Only explicit user/app-exit Home events exit to Desktop;
                                        // implicit cold-boot resumes are strictly ignored.
                                        if v.get("event").and_then(|e| e.as_str()) == Some("home")
                                            && v.get("explicit")
                                                .and_then(|b| b.as_bool())
                                                .unwrap_or(false)
                                        {
                                            out.exit_to_desktop = true;
                                        }
                                    }
                                }
                            }
                        }
                        if out.exit_to_desktop {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
        }

        // 2. Accept authenticated persistent `ime.sock` connection from `BaizeImeService`
        let mut accepted_ime: Option<UnixStream> = None;
        if let Some(ref listener) = self.ime_listener {
            while let Ok((stream, _)) = listener.accept() {
                if !verify_peer_stream(&stream) {
                    continue;
                }
                let _ = stream.set_nonblocking(true);
                accepted_ime = Some(stream);
            }
        }
        if let Some(stream) = accepted_ime {
            self.drop_ime_client();
            self.ime_client = Some(stream);
        }
        self.sync_height_if_needed(kb_height_px);
        self.flush_ime_tx();

        // 3. Drain non-blocking raw UTF-8 byte buffer from `BaizeImeService`
        let mut disconnected = false;
        if let Some(ref mut stream) = self.ime_client {
            let mut tmp = [0u8; 2048];
            loop {
                match stream.read(&mut tmp) {
                    Ok(0) => {
                        disconnected = true;
                        break;
                    }
                    Ok(n) => {
                        self.ime_rx_buf.extend_from_slice(&tmp[..n]);
                        if self.ime_rx_buf.len() > 16 * 1024 {
                            self.ime_rx_buf.clear();
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }

        while let Some(nl) = self.ime_rx_buf.iter().position(|&b| b == b'\n') {
            let raw_line: Vec<u8> = self.ime_rx_buf.drain(..=nl).collect();
            let line = String::from_utf8_lossy(&raw_line).trim().to_string();
            if line.is_empty() {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            match v.get("event").and_then(|e| e.as_str()) {
                Some("show") => {
                    let was = self.ime_visible;
                    self.ime_visible = true;
                    self.ime_single_line = v
                        .get("single_line")
                        .and_then(|b| b.as_bool())
                        .unwrap_or(true);
                    self.ime_password = v
                        .get("password")
                        .and_then(|b| b.as_bool())
                        .unwrap_or(false);
                    self.ime_number = v
                        .get("number")
                        .and_then(|b| b.as_bool())
                        .unwrap_or(false);
                    self.ime_has_text = v
                        .get("has_text")
                        .and_then(|b| b.as_bool())
                        .unwrap_or(false);
                    self.sync_height_if_needed(kb_height_px);
                    out.redraw = true;
                    out.ime_reconfigured = true;
                    if !was {
                        out.ime_just_shown = true;
                    }
                }
                Some("state") => {
                    if let Some(ht) = v.get("has_text").and_then(|b| b.as_bool()) {
                        if self.ime_has_text != ht {
                            self.ime_has_text = ht;
                            out.redraw = true;
                        }
                    }
                }
                Some("hide") => {
                    if self.ime_visible {
                        self.ime_visible = false;
                        out.redraw = true;
                        out.ime_just_hidden = true;
                    }
                }
                Some("ready") => {
                    self.sync_height_if_needed(kb_height_px);
                }
                _ => {}
            }
        }

        if disconnected {
            self.drop_ime_client();
            if self.ime_visible {
                self.ime_visible = false;
                out.redraw = true;
                out.ime_just_hidden = true;
            }
        }

        out
    }
}

impl Drop for CapsuleBridge {
    fn drop(&mut self) {
        if !self.shell_path.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&self.shell_path);
        }
        if !self.ime_path.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&self.ime_path);
        }
    }
}

pub(crate) fn should_keep_alive_in_background(flag_path: &Path) -> bool {
    flag_path.is_file()
}

fn set_foreground_lock(active: bool) {
    let p = Path::new(ANDROID_FOREGROUND_LOCK);
    if active {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(p, format!("{}\n", std::process::id()));
    } else {
        let _ = std::fs::remove_file(p);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AndroidTouchAction {
    None,
    ExitToDesktop,
}

struct MappedFb {
    _file: File,
    ptr: *const u8,
    len: usize,
    width: usize,
    height: usize,
    slot_bytes: usize,
}

impl MappedFb {
    fn try_open(path: &Path) -> Option<Self> {
        let file = OpenOptions::new().read(true).open(path).ok()?;
        let len = file.metadata().ok()?.len() as usize;
        if len < FB_HEADER_BYTES + 4096 {
            return None;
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
        if ptr == libc::MAP_FAILED {
            return None;
        }
        let p = ptr as *const u8;
        let (magic, w, h) = unsafe {
            let hdr = p as *const u32;
            (*hdr.add(0), *hdr.add(1) as usize, *hdr.add(2) as usize)
        };
        let slot_bytes = w
            .checked_mul(h)
            .and_then(|px| px.checked_mul(4));
        let total_needed = slot_bytes
            .and_then(|sb| sb.checked_mul(2))
            .and_then(|dbl| FB_HEADER_BYTES.checked_add(dbl));
        let valid = magic == FB_MAGIC
            && w > 0
            && h > 0
            && w <= 8192
            && h <= 8192
            && total_needed.is_some_and(|need| need <= len);
        let Some(slot_bytes) = slot_bytes.filter(|_| valid) else {
            unsafe {
                libc::munmap(ptr, len);
            }
            return None;
        };
        Some(Self {
            _file: file,
            ptr: p,
            len,
            width: w,
            height: h,
            slot_bytes,
        })
    }

    fn frame_seq(&self) -> u64 {
        unsafe {
            let seq_ptr = self.ptr.add(24) as *const AtomicU64;
            (*seq_ptr).load(Ordering::Acquire)
        }
    }

    fn active_slot_pixels(&self) -> &[u32] {
        let slot = unsafe {
            let slot_ptr = (self.ptr as *const std::sync::atomic::AtomicU32).add(5);
            ((*slot_ptr).load(Ordering::Acquire) as usize) & 1
        };
        let off = FB_HEADER_BYTES + slot * self.slot_bytes;
        unsafe {
            std::slice::from_raw_parts(
                self.ptr.add(off) as *const u32,
                self.width * self.height,
            )
        }
    }
}

impl Drop for MappedFb {
    fn drop(&mut self) {
        unsafe {
            if !self.ptr.is_null() && self.len > 0 {
                libc::munmap(self.ptr as *mut libc::c_void, self.len);
            }
        }
    }
}

pub struct AndroidSession {
    fb: Option<MappedFb>,
    last_seq: u64,
    last_probe: Instant,
    opened_at: Instant,
    input_sock: Option<UnixDatagram>,
    bridge: CapsuleBridge,
    status_line: String,
    target_title: Option<String>,
    // Slot-0 gesture tracking for Baize Home (bottom swipe-up) & Android Back (left-edge swipe-right)
    slot0_down_x: usize,
    slot0_down_y: usize,
    slot0_gesture_edge: u8, // 0 = normal touch, 1 = bottom edge (Home), 2 = left edge (Back)
    slot0_consumed: bool,
}

impl AndroidSession {
    pub fn open() -> Self {
        Self::open_app(None, None)
    }

    /// Open the Android runtime directly into a specific installed package (e.g. `com.tencent.mm` / 「微信」),
    /// or the container overview when `package` is `None`.
    pub fn open_app(package: Option<String>, title: Option<String>) -> Self {
        set_foreground_lock(true);
        let input_sock = UnixDatagram::unbound().ok().inspect(|s| {
            let _ = s.set_nonblocking(true);
        });
        let bridge = CapsuleBridge::bind(
            PathBuf::from(ANDROID_SHELL_SOCK),
            PathBuf::from(ANDROID_IME_SOCK),
        );
        let status_line = ensure_container_running(package.as_deref(), title.as_deref());
        let fb = MappedFb::try_open(Path::new(ANDROID_FB_PATH));
        Self {
            fb,
            last_seq: 0,
            last_probe: Instant::now() - Duration::from_secs(1),
            opened_at: Instant::now(),
            input_sock,
            bridge,
            status_line,
            target_title: title,
            slot0_down_x: 0,
            slot0_down_y: 0,
            slot0_gesture_edge: 0,
            slot0_consumed: false,
        }
    }

    /// Poll `BaizeHomeActivity` (`shell.sock`) and `BaizeImeService` (`ime.sock`) events,
    /// scaling DRM keyboard height into Android framebuffer pixel coordinates (D14).
    pub fn poll_bridge_events(
        &mut self,
        kb_height_px: usize,
        screen_h: usize,
    ) -> CapsuleBridgePoll {
        let scaled_kb_h = match self.fb {
            Some(ref fb) if screen_h > 0 && fb.height != screen_h => {
                (kb_height_px * fb.height) / screen_h
            }
            _ => kb_height_px,
        };
        self.bridge.poll(scaled_kb_h)
    }

    pub fn ime_visible(&self) -> bool {
        self.bridge.ime_visible
    }

    pub fn ime_password(&self) -> bool {
        self.bridge.ime_password
    }

    pub fn ime_number(&self) -> bool {
        self.bridge.ime_number
    }

    pub fn ime_kb_mode(&self) -> KeyboardMode {
        KeyboardMode::Web {
            single_line: self.bridge.ime_single_line,
            has_text: self.bridge.ime_has_text,
        }
    }

    /// Sample average luminance of the live Android surface just above the keyboard top edge
    /// so `BaizeIME` automatically matches dark-mode apps (e.g. dark WeChat) vs light-mode apps.
    pub fn sample_surface_is_dark(&self, kb_top_y: usize, screen_h: usize) -> bool {
        let Some(ref fb) = self.fb else {
            return true;
        };
        if fb.frame_seq() == 0 || fb.width == 0 || fb.height == 0 {
            return true;
        }
        let fb_top = if screen_h > 0 {
            (kb_top_y * fb.height) / screen_h
        } else {
            kb_top_y
        };
        let sample_y = fb_top.saturating_sub(24).min(fb.height - 1);
        let row = &fb.active_slot_pixels()[sample_y * fb.width..(sample_y + 1) * fb.width];
        let mut luma_sum: u64 = 0;
        let samples = 16usize;
        for i in 0..samples {
            let x = ((i * 2 + 1) * fb.width) / (samples * 2);
            let px = row[x.min(fb.width - 1)];
            let r = ((px >> 16) & 0xFF) as u64;
            let g = ((px >> 8) & 0xFF) as u64;
            let b = (px & 0xFF) as u64;
            luma_sum += (r * 299 + g * 587 + b * 114) / 1000;
        }
        (luma_sum / samples as u64) < 90
    }

    pub fn ime_send_commit(&mut self, text: &str, preedit: &str) {
        if !text.is_empty() || !preedit.is_empty() {
            self.bridge.ime_has_text = true;
        }
        self.bridge.send_ime_json(&json!({
            "cmd": "commit",
            "text": text,
            "preedit": preedit,
        }));
    }

    pub fn ime_send_composing(&mut self, preedit: &str) {
        if !preedit.is_empty() {
            self.bridge.ime_has_text = true;
        }
        self.bridge.send_ime_json(&json!({
            "cmd": "composing",
            "text": preedit,
        }));
    }

    pub fn ime_send_hide(&mut self) {
        self.bridge.ime_visible = false;
        self.bridge.send_ime_json(&json!({ "cmd": "hide" }));
    }

    pub fn ime_send_key_event(&mut self, ime: &mut pinyin::Ime, ev: &InputEvent) {
        match ev {
            InputEvent::Text(s) => {
                if !s.is_empty() {
                    self.ime_send_commit(s, "");
                }
            }
            InputEvent::Key(KeyEvent::Backspace) => {
                self.bridge.send_ime_json(&json!({ "cmd": "backspace" }));
            }
            InputEvent::Key(KeyEvent::Enter) => {
                ime.clear();
                self.bridge.send_ime_json(&json!({ "cmd": "enter" }));
            }
            InputEvent::Key(KeyEvent::Esc) => {
                ime.clear();
                self.ime_send_hide();
            }
            InputEvent::Key(KeyEvent::Tab) => {
                self.bridge.send_ime_json(&json!({ "cmd": "key", "code": 61 }));
            }
            InputEvent::Key(KeyEvent::Arrow(dir)) => {
                let code = match dir {
                    Dir::Up => 19,
                    Dir::Down => 20,
                    Dir::Left => 21,
                    Dir::Right => 22,
                };
                self.bridge.send_ime_json(&json!({ "cmd": "key", "code": code }));
            }
            InputEvent::Key(KeyEvent::Ctrl(_)) => {}
        }
    }

    /// Switch an already-open Android session directly to a target package.
    pub fn launch_package(&mut self, pkg: &str, title: Option<&str>) {
        if let Some(t) = title {
            self.target_title = Some(t.to_string());
        }
        spawn_launch_package(pkg.to_string());
    }

    /// Check whether a new rendered frame has been published by Android (`frame_seq` changed).
    pub fn poll_new_frame(&mut self) -> bool {
        if self.fb.is_none() {
            if self.last_probe.elapsed() >= Duration::from_millis(250) {
                self.last_probe = Instant::now();
                self.fb = MappedFb::try_open(Path::new(ANDROID_FB_PATH));
                if self.fb.is_some() {
                    return true;
                }
                // Periodically refresh boot loading pulse
                return true;
            }
            return false;
        }
        if let Some(ref fb) = self.fb {
            let seq = fb.frame_seq();
            if seq != self.last_seq {
                self.last_seq = seq;
                return true;
            }
        }
        false
    }

    /// Composite the latest Android frame directly into the DRM backbuffer (`XRGB8888`).
    pub fn blit_to_drm(
        &mut self,
        dst: &mut [u32],
        pitch: usize,
        w: usize,
        h: usize,
        font: &[[u8; 8]; 128],
    ) {
        let mut drew_frame = false;
        if let Some(ref fb) = self.fb {
            let seq = fb.frame_seq();
            if seq > 0 {
                self.last_seq = seq;
                let src = fb.active_slot_pixels();
                let sw = fb.width;
                let sh = fb.height;
                if sw == w && sh == h {
                    for y in 0..h {
                        let s_off = y * sw;
                        let d_off = y * pitch;
                        dst[d_off..d_off + w].copy_from_slice(&src[s_off..s_off + w]);
                    }
                } else {
                    // Nearest-neighbor scale to fit screen dimensions cleanly
                    for y in 0..h {
                        let sy = (y * sh) / h.max(1);
                        let s_row = &src[sy * sw..(sy + 1) * sw];
                        let d_row = &mut dst[y * pitch..y * pitch + w];
                        for x in 0..w {
                            let sx = (x * sw) / w.max(1);
                            d_row[x] = s_row[sx];
                        }
                    }
                }
                drew_frame = true;
            }
        }

        if !drew_frame {
            fill_rect(dst, pitch, w, h, 0, 0, w as i32, h as i32, 0x000D_131C);
            let secs = self.opened_at.elapsed().as_secs();
            let dots = ".".repeat(((secs % 3) + 1) as usize);
            let title = match self.target_title.as_deref().filter(|s| !s.is_empty()) {
                Some(app) => format!("正在打开 {app}{dots}"),
                None => format!("安卓环境启动中{dots}"),
            };
            let cx = (w / 2) as i32;
            ui_text_centered(
                dst,
                pitch,
                w,
                h,
                font,
                cx,
                (h / 2).saturating_sub(40) as i32,
                &title,
                38.0,
                0,
                true,
                0x00EC_F2F8,
            );
            ui_text_centered(
                dst,
                pitch,
                w,
                h,
                font,
                cx,
                (h / 2 + 28) as i32,
                &self.status_line,
                22.0,
                0,
                false,
                0x008B_9BB4,
            );
            ui_text_centered(
                dst,
                pitch,
                w,
                h,
                font,
                cx,
                (h.saturating_sub(96)) as i32,
                "底部上滑返回白泽桌面",
                20.0,
                0,
                false,
                0x0064_748B,
            );
        }

        // Subtle translucent Home gesture indicator pill at bottom center (hidden when BaizeIME is up)
        if !self.bridge.ime_visible {
            let bar_w = 240usize.min(w / 3);
            let bar_h = 8usize;
            let bx = (w.saturating_sub(bar_w)) / 2;
            let by = h.saturating_sub(20);
            for yy in by..(by + bar_h).min(h) {
                let row = yy * pitch;
                for xx in bx..(bx + bar_w).min(w) {
                    dst[row + xx] = blend_rgb(dst[row + xx], 0x00FF_FFFF, 150);
                }
            }
        }
    }

    fn send_input_msg(&self, msg: &str) {
        if let Some(ref sock) = self.input_sock {
            let _ = sock.send_to(msg.as_bytes(), ANDROID_INPUT_SOCK);
        }
    }

    fn map_xy(&self, x: usize, y: usize, w: usize, h: usize) -> (i32, i32) {
        if let Some(ref fb) = self.fb {
            let mx = ((x as u64) * (fb.width as u64) / (w.max(1) as u64)) as i32;
            let my = ((y as u64) * (fb.height as u64) / (h.max(1) as u64)) as i32;
            (mx.clamp(0, fb.width as i32 - 1), my.clamp(0, fb.height as i32 - 1))
        } else {
            (x as i32, y as i32)
        }
    }

    pub fn handle_touch_down(&mut self, slot: u8, x: usize, y: usize, w: usize, h: usize) {
        if slot == 0 {
            self.slot0_down_x = x;
            self.slot0_down_y = y;
            self.slot0_consumed = false;
            if y >= h.saturating_sub(44) {
                self.slot0_gesture_edge = 1; // bottom Home swipe candidate
                return;
            } else if x <= 24 && y > 80 && y < h.saturating_sub(80) {
                self.slot0_gesture_edge = 2; // left-edge Back swipe candidate
                return;
            } else {
                self.slot0_gesture_edge = 0;
            }
        }
        let (mx, my) = self.map_xy(x, y, w, h);
        self.send_input_msg(&format!("D {slot} {mx} {my}"));
    }

    pub fn handle_touch_move(
        &mut self,
        slot: u8,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
    ) -> AndroidTouchAction {
        if slot == 0 && self.slot0_gesture_edge != 0 {
            if self.slot0_consumed {
                return AndroidTouchAction::None;
            }
            if self.slot0_gesture_edge == 1 && y + 110 < self.slot0_down_y {
                self.slot0_consumed = true;
                return AndroidTouchAction::ExitToDesktop;
            }
            if self.slot0_gesture_edge == 2
                && x > self.slot0_down_x + 90
                && (y as isize - self.slot0_down_y as isize).abs() < 140
            {
                self.slot0_consumed = true;
                inject_android_keyevent(4); // KEYCODE_BACK
                return AndroidTouchAction::None;
            }
            return AndroidTouchAction::None;
        }
        let (mx, my) = self.map_xy(x, y, w, h);
        self.send_input_msg(&format!("M {slot} {mx} {my}"));
        AndroidTouchAction::None
    }

    pub fn handle_touch_up(
        &mut self,
        slot: u8,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
    ) -> AndroidTouchAction {
        if slot == 0 && self.slot0_gesture_edge != 0 {
            let edge = self.slot0_gesture_edge;
            let consumed = self.slot0_consumed;
            self.slot0_gesture_edge = 0;
            self.slot0_consumed = false;
            if consumed {
                return AndroidTouchAction::None;
            }
            if edge == 1 && y + 90 < self.slot0_down_y {
                return AndroidTouchAction::ExitToDesktop;
            }
            if edge == 2 && x > self.slot0_down_x + 80 {
                inject_android_keyevent(4);
                return AndroidTouchAction::None;
            }
            // Was a short tap near the edge, forward it as a quick tap to Android
            let (mx, my) = self.map_xy(x, y, w, h);
            self.send_input_msg(&format!("D 0 {mx} {my}"));
            self.send_input_msg("U 0");
            return AndroidTouchAction::None;
        }
        self.send_input_msg(&format!("U {slot}"));
        AndroidTouchAction::None
    }

    /// Sync newly installed Android apps to `<home>/android/apps.json`, then freeze container
    /// in background when user exits to Baize Desktop (0% CPU wakeup) — UNLESS Mode A keep-alive
    /// (`/home/android/keep_alive`) is enabled so WeChat background push & Jianmu bridge stay live.
    pub fn freeze_in_background(&self) {
        set_foreground_lock(false);
        let keep_alive = should_keep_alive_in_background(Path::new(ANDROID_KEEP_ALIVE_FLAG));
        std::thread::spawn(move || {
            let _ = Command::new(ANDROID_BIN)
                .arg("sync-apps")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            if !keep_alive {
                let _ = Command::new(ANDROID_BIN)
                    .arg("freeze")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        });
    }
}

impl Drop for AndroidSession {
    fn drop(&mut self) {
        set_foreground_lock(false);
    }
}

fn container_pid_alive() -> bool {
    let Ok(raw) = std::fs::read_to_string(ANDROID_INIT_PID) else {
        return false;
    };
    let Ok(pid) = raw.trim().parse::<i32>() else {
        return false;
    };
    pid > 1 && Path::new(&format!("/proc/{pid}/stat")).is_file()
}

fn spawn_launch_package(pkg: String) {
    std::thread::spawn(move || {
        let _ = Command::new(ANDROID_BIN)
            .args(["launch", &pkg])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

fn ensure_container_running(package: Option<&str>, title: Option<&str>) -> String {
    if container_pid_alive() {
        // Instantly thaw if frozen in background
        let _ = Command::new(ANDROID_BIN)
            .arg("thaw")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if let Some(pkg) = package {
            spawn_launch_package(pkg.to_string());
            if let Some(t) = title {
                return format!("正在切换至 {t}…");
            }
        }
        return "正在唤醒应用画面…".into();
    }
    if let Some(pkg) = package {
        // `aginx-android launch <pkg>` cold-starts the container, waits for boot, and launches `<pkg>`
        spawn_launch_package(pkg.to_string());
        if let Some(t) = title {
            return format!("首次冷启动 {t}，约需 10–15 秒");
        }
        return "正在启动安卓运行环境…".into();
    }
    // Cold start in background so DRM render loop stays responsive
    std::thread::spawn(|| {
        let _ = Command::new(ANDROID_BIN)
            .arg("start")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
    "正在加载安卓运行环境…".into()
}

fn inject_android_keyevent(keycode: u32) {
    std::thread::spawn(move || {
        let _ = Command::new(ANDROID_BIN)
            .args(["exec", "/system/bin/input", "keyevent", &keycode.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn mapped_fb_rejects_bad_magic_and_reads_valid_double_buffer() {
        let dir = std::env::temp_dir().join(format!("baize-andr-fb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Negative: bad magic must be rejected
        let bad = dir.join("bad.bin");
        std::fs::write(&bad, vec![0u8; 8192]).unwrap();
        assert!(MappedFb::try_open(&bad).is_none());

        // Positive: valid BZAF double-buffered 4x4 XRGB8888 framebuffer (active_slot = 1)
        let good = dir.join("good.bin");
        let w = 64usize;
        let h = 64usize;
        let slot_bytes = w * h * 4;
        let mut raw = vec![0u8; FB_HEADER_BYTES + slot_bytes * 2];
        raw[0..4].copy_from_slice(&FB_MAGIC.to_ne_bytes());
        raw[4..8].copy_from_slice(&(w as u32).to_ne_bytes());
        raw[8..12].copy_from_slice(&(h as u32).to_ne_bytes());
        raw[20..24].copy_from_slice(&1u32.to_ne_bytes()); // active_slot = 1
        raw[24..32].copy_from_slice(&42u64.to_ne_bytes()); // frame_seq = 42
        let slot1 = FB_HEADER_BYTES + slot_bytes;
        raw[slot1..slot1 + 4].copy_from_slice(&0x0011_2233u32.to_ne_bytes());
        let mut f = File::create(&good).unwrap();
        f.write_all(&raw).unwrap();
        drop(f);

        let fb = MappedFb::try_open(&good).expect("valid BZAF fb must open");
        assert_eq!(fb.frame_seq(), 42);
        assert_eq!(fb.active_slot_pixels()[0], 0x0011_2233);

        // Positive + Negative: bottom-edge swipe up exits to Desktop; center swipe stays in Android
        let mut sess = AndroidSession {
            fb: Some(fb),
            last_seq: 0,
            last_probe: Instant::now(),
            opened_at: Instant::now(),
            input_sock: None,
            bridge: CapsuleBridge::disabled(),
            status_line: String::new(),
            target_title: None,
            slot0_down_x: 0,
            slot0_down_y: 0,
            slot0_gesture_edge: 0,
            slot0_consumed: false,
        };
        assert!(sess.poll_new_frame());
        assert!(!sess.poll_new_frame());

        // Center swipe up must NOT exit
        sess.handle_touch_down(0, 540, 1200, 1080, 2340);
        assert_eq!(
            sess.handle_touch_move(0, 540, 600, 1080, 2340),
            AndroidTouchAction::None
        );
        assert_eq!(
            sess.handle_touch_up(0, 540, 600, 1080, 2340),
            AndroidTouchAction::None
        );

        // Bottom-edge swipe up MUST trigger ExitToDesktop
        sess.handle_touch_down(0, 540, 2320, 1080, 2340);
        assert_eq!(
            sess.handle_touch_move(0, 540, 2150, 1080, 2340),
            AndroidTouchAction::ExitToDesktop
        );

        // Positive + Negative: dark-surface sampling automatically selects dark vs light keyboard
        assert!(sess.sample_surface_is_dark(48, 64), "0x00112233 dark frame must pick dark keyboard");

        // Positive + Negative: Mode A keep-alive flag controls whether background freeze is skipped
        let keep_flag = dir.join("keep_alive");
        assert!(!should_keep_alive_in_background(&keep_flag));
        std::fs::write(&keep_flag, "mode=A\n").unwrap();
        assert!(should_keep_alive_in_background(&keep_flag));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn capsule_bridge_handles_home_exit_and_ime_show_commit_hide_roundtrip() {
        use std::io::BufRead;

        let dir = std::env::temp_dir().join(format!("baize-capsule-br-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let shell_sock = dir.join("shell.sock");
        let ime_sock = dir.join("ime.sock");

        let mut bridge = CapsuleBridge::bind(shell_sock.clone(), ime_sock.clone());
        assert!(shell_sock.exists() && ime_sock.exists());

        // Negative: implicit boot-time home event is ALWAYS ignored (never aborts cold app launch)
        {
            let mut c = UnixStream::connect(&shell_sock).unwrap();
            writeln!(c, r#"{{"event":"home","reason":"resume","explicit":false}}"#).unwrap();
        }
        let p0 = bridge.poll(796);
        assert!(!p0.exit_to_desktop, "implicit boot-time home must not exit");

        // Positive: explicit HOME event triggers exit_to_desktop immediately
        {
            let mut c = UnixStream::connect(&shell_sock).unwrap();
            writeln!(c, r#"{{"event":"home","reason":"home_key","explicit":true}}"#).unwrap();
        }
        let p1 = bridge.poll(796);
        assert!(p1.exit_to_desktop, "explicit home must exit to Baize Desktop");

        // Positive: BaizeIME connects, receives exact height sync, emits show -> focus switch
        // (password field) reconfigures even while already visible, and `state` flips `has_text`
        let mut ime_c = UnixStream::connect(&ime_sock).unwrap();
        ime_c
            .set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        writeln!(
            ime_c,
            r#"{{"event":"show","single_line":true,"password":false,"number":false,"has_text":false,"pkg":"com.tencent.mm"}}"#
        )
        .unwrap();
        let p2 = bridge.poll(796);
        assert!(p2.ime_just_shown && p2.ime_reconfigured && bridge.ime_visible && !bridge.ime_password);

        // Focus switch directly to password field while keyboard is already visible MUST reconfigure!
        writeln!(
            ime_c,
            r#"{{"event":"show","restarting":true,"single_line":true,"password":true,"number":false,"has_text":true,"pkg":"com.tencent.mm"}}"#
        )
        .unwrap();
        let p2b = bridge.poll(796);
        assert!(!p2b.ime_just_shown && p2b.ime_reconfigured && bridge.ime_password && bridge.ime_has_text);

        // Dynamic `state` clears `has_text` cleanly back to false
        writeln!(ime_c, r#"{{"event":"state","has_text":false}}"#).unwrap();
        let p2c = bridge.poll(796);
        assert!(p2c.redraw && !bridge.ime_has_text);

        bridge.send_ime_json(&json!({"cmd":"commit","text":"白泽你好","preedit":""}));
        bridge.send_ime_json(&json!({"cmd":"backspace"}));
        bridge.send_ime_json(&json!({"cmd":"hide"}));

        let mut reader = std::io::BufReader::new(ime_c.try_clone().unwrap());
        let mut lines = Vec::new();
        for _ in 0..4 {
            let mut s = String::new();
            reader.read_line(&mut s).unwrap();
            lines.push(serde_json::from_str::<Value>(s.trim()).unwrap());
        }
        assert_eq!(lines[0]["cmd"], "height");
        assert_eq!(lines[0]["px"], 796);
        assert_eq!(lines[1]["cmd"], "commit");
        assert_eq!(lines[1]["text"], "白泽你好");
        assert_eq!(lines[2]["cmd"], "backspace");
        assert_eq!(lines[3]["cmd"], "hide");

        // Hide event from Android clears host visibility cleanly
        writeln!(ime_c, r#"{{"event":"hide"}}"#).unwrap();
        let p3 = bridge.poll(796);
        assert!(p3.ime_just_hidden && !bridge.ime_visible);

        // Positive + Negative: SO_PEERCRED UID + PID-ns auth blocks third-party APKs
        // AND containerized uid=0 while allowing capsule UID and host-ns root.
        assert!(is_authorized_capsule_peer(10011, false, Some(10011), 0));
        assert!(is_authorized_capsule_peer(0, true, Some(10011), 0));
        assert!(!is_authorized_capsule_peer(0, false, Some(10011), 0));
        assert!(!is_authorized_capsule_peer(10125, false, Some(10011), 0));
        assert!(!is_authorized_capsule_peer(10011, false, None, 0));

        drop(bridge);
        assert!(!shell_sock.exists() && !ime_sock.exists(), "Drop cleans up UDS files");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
