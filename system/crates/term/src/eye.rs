//! QR scanner camera viewfinder (`EyeView` raw RGB565 bilinear upscale + `TermEye`
//! `aginx-cam-shot --forever` driver), CPU affinity parking, and Linux inotify watcher.
//!
//! Invoked exclusively on-demand from Web Desktop ("扫码安装", "建木扫码加好友",
//! "邮箱/公众号扫码绑定", or Wi-Fi QR) — never hijacked by physical Volume keys.

use std::time::{Duration, Instant};

pub const VOICE_EYE: &str = "/run/aginx-voice/eye.jpg";
pub const VOICE_EYE_RAW: &str = "/run/aginx-voice/eye.raw";

pub const TEYE_VIEW_SECS: u64 = 30;
pub const TEYE_RETRIES: u8 = 3;
pub const TEYE_STUCK_SECS: u64 = 5;
pub const TEYE_QR_EVERY: Duration = Duration::from_millis(400);

// ---------------- raw RGB565 viewfinder ----------------

#[derive(Default)]
pub struct EyeView {
    eye_mtime: Option<std::time::SystemTime>,
    raw_mtime: Option<std::time::SystemTime>,
    eye_open: Option<std::time::SystemTime>,
    pub eye_img: Option<aginx_img::Bitmap>,
    raw_dirty: bool,
    pub raw_buf: Vec<u8>,
}

impl EyeView {
    pub fn poll_eye(&mut self, max_w: u32, max_h: u32, active: bool) -> bool {
        if !active {
            self.eye_mtime = None;
            self.raw_mtime = None;
            self.raw_dirty = false;
            if self.eye_open.take().is_some() {
                return true;
            }
            return self.eye_img.take().is_some();
        }
        if self.eye_open.is_none() {
            self.eye_open = Some(std::time::SystemTime::now());
        }
        let opened = self.eye_open;
        let mtime = std::fs::metadata(VOICE_EYE_RAW)
            .and_then(|m| m.modified())
            .ok();
        if let Some(t) = mtime {
            if Some(t) != self.raw_mtime && t > opened.unwrap_or(t) {
                self.raw_mtime = Some(t);
                self.raw_dirty = true;
                return true;
            }
            return false;
        }
        let mtime = std::fs::metadata(VOICE_EYE)
            .and_then(|m| m.modified())
            .ok();
        if mtime.is_none() || mtime == self.eye_mtime || mtime <= opened {
            return false;
        }
        self.eye_mtime = mtime;
        if let Ok(bytes) = std::fs::read(VOICE_EYE)
            && let Some(b) = aginx_img::decode_scaled(&bytes, max_w, max_h)
        {
            self.eye_img = Some(b);
            return true;
        }
        false
    }

    pub fn blit_eye_raw(&mut self, pix: &mut [u32], pitch: usize, dw: usize, dh: usize) -> bool {
        if !self.raw_dirty {
            return false;
        }
        self.raw_dirty = false;
        self.raw_buf.clear();
        let ok = std::fs::File::open(VOICE_EYE_RAW)
            .and_then(|mut f| std::io::Read::read_to_end(&mut f, &mut self.raw_buf));
        if ok.is_err() {
            return false;
        }
        let bytes = &self.raw_buf;
        if bytes.len() < 12 {
            return false;
        }
        let rd = |r: std::ops::Range<usize>| -> [u8; 4] { bytes[r].try_into().unwrap() };
        if u32::from_le_bytes(rd(0..4)) != 0x3157_4752 {
            return false;
        }
        let sw = u32::from_le_bytes(rd(4..8)) as usize;
        let sh = u32::from_le_bytes(rd(8..12)) as usize;
        if sw == 0 || sh == 0 || bytes.len() < 12 + sw * sh * 2 || dw == 0 || dh == 0 {
            return false;
        }
        upscale565(pix, pitch, 0, 0, dw, dh, bytes, sw, sh);
        true
    }
}

pub fn lut565() -> &'static [u32; 65536] {
    static LUT: std::sync::OnceLock<Box<[u32; 65536]>> = std::sync::OnceLock::new();
    LUT.get_or_init(|| {
        let v: Vec<u32> = (0..=u16::MAX)
            .map(|p5| {
                let r = ((p5 >> 11) & 0x1f) as u32;
                let g = ((p5 >> 5) & 0x3f) as u32;
                let b = (p5 & 0x1f) as u32;
                (((r << 3) | (r >> 2)) << 16)
                    | (((g << 2) | (g >> 4)) << 8)
                    | ((b << 3) | (b >> 2))
            })
            .collect();
        match v.into_boxed_slice().try_into() {
            Ok(b) => b,
            Err(_) => unreachable!("65536 entries"),
        }
    })
}

