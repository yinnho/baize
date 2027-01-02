//! Douyin Creator Account Takeover Engine — 100% On-Device via Local `diting` (`127.0.0.1:8089`).
//!
//! Runs directly on the device's own local `diting` browser engine (zero Chromium, zero remote cloud IP,
//! zero secrets leaving the phone!). Uses `diting`'s named persistent account store
//! (`account: "douyin_creator"`, `persistent: true`, `keepalive: true`) on the user's own Wi-Fi/5G IP.
//!
//! Safety-first local approval gates (`/home/dy/` mode `0600`):
//! - `/home/dy/creator.json`        — Cached account profile, session ID, reply persona, video titles
//! - `/home/dy/comment_queue.json`  — Synced comments + AI reply drafts (human-approved before send!)
//! - `/home/dy/publish_queue.json`  — Prepared video publish cards (default mode=`draft`, human-approved!)
//!
//! Living product knowledge base (`effective_brand_kb`):
//! Dynamically aggregates `/home/knowledge/brand-*.md` + `/home/research/brand/` (`notes.jsonl` & briefs)
//! + optional manual addendum in `/home/dy/creator.json`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::http::{http_get, http_post_json, http_request};
use crate::store::dy_root;

const DEFAULT_DITING_URL: &str = "http://127.0.0.1:8089";
const DITING_ACCOUNT_NAME: &str = "douyin_creator";
const MAX_UPLOAD_BYTES: u64 = 128 * 1024 * 1024;
const MAX_COMMENT_QUEUE: usize = 300;
const MAX_PUBLISH_QUEUE: usize = 40;
const MAX_SYNC_VIDEOS: usize = 5;
const VIDEO_LIST_REFRESH_SECS: u64 = 900;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn write_json_mode<T: Serialize>(path: &Path, val: &T, mode: u32) -> Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    static TMP_SEQ: AtomicU64 = AtomicU64::new(1);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("tmp.{}.{seq}", std::process::id()));
    let data = serde_json::to_vec_pretty(val)?;
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(mode);
    }
    let mut f = opts.open(&tmp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = f.set_permissions(fs::Permissions::from_mode(mode));
    }
    f.write_all(&data)?;
    let _ = f.sync_all();
    fs::rename(&tmp, path)?;
    Ok(())
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn diting_base_url() -> String {
    std::env::var("DITING_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_DITING_URL.to_string())
}

fn diting_post_at(base: &str, path: &str, payload: &Value, action: &str) -> Result<Value> {
    let url = format!("{base}{path}");
    let resp = http_post_json(&url, &[], payload)
        .with_context(|| format!("连接本机谛听（{url}）失败：{action}"))?;
    let body = resp.text();
    if resp.status >= 200 && resp.status < 300 {
        if body.trim().is_empty() {
            return Ok(json!({ "ok": true }));
        }
        return serde_json::from_str(&body).or_else(|_| Ok(json!({ "raw": body })));
    }
    if let Ok(v) = serde_json::from_str::<Value>(&body)
        && let Some(err) = v.get("error").and_then(|x| x.as_str())
    {
        bail!("{action}失败（谛听 HTTP {}）：{err}", resp.status);
    }
    let clip: String = body.chars().take(180).collect();
    bail!("{action}失败（谛听 HTTP {}）：{clip}", resp.status)
}

pub(crate) fn diting_post(path: &str, payload: &Value, action: &str) -> Result<Value> {
    diting_post_at(&diting_base_url(), path, payload, action)
}

fn diting_get_text_at(base: &str, path: &str, action: &str) -> Result<String> {
    let url = format!("{base}{path}");
    let resp = http_get(&url, &[], false)
        .with_context(|| format!("连接本机谛听（{url}）失败：{action}"))?;
    let body = resp.text();
    if resp.status >= 200 && resp.status < 300 {
        return Ok(body);
    }
    let clip: String = body.chars().take(180).collect();
    bail!("{action}失败（谛听 HTTP {}）：{clip}", resp.status)
}

fn diting_get_text(path: &str, action: &str) -> Result<String> {
    diting_get_text_at(&diting_base_url(), path, action)
}

fn diting_eval_str_at(base: &str, sid: &str, script: &str, timeout_ms: u64) -> Result<String> {
    let v = diting_post_at(
        base,
        &format!("/session/{sid}/eval"),
        &json!({ "script": script, "timeout_ms": timeout_ms }),
        "执行创作者页面脚本",
    )?;
    if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
        bail!("页面脚本执行失败：{err}");
    }
    match v.get("result") {
        Some(Value::String(s)) => Ok(s.clone()),
        Some(Value::Null) | None => Ok(String::new()),
        Some(other) => Ok(other.to_string()),
    }
}

fn diting_eval_str(sid: &str, script: &str, timeout_ms: u64) -> Result<String> {
    diting_eval_str_at(&diting_base_url(), sid, script, timeout_ms)
}

fn diting_eval_json_at(base: &str, sid: &str, script: &str, timeout_ms: u64) -> Result<Value> {
    let raw = diting_eval_str_at(base, sid, script, timeout_ms)?;
    if raw.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(&raw).with_context(|| {
        let clip: String = raw.chars().take(160).collect();
        format!("解析创作者页面 JSON 失败：{clip}")
    })
}

pub(crate) fn diting_eval_json(sid: &str, script: &str, timeout_ms: u64) -> Result<Value> {
    diting_eval_json_at(&diting_base_url(), sid, script, timeout_ms)
}

pub(crate) fn diting_navigate(sid: &str, url: &str) -> Result<()> {
    let _ = diting_post(
        &format!("/session/{sid}/navigate"),
        &json!({ "url": url, "wait_until": "networkidle2" }),
        "跳转创作者中心页面",
    )?;
    Ok(())
}

fn prune_orphan_creator_sessions(keep_sid: &str) {
    let Ok(raw) = diting_get_text("/sessions", "列举本机谛听会话") else {
        return;
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return;
    };
    let Some(arr) = v.get("sessions").and_then(|x| x.as_array()) else {
        return;
    };
    for s in arr {
        let sid = s.get("session_id").and_then(|x| x.as_str()).unwrap_or("");
        let url = s.get("url").and_then(|x| x.as_str()).unwrap_or("");
        if !sid.is_empty() && sid != keep_sid && url.contains("creator.douyin.com") {
            let _ = diting_post(&format!("/session/{sid}/close"), &json!({}), "清理孤儿创作者会话");
        }
    }
}

pub(crate) fn ensure_diting_session(home: &Path, force_new: bool, initial_url: &str) -> Result<String> {
    let mut st = load_creator_state(home);
    let old_sid = st.diting_session_id.trim().to_string();
    if !force_new && !old_sid.is_empty() {
        if let Ok(cur_url) = diting_eval_str(&old_sid, "location.href", 4000)
            && cur_url.contains("creator.douyin.com")
        {
            prune_orphan_creator_sessions(&old_sid);
            return Ok(old_sid);
        }
    }
    if !old_sid.is_empty() {
        let _ = diting_post(&format!("/session/{old_sid}/close"), &json!({}), "关闭旧会话");
    }
    prune_orphan_creator_sessions("");

    let created = diting_post(
        "/session/create",
        &json!({
            "url": initial_url,
            "account": DITING_ACCOUNT_NAME,
            "persistent": true,
            "keepalive": false,
            "ttl_secs": 300,
            "use_proxy": false,
            "width": 1440,
            "height": 960
        }),
        "启动本机谛听创作者会话",
    )?;
    let sid = created
        .get("session_id")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if sid.is_empty() {
        bail!("本机谛听未返回 session_id");
    }
    st.diting_session_id = sid.clone();
    let _ = save_creator_state(home, &st);
    thread::sleep(Duration::from_secs(2));
    Ok(sid)
}

/* ========================== PERSISTENT STORAGE ========================== */

pub fn creator_state_path(home: &Path) -> PathBuf {
    dy_root(home).join("creator.json")
}

pub fn comment_queue_path(home: &Path) -> PathBuf {
    dy_root(home).join("comment_queue.json")
}

pub fn publish_queue_path(home: &Path) -> PathBuf {
    dy_root(home).join("publish_queue.json")
}

fn default_reply_persona() -> String {
    "像平时刷抖音随手打字回网友：口语、随和、实在，就是一个真正在写代码的普通程序员。回复尽量短（一般 8–40 字，一句话说清就停，复杂技术问题最多两短句，不超过 70 字）；对方问啥答啥，不背说明书、不主动堆跑分参数，没问开源就别硬塞 GitHub 链接。严禁 AI 味：禁用破折号「——」、禁用书名号外花哨引号、禁用冒号列清单、禁用「不是X而是Y」对仗金句、禁用「方向反了/这题我想得很清楚/刻在基因里/主打一个/欢迎蹲后续/欢迎打假」这类腔调。技术事实必须以知识库为准，不瞎编。".to_string()
}

fn default_brand_kb() -> String {
    concat!(
        "【账号身份】抖音号 @AginxOS（aginx），核心开源作品为两大纯 Rust 项目：\n",
        "1. baize（白泽，v0.1.15）：纯 Rust 打造的 Agent 原生个人手机操作系统（零 Chromium、零 Electron），已在 Pixel 5 / 一加 6 / 小米 8 / Panther X2 真机在役。\n",
        "   - 开源与升级：已全部开源（Apache-2.0），GitHub 搜 yinnho/baize；支持 21+ 款主线旧机免编译刷机，老用户进设置国内直连一键热更，不丢 /home 记忆。\n",
        "   - 四大基座：白泽（内核与本地记忆）、谛听（纯 Rust + V8 15.8 微应用与 GPU 渲染引擎）、建木（微信/抖音 1v1 沙箱代聊/企微/飞书/钉钉/短信邮件/agent:// 商号七渠道中枢）、太虚（应用商店 7 KB 按需安装的纯 64 位极简安卓运行空间）。\n",
        "   - 「太虚」安卓兼容：默认零镜像零后台不打扰纯净党；需要时在应用商店秒装太虚，国内 DupHub 直连拉取约 410 MB 精简空间，7 秒启动、一键冻结 0 耗电、随时卸载；微信与本地 APK 装完直接变白泽桌面图标（零套娃桌面），无缝调用深浅色自适应白泽拼音键盘，微信消息可实时接入建木并让白泽总结群消息。\n",
        "   - 通信、影音与 AI：4G/VoLTE 与 AI 实时接听、短信验证码转发、V4L2 4K 硬解追剧、60 帧 3D 游戏、直跑 Claude Code / Codex / Grok，BYOK 零预置密钥。\n",
        "2. diting（谛听浏览器，v0.22.0）：单二进制纯 Rust 打造的 AI Agent 信息引擎与无头浏览器（V8 15.8 + BoringSSL，零 Chromium/Docker/Node）。\n",
        "   - 开源与实测：Apache-2.0 开源（github.com/yinnho/diting，官网 diting.aginx.net）；W3C WebDriver BiDi 97.6% 全球第 1；WebMainBench 独立第三方 WebStone 67.53（#1，快 Chromium 14.2×），v0.22.0 自测 81.82；冷启 7.1 MB、10 标签 56.2 MB、Agent 省 92% Token。\n",
        "【红线】严禁说“还没开源/准备开源/不能装安卓 App 或微信/劫持破解微信”；严禁混淆 WebStone 独立榜（67.53）与 v0.22.0 自测分（81.82），不确定细节时坦诚说明。"
    )
    .to_string()
}

fn default_publish_mode() -> String {
    "draft".to_string()
}

fn default_auto_mode() -> String {
    "smart".to_string()
}

fn default_max_per_run() -> usize {
    5
}

fn default_daily_limit() -> usize {
    30
}

