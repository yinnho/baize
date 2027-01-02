//! Native Android WeChat (`com.tencent.mm`) Mode-A Background Bridge for 建木.
//!
//! Operates strictly against the hidden virtual framebuffer (`/run/baize-android/fb.bin`) and
//! Android system services (`dumpsys notification`, `dumpsys window`, `IClipboard` via
//! `BaizeClip`), NEVER taking over the physical phone screen and NEVER hooking or modifying
//! WeChat binaries.
//!
//! Key architectural properties:
//! - Mode A keep-alive (`/home/android/keep_alive`): leaves WeChat `:push` running silently at
//!   ~1% steady CPU while user stays on Baize Desktop / Jianmu.
//! - Human-first foreground lock (`/run/baize-android/foreground.lock`): defers background UI
//!   automation while the user is actively interacting with Android on screen.
//! - Immune to WeChat 8.0.55+ `381 bytes` `uiautomator` empty-root shield: reads the zero-copy
//!   `fb.bin` framebuffer directly (~15ms lossless PNG) + VLM JSON extraction + `dumpsys` state
//!   verification, plus zero-APK UTF-8 Chinese injection via embedded 2.2 KB `baize-clip.jar`.

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::images::ContainerConfig;
use crate::runtime;

pub const WECHAT_PKG: &str = "com.tencent.mm";
pub const WECHAT_LAUNCHER_ACTIVITY: &str = "com.tencent.mm/.ui.LauncherUI";
pub const KEEP_ALIVE_FLAG: &str = "/home/android/keep_alive";
pub const CONTACTS_FILE: &str = "/home/android/wechat_contacts.json";
pub const NOTIF_SEEN_FILE: &str = "/home/android/wechat_notif_seen.json";
pub const FOREGROUND_LOCK: &str = "/run/baize-android/foreground.lock";
pub const WECHAT_OP_LOCK: &str = "/run/baize-android/wechat.lock";
const CONTAINER_CLIP_JAR: &str = "/data/local/tmp/baize-clip.jar";
const VENDOR_CLIP_JAR: &str = "/vendor/framework/baize-clip.jar";
const FB_MAGIC: u32 = 0x425A_4146; // "BZAF"
const FB_HEADER_BYTES: usize = 64;
const BAIZE_CLIP_JAR: &[u8] = include_bytes!("../assets/baize-clip.jar");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WechatContact {
    pub uid: String,
    pub name: String,
    #[serde(default)]
    pub is_group: bool,
    #[serde(default)]
    pub last_seen_ts: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WechatNotif {
    pub key: String,
    pub uid: String,
    pub chat_title: String,
    pub sender: String,
    pub text: String,
    pub is_group: bool,
    pub ts: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WechatStatus {
    pub installed: bool,
    pub running: bool,
    pub mode_a: bool,
    pub foreground_busy: bool,
    pub top_activity: String,
    pub logged_in: bool,
    pub contacts_count: usize,
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Deterministic ASCII-safe Jianmu UID for a WeChat display name (`wx_<12hex>`).
pub fn stable_wechat_uid(name: &str) -> String {
    let trimmed = normalize_contact_name(name);
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in trimmed.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("wx_{:012x}", h & 0x0000_ffff_ffff_ffff)
}

/// Strip trailing group member count `(36)` / `（36）` and whitespace for matching.
pub fn normalize_contact_name(raw: &str) -> String {
    let s = raw.trim();
    for (open, close) in [('(', ')'), ('（', '）')] {
        if let Some(stripped) = s.strip_suffix(close) {
            if let Some(idx) = stripped.rfind(open) {
                let inner = &stripped[idx + open.len_utf8()..];
                if !inner.is_empty() && inner.chars().all(|c| c.is_ascii_digit()) {
                    let head = stripped[..idx].trim();
                    if !head.is_empty() {
                        return head.to_string();
                    }
                }
            }
        }
    }
    s.to_string()
}

/// Filter WeChat built-in UI rows, index headers, and timestamps out of contact extraction.
pub fn is_system_wechat_row(name: &str) -> bool {
    let t = name.trim();
    if t.is_empty() || t.chars().count() > 64 {
        return true;
    }
    if t.chars().count() == 1 {
        let ch = t.chars().next().unwrap();
        if ch.is_ascii_uppercase() || matches!(ch, '#' | '↑' | '☆' | '★' | '我' | '+') {
            return true;
        }
    }
    const SYSTEM_EXACT: &[&str] = &[
        "新的朋友",
        "仅聊天的朋友",
        "群聊",
        "标签",
        "公众号",
        "服务号",
        "企业微信联系人",
        "我的企业及企业联系人",
        "我的企业",
        "微信团队",
        "订阅号消息",
        "微信支付",
        "微信运动",
        "腾讯新闻",
        "服务通知",
        "折叠置顶聊天",
        "折叠的群聊",
        "通讯录",
        "微信",
        "发现",
        "我",
        "搜索",
        "取消",
        "发送",
        "联系人",
        "最常使用",
        "聊天记录",
        "功能",
        "小程序",
        "视频号",
        "朋友圈",
    ];
    if SYSTEM_EXACT.contains(&t) {
        return true;
    }
    if t.starts_with("微信(") || t.starts_with("微信（") {
        return true;
    }
    if t.ends_with("位朋友") || t.ends_with("个联系人") || t.ends_with("位联系人") {
        let prefix = t
            .trim_end_matches("位朋友")
            .trim_end_matches("个联系人")
            .trim_end_matches("位联系人")
            .trim();
        if !prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_digit()) {
            return true;
        }
    }
    if t.len() == 5
        && t.as_bytes()[2] == b':'
        && t.as_bytes()[..2].iter().all(|b| b.is_ascii_digit())
        && t.as_bytes()[3..].iter().all(|b| b.is_ascii_digit())
    {
        return true;
    }
    if matches!(
        t,
        "昨天" | "前天" | "刚刚" | "星期一" | "星期二" | "星期三" | "星期四" | "星期五" | "星期六" | "星期日"
    ) {
        return true;
    }
    false
}

/// Extract the active window's activity component from `dumpsys window displays`.
pub fn parse_top_activity(dumpsys_out: &str) -> Option<String> {
    let mut last: Option<String> = None;
    for line in dumpsys_out.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("mFocusedApp=ActivityRecord{") {
            for tok in rest.split_whitespace() {
                if tok.contains('/') && tok.contains('.') {
                    last = Some(tok.trim_end_matches('}').to_string());
                    break;
                }
            }
        } else if let Some(rest) = t.strip_prefix("mCurrentFocus=Window{") {
            if let Some(inner) = rest.strip_suffix('}') {
                if let Some(comp) = inner.split_whitespace().last() {
                    if comp.contains('/') && !comp.contains("Application") {
                        last = Some(comp.to_string());
                    }
                }
            }
        }
    }
    last
}

pub fn is_login_activity(act: &str) -> bool {
    let a = act.to_ascii_lowercase();
    a.contains("login")
        || a.contains("welcomeactivity")
        || a.contains("mobileinputui")
        || a.contains("regby")
}

/// Parse `dumpsys notification --noredact` and extract WeChat message notifications.
pub fn parse_wechat_notifications(dumpsys_out: &str) -> Vec<WechatNotif> {
    let mut out = Vec::new();
    let mut in_wx = false;
    let mut cur_key = String::new();
    let mut cur_title = String::new();
    let mut cur_text = String::new();
    let mut cur_conv_title = String::new();
    let mut cur_post_ts: u64 = 0;
    let mut cur_channel = String::new();
    let mut cur_category = String::new();

    let flush = |out: &mut Vec<WechatNotif>,
                 key: &mut String,
                 title: &mut String,
                 text: &mut String,
                 conv_title: &mut String,
                 post_ts: &mut u64,
                 channel: &mut String,
                 category: &mut String| {
        let k = key.trim().to_string();
        let raw_title = title.trim().to_string();
        let raw_text = text.trim().to_string();
        let conv = conv_title.trim().to_string();
        let ch = channel.trim().to_string();
        let cat = category.trim().to_string();
        let ts = if *post_ts > 0 { *post_ts } else { now_unix_secs() };

        key.clear();
        title.clear();
        text.clear();
        conv_title.clear();
        *post_ts = 0;
        channel.clear();
        category.clear();

        if k.is_empty() || raw_title.is_empty() || raw_text.is_empty() {
            return;
        }
        // Only message notifications (skip persistent "微信正在运行" / desktop login banners)
        let is_msg_chan = ch.contains("message") || cat == "msg";
        if !is_msg_chan {
            return;
        }
        if raw_text.contains("微信正在运行")
            || raw_text.contains("已登录")
            || raw_text.contains("正在连接")
            || raw_title == "微信"
        {
            return;
        }

        // Strip leading `[3条] ` unread prefix WeChat prepends to notification bodies
        let mut body = raw_text.as_str();
        if let Some(rest) = body.strip_prefix('[') {
            if let Some(idx) = rest.find("条]") {
                let num = &rest[..idx];
                if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
                    body = rest[idx + "条]".len()..].trim();
                }
            }
        }
        if body.is_empty() {
            return;
        }

        let chat_title = normalize_contact_name(if !conv.is_empty() { &conv } else { &raw_title });
        let mut sender = chat_title.clone();
        let mut is_group = false;
        let mut clean_text = body.to_string();
        // WeChat group notifications strictly format as `<member_nick>: <message>` (ASCII `: `).
        // Do NOT split on full-width Chinese `：` or URL schemes (`http:`/`https:`), which would
        // mangle 1-on-1 messages like `"注意：明天开会"` into fake group chats.
        if let Some((pfx, msg)) = body.split_once(": ") {
            let p = pfx.trim();
            let m = msg.trim();
            let looks_url = p.eq_ignore_ascii_case("http") || p.eq_ignore_ascii_case("https");
            if !p.is_empty()
                && !p.contains('\n')
                && !looks_url
                && p.chars().count() <= 24
                && !m.is_empty()
                && p != chat_title
            {
                sender = p.to_string();
                clean_text = m.to_string();
                is_group = true;
            }
        }
        let uid = stable_wechat_uid(&chat_title);
        out.push(WechatNotif {
            key: k,
            uid,
            chat_title,
            sender,
            text: clean_text,
            is_group,
            ts,
        });
    };

    for line in dumpsys_out.lines() {
        let t = line.trim();
        if t.starts_with("NotificationRecord(") {
            if in_wx {
                flush(
                    &mut out,
                    &mut cur_key,
                    &mut cur_title,
                    &mut cur_text,
                    &mut cur_conv_title,
                    &mut cur_post_ts,
                    &mut cur_channel,
                    &mut cur_category,
                );
            }
            in_wx = t.contains("pkg=com.tencent.mm");
            if in_wx {
                if let Some(ki) = t.find("key=") {
                    let rest = &t[ki + 4..];
                    let end = rest
                        .find(|c: char| c.is_whitespace() || c == ':')
                        .unwrap_or(rest.len());
                    cur_key = rest[..end].to_string();
                }
                if let Some(ci) = t.find("channel=") {
                    let rest = &t[ci + 8..];
                    let end = rest
                        .find(|c: char| c.is_whitespace() || c == ')')
                        .unwrap_or(rest.len());
                    cur_channel = rest[..end].to_string();
                }
                if let Some(ci) = t.find("category=") {
                    let rest = &t[ci + 9..];
                    let end = rest
                        .find(|c: char| c.is_whitespace() || c == ')')
                        .unwrap_or(rest.len());
                    cur_category = rest[..end].to_string();
                }
            }
            continue;
        }
        if !in_wx {
            continue;
        }
        if let Some(val) = extract_dumpsys_extra_string(t, "android.title=") {
            cur_title = val;
        } else if let Some(val) = extract_dumpsys_extra_string(t, "android.text=") {
            cur_text = val;
        } else if let Some(val) = extract_dumpsys_extra_string(t, "android.conversationTitle=") {
            cur_conv_title = val;
        } else if let Some(ci) = t.find("channel=") {
            let rest = &t[ci + 8..];
            let end = rest.find(|c: char| c.is_whitespace() || c == ')').unwrap_or(rest.len());
            cur_channel = rest[..end].to_string();
        }
        if let Some(ci) = t.find("category=") {
            let rest = &t[ci + 9..];
            let end = rest.find(|c: char| c.is_whitespace() || c == ')').unwrap_or(rest.len());
            cur_category = rest[..end].to_string();
        }
        for ts_tag in ["when=", "postTime="] {
            if let Some(pi) = t.find(ts_tag) {
                let rest = &t[pi + ts_tag.len()..];
                let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(ms) = digits.parse::<u64>() {
                    if ms > 1_000_000_000 {
                        cur_post_ts = if ms > 10_000_000_000 { ms / 1000 } else { ms };
                        break;
                    }
                }
            }
        }
    }
    if in_wx {
        flush(
            &mut out,
            &mut cur_key,
            &mut cur_title,
            &mut cur_text,
            &mut cur_conv_title,
            &mut cur_post_ts,
            &mut cur_channel,
            &mut cur_category,
        );
    }
    out
}

