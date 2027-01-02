//! Pure-Rust M3 Android Audio Bridge (`audio.fifo` -> Direct Linux ALSA UAPI PCM).
//!
//! - Container's `audio.primary.waydroid.so` uses `libasound` (`pcm.pulse`), routed via
//!   `/etc/asound.conf` (`plug -> file "/run/xdg/audio.fifo" -> null`) into raw
//!   `48000 Hz / S16_LE / 2ch` PCM with zero PulseAudio daemon overhead.
//! - This host thread opens `/run/baize-android/xdg/audio.fifo` (`O_RDWR` so Android `open()`
//!   never stalls), lazily opens the device's ALSA playback PCM (`/dev/snd/pcmC0D0p` from
//!   `/etc/aginx/device.toml`), writes exact `period_size`-aligned frames required by Qualcomm
//!   Q6ASM (`msm-pcm-q6-v2.c`), scales by Baize's live media volume (`/var/lib/aginx/voice/vol`),
//!   and releases the ALSA device after 350ms of silence so Baize calls/media never contend.

#[cfg(target_os = "linux")]
use std::path::Path;

#[allow(dead_code)]
pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u32 = 2;
pub const FRAME_BYTES: usize = (CHANNELS as usize) * 2; // S16_LE stereo = 4 bytes/frame
#[allow(dead_code)]
const MEDIA_VOL_PATH: &str = "/var/lib/aginx/voice/vol";
const MEDIA_VOL_MAX: u8 = 72;
#[allow(dead_code)]
const MEDIA_VOL_DEFAULT: u8 = 54;

/// Extract `[audio] playback_pcm = "..."` from `/etc/aginx/device.toml`, falling back to
/// `/dev/snd/pcmC0D0p`.
pub fn parse_playback_pcm_from_toml(toml_text: &str) -> String {
    let mut in_audio = false;
    for raw in toml_text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_audio = line == "[audio]";
            continue;
        }
        if in_audio {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == "playback_pcm" {
                    let cleaned = v.trim().trim_matches('"').trim_matches('\'').trim();
                    if !cleaned.is_empty() {
                        return cleaned.to_string();
                    }
                }
            }
        }
    }
    "/dev/snd/pcmC0D0p".to_string()
}

/// Read Baize's live media volume (`0..=72`) and convert to perceptual quadratic gain (`0.0..=1.0`).
pub fn vol_to_gain(vol: u8) -> f32 {
    if vol == 0 {
        return 0.0;
    }
    let norm = (vol.min(MEDIA_VOL_MAX) as f32) / (MEDIA_VOL_MAX as f32);
    norm * norm
}

/// Scale interleaved S16_LE PCM bytes in-place by `gain` (`0.0..=1.0`).
pub fn apply_gain_s16le(pcm: &mut [u8], gain: f32) {
    if gain >= 0.999 {
        return;
    }
    if gain <= 0.0001 {
        pcm.fill(0);
        return;
    }
    let g = gain.clamp(0.0, 1.0);
    for chunk in pcm.chunks_exact_mut(2) {
        let s = i16::from_le_bytes([chunk[0], chunk[1]]) as f32;
        let scaled = (s * g).round().clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        let b = scaled.to_le_bytes();
        chunk[0] = b[0];
        chunk[1] = b[1];
    }
}

/// Exact-period PCM chunker matching Qualcomm `msm-pcm-q6-v2` DMA period requirements.
pub struct PeriodChunker {
    period_frames: usize,
    frame_bytes: usize,
    buf: Vec<u8>,
}

impl PeriodChunker {
    pub fn new(period_frames: usize, frame_bytes: usize) -> Self {
        let pf = period_frames.max(1);
        let fb = frame_bytes.max(2);
        Self {
            period_frames: pf,
            frame_bytes: fb,
            buf: Vec::with_capacity(pf * fb * 2),
        }
    }

    pub fn period_bytes(&self) -> usize {
        self.period_frames * self.frame_bytes
    }

    pub fn push(&mut self, bytes: &[u8]) {
        let aligned = bytes.len() - (bytes.len() % self.frame_bytes);
        if aligned > 0 {
            self.buf.extend_from_slice(&bytes[..aligned]);
        }
    }