fn default_notify_mode() -> String {
    "alert_only".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoReplyConfig {
    #[serde(default)]
    pub enabled: bool,
    /// `smart` (default) | `all` | `draft_only`
    #[serde(default = "default_auto_mode")]
    pub mode: String,
    #[serde(default = "default_max_per_run")]
    pub max_per_run: usize,
    #[serde(default = "default_daily_limit")]
    pub daily_limit: usize,
    /// `alert_only` (default) | `always` | `off`
    #[serde(default = "default_notify_mode")]
    pub notify: String,
    #[serde(default)]
    pub today_date: String,
    #[serde(default)]
    pub today_sent: usize,
    #[serde(default)]
    pub last_run_at: u64,
    #[serde(default)]
    pub last_summary: String,
    #[serde(default)]
    pub last_error: String,
    #[serde(default)]
    pub last_alert_key: String,
    #[serde(default)]
    pub last_alert_at: u64,
}

impl Default for AutoReplyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: default_auto_mode(),
            max_per_run: default_max_per_run(),
            daily_limit: default_daily_limit(),
            notify: default_notify_mode(),
            today_date: String::new(),
            today_sent: 0,
            last_run_at: 0,
            last_summary: String::new(),
            last_error: String::new(),
            last_alert_key: String::new(),
            last_alert_at: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatorState {
    #[serde(default)]
    pub logged_in: bool,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub nickname: String,
    #[serde(default)]
    pub douyin_id: String,
    #[serde(default)]
    pub avatar: String,
    #[serde(default)]
    pub follower_count: u64,
    #[serde(default)]
    pub following_count: u64,
    #[serde(default)]
    pub aweme_count: u64,
    #[serde(default)]
    pub total_favorited: u64,
    #[serde(default)]
    pub signature: String,
    #[serde(default)]
    pub last_synced_at: u64,
    #[serde(default)]
    pub last_videos_synced_at: u64,
    #[serde(default)]
    pub diting_session_id: String,
    #[serde(default = "default_reply_persona")]
    pub reply_persona: String,
    #[serde(default = "default_brand_kb")]
    pub brand_kb: String,
    #[serde(default)]
    pub video_titles: BTreeMap<String, String>,
    #[serde(default = "default_publish_mode")]
    pub default_publish_mode: String,
    #[serde(default)]
    pub auto_reply: AutoReplyConfig,
}

impl Default for CreatorState {
    fn default() -> Self {
        Self {
            logged_in: false,
            state: "unbound".to_string(),
            nickname: String::new(),
            douyin_id: String::new(),
            avatar: String::new(),
            follower_count: 0,
            following_count: 0,
            aweme_count: 0,
            total_favorited: 0,
            signature: String::new(),
            last_synced_at: 0,
            last_videos_synced_at: 0,
            diting_session_id: String::new(),
            reply_persona: default_reply_persona(),
            brand_kb: default_brand_kb(),
            video_titles: BTreeMap::new(),
            default_publish_mode: default_publish_mode(),
            auto_reply: AutoReplyConfig::default(),
        }
    }
}

/// Dynamically assemble the living brand/product knowledge base from:
/// 1. `/home/knowledge/brand-*.md` (canonical verified facts, updated by heartbeat/research)
/// 2. `/home/research/brand/` (`notes.jsonl` written by `aginx-agent research` and any `.md` briefs)
/// 3. Optional manual addendum in `/home/dy/creator.json` (`brand_kb`)
/// Falls back to `default_brand_kb()` only if none of the above exist yet.
pub fn effective_brand_kb(home: &Path, st: &CreatorState) -> String {
    let mut sections: Vec<String> = Vec::new();

    let kdir = home.join("knowledge");
    if let Ok(rd) = fs::read_dir(&kdir) {
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|s| s.to_str())
                    .map(|n| n.starts_with("brand-") && n.ends_with(".md"))
                    .unwrap_or(false)
            })
            .collect();
        files.sort();
        for f in files.into_iter().take(4) {
            if let Ok(raw) = fs::read_to_string(&f) {
                let body = if let Some(rest) = raw.strip_prefix("---") {
                    rest.find("\n---")
                        .map(|i| rest[i + 4..].trim())
                        .unwrap_or(raw.trim())
                } else {
                    raw.trim()
                };
                if !body.is_empty() {
                    sections.push(body.to_string());
                }
            }
        }
    }

    let rdir = home.join("research").join("brand");
    for fname in ["brief.md", "latest.md"] {
        let p = rdir.join(fname);
        if let Ok(raw) = fs::read_to_string(&p)
            && !raw.trim().is_empty()
        {
            sections.push(format!("【Research 最新进展】\n{}", raw.trim()));
        }
    }
    let notes_path = rdir.join("notes.jsonl");
    if let Ok(raw) = fs::read_to_string(&notes_path) {
        let mut notes: Vec<String> = Vec::new();
        for line in raw.lines().rev().take(5) {
            if let Ok(v) = serde_json::from_str::<Value>(line) {
                let q = v.get("question").and_then(|x| x.as_str()).unwrap_or("").trim();
                let s = v.get("summary").and_then(|x| x.as_str()).unwrap_or("").trim();
                if !s.is_empty() {
                    let clip: String = s.chars().take(360).collect();
                    notes.push(format!("- {q}：{clip}"));
                }
            }
        }
        if !notes.is_empty() {
            sections.push(format!("【Research 笔记】\n{}", notes.join("\n")));
        }
    }

    let custom = st.brand_kb.trim();
    if sections.is_empty() {
        return if custom.is_empty() {
            default_brand_kb()
        } else {
            custom.to_string()
        };
    }
    if !custom.is_empty() && custom != default_brand_kb().trim() {
        sections.push(format!("【主理人补充口径】\n{custom}"));
    }

    let joined = sections.join("\n\n");
    joined.chars().take(5600).collect()
}

pub fn load_creator_state(home: &Path) -> CreatorState {
    fs::read_to_string(creator_state_path(home))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_creator_state(home: &Path, st: &CreatorState) -> Result<()> {
    write_json_mode(&creator_state_path(home), st, 0o600)
}

fn apply_account_json(st: &mut CreatorState, v: &Value) {
    st.logged_in = v.get("logged_in").and_then(|x| x.as_bool()).unwrap_or(false);
    if let Some(s) = v.get("state").and_then(|x| x.as_str()) {
        st.state = s.to_string();
    }
    if let Some(acc) = v.get("account").and_then(|x| x.as_object()) {
        if let Some(n) = acc.get("nickname").and_then(|x| x.as_str())
            && !n.is_empty()
        {
            st.nickname = n.to_string();
        }
        if let Some(id) = acc.get("douyin_id").and_then(|x| x.as_str())
            && !id.is_empty()
        {
            st.douyin_id = id.to_string();
        }
        if let Some(av) = acc.get("avatar").and_then(|x| x.as_str())
            && !av.is_empty()
        {
            st.avatar = av.to_string();
        }
        if let Some(f) = acc.get("follower_count").and_then(|x| x.as_u64()) {
            st.follower_count = f;
        }
        if let Some(f) = acc.get("following_count").and_then(|x| x.as_u64()) {
            st.following_count = f;
        }
        if let Some(f) = acc.get("aweme_count").and_then(|x| x.as_u64()) {
            st.aweme_count = f;
        }
        if let Some(f) = acc.get("total_favorited").and_then(|x| x.as_u64()) {
            st.total_favorited = f;
        }
        if let Some(sig) = acc.get("signature").and_then(|x| x.as_str()) {
            st.signature = sig.to_string();
        }
    }
    st.last_synced_at = now_secs();
}

/* ========================== COMMENT GUARD QUEUE ========================== */

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommentItem {
    pub comment_id: String,
    #[serde(default)]
    pub item_id: String,
    #[serde(default)]
    pub video_title: String,
    pub user_name: String,
    pub text: String,
    #[serde(default)]
    pub create_time: u64,
    #[serde(default)]
    pub digg_count: u64,
    #[serde(default)]
    pub reply_count: u64,
    #[serde(default)]
    pub replied_by_author: bool,
    /// `new` | `drafted` | `sent` | `ignored`
    #[serde(default = "default_comment_status")]
    pub status: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub draft_reply: String,
    #[serde(default)]
    pub sent_reply: String,
    #[serde(default)]
    pub sent_at: u64,
    #[serde(default)]
    pub updated_at: u64,
}

fn default_comment_status() -> String {
    "new".to_string()
}

pub fn load_comment_queue(home: &Path) -> Vec<CommentItem> {
    fs::read_to_string(comment_queue_path(home))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_comment_queue(home: &Path, items: &[CommentItem]) -> Result<()> {
    let mut clipped: Vec<CommentItem> = items.to_vec();
    clipped.sort_by_key(|c| std::cmp::Reverse(c.create_time.max(c.updated_at)));
    clipped.truncate(MAX_COMMENT_QUEUE);
    write_json_mode(&comment_queue_path(home), &clipped, 0o600)
}

/* ========================== PUBLISH DRAFT QUEUE ========================== */

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishTask {
    pub id: String,
    pub video_path: String,
    #[serde(default)]
    pub file_size_bytes: u64,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub hashtags: Vec<String>,
    /// `draft` (default, safest!) | `publish`
    #[serde(default = "default_publish_mode")]
    pub mode: String,
    /// `pending` | `submitted` | `failed` | `cancelled`
    #[serde(default = "default_publish_status")]
    pub status: String,
    #[serde(default)]
    pub result_note: String,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub submitted_at: u64,
}

fn default_publish_status() -> String {
    "pending".to_string()
}

pub fn load_publish_queue(home: &Path) -> Vec<PublishTask> {
    fs::read_to_string(publish_queue_path(home))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_publish_queue(home: &Path, items: &[PublishTask]) -> Result<()> {
    let mut clipped = items.to_vec();
    clipped.sort_by_key(|p| std::cmp::Reverse(p.created_at));
    clipped.truncate(MAX_PUBLISH_QUEUE);
    write_json_mode(&publish_queue_path(home), &clipped, 0o600)
}

/// Jail check: video to publish MUST be a real `.mp4`/`.mov` file inside `/home/files/` or `/home/chat/`.
pub fn validate_local_video_path(home: &Path, raw_path: &str) -> Result<(PathBuf, u64)> {
    let clean = raw_path.trim();
    if clean.is_empty() {
        bail!("请先选择一个本机 MP4 视频文件");
    }
    let p = PathBuf::from(clean);
    let canon = fs::canonicalize(&p).with_context(|| format!("找不到视频文件：{clean}"))?;
    let ext = canon
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !matches!(ext.as_str(), "mp4" | "mov" | "m4v") {
        bail!("仅支持上传 .mp4 / .mov 视频文件：{clean}");
    }
    let allowed_roots = [
        baize_common::jianmu::files_dir(home),
        home.join("chat"),
        home.join("media"),
    ];
    let in_jail = allowed_roots.iter().any(|root| {
        fs::canonicalize(root)
            .map(|r| canon.starts_with(&r))
            .unwrap_or(false)
    });
    if !in_jail {
        bail!("安全拦截：只能从 /home/files 或 /home/chat 选择待发布视频");
    }
    let meta = fs::metadata(&canon)?;
    if !meta.is_file() || meta.len() == 0 {
        bail!("视频文件为空或不可读：{clean}");
    }
    if meta.len() > MAX_UPLOAD_BYTES {
        bail!(
            "视频文件超过上限（{:.1} MB > 128 MB）",
            meta.len() as f64 / (1024.0 * 1024.0)
        );
    }
    Ok((canon, meta.len()))
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalVideoEntry {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_at: u64,
    pub source: String,
}

fn collect_videos_in(dir: &Path, source: &str, depth: usize, out: &mut Vec<LocalVideoEntry>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() && depth > 0 {
            collect_videos_in(&p, source, depth - 1, out);
            continue;
        }
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "mp4" | "mov") {
            continue;
        }
        if let Ok(meta) = fs::metadata(&p)
            && meta.is_file()
            && meta.len() > 0
        {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            out.push(LocalVideoEntry {
                name,
                path: p.to_string_lossy().to_string(),
                size_bytes: meta.len(),
                modified_at: mtime,
                source: source.to_string(),
            });
        }
    }
}

pub fn list_local_videos(home: &Path) -> Vec<LocalVideoEntry> {
    let mut out = Vec::new();
    let files = baize_common::jianmu::files_dir(home);
    collect_videos_in(&files.join("douyin").join("videos"), "抖音素材", 1, &mut out);
    collect_videos_in(&files, "文件库", 1, &mut out);
    collect_videos_in(&home.join("chat"), "聊天视频", 2, &mut out);
    let mut seen = std::collections::HashSet::new();
    out.retain(|v| seen.insert(v.path.clone()));
    out.sort_by_key(|v| std::cmp::Reverse(v.modified_at));
    out.truncate(30);
    out
}

/* ========================== LOCAL DITING SESSION HELPERS ========================== */

fn probe_diting_login(sid: &str) -> Result<Value> {
    let script = r#"(async function() {
      const url = location.href;
      const txt = (document.body && document.body.innerText) ? document.body.innerText : "";
      const has2faChoice = txt.includes("身份验证") && txt.includes("接收短信验证码");
      const has2faSms = txt.includes("接收短信验证码") && (txt.includes("短信已发送至") || !!document.querySelector("input.input-lrnhMm"));
      const isScanned = txt.includes("需在手机上进行确认") || txt.includes("扫描成功") || txt.includes("请在手机上确认");
      const isExpired = txt.includes("二维码失效") || txt.includes("二维码已过期");
      const phoneMatch = txt.match(/1\d{2}\*+\d{2}/);
      const phoneMask = phoneMatch ? phoneMatch[0] : "";
      let user = null;
      let netErr = "";
      if (!has2faChoice && !has2faSms && url.includes("creator.douyin.com")) {
        try {
          const r = await fetch("/web/api/media/user/info/?device_platform=web", {credentials: "include"});
          if (r.ok) {
            const j = await r.json();
            const u = j.user || (j.data && (j.data.user || j.data.user_info)) || j.user_info;
            if ((j.status_code === 0 || j.status_code === undefined) && u && (u.nickname || u.unique_id || u.short_id || u.uid)) {
              user = {
                nickname: u.nickname || "",
                douyin_id: u.unique_id || u.short_id || String(u.uid || ""),
                avatar: (u.avatar_thumb && u.avatar_thumb.url_list && u.avatar_thumb.url_list[0])
                        || (u.avatar_larger && u.avatar_larger.url_list && u.avatar_larger.url_list[0])
                        || u.avatar || "",
                follower_count: Number(u.follower_count || u.mplatform_followers_count || 0),
                following_count: Number(u.following_count || 0),
                aweme_count: Number(u.aweme_count || 0),
                total_favorited: Number(u.total_favorited || 0),
                signature: u.signature || ""
              };
            }
          } else if (r.status >= 500) {
            netErr = "HTTP " + r.status;
          }
        } catch (e) {
          netErr = String(e || "network error").slice(0, 120);
        }
      }
      const loggedIn = user !== null;
      const state = loggedIn ? "logged_in" : (has2faSms ? "verify_sms" : (has2faChoice ? "verify_2fa" : (isScanned ? "scanned" : (isExpired ? "expired" : "waiting"))));
      return JSON.stringify({
        ok: true,
        logged_in: loggedIn,
        state: state,
        network_error: netErr,
        account: user || {},
        phone_mask: phoneMask,
        url: url
      });
    })()"#;
    diting_eval_json(sid, script, 15_000)
}

