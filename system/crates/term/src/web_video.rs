//! Generic `diting`-powered Web Video Page Resolver, Dynamic Stream Sniffer & Watch History.
//!
//! Zero site-specific decryption or domain hardcoding:
//! 1. Direct media links (`.mp4`, `.mkv`, `.webm`, `.m3u8`) short-circuit straight to playback.
//! 2. Web pages (drama/movie detail pages, play pages, embedded players) are parsed via local
//!    `diting` (`http://127.0.0.1:8089/fetch`) to extract title, poster cover, description,
//!    and heuristically clustered playback sources + episode lists.
//! 3. When the user taps an episode, a one-shot `diting` session (`/session/create` -> `/preload`
//!    hook -> `/navigate` -> poll `/network` + `/eval` -> `/close`) executes the page's own JS
//!    in V8 and captures the resolved CDN `.mp4` / `.m3u8` / `.mkv` stream URL + required headers.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::media_http::{
    apply_media_headers, fetch_url_bytes, media_client_candidates, parse_content_range_total,
    remember_host_proxy_pref, resolve_relative_url, DEFAULT_MEDIA_UA,
};

const DITING_HTTP_BASE: &str = "http://127.0.0.1:8089";
const MAX_WEB_HISTORY: usize = 30;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebEpisode {
    pub title: String,
    pub play_url: String,
    pub order: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSource {
    pub name: String,
    pub episodes: Vec<WebEpisode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebVideoPage {
    pub page_url: String,
    pub title: String,
    pub cover: String,
    pub desc: String,
    pub sources: Vec<WebSource>,
    #[serde(default)]
    pub last_ep_url: String,
    #[serde(default)]
    pub last_ep_title: String,
    #[serde(default)]
    pub last_pos_ms: u64,
    #[serde(default)]
    pub last_dur_ms: u64,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedStream {
    pub stream_url: String,
    /// `"http_range"` (MP4/MOV/MKV/WebM) or `"hls"` (M3U8)
    pub stream_kind: String,
    pub headers: Vec<(String, String)>,
    pub content_type: String,
    pub size_bytes: u64,
    pub probe_label: String,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn validate_http_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("请输入视频网页链接或直链地址".into());
    }
    let normalized = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.contains('.') && !trimmed.contains(' ') {
        format!("https://{trimmed}")
    } else {
        return Err("链接必须以 http:// 或 https:// 开头".into());
    };
    if normalized.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("链接不能包含空格或控制字符".into());
    }
    Ok(normalized)
}

fn diting_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(5))
        .build()
        .map_err(|e| format!("初始化 diting 客户端失败：{e}"))
}

