//! Douyin Creator Account Takeover Engine (方案 A — 个人号 · 评论值守 · 发新视频).
//!
//! Talks to the paired `86quan` authenticated bridge (`https://relay.aginx.net/dyapi/*`)
//! using the device's `[relay]` credentials from `/etc/aginx/config.toml` (exact same
//! constant-time SHA-256 device auth as `aginx-gzh`'s `/wxapi/`).
//!
//! Safety-first local approval gates (`/home/dy/` mode `0600`):
//! - `/home/dy/creator.json`        — Cached account profile, login state, reply persona
//! - `/home/dy/comment_queue.json`  — Synced comments + AI reply drafts (human-approved before send!)
//! - `/home/dy/publish_queue.json`  — Prepared video publish cards (default mode=`draft`, human-approved!)

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::http::{http_get, http_post_file_stream, http_post_json};
use crate::store::dy_root;

const DEFAULT_RELAY_DOMAIN: &str = "relay.aginx.net";
const DEFAULT_RELAY_CONFIG_PATH: &str = "/etc/aginx/config.toml";
const MAX_UPLOAD_BYTES: u64 = 148 * 1024 * 1024;
const MAX_COMMENT_QUEUE: usize = 120;
const MAX_PUBLISH_QUEUE: usize = 40;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn write_json_mode<T: Serialize>(path: &Path, val: &T, mode: u32) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    let data = serde_json::to_vec_pretty(val)?;
    fs::write(&tmp, data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(mode));
    }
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

#[derive(Debug, Deserialize)]
struct AgxConfigFile {
    relay: Option<RelaySection>,
}

#[derive(Debug, Deserialize)]
struct RelaySection {
    #[serde(default)]
    id: String,
    #[serde(default)]
    device_secret: String,
    #[serde(default)]
    domain: String,
    #[serde(default)]
    server: String,
}

#[derive(Debug, Clone)]
pub struct BridgeTarget {
    pub base_url: String,
    pub device_id: String,
    pub device_secret: String,
}

pub fn resolve_bridge_target() -> Result<BridgeTarget> {
    // Allow explicit override for local loopback testing (BAIZE_DY_BRIDGE_URL=http://127.0.0.1:8602)
    if let Ok(explicit) = std::env::var("BAIZE_DY_BRIDGE_URL")
        && !explicit.trim().is_empty()
    {
        let base = explicit.trim().trim_end_matches('/').to_string();
        return Ok(BridgeTarget {
            base_url: base,
            device_id: std::env::var("BAIZE_DY_DEVICE_ID").unwrap_or_default(),
            device_secret: std::env::var("BAIZE_DY_DEVICE_SECRET").unwrap_or_default(),
        });
    }

    let cfg_path = std::env::var("BAIZE_RELAY_CONFIG")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_RELAY_CONFIG_PATH));
    let raw = fs::read_to_string(&cfg_path).with_context(|| {
        format!(
            "读取中继器配置失败（{}）：请确认设备已配对 aginx-relay",
            cfg_path.display()
        )
    })?;
    let parsed: AgxConfigFile =
        toml::from_str(&raw).with_context(|| format!("解析 {} 失败", cfg_path.display()))?;
    let sec = parsed
        .relay
        .ok_or_else(|| anyhow!("{} 缺少 [relay] 配置段", cfg_path.display()))?;
    let id = sec.id.trim().to_string();
    let secret = sec.device_secret.trim().to_string();
    if id.is_empty() || secret.is_empty() {
        bail!("{} 的 [relay] 缺少 id 或 device_secret", cfg_path.display());
    }
    let domain = if !sec.domain.trim().is_empty() {
        sec.domain.trim().to_string()
    } else if !sec.server.trim().is_empty() {
        sec.server
            .trim()
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split(':')
            .next()
            .unwrap_or(DEFAULT_RELAY_DOMAIN)
            .trim()
            .to_string()
    } else {
        DEFAULT_RELAY_DOMAIN.to_string()
    };
    Ok(BridgeTarget {
        base_url: format!("https://{domain}/dyapi"),
        device_id: id,
        device_secret: secret,
    })
}

fn bridge_headers(t: &BridgeTarget) -> Vec<(&'static str, &str)> {
    let mut h = Vec::new();
    if !t.device_id.is_empty() {
        h.push(("X-Baize-Device-Id", t.device_id.as_str()));
    }
    if !t.device_secret.is_empty() {
        h.push(("X-Baize-Device-Secret", t.device_secret.as_str()));
    }
    h
}

