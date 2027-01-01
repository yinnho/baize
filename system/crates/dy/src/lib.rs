//! `aginx-dy` — Pure-Rust Douyin Assistant engine for baize.
//!
//! Unifies three flagship workflows:
//! 1. Anti-algorithm intelligence radar (`fetch_trending`, `search_videos`, watch topics)
//! 2. 30-second viral video breakdown (`parse_and_save`, no-watermark download, pure-Rust on-device ASR transcript)
//! 3. Douyin → WeChat Official Account cross-platform content pipeline (cover + verbatim transcript → `gzh_post`)

pub mod api;
pub mod auto_reply;
pub mod creator;
pub mod dm;
pub mod http;
pub mod store;
pub mod transcribe;

use std::path::Path;

use anyhow::{bail, Result};
use serde::Serialize;

use crate::api::{download_card_media, fetch_trending, resolve_video, search_videos, TrendingReport};
use crate::store::{
    add_radar_topic, delete_card, has_cookie, list_cards, load_card, load_radar,
    remove_radar_topic, save_card, RadarConfig, VideoCard,
};
use crate::transcribe::transcribe_mp4;

#[derive(Debug, Clone, Serialize)]
pub struct ParseOutcome {
    pub card: VideoCard,
    pub downloaded_bytes: u64,
    pub cover_saved: bool,
    pub transcript_error: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RadarScanReport {
    pub topics: Vec<String>,
    pub matched_hot: Vec<crate::api::HotItem>,
    pub trending_active_time: String,
    pub topic_videos: Vec<VideoCard>,
}

/// Parse a Douyin share text / `v.douyin.com` short link / web URL / `aweme_id`, persist it in
/// `/home/dy/library/`, and optionally download no-watermark MP4 + cover and extract spoken transcript.
pub fn parse_and_save(
    home: &Path,
    input: &str,
    download: bool,
    transcribe: bool,
) -> Result<ParseOutcome> {
    let mut card = resolve_video(input)?;
    // Preserve prior breakdown/transcript if re-parsing an existing card
    if let Ok(prev) = load_card(home, &card.aweme_id) {
        if !prev.transcript.is_empty() {
            card.transcript = prev.transcript;
            card.transcribe_engine = prev.transcribe_engine;
        }
        if !prev.hook_3s.is_empty() {
            card.hook_3s = prev.hook_3s;
        }
        if !prev.breakdown_md.is_empty() {
            card.breakdown_md = prev.breakdown_md;
        }
        if !prev.pushed_gzh_note.is_empty() {
            card.pushed_gzh_note = prev.pushed_gzh_note;
        }
        if !prev.video_local_path.is_empty() {
            card.video_local_path = prev.video_local_path;
        }
        if !prev.cover_local_path.is_empty() {
            card.cover_local_path = prev.cover_local_path;
        }
    }

    let mut downloaded_bytes = 0u64;
    let mut cover_saved = !card.cover_local_path.is_empty();

    if download || transcribe {
        let (vb, cov) = download_card_media(home, &mut card)?;
        downloaded_bytes = vb;
        cover_saved = cov;
    }

    let mut transcript_error = String::new();
    if transcribe && !card.video_local_path.is_empty() {
        match transcribe_mp4(Path::new(&card.video_local_path)) {
            Ok((text, engine)) => {
                card.transcript = text;
                card.transcribe_engine = engine;
            }
            Err(e) => {
                transcript_error = e.to_string();
            }
        }
    } else if transcribe && card.is_note {
        transcript_error = "该作品为图文笔记，正文文案已在描述中，无需语音转写".to_string();
    }

    save_card(home, &card)?;
    Ok(ParseOutcome {
        card,
        downloaded_bytes,
        cover_saved,
        transcript_error,
    })
}

/// Download no-watermark MP4 & cover for an existing library card (re-resolving fresh CDN URL if expired).
pub fn download_library_card(home: &Path, aweme_id: &str) -> Result<ParseOutcome> {
    let prev = load_card(home, aweme_id)?;
    let url = if prev.share_url.is_empty() {
        prev.aweme_id.clone()
    } else {
        prev.share_url.clone()
    };
    parse_and_save(home, &url, true, false)
}

/// Extract on-device spoken transcript for an existing library card (downloading MP4 first if needed).
pub fn transcribe_library_card(home: &Path, aweme_id: &str) -> Result<ParseOutcome> {
    let mut card = load_card(home, aweme_id)?;
    if card.is_note {
        bail!("该作品为图文笔记，无视频口播音轨");
    }
    let mut downloaded_bytes = 0u64;
    let mut cover_saved = !card.cover_local_path.is_empty();
    if card.video_local_path.is_empty() || !Path::new(&card.video_local_path).is_file() {
        // Re-resolve fresh CDN URL and download
        let fresh = parse_and_save(home, &card.aweme_id, true, false)?;
        card = fresh.card;
        downloaded_bytes = fresh.downloaded_bytes;
        cover_saved = fresh.cover_saved;
    }
    let (text, engine) = transcribe_mp4(Path::new(&card.video_local_path))?;
    card.transcript = text;
    card.transcribe_engine = engine;
    save_card(home, &card)?;
    Ok(ParseOutcome {
        card,
        downloaded_bytes,
        cover_saved,
        transcript_error: String::new(),
    })
}

/// Save structured AI viral breakdown onto an existing library card.
pub fn save_card_breakdown(
    home: &Path,
    aweme_id: &str,
    hook_3s: &str,
    breakdown_md: &str,
    pushed_gzh_note: Option<&str>,
) -> Result<VideoCard> {
    let mut card = load_card(home, aweme_id)?;
    if !hook_3s.trim().is_empty() {
        card.hook_3s = hook_3s.trim().to_string();
    }
    if !breakdown_md.trim().is_empty() {
        card.breakdown_md = breakdown_md.trim().to_string();
    }
    if let Some(note) = pushed_gzh_note
        && !note.trim().is_empty()
    {
        card.pushed_gzh_note = note.trim().to_string();
    }
    save_card(home, &card)?;
    Ok(card)
}

pub fn get_trending(home: &Path, limit: usize, filter: &str) -> Result<TrendingReport> {
    let radar = load_radar(home);
    fetch_trending(limit, filter, &radar.topics)
}

/// Scan Douyin hot list against user's radar topics + optionally search videos for top topic.
pub fn scan_radar(home: &Path, topic_override: Option<&str>) -> Result<RadarScanReport> {
    let radar = load_radar(home);
    let topics: Vec<String> = match topic_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(t) => vec![t.to_string()],
        None => radar.topics.clone(),
    };
    let tr = fetch_trending(50, "", &topics)?;
    let matched_hot: Vec<_> = tr
        .items
        .into_iter()
        .chain(tr.rising)
        .filter(|it| !it.matched_topics.is_empty())
        .collect();