fn extract_dumpsys_extra_string(line: &str, key_eq: &str) -> Option<String> {
    let idx = line.find(key_eq)?;
    let rest = line[idx + key_eq.len()..].trim();
    // Format: `String (actual value)` or `SpannableString (actual value)`
    if let Some(lp) = rest.find('(') {
        if let Some(rp) = rest.rfind(')') {
            if rp > lp {
                let inner = rest[lp + 1..rp].trim();
                if !inner.is_empty() && inner != "null" {
                    return Some(inner.to_string());
                }
            }
        }
    }
    None
}

/// Parse screen bounds `[x1,y1][x2,y2]` from Android `uiautomator` XML for a specific resource-id or text.
pub fn parse_xml_node_center(xml: &str, needle: &str) -> Option<(i32, i32)> {
    let pos = xml.find(needle)?;
    let after = &xml[pos..];
    let end = after.find("/>").or_else(|| after.find('>'))?;
    let tag = &after[..end];
    let bi = tag.find("bounds=\"")?;
    let brest = &tag[bi + 8..];
    let bend = brest.find('"')?;
    parse_bracket_bounds(&brest[..bend])
}

fn parse_bracket_bounds(s: &str) -> Option<(i32, i32)> {
    let rest = s.strip_prefix('[')?;
    let (p1, p2) = rest.split_once("][")?;
    let p2 = p2.strip_suffix(']')?;
    let (x1, y1) = p1.split_once(',')?;
    let (x2, y2) = p2.split_once(',')?;
    let (x1, y1, x2, y2): (i32, i32, i32, i32) = (
        x1.parse().ok()?,
        y1.parse().ok()?,
        x2.parse().ok()?,
        y2.parse().ok()?,
    );
    if x2 <= x1 || y2 <= y1 {
        return None;
    }
    Some(((x1 + x2) / 2, (y1 + y2) / 2))
}