fn require_logged_in_session(home: &Path) -> Result<String> {
    let sid = ensure_diting_session(home, false, "https://creator.douyin.com/creator-micro/home")?;
    let probe = probe_diting_login(&sid)?;
    if probe.get("logged_in").and_then(|x| x.as_bool()) == Some(true) {
        let mut st = load_creator_state(home);
        apply_account_json(&mut st, &probe);
        let _ = save_creator_state(home, &st);
        return Ok(sid);
    }
    if let Some(ne) = probe
        .get("network_error")
        .and_then(|x| x.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        bail!("抖音创作者接口网络暂时异常（{ne}），稍后自动重试");
    }
    bail!("本机谛听尚未登录抖音创作者中心，请先在「绑定号」扫码绑定")
}

fn extract_snapshot_ref_from_line(line: &str) -> Option<String> {
    let pos = line.find("[ref=")?;
    let rest = &line[pos + 5..];
    let end = rest.find(']')?;
    let r = rest[..end].trim();
    if r.is_empty() { None } else { Some(r.to_string()) }
}

fn extract_snapshot_login_ref(snapshot: &str) -> Option<String> {
    for target in ["登录后使用便捷的互动管理", "登录后使用高效的内容管理", "登录并使用", "登录"] {
        for line in snapshot.lines() {
            if line.contains(target)
                && let Some(r) = extract_snapshot_ref_from_line(line)
            {
                return Some(r);
            }
        }
    }
    None
}

/// Find the video title textbox ref in a `diting /snapshot?format=text` dump.
/// Explicitly excludes paid-video secondary title fields ("付费").
fn extract_snapshot_title_ref(snapshot: &str) -> Option<String> {
    for kw in ["填写作品标题", "作品标题", "标题"] {
        for line in snapshot.lines() {
            let t = line.trim();
            if !t.contains("textbox") || t.contains("付费") {
                continue;
            }
            if t.contains(kw)
                && let Some(r) = extract_snapshot_ref_from_line(t)
            {
                return Some(r);
            }
        }
    }
    None
}

/// Find a button ref by exact quoted accessible name (`button "<label>" [ref=eN]`),
/// so `"发布"` never accidentally matches `"作品发布"` or `"立即发布"`.
fn extract_snapshot_button_ref(snapshot: &str, exact_labels: &[&str]) -> Option<(String, String)> {
    for lbl in exact_labels {
        let needle = format!("button \"{lbl}\"");
        for line in snapshot.lines() {
            let t = line.trim();
            if t.contains(&needle)
                && let Some(r) = extract_snapshot_ref_from_line(t)
            {
                return Some((r, (*lbl).to_string()));
            }
        }
    }
    None
}

fn publish_pause_ms(ms: u64) {
    #[cfg(test)]
    let _ = ms;
    #[cfg(not(test))]
    thread::sleep(Duration::from_millis(ms));
}

/* ========================== LIVE CREATOR OPERATIONS (LOCAL DITING) ========================== */

pub fn creator_status(home: &Path) -> Result<CreatorState> {
    let _tab_lock = crate::dm::acquire_creator_tab_lock(home, Duration::from_secs(20))?;
    let sid = ensure_diting_session(home, false, "https://creator.douyin.com/creator-micro/home")?;
    let v = probe_diting_login(&sid)?;
    let mut st = load_creator_state(home);
    st.diting_session_id = sid;
    apply_account_json(&mut st, &v);
    save_creator_state(home, &st)?;
    Ok(st)
}

pub fn creator_qr(home: &Path, force_refresh: bool) -> Result<Value> {
    let _tab_lock = crate::dm::acquire_creator_tab_lock(home, Duration::from_secs(20))?;
    let sid = ensure_diting_session(
        home,
        force_refresh,
        "https://creator.douyin.com/creator-micro/home",
    )?;
    // Always probe first — even with force_refresh=true, if the named persistent account
    // is already logged in on creator.douyin.com, there is no login modal / QR to capture.
    let probe = probe_diting_login(&sid)?;
    if probe.get("logged_in").and_then(|x| x.as_bool()) == Some(true) {
        let mut st = load_creator_state(home);
        st.diting_session_id = sid;
        apply_account_json(&mut st, &probe);
        let _ = save_creator_state(home, &st);
        return Ok(probe);
    }

    // Open login modal via diting snapshot + native /click if not visible yet
    let has_modal = diting_eval_str(
        &sid,
        "(document.body && (document.body.innerText||'').includes('扫码登录')) ? '1' : '0'",
        5000,
    )
    .unwrap_or_default();
    if has_modal.trim() != "1" {
        let snap = diting_get_text(
            &format!("/session/{sid}/snapshot?format=text"),
            "读取创作者页元素快照",
        )?;
        if let Some(r) = extract_snapshot_login_ref(&snap) {
            let _ = diting_post(
                &format!("/session/{sid}/click"),
                &json!({ "ref": r }),
                "点击打开创作者登录弹窗",
            );
        }
    }

    // If expired QR is shown, click refresh inside modal
    let _ = diting_eval_str(
        &sid,
        r#"(function(){
          const el = Array.from(document.querySelectorAll("*")).find(
            e => e.children.length <= 2 && (e.innerText || "").includes("点击刷新")
          );
          if (el) el.click();
          return "ok";
        })()"#,
        4000,
    );

    // Wait up to 14s for Douyin login SDK to render the 512x512 data:image/png QR image
    let _ = diting_post(
        &format!("/session/{sid}/wait"),
        &json!({
            "predicate": "(() => { const img = document.querySelector('img[aria-label=\"二维码\"]') || Array.from(document.querySelectorAll('img')).find(i => (i.getAttribute('aria-label')||'').includes('二维码')); return !!(img && (img.src||'').startsWith('data:image/png;base64,') && img.src.length > 500); })()",
            "timeout_ms": 14000
        }),
        "等待创作者二维码渲染",
    );

    // Check if login already completed automatically
    let probe = probe_diting_login(&sid)?;
    if probe.get("logged_in").and_then(|x| x.as_bool()) == Some(true) {
        let mut st = load_creator_state(home);
        st.diting_session_id = sid;
        apply_account_json(&mut st, &probe);
        let _ = save_creator_state(home, &st);
        return Ok(probe);
    }

    let data_url = diting_eval_str(
        &sid,
        r#"(function(){
          const img = document.querySelector('img[aria-label="二维码"]') ||
            Array.from(document.querySelectorAll('img')).find(i => (i.getAttribute('aria-label')||'').includes('二维码'));
          return img ? (img.src || "") : "";
        })()"#,
        5000,
    )?;
    let b64 = data_url
        .split_once(',')
        .map(|(_, b)| b.trim())
        .unwrap_or("");
    if b64.len() < 300 {
        bail!("本机谛听暂未加载出抖音登录二维码（请确认本机谛听已升级至 0.22.0+ 且网络通畅）");
    }

    Ok(json!({
        "ok": true,
        "logged_in": false,
        "state": "waiting",
        "qr_png_base64": b64,
        "expires_in_secs": 180,
        "tip": "请打开主手机「抖音 App」→ 左上角扫一扫确认登录（本机谛听直连，同网段 IP 防风控）",
    }))
}

pub fn creator_poll(home: &Path) -> Result<Value> {
    let sid = ensure_diting_session(home, false, "https://creator.douyin.com/creator-micro/home")?;
    let v = probe_diting_login(&sid)?;
    if v.get("logged_in").and_then(|x| x.as_bool()) == Some(true) {
        let mut st = load_creator_state(home);
        st.diting_session_id = sid;
        apply_account_json(&mut st, &v);
        save_creator_state(home, &st)?;
    }
    Ok(v)
}

pub fn creator_2fa_sms(home: &Path) -> Result<Value> {
    let sid = ensure_diting_session(home, false, "https://creator.douyin.com/creator-micro/home")?;
    let res = diting_eval_json(
        &sid,
        r#"(function(){
          function findText(root, target) {
            for (const el of root.querySelectorAll("*")) {
              if (el.children.length <= 2 && (el.innerText || "").trim() === target) return el;
              if (el.shadowRoot) { const h = findText(el.shadowRoot, target); if (h) return h; }
            }
            return null;
          }
          const smsOpt = findText(document, "接收短信验证码");
          const resend = findText(document, "重新发送") || findText(document, "获取验证码");
          const hasInput = !!document.querySelector("input.input-lrnhMm");
          if (hasInput && resend) { resend.click(); return JSON.stringify({clicked: "重新发送"}); }
          if (smsOpt && !hasInput) { smsOpt.click(); return JSON.stringify({clicked: "接收短信验证码"}); }
          return JSON.stringify({clicked: hasInput ? "already_sent" : ""});
        })()"#,
        8000,
    )?;
    if res.get("clicked").and_then(|x| x.as_str()).unwrap_or("").is_empty() {
        bail!("当前未检测到抖音身份验证弹窗，请先扫码登录");
    }
    thread::sleep(Duration::from_millis(2200));
    probe_diting_login(&sid)
}