fn diting_base() -> String {
    std::env::var("DITING_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DITING_HTTP_BASE.to_string())
}

fn diting_post(path: &str, body: &Value, timeout_secs: u64) -> Result<Value, String> {
    let client = diting_client(timeout_secs)?;
    let url = format!("{}{}", diting_base(), path);
    let resp = client
        .post(&url)
        .json(body)
        .send()
        .map_err(|e| format!("无法连接本机 diting 引擎（{url}）：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("diting {path} 返回 HTTP {}", resp.status().as_u16()));
    }
    resp.json::<Value>()
        .map_err(|e| format!("解析 diting {path} 响应失败：{e}"))
}

fn diting_get(path: &str, timeout_secs: u64) -> Result<Value, String> {
    let client = diting_client(timeout_secs)?;
    let url = format!("{}{}", diting_base(), path);
    let resp = client
        .get(&url)
        .send()
        .map_err(|e| format!("无法连接本机 diting 引擎（{url}）：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("diting {path} 返回 HTTP {}", resp.status().as_u16()));
    }
    resp.json::<Value>()
        .map_err(|e| format!("解析 diting {path} 响应失败：{e}"))
}

/// Detect obvious direct video/playlist URLs by path extension (ignoring query string).
pub fn classify_direct_media_ext(url: &str) -> Option<&'static str> {
    let clean = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    if clean.ends_with(".m3u8") {
        Some("hls")
    } else if clean.ends_with(".mp4")
        || clean.ends_with(".m4v")
        || clean.ends_with(".mov")
        || clean.ends_with(".mkv")
        || clean.ends_with(".webm")
    {
        Some("http_range")
    } else {
        None
    }
}

fn is_non_media_asset_url(url: &str) -> bool {
    let clean = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    [
        ".js", ".css", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".ico", ".woff", ".woff2",
        ".ttf", ".html", ".htm", ".php", ".json", ".txt", ".xml", ".map",
    ]
    .iter()
    .any(|ext| clean.ends_with(ext))
}

fn html_decode(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn strip_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    html_decode(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Extract an HTML attribute value (case-insensitive key) from a tag header slice `<tag ...>`.
fn extract_attr(tag: &str, attr_name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{}=", attr_name.to_ascii_lowercase());
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find(&needle) {
        let pos = search_from + rel;
        // Require boundary before attribute name (whitespace or `<`)
        if pos > 0 {
            let prev = lower.as_bytes()[pos - 1];
            if !prev.is_ascii_whitespace() && prev != b'<' && prev != b'/' {
                search_from = pos + needle.len();
                continue;
            }
        }
        let val_start = pos + needle.len();
        let rest = tag[val_start..].trim_start();
        if let Some(q) = rest.chars().next()
            && (q == '"' || q == '\'')
        {
            let inner = &rest[1..];
            if let Some(end) = inner.find(q) {
                return Some(html_decode(&inner[..end]));
            }
        } else {
            let end = rest
                .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
                .unwrap_or(rest.len());
            if end > 0 {
                return Some(html_decode(&rest[..end]));
            }
        }
        search_from = val_start;
    }
    None
}

fn find_tags_open<'a>(html: &'a str, tag_name: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let lower = html.to_ascii_lowercase();
    let pat = format!("<{}", tag_name.to_ascii_lowercase());
    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find(&pat) {
        let start = pos + rel;
        let after_name = start + pat.len();
        if let Some(&next_b) = lower.as_bytes().get(after_name)
            && !next_b.is_ascii_whitespace()
            && next_b != b'>'
            && next_b != b'/'
        {
            pos = after_name;
            continue;
        }
        if let Some(end_rel) = html[start..].find('>') {
            out.push(&html[start..=start + end_rel]);
            pos = start + end_rel + 1;
        } else {
            break;
        }
    }
    out
}

fn find_tag_inner_all(html: &str, tag_name: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let lower = html.to_ascii_lowercase();
    let open_pat = format!("<{}", tag_name.to_ascii_lowercase());
    let close_pat = format!("</{}>", tag_name.to_ascii_lowercase());
    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find(&open_pat) {
        let start = pos + rel;
        let after = start + open_pat.len();
        if let Some(&nb) = lower.as_bytes().get(after)
            && !nb.is_ascii_whitespace()
            && nb != b'>'
        {
            pos = after;
            continue;
        }
        let Some(gt_rel) = html[start..].find('>') else {
            break;
        };
        let open_tag = &html[start..=start + gt_rel];
        let body_start = start + gt_rel + 1;
        let Some(close_rel) = lower[body_start..].find(&close_pat) else {
            pos = body_start;
            continue;
        };
        let body = &html[body_start..body_start + close_rel];
        out.push((open_tag.to_string(), body.to_string()));
        pos = body_start + close_rel + close_pat.len();
    }
    out
}

fn clean_movie_title(raw: &str) -> String {
    let s = strip_html_tags(raw);
    let s = s.trim();
    if let Some(inner) = s
        .strip_prefix('《')
        .and_then(|r| r.split('》').next())
        .map(str::trim)
        .filter(|x| !x.is_empty())
    {
        return inner.to_string();
    }
    // Strip common site suffixes (`_高清免费在线观看_xxx`, ` - xxx影视`)
    for sep in ["_电视剧", "_电影", "_动漫", "_综艺", "_高清", "_全集", "_在线观看", " - ", " | "] {
        if let Some(prefix) = s.split(sep).next() {
            let p = prefix.trim().trim_matches(['《', '》']);
            if !p.is_empty() && p.chars().count() >= 1 {
                return p.to_string();
            }
        }
    }
    s.trim_matches(['《', '》']).to_string()
}

/// Extract source tab labels (e.g. `线路1`, `线路2`, `蓝光`) from `.from_list` / playlist headers.
fn extract_source_tab_names(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    for marker in ["from_list", "play_tab", "playlist_tab", "nav-tabs", "module-tab"] {
        if let Some(idx) = lower.find(marker) {
            let slice = &html[idx..html.len().min(idx + 3000)];
            if let Some(end_ul) = slice.to_ascii_lowercase().find("</ul>").or_else(|| slice.to_ascii_lowercase().find("</div>")) {
                let block = &slice[..end_ul];
                let mut names = Vec::new();
                for (_, body) in find_tag_inner_all(block, "li") {
                    let t = strip_html_tags(&body);
                    if !t.is_empty() && t.chars().count() <= 16 {
                        names.push(t);
                    }
                }
                if !names.is_empty() {
                    return names;
                }
            }
        }
    }
    Vec::new()
}

/// Extract `(cluster_key, source_ord, ep_ord)` from a play-page path such as:
/// - `/play/50412-1-33.html` -> `("/play/50412", 1, 33)`
/// - `/vodplay/12345-2-5/`   -> `("/vodplay/12345", 2, 5)`
/// - `/watch/abc/ep-12.html` -> `("/watch/abc/ep", 1, 12)`
fn classify_episode_href(href: &str) -> Option<(String, u32, u32)> {
    let clean = href.split(['?', '#']).next().unwrap_or("");
    let lower = clean.to_ascii_lowercase();
    // Strip trailing `.html` / `.htm` / `/`
    let stem = lower
        .trim_end_matches('/')
        .trim_end_matches(".html")
        .trim_end_matches(".htm");
    // Only consider paths that look like playback / episode routes
    let looks_play = stem.contains("play")
        || stem.contains("watch")
        || stem.contains("episode")
        || stem.contains("/ep")
        || stem.contains("/v/");
    if !looks_play {
        return None;
    }

    // Pattern 1: `<prefix>/<id>-<src>-<ep>` (standard MacCMS / AppleCMS / Saohuo layout!)
    if let Some(slash) = stem.rfind('/') {
        let dir = &stem[..slash];
        let seg = &stem[slash + 1..];
        let parts: Vec<&str> = seg.split(['-', '_']).collect();
        if parts.len() >= 3
            && let (Ok(ep), Ok(src)) = (
                parts[parts.len() - 1].parse::<u32>(),
                parts[parts.len() - 2].parse::<u32>(),
            )
            && parts[..parts.len() - 2].iter().all(|p| !p.is_empty())
        {
            let key = format!("{dir}/{}", parts[..parts.len() - 2].join("-"));
            return Some((key, src, ep));
        }
        if parts.len() == 2
            && let Ok(ep) = parts[1].parse::<u32>()
            && !parts[0].is_empty()
        {
            let key = format!("{dir}/{}", parts[0]);
            return Some((key, 1, ep));
        }
    }
    None
}

fn extract_hero_cover(html: &str, base_url: &str, title: &str) -> String {
    // 1. `<meta property="og:image" content="...">`
    for tag in find_tags_open(html, "meta") {
        let prop = extract_attr(tag, "property")
            .or_else(|| extract_attr(tag, "name"))
            .unwrap_or_default()
            .to_ascii_lowercase();
        if (prop == "og:image" || prop == "twitter:image")
            && let Some(c) = extract_attr(tag, "content")
            && !c.trim().is_empty()
            && !c.starts_with("data:")
        {
            return resolve_relative_url(base_url, &c);
        }
    }
    // 2. `<img ... alt="<title>" data-original|data-src|src="...">`
    if !title.is_empty() {
        for tag in find_tags_open(html, "img") {
            let alt = extract_attr(tag, "alt").unwrap_or_default();
            if alt.trim() == title || (!alt.is_empty() && alt.contains(title)) {
                for a in ["data-original", "data-src", "src"] {
                    if let Some(u) = extract_attr(tag, a)
                        && !u.trim().is_empty()
                        && !u.starts_with("data:")
                    {
                        return resolve_relative_url(base_url, &u);
                    }
                }
            }
        }
    }
    // 3. `background-image:url(...)` in hero block
    let lower = html.to_ascii_lowercase();
    if let Some(idx) = lower.find("background-image:url(") {
        let rest = &html[idx + "background-image:url(".len()..];
        if let Some(end) = rest.find(')') {
            let u = rest[..end].trim().trim_matches(['"', '\'']);
            if !u.is_empty() && !u.starts_with("data:") {
                return resolve_relative_url(base_url, u);
            }
        }
    }
    String::new()
}

fn extract_description(html: &str) -> String {
    for tag in find_tags_open(html, "meta") {
        let name = extract_attr(tag, "name")
            .or_else(|| extract_attr(tag, "property"))
            .unwrap_or_default()
            .to_ascii_lowercase();
        if (name == "og:description" || name == "description")
            && let Some(c) = extract_attr(tag, "content")
        {
            let clean = strip_html_tags(&c);
            if !clean.is_empty() {
                return clean.chars().take(180).collect();
            }
        }
    }
    String::new()
}

fn extract_player_iframes(html: &str, base_url: &str) -> Vec<String> {
    let mut scored: Vec<(i32, String)> = Vec::new();
    let mut seen = HashSet::new();
    for tag in find_tags_open(html, "iframe") {
        let Some(src) = extract_attr(tag, "src").or_else(|| extract_attr(tag, "data-src")) else {
            continue;
        };
        let s = src.trim();
        if s.is_empty() || s.starts_with("about:") || s.starts_with("javascript:") {
            continue;
        }
        let abs = resolve_relative_url(base_url, s);
        let lower = abs.to_ascii_lowercase();
        if lower.contains("google")
            || lower.contains("doubleclick")
            || lower.contains("ads")
            || lower.contains("cnzz")
            || lower.contains("baidu.com/hm")
            || !seen.insert(abs.clone())
        {
            continue;
        }
        let mut score = 0i32;
        for kw in ["player", "play", "jx", "parse", "embed", "video", "m3u8", "url="] {
            if lower.contains(kw) {
                score += 10;
            }
        }
        scored.push((score, abs));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().map(|(_, u)| u).collect()
}

fn extract_inline_media_urls(html: &str, base_url: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for tag_name in ["video", "source"] {
        for tag in find_tags_open(html, tag_name) {
            if let Some(src) = extract_attr(tag, "src")
                && !src.trim().is_empty()
                && !src.starts_with("blob:")
            {
                let abs = resolve_relative_url(base_url, &src);
                if seen.insert(abs.clone()) {
                    out.push(abs);
                }
            }
        }
    }
    // Scan quoted literal URLs ending with `.m3u8` or `.mp4`
    for quote in ['"', '\''] {
        for seg in html.split(quote) {
            let s = seg.trim();
            if (s.starts_with("http://") || s.starts_with("https://"))
                && s.len() <= 1024
                && !s.contains(' ')
                && classify_direct_media_ext(s).is_some()
            {
                let unescaped = s.replace("\\/", "/");
                if seen.insert(unescaped.clone()) {
                    out.push(unescaped);
                }
            }
        }
    }
    out
}

/// Pure HTML parser producing a `WebVideoPage` from fetched HTML (unit-testable offline!).
pub fn parse_video_page_html(page_url: &str, html: &str) -> Result<WebVideoPage, String> {
    let h1_title = find_tag_inner_all(html, "h1")
        .into_iter()
        .map(|(_, body)| clean_movie_title(&body))
        .find(|s| !s.is_empty());
    let doc_title = find_tag_inner_all(html, "title")
        .into_iter()
        .map(|(_, body)| clean_movie_title(&body))
        .find(|s| !s.is_empty());
    let title = h1_title
        .or(doc_title)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "在线视频".into());

    let cover = extract_hero_cover(html, page_url, &title);
    let desc = extract_description(html);
    let tab_names = extract_source_tab_names(html);

    // Collect episode candidates clustered by (prefix_key, source_id)
    let mut clusters: HashMap<String, BTreeMap<u32, BTreeMap<u32, WebEpisode>>> = HashMap::new();
    for (open_tag, body) in find_tag_inner_all(html, "a") {
        let Some(href) = extract_attr(&open_tag, "href") else {
            continue;
        };
        let Some((cluster_key, src_id, ep_num)) = classify_episode_href(&href) else {
            continue;
        };
        let abs = resolve_relative_url(page_url, &href);
        let label = strip_html_tags(&body);
        let ep_title = if label.is_empty() {
            format!("第{ep_num}集")
        } else if label.chars().all(|c| c.is_ascii_digit()) {
            format!("第{label}集")
        } else {
            label.chars().take(24).collect()
        };
        let src_map = clusters
            .entry(cluster_key)
            .or_default()
            .entry(src_id)
            .or_default();
        // Prefer entries with a descriptive text label over empty-text cover overlay links
        let replace = match src_map.get(&ep_num) {
            None => true,
            Some(prev) => prev.title.starts_with('第') && !label.is_empty() && !label.chars().all(|c| c.is_ascii_digit()),
        };
        if replace {
            src_map.insert(
                ep_num,
                WebEpisode {
                    title: ep_title,
                    play_url: abs,
                    order: ep_num,
                },
            );
        }
    }

    // Pick the dominant cluster (highest total episode count)
    let best_cluster = clusters
        .into_values()
        .max_by_key(|src_map| src_map.values().map(|eps| eps.len()).sum::<usize>());

    let mut sources = Vec::new();
    if let Some(src_map) = best_cluster {
        for (idx, (src_id, ep_map)) in src_map.into_iter().enumerate() {
            let episodes: Vec<WebEpisode> = ep_map.into_values().collect();
            if episodes.is_empty() {
                continue;
            }
            let name = tab_names
                .get(idx)
                .cloned()
                .unwrap_or_else(|| format!("线路 {src_id}"));
            sources.push(WebSource { name, episodes });
        }
    }

    // Single-video play page fallback (page directly contains <video>, .m3u8/.mp4, player <iframe>, or JS player)
    if sources.is_empty() {
        let has_inline = !extract_inline_media_urls(html, page_url).is_empty();
        let has_iframe = !extract_player_iframes(html, page_url).is_empty();
        let lo = html.to_ascii_lowercase();
        let has_js_player = lo.contains("<video")
            || lo.contains("artplayer")
            || lo.contains("dplayer")
            || lo.contains("hls.min.js")
            || lo.contains("hls.js")
            || lo.contains("xgplayer")
            || lo.contains("ckplayer")
            || lo.contains("video.min.js");
        if has_inline || has_iframe || has_js_player {
            sources.push(WebSource {
                name: "默认线路".into(),
                episodes: vec![WebEpisode {
                    title: "立即播放".into(),
                    play_url: page_url.to_string(),
                    order: 1,
                }],
            });
        }
    }

    if sources.is_empty() {
        return Err("未在该网页中发现可播放的视频或选集列表".into());
    }

    Ok(WebVideoPage {
        page_url: page_url.to_string(),
        title,
        cover,
        desc,
        sources,
        last_ep_url: String::new(),
        last_ep_title: String::new(),
        last_pos_ms: 0,
        last_dur_ms: 0,
        updated_at: now_unix_secs(),
    })
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Download a remote poster cover into an inline `data:image/...;base64,...` URL so sandboxed
/// local `diting-ui` apps render crisp poster artwork with zero external subresource fetches.
fn fetch_cover_data_url(cover_url: &str, referer: &str) -> Option<String> {
    let u = cover_url.trim();
    if u.is_empty() || u.starts_with("data:") {
        return None;
    }
    let hdrs = if referer.is_empty() {
        Vec::new()
    } else {
        vec![("Referer".into(), referer.to_string())]
    };
    let (bytes, _, ct) = fetch_url_bytes(u, &hdrs, 8, 180 * 1024).ok()?;
    if bytes.len() < 32 {
        return None;
    }
    let mime = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if ct.to_ascii_lowercase().starts_with("image/") {
        ct.split(';').next().unwrap_or("image/jpeg").trim()
    } else {
        return None;
    };
    Some(format!("data:{mime};base64,{}", base64_encode(&bytes)))
}

/// Resolve any user-entered URL (movie detail page, play page, or direct MP4/M3U8) via `diting`
/// and save/merge it into `/home/videos/web_history.json`.
pub fn resolve_web_page(home_dir: &Path, raw_url: &str) -> Result<WebVideoPage, String> {
    let url = validate_http_url(raw_url)?;

    // Fast path: direct MP4 / MKV / WebM / M3U8 URL
    if classify_direct_media_ext(&url).is_some() {
        let fname = url
            .split(['?', '#'])
            .next()
            .unwrap_or(&url)
            .rsplit('/')
            .next()
            .unwrap_or("在线视频");
        let page = WebVideoPage {
            page_url: url.clone(),
            title: fname.to_string(),
            cover: String::new(),
            desc: "直链视频流".into(),
            sources: vec![WebSource {
                name: "直链".into(),
                episodes: vec![WebEpisode {
                    title: "立即播放".into(),
                    play_url: url,
                    order: 1,
                }],
            }],
            last_ep_url: String::new(),
            last_ep_title: String::new(),
            last_pos_ms: 0,
            last_dur_ms: 0,
            updated_at: now_unix_secs(),
        };
        let merged = upsert_web_history(home_dir, page);
        return Ok(merged);
    }

    // Fetch webpage HTML via local `diting`
    let resp = diting_post(
        "/fetch",
        &json!({
            "url": url,
            "format": "html",
            "max_chars": 150000,
        }),
        25,
    )?;
    if let Some(st) = resp.get("status").and_then(|v| v.as_u64())
        && st >= 400
    {
        return Err(format!("目标网页暂时不可用（HTTP {st}）"));
    }
    let final_url = resp
        .get("url")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&url);
    let html = resp
        .get("content")
        .or_else(|| resp.get("html"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if html.trim().is_empty() {
        let err = resp
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("网页返回为空");
        return Err(format!("diting 获取网页失败：{err}"));
    }

    let mut page = parse_video_page_html(final_url, html)?;
    if let Some(data_url) = fetch_cover_data_url(&page.cover, final_url) {
        page.cover = data_url;
    }
    Ok(upsert_web_history(home_dir, page))
}

/// Probe a candidate stream URL via direct-first HTTP (with reachable-proxy failover) to verify
/// reachability, determine exact stream type (`"hls"` vs `"http_range"`), content-type, total
/// size, and whether `Referer` is required.
fn probe_candidate_stream(
    url: &str,
    referer: &str,
    fallback_referer: &str,
) -> Result<ResolvedStream, String> {
    let mut header_sets: Vec<Vec<(String, String)>> = vec![vec![(
        "User-Agent".into(),
        DEFAULT_MEDIA_UA.into(),
    )]];
    if !referer.is_empty() {
        header_sets.push(vec![
            ("User-Agent".into(), DEFAULT_MEDIA_UA.into()),
            ("Referer".into(), referer.to_string()),
        ]);
    }
    if !fallback_referer.is_empty() && fallback_referer != referer {
        header_sets.push(vec![
            ("User-Agent".into(), DEFAULT_MEDIA_UA.into()),
            ("Referer".into(), fallback_referer.to_string()),
        ]);
    }

    let is_likely_hls = classify_direct_media_ext(url) == Some("hls");
    let clients = media_client_candidates(url, 12)?;
    let mut last_err = String::new();

    for (via_proxy, client) in clients {
        for hdrs in &header_sets {
            let mut try_range = !is_likely_hls;
            for _attempt in 0..2 {
                let mut rb = client.get(url);
                if try_range {
                    rb = rb.header("Range", "bytes=0-1023");
                }
                let req = apply_media_headers(rb, hdrs);
                match req.send() {
                    Ok(resp) => {
                        let status = resp.status().as_u16();
                        if status == 416 && try_range {
                            try_range = false;
                            continue;
                        }
                        if status != 200 && status != 206 {
                            last_err = format!("HTTP {status}");
                            break;
                        }
                        let final_url = resp.url().to_string();
                        let ct = resp
                            .headers()
                            .get(reqwest::header::CONTENT_TYPE)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_string();
                        let size_bytes = if status == 206 {
                            resp.headers()
                                .get(reqwest::header::CONTENT_RANGE)
                                .and_then(|v| v.to_str().ok())
                                .and_then(parse_content_range_total)
                                .or_else(|| resp.content_length())
                                .unwrap_or(0)
                        } else {
                            resp.content_length().unwrap_or(0)
                        };
                        let read_cap = if is_likely_hls { 4096 } else { 1024 };
                        let mut head = Vec::with_capacity(read_cap);
                        let _ = resp.take(read_cap as u64).read_to_end(&mut head);
                        let ct_l = ct.to_ascii_lowercase();
                        let head_str = String::from_utf8_lossy(&head);
                        let is_m3u8 = head_str
                            .trim_start_matches('\u{feff}')
                            .trim_start()
                            .starts_with("#EXTM3U")
                            || ct_l.contains("mpegurl")
                            || classify_direct_media_ext(&final_url) == Some("hls");
                        if is_m3u8 {
                            if via_proxy {
                                remember_host_proxy_pref(&final_url, true);
                            }
                            return Ok(ResolvedStream {
                                stream_url: final_url,
                                stream_kind: "hls".into(),
                                headers: hdrs.clone(),
                                content_type: ct,
                                size_bytes,
                                probe_label: "HLS".into(),
                            });
                        }
                        let is_mp4_magic = head.len() >= 8 && &head[4..8] == b"ftyp";
                        let is_mkv_magic = head.len() >= 4 && head[0..4] == [0x1A, 0x45, 0xDF, 0xA3];
                        let is_video_ct = ct_l.starts_with("video/") || ct_l.contains("octet-stream");
                        if is_mp4_magic || is_mkv_magic || (is_video_ct && size_bytes > 65536) {
                            if via_proxy {
                                remember_host_proxy_pref(&final_url, true);
                            }
                            let probe_label = if is_mkv_magic { "MKV" } else { "MP4" };
                            return Ok(ResolvedStream {
                                stream_url: final_url,
                                stream_kind: "http_range".into(),
                                headers: hdrs.clone(),
                                content_type: ct,
                                size_bytes,
                                probe_label: probe_label.into(),
                            });
                        }
                        last_err = format!("非视频内容（Content-Type: {ct}）");
                        break;
                    }
                    Err(e) => {
                        last_err = e.to_string();
                        break;
                    }
                }
            }
        }
    }
    Err(format!("探测流媒体失败（{last_err}）"))
}

struct DitingSessionGuard {
    sid: String,
}

impl Drop for DitingSessionGuard {
    fn drop(&mut self) {
        let _ = diting_post(&format!("/session/{}/close", self.sid), &json!({}), 5);
    }
}

const PRELOAD_MEDIA_SNIFF_JS: &str = r#"(function(){
  try {
    if (window.__BAIZE_MEDIA__) return;
    window.__BAIZE_MEDIA__ = [];
    var pushUrl = function(u){
      if (typeof u !== 'string') return;
      var s = u.trim();
      if (!s || (!s.startsWith('http://') && !s.startsWith('https://'))) return;
      if (window.__BAIZE_MEDIA__.indexOf(s) < 0) window.__BAIZE_MEDIA__.push(s);
    };
    var desc = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, 'src');
    if (desc && desc.set) {
      Object.defineProperty(HTMLMediaElement.prototype, 'src', {
        configurable: true,
        get: desc.get,
        set: function(v){ pushUrl(v); return desc.set.call(this, v); }
      });
    }
    if (typeof window.fetch === 'function') {
      var origFetch = window.fetch;
      window.fetch = function(input, init){
        try {
          var u = typeof input === 'string' ? input : (input && input.url);
          if (u && (u.indexOf('.m3u8') >= 0 || u.indexOf('.mp4') >= 0 || u.indexOf('.mkv') >= 0)) pushUrl(u);
        } catch(_) {}
        return origFetch.apply(this, arguments).then(function(resp){
          try {
            var ct = (resp.headers && resp.headers.get('content-type')) || '';
            if (ct.indexOf('json') >= 0 || ct.indexOf('text') >= 0) {
              resp.clone().text().then(function(txt){
                if (txt && txt.length < 32768) {
                  var m = txt.match(/https?:\/\/[^"'\s<>\\]+/g);
                  if (m) {
                    for (var i=0; i<m.length; i++) {
                      var cand = m[i].replace(/\\u0026/g, '&');
                      if (cand.indexOf('.m3u8') >= 0 || cand.indexOf('.mp4') >= 0 || cand.indexOf('sign') >= 0 || cand.indexOf('tos-') >= 0 || cand.indexOf('vkey=') >= 0 || cand.indexOf('video') >= 0) {
                        pushUrl(cand);
                      }
                    }
                  }
                }
              }).catch(function(){});
            }
          } catch(_) {}
          return resp;
        });
      };
    }
    if (typeof XMLHttpRequest === 'function' && XMLHttpRequest.prototype) {
      var origOpen = XMLHttpRequest.prototype.open;
      var origSend = XMLHttpRequest.prototype.send;
      XMLHttpRequest.prototype.open = function(method, u) {
        try {
          if (typeof u === 'string' && (u.indexOf('.m3u8') >= 0 || u.indexOf('.mp4') >= 0 || u.indexOf('.mkv') >= 0)) pushUrl(u);
        } catch(_) {}
        return origOpen.apply(this, arguments);
      };
      XMLHttpRequest.prototype.send = function() {
        try {
          this.addEventListener('load', function() {
            try {
              var txt = this.responseText;
              if (txt && txt.length < 32768) {
                var m = txt.match(/https?:\/\/[^"'\s<>\\]+/g);
                if (m) {
                  for (var i = 0; i < m.length; i++) {
                    var cand = m[i].replace(/\\u0026/g, '&');
                    if (cand.indexOf('.m3u8') >= 0 || cand.indexOf('.mp4') >= 0 || cand.indexOf('sign') >= 0 || cand.indexOf('tos-') >= 0 || cand.indexOf('vkey=') >= 0 || cand.indexOf('video') >= 0) {
                      pushUrl(cand);
                    }
                  }
                }
              }
            } catch(_) {}
          });
        } catch(_) {}
        return origSend.apply(this, arguments);
      };
    }
  } catch(_) {}
})();"#;

/// Resolve an episode play page URL into a playable direct CDN `.mp4` / `.m3u8` / `.mkv` stream
/// via local `diting` (`fetch` iframe discovery + one-shot `session` JS execution & network sniff).
pub fn resolve_episode_stream(play_url: &str, page_url: &str) -> Result<ResolvedStream, String> {
    let url = validate_http_url(play_url)?;

    // 1. Direct media URL short-circuit
    if classify_direct_media_ext(&url).is_some() {
        return probe_candidate_stream(&url, page_url, "");
    }

    // 2. Walk up to 2 iframe hops via `diting /fetch` to reach the innermost player page
    let mut cur_url = url.clone();
    let mut referer = if page_url.trim().is_empty() {
        url.clone()
    } else {
        page_url.trim().to_string()
    };
    let mut last_probe_err: Option<String> = None;
    for _hop in 0..2 {
        let resp = diting_post(
            "/fetch",
            &json!({
                "url": cur_url,
                "format": "html",
                "max_chars": 120000,
                "headers": { "Referer": referer },
            }),
            20,
        )?;
        let final_u = resp
            .get("url")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&cur_url)
            .to_string();
        let html = resp
            .get("content")
            .or_else(|| resp.get("html"))
            .and_then(|v| v.as_str())
            .unwrap_or("");

        // Check if HTML directly exposes a playable `<video>` / `.m3u8` / `.mp4` URL
        for cand in extract_inline_media_urls(html, &final_u) {
            match probe_candidate_stream(&cand, &final_u, &referer) {
                Ok(stream) => return Ok(stream),
                Err(e) => {
                    eprintln!("aginx-term: web_video inline probe failed ({e}): {cand}");
                    last_probe_err = Some(e);
                }
            }
        }
        let iframes = extract_player_iframes(html, &final_u);
        if let Some(next_iframe) = iframes.into_iter().next()
            && next_iframe != cur_url
        {
            referer = final_u;
            cur_url = next_iframe;
            continue;
        }
        cur_url = final_u;
        break;
    }

    // 3. Spin up a temporary `diting` session to execute player JS & sniff network requests
    let created = diting_post("/session/create", &json!({ "url": "about:blank" }), 15)?;
    let sid = created
        .get("session_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "diting 创建会话失败".to_string())?
        .to_string();
    let _guard = DitingSessionGuard { sid: sid.clone() };

    let _ = diting_post(
        &format!("/session/{sid}/preload"),
        &json!({ "script": PRELOAD_MEDIA_SNIFF_JS }),
        10,
    );
    let _ = diting_post(
        &format!("/session/{sid}/navigate"),
        &json!({ "url": cur_url }),
        25,
    );

    let mut tried = HashSet::new();
    for _tick in 0..24 {
        let mut candidates: Vec<String> = Vec::new();

        // A. Inspect diting's native network log (catches both .m3u8/.mp4 AND huge CDN streams!)
        if let Ok(net) = diting_get(&format!("/session/{sid}/network"), 8)
            && let Some(reqs) = net.get("requests").and_then(|v| v.as_array())
        {
            for r in reqs {
                let u = r.get("url").and_then(|v| v.as_str()).unwrap_or("");
                if u.is_empty() || u == cur_url || is_non_media_asset_url(u) {
                    continue;
                }
                let err = r.get("error").and_then(|v| v.as_str()).unwrap_or("");
                let ct = r
                    .get("content_type")
                    .or_else(|| r.get("mime_type"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let size = r.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
                let is_oversize_stream =
                    err.contains("exceeded maximum") || err.contains("too large");
                let is_media_ext = classify_direct_media_ext(u).is_some();
                let is_media_ct = ct.starts_with("video/") || ct.contains("mpegurl");
                let is_large_fetch = size > 512 * 1024;
                if is_oversize_stream || is_media_ext || is_media_ct || is_large_fetch {
                    candidates.push(u.to_string());
                }
            }
        }

        // B. Read preload JS hook captures (`window.__BAIZE_MEDIA__` + DOM `<video>`)
        if let Ok(ev) = diting_post(
            &format!("/session/{sid}/eval"),
            &json!({
                "script": "JSON.stringify((window.__BAIZE_MEDIA__||[]).concat(Array.from(document.querySelectorAll('video,source')).map(function(v){return v.src||v.currentSrc||'';}).filter(Boolean)))"
            }),
            8,
        ) && let Some(res_s) = ev.get("result").and_then(|v| v.as_str())
            && let Ok(arr) = serde_json::from_str::<Vec<String>>(res_s)
        {
            for u in arr {
                if !u.is_empty() && !is_non_media_asset_url(&u) {
                    candidates.push(u);
                }
            }
        }

        // Probe newly discovered candidates (first valid video/HLS stream wins immediately!)
        for cand in candidates {
            if !tried.insert(cand.clone()) {
                continue;
            }
            match probe_candidate_stream(&cand, &cur_url, &referer) {
                Ok(stream) => return Ok(stream),
                Err(e) => {
                    eprintln!("aginx-term: web_video sniff probe failed ({e}): {cand}");
                    last_probe_err = Some(e);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(350));
    }

    if let Some(err) = last_probe_err {
        return Err(format!("已嗅探到视频地址但拉流失败（{err}），请切换线路或检查网络"));
    }
    Err("未能在播放页中嗅探到可用视频流（可能线路失效或需切换其它线路）".into())
}

// ============================================================================
// Persistent Web Watch History (`/home/videos/web_history.json`)
// ============================================================================

fn history_path(home_dir: &Path) -> PathBuf {
    home_dir.join("videos/web_history.json")
}

pub fn list_web_history(home_dir: &Path) -> Vec<WebVideoPage> {
    let p = history_path(home_dir);
    let Ok(raw) = fs::read_to_string(&p) else {
        return Vec::new();
    };
    let mut items: Vec<WebVideoPage> = serde_json::from_str(&raw).unwrap_or_default();
    items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    items
}

fn save_web_history(home_dir: &Path, items: &[WebVideoPage]) {
    let p = history_path(home_dir);
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(items) {
        let tmp = p.with_extension("json.tmp");
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(&tmp, &p);
        }
    }
}

fn upsert_web_history(home_dir: &Path, mut page: WebVideoPage) -> WebVideoPage {
    let mut items = list_web_history(home_dir);
    if let Some(pos) = items.iter().position(|x| x.page_url == page.page_url) {
        let prev = items.remove(pos);
        if page.last_ep_url.is_empty() {
            page.last_ep_url = prev.last_ep_url;
            page.last_ep_title = prev.last_ep_title;
            page.last_pos_ms = prev.last_pos_ms;
            page.last_dur_ms = prev.last_dur_ms;
        }
        if page.cover.is_empty() {
            page.cover = prev.cover;
        }
    }
    page.updated_at = now_unix_secs();
    items.insert(0, page.clone());
    items.truncate(MAX_WEB_HISTORY);
    save_web_history(home_dir, &items);
    page
}

pub fn save_watch_progress(
    home_dir: &Path,
    page_url: &str,
    ep_url: &str,
    ep_title: &str,
    pos_ms: u64,
    dur_ms: u64,
) {
    if page_url.trim().is_empty() {
        return;
    }
    let mut items = list_web_history(home_dir);
    if let Some(item) = items.iter_mut().find(|x| x.page_url == page_url) {
        if !ep_url.is_empty() {
            item.last_ep_url = ep_url.to_string();
        }
        if !ep_title.is_empty() {
            item.last_ep_title = ep_title.to_string();
        }
        item.last_pos_ms = pos_ms;
        if dur_ms > 0 {
            item.last_dur_ms = dur_ms;
        }
        item.updated_at = now_unix_secs();
        items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        save_web_history(home_dir, &items);
    }
}

pub fn delete_web_history(home_dir: &Path, page_url: &str) -> Vec<WebVideoPage> {
    let mut items = list_web_history(home_dir);
    items.retain(|x| x.page_url != page_url);
    save_web_history(home_dir, &items);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_video_page_html_extracts_title_cover_sources_and_sorted_episodes() {
        let html = r#"<!doctype html><html><head>
          <title>《新聊斋》电视剧_全集高清免费在线观看_测试站</title>
          <meta name="description" content="大陆 / 2026 / 奇幻古装剧">
        </head><body>
          <div class="v_info"><div class="m_background" style="background-image:url(https://img.test/poster.jpg);"></div></div>
          <h1 class="v_title"><a href="/movie/50412.html">新聊斋</a></h1>
          <ul class="from_list"><li class="current">线路1</li><li>线路2</li></ul>
          <ul class="play_list">
            <li><a href="/play/50412-1-1.html"></a></li>
            <li><a href="/play/50412-1-3.html">3</a></li>
            <li><a href="/play/50412-1-2.html">2</a></li>
            <li><a href="/play/50412-1-1.html">1</a></li>
            <li><a href="/play/50412-2-2.html">第2集</a></li>
            <li><a href="/play/50412-2-1.html">第1集</a></li>
          </ul>
        </body></html>"#;

        let page = parse_video_page_html("https://example.vip/movie/50412.html", html).unwrap();
        assert_eq!(page.title, "新聊斋");
        assert_eq!(page.cover, "https://img.test/poster.jpg");
        assert_eq!(page.sources.len(), 2);
        assert_eq!(page.sources[0].name, "线路1");
        assert_eq!(page.sources[0].episodes.len(), 3);
        assert_eq!(page.sources[0].episodes[0].title, "第1集");
        assert_eq!(
            page.sources[0].episodes[0].play_url,
            "https://example.vip/play/50412-1-1.html"
        );
        assert_eq!(page.sources[0].episodes[2].order, 3);
        assert_eq!(page.sources[1].name, "线路2");
        assert_eq!(page.sources[1].episodes.len(), 2);

        // Negative: plain article HTML without video/episodes returns clear error
        let plain = "<html><head><title>普通文章</title></head><body><h1>新闻</h1><p>正文</p></body></html>";
        assert!(parse_video_page_html("https://example.com/news/1", plain).is_err());
    }

    #[test]
    fn web_history_persists_and_updates_watch_progress_cleanly() {
        let root = std::env::temp_dir().join(format!("baize-webvid-hist-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let page = WebVideoPage {
            page_url: "https://example.vip/movie/1.html".into(),
            title: "测试剧集".into(),
            cover: "https://img.test/c.jpg".into(),
            desc: "简介".into(),
            sources: vec![WebSource {
                name: "线路1".into(),
                episodes: vec![WebEpisode {
                    title: "第1集".into(),
                    play_url: "https://example.vip/play/1-1-1.html".into(),
                    order: 1,
                }],
            }],
            last_ep_url: String::new(),
            last_ep_title: String::new(),
            last_pos_ms: 0,
            last_dur_ms: 0,
            updated_at: 0,
        };
        let saved = upsert_web_history(&root, page);
        assert_eq!(saved.title, "测试剧集");

        save_watch_progress(
            &root,
            "https://example.vip/movie/1.html",
            "https://example.vip/play/1-1-1.html",
            "第1集",
            125_000,
            2_700_000,
        );
        let list = list_web_history(&root);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].last_ep_title, "第1集");
        assert_eq!(list[0].last_pos_ms, 125_000);
        assert_eq!(list[0].last_dur_ms, 2_700_000);

        let after_del = delete_web_history(&root, "https://example.vip/movie/1.html");
        assert!(after_del.is_empty());

        let _ = fs::remove_dir_all(&root);
    }
}
