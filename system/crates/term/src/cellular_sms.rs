//! Native 4G VoLTE / IMS (SMS-over-IP) & SMS receiver for `baize`.
//!
//! Zero Android RIL / `imsdatadaemon` / `imsqmidaemon` bloat — pure Rust over QRTR:
//! 1. **QMI-over-QRTR (`QmiIpa`)**:
//!    - Hosts a minimal QRTR `QMI_IMS_DCM` (`svc=0x0302`, `inst=1`) server so the modem's
//!      internal IMS stack (SIP / IPsec / AKA) can activate its dedicated `ims` PDN via
//!      `QMI_WDS` (`mux_id=2`) without any Android vendor daemons.
//!    - Ensures `QMI_IMSS` (`0x12`) has VoLTE, mobile data, IMS service, and SMS-over-IP
//!      enabled (and auto-promotes non-IMS `"WildCard"` PDC MBN to `"WildCard_IMS"` when
//!      available in the modem's own PDC table).
//!    - Monitors `QMI_IMSA` (`0x21`) registration/service status and listens on `QMI_WMS`
//!      (`0x05`) for live incoming SMS (`WMS_EVENT_REPORT_IND`), decoding both raw IMS
//!      SMS-over-IP TPDUs and SMSC-prefixed 3GPP PDUs (GSM-7, 8-bit, UTF-16BE / UCS-2,
//!      UDH multipart reassembly), acknowledging via `WMS_SEND_ACK` (`0x005a`).
//! 2. **Mainline Linux ModemManager (`ModemManager`)**:
//!    - Polls `mmcli --messaging-list-sms` / `mmcli -s <id> -K`, ingests received SMS into
//!      the same local inbox, and deletes consumed modem slots.
//!
//! Privacy & persistence:
//! - Received SMS are stored locally in `/home/sms/inbox.jsonl` (`0600` perms, capped to
//!   200 messages) and NEVER committed or uploaded.
//! - Machine-blind (D14): zero hardcoded SoC/device names; endpoints are discovered live.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[cfg(target_os = "linux")]
use crate::settings_cellular::{detect_backend, parse_qmi_result, CellularBackend};
use crate::settings_cellular::{find_qmi_tlv, push_tlv, CELLULAR_STATE_DIR};

pub const SMS_INBOX_PATH: &str = "/home/sms/inbox.jsonl";
pub const IMS_SMS_STATE_PATH: &str = "/run/aginx-cell/ims_sms.json";
const MAX_INBOX_MESSAGES: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SmsMessage {
    pub id: String,
    pub from: String,
    pub timestamp: String,
    pub received_at: u64,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub otp: Option<String>,
    #[serde(default)]
    pub via_ims: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImsSmsStatus {
    pub ims_registered: bool,
    pub ims_sms: bool,
    pub ims_volte: bool,
    pub ims_ip: String,
    pub sms_count: usize,
    pub latest_otp: String,
    pub note: String,
}

fn ims_status_lock() -> &'static Mutex<ImsSmsStatus> {
    static LOCK: OnceLock<Mutex<ImsSmsStatus>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(ImsSmsStatus::default()))
}

fn inbox_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn write_file_0600(path: &Path, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = fs::File::create(&tmp).map_err(|e| format!("写入临时文件失败：{e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = f.set_permissions(fs::Permissions::from_mode(0o600));
        }
        f.write_all(body.as_bytes())
            .map_err(|e| format!("写入数据失败：{e}"))?;
        let _ = f.sync_all();
    }
    fs::rename(&tmp, path).map_err(|e| format!("提交文件失败：{e}"))?;
    Ok(())
}

// ---------------- Persistent local inbox (`/home/sms/inbox.jsonl`) ----------------

pub fn load_sms_inbox(path: &Path, limit: usize) -> Vec<SmsMessage> {
    let _g = inbox_lock().lock().unwrap_or_else(|e| e.into_inner());
    load_sms_inbox_unlocked(path, limit)
}

fn load_sms_inbox_unlocked(path: &Path, limit: usize) -> Vec<SmsMessage> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut items: Vec<SmsMessage> = raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<SmsMessage>(l).ok())
        .collect();
    items.reverse(); // newest first
    if limit > 0 && items.len() > limit {
        items.truncate(limit);
    }
    items
}