pub fn creator_2fa_verify(home: &Path, code: &str) -> Result<Value> {
    let clean = code.trim();
    if clean.len() < 4 || clean.len() > 8 || !clean.bytes().all(|b| b.is_ascii_digit()) {
        bail!("请输入 4–8 位数字短信验证码");
    }
    let sid = ensure_diting_session(home, false, "https://creator.douyin.com/creator-micro/home")?;
    let code_js = serde_json::to_string(clean)?;
    let fill = diting_eval_json(
        &sid,
        &format!(
            r#"(function(){{
              const inp = document.querySelector("input.input-lrnhMm") ||
                          Array.from(document.querySelectorAll("input[placeholder*='验证码']")).pop();
              if (!inp) return JSON.stringify({{ok: false, err: "未找到二次验证短信输入框"}});
              inp.focus();
              const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set;
              setter.call(inp, {code_js});
              inp.dispatchEvent(new Event("input", {{bubbles: true}}));
              inp.dispatchEvent(new Event("change", {{bubbles: true}}));
              const btn = document.querySelector("[class*=uc_verification_component_btn][class*=primary]") ||
                          document.querySelector("[class*=uc_verification_component_btn]") ||
                          Array.from(document.querySelectorAll("div, button")).find(e => e.children.length === 0 && (e.innerText || "").trim() === "验证");
              if (btn) btn.click();
              return JSON.stringify({{ok: true, clicked: !!btn}});
            }})()"#
        ),
        8000,
    )?;
    if fill.get("ok").and_then(|x| x.as_bool()) != Some(true) {
        let msg = fill.get("err").and_then(|x| x.as_str()).unwrap_or("填码失败");
        bail!("{msg}");
    }
    for _ in 0..8 {
        thread::sleep(Duration::from_secs(1));
        if let Ok(v) = probe_diting_login(&sid)
            && v.get("logged_in").and_then(|x| x.as_bool()) == Some(true)
        {
            let mut st = load_creator_state(home);
            st.diting_session_id = sid;
            apply_account_json(&mut st, &v);
            save_creator_state(home, &st)?;
            return Ok(v);
        }
    }
    probe_diting_login(&sid)
}

pub fn creator_logout(home: &Path) -> Result<CreatorState> {
    let prev = load_creator_state(home);
    if !prev.diting_session_id.trim().is_empty() {
        let _ = diting_post(
            &format!("/session/{}/close", prev.diting_session_id.trim()),
            &json!({}),
            "关闭创作者会话",
        );
    }
    let del_url = format!("{}/accounts/{DITING_ACCOUNT_NAME}", diting_base_url());
    let _ = http_request("DELETE", &del_url, &[], &[], false);

    let mut kept_auto = prev.auto_reply;
    kept_auto.enabled = false;
    let st = CreatorState {
        reply_persona: prev.reply_persona,
        brand_kb: prev.brand_kb,
        default_publish_mode: prev.default_publish_mode,
        auto_reply: kept_auto,
        ..CreatorState::default()
    };
    save_creator_state(home, &st)?;
    Ok(st)
}

pub fn creator_set_persona(home: &Path, persona: &str) -> Result<CreatorState> {
    let clean = persona.trim();
    if clean.is_empty() || clean.chars().count() > 400 {
        bail!("回复口吻人设长度需在 1–400 字之间");
    }
    let mut st = load_creator_state(home);
    st.reply_persona = clean.to_string();
    save_creator_state(home, &st)?;
    Ok(st)
}

pub fn creator_set_brand_kb(home: &Path, kb: &str) -> Result<CreatorState> {
    let clean = kb.trim();
    if clean.is_empty() || clean.chars().count() > 4000 {
        bail!("账号产品知识库长度需在 1–4000 字之间");
    }
    let mut st = load_creator_state(home);
    st.brand_kb = clean.to_string();
    save_creator_state(home, &st)?;
    Ok(st)
}

pub fn creator_videos(home: &Path, count: usize) -> Result<Value> {
    let _tab_lock = crate::dm::acquire_creator_tab_lock(home, Duration::from_secs(25))?;
    creator_videos_unlocked(home, count)
}

fn creator_videos_unlocked(home: &Path, count: usize) -> Result<Value> {
    let lim = count.clamp(1, 50);
    let sid = require_logged_in_session(home)?;
    let _ = diting_navigate(&sid, "https://creator.douyin.com/creator-micro/content/manage");
    thread::sleep(Duration::from_millis(1800));

    let script = format!(
        r#"(async function(){{
          const urls = [
            "/janus/douyin/creator/pc/work_list?status=0&count={lim}&max_cursor=0&scene=star_atlas&device_platform=android&aid=1128",
            "/web/api/media/aweme/post/?status=0&count={lim}&max_cursor=0&aid=2906"
          ];
          for (const u of urls) {{
            try {{
              const r = await fetch(u, {{credentials: "include"}});
              if (!r.ok) continue;
              const j = await r.json();
              const arr = j.aweme_list || j.item_info_list || (j.data && (j.data.aweme_list || j.data.item_list)) || [];
              if (arr.length) {{
                const items = arr.slice(0, {lim}).map(it => {{
                  const st = it.statistics || {{}};
                  const vobj = it.video || {{}};
                  const cov = (vobj.cover && vobj.cover.url_list && vobj.cover.url_list[0])
                    || (vobj.origin_cover && vobj.origin_cover.url_list && vobj.origin_cover.url_list[0]) || "";
                  return {{
                    item_id: String(it.aweme_id || it.item_id || ""),
                    title: String(it.desc || it.item_title || "").trim(),
                    cover_url: cov,
                    create_time: Number(it.create_time || 0),
                    play_count: Number(st.play_count || 0),
                    digg_count: Number(st.digg_count || 0),
                    comment_count: Number(st.comment_count || 0),
                    share_count: Number(st.share_count || 0),
                    duration_ms: Number(vobj.duration || it.duration || 0)
                  }};
                }}).filter(x => x.item_id);
                return JSON.stringify({{ok: true, count: items.length, items}});
              }}
            }} catch (e) {{}}
          }}
          return JSON.stringify({{ok: true, count: 0, items: []}});
        }})()"#
    );
    let v = diting_eval_json(&sid, &script, 15_000)?;
    let mut st = load_creator_state(home);
    let mut dirty = false;
    if let Some(items) = v.get("items").and_then(|x| x.as_array()) {
        for it in items {
            let vid = it.get("item_id").and_then(|x| x.as_str()).unwrap_or("").trim();
            let title = it.get("title").and_then(|x| x.as_str()).unwrap_or("").trim();
            if !vid.is_empty() && !title.is_empty() {
                st.video_titles.insert(vid.to_string(), title.to_string());
                dirty = true;
            }
        }
    }
    let now = now_secs();
    if st.last_videos_synced_at != now {
        st.last_videos_synced_at = now;
        dirty = true;
    }
    if dirty {
        let _ = save_creator_state(home, &st);
        let mut queue = load_comment_queue(home);
        let mut qdirty = false;
        for c in &mut queue {
            if c.video_title.is_empty()
                && let Some(t) = st.video_titles.get(&c.item_id)
            {
                c.video_title = t.clone();
                qdirty = true;
            }
        }
        if qdirty {
            let _ = save_comment_queue(home, &queue);
        }
    }
    Ok(v)
}

/// Select target `item_id`s to poll for comments: explicit single item when specified,
/// otherwise the `max_videos` newest videos in reverse-chronological order so newly published
/// videos never starve older viral videos.
fn select_sync_target_items(
    explicit_item: &str,
    video_titles: &BTreeMap<String, String>,
    max_videos: usize,
) -> Vec<String> {
    let trimmed = explicit_item.trim();
    if !trimmed.is_empty() {
        return vec![trimmed.to_string()];
    }
    video_titles
        .keys()
        .rev()
        .take(max_videos.max(1))
        .cloned()
        .collect()
}

fn normalize_title_key(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .take(14)
        .collect()
}

fn video_title_matches(current_heading: &str, target_title: &str) -> bool {
    let key = normalize_title_key(target_title);
    if key.is_empty() {
        return true;
    }
    let cur: String = current_heading.chars().filter(|c| !c.is_whitespace()).collect();
    let short_key: String = key.chars().take(10).collect();
    cur.contains(&key) || (!short_key.is_empty() && cur.contains(&short_key))
}

/// Pull fresh comments directly from Pixel 5's own local `diting` session on `creator.douyin.com`
/// across up to 5 recent videos (or one explicit `item_id`) and merge into `/home/dy/comment_queue.json`,
/// preserving drafts, sent replies, and ignored items.
/// Detect Douyin Creator Center security/re-login interstitial pages so `sync_comments`
/// never silently misreports a blocked session as "无新评论".
pub fn detect_creator_page_blocked(body_text: &str) -> Option<&'static str> {
    if body_text.contains("为保护账号安全") || body_text.contains("页面暂时无法打开") {
        return Some("为保护账号安全，页面暂时无法打开");
    }
    if body_text.contains("请重新登录") || body_text.contains("登录已过期") {
        return Some("登录态已失效，需要重新登录");
    }
    None
}

pub fn sync_comments(home: &Path, item_id: &str, count: usize) -> Result<Value> {
    let _tab_lock = crate::dm::acquire_creator_tab_lock(home, Duration::from_secs(25))?;
    let lim = count.clamp(1, 60);
    let sid = require_logged_in_session(home)?;
    let mut st = load_creator_state(home);

    let explicit = item_id.trim();
    if explicit.is_empty()
        && (st.video_titles.is_empty()
            || now_secs().saturating_sub(st.last_videos_synced_at) >= VIDEO_LIST_REFRESH_SECS)
    {
        let _ = creator_videos_unlocked(home, 10);
        st = load_creator_state(home);
    }

    let target_items = select_sync_target_items(explicit, &st.video_titles, MAX_SYNC_VIDEOS);
    let per_video_lim = if target_items.len() > 1 {
        lim.clamp(1, 30)
    } else {
        lim
    };

    let cur_url = diting_eval_str(&sid, "location.href", 4000).unwrap_or_default();
    if !cur_url.contains("/creator-micro/interactive/comment") {
        let _ = diting_navigate(&sid, "https://creator.douyin.com/creator-micro/interactive/comment");
        thread::sleep(Duration::from_millis(2500));
    }

    let items_js = serde_json::to_string(&target_items)?;
    let script = format!(
        r#"(async function(){{
          const awemeIds = {items_js};
          const out = [];
          const seen = new Set();
          for (const awemeId of awemeIds) {{
            if (!awemeId) continue;
            const eps = [
              "/web/api/third_party/aweme/api/comment/read/aweme/v1/web/comment/list/select/?aweme_id=" + encodeURIComponent(awemeId) + "&cursor=0&count={per_video_lim}&keyword=&sort_options=0&comment_select_options=0&channel_id=618&app_id=2906&aid=2906&device_platform=webapp",
              "/aweme/v1/creator/comment/list/?item_id=" + encodeURIComponent(awemeId) + "&cursor=0&count={per_video_lim}&aid=2906"
            ];
            for (const u of eps) {{
              try {{
                const r = await fetch(u, {{credentials: "include"}});
                if (!r.ok) continue;
                const j = await r.json();
                const arr = j.comment_info_list || j.comments || (j.data && (j.data.comment_info_list || j.data.comments || j.data.list)) || [];
                let added = 0;
                for (const c of arr) {{
                  const cid = String(c.comment_id || c.cid || c.id || "");
                  const txt = String(c.text || c.content || "").trim();
                  if (!cid || !txt || seen.has(cid)) continue;
                  seen.add(cid);
                  added++;
                  const ui = c.user_info || c.user || {{}};
                  out.push({{
                    comment_id: cid,
                    item_id: String(c.item_id || c.aweme_id || awemeId),
                    video_title: String((c.item_info && (c.item_info.title || c.item_info.desc)) || c.video_title || "").trim(),
                    user_name: String(ui.screen_name || ui.nickname || c.user_name || "抖音用户").trim(),
                    text: txt,
                    create_time: Number(c.create_time || 0),
                    digg_count: Number(c.digg_count || 0),
                    reply_count: Number(c.reply_count || c.reply_comment_total || 0),
                    replied_by_author: Boolean(c.is_author_digged || c.has_replied || c.author_replied || false)
                  }});
                }}
                if (added > 0) break;
              }} catch (e) {{}}
            }}
          }}
          // Fallback: parse rendered comment cards on interactive/comment page
          if (!out.length) {{
            const fallbackAweme = awemeIds[0] || "";
            const cards = Array.from(document.querySelectorAll("[class*=comment-item-]"));
            let idx = 0;
            for (const c of cards.slice(0, {lim})) {{
              const lines = (c.innerText || "").split("\n").map(s => s.trim()).filter(Boolean);
              if (lines.length >= 3) {{
                const uname = lines[0];
                const body = lines.slice(2).filter(l => !["回复","删除","举报","置顶"].includes(l) && !/^\d+$/.test(l) && !l.startsWith("查看")).join(" ").trim();
                if (body) {{
                  idx++;
                  out.push({{
                    comment_id: "dom_" + fallbackAweme + "_" + idx + "_" + body.slice(0,8),
                    item_id: fallbackAweme,
                    video_title: "",
                    user_name: uname,
                    text: body,
                    create_time: Math.floor(Date.now()/1000) - idx,
                    digg_count: 0,
                    reply_count: 0,
                    replied_by_author: false
                  }});
                }}
              }}
            }}
          }}
          const pageHead = (document.body && document.body.innerText ? document.body.innerText : "").slice(0, 400);
          return JSON.stringify({{ok: true, count: out.length, polled_videos: awemeIds.length, comments: out, page_head: pageHead}});
        }})()"#
    );

    let v = diting_eval_json(&sid, &script, 25_000)?;
    let incoming = v
        .get("comments")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();
    if incoming.is_empty()
        && let Some(page_head) = v.get("page_head").and_then(|x| x.as_str())
        && let Some(reason) = detect_creator_page_blocked(page_head)
    {
        bail!("抖音创作者中心触发安全拦截（{reason}），请切回常用 Wi-Fi 或在「抖音助手 → 绑定号」重新扫码登录");
    }

    let mut queue = load_comment_queue(home);
    let mut new_count = 0usize;
    let ts = now_secs();

    for raw in incoming {
        let cid = raw
            .get("comment_id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let text = raw
            .get("text")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if cid.is_empty() || text.is_empty() {
            continue;
        }
        let vid = raw
            .get("item_id")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let mut vtitle = raw
            .get("video_title")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if vtitle.is_empty()
            && let Some(cached) = st.video_titles.get(&vid)
        {
            vtitle = cached.clone();
        }
        let uname = raw
            .get("user_name")
            .and_then(|x| x.as_str())
            .unwrap_or("抖音用户")
            .trim()
            .to_string();
        let ctime = raw.get("create_time").and_then(|x| x.as_u64()).unwrap_or(ts);
        let digg = raw.get("digg_count").and_then(|x| x.as_u64()).unwrap_or(0);
        let rcnt = raw.get("reply_count").and_then(|x| x.as_u64()).unwrap_or(0);
        let author_replied = raw
            .get("replied_by_author")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);

        if let Some(existing) = queue.iter_mut().find(|c| c.comment_id == cid) {
            existing.digg_count = digg;
            existing.reply_count = rcnt;
            if !vtitle.is_empty() {
                existing.video_title = vtitle;
            }
            if author_replied && existing.status == "new" {
                existing.replied_by_author = true;
                existing.status = "sent".to_string();
            }
        } else {
            new_count += 1;
            queue.push(CommentItem {
                comment_id: cid,
                item_id: vid,
                video_title: vtitle,
                user_name: uname,
                text,
                create_time: ctime,
                digg_count: digg,
                reply_count: rcnt,
                replied_by_author: author_replied,
                status: if author_replied {
                    "sent".to_string()
                } else {
                    "new".to_string()
                },
                category: String::new(),
                draft_reply: String::new(),
                sent_reply: String::new(),
                sent_at: 0,
                updated_at: ts,
            });
        }
    }

    save_comment_queue(home, &queue)?;
    let sorted = load_comment_queue(home);
    let pending_count = sorted
        .iter()
        .filter(|c| c.status == "new" || c.status == "drafted")
        .count();
    Ok(json!({
        "synced_at": ts,
        "new_count": new_count,
        "pending_count": pending_count,
        "total_count": sorted.len(),
        "account_context": {
            "nickname": st.nickname,
            "douyin_id": st.douyin_id,
            "signature": st.signature,
            "reply_persona": st.reply_persona,
            "brand_kb": effective_brand_kb(home, &st),
            "kb_source": "/home/knowledge/brand-*.md + /home/research/brand/",
        },
        "comments": sorted,
    }))
}

