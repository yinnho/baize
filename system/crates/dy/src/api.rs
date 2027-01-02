//! Live Douyin public data APIs:
//! 1. Real-time Hot Search + Rising Trends (`douyin.com/aweme/v1/web/hot/search/list/` + `iesdouyin` fallback)
//! 2. Share link / `v.douyin.com` short link / `aweme_id` → `_ROUTER_DATA` parser → no-watermark MP4 URL + metadata
//! 3. Topic video search via local `diting` (`127.0.0.1:8089/search`) + parallel metadata enrichment
//! 4. Binary streaming download of no-watermark MP4 & cover image into `/home/files/douyin/`

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};

use crate::http::{http_download_to_file, http_get, http_post_json, UA_DESKTOP, UA_MOBILE};
use crate::store::{
    covers_dir, extract_douyin_target, validate_aweme_id, videos_dir, DouyinTarget, VideoCard,
    VideoStats,
};

const HOT_WEB_URL: &str = "https://www.douyin.com/aweme/v1/web/hot/search/list/?device_platform=webapp&aid=6383&channel=channel_pc_web&detail_list=1";
const HOT_FALLBACK_URL: &str = "https://www.iesdouyin.com/web/api/v2/hotsearch/billboard/word/";
const DEFAULT_DITING_URL: &str = "http://127.0.0.1:8089";

#[derive(Debug, Clone, Serialize)]
pub struct HotItem {
    pub rank: usize,
    pub word: String,
    pub hot_value: u64,
    pub video_count: u64,
    pub label: u64,
    pub label_text: String,
    pub sentence_id: String,
    pub cover_url: String,
    pub rising: bool,
    pub matched_topics: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrendingReport {
    pub active_time: String,
    pub total: usize,
    pub items: Vec<HotItem>,
    pub rising: Vec<HotItem>,
}

fn hot_label_text(label: u64) -> &'static str {
    match label {
        1 => "新",
        2 => "荐",
        3 => "热",
        4 => "爆",
        5 => "首发",
        8 => "独家",
        16 => "辟谣",
        _ => "",
    }
}

fn parse_hot_array(arr: &[Value], rising: bool, topics: &[String]) -> Vec<HotItem> {
    let mut out = Vec::new();
    for (idx, it) in arr.iter().enumerate() {
        let word = it
            .get("word")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if word.is_empty() {
            continue;
        }
        let rank = it
            .get("position")
            .and_then(|v| v.as_u64())
            .map(|n| n as usize)
            .filter(|&n| n > 0)
            .unwrap_or(idx + 1);
        let hot_value = it.get("hot_value").and_then(|v| v.as_u64()).unwrap_or(0);
        let video_count = it.get("video_count").and_then(|v| v.as_u64()).unwrap_or(0);
        let label = it.get("label").and_then(|v| v.as_u64()).unwrap_or(0);
        let sentence_id = it
            .get("sentence_id")
            .and_then(|v| {
                v.as_str()
                    .map(str::to_string)
                    .or_else(|| v.as_u64().map(|n| n.to_string()))
            })
            .unwrap_or_default();
        let cover_url = it
            .pointer("/word_cover/url_list/0")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let wl = word.to_lowercase();
        let matched_topics: Vec<String> = topics
            .iter()
            .filter(|t| !t.trim().is_empty() && wl.contains(&t.trim().to_lowercase()))
            .cloned()
            .collect();
        out.push(HotItem {
            rank,
            word,
            hot_value,
            video_count,
            label,
            label_text: hot_label_text(label).to_string(),
            sentence_id,
            cover_url,
            rising,
            matched_topics,
        });
    }
    out
}

/// Fetch live Douyin Top 50 Trending + Rising topics (zero login / zero CAPTCHA).
pub fn fetch_trending(limit: usize, filter: &str, radar_topics: &[String]) -> Result<TrendingReport> {
    let hdrs = [
        ("User-Agent", UA_DESKTOP),
        ("Referer", "https://www.douyin.com/"),
    ];
    let parsed = match http_get(HOT_WEB_URL, &hdrs, true) {
        Ok(resp) if resp.status == 200 => {
            serde_json::from_str::<Value>(&resp.text()).ok()
        }
        _ => None,
    };

    let (active_time, mut items, mut rising) = if let Some(val) = parsed
        && let Some(data) = val.get("data")
        && let Some(wl) = data.get("word_list").and_then(|v| v.as_array())
        && !wl.is_empty()
    {
        let at = data
            .get("active_time")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let main_items = parse_hot_array(wl, false, radar_topics);
        let rising_items = data
            .get("trending_list")
            .and_then(|v| v.as_array())
            .map(|a| parse_hot_array(a, true, radar_topics))
            .unwrap_or_default();
        (at, main_items, rising_items)
    } else {
        // Fallback to iesdouyin billboard endpoint
        let resp = http_get(HOT_FALLBACK_URL, &[("User-Agent", UA_MOBILE)], true)
            .context("拉取抖音热榜失败")?;
        if resp.status != 200 {
            bail!("抖音热榜返回 HTTP {}", resp.status);
        }
        let val: Value = serde_json::from_str(&resp.text()).context("解析抖音热榜 JSON 失败")?;
        let at = val
            .get("active_time")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let wl = val
            .get("word_list")
            .and_then(|v| v.as_array())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        (at, parse_hot_array(wl, false, radar_topics), Vec::new())
    };

    let f = filter.trim().to_lowercase();
    if !f.is_empty() {
        items.retain(|it| it.word.to_lowercase().contains(&f));
        rising.retain(|it| it.word.to_lowercase().contains(&f));
    }

    let total = items.len();
    items.truncate(limit.clamp(1, 50));
    Ok(TrendingReport {
        active_time,
        total,
        items,
        rising,
    })
}

