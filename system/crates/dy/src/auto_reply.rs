//! Unattended Douyin Comment Auto-Reply Engine with Smart Tiering, Anti-Risk Guardrails,
//! and Jianmu WeChat Alerting.
//!
//! Runs safely on Pixel 5 via `crond` (every 15 min) or on-demand from the Phone UI:
//! 1. Single-instance PID lockfile (`/tmp/aginx-dy-auto.lock`) prevents overlapping runs.
//! 2. Checks `AutoReplyConfig.enabled` (0 CPU / 0 tokens when paused).
//! 3. Pulls fresh comments via local `diting` (`sync_comments`).
//! 4. Batches `new` comments in ONE single-step turn to native `aginx-agent` (`/run/aginx-agent.sock`)
//!    grounded in `/home/knowledge/brand-*.md` + `/home/research/brand/` + `reply_persona`.
//! 5. Applies deterministic Rust safety overrides (`smart` / `all` / `draft_only`, sensitive keyword
//!    hold-list, `max_per_run=5`, `daily_limit=30`, 20–35s randomized jitter between sends, and
//!    circuit breaker on Douyin rate-limit/logout).
//! 6. Pushes WeChat alerts via `aginx-channels` ONLY when held drafts or errors occur (or per
//!    `notify` setting), with 6-hour deduplication on repeated offline alerts.

use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::creator::{
    approve_and_send_comment, draft_comment_reply, effective_brand_kb, ignore_comment,
    load_comment_queue, load_creator_state, save_creator_state, sync_comments, AutoReplyConfig,
    CommentItem,
};
use crate::store::dy_root;

const AGENT_SOCKET_DEFAULT: &str = "/run/aginx-agent.sock";
const CHANNELS_STATUS_PATH: &str = "/run/aginx-channels/status.json";
const LOCK_PATH: &str = "/tmp/aginx-dy-auto.lock";
const MAX_AUTO_LOG_ENTRIES: usize = 50;
const ALERT_DEDUP_SECS: u64 = 6 * 3600;

/// Keywords that ALWAYS force human review (`hold`) under `smart` mode, regardless of LLM output.
const HARD_HOLD_KEYWORDS: &[&str] = &[
    "合作", "商务", "广告", "推广", "带货", "招商", "报价", "多少钱", "怎么卖", "买一台",
    "加微信", "v信", "微信号", "联系你", "私聊", "电话", "手机号码", "投资", "融资",
    "投诉", "举报", "维权", "抄袭", "骗子", "欺诈", "侵权", "律师", "违法", "违法违规",
    "敏感", "政治", "实名", "退款", "赔钱",
];

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Convert Unix epoch seconds to `YYYY-MM-DD` in Asia/Shanghai (UTC+8) without chrono.
pub fn cst_date_string(epoch_secs: u64) -> String {
    let days = (epoch_secs.saturating_add(8 * 3600) / 86_400) as i64;
    // Civil date from days since 1970-01-01 (Howard Hinnant algorithm)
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
    format!("{year:04}-{m:02}-{d:02}")
}

/// Pseudo-random jitter in `[min_secs, max_secs]` without external `rand` crate.
fn jitter_secs(min_secs: u64, max_secs: u64, salt: u64) -> u64 {
    if max_secs <= min_secs {
        return min_secs;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    let mixed = nanos
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(salt.wrapping_mul(1_442_695_040_888_963_407));
    min_secs + (mixed % (max_secs - min_secs + 1))
}

pub fn auto_log_path(home: &Path) -> PathBuf {
    dy_root(home).join("auto_reply_log.json")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoReplyLogEntry {
    pub ts: u64,
    pub comment_id: String,
    pub user_name: String,
    pub comment_text: String,
    /// `sent` | `hold` | `ignored` | `failed` | `quota_hold`
    pub action: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub reply: String,
    #[serde(default)]
    pub reason: String,
}

pub fn load_auto_log(home: &Path) -> Vec<AutoReplyLogEntry> {
    fs::read_to_string(auto_log_path(home))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn append_auto_log(home: &Path, new_entries: &[AutoReplyLogEntry]) {
    if new_entries.is_empty() {
        return;
    }
    let mut log = load_auto_log(home);
    for e in new_entries.iter().rev() {
        log.insert(0, e.clone());
    }
    log.truncate(MAX_AUTO_LOG_ENTRIES);
    let path = auto_log_path(home);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(data) = serde_json::to_vec_pretty(&log) {
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, data).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
            }
            let _ = fs::rename(&tmp, &path);
        }
    }
}