/// Safe for `aginx-agent`: saves/updates ONLY a pending reply draft (never sends!).
pub fn draft_comment_reply(
    home: &Path,
    comment_id: &str,
    reply: &str,
    category: &str,
) -> Result<CommentItem> {
    let cid = comment_id.trim();
    let clean_reply = reply.trim();
    if cid.is_empty() || clean_reply.is_empty() {
        bail!("缺少 comment_id 或草稿回复内容");
    }
    if clean_reply.chars().count() > 300 {
        bail!("回复草稿不能超过 300 字");
    }
    let mut queue = load_comment_queue(home);
    let item = queue
        .iter_mut()
        .find(|c| c.comment_id == cid)
        .ok_or_else(|| anyhow!("评论队列中未找到 comment_id={cid}"))?;
    if item.status == "sent" {
        bail!("该评论已发送回复，无需重复起草");
    }
    item.draft_reply = clean_reply.to_string();
    if !category.trim().is_empty() {
        item.category = category.trim().chars().take(12).collect();
    }
    item.status = "drafted".to_string();
    item.updated_at = now_secs();
    let out = item.clone();
    save_comment_queue(home, &queue)?;
    Ok(out)
}

fn reload_comment_page(sid: &str) {
    let _ = diting_navigate(sid, "https://creator.douyin.com/creator-micro/interactive/comment");
    let _ = diting_post(
        &format!("/session/{sid}/wait"),
        &json!({
            "predicate": "document.querySelectorAll('[class*=comment-item-]').length > 0",
            "timeout_ms": 9000
        }),
        "等待创作者评论列表加载",
    );
    thread::sleep(Duration::from_millis(800));
}

fn try_send_comment_in_dom(sid: &str, payload_js: &str) -> Result<Value> {
    diting_eval_json(
        sid,
        &format!(
            r#"(async function(){{
              const p = {payload_js};
              const snippet = p.comment_text.replace(/\[[^\]]+\]/g, "").trim().slice(0, 18);
              const fullClean = p.comment_text.trim().slice(0, 24);
              window.scrollTo(0, 0);
              await new Promise(r => setTimeout(r, 250));
              let best = null;
              for (let i = 0; i < 6; i++) {{
                const cards = Array.from(document.querySelectorAll("[class*=comment-item-]"));
                best = cards.find(c => {{
                  const t = c.innerText || "";
                  return (!p.user_name || t.includes(p.user_name)) && ((snippet && t.includes(snippet)) || (fullClean && t.includes(fullClean)));
                }}) || (snippet ? cards.find(c => (c.innerText || "").includes(snippet)) : null);
                if (best) break;
                window.scrollBy(0, 600);
                await new Promise(r => setTimeout(r, 650));
              }}
              if (!best) return JSON.stringify({{ok: false, not_found: true, err: "未在创作者评论页定位到目标评论"}});
              best.scrollIntoView({{block: "center"}});
              await new Promise(r => setTimeout(r, 250));
              const rbtn = Array.from(best.querySelectorAll("button")).find(b => (b.innerText || "").trim() === "回复");
              if (!rbtn) return JSON.stringify({{ok: false, err: "未找到该评论的「回复」按钮"}});
              rbtn.click();
              await new Promise(r => setTimeout(r, 700));

              const bestRc = best.getBoundingClientRect();
              const findEditor = (root) => Array.from(root.querySelectorAll("[class*=editable-input-], [contenteditable='true']"))
                .map(el => ({{el, rc: el.getBoundingClientRect()}}))
                .filter(x => x.rc.width > 100 && x.rc.height > 12);
              let eds = findEditor(best);
              if (!eds.length) {{
                eds = findEditor(document)
                  .filter(x => x.rc.y > 180)
                  .sort((a, b) => Math.abs(a.rc.top - bestRc.bottom) - Math.abs(b.rc.top - bestRc.bottom));
              }}
              if (!eds.length) return JSON.stringify({{ok: false, err: "点击回复后未找到内联输入框"}});
              const ed = eds[0].el;
              const edRc = ed.getBoundingClientRect();
              ed.focus();
              document.execCommand("selectAll", false, null);
              const inserted = document.execCommand("insertText", false, p.reply_text);
              if (!inserted || !(ed.innerText || "").includes(p.reply_text.slice(0, 8))) {{
                ed.textContent = p.reply_text;
                ed.dispatchEvent(new InputEvent("input", {{bubbles: true, data: p.reply_text, inputType: "insertText"}}));
              }}
              await new Promise(r => setTimeout(r, 500));

              const findSend = (root) => Array.from(root.querySelectorAll("button"))
                .filter(b => (b.innerText || "").trim() === "发送")
                .map(b => ({{b, rc: b.getBoundingClientRect()}}))
                .filter(x => x.rc.width > 20 && x.rc.height > 12);
              let sbtns = findSend(best);
              if (!sbtns.length) {{
                sbtns = findSend(document)
                  .filter(x => Math.abs(x.rc.top - edRc.top) < 280)
                  .sort((a, b) => Math.abs(a.rc.top - edRc.top) - Math.abs(b.rc.top - edRc.top));
              }}
              if (!sbtns.length) return JSON.stringify({{ok: false, err: "未找到内联「发送」按钮"}});
              const sb = sbtns[0].b;
              if (sb.disabled) return JSON.stringify({{ok: false, err: "「发送」按钮仍为禁用态（输入框未触发变更）"}});
              sb.click();
              await new Promise(r => setTimeout(r, 2600));
              const head = p.reply_text.slice(0, 12);
              const editorStillHasText = !!(ed && ed.isConnected && (ed.innerText || "").includes(head));
              const vis = !editorStillHasText && (document.body.innerText || "").includes(head);
              const toastEl = Array.from(document.querySelectorAll("[class*=semi-toast], [class*=toast], [role='alert']"))
                .map(e => (e.innerText || "").trim())
                .find(t => t && /频繁|失败|限制|敏感|异常|错误|重试|禁言|审核|登录|过期/.test(t));
              if (toastEl) {{
                return JSON.stringify({{ok: false, err: "抖音提示：" + toastEl.slice(0, 80)}});
              }}
              if (editorStillHasText) {{
                return JSON.stringify({{ok: false, err: "点击发送后回复仍停留在输入框中（接口可能返回 403/401 拒绝发送）"}});
              }}
              return JSON.stringify({{ok: true, visible: vis}});
            }})()"#
        ),
        25_000,
    )
}

fn last_comment_publish_http_status(sid: &str) -> Option<u16> {
    let raw = diting_get_text(&format!("/session/{sid}/network"), "核验抖音评论发送响应").ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    let arr = v.get("requests").and_then(|x| x.as_array())?;
    arr.iter()
        .rev()
        .find(|r| {
            let u = r.get("url").and_then(|x| x.as_str()).unwrap_or("");
            u.contains("comment/multi_publish") || u.contains("comment/reply")
        })
        .and_then(|r| r.get("status").and_then(|x| x.as_u64()))
        .map(|s| s as u16)
}