#[allow(clippy::too_many_arguments)]
pub fn upscale565(
    pix: &mut [u32],
    pitch: usize,
    ox: usize,
    oy: usize,
    dw: usize,
    dh: usize,
    bytes: &[u8],
    sw: usize,
    sh: usize,
) {
    let lut = lut565();
    let max_sx = sw - 1;
    let max_sy = sh - 1;
    let step_x = if dw > 1 {
        (((max_sx as u64) << 16) / (dw - 1) as u64) as u32
    } else {
        0
    };
    let step_y = if dh > 1 {
        (((max_sy as u64) << 16) / (dh - 1) as u64) as u32
    } else {
        0
    };
    let mut sx_idx = vec![0usize; dw];
    let mut sx_nxt = vec![0usize; dw];
    let mut sx_w = vec![0u32; dw];
    for i in 0..dw {
        let fx = if i + 1 == dw {
            (max_sx as u32) << 16
        } else {
            (i as u32).wrapping_mul(step_x)
        };
        let x0 = (fx >> 16) as usize;
        sx_idx[i] = x0;
        sx_nxt[i] = (x0 + 1).min(max_sx);
        sx_w[i] = (fx >> 8) & 0xff;
    }
    let px_at = |r: usize, c: usize| -> u32 {
        let o = 12 + (r * sw + c) * 2;
        lut[u16::from_le_bytes([bytes[o], bytes[o + 1]]) as usize]
    };
    for j in 0..dh {
        let fy = if j + 1 == dh {
            (max_sy as u32) << 16
        } else {
            (j as u32).wrapping_mul(step_y)
        };
        let y0 = (fy >> 16) as usize;
        let y1 = (y0 + 1).min(max_sy);
        let wy = (fy >> 8) & 0xff;
        let dst = (oy + j) * pitch + ox;
        for i in 0..dw {
            let x0 = sx_idx[i];
            let x1 = sx_nxt[i];
            let wx = sx_w[i];
            let p00 = px_at(y0, x0);
            let p01 = px_at(y0, x1);
            let p10 = px_at(y1, x0);
            let p11 = px_at(y1, x1);
            pix[dst + i] = bilerp_xrgb(p00, p01, p10, p11, wx, wy);
        }
    }
}