    pub fn pop_period(&mut self) -> Option<Vec<u8>> {
        let pb = self.period_bytes();
        if self.buf.len() < pb {
            return None;
        }
        let out = self.buf[..pb].to_vec();
        self.buf.drain(..pb);
        Some(out)
    }

    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.buf.clear();
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::fs::{self, File, OpenOptions};
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::os::unix::io::AsRawFd;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct SndMask {
        bits: [u32; 8],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct SndInterval {
        min: u32,
        max: u32,
        openmin_int: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct SndPcmHwParams {
        flags: u32,
        masks: [SndMask; 3],
        mres: [SndMask; 5],
        intervals: [SndInterval; 12],
        ires: [SndInterval; 9],
        rmask: u32,
        cmask: u32,
        info: u32,
        msbits: u32,
        rate_num: u32,
        rate_den: u32,
        fifo_size: u64,
        reserved: [u8; 64],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct SndPcmSwParams {
        tstamp_mode: i32,
        period_step: u32,
        sleep_min: u32,
        avail_min: u64,
        xfer_align: u64,
        start_threshold: u64,
        stop_threshold: u64,
        silence_threshold: u64,
        silence_size: u64,
        boundary: u64,
        proto: u32,
        tstamp_type: u32,
        reserved: [u8; 56],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct SndXferi {
        result: i64,
        buf: *const u8,
        frames: u64,
    }

    const SNDRV_PCM_IOCTL_HW_REFINE: u32 = 0xC260_4110;
    const SNDRV_PCM_IOCTL_HW_PARAMS: u32 = 0xC260_4111;
    const SNDRV_PCM_IOCTL_SW_PARAMS: u32 = 0xC088_4113;
    const SNDRV_PCM_IOCTL_PREPARE: u32 = 0x0000_4140;
    const SNDRV_PCM_IOCTL_DROP: u32 = 0x0000_4143;
    const SNDRV_PCM_IOCTL_WRITEI_FRAMES: u32 = 0x4018_4150;

    const P_ACCESS: usize = 0;
    const P_FORMAT: usize = 1;
    const P_CHANNELS: usize = 10;
    const P_RATE: usize = 11;
    const P_PERIOD_SIZE: usize = 13;
    const P_BUFFER_SIZE: usize = 17;
    const SNDRV_PCM_ACCESS_RW_INTERLEAVED: u32 = 3;
    const SNDRV_PCM_FORMAT_S16_LE: u32 = 2;

    struct DirectAlsaOut {
        file: File,
        period_size: u32,
        buffer_size: u32,
        chunker: PeriodChunker,
    }

    impl DirectAlsaOut {
        fn configure_hw(
            fd: i32,
            rate: u32,
            channels: u32,
            period_max: u32,
            buf_min: u32,
            buf_max: u32,
        ) -> Result<(u32, u32), i32> {
            let mut hp: SndPcmHwParams = unsafe { std::mem::zeroed() };
            for m in &mut hp.masks {
                m.bits = [u32::MAX; 8];
            }
            for iv in &mut hp.intervals {
                iv.min = 0;
                iv.max = u32::MAX;
            }
            hp.rmask = u32::MAX;
            if unsafe { libc::ioctl(fd, SNDRV_PCM_IOCTL_HW_REFINE as _, &mut hp) } < 0 {
                return Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::EINVAL));
            }
            let mask_one = |m: &mut SndMask, bit: u32| {
                m.bits = [0; 8];
                m.bits[(bit / 32) as usize] = 1u32 << (bit % 32);
            };
            mask_one(&mut hp.masks[P_ACCESS], SNDRV_PCM_ACCESS_RW_INTERLEAVED);
            mask_one(&mut hp.masks[P_FORMAT], SNDRV_PCM_FORMAT_S16_LE);
            hp.intervals[P_CHANNELS - 8].min = channels;
            hp.intervals[P_CHANNELS - 8].max = channels;
            hp.intervals[P_RATE - 8].min = rate;
            hp.intervals[P_RATE - 8].max = rate;
            hp.intervals[P_PERIOD_SIZE - 8].min = 16;
            hp.intervals[P_PERIOD_SIZE - 8].max = period_max;
            hp.intervals[P_BUFFER_SIZE - 8].min = buf_min;
            hp.intervals[P_BUFFER_SIZE - 8].max = buf_max;
            hp.rmask = (1u32 << P_ACCESS)
                | (1u32 << P_FORMAT)
                | (1u32 << P_CHANNELS)
                | (1u32 << P_RATE)
                | (1u32 << P_PERIOD_SIZE)
                | (1u32 << P_BUFFER_SIZE);
            if unsafe { libc::ioctl(fd, SNDRV_PCM_IOCTL_HW_PARAMS as _, &mut hp) } < 0 {
                return Err(std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::EINVAL));
            }
            let period_size = hp.intervals[P_PERIOD_SIZE - 8].min.max(256);
            let buffer_size = hp.intervals[P_BUFFER_SIZE - 8]
                .min
                .max(period_size.saturating_mul(2));
            Ok((period_size, buffer_size))
        }

        fn open(dev: &str) -> Result<Self, String> {
            if dev.is_empty() || !Path::new(dev).exists() {
                return Err(format!("ALSA device absent: {dev}"));
            }
            let file = OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
                .open(dev)
                .map_err(|e| format!("open {dev}: {e}"))?;
            let fd = file.as_raw_fd();
            let fl = unsafe { libc::fcntl(fd, libc::F_GETFL) };
            if fl >= 0 {
                unsafe { libc::fcntl(fd, libc::F_SETFL, fl & !libc::O_NONBLOCK) };
            }
            let hw = Self::configure_hw(
                fd,
                SAMPLE_RATE,
                CHANNELS,
                (SAMPLE_RATE / 25).max(960),
                (SAMPLE_RATE / 5).max(4096),
                SAMPLE_RATE,
            )
            .or_else(|_| {
                Self::configure_hw(
                    fd,
                    SAMPLE_RATE,
                    CHANNELS,
                    (SAMPLE_RATE / 10).max(2048),
                    (SAMPLE_RATE / 2).max(8192),
                    SAMPLE_RATE.saturating_mul(2),
                )
            });
            let (period_size, buffer_size) = hw.map_err(|e| format!("HW_PARAMS errno={e}"))?;
            let start_threshold = period_size.saturating_mul(2).min(buffer_size / 2).max(period_size);
            let mut sp: SndPcmSwParams = unsafe { std::mem::zeroed() };
            sp.avail_min = period_size.max(256) as u64;
            sp.xfer_align = 1;
            sp.start_threshold = start_threshold as u64;
            sp.stop_threshold = buffer_size as u64;
            if unsafe { libc::ioctl(fd, SNDRV_PCM_IOCTL_SW_PARAMS as _, &mut sp) } < 0 {
                return Err(format!("SW_PARAMS: {}", std::io::Error::last_os_error()));
            }
            if unsafe { libc::ioctl(fd, SNDRV_PCM_IOCTL_PREPARE as _) } < 0 {
                return Err(format!("PREPARE: {}", std::io::Error::last_os_error()));
            }
            Ok(Self {
                file,
                period_size,
                buffer_size,
                chunker: PeriodChunker::new(period_size as usize, FRAME_BYTES),
            })
        }

        fn write_period(&mut self, slice: &[u8]) -> Result<usize, i32> {
            let total_frames = slice.len() / FRAME_BYTES;
            let mut offset = 0usize;
            let mut tries = 0u32;
            while offset < total_frames {
                let rem = total_frames - offset;
                let mut x = SndXferi {
                    result: 0,
                    buf: unsafe { slice.as_ptr().add(offset * FRAME_BYTES) },
                    frames: rem as u64,
                };
                let rc = unsafe {
                    libc::ioctl(
                        self.file.as_raw_fd(),
                        SNDRV_PCM_IOCTL_WRITEI_FRAMES as _,
                        &mut x,
                    )
                };
                if rc < 0 {
                    let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::EIO);
                    if err == libc::EINTR {
                        continue;
                    }
                    if (err == libc::EPIPE || err == libc::ESTRPIPE) && tries < 3 {
                        tries += 1;
                        if unsafe { libc::ioctl(self.file.as_raw_fd(), SNDRV_PCM_IOCTL_PREPARE as _) } == 0 {
                            continue;
                        }
                    }
                    return Err(err);
                }
                if x.result <= 0 {
                    break;
                }
                offset += (x.result as usize).min(rem);
            }
            Ok(offset)
        }

        fn write_pcm(&mut self, pcm: &[u8]) -> Result<usize, i32> {
            self.chunker.push(pcm);
            let mut frames = 0usize;
            while let Some(period) = self.chunker.pop_period() {
                frames += self.write_period(&period)?;
            }
            Ok(frames)
        }
    }