fn switch_comment_page_video(sid: &str, target_title: &str) -> Result<bool> {
    let key = normalize_title_key(target_title);
    if key.is_empty() {
        return Ok(false);
    }
    let short_key: String = key.chars().take(10).collect();
    let cur = diting_eval_str(
        sid,
        "((document.querySelector('[class*=title-]')||{}).innerText || '').trim()",
        4000,
    )
    .unwrap_or_default();
    if video_title_matches(&cur, target_title) {
        return Ok(false);
    }
    let keys_js = serde_json::to_string(&json!({ "key": key, "short_key": short_key }))?;
    let res = diting_eval_json(
        sid,
        &format!(
            r#"(async function(){{
              const k = {keys_js};
              const norm = (s) => String(s || "").replace(/\s+/g, "");
              const btn = Array.from(document.querySelectorAll("button"))
                .find(x => (x.innerText || "").trim() === "选择作品");
              if (!btn) return JSON.stringify({{ok: false, err: "未找到选择作品按钮"}});
              btn.click();
              let rows = [];
              for (let i = 0; i < 10; i++) {{
                await new Promise(r => setTimeout(r, 300));
                rows = Array.from(document.querySelectorAll(".creator-unified-work-title"));
                if (rows.length > 0) break;
              }}
              if (!rows.length) return JSON.stringify({{ok: false, err: "作品选择弹窗未加载"}});
              const hit = rows.find(r => {{
                const t = norm(r.innerText);
                return t.includes(k.key) || (k.short_key && t.includes(k.short_key));
              }});
              if (!hit) {{
                const close = document.querySelector("[class*=modal-close], [aria-label='Close']");
                if (close) close.click();
                return JSON.stringify({{ok: false, err: "作品列表中未找到目标视频"}});
              }}
              hit.click();
              await new Promise(r => setTimeout(r, 1500));
              return JSON.stringify({{ok: true, switched: (hit.innerText || "").slice(0, 40)}});
            }})()"#
        ),
        12_000,
    )?;
    if res.get("ok").and_then(|x| x.as_bool()) == Some(true) {
        let _ = diting_post(
            &format!("/session/{sid}/wait"),
            &json!({
                "predicate": "document.querySelectorAll('[class*=comment-item-]').length > 0",
                "timeout_ms": 8000
            }),
            "等待切换后作品评论列表加载",
        );
        thread::sleep(Duration::from_millis(600));
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Human-approved execution ONLY (never exposed to `aginx-agent`!): drives Douyin's own inline
/// `回复` → editor → `发送` flow directly inside Pixel 5's local `diting` session.
pub fn approve_and_send_comment(
    home: &Path,
    comment_id: &str,
    override_reply: Option<&str>,
) -> Result<CommentItem> {
    let cid = comment_id.trim();
    let mut queue = load_comment_queue(home);
    let idx = queue
        .iter()
        .position(|c| c.comment_id == cid)
        .ok_or_else(|| anyhow!("评论队列中未找到 comment_id={cid}"))?;
    let reply_text = override_reply
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| queue[idx].draft_reply.trim().to_string());
    if reply_text.is_empty() {
        bail!("回复正文为空，请先让白泽起草或手动输入回复内容");
    }
    if reply_text.chars().count() > 300 {
        bail!("回复正文不能超过 300 字");
    }

    let _tab_lock = crate::dm::acquire_creator_tab_lock(home, Duration::from_secs(30))?;
    let sid = require_logged_in_session(home)?;
    let st = load_creator_state(home);
    let target_title = if !queue[idx].video_title.trim().is_empty() {
        queue[idx].video_title.clone()
    } else {
        st.video_titles
            .get(&queue[idx].item_id)
            .cloned()
            .unwrap_or_default()
    };

    let cur_url = diting_eval_str(&sid, "location.href", 4000).unwrap_or_default();
    let mut freshly_loaded = false;
    if !cur_url.contains("/creator-micro/interactive/comment") {
        reload_comment_page(&sid);
        freshly_loaded = true;
    }
    if !target_title.is_empty() {
        let _ = switch_comment_page_video(&sid, &target_title);
    }

    let payload_js = serde_json::to_string(&json!({
        "user_name": queue[idx].user_name,
        "comment_text": queue[idx].text,
        "reply_text": reply_text,
    }))?;

    let mut step_res = try_send_comment_in_dom(&sid, &payload_js)?;
    if step_res.get("not_found").and_then(|x| x.as_bool()) == Some(true) && !freshly_loaded {
        // Stale DOM (e.g. brand-new comment pulled via JSON API after page first loaded) — reload, switch video, & retry once!
        reload_comment_page(&sid);
        if !target_title.is_empty() {
            let _ = switch_comment_page_video(&sid, &target_title);
        }
        step_res = try_send_comment_in_dom(&sid, &payload_js)?;
    }

    if step_res.get("ok").and_then(|x| x.as_bool()) != Some(true) {
        let mut err = step_res
            .get("err")
            .and_then(|x| x.as_str())
            .unwrap_or("发送评论回复失败")
            .to_string();
        if let Some(code) = last_comment_publish_http_status(&sid)
            && code >= 400
        {
            err = format!("抖音评论发送接口返回 HTTP {code}（可能风控或会话失效）：{err}");
        }
        bail!("{err}");
    }
    if let Some(code) = last_comment_publish_http_status(&sid)
        && code >= 400
    {
        bail!("抖音评论发送接口返回 HTTP {code}（发送未成功，已阻止误记为已发送）");
    }

    let ts = now_secs();
    queue[idx].status = "sent".to_string();
    queue[idx].replied_by_author = true;
    queue[idx].sent_reply = reply_text.clone();
    queue[idx].draft_reply = reply_text;
    queue[idx].sent_at = ts;
    queue[idx].updated_at = ts;
    let out = queue[idx].clone();
    save_comment_queue(home, &queue)?;
    Ok(out)
}

pub fn ignore_comment(home: &Path, comment_id: &str) -> Result<CommentItem> {
    let cid = comment_id.trim();
    let mut queue = load_comment_queue(home);
    let item = queue
        .iter_mut()
        .find(|c| c.comment_id == cid)
        .ok_or_else(|| anyhow!("评论队列中未找到 comment_id={cid}"))?;
    item.status = "ignored".to_string();
    item.updated_at = now_secs();
    let out = item.clone();
    save_comment_queue(home, &queue)?;
    Ok(out)
}

/* ========================== VIDEO PUBLISH QUEUE ========================== */

fn normalize_tags(raw: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for t in raw {
        for part in t.split([',', '，', '#', ' ', '\n']) {
            let clean = part.trim();
            if !clean.is_empty() && clean.chars().count() <= 24 && !out.iter().any(|x| x == clean) {
                out.push(clean.to_string());
                if out.len() >= 8 {
                    return out;
                }
            }
        }
    }
    out
}

/// Safe for `aginx-agent`: prepares a `pending` publish card (default mode=`draft`, NEVER uploads!).
pub fn prepare_publish_task(
    home: &Path,
    video_path: &str,
    title: &str,
    description: &str,
    hashtags: &[String],
    mode: &str,
) -> Result<PublishTask> {
    let (canon, size_bytes) = validate_local_video_path(home, video_path)?;
    let clean_title: String = title.trim().chars().take(30).collect();
    if clean_title.is_empty() {
        bail!("请填写视频标题（最多 30 字）");
    }
    let clean_desc: String = description.trim().chars().take(800).collect();
    let clean_mode = if mode.trim().eq_ignore_ascii_case("publish") {
        "publish".to_string()
    } else {
        "draft".to_string()
    };
    let ts = now_secs();
    let mut queue = load_publish_queue(home);
    let id = format!("pub_{}_{}", ts, queue.len() + 1);
    let task = PublishTask {
        id,
        video_path: canon.to_string_lossy().to_string(),
        file_size_bytes: size_bytes,
        title: clean_title,
        description: clean_desc,
        hashtags: normalize_tags(hashtags),
        mode: clean_mode,
        status: "pending".to_string(),
        result_note: String::new(),
        created_at: ts,
        submitted_at: 0,
    };
    queue.insert(0, task.clone());
    save_publish_queue(home, &queue)?;
    Ok(task)
}

pub fn update_publish_task(
    home: &Path,
    id: &str,
    title: Option<&str>,
    description: Option<&str>,
    hashtags: Option<&[String]>,
    mode: Option<&str>,
) -> Result<PublishTask> {
    let mut queue = load_publish_queue(home);
    let task = queue
        .iter_mut()
        .find(|p| p.id == id.trim())
        .ok_or_else(|| anyhow!("未找到投稿任务：{id}"))?;
    if task.status == "submitted" {
        bail!("该视频已提交，无法修改");
    }
    if let Some(t) = title {
        let ct: String = t.trim().chars().take(30).collect();
        if !ct.is_empty() {
            task.title = ct;
        }
    }
    if let Some(d) = description {
        task.description = d.trim().chars().take(800).collect();
    }
    if let Some(tags) = hashtags {
        task.hashtags = normalize_tags(tags);
    }
    if let Some(m) = mode {
        task.mode = if m.trim().eq_ignore_ascii_case("publish") {
            "publish".to_string()
        } else {
            "draft".to_string()
        };
    }
    task.status = "pending".to_string();
    let out = task.clone();
    save_publish_queue(home, &queue)?;
    Ok(out)
}

