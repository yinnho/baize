//! Persistent storage for Douyin Assistant (`/home/dy/` metadata + `/home/files/douyin/` media).
//!
//! Media layout (inside `/home/files/douyin/` so Pixel 5's native `play_video` & `media_read`
//! jailed file policy can directly play no-watermark MP4s and preview covers without loosening ACLs):
//! - `/home/files/douyin/videos/<aweme_id>.mp4`
//! - `/home/files/douyin/covers/<aweme_id>.jpg`
//!
//! Metadata & private cookie layout:
//! - `/home/dy/radar.toml`               — Anti-algorithm watch topics & benchmark creators
//! - `/home/dy/library/<aweme_id>.json`  — Parsed video card, transcript, AI breakdown
//! - `/home/dy/.cookie` (`0600`)         — Optional user web Cookie (NEVER exposed to agent/JS)

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

pub fn dy_root(home: &Path) -> PathBuf {
    home.join("dy")
}

pub fn library_dir(home: &Path) -> PathBuf {
    dy_root(home).join("library")
}

pub fn radar_path(home: &Path) -> PathBuf {
    dy_root(home).join("radar.toml")
}

pub fn cookie_path(home: &Path) -> PathBuf {
    dy_root(home).join(".cookie")
}

/// Downloaded no-watermark MP4 directory inside `/home/files/douyin/videos/` (natively playable!).
pub fn videos_dir(home: &Path) -> PathBuf {
    baize_common::jianmu::files_dir(home)
        .join("douyin")
        .join("videos")
}

/// Downloaded cover images inside `/home/files/douyin/covers/` (usable by UI and `gzh_post`!).
pub fn covers_dir(home: &Path) -> PathBuf {
    baize_common::jianmu::files_dir(home)
        .join("douyin")
        .join("covers")
}