#[inline(always)]
fn bilerp_xrgb(p00: u32, p01: u32, p10: u32, p11: u32, wx: u32, wy: u32) -> u32 {
    let ix = 256 - wx;
    let iy = 256 - wy;
    let wa = ix * iy;
    let wb = wx * iy;
    let wc = ix * wy;
    let wd = wx * wy;
    let ch = |shift: u32| -> u32 {
        let v = ((p00 >> shift) & 0xff) * wa
            + ((p01 >> shift) & 0xff) * wb
            + ((p10 >> shift) & 0xff) * wc
            + ((p11 >> shift) & 0xff) * wd
            + 32768;
        (v >> 16) & 0xff
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

// ---------------- QR scanner subprocess ----------------

pub struct TermEye {
    pub child: std::process::Child,
    pub since: Instant,
    pub mtime: Option<std::time::SystemTime>,
    pub mtime_seen: Instant,
    pub last_qr: Instant,
    pub retries: u8,
    pub dec: Option<std::process::Child>,
}

pub enum TermEyeExit {
    Hit(Vec<String>),
    GiveUp(&'static str),
}

fn term_cam_spawn() -> Result<std::process::Child, String> {
    let _ = std::fs::create_dir_all("/run/aginx-voice");
    let p = hwd::load_or_exit();
    let aspect = format!("{}:{}", p.panel.width, p.panel.height);
    let mut cmd = std::process::Command::new("/usr/bin/aginx-cam-shot");
    cmd.args(["--stream", "--rear", "--forever", "--aec", "--jpeg"])
        .arg("--jpeg-every-ms")
        .arg("500")
        .args(&p.quirks.eye_stream_args)
        .arg("--aspect")
        .arg(&aspect)
        .arg("--jpeg-out")
        .arg(VOICE_EYE)
        .arg("--raw-out")
        .arg(VOICE_EYE_RAW);
    let log = std::fs::File::create("/run/aginx-voice/cam.log").ok();
    cmd.stdout(
        log.as_ref()
            .and_then(|f| f.try_clone().ok())
            .map_or_else(std::process::Stdio::null, std::process::Stdio::from),
    );
    cmd.stderr(log.map_or_else(std::process::Stdio::null, std::process::Stdio::from));
    cmd.spawn().map_err(|e| format!("cam-shot spawn: {e}"))
}

pub fn term_eye_spawn() -> Result<TermEye, String> {
    Ok(TermEye {
        child: term_cam_spawn()?,
        since: Instant::now(),
        mtime: None,
        mtime_seen: Instant::now(),
        last_qr: Instant::now(),
        retries: 0,
        dec: None,
    })
}

fn term_eye_halt(child: &mut std::process::Child) {
    let pid = child.id() as i32;
    if unsafe { libc::kill(pid, libc::SIGTERM) } == 0 {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                Err(_) => break,
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub fn term_eye_stop(te: &mut Option<TermEye>) {
    if let Some(mut ev) = te.take() {
        if let Some(mut d) = ev.dec.take() {
            let _ = d.kill();
            let _ = d.wait();
        }
        term_eye_halt(&mut ev.child);
    }
}

pub fn term_eye_respawn(te: &mut TermEye) -> Result<(), String> {
    term_eye_halt(&mut te.child);
    te.retries += 1;
    te.mtime = None;
    te.mtime_seen = Instant::now();
    te.last_qr = Instant::now();
    te.child = term_cam_spawn()?;
    Ok(())
}

/// Parse a scanned `WIFI:T:...;S:...;P:...;;` payload if present.
pub fn pick_wifi_payload(payloads: &[String]) -> Option<aginx_qr::WifiQr> {
    payloads
        .iter()
        .find_map(|p| aginx_qr::parse_wifi_payload(p.trim()))
}

// ---------------- CPU affinity & inotify watch ----------------

#[cfg(target_os = "linux")]
pub fn set_eye_affinity(on: bool) {
    let a = &hwd::load_or_exit().affinity;
    let cores: Vec<u32> = if on {
        a.ui_cores.clone()
    } else {
        let mut all = a.ui_cores.clone();
        all.extend_from_slice(&a.big_cores);
        all.extend_from_slice(&a.cam_cores);
        all.sort_unstable();
        all.dedup();
        all
    };
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        for &c in &cores {
            libc::CPU_SET(c as usize, &mut set);
        }
        libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &set);
    }
}
#[cfg(not(target_os = "linux"))]
pub fn set_eye_affinity(_on: bool) {}

#[cfg(target_os = "linux")]
pub fn ino_init() -> (libc::c_int, libc::c_int) {
    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if fd < 0 {
        return (-1, -1);
    }
    (fd, ino_rearm(fd))
}

#[cfg(target_os = "linux")]
pub fn ino_rearm(fd: libc::c_int) -> libc::c_int {
    if fd < 0 {
        return -1;
    }
    unsafe {
        libc::inotify_add_watch(
            fd,
            b"/run/aginx-voice\0".as_ptr() as *const _,
            libc::IN_MOVED_TO,
        )
    }
}

#[cfg(target_os = "linux")]
pub fn ino_drain(fd: libc::c_int) {
    let mut buf = [0u8; 1024];
    loop {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut _, buf.len()) };
        if n <= 0 {
            break;
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub fn ino_init() -> (libc::c_int, libc::c_int) {
    (-1, -1)
}
#[cfg(not(target_os = "linux"))]
pub fn ino_rearm(_fd: libc::c_int) -> libc::c_int {
    -1
}
#[cfg(not(target_os = "linux"))]
pub fn ino_drain(_fd: libc::c_int) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upscale565_primaries() {
        let px = |r: u16, g: u16, b: u16| ((r << 11) | (g << 5) | b).to_le_bytes();
        let mut src = Vec::new();
        src.extend_from_slice(&0x3157_4752u32.to_le_bytes());
        src.extend_from_slice(&2u32.to_le_bytes());
        src.extend_from_slice(&2u32.to_le_bytes());
        for p in [px(31, 0, 0), px(0, 63, 0), px(0, 0, 31), px(31, 63, 31)] {
            src.extend_from_slice(&p);
        }
        let mut pix = [0xDEAD_BEEFu32; 5 * 4];
        upscale565(&mut pix, 5, 0, 0, 4, 4, &src, 2, 2);
        let at = |x: usize, y: usize| pix[y * 5 + x];
        assert_eq!(at(0, 0), 0xFF0000);
        assert_eq!(at(3, 0), 0x00FF00);
        assert_eq!(at(0, 3), 0x0000FF);
        assert_eq!(at(3, 3), 0xFFFFFF);
        // Interior bilinear samples are non-zero blends of all 4 corners
        assert_ne!(at(1, 1), 0);
        assert_ne!(at(2, 2), 0);
        let lut = lut565();
        assert_eq!(lut[0xF800], 0xFF0000);
        assert_eq!(lut[0x07E0], 0x00FF00);
        assert_eq!(lut[0x001F], 0x0000FF);
    }

    #[test]
    fn pick_wifi_payload_accepts_wifi_qr_and_ignores_unrelated() {
        let w = pick_wifi_payload(&[
            "hello world".into(),
            "WIFI:T:WPA;S:home-ap;P:secret123;;".into(),
        ])
        .expect("wifi qr");
        assert_eq!(w.ssid, "home-ap");
        assert_eq!(w.psk, "secret123");
        assert!(pick_wifi_payload(&["https://example.com".into()]).is_none());
    }
}