fn parse_bridge_json(status: u16, body: &str, action: &str) -> Result<Value> {
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        if status >= 200 && status < 300 && v.get("ok").and_then(|x| x.as_bool()) != Some(false) {
            return Ok(v);
        }
        let msg = v
            .get("error")
            .and_then(|x| x.as_str())
            .unwrap_or("创作者网桥返回失败");
        bail!("{action}失败（HTTP {status}）：{msg}");
    }
    if status == 401 {
        bail!("{action}鉴权失败（HTTP 401）：请检查本机中继凭据或重新扫码绑定抖音号");
    }
    let snippet: String = body.chars().take(180).collect();
    bail!("{action}失败（HTTP {status}）：{snippet}")
}

fn bridge_get(path_and_query: &str, action: &str) -> Result<Value> {
    let t = resolve_bridge_target()?;
    let url = format!("{}{}", t.base_url, path_and_query);
    let hdrs = bridge_headers(&t);
    let resp = http_get(&url, &hdrs, false).with_context(|| format!("请求抖音创作者网桥失败：{action}"))?;
    parse_bridge_json(resp.status, &resp.text(), action)
}

fn bridge_post(path: &str, payload: &Value, action: &str) -> Result<Value> {
    let t = resolve_bridge_target()?;
    let url = format!("{}{}", t.base_url, path);
    let hdrs = bridge_headers(&t);
    let resp = http_post_json(&url, &hdrs, payload)
        .with_context(|| format!("请求抖音创作者网桥失败：{action}"))?;
    parse_bridge_json(resp.status, &resp.text(), action)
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
    "你是「谛听浏览器」账号主理人本人（不是客服、不卑不亢、不画大饼、不瞎编）。说话真诚干练、带一点极客热情和幽默感，1–3 句讲透重点；回答技术/开源/微信/渲染问题必须严格以「账号产品知识库」为准，绝不编造未开源或错误架构。".to_string()
}

fn default_brand_kb() -> String {
    concat!(
        "【账号身份】抖音号 @谛听浏览器（aginx），核心开源作品为两大纯 Rust 项目：\n",
        "1. baize（白泽）：纯 Rust 打造的 Agent 原生个人操作系统（零 Android、零 Chromium、零 Electron），已在 Pixel 5 / OnePlus 6 / Panther X2 真机在役。\n",
        "   - 开源状态：已全部开源（Apache-2.0），GitHub 搜 yinnho/baize。\n",
        "   - 架构真相：Linux 内核之上直接用纯 Rust 编写 DRM/KMS 合成壳（aginx-term）+ evdev 触控驱动 OLED 屏；上层微应用由自研纯 Rust 渲染引擎 diting（谛听）CPU 光栅化渲染 HTML/CSS/JS，支持一句话让白泽现场自造小程序（/home/ui/ 千人千面）。\n",
        "   - 微信与通信真相：绝非破解/劫持微信 App！内置「建木」全渠道通信中枢，直接走微信官方 iLink 协议（以及企微/飞书/钉钉/agent:// 五大渠道）扫码接入，纯出站长连接，默认白泽代聊、随时一键切本人直聊。\n",
        "   - AI 与终端：直接原生运行 Claude Code / Codex / Grok 等 ARM64 musl 终端工具，自带纯 Rust 离线中文输入法、离线语音识别、裸机相机栈、公众号助手与抖音助手。\n",
        "   - 为什么不做安卓生态 / 早期界面观感：定位是「一台设备一只白泽」的 Agent 原生个人设备，不跟传统安卓拼刷剧打游戏；早期实拍视频还是纯 CPU 光栅化工程初版，近期已经把输入法、字号排版、音频驱动和小程序交互打磨迭代了好几轮。\n",
        "2. diting（谛听浏览器）：单二进制纯 Rust 打造的 AI Agent 信息引擎/无头浏览器（零 Chromium、自带 JS/CSS/Taffy 布局与 CPU 渲染、支持 CDP/MCP/21 引擎搜索/点击互动，本地跑不消耗额外 token）。\n",
        "   - 开源状态：已全部开源，GitHub 搜 yinnho/diting。\n",
        "【红线】严禁说“还没开源/准备开源/界面一笔一笔画的没框架/劫持微信”；不确定细节时坦诚说明。"
    )
    .to_string()
}

