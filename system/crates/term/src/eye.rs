//! Camera viewfinder (`VoiceView` raw RGB565 NEON-friendly bilinear upscale),
//! QR scan-to-install / pair-code viewfinder (`TermEye`, `PairJob`), CPU affinity parking,
//! and Linux inotify frame watcher.

use std::io::Write as _;
use std::time::{Duration, Instant};

pub const VOICE_FACE: &str = "/run/aginx-voice/face";
pub const VOICE_EYE: &str = "/run/aginx-voice/eye.jpg";
pub const VOICE_EYE_RAW: &str = "/run/aginx-voice/eye.raw";
pub const VOICE_EYE_CLOSE: &str = "/run/aginx-voice/eye_close";

pub const TEYE_VIEW_SECS: u64 = 30;
pub const TEYE_RETRIES: u8 = 3;
pub const TEYE_STUCK_SECS: u64 = 5;
pub const TEYE_QR_EVERY: Duration = Duration::from_millis(400);
pub const PAIR_JOB_BUDGET: Duration = Duration::from_secs(300);

// ---------------- voice face & raw 565 viewfinder ----------------

#[derive(serde::Deserialize, Default)]
pub struct FaceDoc {
    #[serde(default)]
    pub eye: bool,
}

#[derive(Default)]
pub struct VoiceView {
    pub doc: FaceDoc,
    pub mtime: Option<std::time::SystemTime>,
    pub alive: bool,
    eye_mtime: Option<std::time::SystemTime>,
    raw_mtime: Option<std::time::SystemTime>,
    eye_open: Option<std::time::SystemTime>,
    pub eye_img: Option<aginx_img::Bitmap>,
    raw_dirty: bool,
    pub raw_buf: Vec<u8>,
}

impl VoiceView {
    pub fn poll(&mut self) -> bool {
        let mtime = std::fs::metadata(VOICE_FACE)
            .and_then(|m| m.modified())
            .ok();
        if mtime == self.mtime {
            return false;
        }
        self.mtime = mtime;
        match mtime {
            Some(_) => {
                if let Ok(s) = std::fs::read_to_string(VOICE_FACE)
                    && let Ok(d) = serde_json::from_str::<FaceDoc>(&s) {
                        self.doc = d;
                        self.alive = true;
                        return true;
                    }
                false
            }
            None => {
                self.alive = false;
                true
            }
        }
    }