fn extract_hashtags(desc: &str) -> Vec<String> {
    let mut tags = Vec::new();
    let mut chars = desc.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '#' {
            let mut tag = String::new();
            while let Some(&nc) = chars.peek() {
                if nc.is_whitespace() || nc == '#' || nc == '@' || nc == '，' || nc == '。' {
                    break;
                }
                tag.push(nc);
                chars.next();
            }
            if !tag.is_empty() && !tags.contains(&tag) {
                tags.push(tag);
            }
        }
    }
    tags
}

/// Extract the JSON payload assigned to `window._ROUTER_DATA = {...}</script>`.
pub fn extract_router_data(html: &str) -> Result<Value> {
    let marker = "window._ROUTER_DATA";
    let pos = html
        .find(marker)
        .ok_or_else(|| anyhow!("分享页未找到 _ROUTER_DATA（可能该作品已删除或设为私密）"))?;
    let after = &html[pos + marker.len()..];
    let eq = after
        .find('=')
        .ok_or_else(|| anyhow!("_ROUTER_DATA 格式异常"))?;
    let rest = after[eq + 1..].trim_start();
    let end = rest
        .find("</script>")
        .ok_or_else(|| anyhow!("_ROUTER_DATA 缺少 </script> 结束标签"))?;
    let json_raw = rest[..end].trim().trim_end_matches(';');
    serde_json::from_str(json_raw).context("解析抖音 _ROUTER_DATA JSON 失败")
}

