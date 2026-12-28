//! Proactive Chief-of-Staff Brain (`aginx-agent pulse`) for baize.
//!
//! Unifies cross-limb awareness across Mail (`aginx-mail`), Douyin (`aginx-dy`),
//! WeChat Official Accounts (`aginx-gzh`), and owner memory (`/home/knowledge/`),
//! deciding WHEN and WHAT to nudge the owner about over official WeChat iLink
//! (`aginx-channels send weixin`) — and persisting the numbered action card to
//! `/home/pulse/latest.json` so a simple WeChat reply like `"1"` or `"2忽略"`
//! triggers immediate execution by `aginx-agent` (`system`).
//!
//! Three-tier attention discipline:
//! - 🔴 Urgent (`urgent` mode, every 30 min daytime): 0 LLM tokens when quiet; fires
//!   immediately ONLY on genuine urgent mail (complaints/risk/deadlines) or Douyin
//!   offline/rate-limit circuit breaker.
//! - 🟡 Scheduled digest (`morning` 08:15 CST / `evening` 20:15 CST): synthesizes ONE
//!   30-second numbered action card (cross-pollinating Douyin fan pain points → GZH
//!   drafts / new video ideas + mail follow-ups). Stays silent in evening if nothing
//!   genuinely actionable exists.
//! - 🟢 Silent autonomy: routine Douyin replies, spam ignores, normal emails never disturb.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::brain::BrainClient;

const CHANNELS_STATUS_PATH: &str = "/run/aginx-channels/status.json";
const ACTIVE_CARD_TTL_SECS: u64 = 36 * 3600;
const MAX_SEEN_MAIL_KEYS: usize = 200;
const MAX_HISTORY_LINES: usize = 100;

/// Deterministic urgent-mail trigger keywords (business risk, complaints, account/payment deadlines).
const URGENT_MAIL_KEYWORDS: &[&str] = &[
    "投诉", "黑猫", "绿通", "合利宝", "风险交易", "风险通知", "风控", "限时",
    "48小时", "24小时", "冻结", "停用", "封禁", "违约", "退款", "仲裁", "催缴",
    "账单逾期", "安全告警", "异常登录", "侵权", "律师函", "suspended", "chargeback",
    "dispute", "urgent action", "account locked",
];

/// Senders/subjects that are automated CI/marketing noise and should NEVER trigger 🔴 urgent alerts.
const NON_URGENT_NOISE_PATTERNS: &[&str] = &[
    "notifications@github.com",
    "noreply@github.com",
    "newsletter",
    "unsubscribe",
    "广告",
    "促销",
];

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Convert Unix epoch seconds to `(YYYY-MM-DD, hour 0..23)` in Asia/Shanghai (UTC+8).
pub fn cst_date_and_hour(epoch_secs: u64) -> (String, u8) {
    let cst = epoch_secs.saturating_add(8 * 3600);
    let hour = ((cst / 3600) % 24) as u8;
    let days = (cst / 86_400) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (format!("{year:04}-{m:02}-{d:02}"), hour)
}

pub fn pulse_dir(home: &Path) -> PathBuf {
    home.join("pulse")
}

fn write_json_0600<T: Serialize>(path: &Path, val: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(val)?)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/* ========================== CONFIG & STATE ========================== */

fn default_true() -> bool {
    true
}
fn default_quiet_start() -> u8 {
    23
}
fn default_quiet_end() -> u8 {
    8
}
fn default_morning_hour() -> u8 {
    8
}
fn default_evening_hour() -> u8 {
    20
}
fn default_max_daily() -> usize {
    4
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PulseConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_quiet_start")]
    pub quiet_start_hour: u8,
    #[serde(default = "default_quiet_end")]
    pub quiet_end_hour: u8,
    #[serde(default = "default_morning_hour")]
    pub morning_hour: u8,
    #[serde(default = "default_evening_hour")]
    pub evening_hour: u8,
    #[serde(default = "default_true")]
    pub mail_watch: bool,
    #[serde(default = "default_true")]
    pub dy_watch: bool,
    #[serde(default = "default_true")]
    pub gzh_watch: bool,
    #[serde(default = "default_max_daily")]
    pub max_daily_nudges: usize,
}