    impl Drop for DirectAlsaOut {
        fn drop(&mut self) {
            self.chunker.clear();
            unsafe {
                libc::ioctl(self.file.as_raw_fd(), SNDRV_PCM_IOCTL_DROP as _);
            }
        }
    }

    fn log_audio(log_path: &Path, msg: &str) {
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path) {
            let _ = writeln!(f, "{msg}");
        }
    }

    fn read_live_gain() -> f32 {
        let vol = fs::read_to_string(MEDIA_VOL_PATH)
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok())
            .unwrap_or(MEDIA_VOL_DEFAULT);
        vol_to_gain(vol)
    }

    fn resolve_playback_pcm() -> String {
        let raw = fs::read_to_string("/etc/aginx/device.toml").unwrap_or_default();
        parse_playback_pcm_from_toml(&raw)
    }

    fn is_all_zero(buf: &[u8]) -> bool {
        buf.iter().all(|&b| b == 0)
    }

    /// Spawn the background M3 audio reader thread for `<xdg_dir>/audio.fifo`.
    pub fn spawn_audio_bridge(fifo_path: PathBuf, log_path: PathBuf) {
        let _ = fs::remove_file(&fifo_path);
        if let Some(p) = fifo_path.parent() {
            let _ = fs::create_dir_all(p);
        }
        if let Ok(c_p) = std::ffi::CString::new(fifo_path.to_string_lossy().as_bytes()) {
            unsafe {
                libc::mkfifo(c_p.as_ptr(), 0o666);
            }
            let _ = fs::set_permissions(&fifo_path, fs::Permissions::from_mode(0o666));
        }

        std::thread::spawn(move || {
            let _ = fs::remove_file(&log_path);
            let fifo = match OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&fifo_path)
            {
                Ok(f) => f,
                Err(e) => {
                    log_audio(&log_path, &format!("open audio fifo failed: {e}"));
                    return;
                }
            };
            let pcm_dev = resolve_playback_pcm();
            log_audio(
                &log_path,
                &format!("audio bridge ready: fifo={} -> pcm={pcm_dev} ({SAMPLE_RATE}Hz {CHANNELS}ch)", fifo_path.display()),
            );

            let fd = fifo.as_raw_fd();
            let mut alsa: Option<DirectAlsaOut> = None;
            let mut buf = [0u8; 3840]; // 20ms @ 48kHz stereo S16_LE
            let mut last_audio_at = Instant::now();
            let mut last_vol_at = Instant::now() - Duration::from_secs(1);
            let mut gain = read_live_gain();
            let mut total_frames: u64 = 0;
            let mut last_open_fail = Instant::now() - Duration::from_secs(5);
            let mut logged_first = false;

            loop {
                let mut pfd = libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                let timeout_ms = if alsa.is_some() { 250 } else { 1000 };
                let rc = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
                if rc < 0 {
                    let err = std::io::Error::last_os_error();
                    if err.kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    break;
                }
                if rc == 0 {
                    if alsa.is_some() && last_audio_at.elapsed() >= Duration::from_millis(350) {
                        alsa = None;
                        log_audio(
                            &log_path,
                            &format!("idle release {pcm_dev} (total_frames={total_frames})"),
                        );
                    }
                    continue;
                }

                let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
                if n <= 0 {
                    continue;
                }
                let n = n as usize;
                let silent = is_all_zero(&buf[..n]);
                if !silent {
                    last_audio_at = Instant::now();
                } else if alsa.is_none() {
                    // Do not wake speaker hardware for pure digital silence
                    continue;
                } else if last_audio_at.elapsed() >= Duration::from_millis(600) {
                    alsa = None;
                    log_audio(
                        &log_path,
                        &format!("silence release {pcm_dev} (total_frames={total_frames})"),
                    );
                    continue;
                }

                if last_vol_at.elapsed() >= Duration::from_millis(120) {
                    last_vol_at = Instant::now();
                    gain = read_live_gain();
                }

                if alsa.is_none() && last_open_fail.elapsed() >= Duration::from_secs(1) {
                    match DirectAlsaOut::open(&pcm_dev) {
                        Ok(out) => {
                            log_audio(
                                &log_path,
                                &format!(
                                    "opened {pcm_dev}: period={} buf={}",
                                    out.period_size, out.buffer_size
                                ),
                            );
                            alsa = Some(out);
                        }
                        Err(e) => {
                            last_open_fail = Instant::now();
                            log_audio(&log_path, &format!("open {pcm_dev} deferred: {e}"));
                            continue;
                        }
                    }
                }

                if let Some(ref mut out) = alsa {
                    apply_gain_s16le(&mut buf[..n], gain);
                    match out.write_pcm(&buf[..n]) {
                        Ok(frames) => {
                            total_frames = total_frames.saturating_add(frames as u64);
                            if !logged_first && total_frames > 0 {
                                logged_first = true;
                                log_audio(
                                    &log_path,
                                    &format!("first audio frames played: {total_frames} (gain={gain:.2})"),
                                );
                            }
                        }
                        Err(e) => {
                            log_audio(&log_path, &format!("ALSA write err={e}; releasing {pcm_dev}"));
                            alsa = None;
                            last_open_fail = Instant::now();
                        }
                    }
                }
            }
        });
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use std::path::PathBuf;
    #[allow(dead_code)]
    pub fn spawn_audio_bridge(_fifo_path: PathBuf, _log_path: PathBuf) {}
}

