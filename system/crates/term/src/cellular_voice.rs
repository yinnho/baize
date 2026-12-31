//! Native cellular voice call controller (4G VoLTE / CS) for `baize` Phone (`app-phone`).
//!
//! Talks to host `ModemManager` (`mmcli --voice-*` / `-o <id>`) on mainline Linux / Nura /
//! postmarketOS phones where `81voltd` handles IMS PDN and `q6voiced` opens `VoiceMMode1`,
//! paired with machine-blind ALSA UCM switching (`baize-call-audio on|off`) so earpiece/mic
//! activate cleanly during calls and Speaker/HiFi restores automatically on hangup.
//!
//! Privacy & persistence:
//! - Call history is stored locally in `/home/phone/recents.jsonl` (`0600` perms, capped to
//!   200 entries) and NEVER committed or uploaded.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[cfg(target_os = "linux")]
use crate::settings_cellular::{detect_backend, qmi_ipa, CellularBackend};
use crate::settings_cellular::{find_qmi_tlv, parse_qmi_result, push_tlv};

pub const PHONE_RECENTS_REL: &str = "phone/recents.jsonl";
const MAX_RECENTS: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CallRecord {
    pub id: String,
    pub number: String,
    pub direction: String, // "outgoing" | "incoming"
    pub status: String,    // "dialing" | "active" | "answered" | "missed" | "ended"
    pub started_at: u64,
    pub duration_secs: u64,
    #[serde(default)]
    pub ai_mode: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParsedMmcliCall {
    pub id: String,
    pub number: String,
    pub direction: String,
    pub state: String,
    pub state_reason: String,
}

#[derive(Debug, Clone, Default)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
struct ActiveCallMeta {
    call_id: String,
    record_id: String,
    number: String,
    direction: String,
    ai_mode: bool,
    started_at: u64,
    connected_at: Option<u64>,
    audio_enabled: bool,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn call_meta_lock() -> &'static Mutex<ActiveCallMeta> {
    static LOCK: OnceLock<Mutex<ActiveCallMeta>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(ActiveCallMeta::default()))
}

fn recents_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---------------- Incoming Call Alert & Ringtone Controller ----------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingCallAlert {
    pub call_id: String,
    pub number: String,
    pub state: String,
}

#[derive(Debug, Default)]
struct IncomingWatchState {
    pending_alert: Option<IncomingCallAlert>,
    last_alerted_call_id: String,
    current_ring_call_id: String,
    silenced_call_id: String,
}

fn incoming_watch_lock() -> &'static Mutex<IncomingWatchState> {
    static LOCK: OnceLock<Mutex<IncomingWatchState>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(IncomingWatchState::default()))
}

static CALL_IN_PROGRESS: AtomicBool = AtomicBool::new(false);
static RINGING_IN: AtomicBool = AtomicBool::new(false);

/// True while a cellular call is ringing, dialing, held, or active (keeps OLED awake).
pub fn is_call_in_progress() -> bool {
    CALL_IN_PROGRESS.load(Ordering::Relaxed)
}

/// True while an incoming call is actively ringing (volume/power keys silence ringtone).
pub fn is_ringing_in() -> bool {
    RINGING_IN.load(Ordering::Relaxed)
}

/// Consume the next unshown incoming call popup event (called by `main.rs` DRM loop).
pub fn take_incoming_call_alert() -> Option<IncomingCallAlert> {
    incoming_watch_lock()
        .lock()
        .ok()
        .and_then(|mut st| st.pending_alert.take())
}

fn is_ringtone_silenced(call_id: &str) -> bool {
    incoming_watch_lock()
        .lock()
        .map(|st| !call_id.is_empty() && st.silenced_call_id == call_id)
        .unwrap_or(false)
}

/// Synthesize a crisp dual-pulse harmonic phone ringtone burst (~1.1s, 16-bit signed LE PCM).
/// Pure host-testable generator used with `/bin/snd-play`.
pub fn build_ringtone_pcm(rate: usize, chans: usize) -> Vec<u8> {
    let rate = rate.max(8_000);
    let chans = chans.max(1);
    let dur_ms = 1100usize;
    let total_frames = rate * dur_ms / 1000;
    let mut pcm = Vec::with_capacity(total_frames * chans * 2);
    // Two 420ms chime pulses separated by 160ms silence: [0..420ms], [580..1000ms]
    for i in 0..total_frames {
        let t = i as f32 / rate as f32;
        let ms = (i * 1000) / rate;
        let (active, local_ms) = if ms < 420 {
            (true, ms)
        } else if (580..1000).contains(&ms) {
            (true, ms - 580)
        } else {
            (false, 0)
        };
        let sample = if active {
            let env = if local_ms < 18 {
                local_ms as f32 / 18.0
            } else if local_ms > 380 {
                (420 - local_ms) as f32 / 40.0
            } else {
                1.0
            };
            // Warm triad chord (C5 + E5 + G5) with gentle 18Hz phone warble
            let warble = 0.85 + 0.15 * (2.0 * std::f32::consts::PI * 18.0 * t).sin();
            let wave = 0.45 * (2.0 * std::f32::consts::PI * 523.25 * t).sin()
                + 0.35 * (2.0 * std::f32::consts::PI * 659.25 * t).sin()
                + 0.20 * (2.0 * std::f32::consts::PI * 783.99 * t).sin();
            (wave * env * warble * 16_000.0).clamp(-30_000.0, 30_000.0) as i16
        } else {
            0i16
        };
        let le = sample.to_le_bytes();
        for _ in 0..chans {
            pcm.extend_from_slice(&le);
        }
    }
    pcm
}

struct RingtoneRunner {
    stop: Arc<AtomicBool>,
    child_pid: Arc<AtomicI32>,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    call_id: String,
}

fn ringtone_lock() -> &'static Mutex<Option<RingtoneRunner>> {
    static LOCK: OnceLock<Mutex<Option<RingtoneRunner>>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(None))
}