pub fn append_sms_inbox(path: &Path, msg: &SmsMessage) -> Result<bool, String> {
    let _g = inbox_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut items: Vec<SmsMessage> = fs::read_to_string(path)
        .ok()
        .map(|raw| {
            raw.lines()
                .filter(|l| !l.trim().is_empty())
                .filter_map(|l| serde_json::from_str::<SmsMessage>(l).ok())
                .collect()
        })
        .unwrap_or_default();

    // Deduplicate carrier retries arriving within 90s with identical sender + body.
    if let Some(last) = items.last() {
        if last.from == msg.from
            && last.text == msg.text
            && msg.received_at.saturating_sub(last.received_at) <= 90
        {
            return Ok(false);
        }
    }

    items.push(msg.clone());
    if items.len() > MAX_INBOX_MESSAGES {
        let drop_n = items.len() - MAX_INBOX_MESSAGES;
        items.drain(0..drop_n);
    }

    let mut out = String::new();
    for m in &items {
        if let Ok(line) = serde_json::to_string(m) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    write_file_0600(path, &out)?;
    Ok(true)
}

pub fn sms_inbox_path(home_dir: &Path) -> PathBuf {
    home_dir.join("sms/inbox.jsonl")
}

pub fn sms_read_at_path(inbox_path: &Path) -> PathBuf {
    inbox_path.with_file_name("read_at")
}

pub fn sms_inbox_watch_stamp(inbox_path: &Path) -> (Option<SystemTime>, Option<SystemTime>) {
    let inbox_mt = fs::metadata(inbox_path).and_then(|m| m.modified()).ok();
    let read_mt = fs::metadata(sms_read_at_path(inbox_path))
        .and_then(|m| m.modified())
        .ok();
    (inbox_mt, read_mt)
}

pub fn read_sms_read_at(inbox_path: &Path) -> u64 {
    fs::read_to_string(sms_read_at_path(inbox_path))
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

pub fn sms_unread_count(inbox_path: &Path) -> usize {
    let read_at = read_sms_read_at(inbox_path);
    let msgs = load_sms_inbox(inbox_path, 0);
    msgs.iter().filter(|m| m.received_at > read_at).count()
}

pub fn mark_sms_read(inbox_path: &Path) -> Result<u64, String> {
    let msgs = load_sms_inbox(inbox_path, 0);
    let latest_ts = msgs.iter().map(|m| m.received_at).max().unwrap_or(0);
    let stamp = now_epoch_secs().max(latest_ts);
    write_file_0600(&sms_read_at_path(inbox_path), &format!("{stamp}\n"))?;
    Ok(stamp)
}

fn sync_ims_status_from_items(items: &[SmsMessage]) {
    if let Ok(mut st) = ims_status_lock().lock() {
        st.sms_count = items.len();
        st.latest_otp = items
            .iter()
            .rev()
            .find_map(|m| m.otp.clone())
            .unwrap_or_default();
        let snap = st.clone();
        drop(st);
        persist_ims_status(&snap);
    }
}

pub fn delete_sms_message(inbox_path: &Path, id: &str) -> Result<bool, String> {
    let needle = id.trim();
    if needle.is_empty() {
        return Err("短信 ID 不能为空".into());
    }
    let _g = inbox_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut items: Vec<SmsMessage> = fs::read_to_string(inbox_path)
        .ok()
        .map(|raw| {
            raw.lines()
                .filter(|l| !l.trim().is_empty())
                .filter_map(|l| serde_json::from_str::<SmsMessage>(l).ok())
                .collect()
        })
        .unwrap_or_default();
    let before = items.len();
    items.retain(|m| m.id != needle);
    if items.len() == before {
        return Ok(false);
    }
    let mut out = String::new();
    for m in &items {
        if let Ok(line) = serde_json::to_string(m) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    write_file_0600(inbox_path, &out)?;
    if inbox_path == Path::new(SMS_INBOX_PATH) {
        sync_ims_status_from_items(&items);
    }
    Ok(true)
}

pub fn delete_sms_thread(inbox_path: &Path, from: &str) -> Result<usize, String> {
    let needle = from.trim();
    if needle.is_empty() {
        return Err("发件号码不能为空".into());
    }
    let _g = inbox_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut items: Vec<SmsMessage> = fs::read_to_string(inbox_path)
        .ok()
        .map(|raw| {
            raw.lines()
                .filter(|l| !l.trim().is_empty())
                .filter_map(|l| serde_json::from_str::<SmsMessage>(l).ok())
                .collect()
        })
        .unwrap_or_default();
    let before = items.len();
    items.retain(|m| m.from.trim() != needle);
    let removed = before.saturating_sub(items.len());
    if removed == 0 {
        return Ok(0);
    }
    let mut out = String::new();
    for m in &items {
        if let Ok(line) = serde_json::to_string(m) {
            out.push_str(&line);
            out.push('\n');
        }
    }
    write_file_0600(inbox_path, &out)?;
    if inbox_path == Path::new(SMS_INBOX_PATH) {
        sync_ims_status_from_items(&items);
    }
    Ok(removed)
}

// ---------------- User-owned SMS auto-forward rules (`/home/sms/rules.json`) ----------------

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SmsForwardRule {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub sender_contains: Vec<String>,
    #[serde(default)]
    pub require_otp: bool,
    pub target_thread: String,
    #[serde(default)]
    pub target_name: String,
    #[serde(default = "default_true")]
    pub include_body: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SmsRulesFile {
    #[serde(default)]
    rules: Vec<SmsForwardRule>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SmsForwardedLog {
    #[serde(default)]
    keys: Vec<String>,
}

const MAX_FORWARDED_KEYS: usize = 300;

fn forward_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

pub fn sms_rules_path(home_dir: &Path) -> PathBuf {
    home_dir.join("sms/rules.json")
}

pub fn sms_forwarded_path(home_dir: &Path) -> PathBuf {
    home_dir.join("sms/forwarded.json")
}

pub fn load_sms_forward_rules(path: &Path) -> Vec<SmsForwardRule> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    if let Ok(wrapped) = serde_json::from_str::<SmsRulesFile>(&raw) {
        return wrapped.rules;
    }
    serde_json::from_str::<Vec<SmsForwardRule>>(&raw).unwrap_or_default()
}

pub fn format_forwarded_sms(rule: &SmsForwardRule, msg: &SmsMessage, otp: Option<&str>) -> String {
    let body = msg.text.trim();
    match (otp, rule.include_body) {
        (Some(code), true) => format!("验证码：{code}\n{body}"),
        (Some(code), false) => format!("验证码：{code}"),
        (None, _) => body.to_string(),
    }
}

pub fn match_sms_forward_rules(
    rules: &[SmsForwardRule],
    msg: &SmsMessage,
) -> Vec<(SmsForwardRule, String)> {
    let otp = msg
        .otp
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| extract_otp_code(&msg.text));
    let hay_text = msg.text.to_lowercase();
    let hay_from = msg.from.to_lowercase();
    let mut out = Vec::new();

    for rule in rules {
        if !rule.enabled {
            continue;
        }
        let target = rule.target_thread.trim();
        if target.is_empty() {
            continue;
        }
        let kws: Vec<String> = rule
            .keywords
            .iter()
            .map(|k| k.trim().to_lowercase())
            .filter(|k| !k.is_empty())
            .collect();
        let senders: Vec<String> = rule
            .sender_contains
            .iter()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        // Guard against empty catch-all rules that would accidentally forward every SMS.
        if kws.is_empty() && senders.is_empty() && !rule.require_otp {
            continue;
        }
        if rule.require_otp && otp.is_none() {
            continue;
        }
        if !kws.is_empty() && !kws.iter().any(|k| hay_text.contains(k) || hay_from.contains(k)) {
            continue;
        }
        if !senders.is_empty() && !senders.iter().any(|s| hay_from.contains(s)) {
            continue;
        }
        let formatted = format_forwarded_sms(rule, msg, otp.as_deref());
        if !formatted.trim().is_empty() {
            out.push((rule.clone(), formatted));
        }
    }
    out
}

/// Evaluate `<home_dir>/sms/rules.json` for `msg`, dispatch matching forwards through `send_fn`,
/// and persist dedup keys to `<home_dir>/sms/forwarded.json` only after successful delivery.
pub fn dispatch_sms_forward_rules_with<F>(
    home_dir: &Path,
    msg: &SmsMessage,
    mut send_fn: F,
) -> usize
where
    F: FnMut(&str, &str) -> Result<(), String>,
{
    let rules = load_sms_forward_rules(&sms_rules_path(home_dir));
    if rules.is_empty() {
        return 0;
    }
    let matches = match_sms_forward_rules(&rules, msg);
    if matches.is_empty() {
        return 0;
    }
    let fwd_path = sms_forwarded_path(home_dir);
    let mut sent_count = 0usize;

    for (rule, text) in matches {
        let dedup_key = format!("{}::{}", rule.id.trim(), msg.id.trim());
        let already = {
            let _g = forward_lock().lock().unwrap_or_else(|e| e.into_inner());
            fs::read_to_string(&fwd_path)
                .ok()
                .and_then(|s| serde_json::from_str::<SmsForwardedLog>(&s).ok())
                .map(|log| log.keys.iter().any(|k| k == &dedup_key))
                .unwrap_or(false)
        };
        if already {
            continue;
        }
        match send_fn(rule.target_thread.trim(), &text) {
            Ok(()) => {
                sent_count += 1;
                let _g = forward_lock().lock().unwrap_or_else(|e| e.into_inner());
                let mut log = fs::read_to_string(&fwd_path)
                    .ok()
                    .and_then(|s| serde_json::from_str::<SmsForwardedLog>(&s).ok())
                    .unwrap_or_default();
                if !log.keys.iter().any(|k| k == &dedup_key) {
                    log.keys.push(dedup_key);
                    if log.keys.len() > MAX_FORWARDED_KEYS {
                        let drop_n = log.keys.len() - MAX_FORWARDED_KEYS;
                        log.keys.drain(0..drop_n);
                    }
                    if let Ok(body) = serde_json::to_string_pretty(&log) {
                        let _ = write_file_0600(&fwd_path, &body);
                    }
                }
            }
            Err(e) => {
                eprintln!(
                    "aginx-term: sms forward rule '{}' -> '{}' failed: {e}",
                    rule.id, rule.target_thread
                );
            }
        }
    }
    sent_count
}

#[cfg(target_os = "linux")]
fn spawn_sms_forward_check(msg: SmsMessage) {
    std::thread::spawn(move || {
        let home = baize_common::home_dir();
        let agent_sock = PathBuf::from(baize_common::DEFAULT_AGENT_SOCKET);
        let n = dispatch_sms_forward_rules_with(&home, &msg, |target_thread, text| {
            let mut res = crate::jianmu_send::jianmu_send_blocking(
                &home,
                &agent_sock,
                target_thread,
                text,
                None,
                None,
            );
            if res.is_err() {
                std::thread::sleep(Duration::from_secs(3));
                res = crate::jianmu_send::jianmu_send_blocking(
                    &home,
                    &agent_sock,
                    target_thread,
                    text,
                    None,
                    None,
                );
            }
            res.map(|_| ())
        });
        if n > 0 {
            eprintln!("aginx-term: cellular-sms auto-forwarded msg={} ({n} rule(s))", msg.id);
        }
    });
}

pub fn clear_sms_inbox(path: &Path) -> Result<(), String> {
    let _g = inbox_lock().lock().unwrap_or_else(|e| e.into_inner());
    if path.exists() {
        write_file_0600(path, "")?;
    }
    if path == Path::new(SMS_INBOX_PATH) {
        sync_ims_status_from_items(&[]);
    }
    Ok(())
}

fn persist_ims_status(st: &ImsSmsStatus) {
    let _ = fs::create_dir_all(CELLULAR_STATE_DIR);
    if let Ok(txt) = serde_json::to_string(st) {
        let tmp = format!("{IMS_SMS_STATE_PATH}.tmp");
        if fs::write(&tmp, txt).is_ok() {
            let _ = fs::rename(&tmp, IMS_SMS_STATE_PATH);
        }
    }
}

/// Sync IMS/VoLTE status discovered via ModemManager's `IMS` bearer (`81voltd`) into the
/// shared IMS status cache so Settings, Messages, and Phone UI all show live `4G VoLTE / IMS`.
pub fn update_mmcli_ims_status(ims_up: bool, ims_ip: &str) {
    let inbox = load_sms_inbox(Path::new(SMS_INBOX_PATH), MAX_INBOX_MESSAGES);
    let latest_otp = inbox
        .iter()
        .find_map(|m| m.otp.clone())
        .unwrap_or_default();
    if let Ok(mut st) = ims_status_lock().lock() {
        st.ims_registered = ims_up;
        st.ims_sms = ims_up;
        st.ims_volte = ims_up;
        st.ims_ip = if ims_up {
            ims_ip.to_string()
        } else {
            String::new()
        };
        st.sms_count = inbox.len();
        st.latest_otp = latest_otp;
        st.note = if ims_up {
            "ModemManager + IMS VoLTE 已就绪".into()
        } else {
            "ModemManager 短信监听已启动".into()
        };
        let snap = st.clone();
        drop(st);
        persist_ims_status(&snap);
    }
}

pub fn read_ims_sms_status() -> ImsSmsStatus {
    // Prefer live in-process status when running inside resident `aginx-term`;
    // fall back to persisted `/run/aginx-cell/ims_sms.json` for CLI queries (`--sms-list`).
    let mut st = ims_status_lock()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    if !st.ims_registered && !st.ims_sms && st.ims_ip.is_empty() && st.note.is_empty() {
        if let Ok(raw) = fs::read_to_string(IMS_SMS_STATE_PATH) {
            if let Ok(disk) = serde_json::from_str::<ImsSmsStatus>(&raw) {
                st = disk;
            }
        }
    }
    let inbox = load_sms_inbox(Path::new(SMS_INBOX_PATH), 0);
    st.sms_count = inbox.len();
    if let Some(code) = inbox.iter().find_map(|m| m.otp.clone()) {
        st.latest_otp = code;
    } else {
        st.latest_otp.clear();
    }
    st
}

pub fn sms_list_json(inbox_path: &Path, limit: usize) -> Value {
    let st = read_ims_sms_status();
    let read_at = read_sms_read_at(inbox_path);
    let all = load_sms_inbox(inbox_path, 0);
    let total_count = all.len();
    let unread_count = all.iter().filter(|m| m.received_at > read_at).count();
    let latest_otp = all
        .iter()
        .find_map(|m| m.otp.clone())
        .unwrap_or_default();
    let mut messages = all;
    if limit > 0 && messages.len() > limit {
        messages.truncate(limit);
    }
    json!({
        "ims_registered": st.ims_registered,
        "ims_sms": st.ims_sms,
        "ims_volte": st.ims_volte,
        "ims_ip": st.ims_ip,
        "sms_count": total_count,
        "unread_count": unread_count,
        "read_at": read_at,
        "latest_otp": latest_otp,
        "note": st.note,
        "messages": messages,
    })
}

pub fn settings_cellular_sms_clear(inbox_path: &Path) -> Result<Value, String> {
    clear_sms_inbox(inbox_path)?;
    Ok(sms_list_json(inbox_path, 50))
}

// ---------------- 3GPP SMS-DELIVER PDU Decoder & Multipart UDH ----------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedSmsPdu {
    pub from: String,
    pub timestamp: String,
    pub pid: u8,
    pub dcs: u8,
    pub text: String,
    pub concat_ref: Option<u16>,
    pub concat_total: u8,
    pub concat_seq: u8,
}

const GSM7_BASIC: &[char; 128] = &[
    '@', '£', '$', '¥', 'è', 'é', 'ù', 'ì', 'ò', 'Ç', '\n', 'Ø', 'ø', '\r', 'Å', 'å',
    'Δ', '_', 'Φ', 'Γ', 'Λ', 'Ω', 'Π', 'Ψ', 'Σ', 'Θ', 'Ξ', '\x1b', 'Æ', 'æ', 'ß', 'É',
    ' ', '!', '"', '#', '¤', '%', '&', '\'', '(', ')', '*', '+', ',', '-', '.', '/',
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', ':', ';', '<', '=', '>', '?',
    '¡', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O',
    'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', 'Ä', 'Ö', 'Ñ', 'Ü', '§',
    '¿', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o',
    'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z', 'ä', 'ö', 'ñ', 'ü', 'à',
];

fn gsm7_ext_char(code: u8) -> Option<char> {
    match code {
        0x0a => Some('\x0c'),
        0x14 => Some('^'),
        0x28 => Some('{'),
        0x29 => Some('}'),
        0x2f => Some('\\'),
        0x3c => Some('['),
        0x3d => Some('~'),
        0x3e => Some(']'),
        0x40 => Some('|'),
        0x65 => Some('€'),
        _ => None,
    }
}

fn decode_gsm7_septets(data: &[u8], total_septets: usize, skip_septets: usize) -> String {
    let mut out = String::new();
    let mut esc = false;
    for i in skip_septets..total_septets {
        let bit = i * 7;
        let b = bit / 8;
        let sh = bit % 8;
        if b >= data.len() {
            break;
        }
        let mut ch = (data[b] >> sh) & 0x7f;
        if sh > 1 && b + 1 < data.len() {
            ch |= (data[b + 1] << (8 - sh)) & 0x7f;
        }
        if esc {
            esc = false;
            if let Some(c) = gsm7_ext_char(ch) {
                out.push(c);
            }
            continue;
        }
        if ch == 0x1b {
            esc = true;
            continue;
        }
        out.push(GSM7_BASIC[ch as usize]);
    }
    out
}

fn decode_utf16be(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i + 1 < bytes.len() {
        units.push(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
        i += 2;
    }
    String::from_utf16_lossy(&units)
}

fn decode_semi_octet_digits(bytes: &[u8], max_digits: usize) -> String {
    let mut s = String::with_capacity(max_digits);
    for &b in bytes {
        let lo = b & 0x0f;
        let hi = (b >> 4) & 0x0f;
        if lo < 10 && s.len() < max_digits {
            s.push((b'0' + lo) as char);
        }
        if hi < 10 && s.len() < max_digits {
            s.push((b'0' + hi) as char);
        }
    }
    s
}

/// Decodes a 3GPP `SMS-DELIVER` PDU, accepting both:
/// - **Raw TPDU** (as delivered over IMS SMS-over-IP via QMI `WMS_EVENT_REPORT_IND`), where
///   byte 0 is directly `TP-FO` (e.g. `0x04`, `0x24`, `0x44`, `0x64`), and
/// - **SMSC-prefixed PDU** (traditional CS/NAS/SIM storage), where byte 0 is the SMSC
///   length (`0x00` or `2..=12` followed by an SMSC TOA byte `0x81`/`0x91`/`0xa1`).
pub fn decode_3gpp_deliver_pdu(pdu: &[u8]) -> Result<DecodedSmsPdu, String> {
    if pdu.len() < 12 {
        return Err(format!("SMS PDU 长度过短：{} 字节", pdu.len()));
    }

    // Detect optional SMSC address prefix vs raw IMS TPDU.
    let mut o = if pdu[0] == 0x00 {
        1
    } else if (2..=12).contains(&pdu[0])
        && 1 + (pdu[0] as usize) + 10 <= pdu.len()
        && matches!(pdu[1], 0x81 | 0x91 | 0xa1)
    {
        1 + pdu[0] as usize
    } else {
        0
    };

    if o + 3 > pdu.len() {
        return Err("SMS PDU 头部截断".into());
    }
    let fo = pdu[o];
    o += 1;
    let has_udhi = (fo & 0x40) != 0;

    let oa_digits = pdu[o] as usize;
    let oa_toa = pdu[o + 1];
    o += 2;
    let oa_bytes = (oa_digits + 1) / 2;
    if o + oa_bytes + 10 > pdu.len() {
        return Err("SMS PDU 发件人或时间戳截断".into());
    }
    let from = if (oa_toa & 0x70) == 0x50 {
        let septets = (oa_digits * 4) / 7;
        decode_gsm7_septets(&pdu[o..o + oa_bytes], septets, 0)
    } else {
        let mut s = String::new();
        if (oa_toa & 0x70) == 0x10 {
            s.push('+');
        }
        s.push_str(&decode_semi_octet_digits(&pdu[o..o + oa_bytes], oa_digits));
        s
    };
    o += oa_bytes;

    let pid = pdu[o];
    let dcs = pdu[o + 1];
    o += 2;

    let scts = &pdu[o..o + 7];
    let d2 = |b: u8| -> u8 { (b & 0x0f) * 10 + ((b >> 4) & 0x0f) };
    let timestamp = format!(
        "20{:02}-{:02}-{:02} {:02}:{:02}:{:02}",
        d2(scts[0]),
        d2(scts[1]),
        d2(scts[2]),
        d2(scts[3]),
        d2(scts[4]),
        d2(scts[5]),
    );
    o += 7;

    let udl = pdu[o] as usize;
    o += 1;
    let ud = &pdu[o..];

    let mut udh_len: usize = 0;
    let mut concat_ref: Option<u16> = None;
    let mut concat_total: u8 = 1;
    let mut concat_seq: u8 = 1;
    if has_udhi && !ud.is_empty() {
        let udhl = ud[0] as usize;
        if 1 + udhl <= ud.len() {
            udh_len = 1 + udhl;
            let mut u = 1;
            while u + 2 <= udh_len {
                let iei = ud[u];
                let iel = ud[u + 1] as usize;
                u += 2;
                if u + iel > udh_len {
                    break;
                }
                if iei == 0x00 && iel == 3 {
                    concat_ref = Some(ud[u] as u16);
                    concat_total = ud[u + 1];
                    concat_seq = ud[u + 2];
                } else if iei == 0x08 && iel == 4 {
                    concat_ref = Some(u16::from_be_bytes([ud[u], ud[u + 1]]));
                    concat_total = ud[u + 2];
                    concat_seq = ud[u + 3];
                }
                u += iel;
            }
        }
    }

    // 3GPP TS 23.038 DCS decoding:
    // - Bits 7..4 == 00xx: bits 3..2 = alphabet (00=GSM7, 01=8-bit, 10=UCS2)
    // - Bits 7..4 == 1111: bit 2 = 0 -> GSM7, 1 -> 8-bit
    let alphabet = if (dcs & 0xc0) == 0x00 {
        (dcs >> 2) & 0x03
    } else if (dcs & 0xf0) == 0xf0 {
        if (dcs & 0x04) != 0 { 1 } else { 0 }
    } else if dcs == 0x08 || dcs == 0x18 {
        2
    } else {
        0
    };

    let text = match alphabet {
        2 => {
            let start = udh_len.min(ud.len());
            let end = udl.min(ud.len());
            if start < end {
                decode_utf16be(&ud[start..end])
            } else {
                String::new()
            }
        }
        1 => {
            let start = udh_len.min(ud.len());
            let end = udl.min(ud.len());
            if start < end {
                String::from_utf8_lossy(&ud[start..end]).to_string()
            } else {
                String::new()
            }
        }
        _ => {
            let skip_septets = if udh_len > 0 {
                (udh_len * 8 + 6) / 7
            } else {
                0
            };
            decode_gsm7_septets(ud, udl, skip_septets)
        }
    };

    Ok(DecodedSmsPdu {
        from,
        timestamp,
        pid,
        dcs,
        text,
        concat_ref,
        concat_total,
        concat_seq,
    })
}

/// Extracts a 4–8 digit verification/OTP code when the message contains common Chinese or
/// English verification keywords. Avoids false positives on plain messages, years, or phone numbers.
pub fn extract_otp_code(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let has_kw = [
        "验证码",
        "校验码",
        "动态码",
        "安全码",
        "确认码",
        "登录码",
        "口令",
        "verification code",
        "security code",
        "passcode",
        "otp",
        "code:",
        "code is",
    ]
    .iter()
    .any(|k| lower.contains(k));
    if !has_kw {
        return None;
    }

    // Collect candidate 4..=8 ASCII digit runs not immediately followed by time/date units
    // like 年/月/日/分/秒 or part of an 11-digit phone number.
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut best: Option<(usize, String)> = None;
    let kw_pos = [
        "验证码",
        "校验码",
        "动态码",
        "安全码",
        "确认码",
        "登录码",
        "code",
        "otp",
    ]
    .iter()
    .filter_map(|k| lower.find(k))
    .min()
    .unwrap_or(0);

    let mut i = 0;
    while i < chars.len() {
        if chars[i].1.is_ascii_digit() {
            let start_idx = i;
            let byte_start = chars[i].0;
            while i < chars.len() && chars[i].1.is_ascii_digit() {
                i += 1;
            }
            let digit_len = i - start_idx;
            if (4..=8).contains(&digit_len) {
                let next_ch = chars.get(i).map(|c| c.1);
                let prev_ch = if start_idx > 0 {
                    Some(chars[start_idx - 1].1)
                } else {
                    None
                };
                if matches!(next_ch, Some('年' | '月' | '日' | '时' | '分' | '秒' | '-'))
                    || matches!(prev_ch, Some('-' | '/'))
                {
                    continue;
                }
                let code: String = chars[start_idx..i].iter().map(|c| c.1).collect();
                let dist = byte_start.abs_diff(kw_pos);
                let prefer = match &best {
                    None => true,
                    Some((bd, bc)) => {
                        // Prefer 6-digit codes and codes closest to the keyword.
                        let score_new = dist + if code.len() == 6 { 0 } else { 32 };
                        let score_old = *bd + if bc.len() == 6 { 0 } else { 32 };
                        score_new < score_old
                    }
                };
                if prefer {
                    best = Some((dist, code));
                }
            }
        } else {
            i += 1;
        }
    }
    best.map(|(_, c)| c)
}

#[derive(Default)]
pub struct MultipartAssembler {
    buckets: HashMap<(String, u16, u8), (Instant, String, bool, HashMap<u8, String>)>,
}

impl MultipartAssembler {
    pub fn push(&mut self, pdu: DecodedSmsPdu, via_ims: bool) -> Option<SmsMessage> {
        // Evict stale incomplete buckets older than 60s.
        let now = Instant::now();
        self.buckets
            .retain(|_, (ts, _, _, _)| now.duration_since(*ts) < Duration::from_secs(60));

        let (text, from, timestamp) = if let Some(cref) = pdu.concat_ref {
            if pdu.concat_total > 1 && pdu.concat_seq >= 1 && pdu.concat_seq <= pdu.concat_total {
                let key = (pdu.from.clone(), cref, pdu.concat_total);
                let entry = self
                    .buckets
                    .entry(key.clone())
                    .or_insert_with(|| (now, pdu.timestamp.clone(), via_ims, HashMap::new()));
                entry.3.insert(pdu.concat_seq, pdu.text);
                if entry.3.len() < pdu.concat_total as usize {
                    return None;
                }
                let (_, ts, v_ims, parts) = self.buckets.remove(&key).unwrap();
                let mut merged = String::new();
                for seq in 1..=pdu.concat_total {
                    if let Some(seg) = parts.get(&seq) {
                        merged.push_str(seg);
                    }
                }
                let otp = extract_otp_code(&merged);
                let rec = now_epoch_secs();
                return Some(SmsMessage {
                    id: format!("{rec}-{cref}"),
                    from: pdu.from,
                    timestamp: ts,
                    received_at: rec,
                    text: merged,
                    otp,
                    via_ims: v_ims,
                });
            }
            (pdu.text, pdu.from, pdu.timestamp)
        } else {
            (pdu.text, pdu.from, pdu.timestamp)
        };

        let otp = extract_otp_code(&text);
        let rec = now_epoch_secs();
        Some(SmsMessage {
            id: format!("{rec}-{}", text.len()),
            from,
            timestamp,
            received_at: rec,
            text,
            otp,
            via_ims,
        })
    }
}

// ---------------- Pure QMI IMS_DCM / WMS / IMSA / IMSS Wire Codecs ----------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DcmPdpActivateReq {
    pub apn: String,
    pub apn_type: u32,
    pub profile_num: u32,
    pub rat_type: u32,
    pub ip_family_raw: u32,
    pub inst_id: Option<u32>,
    pub seq_no: Option<u32>,
}

pub fn parse_dcm_pdp_activate_req(msg: &[u8]) -> Option<DcmPdpActivateReq> {
    let v = find_qmi_tlv(msg, 0x01)?;
    if v.is_empty() {
        return None;
    }
    let slen = v[0] as usize;
    if 1 + slen + 16 > v.len() {
        return None;
    }
    let apn = String::from_utf8_lossy(&v[1..1 + slen]).to_string();
    let p = &v[1 + slen..];
    let apn_type = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
    let profile_num = u32::from_le_bytes([p[4], p[5], p[6], p[7]]);
    let rat_type = u32::from_le_bytes([p[8], p[9], p[10], p[11]]);
    let ip_family_raw = u32::from_le_bytes([p[12], p[13], p[14], p[15]]);
    let inst_id = find_qmi_tlv(msg, 0x10)
        .filter(|b| b.len() >= 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let seq_no = find_qmi_tlv(msg, 0x12)
        .filter(|b| b.len() >= 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    Some(DcmPdpActivateReq {
        apn,
        apn_type,
        profile_num,
        rat_type,
        ip_family_raw,
        inst_id,
        seq_no,
    })
}

pub fn build_dcm_pdp_activate_resp(
    pdp_id: u8,
    inst_id: Option<u32>,
    seq_no: Option<u32>,
) -> Vec<u8> {
    let mut out = Vec::new();
    push_tlv(&mut out, 0x02, &[0, 0, 0, 0]);
    push_tlv(&mut out, 0x10, &[pdp_id]);
    if let Some(inst) = inst_id {
        push_tlv(&mut out, 0x11, &inst.to_le_bytes());
    }
    if let Some(seq) = seq_no {
        push_tlv(&mut out, 0x12, &seq.to_le_bytes());
    }
    out
}

pub fn build_dcm_pdp_activate_ind(
    ok: bool,
    pdp_id: u8,
    inst_id: Option<u32>,
    fam_dcm: u32,
    ip: &str,
    seq_no: Option<u32>,
) -> Vec<u8> {
    let mut out = Vec::new();
    if ok {
        push_tlv(&mut out, 0x02, &[0, 0, 0, 0]);
    } else {
        push_tlv(&mut out, 0x02, &[1, 0, 1, 0]);
    }
    push_tlv(&mut out, 0x01, &[pdp_id]);
    if let Some(inst) = inst_id {
        push_tlv(&mut out, 0x10, &inst.to_le_bytes());
    }
    if ok && !ip.is_empty() && ip.len() <= 40 {
        let mut addr = Vec::with_capacity(5 + ip.len());
        addr.extend_from_slice(&fam_dcm.to_le_bytes());
        addr.push(ip.len() as u8);
        addr.extend_from_slice(ip.as_bytes());
        push_tlv(&mut out, 0x11, &addr);
    }
    if let Some(seq) = seq_no {
        push_tlv(&mut out, 0x12, &seq.to_le_bytes());
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WmsTransferRouteMt {
    pub ack_ind: u8,
    pub txn_id: u32,
    pub format: u8,
    pub on_ims: bool,
    pub pdu: Vec<u8>,
}

pub fn parse_wms_transfer_route_ind(msg: &[u8]) -> Option<WmsTransferRouteMt> {
    let v = find_qmi_tlv(msg, 0x11)?;
    if v.len() < 8 {
        return None;
    }
    let ack_ind = v[0];
    let txn_id = u32::from_le_bytes([v[1], v[2], v[3], v[4]]);
    let format = v[5];
    let dlen = u16::from_le_bytes([v[6], v[7]]) as usize;
    if 8 + dlen > v.len() {
        return None;
    }
    let on_ims = find_qmi_tlv(msg, 0x16)
        .and_then(|b| b.first().copied())
        .map(|b| b != 0)
        .unwrap_or(false);
    Some(WmsTransferRouteMt {
        ack_ind,
        txn_id,
        format,
        on_ims,
        pdu: v[8..8 + dlen].to_vec(),
    })
}

/// Builds `QMI_WMS_SEND_ACK_REQ_V01` (`msg_id = 0x005a`) TLV payload.
pub fn build_wms_send_ack_req(txn_id: u32, is_gw: bool, success: bool, on_ims: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut ack = [0u8; 6];
    ack[0..4].copy_from_slice(&txn_id.to_le_bytes());
    ack[4] = if is_gw { 0x01 } else { 0x00 }; // 1 = WCDMA/GW, 0 = CDMA
    ack[5] = if success { 0x01 } else { 0x00 };
    push_tlv(&mut out, 0x01, &ack);
    if on_ims {
        push_tlv(&mut out, 0x12, &[1]);
    }
    out
}

pub fn parse_imsa_reg_status(msg: &[u8]) -> Option<u32> {
    if let Some(v) = find_qmi_tlv(msg, 0x12).filter(|b| b.len() >= 4) {
        return Some(u32::from_le_bytes([v[0], v[1], v[2], v[3]]));
    }
    if let Some(v) = find_qmi_tlv(msg, 0x11).filter(|b| b.len() >= 4) {
        return Some(u32::from_le_bytes([v[0], v[1], v[2], v[3]]));
    }
    find_qmi_tlv(msg, 0x10)
        .and_then(|b| b.first().copied())
        .map(|b| if b != 0 { 2 } else { 0 })
}

pub fn parse_imsa_service_status(msg: &[u8]) -> (u32, u32) {
    let sms = find_qmi_tlv(msg, 0x10)
        .filter(|b| b.len() >= 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .unwrap_or(0);
    let voip = find_qmi_tlv(msg, 0x11)
        .filter(|b| b.len() >= 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .unwrap_or(0);
    (sms, voip)
}

/// Decode GLib `g_strescape()` octal (`\ooo`) and C escapes (`\n`, `\r`, `\t`, `\\`, `\"`)
/// emitted by `mmcli -s <id> -K` for non-ASCII UTF-8 text (e.g. Chinese SMS bodies).
pub fn unescape_mmcli_kv_string(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            if i + 3 < bytes.len()
                && (b'0'..=b'3').contains(&bytes[i + 1])
                && (b'0'..=b'7').contains(&bytes[i + 2])
                && (b'0'..=b'7').contains(&bytes[i + 3])
            {
                let oct = ((bytes[i + 1] - b'0') << 6)
                    | ((bytes[i + 2] - b'0') << 3)
                    | (bytes[i + 3] - b'0');
                out.push(oct);
                i += 4;
                continue;
            }
            match next {
                b'n' => {
                    out.push(b'\n');
                    i += 2;
                    continue;
                }
                b'r' => {
                    // Drop CR before LF or normalize standalone CR to LF
                    if !(i + 3 < bytes.len() && bytes[i + 2] == b'\\' && bytes[i + 3] == b'n') {
                        out.push(b'\n');
                    }
                    i += 2;
                    continue;
                }
                b't' => {
                    out.push(b'\t');
                    i += 2;
                    continue;
                }
                b'\\' => {
                    out.push(b'\\');
                    i += 2;
                    continue;
                }
                b'"' => {
                    out.push(b'"');
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// Parses `mmcli -s <id> -K` key/value output into an `SmsMessage`.
/// Supports multi-line SMS text continuations and decodes GLib octal-escaped UTF-8 Chinese.
pub fn parse_mmcli_sms_kv(raw: &str, id_hint: &str) -> Option<SmsMessage> {
    let mut from = String::new();
    let mut text = String::new();
    let mut timestamp = String::new();
    let mut state = String::new();
    let mut in_text = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        let is_mm_key = trimmed.starts_with("sms.") && trimmed.contains(':');
        if !is_mm_key {
            if in_text && !trimmed.is_empty() {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(trimmed);
            }
            continue;
        }
        in_text = false;
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let k = k.trim();
        let v = v.trim();
        if v == "--" {
            continue;
        }
        match k {
            "sms.content.number" => from = unescape_mmcli_kv_string(v),
            "sms.content.text" => {
                text = v.to_string();
                in_text = true;
            }
            "sms.properties.timestamp" => timestamp = v.to_string(),
            "sms.properties.state" => state = v.to_lowercase(),
            _ => {}
        }
    }
    let text = unescape_mmcli_kv_string(&text).trim().to_string();
    if text.is_empty() || (!state.is_empty() && state != "received" && state != "receiving") {
        return None;
    }
    let otp = extract_otp_code(&text);
    let rec = now_epoch_secs();
    let ims_on = read_ims_sms_status().ims_registered;
    Some(SmsMessage {
        id: format!("{rec}-mm-{id_hint}"),
        from,
        timestamp,
        received_at: rec,
        text,
        otp,
        via_ims: ims_on,
    })
}

/// Sanitize and validate `(number, text)` for `mmcli --messaging-create-sms`.
pub fn sanitize_sms_send_args(number: &str, text: &str) -> Result<(String, String), String> {
    let clean_num: String = number
        .trim()
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '+')
        .collect();
    if clean_num.is_empty() || clean_num.len() > 24 || clean_num.matches('+').count() > 1 {
        return Err("收件号码格式无效".into());
    }
    if clean_num.contains('+') && !clean_num.starts_with('+') {
        return Err("国际区号 + 只能出现在号码开头".into());
    }
    // Single-line, comma-safe text for mmcli key=value parser (never allow control chars).
    let clean_text: String = text
        .trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .map(|c| match c {
            '\n' | '\t' => ' ',
            '\'' => '’',
            _ => c,
        })
        .collect();
    if clean_text.is_empty() {
        return Err("短信内容不能为空".into());
    }
    if clean_text.chars().count() > 200 {
        return Err("单次发送短信请控制在 200 字以内".into());
    }
    Ok((clean_num, clean_text))
}

/// Send an outgoing SMS via ModemManager (`mmcli`).
pub fn send_sms(number: &str, text: &str) -> Result<Value, String> {
    let (clean_num, clean_text) = sanitize_sms_send_args(number, text)?;
    #[cfg(target_os = "linux")]
    {
        if detect_backend() != CellularBackend::ModemManager {
            return Err("当前基带后端暂仅支持 ModemManager 短信发送".into());
        }
        let m_idx = crate::settings_cellular::mmcli_find_first_modem()
            .ok_or("未检测到可用的移动网络调制解调器")?;
        let spec = format!("--messaging-create-sms=number='{clean_num}',text='{clean_text}'");
        let create = std::process::Command::new("mmcli")
            .args(["-m", &m_idx, &spec])
            .output()
            .map_err(|e| format!("调用 mmcli 创建短信失败：{e}"))?;
        if !create.status.success() {
            let err = String::from_utf8_lossy(&create.stderr).trim().to_string();
            return Err(format!("创建短信失败：{err}"));
        }
        let out_txt = String::from_utf8_lossy(&create.stdout);
        let sid = out_txt
            .lines()
            .find_map(|l| {
                let pos = l.find("/SMS/")?;
                let id: String = l[pos + 5..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if id.is_empty() { None } else { Some(id) }
            })
            .ok_or_else(|| format!("未解析到新建短信 ID：{}", out_txt.trim()))?;
        let send = std::process::Command::new("mmcli")
            .args(["-s", &sid, "--send"])
            .output()
            .map_err(|e| format!("调用 mmcli 发送短信失败：{e}"))?;
        // Clean up sent slot regardless of outcome so modem storage never fills up.
        let _ = std::process::Command::new("mmcli")
            .args(["-m", &m_idx, &format!("--messaging-delete-sms={sid}")])
            .status();
        if !send.status.success() {
            let err = String::from_utf8_lossy(&send.stderr).trim().to_string();
            return Err(format!("短信发送失败：{err}"));
        }
        return Ok(json!({
            "ok": true,
            "to": clean_num,
            "text": clean_text,
            "sms_id": sid,
        }));
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (clean_num, clean_text);
        Err("仅支持在 Linux 手机端发送短信".into())
    }
}

// ---------------- Resident Background Daemon (Linux) ----------------

static DAEMON_STARTED: OnceLock<()> = OnceLock::new();

pub fn spawn_ims_sms_daemon() {
    if DAEMON_STARTED.set(()).is_err() {
        return;
    }
    #[cfg(target_os = "linux")]
    std::thread::spawn(move || {
        // Wait up to 90s for modem backend to come up after cold boot.
        let mut backend = detect_backend();
        for _ in 0..30 {
            if backend != CellularBackend::Unavailable {
                break;
            }
            std::thread::sleep(Duration::from_secs(3));
            backend = detect_backend();
        }
        match backend {
            CellularBackend::QmiIpa => qmi_ims_sms::run_forever(),
            CellularBackend::ModemManager => mmcli_sms::run_forever(),
            CellularBackend::Unavailable => {}
        }
    });
}

#[cfg(target_os = "linux")]
mod mmcli_sms {
    use super::*;
    use std::process::Command;

    pub fn run_forever() {
        {
            if let Ok(mut st) = ims_status_lock().lock() {
                st.note = "ModemManager 短信监听已启动".into();
                let snap = st.clone();
                drop(st);
                persist_ims_status(&snap);
            }
        }
        let conf_path = Path::new(crate::settings_cellular::CELLULAR_CONF_PATH);
        let mut tick: u32 = 0;
        loop {
            if tick % 5 == 0 {
                // Keep cellular status bar & IMS VoLTE badge fresh every ~30s.
                let _ = crate::settings_cellular::cellular_status(conf_path);
            }
            poll_once();
            tick = tick.wrapping_add(1);
            std::thread::sleep(Duration::from_secs(6));
        }
    }

    fn poll_once() {
        let Some(m_idx) = crate::settings_cellular::mmcli_find_first_modem() else {
            return;
        };
        let Ok(sms_list) = Command::new("mmcli")
            .args(["-m", &m_idx, "--messaging-list-sms"])
            .output()
        else {
            return;
        };
        let s_ids: Vec<String> = String::from_utf8_lossy(&sms_list.stdout)
            .lines()
            .filter(|l| l.contains("(received)"))
            .filter_map(|l| {
                let pos = l.find("/SMS/")?;
                let rest = &l[pos + 5..];
                let id: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if id.is_empty() { None } else { Some(id) }
            })
            .collect();
        for sid in s_ids {
            let Ok(out) = Command::new("mmcli").args(["-s", &sid, "-K"]).output() else {
                continue;
            };
            let raw = String::from_utf8_lossy(&out.stdout);
            if let Some(msg) = parse_mmcli_sms_kv(&raw, &sid) {
                eprintln!(
                    "aginx-term: mmcli-sms received (from={} otp={} len={})",
                    msg.from,
                    msg.otp.is_some(),
                    msg.text.chars().count()
                );
                if append_sms_inbox(Path::new(SMS_INBOX_PATH), &msg).unwrap_or(false) {
                    spawn_sms_forward_check(msg);
                }
                let _ = Command::new("mmcli")
                    .args(["-m", &m_idx, &format!("--messaging-delete-sms={sid}")])
                    .status();
                let st = read_ims_sms_status();
                persist_ims_status(&st);
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod qmi_ims_sms {
    use super::*;
    use std::mem;
    use std::net::{Ipv4Addr, Ipv6Addr};

    const AF_QIPCRTR: i32 = 42;
    const QRTR_PORT_CTRL: u32 = 0xffff_fffe;
    const QRTR_TYPE_NEW_SERVER: u32 = 4;
    const QRTR_TYPE_NEW_LOOKUP: u32 = 10;

    const SVC_WDS: u32 = 0x01;
    const SVC_WMS: u32 = 0x05;
    const SVC_IMSS: u32 = 0x12;
    const SVC_IMSA: u32 = 0x21;
    const SVC_PDC: u32 = 0x24;
    const SVC_IMS_DCM: u32 = 0x0302;

    const RMNET_IOCTL_EXTENDED: libc::Ioctl = 0x89fd;
    const RMNET_IOCTL_GET_EPID: u32 = 0x0003;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct SockaddrQrtr {
        sq_family: u16,
        sq_node: u32,
        sq_port: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct QrtrCtrlPkt {
        cmd: u32,
        service: u32,
        instance: u32,
        node: u32,
        port: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct RmnetIoctlExt {
        extended_ioctl: u32,
        data: [u8; 64],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct IfreqExt {
        ifr_name: [u8; 16],
        ifr_data: *mut RmnetIoctlExt,
    }

    #[derive(Clone, Copy, Default)]
    struct Ep {
        svc: u32,
        node: u32,
        port: u32,
    }

    struct QrtrSock {
        fd: i32,
        txn: u16,
    }

    impl QrtrSock {
        fn open() -> Result<Self, String> {
            let fd = unsafe { libc::socket(AF_QIPCRTR, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0) };
            if fd < 0 {
                return Err(format!("QRTR socket: {}", std::io::Error::last_os_error()));
            }
            let me = SockaddrQrtr {
                sq_family: AF_QIPCRTR as u16,
                sq_node: 0,
                sq_port: 0,
            };
            unsafe {
                libc::bind(
                    fd,
                    (&me as *const SockaddrQrtr).cast(),
                    mem::size_of::<SockaddrQrtr>() as libc::socklen_t,
                );
            }
            Ok(Self { fd, txn: 1 })
        }

        fn sockname(&self) -> SockaddrQrtr {
            let mut me = SockaddrQrtr::default();
            let mut ml = mem::size_of::<SockaddrQrtr>() as libc::socklen_t;
            unsafe {
                libc::getsockname(self.fd, (&mut me as *mut SockaddrQrtr).cast(), &mut ml);
            }
            me
        }

        fn register_server(&self, service: u32, instance: u32) -> Result<(), String> {
            let me = self.sockname();
            let pkt = QrtrCtrlPkt {
                cmd: QRTR_TYPE_NEW_SERVER,
                service,
                instance,
                node: me.sq_node,
                port: me.sq_port,
            };
            let dst = SockaddrQrtr {
                sq_family: AF_QIPCRTR as u16,
                sq_node: me.sq_node,
                sq_port: QRTR_PORT_CTRL,
            };
            let rc = unsafe {
                libc::sendto(
                    self.fd,
                    (&pkt as *const QrtrCtrlPkt).cast(),
                    mem::size_of::<QrtrCtrlPkt>(),
                    0,
                    (&dst as *const SockaddrQrtr).cast(),
                    mem::size_of::<SockaddrQrtr>() as libc::socklen_t,
                )
            };
            if rc < 0 {
                return Err(format!(
                    "QRTR NEW_SERVER(0x{service:x}): {}",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(())
        }

        fn lookup(&self, svc: u32) -> Ep {
            let me = self.sockname();
            let pkt = QrtrCtrlPkt {
                cmd: QRTR_TYPE_NEW_LOOKUP,
                service: svc,
                instance: 0,
                node: 0,
                port: 0,
            };
            let dst = SockaddrQrtr {
                sq_family: AF_QIPCRTR as u16,
                sq_node: me.sq_node,
                sq_port: QRTR_PORT_CTRL,
            };
            unsafe {
                libc::sendto(
                    self.fd,
                    (&pkt as *const QrtrCtrlPkt).cast(),
                    mem::size_of::<QrtrCtrlPkt>(),
                    0,
                    (&dst as *const SockaddrQrtr).cast(),
                    mem::size_of::<SockaddrQrtr>() as libc::socklen_t,
                );
            }
            let mut ep = Ep::default();
            let mut pfd = libc::pollfd {
                fd: self.fd,
                events: libc::POLLIN,
                revents: 0,
            };
            for _ in 0..64 {
                if unsafe { libc::poll(&mut pfd, 1, 700) } <= 0 {
                    break;
                }
                let mut r = QrtrCtrlPkt::default();
                let mut src = SockaddrQrtr::default();
                let mut sl = mem::size_of::<SockaddrQrtr>() as libc::socklen_t;
                let n = unsafe {
                    libc::recvfrom(
                        self.fd,
                        (&mut r as *mut QrtrCtrlPkt).cast(),
                        mem::size_of::<QrtrCtrlPkt>(),
                        0,
                        (&mut src as *mut SockaddrQrtr).cast(),
                        &mut sl,
                    )
                };
                if n < 16 {
                    break;
                }
                if r.cmd == QRTR_TYPE_NEW_SERVER {
                    if r.service == 0 && r.instance == 0 {
                        break;
                    }
                    if r.service == svc {
                        ep = Ep {
                            svc,
                            node: r.node,
                            port: r.port,
                        };
                    }
                }
            }
            ep
        }

        fn send_qmi(&self, node: u32, port: u32, ctrl: u8, tid: u16, mid: u16, tlvs: &[u8]) {
            let mut buf = Vec::with_capacity(7 + tlvs.len());
            buf.push(ctrl);
            buf.extend_from_slice(&tid.to_le_bytes());
            buf.extend_from_slice(&mid.to_le_bytes());
            buf.extend_from_slice(&(tlvs.len() as u16).to_le_bytes());
            buf.extend_from_slice(tlvs);
            let dst = SockaddrQrtr {
                sq_family: AF_QIPCRTR as u16,
                sq_node: node,
                sq_port: port,
            };
            unsafe {
                libc::sendto(
                    self.fd,
                    buf.as_ptr().cast(),
                    buf.len(),
                    0,
                    (&dst as *const SockaddrQrtr).cast(),
                    mem::size_of::<SockaddrQrtr>() as libc::socklen_t,
                );
            }
        }

        fn next_tid(&mut self) -> u16 {
            let t = self.txn;
            self.txn = self.txn.wrapping_add(1).max(1);
            t
        }

        fn call(&mut self, ep: Ep, mid: u16, tlvs: &[u8], timeout_ms: i32) -> Result<Vec<u8>, String> {
            if ep.svc == 0 || ep.port == 0 {
                return Err(format!("QMI svc 0x{:x} unavailable", ep.svc));
            }
            let tid = self.next_tid();
            self.send_qmi(ep.node, ep.port, 0x00, tid, mid, tlvs);
            let mut pfd = libc::pollfd {
                fd: self.fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let mut buf = vec![0u8; 4096];
            for _ in 0..24 {
                if unsafe { libc::poll(&mut pfd, 1, timeout_ms) } <= 0 {
                    return Err(format!("QMI 0x{mid:04x} timeout"));
                }
                let mut src = SockaddrQrtr::default();
                let mut sl = mem::size_of::<SockaddrQrtr>() as libc::socklen_t;
                let n = unsafe {
                    libc::recvfrom(
                        self.fd,
                        buf.as_mut_ptr().cast(),
                        buf.len(),
                        0,
                        (&mut src as *mut SockaddrQrtr).cast(),
                        &mut sl,
                    )
                };
                if n < 7 {
                    continue;
                }
                let n = n as usize;
                let rtid = u16::from_le_bytes([buf[1], buf[2]]);
                let rmid = u16::from_le_bytes([buf[3], buf[4]]);
                if (buf[0] & 0x02) != 0 && rtid == tid && rmid == mid {
                    buf.truncate(n);
                    return Ok(buf);
                }
            }
            Err(format!("QMI 0x{mid:04x} unmatched"))
        }

        fn wait_ind(&self, mid: u16, timeout_ms: i32) -> Option<Vec<u8>> {
            let mut pfd = libc::pollfd {
                fd: self.fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let mut buf = vec![0u8; 4096];
            for _ in 0..16 {
                if unsafe { libc::poll(&mut pfd, 1, timeout_ms) } <= 0 {
                    return None;
                }
                let mut src = SockaddrQrtr::default();
                let mut sl = mem::size_of::<SockaddrQrtr>() as libc::socklen_t;
                let n = unsafe {
                    libc::recvfrom(
                        self.fd,
                        buf.as_mut_ptr().cast(),
                        buf.len(),
                        0,
                        (&mut src as *mut SockaddrQrtr).cast(),
                        &mut sl,
                    )
                };
                if n >= 7 {
                    let n = n as usize;
                    let rmid = u16::from_le_bytes([buf[3], buf[4]]);
                    if (buf[0] & 0x04) != 0 && rmid == mid {
                        buf.truncate(n);
                        return Some(buf);
                    }
                }
            }
            None
        }
    }

    impl Drop for QrtrSock {
        fn drop(&mut self) {
            unsafe {
                libc::close(self.fd);
            }
        }
    }

    fn query_ipa_epid() -> u32 {
        let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0) };
        if fd < 0 {
            return 1;
        }
        let mut ext = RmnetIoctlExt {
            extended_ioctl: RMNET_IOCTL_GET_EPID,
            data: [0u8; 64],
        };
        let mut ifr = IfreqExt {
            ifr_name: [0u8; 16],
            ifr_data: &mut ext,
        };
        let dev = b"rmnet_ipa0";
        ifr.ifr_name[..dev.len()].copy_from_slice(dev);
        let rc = unsafe { libc::ioctl(fd, RMNET_IOCTL_EXTENDED, &mut ifr) };
        unsafe { libc::close(fd) };
        if rc == 0 {
            let epid = u32::from_ne_bytes([ext.data[0], ext.data[1], ext.data[2], ext.data[3]]);
            if epid > 0 && epid < 256 {
                return epid;
            }
        }
        1
    }

    fn update_status(f: impl FnOnce(&mut ImsSmsStatus)) {
        let inbox_len = load_sms_inbox(Path::new(SMS_INBOX_PATH), MAX_INBOX_MESSAGES).len();
        let latest_otp = load_sms_inbox(Path::new(SMS_INBOX_PATH), 20)
            .into_iter()
            .find_map(|m| m.otp)
            .unwrap_or_default();
        if let Ok(mut st) = ims_status_lock().lock() {
            f(&mut st);
            st.sms_count = inbox_len;
            st.latest_otp = latest_otp;
            let snap = st.clone();
            drop(st);
            persist_ims_status(&snap);
        }
    }

    fn pdc_get_desc(cli: &mut QrtrSock, pdc: Ep, cid: &[u8]) -> Option<String> {
        let mut body = Vec::new();
        let mut val = Vec::with_capacity(5 + cid.len());
        val.extend_from_slice(&1u32.to_le_bytes()); // SW
        val.push(cid.len() as u8);
        val.extend_from_slice(cid);
        push_tlv(&mut body, 0x01, &val);
        let _ = cli.call(pdc, 0x0028, &body, 1500).ok()?;
        let ind = cli.wait_ind(0x0028, 1500)?;
        let dv = find_qmi_tlv(&ind, 0x12)?;
        let skip = if dv.len() > 1 && dv[0] as usize == dv.len() - 1 {
            1
        } else {
            0
        };
        Some(String::from_utf8_lossy(&dv[skip..]).trim().to_string())
    }

    /// If the modem booted with a non-IMS generic `"WildCard"` PDC overlay while `"WildCard_IMS"`
    /// is already present in the modem's own PDC SW config list, promote it once so IMS VoLTE &
    /// SMS-over-IP work cleanly on IMS-only carriers.
    fn maybe_promote_wildcard_ims(cli: &mut QrtrSock, pdc: Ep) {
        if pdc.svc == 0 {
            return;
        }
        let mut sel = Vec::new();
        push_tlv(&mut sel, 0x01, &1u32.to_le_bytes());
        push_tlv(&mut sel, 0x10, &0u32.to_le_bytes());
        if cli.call(pdc, 0x0022, &sel, 1500).is_err() {
            return;
        }
        let Some(ind) = cli.wait_ind(0x0022, 1500) else {
            return;
        };
        let Some(av) = find_qmi_tlv(&ind, 0x11) else {
            return;
        };
        if av.len() < 2 || 1 + (av[0] as usize) > av.len() {
            return;
        }
        let active_id = &av[1..1 + av[0] as usize];
        let active_desc = pdc_get_desc(cli, pdc, active_id).unwrap_or_default();
        if active_desc != "WildCard" {
            return;
        }
        let mut lst = Vec::new();
        push_tlv(&mut lst, 0x11, &1u32.to_le_bytes());
        if cli.call(pdc, 0x0024, &lst, 1500).is_err() {
            return;
        }
        let Some(lind) = cli.wait_ind(0x0024, 1500) else {
            return;
        };
        let Some(v) = find_qmi_tlv(&lind, 0x11) else {
            return;
        };
        if v.is_empty() {
            return;
        }
        let cnt = v[0] as usize;
        let mut off = 1usize;
        let mut target_id: Option<Vec<u8>> = None;
        for _ in 0..cnt {
            if off + 5 > v.len() {
                break;
            }
            off += 4;
            let cl = v[off] as usize;
            off += 1;
            if off + cl > v.len() {
                break;
            }
            let cid = &v[off..off + cl];
            off += cl;
            if pdc_get_desc(cli, pdc, cid).as_deref() == Some("WildCard_IMS") {
                target_id = Some(cid.to_vec());
                break;
            }
        }
        let Some(cid) = target_id else {
            return;
        };
        eprintln!("aginx-term: cellular-sms promoting PDC WildCard -> WildCard_IMS");
        let mut sreq = Vec::new();
        let mut cinfo = Vec::with_capacity(5 + cid.len());
        cinfo.extend_from_slice(&1u32.to_le_bytes());
        cinfo.push(cid.len() as u8);
        cinfo.extend_from_slice(&cid);
        push_tlv(&mut sreq, 0x01, &cinfo);
        push_tlv(&mut sreq, 0x10, &1u32.to_le_bytes());
        push_tlv(&mut sreq, 0x11, &0u32.to_le_bytes());
        if cli.call(pdc, 0x0023, &sreq, 2000).is_ok() {
            let _ = cli.wait_ind(0x0023, 3000);
            let mut areq = Vec::new();
            push_tlv(&mut areq, 0x01, &1u32.to_le_bytes());
            push_tlv(&mut areq, 0x10, &2u32.to_le_bytes());
            push_tlv(&mut areq, 0x11, &0u32.to_le_bytes());
            push_tlv(&mut areq, 0x12, &0u32.to_le_bytes());
            if cli.call(pdc, 0x0027, &areq, 2000).is_ok() {
                let _ = cli.wait_ind(0x0027, 5000);
                update_status(|s| {
                    s.note = "已激活 WildCard_IMS 配置，重启一次手机即可完全启用 4G IMS 短信".into();
                });
            }
        }
    }

    fn ensure_imss_enabled(cli: &mut QrtrSock, imss: Ep) {
        if imss.svc == 0 {
            return;
        }
        let mut b = Vec::new();
        push_tlv(&mut b, 0x01, &0u32.to_le_bytes()); // PRIMARY sub
        if cli.call(imss, 0x0098, &b, 1500).is_err() {
            return;
        }
        let need_set = match cli.call(imss, 0x0090, &[], 1500) {
            Ok(r) if parse_qmi_result(&r).is_ok() => {
                let volte = find_qmi_tlv(&r, 0x11).and_then(|v| v.first().copied()).unwrap_or(0);
                let ims = find_qmi_tlv(&r, 0x19).and_then(|v| v.first().copied()).unwrap_or(0);
                let sms = find_qmi_tlv(&r, 0x1b).and_then(|v| v.first().copied()).unwrap_or(0);
                volte == 0 || ims == 0 || sms == 0
            }
            _ => false,
        };
        if need_set {
            let mut req = Vec::new();
            push_tlv(&mut req, 0x10, &[1]); // volte_enabled
            push_tlv(&mut req, 0x12, &[1]); // mobile_data_enabled
            push_tlv(&mut req, 0x13, &5u64.to_le_bytes()); // ENABLE | VOLTE
            push_tlv(&mut req, 0x18, &[1]); // ims_service_enabled
            push_tlv(&mut req, 0x1a, &[1]); // sms_over_ip_network_indication
            let _ = cli.call(imss, 0x008f, &req, 2000);
        }
    }

    fn start_ims_wds(
        wds_cli: &mut QrtrSock,
        wds: Ep,
        epid: u32,
        ip_fam: u8,
        prof: u8,
    ) -> Result<(u32, String), String> {
        let mut bm = Vec::new();
        let mut epv = [0u8; 8];
        epv[0..4].copy_from_slice(&4u32.to_le_bytes()); // QMI_DATA_EP_TYPE_EMBEDDED = 4
        epv[4..8].copy_from_slice(&epid.to_le_bytes());
        push_tlv(&mut bm, 0x10, &epv);
        push_tlv(&mut bm, 0x11, &[2]); // mux_id = 2 (dedicated IMS channel, never collides with mux_id=1 data!)
        push_tlv(&mut bm, 0x13, &1u32.to_le_bytes());
        let r = wds_cli.call(wds, 0x00a2, &bm, 2000)?;
        parse_qmi_result(&r).map_err(|e| format!("IMS WDS_BIND_MUX err=0x{e:x}"))?;

        let mut fam = Vec::new();
        push_tlv(&mut fam, 0x01, &[ip_fam]);
        let _ = wds_cli.call(wds, 0x004d, &fam, 1500);

        let mut st = Vec::new();
        push_tlv(&mut st, 0x31, &[if prof == 0 { 2 } else { prof }]);
        push_tlv(&mut st, 0x19, &[ip_fam]);
        let rs = wds_cli.call(wds, 0x0020, &st, 4000)?;
        parse_qmi_result(&rs).map_err(|e| format!("IMS WDS_START err=0x{e:x}"))?;
        let handle = find_qmi_tlv(&rs, 0x01)
            .filter(|v| v.len() >= 4)
            .map(|v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]))
            .unwrap_or(0);

        let mut mr = Vec::new();
        push_tlv(&mut mr, 0x10, &0x0000_ffffu32.to_le_bytes());
        let rc = wds_cli.call(wds, 0x002d, &mr, 2000)?;
        parse_qmi_result(&rc).map_err(|e| format!("IMS WDS_GET_SETTINGS err=0x{e:x}"))?;

        let ip = if ip_fam == 6 {
            let v = find_qmi_tlv(&rc, 0x25)
                .filter(|b| b.len() >= 16)
                .ok_or_else(|| "IMS IPv6 地址缺失".to_string())?;
            let mut arr = [0u8; 16];
            arr.copy_from_slice(&v[..16]);
            Ipv6Addr::from(arr).to_string()
        } else {
            let v = find_qmi_tlv(&rc, 0x1e)
                .filter(|b| b.len() >= 4)
                .ok_or_else(|| "IMS IPv4 地址缺失".to_string())?;
            Ipv4Addr::new(v[3], v[2], v[1], v[0]).to_string()
        };
        Ok((handle, ip))
    }

    fn arm_wms(cli: &mut QrtrSock, wms: Ep, assembler: &mut MultipartAssembler) {
        if wms.svc == 0 {
            return;
        }
        // Prefer PS/IMS domain for SMS when registered on LTE.
        let mut dp = Vec::new();
        push_tlv(&mut dp, 0x01, &[3]); // PS_PREFERRED
        let _ = cli.call(wms, 0x0041, &dp, 1500);

        let mut ev = Vec::new();
        push_tlv(&mut ev, 0x10, &[1]); // new_mt_message
        let _ = cli.call(wms, 0x0001, &ev, 1500);

        let mut ir = Vec::new();
        push_tlv(&mut ir, 0x10, &[1]);
        push_tlv(&mut ir, 0x11, &[1]);
        let _ = cli.call(wms, 0x0047, &ir, 1500);

        // Route all P2P SMS classes to TRANSFER_AND_ACK (3) so we receive live over QMI & ACK immediately.
        let mut rt = Vec::new();
        let routes: [u8; 22] = [
            5, 0, // count = 5
            0, 0, 0xff, 3, // MT, class 0, none, TRANSFER_AND_ACK
            0, 1, 0xff, 3, // MT, class 1
            0, 2, 0x00, 1, // MT, class 2 (SIM-specific), STORE_AND_NOTIFY
            0, 3, 0xff, 3, // MT, class 3
            0, 5, 0xff, 3, // MT, class none
        ];
        push_tlv(&mut rt, 0x01, &routes);
        push_tlv(&mut rt, 0x10, &[1]);
        let _ = cli.call(wms, 0x0032, &rt, 1500);

        // Drain any SMS already sitting in NV(1) or UIM(0) storage from before boot.
        for stype in [1u8, 0u8] {
            let mut lr = Vec::new();
            push_tlv(&mut lr, 0x01, &[stype]);
            push_tlv(&mut lr, 0x11, &[1]); // GW mode
            let Ok(resp) = cli.call(wms, 0x0031, &lr, 1500) else {
                continue;
            };
            let Some(list) = find_qmi_tlv(&resp, 0x01) else {
                continue;
            };
            if list.len() < 4 {
                continue;
            }
            let cnt = u32::from_le_bytes([list[0], list[1], list[2], list[3]]) as usize;
            let mut off = 4;
            for _ in 0..cnt {
                if off + 5 > list.len() {
                    break;
                }
                let midx = u32::from_le_bytes([
                    list[off],
                    list[off + 1],
                    list[off + 2],
                    list[off + 3],
                ]);
                let tag = list[off + 4];
                off += 5;
                // Only read MT received messages (tag 0=unread, 1=read).
                if tag <= 1 {
                    read_and_delete_stored(cli, wms, stype, midx, assembler);
                }
            }
        }
    }

    fn read_and_delete_stored(
        cli: &mut QrtrSock,
        wms: Ep,
        stype: u8,
        midx: u32,
        assembler: &mut MultipartAssembler,
    ) {
        let mut rr = Vec::new();
        let mut loc = [0u8; 5];
        loc[0] = stype;
        loc[1..5].copy_from_slice(&midx.to_le_bytes());
        push_tlv(&mut rr, 0x01, &loc);
        push_tlv(&mut rr, 0x10, &[1]); // GW
        if let Ok(resp) = cli.call(wms, 0x0022, &rr, 1500) {
            if let Some(rv) = find_qmi_tlv(&resp, 0x01) {
                if rv.len() >= 4 {
                    let fmt = rv[1];
                    let dlen = u16::from_le_bytes([rv[2], rv[3]]) as usize;
                    if fmt == 6 && 4 + dlen <= rv.len() {
                        if let Ok(dec) = decode_3gpp_deliver_pdu(&rv[4..4 + dlen]) {
                            if let Some(msg) = assembler.push(dec, false) {
                                if append_sms_inbox(Path::new(SMS_INBOX_PATH), &msg).unwrap_or(false)
                                {
                                    spawn_sms_forward_check(msg);
                                }
                                update_status(|_| {});
                            }
                        }
                    }
                }
            }
        }
        // Delete processed message slot so SIM/NV never fills up.
        let mut dr = Vec::new();
        push_tlv(&mut dr, 0x01, &[stype]);
        push_tlv(&mut dr, 0x10, &midx.to_le_bytes());
        let _ = cli.call(wms, 0x0024, &dr, 1500);
    }

    pub fn run_forever() {
        // When mobile data auto-connect is enabled, wait briefly for IPA/DPM/WDA + LTE attach
        // (`/tmp/baize-ipa-init` + `connected=true`) to settle first so the modem's first
        // `PDP_ACTIVATE_REQ("ims")` lands on an already-attached LTE modem.
        let cell_enabled = crate::settings_cellular::load_cellular_config(Path::new(
            crate::settings_cellular::CELLULAR_CONF_PATH,
        ))
        .enabled;
        if cell_enabled {
            for _ in 0..25 {
                let ipa_ok = Path::new("/tmp/baize-ipa-init").exists();
                let conn_ok = fs::read_to_string(crate::settings_cellular::CELLULAR_STATE_PATH)
                    .map(|s| s.contains("\"connected\":true"))
                    .unwrap_or(false);
                if ipa_ok && conn_ok {
                    break;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
            std::thread::sleep(Duration::from_secs(2));
        } else {
            std::thread::sleep(Duration::from_secs(6));
        }
        loop {
            if let Err(e) = run_session() {
                eprintln!("aginx-term: cellular-sms session exited: {e}; retrying in 5s");
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    }

    fn run_session() -> Result<(), String> {
        let mut dcm = QrtrSock::open()?;
        dcm.register_server(SVC_IMS_DCM, 1)?;

        let mut cli = QrtrSock::open()?;
        let mut wds_cli: Option<QrtrSock> = None;

        // Wait until WMS & WDS are discoverable on QRTR.
        let mut wms = cli.lookup(SVC_WMS);
        let mut wds = cli.lookup(SVC_WDS);
        for _ in 0..15 {
            if wms.svc != 0 && wds.svc != 0 {
                break;
            }
            std::thread::sleep(Duration::from_secs(2));
            wms = cli.lookup(SVC_WMS);
            wds = cli.lookup(SVC_WDS);
        }
        if wms.svc == 0 {
            return Err("QMI WMS 尚未就绪".into());
        }

        let pdc = cli.lookup(SVC_PDC);
        maybe_promote_wildcard_ims(&mut cli, pdc);

        let imss = cli.lookup(SVC_IMSS);
        ensure_imss_enabled(&mut cli, imss);

        let imsa = cli.lookup(SVC_IMSA);
        if imsa.svc != 0 {
            let mut b = Vec::new();
            push_tlv(&mut b, 0x10, &0u32.to_le_bytes());
            let _ = cli.call(imsa, 0x0033, &b, 1500);
            let mut ir = Vec::new();
            for tag in [0x10u8, 0x11, 0x12, 0x13, 0x14] {
                push_tlv(&mut ir, tag, &[1]);
            }
            let _ = cli.call(imsa, 0x0022, &ir, 1500);
            if let Ok(r) = cli.call(imsa, 0x0020, &[], 1500) {
                let reg = parse_imsa_reg_status(&r).unwrap_or(0) == 2;
                let (sms_s, voip_s) = cli
                    .call(imsa, 0x0021, &[], 1500)
                    .ok()
                    .map(|s| parse_imsa_service_status(&s))
                    .unwrap_or((0, 0));
                update_status(|st| {
                    st.ims_registered = reg;
                    st.ims_sms = sms_s == 2;
                    st.ims_volte = voip_s == 2;
                });
            }
        }

        let mut assembler = MultipartAssembler::default();
        arm_wms(&mut cli, wms, &mut assembler);

        let epid = query_ipa_epid();
        let mut ims_wds_handle: u32 = 0;
        let mut ims_ip = String::new();
        let mut ims_fam_dcm: u32 = 1;
        let mut buf = vec![0u8; 4096];

        eprintln!(
            "aginx-term: cellular-sms ready (DCM=0x0302 WMS={} IMSA={} IMSS={} epid={})",
            wms.port, imsa.port, imss.port, epid
        );

        loop {
            let mut pfds = [
                libc::pollfd {
                    fd: dcm.fd,
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: cli.fd,
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            let rc = unsafe { libc::poll(pfds.as_mut_ptr(), 2, 5000) };
            if rc < 0 {
                let err = std::io::Error::last_os_error();
                if err.raw_os_error() == Some(libc::EINTR) {
                    continue;
                }
                return Err(format!("poll: {err}"));
            }
            if rc == 0 {
                continue;
            }

            // 1. Handle QMI_IMS_DCM (0x0302) requests from modem DSP.
            if (pfds[0].revents & libc::POLLIN) != 0 {
                let mut src = SockaddrQrtr::default();
                let mut sl = mem::size_of::<SockaddrQrtr>() as libc::socklen_t;
                let n = unsafe {
                    libc::recvfrom(
                        dcm.fd,
                        buf.as_mut_ptr().cast(),
                        buf.len(),
                        0,
                        (&mut src as *mut SockaddrQrtr).cast(),
                        &mut sl,
                    )
                };
                if n >= 7 && src.sq_port != QRTR_PORT_CTRL {
                    let pkt = &buf[..n as usize];
                    let tid = u16::from_le_bytes([pkt[1], pkt[2]]);
                    let mid = u16::from_le_bytes([pkt[3], pkt[4]]);
                    match mid {
                        0x002e => {
                            // QMI_IMS_DCM_REGISTER_APP_STATE_REQ
                            let mut rsp = Vec::new();
                            push_tlv(&mut rsp, 0x02, &[0, 0, 0, 0]);
                            push_tlv(&mut rsp, 0x10, &0u32.to_le_bytes());
                            dcm.send_qmi(src.sq_node, src.sq_port, 0x02, tid, mid, &rsp);
                            let mut ind = Vec::new();
                            push_tlv(&mut ind, 0x10, &1u32.to_le_bytes());
                            push_tlv(&mut ind, 0x11, &0u32.to_le_bytes());
                            let itid = dcm.next_tid();
                            dcm.send_qmi(src.sq_node, src.sq_port, 0x04, itid, 0x002f, &ind);
                        }
                        0x0020 => {
                            // QMI_IMS_DCM_PDP_ACTIVATE_REQ
                            if let Some(req) = parse_dcm_pdp_activate_req(pkt) {
                                let rsp = build_dcm_pdp_activate_resp(1, req.inst_id, req.seq_no);
                                dcm.send_qmi(src.sq_node, src.sq_port, 0x02, tid, 0x0020, &rsp);

                                let wds_fam = if (req.ip_family_raw & 0xffff) == 0 { 4 } else { 6 };
                                ims_fam_dcm = if wds_fam == 4 { 0 } else { 1 };
                                // Reopen a fresh dedicated WDS socket per IMS PDN activation so
                                // modem WDS client state is always clean across deact/react cycles.
                                wds_cli = None;
                                let res = QrtrSock::open().and_then(|mut sock| {
                                    let out = start_ims_wds(
                                        &mut sock,
                                        wds,
                                        epid,
                                        wds_fam,
                                        req.profile_num as u8,
                                    )?;
                                    wds_cli = Some(sock);
                                    Ok(out)
                                });
                                match res {
                                    Ok((h, ip)) => {
                                        ims_wds_handle = h;
                                        ims_ip = ip.clone();
                                        eprintln!(
                                            "aginx-term: cellular-sms IMS PDN up (apn='{}' prof={} ip={})",
                                            req.apn, req.profile_num, ip
                                        );
                                        update_status(|s| {
                                            s.ims_ip = ip.clone();
                                            s.note.clear();
                                        });
                                        let ind = build_dcm_pdp_activate_ind(
                                            true,
                                            1,
                                            req.inst_id,
                                            ims_fam_dcm,
                                            &ip,
                                            req.seq_no,
                                        );
                                        let itid = dcm.next_tid();
                                        dcm.send_qmi(
                                            src.sq_node,
                                            src.sq_port,
                                            0x04,
                                            itid,
                                            0x0020,
                                            &ind,
                                        );
                                    }
                                    Err(e) => {
                                        eprintln!("aginx-term: cellular-sms IMS PDN failed: {e}");
                                        let ind = build_dcm_pdp_activate_ind(
                                            false,
                                            1,
                                            req.inst_id,
                                            ims_fam_dcm,
                                            "",
                                            req.seq_no,
                                        );
                                        let itid = dcm.next_tid();
                                        dcm.send_qmi(
                                            src.sq_node,
                                            src.sq_port,
                                            0x04,
                                            itid,
                                            0x0020,
                                            &ind,
                                        );
                                    }
                                }
                            } else {
                                let mut rsp = Vec::new();
                                push_tlv(&mut rsp, 0x02, &[1, 0, 0x30, 0]);
                                dcm.send_qmi(src.sq_node, src.sq_port, 0x02, tid, mid, &rsp);
                            }
                        }
                        0x0021 => {
                            // QMI_IMS_DCM_PDP_DEACTIVATE_REQ
                            if ims_wds_handle != 0 {
                                if let Some(sock) = wds_cli.as_mut() {
                                    let mut stop = Vec::new();
                                    push_tlv(&mut stop, 0x01, &ims_wds_handle.to_le_bytes());
                                    let _ = sock.call(wds, 0x0021, &stop, 2000);
                                }
                                ims_wds_handle = 0;
                            }
                            wds_cli = None;
                            ims_ip.clear();
                            update_status(|s| {
                                s.ims_ip.clear();
                                s.ims_registered = false;
                                s.ims_sms = false;
                                s.ims_volte = false;
                            });
                            let mut rsp = Vec::new();
                            push_tlv(&mut rsp, 0x02, &[0, 0, 0, 0]);
                            push_tlv(&mut rsp, 0x10, &[1]);
                            dcm.send_qmi(src.sq_node, src.sq_port, 0x02, tid, mid, &rsp);
                        }
                        0x0022 => {
                            // QMI_IMS_DCM_GET_IP_ADDRESS_REQ
                            let mut rsp = Vec::new();
                            push_tlv(&mut rsp, 0x02, &[0, 0, 0, 0]);
                            push_tlv(&mut rsp, 0x10, &[1]);
                            dcm.send_qmi(src.sq_node, src.sq_port, 0x02, tid, mid, &rsp);
                            if !ims_ip.is_empty() && ims_ip.len() <= 40 {
                                let mut ind = Vec::new();
                                push_tlv(&mut ind, 0x01, &[1]);
                                let mut addr = Vec::with_capacity(5 + ims_ip.len());
                                addr.extend_from_slice(&ims_fam_dcm.to_le_bytes());
                                addr.push(ims_ip.len() as u8);
                                addr.extend_from_slice(ims_ip.as_bytes());
                                push_tlv(&mut ind, 0x10, &addr);
                                let itid = dcm.next_tid();
                                dcm.send_qmi(src.sq_node, src.sq_port, 0x04, itid, 0x0022, &ind);
                            }
                        }
                        _ => {
                            let mut rsp = Vec::new();
                            push_tlv(&mut rsp, 0x02, &[0, 0, 0, 0]);
                            dcm.send_qmi(src.sq_node, src.sq_port, 0x02, tid, mid, &rsp);
                        }
                    }
                }
            }

            // 2. Handle IMSA & WMS indications from modem DSP.
            if (pfds[1].revents & libc::POLLIN) != 0 {
                let mut src = SockaddrQrtr::default();
                let mut sl = mem::size_of::<SockaddrQrtr>() as libc::socklen_t;
                let n = unsafe {
                    libc::recvfrom(
                        cli.fd,
                        buf.as_mut_ptr().cast(),
                        buf.len(),
                        0,
                        (&mut src as *mut SockaddrQrtr).cast(),
                        &mut sl,
                    )
                };
                if n >= 7 && src.sq_port != QRTR_PORT_CTRL {
                    let pkt = buf[..n as usize].to_vec();
                    let mid = u16::from_le_bytes([pkt[3], pkt[4]]);
                    if imsa.svc != 0 && src.sq_port == imsa.port {
                        match mid {
                            0x0023 => {
                                let reg = parse_imsa_reg_status(&pkt).unwrap_or(0) == 2;
                                eprintln!("aginx-term: cellular-sms IMSA reg={reg}");
                                update_status(|s| {
                                    s.ims_registered = reg;
                                    if !reg {
                                        s.ims_sms = false;
                                        s.ims_volte = false;
                                    }
                                });
                            }
                            0x0024 => {
                                let (sms_s, voip_s) = parse_imsa_service_status(&pkt);
                                eprintln!(
                                    "aginx-term: cellular-sms IMSA svc sms={sms_s} voip={voip_s}"
                                );
                                update_status(|s| {
                                    s.ims_sms = sms_s == 2;
                                    s.ims_volte = voip_s == 2;
                                    if s.ims_sms || s.ims_volte {
                                        s.ims_registered = true;
                                    }
                                });
                            }
                            _ => {}
                        }
                    } else if src.sq_port == wms.port && mid == 0x0001 {
                        if let Some(mt) = parse_wms_transfer_route_ind(&pkt) {
                            let is_gw = mt.format == 6;
                            if is_gw {
                                match decode_3gpp_deliver_pdu(&mt.pdu) {
                                    Ok(dec) => {
                                        if let Some(msg) = assembler.push(dec, mt.on_ims) {
                                            eprintln!(
                                                "aginx-term: cellular-sms received (ims={} otp={} len={})",
                                                msg.via_ims,
                                                msg.otp.is_some(),
                                                msg.text.chars().count()
                                            );
                                            if append_sms_inbox(Path::new(SMS_INBOX_PATH), &msg)
                                                .unwrap_or(false)
                                            {
                                                spawn_sms_forward_check(msg);
                                            }
                                            update_status(|_| {});
                                        }
                                    }
                                    Err(e) => {
                                        eprintln!("aginx-term: cellular-sms PDU decode err: {e}");
                                    }
                                }
                            }
                            if mt.ack_ind == 0 {
                                let ack = build_wms_send_ack_req(mt.txn_id, is_gw, true, mt.on_ims);
                                match cli.call(wms, 0x005a, &ack, 2000) {
                                    Ok(r) => {
                                        if let Err(e) = parse_qmi_result(&r) {
                                            eprintln!("aginx-term: WMS_SEND_ACK(0x005a) err=0x{e:x}");
                                        }
                                    }
                                    Err(e) => {
                                        eprintln!("aginx-term: WMS_SEND_ACK(0x005a) tx failed: {e}");
                                    }
                                }
                            }
                        } else if let Some(sv) = find_qmi_tlv(&pkt, 0x10) {
                            if sv.len() >= 5 {
                                let stype = sv[0];
                                let midx = u32::from_le_bytes([sv[1], sv[2], sv[3], sv[4]]);
                                read_and_delete_stored(&mut cli, wms, stype, midx, &mut assembler);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_qmi_pkt(ctrl: u8, mid: u16, tlvs: &[(u8, &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for &(t, v) in tlvs {
            push_tlv(&mut body, t, v);
        }
        let mut out = vec![ctrl, 0x01, 0x00];
        out.extend_from_slice(&mid.to_le_bytes());
        out.extend_from_slice(&(body.len() as u16).to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    #[test]
    fn decode_raw_ims_ucs2_chinese_otp_pdu() {
        // Synthetic raw 3GPP SMS-DELIVER TPDU (no SMSC prefix, TP-FO=0x24, UCS-2 Chinese OTP)
        // Sender: 10690001 (8 digits, TOA=0xa1 -> 01 96 00 10)
        // Text: "验证码：482910" in UTF-16BE
        let text_u16: Vec<u8> = "验证码：482910"
            .encode_utf16()
            .flat_map(|u| u.to_be_bytes())
            .collect();
        let mut pdu = vec![
            0x24, // TP-FO (SMS-DELIVER, raw IMS TPDU)
            0x08, 0xa1, 0x01, 0x96, 0x00, 0x10, // TP-OA = 10690001
            0x00, // TP-PID
            0x08, // TP-DCS = UCS-2
            0x62, 0x21, 0x03, 0x02, 0x85, 0x50, 0x23, // TP-SCTS = 2026-12-30 20:58:05
            text_u16.len() as u8,
        ];
        pdu.extend_from_slice(&text_u16);

        let dec = decode_3gpp_deliver_pdu(&pdu).expect("must decode raw IMS UCS-2 PDU");
        assert_eq!(dec.from, "10690001");
        assert_eq!(dec.timestamp, "2026-12-30 20:58:05");
        assert_eq!(dec.text, "验证码：482910");
        assert_eq!(extract_otp_code(&dec.text).as_deref(), Some("482910"));
    }

    #[test]
    fn decode_smsc_prefixed_gsm7_pdu() {
        // SMSC = 0x00 (empty prefix), FO = 0x04, OA = +8613800138000 (13 digits, TOA=0x91)
        // "Hello" in GSM-7 = C8 32 9B FD 06 (5 septets)
        let pdu: Vec<u8> = vec![
            0x00, // empty SMSC prefix
            0x04, // TP-FO
            0x0d, 0x91, 0x68, 0x31, 0x08, 0x10, 0x83, 0x00, 0xf0, // +8613800138000
            0x00, 0x00, // PID=0, DCS=0 (GSM-7)
            0x62, 0x21, 0x03, 0x11, 0x22, 0x33, 0x23, // 2026-12-30 11:22:33
            0x05, // UDL = 5 septets
            0xc8, 0x32, 0x9b, 0xfd, 0x06,
        ];
        let dec = decode_3gpp_deliver_pdu(&pdu).expect("must decode GSM-7 PDU");
        assert_eq!(dec.from, "+8613800138000");
        assert_eq!(dec.text, "Hello");
        assert_eq!(extract_otp_code(&dec.text), None);
    }

    #[test]
    fn decode_rejects_truncated_pdu() {
        assert!(decode_3gpp_deliver_pdu(&[0x24, 0x04, 0x91]).is_err());
    }

    #[test]
    fn multipart_udh_ucs2_reassembly() {
        let mut asm = MultipartAssembler::default();
        let make_part = |seq: u8, s: &str| {
            let mut ud = vec![0x05, 0x00, 0x03, 0x42, 0x02, seq]; // UDH 8-bit concat ref=0x42 total=2
            ud.extend(s.encode_utf16().flat_map(|u| u.to_be_bytes()));
            let mut pdu = vec![
                0x64, // TP-FO with UDHI=1
                0x04, 0xa1, 0x01, 0x80, // 1008
                0x00, 0x08, // UCS-2
                0x62, 0x21, 0x03, 0x01, 0x00, 0x00, 0x23,
                ud.len() as u8,
            ];
            pdu.extend_from_slice(&ud);
            decode_3gpp_deliver_pdu(&pdu).unwrap()
        };
        // Deliver out-of-order (part 2 then part 1)
        assert!(asm.push(make_part(2, "937415，5分钟内有效。"), true).is_none());
        let merged = asm
            .push(make_part(1, "【白泽测试】您的登录验证码："), true)
            .expect("second part completes reassembly");
        assert_eq!(merged.text, "【白泽测试】您的登录验证码：937415，5分钟内有效。");
        assert_eq!(merged.otp.as_deref(), Some("937415"));
        assert!(merged.via_ims);
    }

    #[test]
    fn otp_extractor_positive_and_negative() {
        assert_eq!(
            extract_otp_code("【某云】验证码：314159，验证码5分钟内有效").as_deref(),
            Some("314159")
        );
        assert_eq!(
            extract_otp_code("Your verification code is 849201. Do not share.").as_deref(),
            Some("849201")
        );
        // Plain message without OTP keyword must NOT match numbers
        assert_eq!(extract_otp_code("明天2026年12月30日下午去取快递123456"), None);
        // Year next to keyword must not be misread as OTP
        assert_eq!(
            extract_otp_code("2026年安全校验码为 5091，请勿泄露").as_deref(),
            Some("5091")
        );
    }

    #[test]
    fn dcm_and_wms_codecs_roundtrip() {
        // PDP_ACTIVATE_REQ with APN="ims", prof=2, inst=101, seq=1
        let mut t1 = vec![3, b'i', b'm', b's'];
        t1.extend_from_slice(&0u32.to_le_bytes()); // type
        t1.extend_from_slice(&2u32.to_le_bytes()); // prof
        t1.extend_from_slice(&1u32.to_le_bytes()); // rat
        t1.extend_from_slice(&0xffff_0002u32.to_le_bytes()); // fam
        let req_pkt = mk_qmi_pkt(
            0x00,
            0x0020,
            &[
                (0x01, &t1),
                (0x10, &101u32.to_le_bytes()),
                (0x12, &1u32.to_le_bytes()),
            ],
        );
        let parsed = parse_dcm_pdp_activate_req(&req_pkt).expect("parse DCM req");
        assert_eq!(parsed.apn, "ims");
        assert_eq!(parsed.profile_num, 2);
        assert_eq!(parsed.inst_id, Some(101));
        assert_eq!(parsed.seq_no, Some(1));

        let resp_tlvs = build_dcm_pdp_activate_resp(1, parsed.inst_id, parsed.seq_no);
        let mut resp_frame = vec![0x02, 1, 0, 0x20, 0, (resp_tlvs.len() as u16) as u8, 0];
        resp_frame.extend_from_slice(&resp_tlvs);
        assert_eq!(find_qmi_tlv(&resp_frame, 0x10), Some(&[1u8][..]));
        assert_eq!(find_qmi_tlv(&resp_frame, 0x11), Some(&101u32.to_le_bytes()[..]));
        assert_eq!(find_qmi_tlv(&resp_frame, 0x12), Some(&1u32.to_le_bytes()[..]));

        let ind_tlvs = build_dcm_pdp_activate_ind(
            true,
            1,
            parsed.inst_id,
            1,
            "2001:db8::1",
            parsed.seq_no,
        );
        let mut ind_frame = vec![0x04, 2, 0, 0x20, 0, (ind_tlvs.len() as u16) as u8, 0];
        ind_frame.extend_from_slice(&ind_tlvs);
        assert_eq!(find_qmi_tlv(&ind_frame, 0x01), Some(&[1u8][..]));
        assert_eq!(find_qmi_tlv(&ind_frame, 0x10), Some(&101u32.to_le_bytes()[..]));
        assert_eq!(find_qmi_tlv(&ind_frame, 0x12), Some(&1u32.to_le_bytes()[..]));

        let ack = build_wms_send_ack_req(0x0000_0002, true, true, true);
        let mut ack_frame = vec![0x00, 3, 0, 0x5a, 0, (ack.len() as u16) as u8, 0];
        ack_frame.extend_from_slice(&ack);
        assert_eq!(
            find_qmi_tlv(&ack_frame, 0x01),
            Some(&[2, 0, 0, 0, 1, 1][..])
        );
        assert_eq!(find_qmi_tlv(&ack_frame, 0x12), Some(&[1u8][..]));

        // WMS_EVENT_REPORT_IND (0x0001) with TRANSFER_ROUTE_MT (TLV 0x11) + on_ims (TLV 0x16)
        let mut mt_val = vec![0, 0x02, 0x00, 0x00, 0x00, 0x06, 0x03, 0x00, 0x24, 0xaa, 0xbb];
        let wms_ind = mk_qmi_pkt(0x04, 0x0001, &[(0x11, &mt_val), (0x16, &[1])]);
        let mt = parse_wms_transfer_route_ind(&wms_ind).expect("parse WMS transfer route");
        assert_eq!(mt.ack_ind, 0);
        assert_eq!(mt.txn_id, 2);
        assert_eq!(mt.format, 6);
        assert!(mt.on_ims);
        assert_eq!(mt.pdu, vec![0x24, 0xaa, 0xbb]);
        // Negative: truncated TLV 0x11 must return None
        mt_val.truncate(6);
        assert!(parse_wms_transfer_route_ind(&mk_qmi_pkt(0x04, 0x0001, &[(0x11, &mt_val)])).is_none());

        // IMSA reg & service status parsers
        let imsa_reg = mk_qmi_pkt(0x04, 0x0023, &[(0x11, &2u32.to_le_bytes())]);
        assert_eq!(parse_imsa_reg_status(&imsa_reg), Some(2));
        let imsa_svc = mk_qmi_pkt(
            0x04,
            0x0024,
            &[(0x10, &2u32.to_le_bytes()), (0x11, &2u32.to_le_bytes())],
        );
        assert_eq!(parse_imsa_service_status(&imsa_svc), (2, 2));

        // ModemManager mmcli SMS parser (positive + multiline + GLib octal UTF-8 + negative)
        let mm_raw = "sms.content.number : 10690001\nsms.content.text : 第一行\n                   您的验证码：619204\nsms.properties.timestamp : 2026-12-30T21:00:00+08:00\nsms.properties.state : received\n";
        let mm_msg = parse_mmcli_sms_kv(mm_raw, "7").expect("parse mmcli received sms");
        assert_eq!(mm_msg.from, "10690001");
        assert_eq!(mm_msg.text, "第一行\n您的验证码：619204");
        assert_eq!(mm_msg.otp.as_deref(), Some("619204"));
        assert!(parse_mmcli_sms_kv("sms.content.text : draft\nsms.properties.state : sent\n", "8").is_none());

        // GLib g_strescape octal-escaped Chinese UTF-8 + \r\n (real mmcli -K output on Nura)
        let oct_raw = "sms.content.number : 10001\nsms.content.text : \\343\\200\\220\\344\\270\\255\\345\\233\\275\\347\\224\\265\\344\\277\\241\\343\\200\\221\\351\\252\\214\\350\\257\\201\\347\\240\\201\\357\\274\\232738291\\r\\n\\345\\256\\214\\346\\210\\220\nsms.properties.state : received\n";
        let oct_msg = parse_mmcli_sms_kv(oct_raw, "9").expect("must decode octal UTF-8 Chinese");
        assert_eq!(oct_msg.text, "【中国电信】验证码：738291\n完成");
        assert_eq!(oct_msg.otp.as_deref(), Some("738291"));

        // Outgoing SMS arg sanitization (positive + negative)
        let (n, t) = sanitize_sms_send_args(" +86 10001 ", "108\n查询").unwrap();
        assert_eq!(n, "+8610001");
        assert_eq!(t, "108 查询");
        assert!(sanitize_sms_send_args("", "hi").is_err());
        assert!(sanitize_sms_send_args("10001", "   ").is_err());
        assert!(sanitize_sms_send_args("100+01", "hi").is_err());
    }

    #[test]
    fn inbox_persistence_dedup_and_clear() {
        let dir = std::env::temp_dir().join(format!("baize-sms-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("inbox.jsonl");
        let m1 = SmsMessage {
            id: "1".into(),
            from: "10001".into(),
            timestamp: "2026-12-30 21:00:00".into(),
            received_at: 1_700_000_000,
            text: "您的验证码：123456".into(),
            otp: Some("123456".into()),
            via_ims: true,
        };
        assert_eq!(append_sms_inbox(&path, &m1).unwrap(), true);
        // Immediate carrier retry within 90s must dedup
        let mut retry = m1.clone();
        retry.received_at += 10;
        assert_eq!(append_sms_inbox(&path, &retry).unwrap(), false);
        assert_eq!(load_sms_inbox(&path, 10).len(), 1);
        clear_sms_inbox(&path).unwrap();
        assert_eq!(load_sms_inbox(&path, 10).len(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sms_unread_mark_read_and_delete() {
        let dir = std::env::temp_dir().join(format!("baize-sms-ops-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("inbox.jsonl");
        let now = now_epoch_secs().max(1_700_000_000);
        let m1 = SmsMessage {
            id: "m1".into(),
            from: "10001".into(),
            timestamp: "2026-12-30 21:00:00".into(),
            received_at: now - 120,
            text: "欢迎使用移动网络".into(),
            otp: None,
            via_ims: true,
        };
        let m2 = SmsMessage {
            id: "m2".into(),
            from: "10690001".into(),
            timestamp: "2026-12-30 21:01:00".into(),
            received_at: now - 60,
            text: "验证码：246810，5分钟内有效".into(),
            otp: Some("246810".into()),
            via_ims: true,
        };
        append_sms_inbox(&path, &m1).unwrap();
        append_sms_inbox(&path, &m2).unwrap();
        assert_eq!(sms_unread_count(&path), 2);
        let listed = sms_list_json(&path, 10);
        assert_eq!(listed["sms_count"], 2);
        assert_eq!(listed["unread_count"], 2);
        assert_eq!(listed["latest_otp"], "246810");

        // Marking read clears unread badge
        let stamp = mark_sms_read(&path).unwrap();
        assert!(stamp >= now - 60);
        assert_eq!(sms_unread_count(&path), 0);

        // New incoming SMS arriving after read_at bumps unread back to 1
        let m3 = SmsMessage {
            id: "m3".into(),
            from: "10001".into(),
            timestamp: "2026-12-30 21:05:00".into(),
            received_at: stamp + 5,
            text: "流量提醒".into(),
            otp: None,
            via_ims: true,
        };
        append_sms_inbox(&path, &m3).unwrap();
        assert_eq!(sms_unread_count(&path), 1);

        // Delete single message (positive + negative)
        assert!(delete_sms_message(&path, "").is_err());
        assert_eq!(delete_sms_message(&path, "nonexistent").unwrap(), false);
        assert_eq!(delete_sms_message(&path, "m2").unwrap(), true);
        assert_eq!(load_sms_inbox(&path, 10).len(), 2);

        // Delete entire sender thread (positive + negative)
        assert!(delete_sms_thread(&path, "   ").is_err());
        assert_eq!(delete_sms_thread(&path, "10001").unwrap(), 2);
        assert_eq!(load_sms_inbox(&path, 10).len(), 0);
        assert_eq!(sms_unread_count(&path), 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sms_forward_rules_match_dedup_and_reject_negatives() {
        let dir = std::env::temp_dir().join(format!("baize-sms-fwd-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sms")).unwrap();

        let rules_json = r#"{
          "rules": [
            {
              "id": "tax-otp",
              "enabled": true,
              "keywords": ["示例税务", "示例电子税务局"],
              "require_otp": true,
              "target_thread": "weixin:peer_demo",
              "target_name": "测试联系人",
              "include_body": true
            },
            {
              "id": "disabled-rule",
              "enabled": false,
              "keywords": ["示例税务"],
              "require_otp": true,
              "target_thread": "weixin:peer_disabled",
              "include_body": true
            },
            {
              "id": "empty-matcher",
              "enabled": true,
              "keywords": [],
              "sender_contains": [],
              "require_otp": false,
              "target_thread": "weixin:peer_empty",
              "include_body": true
            },
            {
              "id": "code-only",
              "enabled": true,
              "keywords": ["仅验证码"],
              "require_otp": true,
              "target_thread": "weixin:peer_short",
              "include_body": false
            }
          ]
        }"#;
        fs::write(sms_rules_path(&dir), rules_json).unwrap();

        let now = now_epoch_secs().max(1_700_000_000);
        let tax_otp = SmsMessage {
            id: "sms-tax-1".into(),
            from: "10690001".into(),
            timestamp: "2026-12-30 22:40:00".into(),
            received_at: now,
            text: "【示例税务】您的验证码为839201，5分钟内有效。".into(),
            otp: Some("839201".into()),
            via_ims: true,
        };
        let tax_notice_no_otp = SmsMessage {
            id: "sms-tax-2".into(),
            from: "10690001".into(),
            timestamp: "2026-12-30 22:41:00".into(),
            received_at: now + 10,
            text: "【示例税务】温馨提示：请按期办理申报。".into(),
            otp: None,
            via_ims: true,
        };
        let other_otp = SmsMessage {
            id: "sms-other-3".into(),
            from: "10690002".into(),
            timestamp: "2026-12-30 22:42:00".into(),
            received_at: now + 20,
            text: "【其他服务】您的登录验证码为112233。".into(),
            otp: Some("112233".into()),
            via_ims: true,
        };
        let short_otp = SmsMessage {
            id: "sms-short-4".into(),
            from: "10690003".into(),
            timestamp: "2026-12-30 22:43:00".into(),
            received_at: now + 30,
            text: "【仅验证码】动态码445566".into(),
            otp: None, // verify fallback OTP extraction works too
            via_ims: true,
        };

        // Negative cases: non-OTP notice and unrelated OTP must NOT forward
        let mut sent: Vec<(String, String)> = Vec::new();
        assert_eq!(
            dispatch_sms_forward_rules_with(&dir, &tax_notice_no_otp, |t, m| {
                sent.push((t.to_string(), m.to_string()));
                Ok(())
            }),
            0
        );
        assert_eq!(
            dispatch_sms_forward_rules_with(&dir, &other_otp, |t, m| {
                sent.push((t.to_string(), m.to_string()));
                Ok(())
            }),
            0
        );
        assert!(sent.is_empty());

        // Transient failure must NOT mark message as forwarded (allows retry)
        assert_eq!(
            dispatch_sms_forward_rules_with(&dir, &tax_otp, |_, _| Err("net err".into())),
            0
        );

        // Positive match forwards once with code + original body
        assert_eq!(
            dispatch_sms_forward_rules_with(&dir, &tax_otp, |t, m| {
                sent.push((t.to_string(), m.to_string()));
                Ok(())
            }),
            1
        );
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0, "weixin:peer_demo");
        assert!(sent[0].1.starts_with("验证码：839201\n"));
        assert!(sent[0].1.contains("【示例税务】"));

        // Re-dispatching same message is deduplicated (0 sends)
        assert_eq!(
            dispatch_sms_forward_rules_with(&dir, &tax_otp, |t, m| {
                sent.push((t.to_string(), m.to_string()));
                Ok(())
            }),
            0
        );
        assert_eq!(sent.len(), 1);

        // include_body=false + fallback extract_otp_code
        assert_eq!(
            dispatch_sms_forward_rules_with(&dir, &short_otp, |t, m| {
                sent.push((t.to_string(), m.to_string()));
                Ok(())
            }),
            1
        );
        assert_eq!(sent[1], ("weixin:peer_short".into(), "验证码：445566".into()));

        let _ = fs::remove_dir_all(&dir);
    }
}