impl Default for PulseConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            quiet_start_hour: default_quiet_start(),
            quiet_end_hour: default_quiet_end(),
            morning_hour: default_morning_hour(),
            evening_hour: default_evening_hour(),
            mail_watch: true,
            dy_watch: true,
            gzh_watch: true,
            max_daily_nudges: default_max_daily(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PulseState {
    #[serde(default)]
    pub seen_mail_keys: Vec<String>,
    #[serde(default)]
    pub last_dy_error_key: String,
    #[serde(default)]
    pub last_dy_error_at: u64,
    #[serde(default)]
    pub last_morning_date: String,
    #[serde(default)]
    pub last_evening_date: String,
    #[serde(default)]
    pub today_date: String,
    #[serde(default)]
    pub today_nudges: usize,
    #[serde(default)]
    pub last_run_at: u64,
    #[serde(default)]
    pub last_mode: String,
    #[serde(default)]
    pub last_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PulseActionItem {
    pub num: usize,
    #[serde(default)]
    pub domain: String,
    pub title: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub suggested_action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivePulseCard {
    pub sent_at: u64,
    pub mode: String,
    pub headline: String,
    pub items: Vec<PulseActionItem>,
    pub wechat_message: String,
}

pub fn load_pulse_config(home: &Path) -> PulseConfig {
    fs::read_to_string(pulse_dir(home).join("config.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_pulse_config(home: &Path, cfg: &PulseConfig) -> Result<()> {
    write_json_0600(&pulse_dir(home).join("config.json"), cfg)
}

pub fn set_pulse_config(
    home: &Path,
    enabled: Option<bool>,
    quiet_start: Option<u8>,
    quiet_end: Option<u8>,
    max_daily: Option<usize>,
) -> Result<PulseConfig> {
    let mut cfg = load_pulse_config(home);
    if let Some(e) = enabled {
        cfg.enabled = e;
    }
    if let Some(qs) = quiet_start {
        if qs > 23 {
            bail!("quiet_start_hour 须在 0..=23 之间（收到 {qs}）");
        }
        cfg.quiet_start_hour = qs;
    }
    if let Some(qe) = quiet_end {
        if qe > 23 {
            bail!("quiet_end_hour 须在 0..=23 之间（收到 {qe}）");
        }
        cfg.quiet_end_hour = qe;
    }
    if let Some(md) = max_daily {
        if md == 0 || md > 20 {
            bail!("max_daily_nudges 须在 1..=20 之间（收到 {md}）");
        }
        cfg.max_daily_nudges = md;
    }
    save_pulse_config(home, &cfg)?;
    Ok(cfg)
}

pub fn load_pulse_state(home: &Path) -> PulseState {
    fs::read_to_string(pulse_dir(home).join("state.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_pulse_state(home: &Path, st: &PulseState) -> Result<()> {
    write_json_0600(&pulse_dir(home).join("state.json"), st)
}

fn save_active_card(home: &Path, card: &ActivePulseCard) -> Result<()> {
    write_json_0600(&pulse_dir(home).join("latest.json"), card)
}

fn append_history(home: &Path, entry: &Value) {
    let path = pulse_dir(home).join("history.jsonl");
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{}", entry);
    }
    // Keep bounded tail
    if let Ok(raw) = fs::read_to_string(&path) {
        let lines: Vec<&str> = raw.lines().collect();
        if lines.len() > MAX_HISTORY_LINES {
            let tail = lines[lines.len() - MAX_HISTORY_LINES..].join("\n") + "\n";
            let _ = fs::write(&path, tail);
        }
    }
}

pub fn is_quiet_hour(cfg: &PulseConfig, hour: u8) -> bool {
    if cfg.quiet_start_hour == cfg.quiet_end_hour {
        return false;
    }
    if cfg.quiet_start_hour > cfg.quiet_end_hour {
        hour >= cfg.quiet_start_hour || hour < cfg.quiet_end_hour
    } else {
        hour >= cfg.quiet_start_hour && hour < cfg.quiet_end_hour
    }
}

pub fn roll_pulse_day(st: &mut PulseState, today: &str) {
    if st.today_date != today {
        st.today_date = today.to_string();
        st.today_nudges = 0;
    }
}

/// Format `/home/pulse/latest.json` for injection into `system` prompt so when the owner
/// replies `"1"` or `"把1写了"` on WeChat, `aginx-agent` knows immediately what to execute!
pub fn format_active_pulse_for_prompt(home: &Path) -> Option<String> {
    let raw = fs::read_to_string(pulse_dir(home).join("latest.json")).ok()?;
    let card: ActivePulseCard = serde_json::from_str(&raw).ok()?;
    if card.items.is_empty() {
        return None;
    }
    let age = now_secs().saturating_sub(card.sent_at);
    if age > ACTIVE_CARD_TTL_SECS {
        return None;
    }
    let mut lines = vec![format!(
        "你最近向主人微信推送过一条主动提醒卡片（{}，{} 分钟前）：",
        card.headline,
        age / 60
    )];
    for it in &card.items {
        lines.push(format!(
            "{}. [{}] {} — {}（若主人回「{}」或确认此条，请执行：{}）",
            it.num, it.domain, it.title, it.detail, it.num, it.suggested_action
        ));
    }
    lines.push(
        "若主人仅回复简短数字（如「1」「2忽略」「全办」），请直接对应上述编号执行或标记忽略（仍严守各渠道草稿/确认门禁，绝不越权直发对外邮件或未审批发表）。"
            .to_string(),
    );
    Some(lines.join("\n"))
}

/* ========================== ZERO-TOKEN CROSS-LIMB SENSORS ========================== */

#[derive(Debug, Clone, Serialize)]
pub struct MailSignal {
    pub key: String,
    pub account_id: String,
    pub account_label: String,
    pub from: String,
    pub subject: String,
    pub date: String,
    pub urgent: bool,
    pub matched_kw: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct PulseSnapshot {
    pub cst_date: String,
    pub cst_hour: u8,
    pub unseen_urgent_mail: Vec<MailSignal>,
    pub unseen_other_mail: Vec<MailSignal>,
    pub pending_mail_drafts: usize,
    pub dy_logged_in: bool,
    pub dy_nickname: String,
    pub dy_auto_enabled: bool,
    pub dy_auto_summary: String,
    pub dy_auto_error: String,
    pub dy_pending_drafts: Vec<Value>,
    pub dy_recent_comments_24h: Vec<Value>,
    pub dy_pending_publish: usize,
    pub dy_radar_hits: Vec<Value>,
    pub gzh_accounts: Vec<Value>,
    pub gzh_pending_requests: usize,
    pub owner_taste_notes: String,
}

pub fn classify_mail_urgency(from: &str, subject: &str) -> Option<&'static str> {
    let f_low = from.to_ascii_lowercase();
    let s_low = subject.to_ascii_lowercase();
    if NON_URGENT_NOISE_PATTERNS
        .iter()
        .any(|p| f_low.contains(p) || s_low.contains(p))
    {
        return None;
    }
    let combined = format!("{f_low} {s_low}");
    URGENT_MAIL_KEYWORDS
        .iter()
        .copied()
        .find(|kw| combined.contains(&kw.to_ascii_lowercase()))
}

fn run_json_cli(bin: &str, args: &[&str], home: &Path, timeout_secs: u64) -> Option<Value> {
    let exe = if Path::new(bin).is_file() {
        bin.to_string()
    } else {
        Path::new(bin)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(bin)
            .to_string()
    };
    let mut child = Command::new(&exe)
        .args(args)
        .env("AGINX_HOME", home)
        .env("BAIZE_HOME", home)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout_pipe = child.stdout.take()?;
    let reader_handle = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buf);
        buf
    });
    let deadline = SystemTime::now() + Duration::from_secs(timeout_secs);
    loop {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        if SystemTime::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    let _ = child.wait();
    let bytes = reader_handle.join().ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn collect_mail_signals(home: &Path, st: &PulseState, snap: &mut PulseSnapshot) {
    // Count local mail drafts
    if let Ok(rd) = fs::read_dir(home.join("mail").join("drafts")) {
        snap.pending_mail_drafts = rd
            .flatten()
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("json"))
            .count();
    }
    let Some(acc_resp) = run_json_cli("/var/bin/aginx-mail", &["accounts"], home, 8) else {
        return;
    };
    let Some(accounts) = acc_resp.pointer("/data/accounts").and_then(|v| v.as_array()) else {
        return;
    };
    for acc in accounts {
        let id = acc.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let label = acc.get("label").and_then(|v| v.as_str()).unwrap_or(id);
        if id.is_empty() {
            continue;
        }
        let Some(inbox) = run_json_cli(
            "/var/bin/aginx-mail",
            &["inbox", "--account", id, "--limit", "8"],
            home,
            18,
        ) else {
            continue;
        };
        let Some(msgs) = inbox.pointer("/data/messages").and_then(|v| v.as_array()) else {
            continue;
        };
        for m in msgs {
            if m.get("unseen").and_then(|v| v.as_bool()) != Some(true) {
                continue;
            }
            let uid = m.get("uid").and_then(|v| v.as_u64()).unwrap_or(0);
            let key = format!("{id}:{uid}");
            if st.seen_mail_keys.iter().any(|k| k == &key) {
                continue;
            }
            let from = m.get("from").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let subject = m.get("subject").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let date = m.get("date").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if let Some(kw) = classify_mail_urgency(&from, &subject) {
                snap.unseen_urgent_mail.push(MailSignal {
                    key,
                    account_id: id.to_string(),
                    account_label: label.to_string(),
                    from,
                    subject,
                    date,
                    urgent: true,
                    matched_kw: kw.to_string(),
                });
            } else {
                snap.unseen_other_mail.push(MailSignal {
                    key,
                    account_id: id.to_string(),
                    account_label: label.to_string(),
                    from,
                    subject,
                    date,
                    urgent: false,
                    matched_kw: String::new(),
                });
            }
        }
    }
}

fn collect_dy_signals(home: &Path, include_trending: bool, snap: &mut PulseSnapshot) {
    let dy_dir = home.join("dy");
    if let Ok(raw) = fs::read_to_string(dy_dir.join("creator.json"))
        && let Ok(v) = serde_json::from_str::<Value>(&raw)
    {
        snap.dy_logged_in = v.get("logged_in").and_then(|x| x.as_bool()).unwrap_or(false);
        snap.dy_nickname = v
            .get("nickname")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        if let Some(ar) = v.get("auto_reply") {
            snap.dy_auto_enabled = ar.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
            snap.dy_auto_summary = ar
                .get("last_summary")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            snap.dy_auto_error = ar
                .get("last_error")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
        }
    }

    let cutoff_24h = now_secs().saturating_sub(24 * 3600);
    if let Ok(raw) = fs::read_to_string(dy_dir.join("comment_queue.json"))
        && let Ok(arr) = serde_json::from_str::<Vec<Value>>(&raw)
    {
        for c in arr {
            let status = c.get("status").and_then(|x| x.as_str()).unwrap_or("");
            let ts = c
                .get("create_time")
                .and_then(|x| x.as_u64())
                .unwrap_or(0)
                .max(c.get("updated_at").and_then(|x| x.as_u64()).unwrap_or(0));
            let compact = json!({
                "user": c.get("user_name").and_then(|x| x.as_str()).unwrap_or(""),
                "text": c.get("text").and_then(|x| x.as_str()).unwrap_or("").chars().take(60).collect::<String>(),
                "status": status,
                "category": c.get("category").and_then(|x| x.as_str()).unwrap_or(""),
                "draft": c.get("draft_reply").and_then(|x| x.as_str()).unwrap_or("").chars().take(60).collect::<String>(),
            });
            if status == "drafted" && snap.dy_pending_drafts.len() < 8 {
                snap.dy_pending_drafts.push(compact.clone());
            }
            if ts >= cutoff_24h && status != "ignored" && snap.dy_recent_comments_24h.len() < 16 {
                snap.dy_recent_comments_24h.push(compact);
            }
        }
    }

    if let Ok(raw) = fs::read_to_string(dy_dir.join("publish_queue.json"))
        && let Ok(arr) = serde_json::from_str::<Vec<Value>>(&raw)
    {
        snap.dy_pending_publish = arr
            .iter()
            .filter(|p| p.get("status").and_then(|x| x.as_str()) == Some("pending"))
            .count();
    }

    if include_trending
        && let Some(tr) = run_json_cli("/var/bin/aginx-dy", &["trending", "--limit", "20"], home, 15)
        && let Some(items) = tr.pointer("/data/items").and_then(|v| v.as_array())
    {
        for it in items {
            let matched = it
                .get("matched_topics")
                .and_then(|x| x.as_array())
                .map(|a| !a.is_empty())
                .unwrap_or(false);
            if matched && snap.dy_radar_hits.len() < 5 {
                snap.dy_radar_hits.push(json!({
                    "word": it.get("word").and_then(|x| x.as_str()).unwrap_or(""),
                    "hot_value": it.get("hot_value").and_then(|x| x.as_u64()).unwrap_or(0),
                    "topics": it.get("matched_topics").cloned().unwrap_or(json!([])),
                }));
            }
        }
    }
}

fn collect_gzh_signals(home: &Path, snap: &mut PulseSnapshot) {
    if let Some(resp) = run_json_cli("/var/bin/aginx-gzh", &["accounts"], home, 8) {
        if let Some(accs) = resp.pointer("/data/accounts").and_then(|v| v.as_array()) {
            for a in accs {
                snap.gzh_accounts.push(json!({
                    "id": a.get("id").and_then(|x| x.as_str()).unwrap_or(""),
                    "nickname": a.get("nickname").and_then(|x| x.as_str()).unwrap_or(""),
                    "persona": a.get("persona").and_then(|x| x.as_str()).unwrap_or(""),
                    "verified": a.get("verified").and_then(|x| x.as_bool()).unwrap_or(false),
                    "policy": a.get("publish_policy").and_then(|x| x.as_str()).unwrap_or("draft_only"),
                }));
            }
        }
        if let Some(reqs) = resp
            .pointer("/data/pending_requests")
            .and_then(|v| v.as_array())
        {
            snap.gzh_pending_requests = reqs.len();
        }
    }
}

pub fn load_owner_taste_notes(home: &Path) -> String {
    let kdir = home.join("knowledge");
    let Ok(rd) = fs::read_dir(&kdir) else {
        return String::new();
    };
    let mut taste_files: Vec<PathBuf> = Vec::new();
    let mut brand_files: Vec<PathBuf> = Vec::new();
    for p in rd.flatten().map(|e| e.path()) {
        let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !name.ends_with(".md") {
            continue;
        }
        if name.starts_with("owner-taste-") {
            taste_files.push(p);
        } else if name.starts_with("brand-") {
            brand_files.push(p);
        }
    }
    taste_files.sort();
    brand_files.sort();

    // Always prioritize owner-taste rulings first so longer brand KBs never crowd them out.
    let ordered = taste_files
        .into_iter()
        .take(2)
        .chain(brand_files.into_iter().take(4));
    let mut out = String::new();
    for f in ordered {
        if let Ok(raw) = fs::read_to_string(&f) {
            let body = if let Some(rest) = raw.strip_prefix("---") {
                rest.find("\n---")
                    .map(|i| rest[i + 4..].trim())
                    .unwrap_or(raw.trim())
            } else {
                raw.trim()
            };
            if !body.is_empty() {
                out.push_str(body);
                out.push_str("\n\n");
            }
        }
    }
    out.chars().take(5200).collect()
}

/* ========================== WECHAT ILINK PUSH ========================== */

fn send_wechat_ilink(msg: &str) -> bool {
    let Ok(raw) = fs::read_to_string(CHANNELS_STATUS_PATH) else {
        return false;
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    let uid = v
        .get("sessions")
        .and_then(|s| s.as_array())
        .and_then(|arr| {
            arr.iter()
                .find(|s| s.get("active").and_then(|x| x.as_bool()) == Some(true))
                .or_else(|| arr.first())
        })
        .and_then(|s| s.get("user_id"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if uid.is_empty() {
        return false;
    }
    let bin = if Path::new("/var/bin/aginx-channels").is_file() {
        "/var/bin/aginx-channels"
    } else {
        "aginx-channels"
    };
    Command::new(bin)
        .args(["send", "weixin", &uid, msg])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/* ========================== LLM SYNTHESIS & PARSING ========================== */

#[derive(Debug, Clone, Deserialize)]
pub struct PulseSynthesis {
    #[serde(default)]
    pub should_notify: bool,
    #[serde(default)]
    pub headline: String,
    #[serde(default)]
    pub items: Vec<PulseActionItem>,
    #[serde(default)]
    pub wechat_message: String,
}

pub fn parse_synthesis_json(raw: &str) -> Result<PulseSynthesis> {
    let trimmed = raw.trim();
    if let Ok(v) = serde_json::from_str::<PulseSynthesis>(trimmed) {
        return Ok(v);
    }
    if let Some(start) = trimmed.find('{')
        && let Some(end) = trimmed.rfind('}')
        && end > start
        && let Ok(v) = serde_json::from_str::<PulseSynthesis>(&trimmed[start..=end])
    {
        return Ok(v);
    }
    let clip: String = trimmed.chars().take(180).collect();
    bail!("无法解析白泽主动提醒 JSON：{clip}")
}

async fn synthesize_digest(
    brain: &BrainClient,
    mode: &str,
    snap: &PulseSnapshot,
) -> Result<PulseSynthesis> {
    let mut compact = snap.clone();
    compact.unseen_other_mail.truncate(6);
    compact.dy_recent_comments_24h.truncate(10);
    let snap_json = serde_json::to_string(&compact)?;
    tracing::info!("pulse: synthesizing {mode} digest (snap={}B)", snap_json.len());
    let mode_rule = match mode {
        "morning" => "现在是早间行动卡窗口（08:15）。请把昨晚到今早的邮箱、抖音评论趋势和公众号情况，提炼成 1–3 条今天最值得主人顺手做的事（重点做跨面联动：例如把抖音评论区高频粉丝痛点直接变成某公众号的现成草稿选题或 60 秒回应视频）。若确实全无急事也无新动态，仍可给 1 条精炼创作灵感或设 should_notify=false。",
        "evening" => "现在是晚间轻提醒窗口（20:15）。严格克制：只有在今天确实出现了高价值机会（例如：未处理的重要邮件、留审抖音评论、热点雷达命中、或评论区明显高频痛点值得趁热写一篇公众号草稿/拍续集）时才设 should_notify=true；若今天风平浪静没有真值得打扰的事，必须设 should_notify=false！",
        _ => "现在是即时急事扫描，仅汇总真正紧急事项。",
    };
    let sys = "你是白泽（baize），主人的个人 AI 分身。你熟知主人的两大核心开源项目（baize 白泽个人操作系统、diting 谛听浏览器引擎），以及主人的公众号、抖音号（@谛听浏览器）和邮箱，只在恰当的时候用最简练、像老搭档一样克制的话在微信拍主人一下。严禁废话、严禁官腔、严禁编造数据。只输出严格 JSON 对象，不要输出 Markdown 代码块或额外解释。";
    let user = format!(
        "{mode_rule}\n\n\
        【当前多端实时感知快照】：\n{snap_json}\n\n\
        请输出严格 JSON：\n\
        {{\n\
          \"should_notify\": true/false,\n\
          \"headline\": \"简短标题，如：白泽晨间建议\",\n\
          \"items\": [\n\
            {{\"num\": 1, \"domain\": \"mail|dy|gzh|dy_to_gzh\", \"title\": \"12字内标题\", \"detail\": \"一句事实依据\", \"suggested_action\": \"若主人回复该编号，白泽应调用什么工具/具体做什么\"}}\n\
          ],\n\
          \"wechat_message\": \"发给主人微信的完整正文（150-320字，带 1/2/3 编号；结尾一句「直接回数字（如 1 或 2忽略）我就去办」）\"\n\
        }}"
    );
    let msgs = vec![
        json!({"role": "system", "content": sys}),
        json!({"role": "user", "content": user}),
    ];
    let resp = match brain.stream_chat(&msgs, &[], Some("fast"), |_| {}).await {
        Ok(r) if !r.content.trim().is_empty() => r,
        _ => brain.stream_chat(&msgs, &[], None, |_| {}).await?,
    };
    parse_synthesis_json(&resp.content)
}

/* ========================== MAIN PULSE ORCHESTRATOR ========================== */

pub async fn run_pulse(
    home: &Path,
    brain: Option<&BrainClient>,
    requested_mode: &str,
    dry_run: bool,
    force: bool,
) -> Result<Value> {
    let now = now_secs();
    let (today, hour) = cst_date_and_hour(now);
    let cfg = load_pulse_config(home);
    let mut st = load_pulse_state(home);
    roll_pulse_day(&mut st, &today);

    if !cfg.enabled && !force {
        return Ok(json!({"skipped": true, "reason": "disabled"}));
    }

    // Resolve `auto` mode by CST wall clock
    let mode = match requested_mode.trim().to_ascii_lowercase().as_str() {
        "" | "auto" => {
            if hour == cfg.morning_hour && st.last_morning_date != today {
                "morning"
            } else if hour == cfg.evening_hour && st.last_evening_date != today {
                "evening"
            } else {
                "urgent"
            }
        }
        "morning" => "morning",
        "evening" => "evening",
        "urgent" => "urgent",
        other => bail!("不支持的 pulse 模式：{other}（可选 auto | urgent | morning | evening）"),
    };

    // Respect quiet hours unless forced
    if !force && is_quiet_hour(&cfg, hour) {
        return Ok(json!({
            "skipped": true,
            "reason": "quiet_hours",
            "cst_hour": hour,
            "mode": mode,
        }));
    }

    // Dedup morning/evening windows & enforce daily cap (urgent bypasses cap only if critical)
    if !force {
        if mode == "morning" && st.last_morning_date == today {
            return Ok(json!({"skipped": true, "reason": "morning_already_sent"}));
        }
        if mode == "evening" && st.last_evening_date == today {
            return Ok(json!({"skipped": true, "reason": "evening_already_sent"}));
        }
        if mode != "urgent" && st.today_nudges >= cfg.max_daily_nudges {
            return Ok(json!({"skipped": true, "reason": "daily_cap_reached", "today_nudges": st.today_nudges}));
        }
    }

    // Zero-token sensor sweep
    let mut snap = PulseSnapshot {
        cst_date: today.clone(),
        cst_hour: hour,
        owner_taste_notes: load_owner_taste_notes(home),
        ..Default::default()
    };
    if cfg.mail_watch {
        collect_mail_signals(home, &st, &mut snap);
    }
    if cfg.dy_watch {
        collect_dy_signals(home, mode != "urgent", &mut snap);
    }
    if cfg.gzh_watch {
        collect_gzh_signals(home, &mut snap);
    }

    // Mark newly scanned non-urgent mail seen only after digest, urgent mail seen after alert
    let mut card: Option<ActivePulseCard> = None;

    if mode == "urgent" {
        let mut items: Vec<PulseActionItem> = Vec::new();
        for m in snap.unseen_urgent_mail.iter().take(3) {
            items.push(PulseActionItem {
                num: items.len() + 1,
                domain: "mail".into(),
                title: format!("{} 紧急邮件（{}）", m.account_label, m.matched_kw),
                detail: format!("主题：{}（发件：{}）", m.subject, m.from),
                suggested_action: format!(
                    "调用 mail_read 读取账号 {} 邮件 uid={} 全文，梳理关键信息并为主人拟好回复草稿（严禁直接发送，待确认）",
                    m.account_id,
                    m.key.rsplit(':').next().unwrap_or("")
                ),
            });
        }
        let dy_err_fresh = !snap.dy_auto_error.is_empty()
            && (st.last_dy_error_key != snap.dy_auto_error
                || now.saturating_sub(st.last_dy_error_at) > 6 * 3600);
        if dy_err_fresh {
            items.push(PulseActionItem {
                num: items.len() + 1,
                domain: "dy".into(),
                title: "抖音自动巡检异常/熔断".into(),
                detail: snap.dy_auto_error.clone(),
                suggested_action: "检查本机抖音创作者中心登录状态，如需重新绑定则引导主人在 Pixel 5「抖音助手」扫码".into(),
            });
        }

        if items.is_empty() {
            st.last_run_at = now;
            st.last_mode = "urgent".into();
            st.last_summary = "静默巡检：无急事".into();
            if !dry_run {
                let _ = save_pulse_state(home, &st);
            }
            return Ok(json!({
                "ok": true,
                "mode": "urgent",
                "nudged": false,
                "reason": "nothing_urgent",
                "dry_run": dry_run,
            }));
        }

        let mut lines = vec![format!("【白泽急事提醒】盯到 {} 件需尽快处理的事项：", items.len())];
        for it in &items {
            lines.push(format!("{}. [{}] {} — {}", it.num, it.domain, it.title, it.detail));
        }
        lines.push("直接回数字（如「1」或「1忽略」）我就去查全文并替你拟稿。".into());
        card = Some(ActivePulseCard {
            sent_at: now,
            mode: "urgent".into(),
            headline: "白泽急事提醒".into(),
            items,
            wechat_message: lines.join("\n"),
        });
    } else {
        // Morning / Evening LLM synthesis across Mail + Douyin + GZH + Radar
        let Some(client) = brain else {
            bail!("morning/evening 模式需要有效的 BrainClient");
        };
        let syn = synthesize_digest(client, mode, &snap).await?;
        if syn.should_notify && !syn.wechat_message.trim().is_empty() {
            card = Some(ActivePulseCard {
                sent_at: now,
                mode: mode.into(),
                headline: if syn.headline.trim().is_empty() {
                    if mode == "morning" { "白泽晨间建议" } else { "白泽晚间轻提醒" }.into()
                } else {
                    syn.headline.trim().to_string()
                },
                items: syn.items,
                wechat_message: syn.wechat_message.trim().to_string(),
            });
        }
    }

    let mut sent_wechat = false;
    if let Some(ref c) = card {
        if !dry_run {
            sent_wechat = send_wechat_ilink(&c.wechat_message);
            if sent_wechat {
                let _ = save_active_card(home, c);
                st.today_nudges += 1;
                if mode == "morning" {
                    st.last_morning_date = today.clone();
                } else if mode == "evening" {
                    st.last_evening_date = today.clone();
                }
                for m in &snap.unseen_urgent_mail {
                    if !st.seen_mail_keys.iter().any(|k| k == &m.key) {
                        st.seen_mail_keys.push(m.key.clone());
                    }
                }
                if !snap.dy_auto_error.is_empty() {
                    st.last_dy_error_key = snap.dy_auto_error.clone();
                    st.last_dy_error_at = now;
                }
                if st.seen_mail_keys.len() > MAX_SEEN_MAIL_KEYS {
                    let drop_n = st.seen_mail_keys.len() - MAX_SEEN_MAIL_KEYS;
                    st.seen_mail_keys.drain(0..drop_n);
                }
            }
            append_history(
                home,
                &json!({
                    "ts": now,
                    "mode": mode,
                    "sent_wechat": sent_wechat,
                    "headline": c.headline,
                    "items_count": c.items.len(),
                }),
            );
        }
    } else if !dry_run {
        if mode == "morning" {
            st.last_morning_date = today.clone();
        } else if mode == "evening" {
            st.last_evening_date = today.clone();
        }
    }

    st.last_run_at = now;
    st.last_mode = mode.into();
    st.last_summary = if let Some(ref c) = card {
        format!(
            "{}（{} 条建议，微信推送={}）",
            c.headline,
            c.items.len(),
            if dry_run { "dry-run" } else if sent_wechat { "已发" } else { "失败" }
        )
    } else {
        format!("{mode} 巡检静默：暂无须打扰事项")
    };
    if !dry_run {
        let _ = save_pulse_state(home, &st);
    }

    Ok(json!({
        "ok": true,
        "mode": mode,
        "dry_run": dry_run,
        "nudged": card.is_some(),
        "sent_wechat": sent_wechat,
        "card": card,
        "state": st,
        "snapshot_counts": {
            "urgent_mail": snap.unseen_urgent_mail.len(),
            "other_mail": snap.unseen_other_mail.len(),
            "dy_pending_drafts": snap.dy_pending_drafts.len(),
            "dy_recent_24h": snap.dy_recent_comments_24h.len(),
            "dy_radar_hits": snap.dy_radar_hits.len(),
            "gzh_accounts": snap.gzh_accounts.len(),
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urgent_mail_classifier_catches_complaints_and_ignores_github_noise() {
        assert_eq!(
            classify_mail_urgency("cs@helipay.com", "特约商户风险交易通知：黑猫投诉48小时限时处理"),
            Some("投诉")
        );
        assert_eq!(
            classify_mail_urgency("support@bank.com", "Your account has been suspended"),
            Some("suspended")
        );
        assert_eq!(
            classify_mail_urgency(
                "\"yinnho\" <notifications@github.com>",
                "[yinnho/diting] Run failed: android-arm64-gpu - urgent"
            ),
            None
        );
        assert_eq!(
            classify_mail_urgency("news@site.com", "Weekly AI digest"),
            None
        );
    }

    #[test]
    fn quiet_hours_and_config_validation_work() {
        let cfg = PulseConfig::default(); // quiet 23..8
        assert!(is_quiet_hour(&cfg, 23));
        assert!(is_quiet_hour(&cfg, 0));
        assert!(is_quiet_hour(&cfg, 7));
        assert!(!is_quiet_hour(&cfg, 8));
        assert!(!is_quiet_hour(&cfg, 20));
        assert!(!is_quiet_hour(&cfg, 22));

        let dir = std::env::temp_dir().join(format!("baize-pulse-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(set_pulse_config(&dir, None, Some(25), None, None).is_err());
        assert!(set_pulse_config(&dir, None, None, None, Some(0)).is_err());
        let saved = set_pulse_config(&dir, Some(true), Some(23), Some(8), Some(5)).unwrap();
        assert_eq!(saved.max_daily_nudges, 5);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn active_card_prompt_formatting_and_json_parser_work() {
        let dir = std::env::temp_dir().join(format!("baize-pulse-card-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let card = ActivePulseCard {
            sent_at: now_secs(),
            mode: "morning".into(),
            headline: "白泽晨间建议".into(),
            items: vec![PulseActionItem {
                num: 1,
                domain: "dy_to_gzh".into(),
                title: "微信 iLink 原理草稿".into(),
                detail: "评论区 5 人追问微信如何直连".into(),
                suggested_action: "调用 gzh_post 写入 AginxOS 草稿箱".into(),
            }],
            wechat_message: "1. 微信 iLink 原理草稿".into(),
        };
        save_active_card(&dir, &card).unwrap();
        let prompt = format_active_pulse_for_prompt(&dir).unwrap();
        assert!(prompt.contains("微信 iLink 原理草稿"));
        assert!(prompt.contains("若主人回「1」"));

        // Expired card (>36h) must NOT pollute system prompt
        let mut stale = card;
        stale.sent_at = now_secs().saturating_sub(ACTIVE_CARD_TTL_SECS + 100);
        save_active_card(&dir, &stale).unwrap();
        assert!(format_active_pulse_for_prompt(&dir).is_none());

        let raw = "```json\n{\"should_notify\":true,\"headline\":\"测试\",\"items\":[],\"wechat_message\":\"你好\"}\n```";
        let syn = parse_synthesis_json(raw).unwrap();
        assert!(syn.should_notify);
        assert_eq!(syn.wechat_message, "你好");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn owner_taste_prioritized_before_brand_kb_and_excludes_unrelated_docs() {
        let dir = std::env::temp_dir().join(format!("baize-pulse-kb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let kdir = dir.join("knowledge");
        fs::create_dir_all(&kdir).unwrap();

        let pad = "x".repeat(1400);
        fs::write(
            kdir.join("brand-baize.md"),
            format!("---\nname: brand-baize\ntype: fact\n---\nBAIZE_MARKER {pad}"),
        )
        .unwrap();
        fs::write(
            kdir.join("brand-diting.md"),
            "---\nname: brand-diting\ntype: fact\n---\nDITING_V022_MARKER W3C BiDi 97.6%",
        )
        .unwrap();
        fs::write(
            kdir.join("owner-taste-ruling.md"),
            "---\nname: owner-taste-ruling\ntype: ruling\n---\nOWNER_TASTE_FIRST_MARKER",
        )
        .unwrap();
        fs::write(
            kdir.join("unrelated-note.md"),
            "---\nname: unrelated\ntype: fact\n---\nSHOULD_NOT_APPEAR",
        )
        .unwrap();

        let loaded = load_owner_taste_notes(&dir);
        let taste_pos = loaded.find("OWNER_TASTE_FIRST_MARKER").expect("owner taste present");
        let baize_pos = loaded.find("BAIZE_MARKER").expect("baize kb present");
        let diting_pos = loaded.find("DITING_V022_MARKER").expect("diting kb present");
        assert!(taste_pos < baize_pos, "owner-taste must precede brand-*");
        assert!(baize_pos < diting_pos);
        assert!(!loaded.contains("SHOULD_NOT_APPEAR"));

        let _ = fs::remove_dir_all(&dir);
    }
}