fn default_publish_mode() -> String {
    "draft".to_string()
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
    #[serde(default = "default_reply_persona")]
    pub reply_persona: String,
    #[serde(default = "default_brand_kb")]
    pub brand_kb: String,
    #[serde(default)]
    pub video_titles: std::collections::BTreeMap<String, String>,
    #[serde(default = "default_publish_mode")]
    pub default_publish_mode: String,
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
            reply_persona: default_reply_persona(),
            brand_kb: default_brand_kb(),
            video_titles: std::collections::BTreeMap::new(),
            default_publish_mode: default_publish_mode(),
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

    // 1. Canonical knowledge files `/home/knowledge/brand-*.md`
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
                // Strip YAML frontmatter if present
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

    // 2. Research outputs under `/home/research/brand/` (`brief.md` / `notes.jsonl`)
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

    // 3. Optional manual addendum in creator.json (only if non-empty and not redundant)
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
    joined.chars().take(3600).collect()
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
    let canon = fs::canonicalize(&p)
        .with_context(|| format!("找不到视频文件：{clean}"))?;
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
            "视频文件超过上限（{:.1} MB > 148 MB）",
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
    // Deduplicate by path
    let mut seen = std::collections::HashSet::new();
    out.retain(|v| seen.insert(v.path.clone()));
    out.sort_by_key(|v| std::cmp::Reverse(v.modified_at));
    out.truncate(30);
    out
}

/* ========================== LIVE CREATOR OPERATIONS ========================== */

pub fn creator_status(home: &Path) -> Result<CreatorState> {
    let v = bridge_get("/status", "查询抖音创作者登录状态")?;
    let mut st = load_creator_state(home);
    apply_account_json(&mut st, &v);
    save_creator_state(home, &st)?;
    Ok(st)
}

pub fn creator_qr(home: &Path, force_refresh: bool) -> Result<Value> {
    let v = bridge_post(
        "/login/qr",
        &json!({ "force_refresh": force_refresh }),
        "获取抖音创作者登录二维码",
    )?;
    if v.get("logged_in").and_then(|x| x.as_bool()) == Some(true) {
        let mut st = load_creator_state(home);
        apply_account_json(&mut st, &v);
        let _ = save_creator_state(home, &st);
    }
    Ok(v)
}

pub fn creator_poll(home: &Path) -> Result<Value> {
    let v = bridge_get("/login/poll", "轮询扫码登录状态")?;
    if v.get("logged_in").and_then(|x| x.as_bool()) == Some(true) {
        let mut st = load_creator_state(home);
        apply_account_json(&mut st, &v);
        save_creator_state(home, &st)?;
    }
    Ok(v)
}

pub fn creator_2fa_sms(_home: &Path) -> Result<Value> {
    bridge_post("/login/2fa/sms", &json!({}), "触发抖音二次验证短信")
}

pub fn creator_2fa_verify(home: &Path, code: &str) -> Result<Value> {
    let clean = code.trim();
    if clean.len() < 4 || clean.len() > 8 || !clean.bytes().all(|b| b.is_ascii_digit()) {
        bail!("请输入 4–8 位数字短信验证码");
    }
    let v = bridge_post(
        "/login/2fa/verify",
        &json!({ "code": clean }),
        "提交抖音二次验证短信码",
    )?;
    if v.get("logged_in").and_then(|x| x.as_bool()) == Some(true) {
        let mut st = load_creator_state(home);
        apply_account_json(&mut st, &v);
        save_creator_state(home, &st)?;
    }
    Ok(v)
}

