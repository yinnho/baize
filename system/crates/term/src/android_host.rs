//! Built-in Android Container (`Mode::Android`) DRM surface + multi-touch bridge for `aginx-term` (M2).
//!
//! - Zero-copy reads the double-buffered `XRGB8888` framebuffer `mmap`'d at
//!   `/run/baize-android/fb.bin` published by `aginx-android`'s pure-Rust Wayland bridge.
//! - Forwards full multi-touch (`D`/`M`/`U`) over Unix datagram socket `/run/baize-android/input.sock`.
//! - Supports Baize system gestures:
//!   - Bottom-edge swipe up -> return to Baize Desktop (auto-freezes Android to 0% CPU).
//!   - Left-edge swipe right -> Android `KEYCODE_BACK` (4).

use std::fs::{File, OpenOptions};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixDatagram;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::gfx::{blend_rgb, fill_rect, ui_text_centered};

pub const ANDROID_BIN: &str = "/var/bin/aginx-android";
pub const ANDROID_FB_PATH: &str = "/run/baize-android/fb.bin";
pub const ANDROID_INPUT_SOCK: &str = "/run/baize-android/input.sock";
pub const ANDROID_INIT_PID: &str = "/run/baize-android/init.pid";
pub const ANDROID_FOREGROUND_LOCK: &str = "/run/baize-android/foreground.lock";
pub const ANDROID_KEEP_ALIVE_FLAG: &str = "/home/android/keep_alive";
const FB_MAGIC: u32 = 0x425A_4146; // "BZAF"
const FB_HEADER_BYTES: usize = 64;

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
        let slot_bytes = w.saturating_mul(h).saturating_mul(4);
        if magic != FB_MAGIC || w == 0 || h == 0 || FB_HEADER_BYTES + slot_bytes * 2 > len {
            unsafe {
                libc::munmap(ptr, len);
            }
            return None;
        }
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
            let hdr = self.ptr as *const u32;
            (*hdr.add(5) as usize) & 1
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
        let status_line = ensure_container_running(package.as_deref(), title.as_deref());
        let fb = MappedFb::try_open(Path::new(ANDROID_FB_PATH));
        Self {
            fb,
            last_seq: 0,
            last_probe: Instant::now() - Duration::from_secs(1),
            opened_at: Instant::now(),
            input_sock,
            status_line,
            target_title: title,
            slot0_down_x: 0,
            slot0_down_y: 0,
            slot0_gesture_edge: 0,
            slot0_consumed: false,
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

        // Subtle translucent Home gesture indicator pill at bottom center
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

        // Positive + Negative: Mode A keep-alive flag controls whether background freeze is skipped
        let keep_flag = dir.join("keep_alive");
        assert!(!should_keep_alive_in_background(&keep_flag));
        std::fs::write(&keep_flag, "mode=A\n").unwrap();
        assert!(should_keep_alive_in_background(&keep_flag));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