#[allow(unused_imports)]
pub use imp::spawn_audio_bridge;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_gain_and_pcm_scaling_and_chunker_work_cleanly() {
        // Positive + Negative volume gain curve
        assert_eq!(vol_to_gain(0), 0.0);
        assert!((vol_to_gain(72) - 1.0).abs() < 1e-5);
        assert!((vol_to_gain(36) - 0.25).abs() < 1e-5);
        assert!((vol_to_gain(200) - 1.0).abs() < 1e-5); // clamps above max

        // Gain application
        let mut pcm = [0u8; 4];
        pcm[0..2].copy_from_slice(&10000i16.to_le_bytes());
        pcm[2..4].copy_from_slice(&(-10000i16).to_le_bytes());
        apply_gain_s16le(&mut pcm, 0.25);
        assert_eq!(i16::from_le_bytes([pcm[0], pcm[1]]), 2500);
        assert_eq!(i16::from_le_bytes([pcm[2], pcm[3]]), -2500);
        apply_gain_s16le(&mut pcm, 0.0);
        assert_eq!(pcm, [0, 0, 0, 0]);

        // Exact period chunker
        let mut ch = PeriodChunker::new(4, FRAME_BYTES); // 16 bytes per period
        ch.push(&[1u8; 10]); // 8 aligned bytes pushed
        assert!(ch.pop_period().is_none());
        ch.push(&[2u8; 12]); // 8 + 12 = 20 bytes -> 1 period (16) + 4 left
        let p = ch.pop_period().expect("full period ready");
        assert_eq!(p.len(), 16);
        assert!(ch.pop_period().is_none());

        // device.toml audio parser positive + negative fallback
        let toml = "[screen]\nwidth = 1080\n[audio]\nplayback_pcm = \"/dev/snd/pcmC1D2p\" # custom\n";
        assert_eq!(parse_playback_pcm_from_toml(toml), "/dev/snd/pcmC1D2p");
        assert_eq!(parse_playback_pcm_from_toml("[screen]\nwidth=1080\n"), "/dev/snd/pcmC0D0p");
    }
}