/// Update Auto-Reply configuration persisted in `/home/dy/creator.json`.
pub fn set_auto_reply_config(
    home: &Path,
    enabled: Option<bool>,
    mode: Option<&str>,
    max_per_run: Option<usize>,
    daily_limit: Option<usize>,
    notify: Option<&str>,
) -> Result<AutoReplyConfig> {
    let mut st = load_creator_state(home);
    if let Some(en) = enabled {
        st.auto_reply.enabled = en;
        if en {
            st.auto_reply.last_error.clear();
        }
    }
    if let Some(m) = mode {
        let clean = m.trim().to_ascii_lowercase();
        if !matches!(clean.as_str(), "smart" | "all" | "draft_only") {
            bail!("不支持的自动回复模式：{m}（可选 smart | all | draft_only）");
        }
        st.auto_reply.mode = clean;
    }
    if let Some(n) = max_per_run {
        st.auto_reply.max_per_run = n.clamp(1, 10);
    }
    if let Some(d) = daily_limit {
        st.auto_reply.daily_limit = d.clamp(1, 100);
    }
    if let Some(nf) = notify {
        let clean = nf.trim().to_ascii_lowercase();
        if !matches!(clean.as_str(), "alert_only" | "always" | "off") {
            bail!("不支持的通知模式：{nf}（可选 alert_only | always | off）");
        }
        st.auto_reply.notify = clean;
    }
    roll_daily_quota(&mut st.auto_reply, now_secs());
    let out = st.auto_reply.clone();
    save_creator_state(home, &st)?;
    Ok(out)
}

pub fn roll_daily_quota(cfg: &mut AutoReplyConfig, now: u64) {
    let today = cst_date_string(now);
    if cfg.today_date != today {
        cfg.today_date = today;
        cfg.today_sent = 0;
    }
}

/* ========================== SINGLE-INSTANCE LOCK ========================== */

struct LockGuard(PathBuf);

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn acquire_lock(lock_path: &Path) -> Result<LockGuard> {
    if let Ok(raw) = fs::read_to_string(lock_path)
        && let Ok(pid) = raw.trim().parse::<u32>()
    {
        // Check if PID is still alive on Linux/macOS (`/proc/<pid>` or `kill -0`)
        let alive = Path::new(&format!("/proc/{pid}")).exists()
            || (cfg!(target_os = "macos")
                && Command::new("kill")
                    .args(["-0", &pid.to_string()])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false));
        if alive {
            bail!("已有另一轮抖音自动巡检正在运行（PID {pid}），本轮跳过");
        }
        let _ = fs::remove_file(lock_path);
    }
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(lock_path)
        .with_context(|| format!("获取巡检锁失败：{}", lock_path.display()))?;
    let _ = writeln!(f, "{}", std::process::id());
    Ok(LockGuard(lock_path.to_path_buf()))
}

/* ========================== TRIAGE & SAFETY GUARDRAILS ========================== */