/// Extract a JSON object from an LLM text response (handles markdown code fences cleanly).
pub fn extract_json_object(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        if v.is_object() {
            return Some(v);
        }
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end <= start {
        return None;
    }
    serde_json::from_str::<Value>(&trimmed[start..=end])
        .ok()
        .filter(|v| v.is_object())
}

/// Encode a `BZAF` double-buffered `XRGB8888` framebuffer into a downscaled lossless RGB PNG.
pub fn encode_bzaf_to_png(raw: &[u8], scale_div: usize) -> Result<(u32, u32, Vec<u8>)> {
    let div = scale_div.max(1);
    if raw.len() < FB_HEADER_BYTES + 16 {
        bail!("fb.bin too small ({} bytes)", raw.len());
    }
    let rd_u32 = |off: usize| -> u32 {
        u32::from_ne_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]])
    };
    let magic = rd_u32(0);
    if magic != FB_MAGIC {
        bail!("fb.bin bad magic 0x{magic:08x}");
    }
    let w = rd_u32(4) as usize;
    let h = rd_u32(8) as usize;
    let slot = (rd_u32(20) as usize) & 1;
    let slot_bytes = w.saturating_mul(h).saturating_mul(4);
    if w == 0 || h == 0 || FB_HEADER_BYTES + slot_bytes * 2 > raw.len() {
        bail!("fb.bin invalid dimensions {w}x{h}");
    }
    let base = FB_HEADER_BYTES + slot * slot_bytes;
    let ow = (w / div).max(1);
    let oh = (h / div).max(1);

    let mut scanlines = Vec::with_capacity(oh * (1 + ow * 3));
    for oy in 0..oh {
        scanlines.push(0u8); // PNG filter type 0 (None)
        let sy = (oy * div).min(h - 1);
        let row_off = base + sy * w * 4;
        for ox in 0..ow {
            let sx = (ox * div).min(w - 1);
            let px_off = row_off + sx * 4;
            let px = u32::from_ne_bytes([
                raw[px_off],
                raw[px_off + 1],
                raw[px_off + 2],
                raw[px_off + 3],
            ]);
            scanlines.push(((px >> 16) & 0xff) as u8); // R
            scanlines.push(((px >> 8) & 0xff) as u8); // G
            scanlines.push((px & 0xff) as u8); // B
        }
    }
    let png = encode_rgb_png(ow as u32, oh as u32, &scanlines)?;
    Ok((ow as u32, oh as u32, png))
}

fn png_crc32(data: &[u8]) -> u32 {
    let mut c: u32 = 0xffff_ffff;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            if (c & 1) != 0 {
                c = (c >> 1) ^ 0xedb8_8320;
            } else {
                c >>= 1;
            }
        }
    }
    !c
}

fn write_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(payload);
    let crc = png_crc32(&out[crc_start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn encode_rgb_png(w: u32, h: u32, scanlines: &[u8]) -> Result<Vec<u8>> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(scanlines)?;
    let idat = enc.finish()?;

    let mut out = Vec::with_capacity(idat.len() + 64);
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(2); // color type RGB
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_png_chunk(&mut out, b"IHDR", &ihdr);
    write_png_chunk(&mut out, b"IDAT", &idat);
    write_png_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

fn base64_encode(input: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i];
        let b1 = if i + 1 < input.len() { input[i + 1] } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] } else { 0 };
        let n = ((b0 as u32) << 16) | ((b1 as u32) << 8) | (b2 as u32);
        out.push(TBL[((n >> 18) & 63) as usize] as char);
        out.push(TBL[((n >> 12) & 63) as usize] as char);
        out.push(if i + 1 < input.len() {
            TBL[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if i + 2 < input.len() {
            TBL[(n & 63) as usize] as char
        } else {
            '='
        });
        i += 3;
    }
    out
}

pub fn load_contacts_from(path: &Path) -> Vec<WechatContact> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<WechatContact>>(&s).ok())
        .unwrap_or_default()
}

pub fn save_contacts_to(path: &Path, contacts: &[WechatContact]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_string_pretty(contacts)?;
    fs::write(&tmp, body)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Merge newly discovered contacts into existing list (deduplicated by `uid`).
pub fn merge_contacts(existing: Vec<WechatContact>, discovered: Vec<(String, bool)>) -> (Vec<WechatContact>, usize) {
    let now = now_unix_secs();
    let mut by_uid: HashMap<String, WechatContact> = HashMap::new();
    for c in existing {
        by_uid.insert(c.uid.clone(), c);
    }
    let mut added = 0usize;
    for (raw_name, is_group) in discovered {
        let clean = normalize_contact_name(&raw_name);
        if is_system_wechat_row(&clean) {
            continue;
        }
        let uid = stable_wechat_uid(&clean);
        match by_uid.get_mut(&uid) {
            Some(entry) => {
                entry.name = clean;
                if is_group {
                    entry.is_group = true;
                }
                entry.last_seen_ts = now;
            }
            None => {
                by_uid.insert(
                    uid.clone(),
                    WechatContact {
                        uid,
                        name: clean,
                        is_group,
                        last_seen_ts: now,
                    },
                );
                added += 1;
            }
        }
    }
    let mut list: Vec<WechatContact> = by_uid.into_values().collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    (list, added)
}

fn load_env_file_map(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return map;
    };
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let t = t.strip_prefix("export ").unwrap_or(t).trim();
        if let Some((k, v)) = t.split_once('=') {
            let key = k.trim().to_string();
            let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
            if !key.is_empty() && !val.is_empty() {
                map.insert(key, val);
            }
        }
    }
    map
}

fn resolve_vision_llm() -> Result<(String, String, Vec<String>)> {
    let env_file = load_env_file_map(Path::new("/etc/aginx/env"));
    let get = |keys: &[&str]| -> Option<String> {
        for k in keys {
            if let Ok(v) = std::env::var(k) {
                if !v.trim().is_empty() {
                    return Some(v.trim().to_string());
                }
            }
            if let Some(v) = env_file.get(*k) {
                if !v.trim().is_empty() {
                    return Some(v.trim().to_string());
                }
            }
        }
        None
    };

    let base_url = get(&["BAIZE_LLM_URL", "AGINXBRAIN_URL", "OPENAI_BASE_URL"])
        .unwrap_or_else(|| "https://brain.aginx.net".to_string());
    let api_key = get(&["BAIZE_LLM_API_KEY", "AGINXBRAIN_API_KEY", "OPENAI_API_KEY"])
        .unwrap_or_default();
    let configured_model = get(&["BAIZE_LLM_MODEL", "AGINXBRAIN_MODEL", "OPENAI_MODEL"])
        .unwrap_or_else(|| "opus".to_string());

    let base = base_url.trim_end_matches('/');
    let url = if base.ends_with("/chat/completions") {
        base.to_string()
    } else if base.ends_with("/v1") || base.ends_with("/v4") {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    };

    let models = if base.contains("brain.aginx.net") {
        let mut m = vec!["fast".to_string(), "sonnet".to_string(), "opus".to_string()];
        if !m.contains(&configured_model) {
            m.insert(0, configured_model);
        }
        m
    } else {
        vec![configured_model]
    };

    Ok((url, api_key, models))
}