    let query = topics.first().map(String::as_str).unwrap_or("AI");
    let topic_videos = search_videos(query, 4).unwrap_or_default();

    Ok(RadarScanReport {
        topics,
        matched_hot,
        trending_active_time: tr.active_time,
        topic_videos,
    })
}

pub fn overview_json(home: &Path) -> serde_json::Value {
    let radar: RadarConfig = load_radar(home);
    let library = list_cards(home, 40);
    let video_count = library
        .iter()
        .filter(|c| !c.video_local_path.is_empty())
        .count();
    let transcript_count = library.iter().filter(|c| !c.transcript.is_empty()).count();
    let creator = creator::creator_overview_json(home);
    serde_json::json!({
        "radar": radar,
        "library": library,
        "creator": creator,
        "stats": {
            "library_count": library.len(),
            "downloaded_count": video_count,
            "transcript_count": transcript_count,
            "has_cookie": has_cookie(home),
            "creator_logged_in": creator["account"]["logged_in"],
            "pending_comments": creator["pending_comments"],
            "pending_publish": creator["pending_publish"],
        }
    })
}

pub fn radar_add(home: &Path, topic: &str) -> Result<RadarConfig> {
    add_radar_topic(home, topic)
}

pub fn radar_remove(home: &Path, topic: &str) -> Result<RadarConfig> {
    remove_radar_topic(home, topic)
}

pub fn remove_library_card(home: &Path, aweme_id: &str) -> Result<()> {
    delete_card(home, aweme_id)
}