#[derive(Debug, Clone, Deserialize)]
pub struct TriageDecision {
    pub comment_id: String,
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub reply: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SafeAction {
    Send,
    Hold,
    Ignore,
}

/// Deterministic defense-in-depth policy override. Never blindly trusts LLM `action`!
pub fn enforce_policy(
    mode: &str,
    comment_text: &str,
    decision: &TriageDecision,
) -> (SafeAction, String) {
    let raw_action = decision.action.trim().to_ascii_lowercase();
    let cat = decision.category.trim();
    let reply = decision.reply.trim();

    if raw_action == "ignore" || cat == "水评" {
        return (SafeAction::Ignore, decision.reason.trim().to_string());
    }

    // Empty or overly long reply cannot be auto-sent
    if reply.is_empty() || reply.chars().count() > 280 {
        return (SafeAction::Hold, "回复内容为空或超长，转留审".to_string());
    }

    if mode == "draft_only" {
        return (SafeAction::Hold, "当前为仅起草模式，留待主人确认".to_string());
    }

    if raw_action == "hold" {
        return (
            SafeAction::Hold,
            if decision.reason.trim().is_empty() {
                format!("AI 判定留审（{cat}）")
            } else {
                decision.reason.trim().to_string()
            },
        );
    }

    if mode == "smart" {
        // Hard keyword guardrail: business, contact, complaints, legal, politics ALWAYS hold
        let lower = comment_text.to_ascii_lowercase();
        if let Some(kw) = HARD_HOLD_KEYWORDS.iter().find(|k| lower.contains(&k.to_ascii_lowercase())) {
            return (
                SafeAction::Hold,
                format!("命中敏感/合作词「{kw}」，强制留审"),
            );
        }
        // Only allow auto-send for clearly safe categories
        if !matches!(cat, "提问" | "互动" | "夸赞") {
            return (
                SafeAction::Hold,
                format!("分类「{}」在智能分层模式下转留审", if cat.is_empty() { "未分类" } else { cat }),
            );
        }
    }

    if raw_action == "send" {
        (SafeAction::Send, decision.reason.trim().to_string())
    } else {
        (SafeAction::Hold, "未明确允许直发，转留审".to_string())
    }
}

/// Extract a JSON array of `TriageDecision` from an LLM reply (handles raw JSON, ```json fences, or prose).
pub fn parse_triage_json(raw: &str) -> Result<Vec<TriageDecision>> {
    let trimmed = raw.trim();
    if let Ok(arr) = serde_json::from_str::<Vec<TriageDecision>>(trimmed) {
        return Ok(arr);
    }
    // Strip markdown code fence if present
    if let Some(start) = trimmed.find('[')
        && let Some(end) = trimmed.rfind(']')
        && end > start
    {
        let slice = &trimmed[start..=end];
        if let Ok(arr) = serde_json::from_str::<Vec<TriageDecision>>(slice) {
            return Ok(arr);
        }
    }
    let clip: String = trimmed.chars().take(180).collect();
    bail!("无法从白泽输出解析评论分流 JSON：{clip}")
}

/* ========================== NATIVE AGINX-AGENT UDS CLIENT ========================== */

fn ask_local_agent(conv: &str, message: &str) -> Result<String> {
    let sock_path = std::env::var("AGINX_AGENT_SOCK")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| AGENT_SOCKET_DEFAULT.to_string());
    let mut stream = UnixStream::connect(&sock_path)
        .with_context(|| format!("连接本机白泽内核失败（{sock_path}）"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(180)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "prompt",
        "params": {
            "agent": "system",
            "conversation": conv,
            "message": message,
        }
    });
    let mut line = serde_json::to_string(&req)?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    loop {
        let mut buf = String::new();
        let n = reader.read_line(&mut buf)?;
        if n == 0 {
            bail!("白泽内核 UDS 提前断开连接");
        }
        let Ok(v) = serde_json::from_str::<Value>(&buf) else {
            continue;
        };
        if v.get("id").and_then(|x| x.as_u64()) == Some(1) {
            if let Some(err) = v.get("error").and_then(|e| e.get("message")).and_then(|x| x.as_str()) {
                bail!("白泽推理失败：{err}");
            }
            if let Some(reply) = v.get("result").and_then(|r| r.get("reply")).and_then(|x| x.as_str()) {
                return Ok(reply.to_string());
            }
            bail!("白泽返回结果缺少 reply 字段");
        }
    }
}

fn clean_human_reply(raw: &str) -> String {
    let mut s = raw
        .trim()
        .replace("——", "，")
        .replace('—', "，")
        .replace(['『', '』', '「', '」'], "")
        .replace("\r\n", " ")
        .replace('\n', " ");
    while s.contains("，，") {
        s = s.replace("，，", "，");
    }
    while s.contains("  ") {
        s = s.replace("  ", " ");
    }
    s.trim_start_matches(['，', '。', '、', ' '])
        .trim()
        .to_string()
}