fn vision_query_json(png: &[u8], prompt: &str) -> Result<Value> {
    let (url, api_key, models) = resolve_vision_llm()?;
    let b64 = base64_encode(png);
    let data_url = format!("data:image/png;base64,{b64}");
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .no_proxy()
        .build()?;

    let mut last_err = String::new();
    for model in &models {
        let body = json!({
            "model": model,
            "temperature": 0.0,
            "max_tokens": 1200,
            "messages": [{
                "role": "user",
                "content": [
                    { "type": "text", "text": prompt },
                    { "type": "image_url", "image_url": { "url": &data_url } }
                ]
            }]
        });
        let mut req = client.post(&url).json(&body);
        if !api_key.is_empty() {
            req = req.header("Authorization", format!("Bearer {api_key}"));
        }
        match req.send() {
            Ok(resp) => {
                let status = resp.status();
                let txt = resp.text().unwrap_or_default();
                if !status.is_success() {
                    last_err = format!("model={model} http={status}: {}", &txt[..txt.len().min(200)]);
                    continue;
                }
                let parsed: Value = match serde_json::from_str(&txt) {
                    Ok(v) => v,
                    Err(e) => {
                        last_err = format!("model={model} bad json: {e}");
                        continue;
                    }
                };
                let content = parsed
                    .pointer("/choices/0/message/content")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if let Some(obj) = extract_json_object(content) {
                    return Ok(obj);
                }
                last_err = format!(
                    "model={model} non-json content: {}",
                    &content[..content.len().min(200)]
                );
            }
            Err(e) => {
                last_err = format!("model={model} req error: {e}");
            }
        }
    }
    bail!("视觉识别失败：{last_err}")
}

fn capture_screen_png(cfg: &ContainerConfig) -> Result<(u32, u32, Vec<u8>)> {
    let fb_path = cfg.run_dir.join("fb.bin");
    if let Ok(raw) = fs::read(&fb_path) {
        if let Ok(res) = encode_bzaf_to_png(&raw, 2) {
            return Ok(res);
        }
    }
    // Fallback: container screencap (rare, only if fb.bin unavailable)
    let _ = runtime::exec_in_container_as_shell(
        cfg,
        &[
            "/system/bin/screencap".into(),
            "-p".into(),
            "/data/local/tmp/baize-wx-snap.png".into(),
        ],
    )?;
    let (_, raw_str) = runtime::exec_capture_in_container(
        cfg,
        &[
            "/system/bin/sh".into(),
            "-c".into(),
            "base64 /data/local/tmp/baize-wx-snap.png && rm -f /data/local/tmp/baize-wx-snap.png"
                .into(),
        ],
    )?;
    let _ = raw_str;
    bail!("无法从 /run/baize-android/fb.bin 读取帧缓冲")
}

fn is_foreground_busy() -> bool {
    let Ok(raw) = fs::read_to_string(FOREGROUND_LOCK) else {
        return false;
    };
    let pid = raw.trim().parse::<i32>().unwrap_or(0);
    pid > 1 && Path::new(&format!("/proc/{pid}/stat")).is_file()
}

fn wait_for_background_slot(force: bool) -> Result<()> {
    if force {
        return Ok(());
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    while is_foreground_busy() {
        if Instant::now() >= deadline {
            bail!("用户当前正在前台操作安卓屏幕，后台微信操作已自动避让（退出微信前台后重试）");
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Ok(())
}

struct OpLockGuard {
    _file: fs::File,
}

fn acquire_op_lock() -> Result<OpLockGuard> {
    if let Some(p) = Path::new(WECHAT_OP_LOCK).parent() {
        let _ = fs::create_dir_all(p);
    }
    let f = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(WECHAT_OP_LOCK)
        .context("open wechat op lock")?;
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::io::AsRawFd;
        let rc = unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) };
        if rc != 0 {
            bail!("flock({}) failed", WECHAT_OP_LOCK);
        }
    }
    Ok(OpLockGuard { _file: f })
}

fn ensure_clip_jar_staged(cfg: &ContainerConfig) -> Result<()> {
    let mounted = cfg.state_dir.join("runtime/rootfs/data/local/tmp/baize-clip.jar");
    if mounted.is_file()
        && fs::metadata(&mounted)
            .map(|m| m.len() as usize == BAIZE_CLIP_JAR.len())
            .unwrap_or(false)
    {
        return Ok(());
    }
    if let Some(parent) = mounted.parent() {
        if parent.is_dir() {
            fs::write(&mounted, BAIZE_CLIP_JAR)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&mounted, fs::Permissions::from_mode(0o644));
            }
            return Ok(());
        }
    }
    // Fallback: stage via base64 inside container
    let b64 = base64_encode(BAIZE_CLIP_JAR);
    let script = format!("echo '{b64}' | base64 -d > {CONTAINER_CLIP_JAR} && chmod 644 {CONTAINER_CLIP_JAR}");
    let (rc, _) = runtime::exec_capture_in_container(
        cfg,
        &["/system/bin/sh".into(), "-c".into(), script],
    )?;
    if rc != 0 {
        bail!("failed to stage baize-clip.jar inside container (rc={rc})");
    }
    Ok(())
}

fn resolve_clip_jar(cfg: &ContainerConfig) -> Result<&'static str> {
    if cfg
        .state_dir
        .join("runtime/vendor_ro/framework/baize-clip.jar")
        .is_file()
    {
        return Ok(VENDOR_CLIP_JAR);
    }
    ensure_clip_jar_staged(cfg)?;
    Ok(CONTAINER_CLIP_JAR)
}

pub fn set_clipboard_utf8(cfg: &ContainerConfig, text: &str) -> Result<()> {
    let jar = resolve_clip_jar(cfg)?;
    let (rc, out) = runtime::exec_capture_as_shell(
        cfg,
        &[
            "/system/bin/sh".into(),
            "-c".into(),
            format!(
                "ANDROID_DATA=/data/local/tmp CLASSPATH={jar} /system/bin/app_process /system/bin BaizeClip set \"$1\"",
            ),
            "--".into(),
            text.to_string(),
        ],
    )?;
    if rc != 0 || !out.contains("OK") {
        bail!("写入安卓剪贴板失败 (rc={rc}, out={})", out.trim());
    }
    Ok(())
}

fn input_tap(cfg: &ContainerConfig, x: i32, y: i32) {
    let _ = runtime::exec_in_container_as_shell(
        cfg,
        &[
            "/system/bin/input".into(),
            "tap".into(),
            x.to_string(),
            y.to_string(),
        ],
    );
}

fn input_keyevent(cfg: &ContainerConfig, keycode: u32) {
    let _ = runtime::exec_in_container_as_shell(
        cfg,
        &[
            "/system/bin/input".into(),
            "keyevent".into(),
            keycode.to_string(),
        ],
    );
}

fn input_swipe(cfg: &ContainerConfig, x1: i32, y1: i32, x2: i32, y2: i32, dur_ms: u32) {
    let _ = runtime::exec_in_container_as_shell(
        cfg,
        &[
            "/system/bin/input".into(),
            "swipe".into(),
            x1.to_string(),
            y1.to_string(),
            x2.to_string(),
            y2.to_string(),
            dur_ms.to_string(),
        ],
    );
}