#[cfg(target_os = "linux")]
fn start_ringtone_for_call(call_id: &str) {
    if call_id.is_empty() || is_ringtone_silenced(call_id) {
        return;
    }
    if !Path::new("/bin/snd-play").is_file() {
        return;
    }
    let mut guard = ringtone_lock().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(ref cur) = *guard
        && cur.call_id == call_id
        && !cur.stop.load(Ordering::Relaxed)
    {
        return;
    }
    if let Some(prev) = guard.take() {
        prev.stop.store(true, Ordering::SeqCst);
        let pid = prev.child_pid.load(Ordering::SeqCst);
        if pid > 0 {
            unsafe {
                libc::kill(pid, libc::SIGTERM);
            }
        }
    }
    let stop = Arc::new(AtomicBool::new(false));
    let child_pid = Arc::new(AtomicI32::new(0));
    let stop_bg = Arc::clone(&stop);
    let pid_bg = Arc::clone(&child_pid);
    *guard = Some(RingtoneRunner {
        stop,
        child_pid,
        call_id: call_id.to_string(),
    });
    drop(guard);

    let _ = std::thread::Builder::new()
        .name("baize-ringtone".into())
        .spawn(move || {
            let Ok(dev) = hwd::from_path(&hwd::default_path()) else {
                return;
            };
            let rate = dev.audio.rate.max(16_000) as usize;
            let chans = dev.audio.playback_channels.max(1) as usize;
            let raw_path = "/tmp/aginx-phone-ring.raw";
            let pcm = build_ringtone_pcm(rate, chans);
            let cached_ok = fs::metadata(raw_path).is_ok_and(|m| m.len() == pcm.len() as u64);
            if !cached_ok {
                let _ = fs::write(raw_path, &pcm);
            }
            let rate_s = rate.to_string();
            let ch_s = chans.to_string();
            while !stop_bg.load(Ordering::SeqCst) {
                let mut cmd = std::process::Command::new("/bin/snd-play");
                cmd.arg(raw_path)
                    .arg(&rate_s)
                    .arg(&ch_s)
                    .arg("68")
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null());
                if let Ok(mut child) = cmd.spawn() {
                    pid_bg.store(child.id() as i32, Ordering::SeqCst);
                    loop {
                        match child.try_wait() {
                            Ok(Some(_)) => break,
                            Ok(None) => {
                                if stop_bg.load(Ordering::SeqCst) {
                                    let _ = child.kill();
                                    let _ = child.wait();
                                    break;
                                }
                                std::thread::sleep(Duration::from_millis(40));
                            }
                            Err(_) => break,
                        }
                    }
                    pid_bg.store(0, Ordering::SeqCst);
                } else {
                    break;
                }
                // 1.6s quiet gap between rings, waking within 40ms if answered/hung up
                for _ in 0..40 {
                    if stop_bg.load(Ordering::SeqCst) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
            }
            pid_bg.store(0, Ordering::SeqCst);
        });
}

#[cfg(not(target_os = "linux"))]
fn start_ringtone_for_call(_call_id: &str) {}