pub fn creator_logout(home: &Path) -> Result<CreatorState> {
    let _ = bridge_post("/logout", &json!({}), "退出抖音创作者登录")?;
    let prev = load_creator_state(home);
    let st = CreatorState {
        reply_persona: prev.reply_persona,
        brand_kb: prev.brand_kb,
        default_publish_mode: prev.default_publish_mode,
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
    let lim = count.clamp(1, 50);
    let v = bridge_get(&format!("/videos?count={lim}"), "拉取我的抖音作品列表")?;
    let mut st = load_creator_state(home);
    let mut dirty = false;
    if let Some(acc) = v.get("account").and_then(|x| x.as_object())
        && !acc.is_empty()
    {
        apply_account_json(&mut st, &json!({"logged_in": true, "state": "logged_in", "account": acc}));
        dirty = true;
    }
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
    if dirty {
        let _ = save_creator_state(home, &st);
        // Backfill missing video_title on existing local comments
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

/// Pull fresh comments from `creator.douyin.com` via bridge and merge into `/home/dy/comment_queue.json`,
/// preserving existing drafts, sent replies, and ignored items.
pub fn sync_comments(home: &Path, item_id: &str, count: usize) -> Result<Value> {
    let lim = count.clamp(1, 60);
    let path = if item_id.trim().is_empty() {
        format!("/comments?count={lim}")
    } else {
        format!("/comments?item_id={}&count={lim}", item_id.trim())
    };
    let v = bridge_get(&path, "同步抖音作品新评论")?;
    let incoming = v
        .get("comments")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default();

    let st = load_creator_state(home);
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

/// Human-approved execution ONLY (never exposed to `aginx-agent`!): sends the approved reply.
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
    let item_id = queue[idx].item_id.clone();
    let user_name = queue[idx].user_name.clone();
    let comment_text = queue[idx].text.clone();
    let _resp = bridge_post(
        "/comments/reply",
        &json!({
            "item_id": item_id,
            "comment_id": cid,
            "text": reply_text,
            "user_name": user_name,
            "comment_text": comment_text,
        }),
        "发送抖音评论回复",
    )?;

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

/// Human-approved execution ONLY (never exposed to `aginx-agent`!): streams MP4 to bridge
/// and saves to Douyin Creator Drafts (`mode=draft`) or publishes (`mode=publish`).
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
    let final_mode = match mode_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(m) if m.eq_ignore_ascii_case("publish") => "publish".to_string(),
        Some(_) => "draft".to_string(),
        None => queue[idx].mode.clone(),
    };

    let meta = json!({
        "title": queue[idx].title,
        "description": queue[idx].description,
        "hashtags": queue[idx].hashtags,
        "mode": final_mode,
    });
    let meta_b64 = base64_encode(serde_json::to_string(&meta)?.as_bytes());

    let t = resolve_bridge_target()?;
    let url = format!("{}/publish/upload", t.base_url);
    let mut hdrs = bridge_headers(&t);
    hdrs.push(("X-Dy-Meta", meta_b64.as_str()));

    match http_post_file_stream(&url, &hdrs, &canon, MAX_UPLOAD_BYTES) {
        Ok(resp) => {
            let parsed = parse_bridge_json(resp.status, &resp.text(), "提交抖音视频投稿")?;
            let clicked = parsed
                .get("clicked_button")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            queue[idx].file_size_bytes = size_bytes;
            queue[idx].mode = final_mode.clone();
            queue[idx].status = "submitted".to_string();
            queue[idx].submitted_at = now_secs();
            queue[idx].result_note = if final_mode == "publish" {
                format!("已提交发布（{}）", if clicked.is_empty() { "发布" } else { clicked })
            } else {
                format!("已存入抖音草稿箱（{}）", if clicked.is_empty() { "存草稿" } else { clicked })
            };
            let out = queue[idx].clone();
            save_publish_queue(home, &queue)?;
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
    let comments = load_comment_queue(home);
    let pending_comments = comments
        .iter()
        .filter(|c| c.status == "new" || c.status == "drafted")
        .count();
    let drafted_comments = comments.iter().filter(|c| c.status == "drafted").count();
    let publish_queue = load_publish_queue(home);
    let pending_publish = publish_queue.iter().filter(|p| p.status == "pending").count();
    let local_videos = list_local_videos(home);
    json!({
        "account": state,
        "comments": comments,
        "pending_comments": pending_comments,
        "drafted_comments": drafted_comments,
        "publish_queue": publish_queue,
        "pending_publish": pending_publish,
        "local_videos": local_videos,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_queue_and_publish_jail_enforce_safety_invariants() {
        let dir = std::env::temp_dir().join(format!("baize-dy-creator-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        // 1. Seed a comment & verify draft -> ignore flow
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

        // 2. Publish path jail: reject /etc/passwd & non-video files, accept /home/files/douyin/videos/demo.mp4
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
            "", // defaults to draft!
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

        // 3. Base64 round-trip sanity
        assert_eq!(base64_encode(b"{\"mode\":\"draft\"}"), "eyJtb2RlIjoiZHJhZnQifQ==");

        // 4. Dynamic brand KB reads /home/knowledge/brand-*.md + /home/research/brand/notes.jsonl
        fs::create_dir_all(dir.join("knowledge")).unwrap();
        fs::write(
            dir.join("knowledge/brand-test.md"),
            "---\nname: brand-test\ntype: fact\n---\n# 测试真源\nbaize 已全量开源。",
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
        assert!(kb.contains("Metal GPU 硬件加速"));

        let _ = fs::remove_dir_all(&dir);
    }
}