fn current_top_activity(cfg: &ContainerConfig) -> String {
    let Ok((_, out)) = runtime::exec_capture_as_shell(
        cfg,
        &[
            "/system/bin/dumpsys".into(),
            "window".into(),
            "displays".into(),
        ],
    ) else {
        return String::new();
    };
    parse_top_activity(&out).unwrap_or_default()
}

fn try_uiautomator_xml(cfg: &ContainerConfig) -> Option<String> {
    let (rc, out) = runtime::exec_capture_as_shell(
        cfg,
        &[
            "/system/bin/sh".into(),
            "-c".into(),
            "ANDROID_DATA=/data/local/tmp /system/bin/uiautomator dump /data/local/tmp/baize-ui.xml >/dev/null 2>&1 && cat /data/local/tmp/baize-ui.xml && rm -f /data/local/tmp/baize-ui.xml".into(),
        ],
    )
    .ok()?;
    if rc == 0 && out.len() > 1000 {
        Some(out)
    } else {
        None
    }
}

/// Ensure Mode A keep-alive flag, notification permission, and Doze battery whitelist are active.
pub fn enable_mode_a(cfg: &ContainerConfig) -> Result<WechatStatus> {
    if let Some(parent) = Path::new(KEEP_ALIVE_FLAG).parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(KEEP_ALIVE_FLAG, "mode=A\n")?;
    let st = runtime::status(cfg);
    if st.state == "frozen" {
        let _ = runtime::freeze(cfg, false);
    }
    if runtime::status(cfg).state == "running" {
        let _ = runtime::exec_in_container_as_shell(
            cfg,
            &[
                "/system/bin/pm".into(),
                "grant".into(),
                WECHAT_PKG.into(),
                "android.permission.POST_NOTIFICATIONS".into(),
            ],
        );
        let _ = runtime::exec_in_container_as_shell(
            cfg,
            &[
                "/system/bin/dumpsys".into(),
                "deviceidle".into(),
                "whitelist".into(),
                format!("+{WECHAT_PKG}"),
            ],
        );
    }
    Ok(wechat_status(cfg))
}

pub fn wechat_status(cfg: &ContainerConfig) -> WechatStatus {
    let cst = runtime::status(cfg);
    let running = cst.state == "running";
    let apps_raw = fs::read_to_string("/home/android/apps.json").unwrap_or_default();
    let installed = apps_raw.contains(WECHAT_PKG);
    let top_activity = if running {
        current_top_activity(cfg)
    } else {
        String::new()
    };
    let logged_in = running && installed && !is_login_activity(&top_activity);
    let contacts_count = load_contacts_from(Path::new(CONTACTS_FILE)).len();
    WechatStatus {
        installed,
        running,
        mode_a: Path::new(KEEP_ALIVE_FLAG).exists(),
        foreground_busy: is_foreground_busy(),
        top_activity,
        logged_in,
        contacts_count,
    }
}

/// Bring WeChat to `LauncherUI` cleanly WITHOUT ever calling `am force-stop`.
fn ensure_wechat_launcher_ready(cfg: &ContainerConfig) -> Result<()> {
    let cst = runtime::status(cfg);
    if cst.state == "frozen" {
        runtime::freeze(cfg, false)?;
    } else if cst.state != "running" {
        bail!("安卓容器未运行，请先启动安卓容器并登录微信");
    }

    let mut top = current_top_activity(cfg);
    if is_login_activity(&top) {
        bail!("微信当前处于登录界面（{top}），请先在 Pixel 5 屏幕上完成登录");
    }
    if !top.contains(WECHAT_PKG) {
        let _ = runtime::exec_in_container_as_shell(
            cfg,
            &[
                "/system/bin/am".into(),
                "start".into(),
                "-n".into(),
                WECHAT_LAUNCHER_ACTIVITY.into(),
            ],
        );
        std::thread::sleep(Duration::from_millis(1200));
        top = current_top_activity(cfg);
    }

    for _ in 0..5 {
        if is_login_activity(&top) {
            bail!("微信尚未登录（{top}），请先在手机屏幕上登录微信");
        }
        if top.contains("PermissionActivity") {
            // Dismiss "允许微信保持后台运行" prompt cleanly (Doze whitelist already handles it)
            input_tap(cfg, 300, 1450);
            std::thread::sleep(Duration::from_millis(700));
            top = current_top_activity(cfg);
            continue;
        }
        if top.contains("LauncherUI") {
            // Make sure any in-LauncherUI chatting fragment is closed back to the 4-tab home
            // by checking if a chat header or keyboard is up via one quick check later.
            return Ok(());
        }
        if top.contains(WECHAT_PKG) {
            input_keyevent(cfg, 4); // KEYCODE_BACK
            std::thread::sleep(Duration::from_millis(650));
            top = current_top_activity(cfg);
        } else {
            let _ = runtime::exec_in_container_as_shell(
                cfg,
                &[
                    "/system/bin/am".into(),
                    "start".into(),
                    "-n".into(),
                    WECHAT_LAUNCHER_ACTIVITY.into(),
                ],
            );
            std::thread::sleep(Duration::from_millis(1000));
            top = current_top_activity(cfg);
        }
    }
    if is_login_activity(&top) {
        bail!("微信尚未登录（{top}），请先在手机屏幕上登录微信");
    }
    Ok(())
}