/// Stop any playing ringtone immediately and wait briefly for `/bin/snd-play` to release PCM
/// so `baize-call-audio on` never collides with the speaker device.
pub fn stop_ringtone() {
    let runner = ringtone_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    if let Some(r) = runner {
        r.stop.store(true, Ordering::SeqCst);
        let pid = r.child_pid.load(Ordering::SeqCst);
        if pid > 0 {
            #[cfg(unix)]
            unsafe {
                libc::kill(pid, libc::SIGTERM);
            }
            for _ in 0..15 {
                if r.child_pid.load(Ordering::SeqCst) == 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

/// Silence the incoming call ringtone without rejecting the call (UI button or volume/power key).
pub fn phone_silence_ringtone(call_id: &str) -> Value {
    if let Ok(mut st) = incoming_watch_lock().lock() {
        let target = if !call_id.trim().is_empty() {
            call_id.trim().to_string()
        } else {
            st.current_ring_call_id.clone()
        };
        if !target.is_empty() {
            st.silenced_call_id = target;
        }
    }
    stop_ringtone();
    json!({ "ok": true, "silenced": true })
}

/// Reconcile live call state into wake/ring/auto-popup state (host-testable state machine).
fn reconcile_call_watch_state(live: Option<&ParsedMmcliCall>) {
    match live {
        Some(c) if c.state == "ringing-in" || c.state == "waiting" => {
            CALL_IN_PROGRESS.store(true, Ordering::Relaxed);
            RINGING_IN.store(true, Ordering::Relaxed);
            #[cfg(target_os = "linux")]
            crate::media_audio::bg_audio_stop();
            let mut should_ring = false;
            if let Ok(mut st) = incoming_watch_lock().lock() {
                st.current_ring_call_id = c.id.clone();
                if st.last_alerted_call_id != c.id {
                    st.last_alerted_call_id = c.id.clone();
                    st.pending_alert = Some(IncomingCallAlert {
                        call_id: c.id.clone(),
                        number: c.number.clone(),
                        state: c.state.clone(),
                    });
                }
                should_ring = st.silenced_call_id != c.id;
            }
            if should_ring {
                start_ringtone_for_call(&c.id);
            }
        }
        Some(_) => {
            stop_ringtone();
            CALL_IN_PROGRESS.store(true, Ordering::Relaxed);
            RINGING_IN.store(false, Ordering::Relaxed);
        }
        None => {
            stop_ringtone();
            CALL_IN_PROGRESS.store(false, Ordering::Relaxed);
            RINGING_IN.store(false, Ordering::Relaxed);
            if let Ok(mut st) = incoming_watch_lock().lock() {
                st.pending_alert = None;
                st.last_alerted_call_id.clear();
                st.current_ring_call_id.clear();
                st.silenced_call_id.clear();
            }
        }
    }
}

pub fn phone_recents_path(home_dir: &Path) -> PathBuf {
    home_dir.join(PHONE_RECENTS_REL)
}

fn write_file_0600(path: &Path, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建通话记录目录失败：{e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    {
        let mut f = fs::File::create(&tmp).map_err(|e| format!("写入临时通话记录失败：{e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = f.set_permissions(fs::Permissions::from_mode(0o600));
        }
        f.write_all(body.as_bytes())
            .map_err(|e| format!("保存通话记录失败：{e}"))?;
        let _ = f.sync_all();
    }
    fs::rename(&tmp, path).map_err(|e| format!("提交通话记录失败：{e}"))?;
    Ok(())
}

// ---------------- Pure Validators & Parsers (host-testable) ----------------

/// Validate and normalize a dialable phone number (`0-9`, optional leading `+`, `*`, `#`).
pub fn sanitize_dial_number(raw: &str) -> Result<String, String> {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_ascii_whitespace() || ch == '-' || ch == '(' || ch == ')' {
            continue;
        }
        if ch.is_ascii_digit() || matches!(ch, '+' | '*' | '#') {
            if ch == '+' && !out.is_empty() {
                return Err("国际区号 + 只能位于号码开头".into());
            }
            out.push(ch);
        } else {
            return Err(format!("号码包含不支持的字符：{ch}"));
        }
    }
    if out.is_empty() {
        return Err("请输入电话号码".into());
    }
    if out.len() > 24 {
        return Err("电话号码长度不能超过 24 位".into());
    }
    Ok(out)
}

/// Validate a single DTMF tone character (`0-9`, `A-D`, `*`, `#`).
pub fn sanitize_dtmf_tone(raw: &str) -> Result<char, String> {
    let s = raw.trim();
    let mut chars = s.chars();
    let Some(ch) = chars.next() else {
        return Err("DTMF 按键不能为空".into());
    };
    if chars.next().is_some() {
        return Err("单次仅支持发送 1 位 DTMF 按键".into());
    }
    let up = ch.to_ascii_uppercase();
    if up.is_ascii_digit() || matches!(up, 'A' | 'B' | 'C' | 'D' | '*' | '#') {
        Ok(up)
    } else {
        Err(format!("不支持的 DTMF 按键：{ch}"))
    }
}

/// Extract numeric call IDs from `mmcli -m <idx> --voice-list-calls` output.
pub fn parse_mmcli_call_ids(raw: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for line in raw.lines() {
        if let Some(pos) = line.find("/Call/") {
            let id: String = line[pos + 6..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if !id.is_empty() && !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids
}

/// Parse `mmcli -o <id> -K` output into a `ParsedMmcliCall`.
pub fn parse_mmcli_call_kv(raw: &str, id: &str) -> ParsedMmcliCall {
    let mut c = ParsedMmcliCall {
        id: id.to_string(),
        ..Default::default()
    };
    for line in raw.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if val.is_empty() || val == "--" {
            continue;
        }
        match key {
            "call.properties.number" => c.number = val.to_string(),
            "call.properties.direction" => c.direction = val.to_ascii_lowercase(),
            "call.properties.state" => c.state = val.to_ascii_lowercase(),
            "call.properties.state-reason" => c.state_reason = val.to_ascii_lowercase(),
            _ => {}
        }
    }
    c
}

pub fn call_state_label(state: &str) -> &'static str {
    match state {
        "dialing" => "正在呼叫…",
        "ringing-out" => "对方响铃中…",
        "ringing-in" => "来电响铃",
        "active" => "通话中",
        "held" => "通话保持",
        "waiting" => "来电等待",
        "terminated" => "已挂断",
        _ => "连接中…",
    }
}

// ---------------- Pure-Rust QMI_VOICE (svc=0x09) Wire Codecs ----------------

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const QMI_VOICE_IND_REGISTER: u16 = 0x0003;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const QMI_VOICE_DIAL_CALL: u16 = 0x0020;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const QMI_VOICE_END_CALL: u16 = 0x0021;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const QMI_VOICE_ANSWER_CALL: u16 = 0x0022;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const QMI_VOICE_BURST_DTMF: u16 = 0x0028;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const QMI_VOICE_ALL_CALL_STATUS_IND: u16 = 0x002e;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const QMI_VOICE_GET_ALL_CALL_INFO: u16 = 0x002f;

pub fn qmi_voice_state_str(code: u8) -> &'static str {
    match code {
        0x01 | 0x04 => "dialing",
        0x02 | 0x0a | 0x0b => "ringing-in",
        0x03 => "active",
        0x05 => "ringing-out",
        0x06 => "held",
        0x07 => "waiting",
        0x08 | 0x09 => "terminated",
        _ => "unknown",
    }
}

pub fn qmi_voice_direction_str(code: u8) -> &'static str {
    match code {
        0x01 => "outgoing",
        0x02 => "incoming",
        _ => "",
    }
}

/// Build `QMI_VOICE_INDICATION_REGISTER (0x0003)` TLVs enabling call, codec, and DTMF events.
pub fn build_qmi_voice_ind_register_tlvs() -> Vec<u8> {
    let mut tlvs = Vec::with_capacity(12);
    push_tlv(&mut tlvs, 0x10, &[1]); // DTMF Events
    push_tlv(&mut tlvs, 0x13, &[1]); // Call Notification Events (ALL_CALL_STATUS_IND)
    push_tlv(&mut tlvs, 0x15, &[1]); // Speech Codec Events
    tlvs
}

/// Build `QMI_VOICE_DIAL_CALL (0x0020)` TLVs (TLV `0x01` raw ASCII calling number).
pub fn build_qmi_voice_dial_tlvs(number: &str) -> Vec<u8> {
    let mut tlvs = Vec::with_capacity(number.len() + 3);
    push_tlv(&mut tlvs, 0x01, number.as_bytes());
    tlvs
}

/// Build single-byte Call ID TLV (`0x01`) for `END_CALL (0x0021)` / `ANSWER_CALL (0x0022)`.
pub fn build_qmi_voice_call_id_tlv(call_id: u8) -> Vec<u8> {
    let mut tlvs = Vec::with_capacity(4);
    push_tlv(&mut tlvs, 0x01, &[call_id]);
    tlvs
}

/// Build `QMI_VOICE_BURST_DTMF (0x0028)` TLV `0x01` (`[call_id, len=1, ascii_digit]`).
pub fn build_qmi_voice_burst_dtmf_tlvs(call_id: u8, digit: char) -> Vec<u8> {
    let mut tlvs = Vec::with_capacity(6);
    push_tlv(&mut tlvs, 0x01, &[call_id, 1, digit as u8]);
    tlvs
}

/// Parse `QMI_VOICE` response TLV `0x02` (result) and optional TLV `0x10` (`call_id`).
pub fn parse_qmi_voice_call_id_resp(msg: &[u8]) -> Result<Option<u8>, String> {
    parse_qmi_result(msg).map_err(|code| format!("QMI_VOICE 错误码 0x{code:04x}"))?;
    Ok(find_qmi_tlv(msg, 0x10)
        .and_then(|v| v.first().copied()))
}

/// Parse `QMI_VOICE_ALL_CALL_STATUS_IND (0x002E)` (`is_indication=true`: info=`0x01`, num=`0x10`)
/// or `QMI_VOICE_GET_ALL_CALL_INFO (0x002F)` (`is_indication=false`: info=`0x10`, num=`0x11`).
pub fn parse_qmi_voice_calls(msg: &[u8], is_indication: bool) -> Vec<ParsedMmcliCall> {
    if msg.len() < 7 {
        return Vec::new();
    }
    let want_flag = if is_indication { 0x04 } else { 0x02 };
    if msg[0] != want_flag {
        return Vec::new();
    }
    let (info_tag, num_tag) = if is_indication {
        (0x01, 0x10)
    } else {
        (0x10, 0x11)
    };
    let Some(info) = find_qmi_tlv(msg, info_tag) else {
        return Vec::new();
    };
    if info.is_empty() {
        return Vec::new();
    }
    let count = info[0] as usize;
    if info.len() < 1 + count * 7 {
        return Vec::new();
    }
    let mut calls = Vec::with_capacity(count);
    for i in 0..count {
        let off = 1 + i * 7;
        if off + 7 > info.len() {
            break;
        }
        let cid = info[off];
        let state = qmi_voice_state_str(info[off + 1]);
        let dir = qmi_voice_direction_str(info[off + 3]);
        let mode_str = match info[off + 4] {
            0x04 => "lte",
            0x03 => "umts",
            0x02 => "gsm",
            0x01 => "cdma",
            _ => "",
        };
        calls.push(ParsedMmcliCall {
            id: cid.to_string(),
            number: String::new(),
            direction: dir.to_string(),
            state: state.to_string(),
            state_reason: mode_str.to_string(),
        });
    }
    if let Some(nums) = find_qmi_tlv(msg, num_tag)
        && !nums.is_empty()
    {
        let ncount = nums[0] as usize;
        let mut off = 1usize;
        for _ in 0..ncount {
            if off + 3 > nums.len() {
                break;
            }
            let cid = nums[off];
            let nlen = nums[off + 2] as usize;
            off += 3;
            if off + nlen > nums.len() {
                break;
            }
            let raw_num = String::from_utf8_lossy(&nums[off..off + nlen])
                .trim_matches(|c: char| c == '\0' || c.is_ascii_whitespace())
                .to_string();
            off += nlen;
            let cid_s = cid.to_string();
            if let Some(c) = calls.iter_mut().find(|c| c.id == cid_s)
                && !raw_num.is_empty()
            {
                c.number = raw_num;
            }
        }
    }
    calls
}

// ---------------- Persistent Local Call History ----------------

pub fn load_call_recents(path: &Path, limit: usize) -> Vec<CallRecord> {
    let _g = recents_lock().lock().unwrap_or_else(|e| e.into_inner());
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut items: Vec<CallRecord> = raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<CallRecord>(l).ok())
        .collect();
    items.reverse(); // newest first
    if limit > 0 && items.len() > limit {
        items.truncate(limit);
    }
    items
}

pub fn append_call_record(path: &Path, rec: &CallRecord) -> Result<(), String> {
    let _g = recents_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut items: Vec<CallRecord> = fs::read_to_string(path)
        .ok()
        .map(|raw| {
            raw.lines()
                .filter(|l| !l.trim().is_empty())
                .filter_map(|l| serde_json::from_str::<CallRecord>(l).ok())
                .collect()
        })
        .unwrap_or_default();
    if let Some(existing) = items.iter_mut().find(|r| r.id == rec.id) {
        *existing = rec.clone();
    } else if let Some(last) = items.last_mut()
        && last.number == rec.number
        && last.direction == rec.direction
        && rec.started_at.saturating_sub(last.started_at) <= 120
        && !matches!(last.status.as_str(), "answered" | "missed" | "ended")
    {
        last.status = rec.status.clone();
        if rec.duration_secs > last.duration_secs {
            last.duration_secs = rec.duration_secs;
        }
    } else {
        items.push(rec.clone());
    }
    if items.len() > MAX_RECENTS {
        let drop_n = items.len() - MAX_RECENTS;
        items.drain(0..drop_n);
    }
    let mut out = String::new();
    for r in &items {
        if let Ok(line) = serde_json::to_string(r) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    write_file_0600(path, &out)
}

pub fn update_call_record_end(
    path: &Path,
    record_id: &str,
    status: &str,
    duration_secs: u64,
) {
    if record_id.is_empty() {
        return;
    }
    let _g = recents_lock().lock().unwrap_or_else(|e| e.into_inner());
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let mut items: Vec<CallRecord> = raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<CallRecord>(l).ok())
        .collect();
    let mut changed = false;
    for r in &mut items {
        if r.id == record_id {
            r.status = status.to_string();
            r.duration_secs = duration_secs;
            changed = true;
            break;
        }
    }
    if !changed {
        return;
    }
    let mut out = String::new();
    for r in &items {
        if let Ok(line) = serde_json::to_string(r) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    let _ = write_file_0600(path, &out);
}

// ---------------- Host Call Audio UCM Helper ----------------

#[cfg(target_os = "linux")]
fn set_call_audio(on: bool) {
    let bin = Path::new("/usr/bin/baize-call-audio");
    if !bin.is_file() {
        return;
    }
    let mode = if on { "on" } else { "off" };
    let _ = std::process::Command::new(bin).arg(mode).status();
}

#[cfg(not(target_os = "linux"))]
#[allow(dead_code)]
fn set_call_audio(_on: bool) {}

// ---------------- ModemManager Voice Call Operations ----------------

#[cfg(target_os = "linux")]
fn mmcli_list_live_calls(m_idx: &str) -> Vec<ParsedMmcliCall> {
    let Ok(out) = std::process::Command::new("mmcli")
        .args(["-m", m_idx, "--voice-list-calls"])
        .output()
    else {
        return Vec::new();
    };
    let ids = parse_mmcli_call_ids(&String::from_utf8_lossy(&out.stdout));
    let mut calls = Vec::new();
    for cid in ids {
        let Ok(co) = std::process::Command::new("mmcli")
            .args(["-o", &cid, "-K"])
            .output()
        else {
            continue;
        };
        if co.status.success() {
            calls.push(parse_mmcli_call_kv(&String::from_utf8_lossy(&co.stdout), &cid));
        }
    }
    calls
}

#[cfg(target_os = "linux")]
fn mmcli_cleanup_terminated(m_idx: &str, calls: &[ParsedMmcliCall]) {
    for c in calls {
        if c.state == "terminated" {
            let _ = std::process::Command::new("mmcli")
                .args(["-m", m_idx, &format!("--voice-delete-call={}", c.id)])
                .status();
        }
    }
}

#[cfg(target_os = "linux")]
fn qmi_voice_open_ep() -> Result<(qmi_ipa::QrtrClient, qmi_ipa::SvcEp), String> {
    let client = qmi_ipa::QrtrClient::open()?;
    let svcs = client.discover()?;
    if svcs.voice.svc == 0 {
        return Err("未发现 QRTR QMI_VOICE (0x09) 服务".into());
    }
    Ok((client, svcs.voice))
}

#[cfg(target_os = "linux")]
fn qmi_voice_query_calls() -> Result<Vec<ParsedMmcliCall>, String> {
    let (mut cli, ep) = qmi_voice_open_ep()?;
    let resp = cli.call(ep, QMI_VOICE_GET_ALL_CALL_INFO, &[], 2000)?;
    parse_qmi_result(&resp).map_err(|code| format!("QMI_VOICE 查询通话状态失败：0x{code:04x}"))?;
    Ok(parse_qmi_voice_calls(&resp, false))
}

/// Shared cache updated immediately when `QMI_VOICE_ALL_CALL_STATUS_IND (0x002E)` arrives.
#[cfg(target_os = "linux")]
fn qmi_live_calls_cache() -> &'static Mutex<Option<(std::time::Instant, Vec<ParsedMmcliCall>)>> {
    static CACHE: OnceLock<Mutex<Option<(std::time::Instant, Vec<ParsedMmcliCall>)>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

#[cfg(target_os = "linux")]
fn qmi_voice_list_live_calls() -> Vec<ParsedMmcliCall> {
    if let Ok(g) = qmi_live_calls_cache().lock()
        && let Some((ts, ref calls)) = *g
        && ts.elapsed() < Duration::from_secs(2)
    {
        return calls.clone();
    }
    match qmi_voice_query_calls() {
        Ok(calls) => {
            if let Ok(mut g) = qmi_live_calls_cache().lock() {
                *g = Some((std::time::Instant::now(), calls.clone()));
            }
            calls
        }
        Err(_) => Vec::new(),
    }
}

#[cfg(target_os = "linux")]
fn reconcile_live_calls_to_json(home_dir: &Path, calls: &[ParsedMmcliCall]) -> Value {
    let recents_path = phone_recents_path(home_dir);
    let live = calls.iter().find(|c| c.state != "terminated").cloned();
    reconcile_call_watch_state(live.as_ref());

    if let Some(c) = live {
        let now = now_epoch_secs();
        let (duration_secs, ai_mode) = {
            let mut meta = call_meta_lock().lock().unwrap_or_else(|e| e.into_inner());
            if meta.call_id != c.id {
                meta.call_id = c.id.clone();
                meta.number = c.number.clone();
                meta.direction = c.direction.clone();
                meta.started_at = now;
                meta.connected_at = if c.state == "active" { Some(now) } else { None };
                meta.ai_mode = false;
                let rec_id = format!("{now}-call-{}", c.id);
                meta.record_id = rec_id.clone();
                let _ = append_call_record(
                    &recents_path,
                    &CallRecord {
                        id: rec_id,
                        number: c.number.clone(),
                        direction: if c.direction.is_empty() {
                            "incoming".into()
                        } else {
                            c.direction.clone()
                        },
                        status: c.state.clone(),
                        started_at: now,
                        duration_secs: 0,
                        ai_mode: false,
                    },
                );
            } else if meta.number.is_empty() && !c.number.is_empty() {
                meta.number = c.number.clone();
            }
            if c.state == "active" && meta.connected_at.is_none() {
                meta.connected_at = Some(now);
            }
            if matches!(c.state.as_str(), "dialing" | "ringing-out" | "active")
                && !meta.audio_enabled
            {
                stop_ringtone();
                set_call_audio(true);
                meta.audio_enabled = true;
            }
            let dur = meta
                .connected_at
                .map(|t| now.saturating_sub(t))
                .unwrap_or(0);
            (dur, meta.ai_mode)
        };
        json!({
            "id": c.id,
            "number": c.number,
            "direction": c.direction,
            "state": c.state,
            "state_label": call_state_label(&c.state),
            "state_reason": c.state_reason,
            "duration_secs": duration_secs,
            "ai_mode": ai_mode,
            "ringtone_silenced": is_ringtone_silenced(&c.id),
        })
    } else {
        // No live call: finalize previous call metadata and restore HiFi audio if needed.
        let prev = {
            let mut meta = call_meta_lock().lock().unwrap_or_else(|e| e.into_inner());
            if !meta.call_id.is_empty() || meta.audio_enabled {
                let p = meta.clone();
                *meta = ActiveCallMeta::default();
                Some(p)
            } else {
                None
            }
        };
        if let Some(p) = prev {
            if p.audio_enabled {
                set_call_audio(false);
            }
            let dur = p
                .connected_at
                .map(|t| now_epoch_secs().saturating_sub(t))
                .unwrap_or(0);
            let final_status = if p.connected_at.is_some() {
                "answered"
            } else if p.direction == "incoming" {
                "missed"
            } else {
                "ended"
            };
            update_call_record_end(&recents_path, &p.record_id, final_status, dur);
        }
        Value::Null
    }
}

pub fn phone_status_json(home_dir: &Path) -> Value {
    let recents_path = phone_recents_path(home_dir);
    let cell = crate::settings_cellular::cellular_status(Path::new(
        crate::settings_cellular::CELLULAR_CONF_PATH,
    ));
    let ims = crate::cellular_sms::read_ims_sms_status();
    let volte_ready = ims.ims_volte || ims.ims_registered;

    #[cfg(target_os = "linux")]
    let backend = detect_backend();
    #[cfg(not(target_os = "linux"))]
    let backend = crate::settings_cellular::CellularBackend::Unavailable;

    #[cfg(target_os = "linux")]
    let active_call_val = match backend {
        CellularBackend::ModemManager => {
            if let Some(m_idx) = crate::settings_cellular::mmcli_find_first_modem() {
                let calls = mmcli_list_live_calls(&m_idx);
                mmcli_cleanup_terminated(&m_idx, &calls);
                reconcile_live_calls_to_json(home_dir, &calls)
            } else {
                Value::Null
            }
        }
        CellularBackend::QmiIpa => {
            let calls = qmi_voice_list_live_calls();
            reconcile_live_calls_to_json(home_dir, &calls)
        }
        CellularBackend::Unavailable => Value::Null,
    };
    #[cfg(not(target_os = "linux"))]
    let active_call_val = Value::Null;

    let recents = load_call_recents(&recents_path, 50);
    json!({
        "available": cell.available && cell.sim_present,
        "backend": backend.as_str(),
        "registered": cell.registered,
        "volte_ready": volte_ready,
        "carrier": cell.carrier,
        "rat": cell.rat,
        "active_call": active_call_val,
        "recents": recents,
    })
}

pub fn phone_dial(home_dir: &Path, number: &str, ai_mode: bool) -> Result<Value, String> {
    let clean = sanitize_dial_number(number)?;
    #[cfg(target_os = "linux")]
    {
        let cid = match detect_backend() {
            CellularBackend::ModemManager => {
                let m_idx = crate::settings_cellular::mmcli_find_first_modem()
                    .ok_or("未检测到可用的移动网络调制解调器")?;
                let create = std::process::Command::new("mmcli")
                    .args(["-m", &m_idx, &format!("--voice-create-call=number={clean}")])
                    .output()
                    .map_err(|e| format!("调用 mmcli 创建通话失败：{e}"))?;
                if !create.status.success() {
                    let err = String::from_utf8_lossy(&create.stderr).trim().to_string();
                    return Err(format!("创建通话失败：{err}"));
                }
                let out_txt = String::from_utf8_lossy(&create.stdout);
                let cid = parse_mmcli_call_ids(&out_txt)
                    .into_iter()
                    .next()
                    .ok_or_else(|| format!("未解析到通话 ID：{}", out_txt.trim()))?;

                set_call_audio(true);
                let start = std::process::Command::new("mmcli")
                    .args(["-o", &cid, "--start"])
                    .output()
                    .map_err(|e| format!("调用 mmcli 拨出失败：{e}"))?;
                if !start.status.success() {
                    let err = String::from_utf8_lossy(&start.stderr).trim().to_string();
                    let _ = std::process::Command::new("mmcli")
                        .args(["-m", &m_idx, &format!("--voice-delete-call={cid}")])
                        .status();
                    set_call_audio(false);
                    return Err(format!("拨号失败：{err}"));
                }
                cid
            }
            CellularBackend::QmiIpa => {
                let (mut cli, ep) = qmi_voice_open_ep()?;
                set_call_audio(true);
                let tlvs = build_qmi_voice_dial_tlvs(&clean);
                let resp = match cli.call(ep, QMI_VOICE_DIAL_CALL, &tlvs, 5000) {
                    Ok(r) => r,
                    Err(e) => {
                        set_call_audio(false);
                        return Err(format!("QMI 拨号失败：{e}"));
                    }
                };
                let cid_u8 = match parse_qmi_voice_call_id_resp(&resp) {
                    Ok(Some(id)) => id,
                    Ok(None) => 1,
                    Err(e) => {
                        set_call_audio(false);
                        return Err(format!("QMI 拨号被拒绝：{e}"));
                    }
                };
                if let Ok(mut g) = qmi_live_calls_cache().lock() {
                    *g = None;
                }
                cid_u8.to_string()
            }
            CellularBackend::Unavailable => {
                return Err("未检测到可用的移动网络调制解调器".into());
            }
        };

        let now = now_epoch_secs();
        let rec_id = format!("{now}-call-{cid}");
        let rec = CallRecord {
            id: rec_id.clone(),
            number: clean.clone(),
            direction: "outgoing".into(),
            status: "dialing".into(),
            started_at: now,
            duration_secs: 0,
            ai_mode,
        };
        let _ = append_call_record(&phone_recents_path(home_dir), &rec);
        {
            let mut meta = call_meta_lock().lock().unwrap_or_else(|e| e.into_inner());
            *meta = ActiveCallMeta {
                call_id: cid,
                record_id: rec_id,
                number: clean,
                direction: "outgoing".into(),
                ai_mode,
                started_at: now,
                connected_at: None,
                audio_enabled: true,
            };
        }
        return Ok(phone_status_json(home_dir));
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (home_dir, clean, ai_mode);
        Err("仅支持在 Linux 手机端拨打电话".into())
    }
}

pub fn phone_answer(home_dir: &Path, call_id: &str) -> Result<Value, String> {
    #[cfg(target_os = "linux")]
    {
        let cid = match detect_backend() {
            CellularBackend::ModemManager => {
                let m_idx = crate::settings_cellular::mmcli_find_first_modem()
                    .ok_or("未检测到可用的移动网络调制解调器")?;
                let cid = if !call_id.trim().is_empty() && call_id.chars().all(|c| c.is_ascii_digit()) {
                    call_id.trim().to_string()
                } else {
                    mmcli_list_live_calls(&m_idx)
                        .into_iter()
                        .find(|c| c.state == "ringing-in" || c.state == "waiting")
                        .map(|c| c.id)
                        .ok_or("当前没有等待接听的来电")?
                };
                // Stop ringtone synchronously so /bin/snd-play releases speaker PCM before Voice Call UCM.
                stop_ringtone();
                RINGING_IN.store(false, Ordering::Relaxed);
                set_call_audio(true);
                let out = std::process::Command::new("mmcli")
                    .args(["-o", &cid, "--accept"])
                    .output()
                    .map_err(|e| format!("接听失败：{e}"))?;
                if !out.status.success() {
                    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    return Err(format!("接听通话失败：{err}"));
                }
                cid
            }
            CellularBackend::QmiIpa => {
                let cid_u8: u8 = if let Ok(id) = call_id.trim().parse::<u8>()
                    && id > 0
                {
                    id
                } else {
                    qmi_voice_list_live_calls()
                        .into_iter()
                        .find(|c| c.state == "ringing-in" || c.state == "waiting")
                        .and_then(|c| c.id.parse::<u8>().ok())
                        .ok_or("当前没有等待接听的来电")?
                };
                stop_ringtone();
                RINGING_IN.store(false, Ordering::Relaxed);
                set_call_audio(true);
                let (mut cli, ep) = qmi_voice_open_ep()?;
                let tlvs = build_qmi_voice_call_id_tlv(cid_u8);
                let resp = cli.call(ep, QMI_VOICE_ANSWER_CALL, &tlvs, 4000)?;
                parse_qmi_voice_call_id_resp(&resp).map_err(|e| format!("QMI 接听通话失败：{e}"))?;
                if let Ok(mut g) = qmi_live_calls_cache().lock() {
                    *g = None;
                }
                cid_u8.to_string()
            }
            CellularBackend::Unavailable => {
                return Err("当前设备基带未就绪，无法接听通话".into());
            }
        };
        if let Ok(mut meta) = call_meta_lock().lock() {
            meta.call_id = cid;
            meta.audio_enabled = true;
            if meta.connected_at.is_none() {
                meta.connected_at = Some(now_epoch_secs());
            }
        }
        return Ok(phone_status_json(home_dir));
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (home_dir, call_id);
        Err("仅支持在 Linux 手机端接听电话".into())
    }
}

pub fn phone_hangup(home_dir: &Path, call_id: &str) -> Result<Value, String> {
    #[cfg(target_os = "linux")]
    {
        stop_ringtone();
        RINGING_IN.store(false, Ordering::Relaxed);
        match detect_backend() {
            CellularBackend::ModemManager => {
                let m_idx = crate::settings_cellular::mmcli_find_first_modem()
                    .ok_or("未检测到可用的移动网络调制解调器")?;
                let clean_id = call_id.trim();
                if !clean_id.is_empty() && clean_id.chars().all(|c| c.is_ascii_digit()) {
                    let _ = std::process::Command::new("mmcli")
                        .args(["-o", clean_id, "--hangup"])
                        .status();
                    let _ = std::process::Command::new("mmcli")
                        .args(["-m", &m_idx, &format!("--voice-delete-call={clean_id}")])
                        .status();
                } else {
                    let _ = std::process::Command::new("mmcli")
                        .args(["-m", &m_idx, "--voice-hangup-all"])
                        .status();
                }
                let calls = mmcli_list_live_calls(&m_idx);
                mmcli_cleanup_terminated(&m_idx, &calls);
            }
            CellularBackend::QmiIpa => {
                let (mut cli, ep) = qmi_voice_open_ep()?;
                let targets: Vec<u8> = if let Ok(id) = call_id.trim().parse::<u8>()
                    && id > 0
                {
                    vec![id]
                } else {
                    qmi_voice_list_live_calls()
                        .into_iter()
                        .filter(|c| c.state != "terminated")
                        .filter_map(|c| c.id.parse::<u8>().ok())
                        .collect()
                };
                for cid_u8 in targets {
                    let tlvs = build_qmi_voice_call_id_tlv(cid_u8);
                    let _ = cli.call(ep, QMI_VOICE_END_CALL, &tlvs, 3000);
                }
                if let Ok(mut g) = qmi_live_calls_cache().lock() {
                    *g = None;
                }
            }
            CellularBackend::Unavailable => {
                return Err("当前设备基带未就绪，无法挂断通话".into());
            }
        }
        set_call_audio(false);
        return Ok(phone_status_json(home_dir));
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (home_dir, call_id);
        Err("仅支持在 Linux 手机端挂断电话".into())
    }
}

pub fn phone_dtmf(call_id: &str, tone: &str) -> Result<Value, String> {
    let ch = sanitize_dtmf_tone(tone)?;
    #[cfg(target_os = "linux")]
    {
        match detect_backend() {
            CellularBackend::ModemManager => {
                let m_idx = crate::settings_cellular::mmcli_find_first_modem()
                    .ok_or("未检测到可用的移动网络调制解调器")?;
                let cid = if !call_id.trim().is_empty() && call_id.chars().all(|c| c.is_ascii_digit()) {
                    call_id.trim().to_string()
                } else {
                    mmcli_list_live_calls(&m_idx)
                        .into_iter()
                        .find(|c| c.state == "active")
                        .map(|c| c.id)
                        .ok_or("当前没有进行中的通话")?
                };
                let out = std::process::Command::new("mmcli")
                    .args(["-o", &cid, &format!("--send-dtmf={ch}")])
                    .output()
                    .map_err(|e| format!("发送按键音失败：{e}"))?;
                if !out.status.success() {
                    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    return Err(format!("发送按键音失败：{err}"));
                }
                return Ok(json!({ "ok": true, "call_id": cid, "tone": ch.to_string() }));
            }
            CellularBackend::QmiIpa => {
                let cid_u8: u8 = if let Ok(id) = call_id.trim().parse::<u8>()
                    && id > 0
                {
                    id
                } else {
                    qmi_voice_list_live_calls()
                        .into_iter()
                        .find(|c| c.state == "active")
                        .and_then(|c| c.id.parse::<u8>().ok())
                        .ok_or("当前没有进行中的通话")?
                };
                let (mut cli, ep) = qmi_voice_open_ep()?;
                let tlvs = build_qmi_voice_burst_dtmf_tlvs(cid_u8, ch);
                let resp = cli.call(ep, QMI_VOICE_BURST_DTMF, &tlvs, 3000)?;
                parse_qmi_result(&resp).map_err(|code| format!("发送按键音失败：QMI 0x{code:04x}"))?;
                return Ok(json!({ "ok": true, "call_id": cid_u8.to_string(), "tone": ch.to_string() }));
            }
            CellularBackend::Unavailable => {
                return Err("当前基带后端不支持 DTMF 按键".into());
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (call_id, ch);
        Err("仅支持在 Linux 手机端发送按键音".into())
    }
}

pub fn phone_recents_json(home_dir: &Path, limit: usize) -> Value {
    let recents = load_call_recents(&phone_recents_path(home_dir), limit);
    json!({
        "ok": true,
        "recents": recents,
    })
}

static WATCHER_STARTED: OnceLock<()> = OnceLock::new();

/// Background voice-call watcher for both `ModemManager` (mainline phones) and `QmiIpa`
/// (direct QRTR `QMI_VOICE` 0x09 phones): detects incoming calls immediately, wakes OLED,
/// rings speaker, auto-opens the Phone UI, records history, and restores HiFi audio on hangup.
pub fn spawn_voice_watcher(home_dir: PathBuf) {
    if WATCHER_STARTED.set(()).is_err() {
        return;
    }
    #[cfg(target_os = "linux")]
    std::thread::spawn(move || {
        // Wait for modem backend bringup.
        let mut backend = detect_backend();
        for _ in 0..30 {
            if backend != CellularBackend::Unavailable {
                break;
            }
            std::thread::sleep(Duration::from_secs(3));
            backend = detect_backend();
        }
        match backend {
            CellularBackend::ModemManager => loop {
                let has_active = {
                    let st = phone_status_json(&home_dir);
                    !st.get("active_call").map(Value::is_null).unwrap_or(true)
                };
                std::thread::sleep(Duration::from_millis(if has_active { 500 } else { 1000 }));
            },
            CellularBackend::QmiIpa => loop {
                let Ok((mut cli, ep)) = qmi_voice_open_ep() else {
                    std::thread::sleep(Duration::from_secs(5));
                    continue;
                };
                let reg_tlvs = build_qmi_voice_ind_register_tlvs();
                let _ = cli.call(ep, QMI_VOICE_IND_REGISTER, &reg_tlvs, 3000);
                // Seed initial state once upon registering
                if let Ok(resp) = cli.call(ep, QMI_VOICE_GET_ALL_CALL_INFO, &[], 2000)
                    && parse_qmi_result(&resp).is_ok()
                {
                    let calls = parse_qmi_voice_calls(&resp, false);
                    if let Ok(mut g) = qmi_live_calls_cache().lock() {
                        *g = Some((std::time::Instant::now(), calls.clone()));
                    }
                    let _ = reconcile_live_calls_to_json(&home_dir, &calls);
                }
                let mut idle_ticks = 0u32;
                loop {
                    if let Some((msg_id, pkt)) = cli.recv_indication(ep, 2000) {
                        if msg_id == QMI_VOICE_ALL_CALL_STATUS_IND {
                            let calls = parse_qmi_voice_calls(&pkt, true);
                            if let Ok(mut g) = qmi_live_calls_cache().lock() {
                                *g = Some((std::time::Instant::now(), calls.clone()));
                            }
                            let _ = reconcile_live_calls_to_json(&home_dir, &calls);
                            idle_ticks = 0;
                        }
                    } else {
                        idle_ticks = idle_ticks.saturating_add(1);
                        // Periodic reconciliation while call active (every 2s) or idle (every 10s)
                        if is_call_in_progress() || idle_ticks >= 5 {
                            idle_ticks = 0;
                            match cli.call(ep, QMI_VOICE_GET_ALL_CALL_INFO, &[], 2000) {
                                Ok(resp) if parse_qmi_result(&resp).is_ok() => {
                                    let calls = parse_qmi_voice_calls(&resp, false);
                                    if let Ok(mut g) = qmi_live_calls_cache().lock() {
                                        *g = Some((std::time::Instant::now(), calls.clone()));
                                    }
                                    let _ = reconcile_live_calls_to_json(&home_dir, &calls);
                                }
                                Err(_) => break, // reopen QRTR socket on modem SSR/reset
                                _ => {}
                            }
                        }
                    }
                }
                std::thread::sleep(Duration::from_secs(2));
            },
            CellularBackend::Unavailable => {}
        }
    });
    #[cfg(not(target_os = "linux"))]
    let _ = home_dir;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_dial_number_positive_and_negative() {
        assert_eq!(sanitize_dial_number("10000").unwrap(), "10000");
        assert_eq!(sanitize_dial_number(" +86 138-0013-8000 ").unwrap(), "+8613800138000");
        assert_eq!(sanitize_dial_number("*#06#").unwrap(), "*#06#");

        // Negative: empty, shell injection, mid-string '+', overly long
        assert!(sanitize_dial_number("").is_err());
        assert!(sanitize_dial_number("   ").is_err());
        assert!(sanitize_dial_number("10000;rm -rf /").is_err());
        assert!(sanitize_dial_number("138+0013").is_err());
        assert!(sanitize_dial_number("1234567890123456789012345").is_err());
    }

    #[test]
    fn sanitize_dtmf_tone_positive_and_negative() {
        assert_eq!(sanitize_dtmf_tone("1").unwrap(), '1');
        assert_eq!(sanitize_dtmf_tone("#").unwrap(), '#');
        assert_eq!(sanitize_dtmf_tone("a").unwrap(), 'A');
        assert!(sanitize_dtmf_tone("").is_err());
        assert!(sanitize_dtmf_tone("12").is_err());
        assert!(sanitize_dtmf_tone("z").is_err());
    }

    #[test]
    fn parse_mmcli_call_list_and_kv() {
        let list = "    /org/freedesktop/ModemManager1/Call/0 (outgoing, active)\n    /org/freedesktop/ModemManager1/Call/1 (incoming, terminated)\n";
        assert_eq!(parse_mmcli_call_ids(list), vec!["0", "1"]);
        assert!(parse_mmcli_call_ids("No calls were found").is_empty());

        let kv = "\
call.dbus-path               : /org/freedesktop/ModemManager1/Call/0
call.properties.number       : 10000
call.properties.direction    : outgoing
call.properties.state        : active
call.properties.state-reason : accepted
";
        let c = parse_mmcli_call_kv(kv, "0");
        assert_eq!(c.id, "0");
        assert_eq!(c.number, "10000");
        assert_eq!(c.direction, "outgoing");
        assert_eq!(c.state, "active");
        assert_eq!(call_state_label(&c.state), "通话中");
    }

    #[test]
    fn call_recents_persistence_and_update() {
        let dir = std::env::temp_dir().join(format!("baize-phone-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = phone_recents_path(&dir);
        let r1 = CallRecord {
            id: "1700000000-call-0".into(),
            number: "10000".into(),
            direction: "outgoing".into(),
            status: "dialing".into(),
            started_at: 1_700_000_000,
            duration_secs: 0,
            ai_mode: false,
        };
        append_call_record(&path, &r1).unwrap();
        update_call_record_end(&path, &r1.id, "answered", 14);
        let loaded = load_call_recents(&path, 10);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].status, "answered");
        assert_eq!(loaded[0].duration_secs, 14);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn incoming_call_alert_silence_and_ringtone_pcm_work_end_to_end() {
        // 1. Ringtone PCM generator sanity (48kHz stereo, 1.1s = 211,200 bytes)
        let pcm = build_ringtone_pcm(48_000, 2);
        assert_eq!(pcm.len(), 48_000 * 1100 / 1000 * 2 * 2);
        let peak = pcm
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(peak > 5_000, "ringtone peak too quiet: {peak}");

        // 2. Clean slate -> outgoing dialing must NOT emit incoming alert
        reconcile_call_watch_state(None);
        assert!(!is_call_in_progress());
        assert!(!is_ringing_in());
        let outgoing = ParsedMmcliCall {
            id: "1".into(),
            number: "10000".into(),
            direction: "outgoing".into(),
            state: "dialing".into(),
            state_reason: String::new(),
        };
        reconcile_call_watch_state(Some(&outgoing));
        assert!(is_call_in_progress());
        assert!(!is_ringing_in());
        assert!(take_incoming_call_alert().is_none());

        // 3. Incoming ringing-in emits alert ONCE, allows silencing without dropping call
        let incoming = ParsedMmcliCall {
            id: "2".into(),
            number: "13800138000".into(),
            direction: "incoming".into(),
            state: "ringing-in".into(),
            state_reason: "incoming-new".into(),
        };
        reconcile_call_watch_state(Some(&incoming));
        assert!(is_call_in_progress());
        assert!(is_ringing_in());
        let alert = take_incoming_call_alert().expect("must emit incoming call alert");
        assert_eq!(alert.call_id, "2");
        assert_eq!(alert.number, "13800138000");

        // Re-polling same ringing call must not re-fire duplicate popups
        reconcile_call_watch_state(Some(&incoming));
        assert!(take_incoming_call_alert().is_none());

        // Silencing ringtone marks silenced while keeping call ringing
        assert!(!is_ringtone_silenced("2"));
        let sil = phone_silence_ringtone("");
        assert_eq!(sil["silenced"], true);
        assert!(is_ringtone_silenced("2"));
        assert!(is_ringing_in());

        // Answering (active) clears ringing_in while keeping call_in_progress
        let mut active = incoming.clone();
        active.state = "active".into();
        reconcile_call_watch_state(Some(&active));
        assert!(is_call_in_progress());
        assert!(!is_ringing_in());

        // Hangup clears everything cleanly so the next incoming call triggers fresh popup
        reconcile_call_watch_state(None);
        assert!(!is_call_in_progress());
        assert!(!is_ringing_in());
        assert!(!is_ringtone_silenced("2"));
    }

    fn wrap_qmi_pkt(flag: u8, msg_id: u16, tlvs: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(7 + tlvs.len());
        out.push(flag);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&msg_id.to_le_bytes());
        out.extend_from_slice(&(tlvs.len() as u16).to_le_bytes());
        out.extend_from_slice(tlvs);
        out
    }

    #[test]
    fn qmi_voice_codecs_parse_indication_and_response_and_reject_errors() {
        // 1. ALL_CALL_STATUS_IND (0x002E): TLV 0x01 (call_info) + TLV 0x10 (remote_party_number)
        let mut ind_tlvs = Vec::new();
        // 2 calls: call_id=1 incoming LTE VoIP ringing-in, call_id=2 outgoing LTE ended
        let call_info = [
            2u8, // count
            1, 0x02, 0x02, 0x02, 0x04, 0, 0, // id=1, INCOMING, VOICE_IP, MT, LTE
            2, 0x09, 0x02, 0x01, 0x04, 0, 0, // id=2, END, VOICE_IP, MO, LTE
        ];
        push_tlv(&mut ind_tlvs, 0x01, &call_info);
        let mut num_tlv = vec![1u8, 1u8, 0u8, 11u8]; // count=1, cid=1, pi=0, len=11
        num_tlv.extend_from_slice(b"13800138000");
        push_tlv(&mut ind_tlvs, 0x10, &num_tlv);
        let ind_pkt = wrap_qmi_pkt(0x04, QMI_VOICE_ALL_CALL_STATUS_IND, &ind_tlvs);

        let parsed_ind = parse_qmi_voice_calls(&ind_pkt, true);
        assert_eq!(parsed_ind.len(), 2);
        assert_eq!(parsed_ind[0].id, "1");
        assert_eq!(parsed_ind[0].state, "ringing-in");
        assert_eq!(parsed_ind[0].direction, "incoming");
        assert_eq!(parsed_ind[0].number, "13800138000");
        assert_eq!(parsed_ind[0].state_reason, "lte");
        assert_eq!(parsed_ind[1].state, "terminated");
        assert_eq!(parsed_ind[1].direction, "outgoing");

        // Negative: indication TLV tags must NOT mis-parse as GET_ALL_CALL_INFO response
        assert!(parse_qmi_voice_calls(&ind_pkt, false).is_empty());

        // 2. GET_ALL_CALL_INFO_RESP (0x002F): TLV 0x02 (ok) + TLV 0x10 (call_info) + TLV 0x11 (number)
        let mut resp_tlvs = Vec::new();
        push_tlv(&mut resp_tlvs, 0x02, &[0, 0, 0, 0]);
        let one_active = [1u8, 3, 0x03, 0x02, 0x01, 0x04, 0, 0]; // id=3, CONVERSATION, MO, LTE
        push_tlv(&mut resp_tlvs, 0x10, &one_active);
        let mut num_resp = vec![1u8, 3u8, 0u8, 5u8];
        num_resp.extend_from_slice(b"10000");
        push_tlv(&mut resp_tlvs, 0x11, &num_resp);
        let resp_pkt = wrap_qmi_pkt(0x02, QMI_VOICE_GET_ALL_CALL_INFO, &resp_tlvs);

        let parsed_resp = parse_qmi_voice_calls(&resp_pkt, false);
        assert_eq!(parsed_resp.len(), 1);
        assert_eq!(parsed_resp[0].id, "3");
        assert_eq!(parsed_resp[0].state, "active");
        assert_eq!(parsed_resp[0].number, "10000");

        // 3. Request builders & call_id response parsing (positive + negative)
        assert_eq!(build_qmi_voice_dial_tlvs("10000"), vec![0x01, 5, 0, b'1', b'0', b'0', b'0', b'0']);
        assert_eq!(build_qmi_voice_call_id_tlv(2), vec![0x01, 1, 0, 2]);
        assert_eq!(build_qmi_voice_burst_dtmf_tlvs(3, '#'), vec![0x01, 3, 0, 3, 1, b'#']);
        assert_eq!(build_qmi_voice_ind_register_tlvs().len(), 12);

        let mut ok_tlvs = Vec::new();
        push_tlv(&mut ok_tlvs, 0x02, &[0, 0, 0, 0]);
        push_tlv(&mut ok_tlvs, 0x10, &[7]);
        assert_eq!(
            parse_qmi_voice_call_id_resp(&wrap_qmi_pkt(0x02, QMI_VOICE_DIAL_CALL, &ok_tlvs)).unwrap(),
            Some(7)
        );

        let mut err_tlvs = Vec::new();
        push_tlv(&mut err_tlvs, 0x02, &[1, 0, 0x1a, 0]); // error=0x001a (NO_EFFECT)
        assert!(
            parse_qmi_voice_call_id_resp(&wrap_qmi_pkt(0x02, QMI_VOICE_ANSWER_CALL, &err_tlvs))
                .is_err()
        );
    }
}