pub fn validate_aweme_id(raw: &str) -> Result<String> {
    let clean = raw.trim();
    if clean.len() < 15 || clean.len() > 24 || !clean.bytes().all(|b| b.is_ascii_digit()) {
        bail!("无效抖音作品 ID（应为 15–24 位纯数字）：{raw}");
    }
    Ok(clean.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DouyinTarget {
    ShortUrl(String),
    AwemeId { id: String, is_note: bool },
}

/// Extract a Douyin video/note target from messy copy-paste share text, short URL, web URL, or bare ID.
pub fn extract_douyin_target(raw: &str) -> Result<DouyinTarget> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("请粘贴抖音分享口令、链接或作品 ID");
    }
    // 1. Bare numeric aweme_id
    if trimmed.len() >= 15
        && trimmed.len() <= 24
        && trimmed.bytes().all(|b| b.is_ascii_digit())
    {
        return Ok(DouyinTarget::AwemeId {
            id: trimmed.to_string(),
            is_note: false,
        });
    }
    // 2. Short URL `https://v.douyin.com/...` anywhere in copied share text
    if let Some(pos) = trimmed.find("v.douyin.com/") {
        let start = trimmed[..pos]
            .rfind("http")
            .unwrap_or(pos);
        let tail = &trimmed[start..];
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '）' | ')' | '，' | '。'))
            .unwrap_or(tail.len());
        let mut url = tail[..end].to_string();
        if !url.starts_with("http://") && !url.starts_with("https://") {
            url = format!("https://{url}");
        }
        if url.len() > "https://v.douyin.com/".len() {
            return Ok(DouyinTarget::ShortUrl(url));
        }
    }
    // 3. Direct `/video/<id>`, `/note/<id>`, `/slides/<id>`, or `modal_id=<id>`
    for (marker, is_note) in [
        ("/video/", false),
        ("/note/", true),
        ("/slides/", true),
        ("modal_id=", false),
        ("aweme_id=", false),
    ] {
        if let Some(pos) = trimmed.find(marker) {
            let rest = &trimmed[pos + marker.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 15 && digits.len() <= 24 {
                return Ok(DouyinTarget::AwemeId {
                    id: digits,
                    is_note,
                });
            }
        }
    }
    bail!("未在文本中识别到抖音链接或作品 ID（支持 v.douyin.com 短链、分享口令或 douyin.com/video/xxx）")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RadarConfig {
    #[serde(default = "default_topics")]
    pub topics: Vec<String>,
    #[serde(default)]
    pub creators: Vec<String>,
}

fn default_topics() -> Vec<String> {
    vec![
        "AI".to_string(),
        "广州".to_string(),
        "科技".to_string(),
        "开源".to_string(),
    ]
}

impl Default for RadarConfig {
    fn default() -> Self {
        Self {
            topics: default_topics(),
            creators: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VideoStats {
    pub digg_count: u64,
    pub comment_count: u64,
    pub collect_count: u64,
    pub share_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoCard {
    pub aweme_id: String,
    pub share_url: String,
    pub desc: String,
    #[serde(default)]
    pub hashtags: Vec<String>,
    pub author_name: String,
    #[serde(default)]
    pub author_sec_uid: String,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub is_note: bool,
    #[serde(default)]
    pub cover_url: String,
    #[serde(default)]
    pub cover_local_path: String,
    #[serde(default)]
    pub video_no_wm_url: String,
    #[serde(default)]
    pub video_local_path: String,
    #[serde(default)]
    pub image_urls: Vec<String>,
    #[serde(default)]
    pub stats: VideoStats,
    #[serde(default)]
    pub create_time: u64,
    #[serde(default)]
    pub fetched_at: u64,
    #[serde(default)]
    pub transcript: String,
    #[serde(default)]
    pub transcribe_engine: String,
    #[serde(default)]
    pub hook_3s: String,
    #[serde(default)]
    pub breakdown_md: String,
    #[serde(default)]
    pub pushed_gzh_note: String,
}

fn write_file_mode(path: &Path, data: &[u8], mode: u32) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(mode));
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn load_radar(home: &Path) -> RadarConfig {
    let p = radar_path(home);
    if let Ok(raw) = fs::read_to_string(&p)
        && let Ok(cfg) = toml::from_str::<RadarConfig>(&raw)
    {
        return cfg;
    }
    RadarConfig::default()
}

pub fn save_radar(home: &Path, cfg: &RadarConfig) -> Result<()> {
    let raw = toml::to_string_pretty(cfg)?;
    write_file_mode(&radar_path(home), raw.as_bytes(), 0o600)
}

pub fn add_radar_topic(home: &Path, topic: &str) -> Result<RadarConfig> {
    let clean = topic.trim();
    if clean.is_empty() || clean.chars().count() > 32 {
        bail!("关注词长度需在 1–32 字之间");
    }
    let mut cfg = load_radar(home);
    if !cfg.topics.iter().any(|t| t.eq_ignore_ascii_case(clean)) {
        if cfg.topics.len() >= 20 {
            bail!("最多添加 20 个关注主题词");
        }
        cfg.topics.push(clean.to_string());
        save_radar(home, &cfg)?;
    }
    Ok(cfg)
}

pub fn remove_radar_topic(home: &Path, topic: &str) -> Result<RadarConfig> {
    let clean = topic.trim();
    let mut cfg = load_radar(home);
    cfg.topics.retain(|t| !t.eq_ignore_ascii_case(clean));
    save_radar(home, &cfg)?;
    Ok(cfg)
}

pub fn save_card(home: &Path, card: &VideoCard) -> Result<()> {
    let id = validate_aweme_id(&card.aweme_id)?;
    let p = library_dir(home).join(format!("{id}.json"));
    let raw = serde_json::to_string_pretty(card)?;
    write_file_mode(&p, raw.as_bytes(), 0o600)
}

pub fn load_card(home: &Path, aweme_id: &str) -> Result<VideoCard> {
    let id = validate_aweme_id(aweme_id)?;
    let p = library_dir(home).join(format!("{id}.json"));
    let raw = fs::read_to_string(&p).with_context(|| format!("拆解库中未找到作品：{id}"))?;
    let mut card: VideoCard = serde_json::from_str(&raw)?;
    // Reconcile local file existence in case user manually deleted video/cover in Files app
    if !card.video_local_path.is_empty() && !Path::new(&card.video_local_path).is_file() {
        card.video_local_path.clear();
    }
    if !card.cover_local_path.is_empty() && !Path::new(&card.cover_local_path).is_file() {
        card.cover_local_path.clear();
    }
    Ok(card)
}

pub fn list_cards(home: &Path, limit: usize) -> Vec<VideoCard> {
    let dir = library_dir(home);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&p)
            && let Ok(mut card) = serde_json::from_str::<VideoCard>(&raw)
        {
            if !card.video_local_path.is_empty() && !Path::new(&card.video_local_path).is_file() {
                card.video_local_path.clear();
            }
            if !card.cover_local_path.is_empty() && !Path::new(&card.cover_local_path).is_file() {
                card.cover_local_path.clear();
            }
            out.push(card);
        }
    }
    out.sort_by_key(|c| std::cmp::Reverse(c.fetched_at));
    out.truncate(limit.clamp(1, 100));
    out
}

pub fn delete_card(home: &Path, aweme_id: &str) -> Result<()> {
    let id = validate_aweme_id(aweme_id)?;
    let p = library_dir(home).join(format!("{id}.json"));
    if p.exists() {
        fs::remove_file(&p)?;
    }
    let vp = videos_dir(home).join(format!("{id}.mp4"));
    if vp.exists() {
        let _ = fs::remove_file(&vp);
    }
    let cp = covers_dir(home).join(format!("{id}.jpg"));
    if cp.exists() {
        let _ = fs::remove_file(&cp);
    }
    Ok(())
}

pub fn has_cookie(home: &Path) -> bool {
    fs::read_to_string(cookie_path(home))
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
}

pub fn load_cookie(home: &Path) -> Option<String> {
    fs::read_to_string(cookie_path(home))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn save_cookie(home: &Path, cookie: &str) -> Result<()> {
    let clean = cookie.trim();
    if clean.is_empty() {
        let _ = fs::remove_file(cookie_path(home));
        return Ok(());
    }
    write_file_mode(&cookie_path(home), clean.as_bytes(), 0o600)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_douyin_targets_from_messy_share_text_and_persists_library_and_radar() {
        assert_eq!(
            extract_douyin_target("6.41 复制打开抖音，看看【心中有术的作品】 https://v.douyin.com/iR8xK2a/ 02/19").unwrap(),
            DouyinTarget::ShortUrl("https://v.douyin.com/iR8xK2a/".into())
        );
        assert_eq!(
            extract_douyin_target("https://www.douyin.com/video/7620758508463607074?modeFrom=userPost").unwrap(),
            DouyinTarget::AwemeId {
                id: "7620758508463607074".into(),
                is_note: false
            }
        );
        assert_eq!(
            extract_douyin_target("https://www.douyin.com/note/7620758508463607074").unwrap(),
            DouyinTarget::AwemeId {
                id: "7620758508463607074".into(),
                is_note: true
            }
        );
        assert_eq!(
            extract_douyin_target("7620758508463607074").unwrap(),
            DouyinTarget::AwemeId {
                id: "7620758508463607074".into(),
                is_note: false
            }
        );
        assert!(extract_douyin_target("https://example.com/hello").is_err());
        assert!(validate_aweme_id("../etc/passwd").is_err());

        let dir = std::env::temp_dir().join(format!("baize-dy-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let r1 = add_radar_topic(&dir, "具身智能").unwrap();
        assert!(r1.topics.iter().any(|t| t == "具身智能"));
        let r2 = remove_radar_topic(&dir, "具身智能").unwrap();
        assert!(!r2.topics.iter().any(|t| t == "具身智能"));

        let card = VideoCard {
            aweme_id: "7620758508463607074".into(),
            share_url: "https://www.douyin.com/video/7620758508463607074".into(),
            desc: "测试视频 #AI".into(),
            hashtags: vec!["AI".into()],
            author_name: "心中有术".into(),
            author_sec_uid: String::new(),
            duration_ms: 60000,
            is_note: false,
            cover_url: String::new(),
            cover_local_path: String::new(),
            video_no_wm_url: String::new(),
            video_local_path: String::new(),
            image_urls: Vec::new(),
            stats: VideoStats {
                digg_count: 1000,
                comment_count: 50,
                collect_count: 200,
                share_count: 300,
            },
            create_time: 100,
            fetched_at: 200,
            transcript: "这是口播测试".into(),
            transcribe_engine: "aginx-asr".into(),
            hook_3s: "颠覆认知".into(),
            breakdown_md: "## 拆解".into(),
            pushed_gzh_note: String::new(),
        };
        save_card(&dir, &card).unwrap();
        assert_eq!(list_cards(&dir, 10).len(), 1);
        assert_eq!(load_card(&dir, "7620758508463607074").unwrap().author_name, "心中有术");
        delete_card(&dir, "7620758508463607074").unwrap();
        assert!(list_cards(&dir, 10).is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