    pub fn poll_eye(&mut self, max_w: u32, max_h: u32, term_owns: bool) -> bool {
        if !self.doc.eye && !term_owns {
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
            && let Some(b) = aginx_img::decode_scaled(&bytes, max_w, max_h) {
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
    src: &[u8],
    sw: usize,
    sh: usize,
) {
    let lut = lut565();
    let mut x0 = vec![0usize; dw];
    let mut x1 = vec![0usize; dw];
    let mut wx = vec![0u32; dw];
    for i in 0..dw {
        let fx = (i as f64 + 0.5) * sw as f64 / dw as f64 - 0.5;
        if fx <= 0.0 {
            continue;
        }
        let f = fx.floor();
        let c = (f as usize).min(sw - 1);
        x0[i] = c;
        x1[i] = (c + 1).min(sw - 1);
        wx[i] = (((fx - f) * 256.0) as u32).min(256);
    }
    for j in 0..dh {
        let fy = (j as f64 + 0.5) * sh as f64 / dh as f64 - 0.5;
        let (y0, y1, wy) = if fy <= 0.0 {
            (0usize, 0usize, 0u32)
        } else {
            let f = fy.floor();
            let r = (f as usize).min(sh - 1);
            (r, (r + 1).min(sh - 1), (((fy - f) * 256.0) as u32).min(256))
        };
        let r0 = 12 + y0 * sw * 2;
        let r1 = 12 + y1 * sw * 2;
        let dst = (j + oy) * pitch + ox;
        let mut i = 0;
        #[cfg(target_arch = "aarch64")]
        unsafe {
            use core::arch::aarch64::{
                uint32x4_t, vaddq_u32, vandq_u32, vdupq_n_u32, vld1q_u32, vmulq_u32, vorrq_u32,
                vshlq_n_u32, vshrq_n_u32, vst1q_u32,
            };
            let mask_rb = vdupq_n_u32(0x00FF_00FF);
            let mask_g = vdupq_n_u32(0x00FF_0000);
            let bias = vdupq_n_u32(0x0020_0020);
            while i + 4 <= dw {
                let mut q00 = [0u32; 4];
                let mut q01 = [0u32; 4];
                let mut q10 = [0u32; 4];
                let mut q11 = [0u32; 4];
                let mut wa = [0u32; 4];
                let mut wb = [0u32; 4];
                let mut wc = [0u32; 4];
                let mut wd = [0u32; 4];
                for k in 0..4 {
                    let c = i + k;
                    let t0 = x0[c] * 2;
                    let t1 = x1[c] * 2;
                    let s = |o: usize| lut[u16::from_le_bytes([src[o], src[o + 1]]) as usize];
                    q00[k] = s(r0 + t0);
                    q01[k] = s(r0 + t1);
                    q10[k] = s(r1 + t0);
                    q11[k] = s(r1 + t1);
                    let w = wx[c];
                    let iw = 256 - w;
                    wa[k] = (iw * (256 - wy)) >> 10;
                    wb[k] = (w * (256 - wy)) >> 10;
                    wc[k] = (iw * wy) >> 10;
                    wd[k] = (w * wy) >> 10;
                }
                let v00 = vld1q_u32(q00.as_ptr());
                let v01 = vld1q_u32(q01.as_ptr());
                let v10 = vld1q_u32(q10.as_ptr());
                let v11 = vld1q_u32(q11.as_ptr());
                let vwa = vld1q_u32(wa.as_ptr());
                let vwb = vld1q_u32(wb.as_ptr());
                let vwc = vld1q_u32(wc.as_ptr());
                let vwd = vld1q_u32(wd.as_ptr());
                let mix = |a: uint32x4_t, b: uint32x4_t, c: uint32x4_t, d: uint32x4_t| {
                    vshrq_n_u32(
                        vaddq_u32(
                            vaddq_u32(vmulq_u32(a, vwa), vmulq_u32(b, vwb)),
                            vaddq_u32(vaddq_u32(vmulq_u32(c, vwc), vmulq_u32(d, vwd)), bias),
                        ),
                        6,
                    )
                };
                let lo = |v: uint32x4_t| vandq_u32(v, mask_rb);
                let hi = |v: uint32x4_t| vandq_u32(vshlq_n_u32(v, 8), mask_g);
                let rb = mix(lo(v00), lo(v01), lo(v10), lo(v11));
                let gb = mix(hi(v00), hi(v01), hi(v10), hi(v11));
                let quad = vorrq_u32(
                    vandq_u32(rb, mask_rb),
                    vandq_u32(vshrq_n_u32(gb, 8), vdupq_n_u32(0x0000_FF00)),
                );
                vst1q_u32(pix[dst + i..].as_mut_ptr(), quad);
                i += 4;
            }
        }
        while i < dw {
            let s = |o: usize| lut[u16::from_le_bytes([src[o], src[o + 1]]) as usize];
            pix[dst + i] = bilerp888(
                s(r0 + x0[i] * 2),
                s(r0 + x1[i] * 2),
                s(r1 + x0[i] * 2),
                s(r1 + x1[i] * 2),
                wx[i],
                wy,
            );
            i += 1;
        }
    }
}

#[inline]
fn bilerp888(p00: u32, p01: u32, p10: u32, p11: u32, wx: u32, wy: u32) -> u32 {
    let iw = 256 - wx;
    let jw = 256 - wy;
    let wa = (iw * jw) >> 10;
    let wb = (wx * jw) >> 10;
    let wc = (iw * wy) >> 10;
    let wd = (wx * wy) >> 10;
    let mix = |a: u32, b: u32, c: u32, d: u32| {
        ((a & 0x00FF_00FF) * wa
            + (b & 0x00FF_00FF) * wb
            + (c & 0x00FF_00FF) * wc
            + (d & 0x00FF_00FF) * wd
            + 0x0020_0020)
            >> 6
    };
    let mixh = |a: u32, b: u32, c: u32, d: u32| {
        (((a << 8) & 0x00FF_0000) * wa
            + ((b << 8) & 0x00FF_0000) * wb
            + ((c << 8) & 0x00FF_0000) * wc
            + ((d << 8) & 0x00FF_0000) * wd
            + 0x0020_0020)
            >> 6
    };
    let rb = mix(p00, p01, p10, p11);
    let gb = mixh(p00, p01, p10, p11);
    (rb & 0x00FF_00FF) | ((gb >> 8) & 0x0000_FF00)
}

// ---------------- QR scan-to-install / pair viewfinder ----------------

pub fn pick_pair_payload(payloads: &[String]) -> Option<String> {
    payloads.iter().find_map(|p| {
        let t = p.trim();
        (aginx_qr::parse_pair_payload(t).is_some() || aginx_qr::parse_wifi_payload(t).is_some())
            .then(|| t.to_string())
    })
}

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

pub struct PairJob {
    pub child: std::process::Child,
    pub since: Instant,
}

pub fn spawn_pair_apply(payload: &str) -> Option<PairJob> {
    let mut child = match std::process::Command::new("/var/bin/aginx-pair")
        .arg("apply")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("aginx-term: aginx-pair spawn: {e}");
            return None;
        }
    };
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(format!("{payload}\n").as_bytes());
    }
    Some(PairJob {
        child,
        since: Instant::now(),
    })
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
        assert_eq!(at(0, 3), 0x0000FF);
        assert_eq!(at(3, 3), 0xFFFFFF);
        assert_eq!(at(1, 1), 0x009F_4040);
        assert_eq!(at(3, 1), 0x0040_FF40);
        let lut = lut565();
        assert_eq!(lut[0xF800], 0xFF0000);
        assert_eq!(lut[0x07E0], 0x00FF00);
        assert_eq!(lut[0x001F], 0x0000FF);
    }

    #[test]
    fn pick_pair_payload_tries_each_and_keeps_first() {
        let full = "AGINXPAIR1|Legrand AP|p4ss w0rd!|sk-1234567890abcdef1234567890abcdef|cf49973e|relay-secret-9f8e7d6c";
        assert_eq!(pick_pair_payload(&[full.to_string()]).as_deref(), Some(full));
        assert_eq!(
            pick_pair_payload(&["WIFI:T:WPA;S:home;P:secret;;".to_string()]).as_deref(),
            Some("WIFI:T:WPA;S:home;P:secret;;")
        );
        assert_eq!(
            pick_pair_payload(&["hello world".to_string(), "https://aginx.net".into()]),
            None
        );
        assert_eq!(
            pick_pair_payload(&["AGINXPAIR1|ssid||key|gw|sec".to_string()]),
            None
        );
        let mixed = vec!["hello world".to_string(), full.to_string()];
        assert_eq!(pick_pair_payload(&mixed).as_deref(), Some(full));
    }

}