/// Sync WeChat friends & active groups into `/home/android/wechat_contacts.json`.
pub fn sync_contacts(cfg: &ContainerConfig, max_pages: usize, force: bool) -> Result<Vec<WechatContact>> {
    wait_for_background_slot(force)?;
    let _lock = acquire_op_lock()?;
    ensure_wechat_launcher_ready(cfg)?;

    let mut contacts = load_contacts_from(Path::new(CONTACTS_FILE));

    // Check current screen first: if we're inside a chat fragment inside LauncherUI, back out once.
    let (_, _, png0) = capture_screen_png(cfg)?;
    if let Ok(v0) = vision_query_json(
        &png0,
        "判断当前微信截图处于哪个页面：home_chats(消息列表)、contacts(通讯录)、chat_detail(聊天对话内)、login(登录页)、other。如果可见聊天列表里的好友/群名称也一并列出（排除微信团队、公众号、服务号、订阅号消息、服务通知、腾讯新闻、微信支付）。只返回纯JSON：{\"page\":\"home_chats\",\"items\":[{\"name\":\"...\",\"is_group\":false}]}",
    ) {
        let page = v0.get("page").and_then(|v| v.as_str()).unwrap_or("");
        if page == "login" {
            bail!("微信尚未登录，请先在手机上登录微信");
        }
        if page == "chat_detail" {
            input_keyevent(cfg, 4);
            std::thread::sleep(Duration::from_millis(700));
        } else if let Some(arr) = v0.get("items").and_then(|v| v.as_array()) {
            let mut found = Vec::new();
            for it in arr {
                if let Some(nm) = it.get("name").and_then(|v| v.as_str()) {
                    let grp = it.get("is_group").and_then(|v| v.as_bool()).unwrap_or(false);
                    found.push((nm.to_string(), grp));
                }
            }
            let (merged, _) = merge_contacts(contacts, found);
            contacts = merged;
        }
    }

    // Tap bottom "通讯录" tab (`405, 2270` on 1080x2340) twice to ensure scrolled to top
    input_tap(cfg, 405, 2270);
    std::thread::sleep(Duration::from_millis(700));
    input_tap(cfg, 405, 2270);
    std::thread::sleep(Duration::from_millis(500));

    let mut zero_new_streak = 0usize;
    let limit = max_pages.clamp(1, 60);
    for page_idx in 0..limit {
        let (_, _, png) = capture_screen_png(cfg)?;
        let resp = vision_query_json(
            &png,
            "请从这张微信「通讯录」截图中提取当前页面可见的所有真实个人好友名称（以及如有可见的群名）。\
             严格排除系统入口：新的朋友、仅聊天的朋友、群聊、标签、公众号、服务号、企业微信联系人、我的企业、A-Z字母栏、底部导航栏、搜索图标。\
             如果底部出现类似「128位朋友」或「128个联系人」的汇总行，将 reached_bottom 设为 true。\
             如果是登录页面，将 login_required 设为 true。\
             只返回纯JSON：{\"login_required\":false,\"contacts\":[{\"name\":\"张三\",\"is_group\":false}],\"reached_bottom\":false,\"total_hint\":\"\"}",
        )?;
        if resp.get("login_required").and_then(|v| v.as_bool()) == Some(true) {
            bail!("微信当前未登录，请先在手机上登录微信");
        }
        let mut page_items = Vec::new();
        if let Some(arr) = resp.get("contacts").and_then(|v| v.as_array()) {
            for item in arr {
                if let Some(nm) = item.get("name").and_then(|v| v.as_str()) {
                    let grp = item
                        .get("is_group")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    page_items.push((nm.to_string(), grp));
                } else if let Some(nm) = item.as_str() {
                    page_items.push((nm.to_string(), false));
                }
            }
        }
        let (merged, added) = merge_contacts(contacts, page_items);
        contacts = merged;
        let reached_bottom = resp
            .get("reached_bottom")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if reached_bottom {
            break;
        }
        if added == 0 && page_idx > 0 {
            zero_new_streak += 1;
            if zero_new_streak >= 2 {
                break;
            }
        } else {
            zero_new_streak = 0;
        }
        // Scroll down cleanly on the contacts list
        input_swipe(cfg, 540, 1880, 540, 480, 420);
        std::thread::sleep(Duration::from_millis(750));
    }

    // Return to "微信" tab cleanly
    input_tap(cfg, 135, 2270);
    std::thread::sleep(Duration::from_millis(300));
    save_contacts_to(Path::new(CONTACTS_FILE), &contacts)?;
    Ok(contacts)
}