/// Convert a parsed `_ROUTER_DATA` JSON object into a clean `VideoCard`.
pub fn parse_router_data_to_card(
    aweme_id: &str,
    default_is_note: bool,
    rd: &Value,
) -> Result<VideoCard> {
    let loader = rd
        .get("loaderData")
        .and_then(|v| v.as_object())
        .ok_or_else(|| anyhow!("_ROUTER_DATA 缺少 loaderData"))?;

    let mut item: Option<&Value> = None;
    let mut is_note = default_is_note;
    for (k, v) in loader {
        if !k.contains("video_") && !k.contains("note_") && !k.contains("slides_") {
            continue;
        }
        if k.contains("note_") || k.contains("slides_") {
            is_note = true;
        }
        if let Some(first) = v.pointer("/videoInfoRes/item_list/0") {
            item = Some(first);
            break;
        }
    }

    let it = item.ok_or_else(|| {
        anyhow!("未获取到作品详情（{aweme_id} 可能已删除、仅好友可见或为非视频链接）")
    })?;

    let resolved_id = it
        .get("aweme_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(aweme_id)
        .to_string();
    let desc = it
        .get("desc")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let hashtags = extract_hashtags(&desc);
    let author_name = it
        .pointer("/author/nickname")
        .and_then(|v| v.as_str())
        .unwrap_or("未知作者")
        .trim()
        .to_string();
    let author_sec_uid = it
        .pointer("/author/sec_uid")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let duration_ms = it
        .pointer("/video/duration")
        .and_then(|v| v.as_u64())
        .or_else(|| it.get("duration").and_then(|v| v.as_u64()))
        .unwrap_or(0);
    let create_time = it.get("create_time").and_then(|v| v.as_u64()).unwrap_or(0);

    let cover_url = it
        .pointer("/video/cover/url_list/0")
        .or_else(|| it.pointer("/video/origin_cover/url_list/0"))
        .or_else(|| it.pointer("/images/0/url_list/0"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let raw_play = it
        .pointer("/video/play_addr/url_list/0")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let video_no_wm_url = if raw_play.is_empty() {
        String::new()
    } else {
        raw_play.replace("playwm", "play")
    };

    let mut image_urls = Vec::new();
    if let Some(imgs) = it.get("images").and_then(|v| v.as_array()) {
        for im in imgs {
            if let Some(u) = im.pointer("/url_list/0").and_then(|v| v.as_str()) {
                image_urls.push(u.to_string());
            }
        }
        if !image_urls.is_empty() {
            is_note = true;
        }
    }

    let stats_val = it.get("statistics");
    let stats = VideoStats {
        digg_count: stats_val
            .and_then(|s| s.get("digg_count"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        comment_count: stats_val
            .and_then(|s| s.get("comment_count"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        collect_count: stats_val
            .and_then(|s| s.get("collect_count"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        share_count: stats_val
            .and_then(|s| s.get("share_count"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
    };

    let share_url = if is_note {
        format!("https://www.douyin.com/note/{resolved_id}")
    } else {
        format!("https://www.douyin.com/video/{resolved_id}")
    };

    Ok(VideoCard {
        aweme_id: resolved_id,
        share_url,
        desc,
        hashtags,
        author_name,
        author_sec_uid,
        duration_ms,
        is_note,
        cover_url,
        cover_local_path: String::new(),
        video_no_wm_url,
        video_local_path: String::new(),
        image_urls,
        stats,
        create_time,
        fetched_at: baize_common::jianmu::now_unix_secs(),
        transcript: String::new(),
        transcribe_engine: String::new(),
        hook_3s: String::new(),
        breakdown_md: String::new(),
        pushed_gzh_note: String::new(),
    })
}

/// Resolve any Douyin share text, `v.douyin.com` short link, web URL, or bare `aweme_id`
/// into a complete `VideoCard` with no-watermark MP4 URL and 4-way stats.
pub fn resolve_video(input: &str) -> Result<VideoCard> {
    let target = extract_douyin_target(input)?;
    let (aweme_id, is_note) = match target {
        DouyinTarget::AwemeId { id, is_note } => (id, is_note),
        DouyinTarget::ShortUrl(short) => {
            let resp = http_get(&short, &[("User-Agent", UA_MOBILE)], false)
                .with_context(|| format!("展开抖音短链失败：{short}"))?;
            let loc = resp
                .location
                .ok_or_else(|| anyhow!("抖音短链未返回跳转地址（HTTP {}）", resp.status))?;
            match extract_douyin_target(&loc)? {
                DouyinTarget::AwemeId { id, is_note } => (id, is_note),
                DouyinTarget::ShortUrl(_) => bail!("短链跳转后仍未包含作品 ID：{loc}"),
            }
        }
    };
    let clean_id = validate_aweme_id(&aweme_id)?;

    // Try video share page first (works for both video and most notes), then note share page
    let urls = if is_note {
        [
            format!("https://www.iesdouyin.com/share/note/{clean_id}/"),
            format!("https://www.iesdouyin.com/share/video/{clean_id}/"),
        ]
    } else {
        [
            format!("https://www.iesdouyin.com/share/video/{clean_id}/"),
            format!("https://www.iesdouyin.com/share/note/{clean_id}/"),
        ]
    };

    let mut last_err = None;
    for url in urls {
        match http_get(&url, &[("User-Agent", UA_MOBILE)], true) {
            Ok(resp) if resp.status == 200 => {
                let html = resp.text();
                match extract_router_data(&html)
                    .and_then(|rd| parse_router_data_to_card(&clean_id, is_note, &rd))
                {
                    Ok(card) => return Ok(card),
                    Err(e) => last_err = Some(e),
                }
            }
            Ok(resp) => last_err = Some(anyhow!("分享页返回 HTTP {}", resp.status)),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow!("解析抖音作品失败：{clean_id}")))
}

/// Download no-watermark MP4 video + cover image into `/home/files/douyin/{videos,covers}/`.
pub fn download_card_media(home: &Path, card: &mut VideoCard) -> Result<(u64, bool)> {
    let id = validate_aweme_id(&card.aweme_id)?;
    let mut video_bytes = 0u64;

    if !card.video_no_wm_url.is_empty() && !card.is_note {
        let vpath = videos_dir(home).join(format!("{id}.mp4"));
        let (sz, _) = http_download_to_file(&card.video_no_wm_url, UA_MOBILE, &vpath, 80 * 1024 * 1024)
            .context("下载无水印 MP4 失败")?;
        // Sanity check MP4 `ftyp` magic box in bytes 4..8 without loading the entire video into RAM
        if let Ok(mut f) = fs::File::open(&vpath) {
            use std::io::Read;
            let mut head = [0u8; 8];
            if f.read_exact(&mut head).is_ok() && &head[4..8] != b"ftyp" {
                let _ = fs::remove_file(&vpath);
                bail!("下载内容不是有效 MP4 文件（链接可能已过期，请重新解析）");
            }
        }
        card.video_local_path = vpath.to_string_lossy().to_string();
        video_bytes = sz;
    }

    let mut cover_ok = false;
    if !card.cover_url.is_empty() {
        let cpath = covers_dir(home).join(format!("{id}.jpg"));
        if http_download_to_file(&card.cover_url, UA_MOBILE, &cpath, 8 * 1024 * 1024).is_ok() {
            card.cover_local_path = cpath.to_string_lossy().to_string();
            cover_ok = true;
        }
    }
    Ok((video_bytes, cover_ok))
}

fn extract_ids_from_text(text: &str, seen: &mut HashSet<String>, out: &mut Vec<String>) {
    for marker in ["/video/", "/note/"] {
        let mut rest = text;
        while let Some(pos) = rest.find(marker) {
            let after = &rest[pos + marker.len()..];
            let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 18 && digits.len() <= 20 && seen.insert(digits.clone()) {
                out.push(digits);
            }
            rest = after;
        }
    }
}

/// Discover live Douyin videos for a topic via local `diting /search`, then enrich each video
/// via `iesdouyin` share page in parallel.
pub fn search_videos(query: &str, limit: usize) -> Result<Vec<VideoCard>> {
    let q = query.trim();
    if q.is_empty() {
        bail!("搜索关键词不能为空");
    }
    let want = limit.clamp(1, 6);
    let diting_base = std::env::var("DITING_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_DITING_URL.to_string());
    let search_url = format!("{}/search", diting_base.trim_end_matches('/'));

    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    for query_str in [
        format!("douyin.com/video {q}"),
        format!("抖音 {q} douyin.com/video"),
    ] {
        if ids.len() >= want * 2 {
            break;
        }
        let payload = json!({ "q": query_str });
        if let Ok(resp) = http_post_json(&search_url, &[], &payload)
            && resp.status == 200
            && let Ok(val) = serde_json::from_str::<Value>(&resp.text())
            && let Some(arr) = val.get("results").and_then(|v| v.as_array())
        {
            for it in arr {
                if let Some(u) = it.get("url").and_then(|v| v.as_str()) {
                    extract_ids_from_text(u, &mut seen, &mut ids);
                }
                if let Some(s) = it.get("snippet").and_then(|v| v.as_str()) {
                    extract_ids_from_text(s, &mut seen, &mut ids);
                }
            }
        }
    }

    if ids.is_empty() {
        return Ok(Vec::new());
    }
    ids.truncate(want + 2);

    // Enrich discovered IDs in parallel
    let handles: Vec<_> = ids
        .into_iter()
        .map(|id| std::thread::spawn(move || resolve_video(&id)))
        .collect();

    let mut cards = Vec::new();
    for h in handles {
        if let Ok(Ok(card)) = h.join() {
            cards.push(card);
            if cards.len() >= want {
                break;
            }
        }
    }
    // Sort highest engagement first
    cards.sort_by_key(|c| std::cmp::Reverse(c.stats.digg_count));
    Ok(cards)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_router_data_video_and_rewrites_playwm_to_no_watermark_play() {
        let sample_html = r#"<html><script>window._ROUTER_DATA = {"loaderData":{"video_(id)/page":{"videoInfoRes":{"item_list":[{"aweme_id":"7620758508463607074","desc":"颠覆认知！#AI #健康科普","author":{"nickname":"心中有术","sec_uid":"MS4wLjAB"},"create_time":1790000000,"statistics":{"digg_count":107614,"comment_count":3582,"collect_count":40829,"share_count":101668},"video":{"duration":455669,"cover":{"url_list":["https://p3.douyinpic.com/cover.jpeg"]},"play_addr":{"url_list":["https://aweme.snssdk.com/aweme/v1/playwm/?video_id=v123"]}}}]}}}};</script></html>"#;
        let rd = extract_router_data(sample_html).unwrap();
        let card = parse_router_data_to_card("7620758508463607074", false, &rd).unwrap();
        assert_eq!(card.aweme_id, "7620758508463607074");
        assert_eq!(card.author_name, "心中有术");
        assert_eq!(card.hashtags, vec!["AI", "健康科普"]);
        assert_eq!(card.stats.digg_count, 107614);
        assert_eq!(
            card.video_no_wm_url,
            "https://aweme.snssdk.com/aweme/v1/play/?video_id=v123"
        );
        assert!(!card.is_note);

        // Negative: missing item_list returns clean error
        let empty = r#"<html><script>window._ROUTER_DATA = {"loaderData":{"video_(id)/page":{"videoInfoRes":{"item_list":[]}}}};</script></html>"#;
        let rd2 = extract_router_data(empty).unwrap();
        assert!(parse_router_data_to_card("7620758508463607074", false, &rd2).is_err());
    }
}