fn build_triage_prompt(
    persona: &str,
    brand_kb: &str,
    mode: &str,
    batch: &[&CommentItem],
) -> String {
    let mut items_json = Vec::with_capacity(batch.len());
    for c in batch {
        items_json.push(json!({
            "comment_id": c.comment_id,
            "video_title": c.video_title.chars().take(60).collect::<String>(),
            "user_name": c.user_name,
            "text": c.text,
        }));
    }
    let list_str = serde_json::to_string_pretty(&items_json).unwrap_or_else(|_| "[]".into());
    format!(
        "你是抖音号 @谛听浏览器 的作者本人，正在用手机随手回复评论区留言。\n\
         【重要指令】不要调用任何工具！不要输出解释或 Markdown 代码块，只输出一个严格的 JSON 数组。\n\n\
         【说话人设】\n{persona}\n\n\
         【去 AI 味铁律（违者重来）】\n\
         - 短平快像手机打字：多数回复 8–40 字（1 句话就够），复杂技术追问最多 2 短句、绝不超过 70 字。\n\
         - 问啥答啥、不背说明书：不要把三台机型/跑分/内存/GitHub 链接往每条回复里硬塞！只有对方明确问「开源/源码/怎么装」时再提 github 搜 yinnho。\n\
         - 禁用一切 AI 标点与套话：绝对禁止用破折号「——」、禁止用「『』/「」」、禁止用冒号列举三件套、禁止用「不是X，而是Y」对仗金句、禁止「方向反了/这题我想得很清楚/刻在架构里/主打一个/欢迎蹲后续/欢迎打假」等公关腔或端着装酷的语气。\n\
         - 同批多条回复语气和开头要有变化，不要千篇一律，也不用每条都加表情。\n\
         - 正反参考：\n\
           * 问「是ARM吗？」→ 好：「对，全ARM64，手头三台旧机子跑的同一份」 / 差：「是，而且很纯——Pixel 5、一加6、Panther X2……」（太长像背书）\n\
           * 问「开源了吗」→ 好：「开源了，github搜yinnho就能看到」 / 差：「开了——代码和实测数据全摆在明面上，欢迎随便扒」\n\
           * 问「看着就卡死了」→ 好：「拍那个的时候还是纯CPU画的确实卡，这两天刚接上GPU加速好多了」 / 差：「眼力不错但情报过时了——……丝滑是版本目标，欢迎蹲后续实测」\n\
           * 问「你写了多久」→ 好：「没细算，断断续续写了好几个月了，想到哪改到哪」\n\n\
         【产品事实底稿（仅用于核对事实，严禁照抄背诵或编造）】\n{brand_kb}\n\n\
         【当前模式】：{mode}\n\
         【分流规则】：\n\
         1. action=\"ignore\"（category=\"水评\"）：纯敷衍/纯表情/纯数字（如 666、可以、[赞]、沙发、顶）等无实质讨论价值的评论。\n\
         2. action=\"hold\"（category 为 \"负面\" / \"合作\" / \"敏感\"）：商务合作、广告推广、索要联系方式/报价、激烈负面吐槽或投诉、政治/违禁/不确定事实的问题。仍按真人短平快口吻给 reply 草稿留待主人审阅。\n\
         3. action=\"send\"（category 为 \"提问\" / \"互动\" / \"夸赞\"）：技术提问、开源咨询、机型/架构探讨、友好互动夸赞——严格遵守上述去 AI 味铁律和知识库事实。\n\n\
         【待处理新评论】：\n{list_str}\n\n\
         请严格返回 JSON 数组，每项字段为：comment_id, action(\"send\"|\"hold\"|\"ignore\"), category, reason(<=15字), reply。"
    )
}

/* ========================== JIANMU WECHAT ALERTING ========================== */