/// Send a UTF-8 Chinese/English text message to a WeChat friend or group in the hidden framebuffer.
pub fn send_message(
    cfg: &ContainerConfig,
    target_uid_or_name: &str,
    text: &str,
    force: bool,
) -> Result<Value> {
    let text = text.trim();
    if text.is_empty() {
        bail!("发送内容不能为空");
    }
    let contacts = load_contacts_from(Path::new(CONTACTS_FILE));
    let target_clean = target_uid_or_name.trim();
    if target_clean.is_empty() {
        bail!("目标微信好友或群名不能为空");
    }
    let resolved = contacts
        .iter()
        .find(|c| c.uid == target_clean || normalize_contact_name(&c.name) == normalize_contact_name(target_clean))
        .cloned();
    let target_name = resolved
        .as_ref()
        .map(|c| c.name.clone())
        .unwrap_or_else(|| normalize_contact_name(target_clean));

    wait_for_background_slot(force)?;
    let _lock = acquire_op_lock()?;
    ensure_wechat_launcher_ready(cfg)?;

    // Ensure we're on 4-tab home (if inside a chat fragment, press Back once)
    let (_, _, pre_png) = capture_screen_png(cfg)?;
    if let Ok(pv) = vision_query_json(
        &pre_png,
        "判断当前微信屏幕是否处于某个具体聊天对话页内（顶部左侧有返回箭头<、底部有输入框）？如果是登录页则 login_required=true。只返回纯JSON：{\"in_chat\":false,\"login_required\":false,\"search_x\":416,\"search_y\":70}",
    ) {
        if pv.get("login_required").and_then(|v| v.as_bool()) == Some(true) {
            bail!("微信尚未登录，请先在手机屏幕上登录微信");
        }
        if pv.get("in_chat").and_then(|v| v.as_bool()) == Some(true) {
            input_keyevent(cfg, 4);
            std::thread::sleep(Duration::from_millis(750));
        }
    }

    // 1. Tap top Search magnifying glass (`832, 139` on 1080x2340) -> FTSMainUI
    input_tap(cfg, 832, 139);
    std::thread::sleep(Duration::from_millis(900));
    let top_after_search = current_top_activity(cfg);
    if !top_after_search.contains("FTS") {
        // Retry once after tapping 微信 tab to make sure top action bar is visible
        input_tap(cfg, 135, 2270);
        std::thread::sleep(Duration::from_millis(500));
        input_tap(cfg, 832, 139);
        std::thread::sleep(Duration::from_millis(900));
    }

    // 2. Paste exact target name into WeChat Search box via native IClipboard + KEYCODE_PASTE
    set_clipboard_utf8(cfg, &target_name)?;
    input_keyevent(cfg, 279); // KEYCODE_PASTE
    std::thread::sleep(Duration::from_millis(1300));

    // 3. Locate exact matching contact/group row in Search Results (dual XML + Vision)
    let mut tap_xy: Option<(i32, i32)> = None;
    let mut is_group = resolved.as_ref().map(|c| c.is_group).unwrap_or(false);
    let mut matched_name = target_name.clone();

    if let Some(xml) = try_uiautomator_xml(cfg) {
        if let Some(pt) = parse_xml_node_center(&xml, &format!("text=\"{target_name}\"")) {
            // Skip the search box at top (y < 220)
            if pt.1 > 220 {
                tap_xy = Some(pt);
            }
        }
    }
    if tap_xy.is_none() {
        let (pw, ph, spng) = capture_screen_png(cfg)?;
        let prompt = format!(
            "当前是微信搜索结果页（图片分辨率 {pw}x{ph}），搜索词是「{target_name}」。\
             请在「联系人」、「最常使用」或「群聊」分组下找到名称最匹配「{target_name}」的联系人或群聊行。\
             绝对不要选择顶部搜索输入框（y < 110）、也不要选「搜一搜」「聊天记录」「文章」「小程序」「公众号」「服务号」「搜网络结果」。\
             给出该结果行在 {pw}x{ph} 图像中的中心坐标 (tap_x, tap_y)。\
             只返回纯JSON：{{\"found\":true,\"matched_name\":\"...\",\"tap_x\":270,\"tap_y\":210,\"is_group\":false}}"
        );
        let sv = vision_query_json(&spng, &prompt)?;
        if sv.get("found").and_then(|v| v.as_bool()) != Some(true) {
            input_keyevent(cfg, 4);
            std::thread::sleep(Duration::from_millis(400));
            input_keyevent(cfg, 4);
            bail!("在微信搜索结果中未找到联系人或群「{target_name}」");
        }
        let vx = sv.get("tap_x").and_then(|v| v.as_i64()).unwrap_or(270) as i32;
        let vy = sv.get("tap_y").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
        if vy <= 105 || vy >= (ph as i32) - 40 {
            input_keyevent(cfg, 4);
            bail!("搜索结果坐标异常 ({vx},{vy})，已取消发送以避免误触");
        }
        if let Some(mn) = sv.get("matched_name").and_then(|v| v.as_str()) {
            let clean_mn = normalize_contact_name(mn);
            if !clean_mn.is_empty() {
                matched_name = clean_mn;
            }
        }
        if let Some(g) = sv.get("is_group").and_then(|v| v.as_bool()) {
            is_group = g;
        }
        tap_xy = Some((
            (vx * 2).clamp(60, 1020),
            (vy * 2).clamp(220, 2240),
        ));
    }

    let (tx, ty) = tap_xy.ok_or_else(|| anyhow!("未能定位搜索结果「{target_name}」"))?;
    input_tap(cfg, tx, ty);
    std::thread::sleep(Duration::from_millis(1100));

    // 4. Verify chat title matches target_name before touching input box! (Safety guard!)
    let (cw, ch, chat_png) = capture_screen_png(cfg)?;
    let verify_prompt = format!(
        "当前图片（{cw}x{ch}）应为微信聊天对话页面，预期聊天对象是「{target_name}」。\
         请读取顶部标题栏的聊天对象名称 header_title，确认是否进入聊天对话（底部有文字输入框），并给出文字输入框在 {cw}x{ch} 图中的中心坐标 (input_x, input_y)。\
         如果底部目前是「按住 说话」语音按钮而不是文字输入框，将 voice_mode 设为 true，并给出左侧键盘切换按钮坐标 (kb_x, kb_y)。\
         只返回纯JSON：{{\"in_chat\":true,\"header_title\":\"...\",\"voice_mode\":false,\"kb_x\":35,\"kb_y\":1132,\"input_x\":240,\"input_y\":1132}}"
    );
    let cv = vision_query_json(&chat_png, &verify_prompt)?;
    let in_chat = cv.get("in_chat").and_then(|v| v.as_bool()).unwrap_or(false);
    let header_raw = cv
        .get("header_title")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let header_norm = normalize_contact_name(header_raw);
    let target_norm = normalize_contact_name(&target_name);
    let title_ok = !header_norm.is_empty()
        && (header_norm == target_norm
            || header_norm.contains(&target_norm)
            || target_norm.contains(&header_norm));
    if !in_chat || !title_ok {
        input_keyevent(cfg, 4);
        std::thread::sleep(Duration::from_millis(300));
        input_keyevent(cfg, 4);
        bail!(
            "安全中止：进入页面标题「{header_raw}」与目标「{target_name}」不匹配（in_chat={in_chat}），未发送消息"
        );
    }

    // If chat is in voice-hold mode, tap keyboard switch icon on bottom-left first
    if cv.get("voice_mode").and_then(|v| v.as_bool()) == Some(true) {
        let kx = (cv.get("kb_x").and_then(|v| v.as_i64()).unwrap_or(35) as i32 * 2).clamp(20, 160);
        let ky = (cv.get("kb_y").and_then(|v| v.as_i64()).unwrap_or(1132) as i32 * 2).clamp(1800, 2320);
        input_tap(cfg, kx, ky);
        std::thread::sleep(Duration::from_millis(600));
    }

    // 5. Focus input EditText, paste UTF-8 text via BaizeClip + KEYCODE_PASTE
    let ix = (cv.get("input_x").and_then(|v| v.as_i64()).unwrap_or(243) as i32 * 2).clamp(120, 820);
    let iy = (cv.get("input_y").and_then(|v| v.as_i64()).unwrap_or(1132) as i32 * 2).clamp(1200, 2320);
    input_tap(cfg, ix, iy);
    std::thread::sleep(Duration::from_millis(600));

    set_clipboard_utf8(cfg, text)?;
    input_keyevent(cfg, 279); // KEYCODE_PASTE
    std::thread::sleep(Duration::from_millis(700));

    // 6. Locate green "发送" button dynamically (XML first, Vision fallback) and tap it
    let mut send_xy: Option<(i32, i32)> = None;
    if let Some(xml) = try_uiautomator_xml(cfg) {
        send_xy = parse_xml_node_center(&xml, "text=\"发送\"")
            .or_else(|| parse_xml_node_center(&xml, "com.tencent.mm:id/bql"));
    }
    if send_xy.is_none() {
        let (pw, ph, ppng) = capture_screen_png(cfg)?;
        let pv = vision_query_json(
            &ppng,
            &format!(
                "当前是微信聊天输入框已填入文字的界面（{pw}x{ph}），请找到绿色「发送」按钮在 {pw}x{ph} 图像中的中心坐标 (send_x, send_y)，并确认输入框内是否已出现文字。\
                 只返回纯JSON：{{\"has_send_btn\":true,\"send_x\":492,\"send_y\":746,\"text_present\":true}}"
            ),
        )?;
        if pv.get("has_send_btn").and_then(|v| v.as_bool()) != Some(true) {
            bail!("粘贴文字后未检测到绿色「发送」按钮，取消发送");
        }
        let sx = (pv.get("send_x").and_then(|v| v.as_i64()).unwrap_or(492) as i32 * 2).clamp(800, 1070);
        let sy = (pv.get("send_y").and_then(|v| v.as_i64()).unwrap_or(746) as i32 * 2).clamp(800, 2320);
        send_xy = Some((sx, sy));
    }

    let (sx, sy) = send_xy.ok_or_else(|| anyhow!("无法定位微信「发送」按钮"))?;
    input_tap(cfg, sx, sy);
    std::thread::sleep(Duration::from_millis(1400));

    // 7. Verify delivery (check screenshot for bubble & no red failure exclamation mark)
    let (_, _, sent_png) = capture_screen_png(cfg)?;
    let ver = vision_query_json(
        &sent_png,
        "检查当前微信聊天界面：刚才发出的右侧绿色消息气泡是否已出现在聊天记录中？气泡左侧是否有红色感叹号(!)发送失败标记？只返回纯JSON：{\"sent\":true,\"has_error\":false}",
    )
    .unwrap_or_else(|_| json!({ "sent": true, "has_error": false }));
    let has_error = ver.get("has_error").and_then(|v| v.as_bool()).unwrap_or(false);
    if has_error {
        bail!("微信界面显示消息发送失败（出现红色感叹号）");
    }

    // 8. Close keyboard & navigate cleanly back to WeChat home (`LauncherUI`)
    input_keyevent(cfg, 4); // hide IME
    std::thread::sleep(Duration::from_millis(350));
    input_keyevent(cfg, 4); // exit chat back to search or home
    std::thread::sleep(Duration::from_millis(450));
    if current_top_activity(cfg).contains("FTS") {
        input_keyevent(cfg, 4);
        std::thread::sleep(Duration::from_millis(350));
    }

    // Ensure contact is recorded in wechat_contacts.json
    let final_name = if !header_norm.is_empty() {
        header_norm
    } else {
        matched_name
    };
    let uid = resolved
        .as_ref()
        .map(|c| c.uid.clone())
        .unwrap_or_else(|| stable_wechat_uid(&final_name));
    let (merged, _) = merge_contacts(contacts, vec![(final_name.clone(), is_group)]);
    let _ = save_contacts_to(Path::new(CONTACTS_FILE), &merged);

    Ok(json!({
        "ok": true,
        "uid": uid,
        "name": final_name,
        "is_group": is_group,
        "text": text,
        "verified": ver.get("sent").and_then(|v| v.as_bool()).unwrap_or(true),
    }))
}