/// Fill the Douyin Creator upload form via `diting` native `/snapshot` + `/input` + `/click`
/// (React/Semi-Design controlled title inputs swallow raw JS `.value` setter writes) and verify
/// both title and description populated before clicking the exact submit button.
fn fill_and_submit_publish_form_at(
    base: &str,
    sid: &str,
    title_30: &str,
    full_desc: &str,
    final_mode: &str,
) -> Result<String> {
    let mut snap = diting_get_text_at(
        base,
        &format!("/session/{sid}/snapshot?format=text"),
        "读取视频投稿表单快照",
    )
    .unwrap_or_default();

    // 1. Dismiss any onboarding tooltip ("我知道了") via native /click so it cannot obscure fields.
    if let Some((know_ref, _)) = extract_snapshot_button_ref(&snap, &["我知道了"]) {
        let _ = diting_post_at(
            base,
            &format!("/session/{sid}/click"),
            &json!({ "ref": know_ref }),
            "关闭创作者页引导弹窗",
        );
        publish_pause_ms(500);
        if let Ok(fresh) = diting_get_text_at(
            base,
            &format!("/session/{sid}/snapshot?format=text"),
            "刷新视频投稿表单快照",
        ) {
            snap = fresh;
        }
    }

    // 2. Fill title via native diting /input (fires real React/Semi-Design input events).
    let mut title_filled_native = false;
    if !title_30.is_empty()
        && let Some(title_ref) = extract_snapshot_title_ref(&snap)
    {
        let _ = diting_post_at(
            base,
            &format!("/session/{sid}/input"),
            &json!({ "ref": title_ref, "text": title_30 }),
            "填写作品标题",
        )?;
        title_filled_native = true;
        publish_pause_ms(300);
    }

    // 3. Fill description + hashtags (.zone-container EditorKit paste) & read back both fields.
    let fill_js = serde_json::to_string(&json!({
        "title": if title_filled_native { "" } else { title_30 },
        "desc": full_desc,
    }))?;
    let fill_res = diting_eval_json_at(
        base,
        sid,
        &format!(
            r#"(async function(){{
              const p = {fill_js};
              const findTitleInp = () => {{
                const inps = Array.from(document.querySelectorAll("input"));
                return inps.find(i => (i.placeholder || "").includes("填写作品标题"))
                  || inps.find(i => (i.placeholder || "").includes("作品标题") && !(i.placeholder || "").includes("付费"))
                  || inps.find(i => (i.placeholder || "").includes("标题") && !(i.placeholder || "").includes("付费"))
                  || null;
              }};
              const titleInp = findTitleInp();
              if (titleInp && p.title) {{
                const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set;
                setter.call(titleInp, p.title);
                titleInp.dispatchEvent(new Event("input", {{bubbles: true}}));
                titleInp.dispatchEvent(new Event("change", {{bubbles: true}}));
              }}

              const ed = document.querySelector(".zone-container") || document.querySelector("[contenteditable='true']") || document.querySelector("textarea");
              if (ed && p.desc) {{
                ed.focus();
                if (ed.tagName === "TEXTAREA") {{
                  const setter = Object.getOwnPropertyDescriptor(window.HTMLTextAreaElement.prototype, "value").set;
                  setter.call(ed, p.desc);
                  ed.dispatchEvent(new Event("input", {{bubbles: true}}));
                }} else {{
                  let applied = false;
                  try {{
                    const dt = new DataTransfer();
                    dt.setData("text/plain", p.desc);
                    ed.dispatchEvent(new ClipboardEvent("paste", {{clipboardData: dt, bubbles: true, cancelable: true}}));
                    await new Promise(r => setTimeout(r, 400));
                    const cnt = ((document.body.innerText || "").match(/(\d+)\s*\/\s*1000/) || [])[1];
                    if (cnt && Number(cnt) > 0) applied = true;
                  }} catch (_) {{}}
                  if (!applied) {{
                    document.execCommand("selectAll", false, null);
                    document.execCommand("insertText", false, p.desc);
                  }}
                }}
              }}

              await new Promise(r => setTimeout(r, 800));
              const bodyTxt = (document.body && document.body.innerText) ? document.body.innerText : "";
              const titleVal = titleInp ? String(titleInp.value || "").trim() : "";
              const titleCnt = (bodyTxt.match(/(\d+)\s*\/\s*30/) || [""])[0].replace(/\s+/g, "");
              const edTxt = ed ? String(ed.innerText || ed.value || "").trim() : "";
              const descCnt = (bodyTxt.match(/(\d+)\s*\/\s*1000/) || [""])[0].replace(/\s+/g, "");
              return JSON.stringify({{
                ok: true,
                title_val: titleVal,
                title_cnt: titleCnt,
                ed_len: edTxt.length,
                desc_cnt: descCnt,
                cover_pending: bodyTxt.includes("智能推荐封面生成中"),
              }});
            }})()"#
        ),
        25_000,
    )?;

    // 4. Hard verification gate: NEVER click 发布/存草稿 if React swallowed title or desc.
    let title_val = fill_res
        .get("title_val")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim();
    let title_cnt = fill_res
        .get("title_cnt")
        .and_then(|x| x.as_str())
        .unwrap_or("");
    if !title_30.is_empty() && (title_val.is_empty() || title_cnt == "0/30") {
        bail!("标题未能正确填入抖音表单（当前值空或 0/30），已中止提交，请重试");
    }
    let ed_len = fill_res.get("ed_len").and_then(|x| x.as_u64()).unwrap_or(0);
    let desc_cnt = fill_res
        .get("desc_cnt")
        .and_then(|x| x.as_str())
        .unwrap_or("");
    if !full_desc.is_empty() && ed_len == 0 && (desc_cnt.is_empty() || desc_cnt.starts_with("0/")) {
        bail!("作品简介未能正确填入抖音表单，已中止提交，请重试");
    }

    // 5. Wait briefly if auto cover generation is still running (up to 15s).
    if fill_res.get("cover_pending").and_then(|x| x.as_bool()) == Some(true) {
        for _ in 0..5 {
            publish_pause_ms(3000);
            let still = diting_eval_str_at(
                base,
                sid,
                "String((document.body && document.body.innerText || '').includes('智能推荐封面生成中'))",
                5_000,
            )
            .unwrap_or_default();
            if still.trim() == "false" {
                break;
            }
        }
    }

    // 6. Refresh snapshot and click the exact submit button via native /click.
    let targets: &[&str] = if final_mode == "publish" {
        &["发布"]
    } else {
        &["暂存离开", "存草稿", "保存草稿"]
    };
    let latest_snap = diting_get_text_at(
        base,
        &format!("/session/{sid}/snapshot?format=text"),
        "读取提交前表单按钮快照",
    )
    .unwrap_or(snap);
    let clicked = if let Some((btn_ref, label)) = extract_snapshot_button_ref(&latest_snap, targets) {
        let _ = diting_post_at(
            base,
            &format!("/session/{sid}/click"),
            &json!({ "ref": btn_ref }),
            &format!("点击「{label}」按钮"),
        )?;
        label
    } else {
        // Fallback: exact JS button click only if snapshot omitted the button
        let targets_json = serde_json::to_string(targets)?;
        let fb = diting_eval_json_at(
            base,
            sid,
            &format!(
                r#"(async function(){{
                  const targets = {targets_json};
                  const btns = Array.from(document.querySelectorAll("button"));
                  for (const lbl of targets) {{
                    const b = btns.find(x => (x.innerText || "").trim() === lbl && !x.disabled);
                    if (b) {{
                      b.scrollIntoView({{block: "center"}});
                      await new Promise(r => setTimeout(r, 250));
                      b.click();
                      return JSON.stringify({{ok: true, clicked: lbl}});
                    }}
                  }}
                  return JSON.stringify({{ok: false, err: "未找到投稿/存草稿按钮"}});
                }})()"#
            ),
            15_000,
        )?;
        if fb.get("ok").and_then(|x| x.as_bool()) != Some(true) {
            let err = fb
                .get("err")
                .and_then(|x| x.as_str())
                .unwrap_or("未找到投稿/存草稿按钮");
            bail!("{err}");
        }
        fb.get("clicked")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string()
    };

    // 7. Settle after submit; in draft mode confirm modal if shown; check error toast / challenge.
    publish_pause_ms(3500);
    if final_mode != "publish" {
        if let Ok(confirm_snap) = diting_get_text_at(
            base,
            &format!("/session/{sid}/snapshot?format=text"),
            "检查存草稿二次确认弹窗",
        ) && let Some((ok_ref, _)) =
            extract_snapshot_button_ref(&confirm_snap, &["确定", "确认", "保存并离开"])
        {
            let _ = diting_post_at(
                base,
                &format!("/session/{sid}/click"),
                &json!({ "ref": ok_ref }),
                "确认保存草稿并离开",
            );
            publish_pause_ms(1500);
        }
    }

    let post = diting_eval_json_at(
        base,
        sid,
        r#"(() => {
          const bodyTxt = (document.body && document.body.innerText) ? document.body.innerText : "";
          const toast = Array.from(document.querySelectorAll("[class*=semi-toast], [class*=toast], [role='alert']"))
            .map(e => (e.innerText || "").trim())
            .find(t => t && /失败|限制|验证|异常|错误|重试|请先|敏感|缺失/.test(t)) || "";
          const hasVerify = /身份验证|安全验证|滑块/.test(bodyTxt);
          return JSON.stringify({toast: toast.slice(0, 120), has_verify: hasVerify, href: location.href});
        })()"#,
        10_000,
    )?;
    if let Some(toast) = post
        .get("toast")
        .and_then(|x| x.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        bail!("抖音提示：{toast}");
    }
    if post.get("has_verify").and_then(|x| x.as_bool()) == Some(true) {
        bail!("抖音触发安全验证，请在手机或浏览器完成验证后再试");
    }
    Ok(clicked)
}

/// Human-approved execution ONLY (never exposed to `aginx-agent`!): uploads MP4 via Pixel 5's
/// local `diting` `/session/{id}/files` and saves to Douyin Drafts (`mode=draft`) or publishes.
pub fn submit_publish_task(
    home: &Path,
    id: &str,
    mode_override: Option<&str>,
) -> Result<PublishTask> {
    let mut queue = load_publish_queue(home);
    let idx = queue
        .iter()
        .position(|p| p.id == id.trim())
        .ok_or_else(|| anyhow!("未找到投稿任务：{id}"))?;
    if queue[idx].status == "submitted" {
        bail!("该视频已经提交过，请勿重复投稿");
    }
    let (canon, size_bytes) = validate_local_video_path(home, &queue[idx].video_path)?;
    if size_bytes > 45 * 1024 * 1024 {
        bail!(
            "单文件直传上限 45 MB（当前 {:.1} MB；如需发更大视频请先压缩或提高 DITING_MAX_BODY_BYTES）",
            size_bytes as f64 / (1024.0 * 1024.0)
        );
    }
    let final_mode = match mode_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(m) if m.eq_ignore_ascii_case("publish") => "publish".to_string(),
        Some(_) => "draft".to_string(),
        None => queue[idx].mode.clone(),
    };

    let res: Result<String> = (|| {
        // Hold the shared Douyin creator-tab flock so background `dm-sync` cron (every 2 min)
        // cannot navigate the shared `diting` tab away to the DM inbox mid-upload.
        let _tab_lock = crate::dm::acquire_creator_tab_lock(home, Duration::from_secs(30))?;
        let sid = require_logged_in_session(home)?;
        diting_navigate(&sid, "https://creator.douyin.com/creator-micro/content/upload")?;
        thread::sleep(Duration::from_secs(3));

        let file_bytes = fs::read(&canon)?;
        let file_name = canon
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("video.mp4");
        let _ = diting_post(
            &format!("/session/{sid}/files"),
            &json!({
                "selector": "input[type=file]",
                "files": [{
                    "name": file_name,
                    "content_base64": base64_encode(&file_bytes),
                    "mime_type": "video/mp4"
                }]
            }),
            "通过本机谛听上传视频文件",
        )?;

        // Poll up to 150s in short steps until React has ACTUALLY mounted both the title input
        // AND the action button ("发布" / "暂存离开") and upload is no longer in progress.
        let wait_deadline = now_secs() + 150;
        let mut ready = false;
        while now_secs() < wait_deadline {
            if let Ok(state_str) = diting_eval_str(
                &sid,
                r#"(() => {
                  const t = document.body ? (document.body.innerText || "") : "";
                  const hasTitle = !!document.querySelector("input[placeholder*='标题']");
                  const hasBtn = Array.from(document.querySelectorAll("button")).some(b => {
                    const txt = (b.innerText || "").trim();
                    return (txt === "发布" || txt === "暂存离开" || txt === "存草稿") && !b.disabled;
                  });
                  const busy = (t.includes("上传中") || t.includes("正在上传")) && !t.includes("重新上传") && !t.includes("上传成功");
                  return (hasTitle && hasBtn && !busy) ? "ready" : "wait";
                })()"#,
                8_000,
            ) && state_str.trim() == "ready"
            {
                ready = true;
                break;
            }
            thread::sleep(Duration::from_secs(2));
        }
        if !ready {
            bail!("等待视频上传表单就绪超时（150 秒），请检查网络或视频大小后重试");
        }

        let mut full_desc = queue[idx].description.clone();
        if !queue[idx].hashtags.is_empty() {
            let tag_str: String = queue[idx]
                .hashtags
                .iter()
                .filter(|t| !full_desc.contains(&format!("#{t}")))
                .map(|t| format!("#{t}"))
                .collect::<Vec<_>>()
                .join(" ");
            if !tag_str.is_empty() {
                if full_desc.is_empty() {
                    full_desc = tag_str;
                } else {
                    full_desc.push(' ');
                    full_desc.push_str(&tag_str);
                }
            }
        }

        // Douyin title input caps at 30 chars; trim safely on char boundaries
        let title_30: String = queue[idx].title.chars().take(30).collect();
        fill_and_submit_publish_form_at(&diting_base_url(), &sid, &title_30, &full_desc, &final_mode)
    })();

    match res {
        Ok(clicked) => {
            queue[idx].file_size_bytes = size_bytes;
            queue[idx].mode = final_mode.clone();
            queue[idx].status = "submitted".to_string();
            queue[idx].submitted_at = now_secs();
            queue[idx].result_note = if final_mode == "publish" {
                format!("已提交发布（{}）", if clicked.is_empty() { "发布" } else { &clicked })
            } else {
                format!("已存入抖音草稿箱（{}）", if clicked.is_empty() { "存草稿" } else { &clicked })
            };
            let out = queue[idx].clone();
            save_publish_queue(home, &queue)?;
            if final_mode == "publish" {
                let mut st = load_creator_state(home);
                st.last_videos_synced_at = 0;
                let _ = save_creator_state(home, &st);
            }
            Ok(out)
        }
        Err(e) => {
            queue[idx].status = "failed".to_string();
            queue[idx].result_note = e.to_string();
            let _ = save_publish_queue(home, &queue);
            Err(e)
        }
    }
}

pub fn cancel_publish_task(home: &Path, id: &str) -> Result<()> {
    let mut queue = load_publish_queue(home);
    let before = queue.len();
    queue.retain(|p| p.id != id.trim());
    if queue.len() == before {
        bail!("未找到投稿任务：{id}");
    }
    save_publish_queue(home, &queue)?;
    Ok(())
}