fn send_wechat_notify(msg: &str) -> bool {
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

fn maybe_alert_error(cfg: &mut AutoReplyConfig, now: u64, key: &str, msg: &str) -> bool {
    if cfg.notify == "off" {
        return false;
    }
    if cfg.last_alert_key == key && now.saturating_sub(cfg.last_alert_at) < ALERT_DEDUP_SECS {
        return false;
    }
    if send_wechat_notify(msg) {
        cfg.last_alert_key = key.to_string();
        cfg.last_alert_at = now;
        return true;
    }
    false
}

/* ========================== MAIN AUTO-REPLY RUNNER ========================== */

/// Execute one autonomous Douyin comment patrol + triage + guarded auto-reply cycle.
pub fn run_auto_reply(home: &Path, force: bool, dry_run: bool) -> Result<Value> {
    let _lock = acquire_lock(Path::new(LOCK_PATH))?;
    let now = now_secs();
    let mut st = load_creator_state(home);
    roll_daily_quota(&mut st.auto_reply, now);

    if !st.auto_reply.enabled && !force {
        return Ok(json!({
            "skipped": true,
            "reason": "disabled",
            "auto_reply": st.auto_reply,
        }));
    }

    // Step 1: sync fresh comments directly from Pixel 5 local diting
    let sync_res = sync_comments(home, "", 30);
    if let Err(e) = sync_res {
        let err_msg = e.to_string();
        st = load_creator_state(home);
        roll_daily_quota(&mut st.auto_reply, now);
        st.auto_reply.last_run_at = now;
        st.auto_reply.last_error = err_msg.clone();
        st.auto_reply.last_summary = "巡检异常：同步评论失败".to_string();
        let alerted = maybe_alert_error(
            &mut st.auto_reply,
            now,
            "sync_failed",
            &format!(
                "【抖音助手告警】自动巡检拉取评论失败：{err_msg}\n请打开 Pixel 5「抖音助手 → 绑定号」检查登录状态。"
            ),
        );
        let _ = save_creator_state(home, &st);
        return Ok(json!({
            "ok": false,
            "error": err_msg,
            "alerted_wechat": alerted,
            "auto_reply": st.auto_reply,
        }));
    }

    // Reload fresh state & comment queue after sync
    st = load_creator_state(home);
    roll_daily_quota(&mut st.auto_reply, now);
    let author_nick = st.nickname.trim().to_ascii_lowercase();
    let queue = load_comment_queue(home);
    // Auto-ignore the author's own top-level/topic comments so Baize never replies to itself.
    let mut skipped_self = 0usize;
    for c in &queue {
        if c.status == "new"
            && !author_nick.is_empty()
            && c.user_name.trim().to_ascii_lowercase() == author_nick
        {
            if !dry_run {
                let _ = ignore_comment(home, &c.comment_id);
            }
            skipped_self += 1;
        }
    }
    let queue = if skipped_self > 0 && !dry_run {
        load_comment_queue(home)
    } else {
        queue
    };
    let new_comments: Vec<&CommentItem> = queue
        .iter()
        .filter(|c| {
            c.status == "new"
                && (author_nick.is_empty()
                    || c.user_name.trim().to_ascii_lowercase() != author_nick)
        })
        .take((st.auto_reply.max_per_run * 2).clamp(4, 12))
        .collect();

    if new_comments.is_empty() {
        st.auto_reply.last_run_at = now;
        st.auto_reply.last_error.clear();
        st.auto_reply.last_summary = format!(
            "巡检正常：无新评论（今日已发 {}/{}）",
            st.auto_reply.today_sent, st.auto_reply.daily_limit
        );
        save_creator_state(home, &st)?;
        return Ok(json!({
            "ok": true,
            "processed": 0,
            "sent": 0,
            "held": 0,
            "ignored": 0,
            "failed": 0,
            "dry_run": dry_run,
            "auto_reply": st.auto_reply,
        }));
    }

    // Step 2: ONE batched LLM triage + KB-grounded drafting call via local aginx-agent
    // Use a fresh per-run conv_id so past replies never few-shot-lock the LLM into one template.
    let kb = effective_brand_kb(home, &st);
    let prompt = build_triage_prompt(&st.reply_persona, &kb, &st.auto_reply.mode, &new_comments);
    let conv_id = format!("dy-auto-{now}");
    let llm_raw = ask_local_agent(&conv_id, &prompt)?;
    let decisions = parse_triage_json(&llm_raw)?;

    // Step 3: Apply deterministic guardrails & execute with anti-risk pacing
    let mut sent_this_run = 0usize;
    let mut held_items: Vec<(String, String, String, String)> = Vec::new();
    let mut sent_items: Vec<(String, String)> = Vec::new();
    let mut ignored_count = 0usize;
    let mut failed_count = 0usize;
    let mut breaker_err: Option<String> = None;
    let mut log_entries: Vec<AutoReplyLogEntry> = Vec::new();

    for c in &new_comments {
        let Some(dec) = decisions.iter().find(|d| d.comment_id.trim() == c.comment_id) else {
            continue;
        };
        let (safe_action, reason) = enforce_policy(&st.auto_reply.mode, &c.text, dec);
        let cat = if dec.category.trim().is_empty() {
            "互动".to_string()
        } else {
            dec.category.trim().to_string()
        };
        let reply_text = clean_human_reply(&dec.reply);

        match safe_action {
            SafeAction::Ignore => {
                if !dry_run {
                    let _ = ignore_comment(home, &c.comment_id);
                }
                ignored_count += 1;
                log_entries.push(AutoReplyLogEntry {
                    ts: now_secs(),
                    comment_id: c.comment_id.clone(),
                    user_name: c.user_name.clone(),
                    comment_text: c.text.clone(),
                    action: "ignored".into(),
                    category: "水评".into(),
                    reply: String::new(),
                    reason,
                });
            }
            SafeAction::Hold => {
                if !dry_run && !reply_text.is_empty() {
                    let _ = draft_comment_reply(home, &c.comment_id, &reply_text, &cat);
                }
                held_items.push((c.user_name.clone(), c.text.clone(), cat.clone(), reply_text.clone()));
                log_entries.push(AutoReplyLogEntry {
                    ts: now_secs(),
                    comment_id: c.comment_id.clone(),
                    user_name: c.user_name.clone(),
                    comment_text: c.text.clone(),
                    action: "hold".into(),
                    category: cat,
                    reply: reply_text,
                    reason,
                });
            }
            SafeAction::Send => {
                // Save draft first so even if quota/breaker stops sending, draft is preserved!
                if !dry_run {
                    let _ = draft_comment_reply(home, &c.comment_id, &reply_text, &cat);
                }
                if breaker_err.is_some()
                    || sent_this_run >= st.auto_reply.max_per_run
                    || st.auto_reply.today_sent >= st.auto_reply.daily_limit
                {
                    log_entries.push(AutoReplyLogEntry {
                        ts: now_secs(),
                        comment_id: c.comment_id.clone(),
                        user_name: c.user_name.clone(),
                        comment_text: c.text.clone(),
                        action: "quota_hold".into(),
                        category: cat,
                        reply: reply_text,
                        reason: if breaker_err.is_some() {
                            "熔断保护，暂存草稿".into()
                        } else {
                            "达单轮/每日上限，暂存草稿待下轮".into()
                        },
                    });
                    continue;
                }

                if !dry_run && sent_this_run > 0 {
                    // Human-like randomized pacing: 20–35 seconds between replies
                    let wait_s = jitter_secs(20, 35, sent_this_run as u64 + now);
                    thread::sleep(Duration::from_secs(wait_s));
                }

                if dry_run {
                    sent_this_run += 1;
                    sent_items.push((c.user_name.clone(), reply_text.clone()));
                    log_entries.push(AutoReplyLogEntry {
                        ts: now_secs(),
                        comment_id: c.comment_id.clone(),
                        user_name: c.user_name.clone(),
                        comment_text: c.text.clone(),
                        action: "sent".into(),
                        category: cat,
                        reply: reply_text,
                        reason: format!("dry-run 模拟发送（{reason}）"),
                    });
                } else {
                    match approve_and_send_comment(home, &c.comment_id, Some(&reply_text)) {
                        Ok(_) => {
                            sent_this_run += 1;
                            st = load_creator_state(home);
                            roll_daily_quota(&mut st.auto_reply, now_secs());
                            st.auto_reply.today_sent += 1;
                            let _ = save_creator_state(home, &st);
                            sent_items.push((c.user_name.clone(), reply_text.clone()));
                            log_entries.push(AutoReplyLogEntry {
                                ts: now_secs(),
                                comment_id: c.comment_id.clone(),
                                user_name: c.user_name.clone(),
                                comment_text: c.text.clone(),
                                action: "sent".into(),
                                category: cat,
                                reply: reply_text,
                                reason,
                            });
                        }
                        Err(e) => {
                            let emsg = e.to_string();
                            failed_count += 1;
                            log_entries.push(AutoReplyLogEntry {
                                ts: now_secs(),
                                comment_id: c.comment_id.clone(),
                                user_name: c.user_name.clone(),
                                comment_text: c.text.clone(),
                                action: "failed".into(),
                                category: cat,
                                reply: reply_text,
                                reason: emsg.clone(),
                            });
                            if emsg.contains("抖音提示")
                                || emsg.contains("频繁")
                                || emsg.contains("限制")
                                || emsg.contains("尚未登录")
                            {
                                breaker_err = Some(emsg);
                            }
                        }
                    }
                }
            }
        }
    }

    if !dry_run {
        append_auto_log(home, &log_entries);
    }

    // Step 4: Persist summary & send Jianmu WeChat alerts per user preference
    st = load_creator_state(home);
    roll_daily_quota(&mut st.auto_reply, now_secs());
    st.auto_reply.last_run_at = now_secs();
    st.auto_reply.last_summary = format!(
        "自动发 {} · 留审 {} · 忽略 {}{}（今日 {}/{}）",
        sent_this_run,
        held_items.len(),
        ignored_count,
        if failed_count > 0 {
            format!(" · 失败 {failed_count}")
        } else {
            String::new()
        },
        st.auto_reply.today_sent,
        st.auto_reply.daily_limit
    );
    st.auto_reply.last_error = breaker_err.clone().unwrap_or_default();

    let mut alerted = false;
    if !dry_run && st.auto_reply.notify != "off" {
        if let Some(ref berr) = breaker_err {
            alerted = maybe_alert_error(
                &mut st.auto_reply,
                now_secs(),
                "breaker",
                &format!(
                    "【抖音助手熔断提醒】自动回复触发风控或掉线：{berr}\n本轮已自动停发，剩余评论已存草稿。请到 Pixel 5「抖音助手」查看。"
                ),
            );
        } else if !held_items.is_empty() {
            let mut lines = vec![format!(
                "【抖音助手 · {} 条待审评论】白泽已拟好草稿，未自动发送：",
                held_items.len()
            )];
            for (u, txt, cat, rep) in held_items.iter().take(4) {
                let tclip: String = txt.chars().take(28).collect();
                let rclip: String = rep.chars().take(48).collect();
                lines.push(format!("- [{cat}] @{u}「{tclip}」\n  拟回：{rclip}"));
            }
            lines.push("请打开 Pixel 5「抖音助手 → 评论」审阅后一键发送。".into());
            alerted = send_wechat_notify(&lines.join("\n"));
        } else if st.auto_reply.notify == "always" && !sent_items.is_empty() {
            let mut lines = vec![format!(
                "【抖音助手自动回复简报】本轮已自动回复 {} 条（今日 {}/{}）：",
                sent_items.len(),
                st.auto_reply.today_sent,
                st.auto_reply.daily_limit
            )];
            for (u, rep) in sent_items.iter().take(5) {
                let rclip: String = rep.chars().take(44).collect();
                lines.push(format!("- @{u}：{rclip}"));
            }
            alerted = send_wechat_notify(&lines.join("\n"));
        }
    }

    if !dry_run {
        save_creator_state(home, &st)?;
    }

    Ok(json!({
        "ok": breaker_err.is_none(),
        "processed": new_comments.len(),
        "sent": sent_this_run,
        "held": held_items.len(),
        "ignored": ignored_count,
        "failed": failed_count,
        "dry_run": dry_run,
        "alerted_wechat": alerted,
        "auto_reply": st.auto_reply,
        "entries": log_entries,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_policy_enforces_hard_hold_on_coop_and_negative_even_if_llm_says_send() {
        let coop = TriageDecision {
            comment_id: "c1".into(),
            action: "send".into(),
            category: "提问".into(),
            reason: "正常".into(),
            reply: "欢迎加微信合作".into(),
        };
        let (act, why) = enforce_policy("smart", "老板接商务合作吗？多少钱？", &coop);
        assert_eq!(act, SafeAction::Hold);
        assert!(why.contains("敏感/合作词"));

        let neg = TriageDecision {
            comment_id: "c2".into(),
            action: "send".into(),
            category: "负面".into(),
            reason: "吐槽".into(),
            reply: "我们正在优化".into(),
        };
        let (act2, _) = enforce_policy("smart", "这玩意真垃圾", &neg);
        assert_eq!(act2, SafeAction::Hold);

        let tech_q = TriageDecision {
            comment_id: "c3".into(),
            action: "send".into(),
            category: "提问".into(),
            reason: "技术咨询".into(),
            reply: "已全量开源（Apache-2.0），GitHub 搜 yinnho/baize 就能看到！".into(),
        };
        let (act3, _) = enforce_policy("smart", "代码开源了吗？", &tech_q);
        assert_eq!(act3, SafeAction::Send);

        // draft_only mode NEVER auto-sends even for safe tech questions
        let (act4, _) = enforce_policy("draft_only", "代码开源了吗？", &tech_q);
        assert_eq!(act4, SafeAction::Hold);

        // water comments auto-ignore
        let spam = TriageDecision {
            comment_id: "c4".into(),
            action: "ignore".into(),
            category: "水评".into(),
            reason: "纯数字".into(),
            reply: "".into(),
        };
        let (act5, _) = enforce_policy("smart", "66666", &spam);
        assert_eq!(act5, SafeAction::Ignore);
    }

    #[test]
    fn triage_json_parser_handles_fenced_and_raw_arrays() {
        let fenced = "好的，结果如下：\n```json\n[{\"comment_id\":\"1\",\"action\":\"send\",\"category\":\"提问\",\"reason\":\"ok\",\"reply\":\"hi\"}]\n```";
        let arr = parse_triage_json(fenced).unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0].comment_id, "1");
        assert_eq!(arr[0].action, "send");

        assert!(parse_triage_json("not json at all").is_err());
    }

    #[test]
    fn cst_date_and_daily_quota_rollover_work() {
        // 2026-12-28 22:30:00 CST = 2026-12-28 14:30:00 UTC = 1798468200
        assert_eq!(cst_date_string(1_798_468_200), "2026-12-28");
        // 2026-12-29 00:10:00 CST = 2026-12-28 16:10:00 UTC = 1798474200
        assert_eq!(cst_date_string(1_798_474_200), "2026-12-29");

        let mut cfg = AutoReplyConfig::default();
        cfg.today_date = "2026-12-28".into();
        cfg.today_sent = 29;
        roll_daily_quota(&mut cfg, 1_798_474_200);
        assert_eq!(cfg.today_date, "2026-12-29");
        assert_eq!(cfg.today_sent, 0);
    }

    #[test]
    fn clean_human_reply_strips_ai_em_dashes_and_corner_quotes() {
        assert_eq!(
            clean_human_reply("  开了——『baize』和「diting」都开源了  "),
            "开了，baize和diting都开源了"
        );
        // Clean human text passes through untouched
        assert_eq!(
            clean_human_reply("开源了，github搜yinnho就能看到"),
            "开源了，github搜yinnho就能看到"
        );
        // Prompt enforces anti-AI-slop rules
        let sample = CommentItem {
            comment_id: "c9".into(),
            item_id: "v1".into(),
            video_title: "Rust手机".into(),
            user_name: "路人".into(),
            text: "是ARM吗？".into(),
            create_time: 0,
            digg_count: 0,
            reply_count: 0,
            replied_by_author: false,
            status: "pending".into(),
            category: String::new(),
            draft_reply: String::new(),
            sent_reply: String::new(),
            sent_at: 0,
            updated_at: 0,
        };
        let p = build_triage_prompt("口语简短", "事实", "smart", &[&sample]);
        assert!(p.contains("去 AI 味铁律"));
        assert!(p.contains("禁用一切 AI 标点"));
    }

    #[test]
    fn disabled_auto_run_skips_cleanly_without_network() {
        let dir = std::env::temp_dir().join(format!("baize-dy-auto-skip-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let cfg = set_auto_reply_config(&dir, Some(false), Some("smart"), Some(5), Some(30), Some("alert_only")).unwrap();
        assert!(!cfg.enabled);
        let res = run_auto_reply(&dir, false, false).unwrap();
        assert_eq!(res.get("skipped").and_then(|x| x.as_bool()), Some(true));
        let _ = fs::remove_dir_all(&dir);
    }
}