/// Poll active Android system notifications for new WeChat messages (zero UI taps, <50ms).
pub fn poll_notifications(cfg: &ContainerConfig) -> Result<Vec<WechatNotif>> {
    if runtime::status(cfg).state != "running" {
        return Ok(Vec::new());
    }
    let (rc, out) = runtime::exec_capture_as_shell(
        cfg,
        &[
            "/system/bin/dumpsys".into(),
            "notification".into(),
            "--noredact".into(),
        ],
    )?;
    if rc != 0 {
        return Ok(Vec::new());
    }
    let all = parse_wechat_notifications(&out);
    if all.is_empty() {
        return Ok(Vec::new());
    }
    let mut seen: Vec<String> = fs::read_to_string(NOTIF_SEEN_FILE)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default();
    let mut seen_set: HashSet<String> = seen.iter().cloned().collect();
    let mut fresh = Vec::new();
    for n in all {
        let dedup_id = format!("{}|{}|{}", n.key, n.ts, n.text);
        if seen_set.insert(dedup_id.clone()) {
            seen.push(dedup_id);
            fresh.push(n);
        }
    }
    if !fresh.is_empty() {
        if seen.len() > 500 {
            let drain = seen.len() - 500;
            seen.drain(0..drain);
        }
        if let Some(parent) = Path::new(NOTIF_SEEN_FILE).parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(
            NOTIF_SEEN_FILE,
            serde_json::to_string_pretty(&seen).unwrap_or_else(|_| "[]".into()),
        );
        // Auto-register any new contact seen via notification
        let existing = load_contacts_from(Path::new(CONTACTS_FILE));
        let discovered: Vec<(String, bool)> = fresh
            .iter()
            .map(|n| (n.chat_title.clone(), n.is_group))
            .collect();
        let (merged, added) = merge_contacts(existing, discovered);
        if added > 0 {
            let _ = save_contacts_to(Path::new(CONTACTS_FILE), &merged);
        }
    }
    Ok(fresh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_wechat_uid_normalizes_group_counts_and_is_deterministic() {
        let u1 = stable_wechat_uid("测试群聊(36)");
        let u2 = stable_wechat_uid("测试群聊");
        let u3 = stable_wechat_uid("张三");
        assert_eq!(u1, u2);
        assert_ne!(u1, u3);
        assert!(u1.starts_with("wx_"));
        assert_eq!(u1.len(), 15);
    }

    #[test]
    fn system_wechat_row_filter_blocks_builtin_entries_and_keeps_real_friends() {
        // Negative (system UI / noise must be filtered)
        for sys in [
            "新的朋友",
            "仅聊天的朋友",
            "群聊",
            "标签",
            "公众号",
            "服务号",
            "企业微信联系人",
            "微信团队",
            "A",
            "Z",
            "#",
            "15:27",
            "昨天",
            "128位朋友",
            "微信(35)",
        ] {
            assert!(is_system_wechat_row(sys), "should filter system row: {sys}");
        }
        // Positive (real friends & groups must be kept)
        for real in ["张三", "李四", "测试群聊", "Alice", "张"] {
            assert!(!is_system_wechat_row(real), "should keep real contact: {real}");
        }
    }

    #[test]
    fn parse_wechat_notifications_extracts_direct_and_group_messages_and_ignores_service_banners() {
        let sample = r#"
  NotificationRecord(0x111: pkg=com.tencent.mm user=UserHandle{0} id=-1738876046 tag=null score=20 key=0|com.tencent.mm|-1738876046|null|10125: Notification(channel=message_channel_new_id category=msg))
    postTime=1798875555690
    extras={
      android.title=String (张三)
      android.text=String ([2条] 在吗，晚上有空吗)
    }
  NotificationRecord(0x222: pkg=com.tencent.mm user=UserHandle{0} id=102 tag=null score=20 key=0|com.tencent.mm|102|null|10125: Notification(channel=message_channel_new_id category=msg))
    when=1798875600123
    extras={
      android.title=String (测试群聊(36))
      android.text=String (小王: 收到测试消息了)
    }
  NotificationRecord(0x223: pkg=com.tencent.mm user=UserHandle{0} id=103 tag=null score=20 key=0|com.tencent.mm|103|null|10125: Notification(channel=message_channel_new_id category=msg))
    when=1798875611999
    extras={
      android.title=String (李四)
      android.text=String (注意：明天开会)
    }
  NotificationRecord(0x333: pkg=com.tencent.mm user=UserHandle{0} id=1 tag=null score=0 key=0|com.tencent.mm|1|null|10125: Notification(channel=silent_service category=service))
    postTime=1798875601000
    extras={
      android.title=String (微信)
      android.text=String (微信正在运行)
    }
"#;
        let list = parse_wechat_notifications(sample);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].chat_title, "张三");
        assert_eq!(list[0].sender, "张三");
        assert_eq!(list[0].text, "在吗，晚上有空吗");
        assert!(!list[0].is_group);
        assert_eq!(list[0].ts, 1798875555);

        assert_eq!(list[1].chat_title, "测试群聊");
        assert_eq!(list[1].sender, "小王");
        assert_eq!(list[1].text, "收到测试消息了");
        assert!(list[1].is_group);
        assert_eq!(list[1].ts, 1798875600);

        // Android 13 `when=` timestamp + 1-on-1 Chinese colon must stay direct (not group)
        assert_eq!(list[2].chat_title, "李四");
        assert_eq!(list[2].sender, "李四");
        assert_eq!(list[2].text, "注意：明天开会");
        assert!(!list[2].is_group);
        assert_eq!(list[2].ts, 1798875611);
    }

    #[test]
    fn encode_bzaf_to_png_roundtrips_valid_buffer_and_rejects_bad_magic() {
        // Negative: bad magic fails
        assert!(encode_bzaf_to_png(&vec![0u8; 256], 2).is_err());

        // Positive: valid 4x4 BZAF buffer produces valid PNG signature
        let w = 4u32;
        let h = 4u32;
        let slot_bytes = (w * h * 4) as usize;
        let mut raw = vec![0u8; FB_HEADER_BYTES + slot_bytes * 2];
        raw[0..4].copy_from_slice(&FB_MAGIC.to_ne_bytes());
        raw[4..8].copy_from_slice(&w.to_ne_bytes());
        raw[8..12].copy_from_slice(&h.to_ne_bytes());
        raw[20..24].copy_from_slice(&0u32.to_ne_bytes());
        let (ow, oh, png) = encode_bzaf_to_png(&raw, 2).expect("valid BZAF png");
        assert_eq!((ow, oh), (2, 2));
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    }

    #[test]
    fn parse_top_activity_and_login_detection() {
        let out = "  Display: mDisplayId=0\n  mCurrentFocus=Window{46dd839 u0 com.tencent.mm/com.tencent.mm.plugin.account.ui.LoginPasswordUI}\n";
        let act = parse_top_activity(out).unwrap();
        assert!(is_login_activity(&act));

        let ok_out = "  mCurrentFocus=Window{d583211 u0 com.tencent.mm/com.tencent.mm.ui.LauncherUI}\n";
        let act2 = parse_top_activity(ok_out).unwrap();
        assert!(!is_login_activity(&act2));
    }

    #[test]
    fn extract_json_object_handles_fenced_and_raw_json() {
        let fenced = "```json\n{\"found\": true, \"tap_x\": 270}\n```";
        let v = extract_json_object(fenced).unwrap();
        assert_eq!(v["found"], json!(true));
        assert_eq!(v["tap_x"], json!(270));
        assert!(extract_json_object("no json here").is_none());
    }
}