pub fn creator_overview_json(home: &Path) -> Value {
    let mut state = load_creator_state(home);
    state.brand_kb = effective_brand_kb(home, &state);
    crate::auto_reply::roll_daily_quota(&mut state.auto_reply, now_secs());
    let comments = load_comment_queue(home);
    let pending_comments = comments
        .iter()
        .filter(|c| c.status == "new" || c.status == "drafted")
        .count();
    let drafted_comments = comments.iter().filter(|c| c.status == "drafted").count();
    let publish_queue = load_publish_queue(home);
    let pending_publish = publish_queue.iter().filter(|p| p.status == "pending").count();
    let local_videos = list_local_videos(home);
    let auto_reply_log = crate::auto_reply::load_auto_log(home);
    json!({
        "account": state,
        "comments": comments,
        "pending_comments": pending_comments,
        "drafted_comments": drafted_comments,
        "publish_queue": publish_queue,
        "pending_publish": pending_publish,
        "local_videos": local_videos,
        "auto_reply_log": auto_reply_log,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_queue_and_publish_jail_enforce_safety_invariants() {
        let dir = std::env::temp_dir().join(format!("baize-dy-creator-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let c = CommentItem {
            comment_id: "c_1001".into(),
            item_id: "7620758508463607074".into(),
            video_title: "纯 Rust 手机系统演示".into(),
            user_name: "测试粉丝".into(),
            text: "这个开源吗？在哪里看代码？".into(),
            create_time: 1798450000,
            digg_count: 5,
            reply_count: 0,
            replied_by_author: false,
            status: "new".into(),
            category: String::new(),
            draft_reply: String::new(),
            sent_reply: String::new(),
            sent_at: 0,
            updated_at: 1798450000,
        };
        save_comment_queue(&dir, &[c]).unwrap();
        let d = draft_comment_reply(&dir, "c_1001", "开源的，GitHub 搜 yinnho/baize 就能看到！", "提问").unwrap();
        assert_eq!(d.status, "drafted");
        assert_eq!(d.category, "提问");
        assert!(draft_comment_reply(&dir, "c_1001", "", "提问").is_err());

        let ig = ignore_comment(&dir, "c_1001").unwrap();
        assert_eq!(ig.status, "ignored");

        assert!(prepare_publish_task(&dir, "/etc/passwd", "bad", "", &[], "draft").is_err());
        let vdir = baize_common::jianmu::files_dir(&dir).join("douyin").join("videos");
        fs::create_dir_all(&vdir).unwrap();
        let ok_mp4 = vdir.join("demo_pub.mp4");
        fs::write(&ok_mp4, b"fake mp4 bytes for queue test").unwrap();

        let task = prepare_publish_task(
            &dir,
            ok_mp4.to_str().unwrap(),
            "白泽手机系统实拍",
            "纯 Rust 自研手机外壳演示",
            &["AI手机".into(), "Rust".into()],
            "",
        )
        .unwrap();
        assert_eq!(task.mode, "draft");
        assert_eq!(task.status, "pending");
        assert_eq!(task.hashtags, vec!["AI手机", "Rust"]);

        let upd = update_publish_task(&dir, &task.id, Some("新标题"), None, None, Some("publish")).unwrap();
        assert_eq!(upd.title, "新标题");
        assert_eq!(upd.mode, "publish");

        assert_eq!(list_local_videos(&dir).len(), 1);
        cancel_publish_task(&dir, &task.id).unwrap();
        assert!(load_publish_queue(&dir).is_empty());

        assert_eq!(base64_encode(b"{\"mode\":\"draft\"}"), "eyJtb2RlIjoiZHJhZnQifQ==");
        assert_eq!(
            extract_snapshot_login_ref("- button \"登录后使用便捷的互动管理\" [ref=e12]"),
            Some("e12".into())
        );

        // Publish-form snapshot ref extraction (positive + negative)
        let real_publish_snap = "\
url=https://creator.douyin.com/creator-micro/content/post/video?enter_from=publish_page
- button \"作品发布\" [ref=e0]
- textbox \"请输入付费场景下的视频标题\" [ref=e10]
- textbox \"填写作品标题，为作品获得更多流量\" [ref=e16] placeholder=\"填写作品标题，为作品获得更多流量\"
- button \"立即发布\" [ref=e21]
- button \"发布\" [ref=e22]
- button \"暂存离开\" [ref=e23]
- button \"我知道了\" [ref=e25]
";
        assert_eq!(extract_snapshot_title_ref(real_publish_snap), Some("e16".into()));
        assert_eq!(
            extract_snapshot_title_ref("- textbox \"请输入付费场景下的视频标题\" [ref=e10]\n- button \"标题\" [ref=e11]"),
            None
        );
        assert_eq!(
            extract_snapshot_button_ref(real_publish_snap, &["发布"]),
            Some(("e22".into(), "发布".into()))
        );
        assert_eq!(
            extract_snapshot_button_ref(real_publish_snap, &["暂存离开", "存草稿"]),
            Some(("e23".into(), "暂存离开".into()))
        );
        assert_eq!(
            extract_snapshot_button_ref("- button \"作品发布\" [ref=e0]\n- button \"立即发布\" [ref=e21]", &["发布"]),
            None
        );

        fs::create_dir_all(dir.join("knowledge")).unwrap();
        let pad = "a".repeat(2000);
        fs::write(
            dir.join("knowledge/brand-baize.md"),
            format!("---\nname: brand-baize\ntype: fact\n---\n# 测试真源\nbaize 已全量开源。{pad}"),
        )
        .unwrap();
        fs::write(
            dir.join("knowledge/brand-diting.md"),
            "---\nname: brand-diting\ntype: fact\n---\n# diting 真源\nW3C BiDi 97.6% 全球第一。",
        )
        .unwrap();
        fs::write(
            dir.join("knowledge/other-unrelated.md"),
            "---\nname: other\ntype: fact\n---\nUNRELATED_DO_NOT_LOAD",
        )
        .unwrap();
        fs::create_dir_all(dir.join("research/brand")).unwrap();
        fs::write(
            dir.join("research/brand/notes.jsonl"),
            "{\"id\":\"r1\",\"ts\":\"2026-12-28T00:00:00Z\",\"topic\":\"brand\",\"question\":\"diting 0.22.0 新特性\",\"summary\":\"Metal GPU 硬件加速局部重绘提速一倍（10ms）。\",\"citations\":[],\"model\":\"fast\"}\n",
        )
        .unwrap();
        let st = load_creator_state(&dir);
        let kb = effective_brand_kb(&dir, &st);
        assert!(kb.contains("baize 已全量开源"));
        assert!(kb.contains("W3C BiDi 97.6% 全球第一"));
        assert!(kb.contains("Metal GPU 硬件加速"));
        assert!(!kb.contains("UNRELATED_DO_NOT_LOAD"));

        // Multi-video comment patrol selection (positive + negative)
        let mut vids = BTreeMap::new();
        for i in 1..=7u64 {
            vids.insert(format!("772000000000000000{i}"), format!("视频标题 {i}"));
        }
        let targets = select_sync_target_items("", &vids, 5);
        assert_eq!(
            targets,
            vec![
                "7720000000000000007",
                "7720000000000000006",
                "7720000000000000005",
                "7720000000000000004",
                "7720000000000000003",
            ]
        );
        // Explicit single item overrides multi-video patrol
        assert_eq!(
            select_sync_target_items("7720000000000000001", &vids, 5),
            vec!["7720000000000000001"]
        );
        // Title matching across videos (positive + negative)
        assert!(video_title_matches(
            "我用Rust写的Agent手机系统📱 这款系统可以安装各种终端版软件",
            "我用Rust写的Agent手机系统📱 这款系统可以安装"
        ));
        assert!(!video_title_matches(
            "旧手机刷白泽全部放开！21款机型清单+续航实话+内置设置",
            "我用Rust写的Agent手机系统📱 这款系统可以安装"
        ));

        // Security interstitial detection (positive + negative) + daily_limit up to 500
        assert!(detect_creator_page_blocked("页面暂时无法打开\n为保护账号安全，请刷新重试。").is_some());
        assert!(detect_creator_page_blocked("会话已过期，请重新登录").is_some());
        assert_eq!(detect_creator_page_blocked("互动管理\n评论管理\n暂无评论"), None);
        let ar = crate::auto_reply::set_auto_reply_config(&dir, None, None, None, Some(200), None).unwrap();
        assert_eq!(ar.daily_limit, 200);
        let ar_max = crate::auto_reply::set_auto_reply_config(&dir, None, None, None, Some(999), None).unwrap();
        assert_eq!(ar_max.daily_limit, 500);

        let _ = fs::remove_dir_all(&dir);
    }

    /// Spin up a tiny loopback mock `diting` HTTP server to verify the exact wire sequence of
    /// `fill_and_submit_publish_form_at` in both positive (native /input + exact /click) and
    /// negative (React swallows title -> aborts BEFORE clicking 发布) scenarios.
    fn spawn_mock_diting(
        swallow_title: bool,
    ) -> (String, std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>) {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::{Arc, Mutex};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let log: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let log_bg = Arc::clone(&log);

        thread::spawn(move || {
            let snap = concat!(
                "url=https://creator.douyin.com/creator-micro/content/post/video\n",
                "- button \"作品发布\" [ref=e0]\n",
                "- textbox \"请输入付费场景下的视频标题\" [ref=e10]\n",
                "- textbox \"填写作品标题，为作品获得更多流量\" [ref=e16]\n",
                "- button \"发布\" [ref=e22]\n",
                "- button \"暂存离开\" [ref=e23]\n",
                "- button \"我知道了\" [ref=e25]\n",
            );
            let mut eval_calls = 0usize;
            for stream in listener.incoming().flatten() {
                let mut s = stream;
                let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let mut header_end = None;
                let mut content_len = 0usize;
                while let Ok(n) = s.read(&mut tmp) {
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if header_end.is_none()
                        && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
                    {
                        header_end = Some(pos + 4);
                        let hdr = String::from_utf8_lossy(&buf[..pos]);
                        for line in hdr.lines() {
                            if let Some((k, v)) = line.split_once(':')
                                && k.trim().eq_ignore_ascii_case("content-length")
                            {
                                content_len = v.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                    if let Some(hend) = header_end
                        && buf.len() >= hend + content_len
                    {
                        break;
                    }
                }
                let hend = header_end.unwrap_or(buf.len());
                let head = String::from_utf8_lossy(&buf[..hend]).to_string();
                let first_line = head.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let path = parts.next().unwrap_or("");
                let body = String::from_utf8_lossy(&buf[hend..buf.len().min(hend + content_len)]).to_string();
                log_bg.lock().unwrap().push((format!("{method} {path}"), body));

                let (ctype, resp_body) = if path.contains("/snapshot") {
                    ("text/plain", snap.to_string())
                } else if path.ends_with("/input") || path.ends_with("/click") {
                    ("application/json", r#"{"ok":true}"#.to_string())
                } else if path.ends_with("/eval") {
                    eval_calls += 1;
                    let res = if eval_calls == 1 {
                        if swallow_title {
                            json!({"result": r#"{"ok":true,"title_val":"","title_cnt":"0/30","ed_len":42,"desc_cnt":"42/1000","cover_pending":false}"#})
                        } else {
                            json!({"result": r#"{"ok":true,"title_val":"白泽实机演示","title_cnt":"6/30","ed_len":42,"desc_cnt":"42/1000","cover_pending":false}"#})
                        }
                    } else {
                        json!({"result": r#"{"toast":"","has_verify":false,"href":"https://creator.douyin.com/creator-micro/content/manage?enter_from=publish"}"#})
                    };
                    ("application/json", res.to_string())
                } else {
                    ("application/json", r#"{"ok":true}"#.to_string())
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });

        (format!("http://{addr}"), log)
    }

    #[test]
    fn publish_form_uses_native_input_and_exact_click_and_aborts_on_swallowed_title() {
        // Positive case: native /click dismisses e25, native /input fills e16, exact /click hits e22 (never e0!)
        let (base_ok, log_ok) = spawn_mock_diting(false);
        let clicked = fill_and_submit_publish_form_at(
            &base_ok,
            "s_test",
            "白泽实机演示",
            "真实测试简介 #白泽系统",
            "publish",
        )
        .unwrap();
        assert_eq!(clicked, "发布");
        let calls = log_ok.lock().unwrap().clone();
        assert!(
            calls.iter().any(|(r, b)| r == "POST /session/s_test/input" && b.contains("\"ref\":\"e16\"") && b.contains("白泽实机演示")),
            "expected native /input on e16, got: {calls:?}"
        );
        assert!(
            calls.iter().any(|(r, b)| r == "POST /session/s_test/click" && b.contains("\"ref\":\"e25\"")),
            "expected onboarding dismiss /click on e25, got: {calls:?}"
        );
        assert!(
            calls.iter().any(|(r, b)| r == "POST /session/s_test/click" && b.contains("\"ref\":\"e22\"")),
            "expected exact submit /click on e22, got: {calls:?}"
        );
        assert!(
            !calls.iter().any(|(r, b)| r == "POST /session/s_test/click" && b.contains("\"ref\":\"e0\"")),
            "must never click nav button e0 (作品发布), got: {calls:?}"
        );

        // Negative case: if title is swallowed (title_val="" / 0/30), abort BEFORE clicking 发布 (e22)
        let (base_bad, log_bad) = spawn_mock_diting(true);
        let err = fill_and_submit_publish_form_at(
            &base_bad,
            "s_test",
            "白泽实机演示",
            "真实测试简介 #白泽系统",
            "publish",
        )
        .unwrap_err();
        assert!(err.to_string().contains("标题未能正确填入"), "unexpected err: {err}");
        let bad_calls = log_bad.lock().unwrap().clone();
        assert!(
            !bad_calls.iter().any(|(r, b)| r == "POST /session/s_test/click" && b.contains("\"ref\":\"e22\"")),
            "must NOT click 发布 when title failed validation, got: {bad_calls:?}"
        );
    }
}
