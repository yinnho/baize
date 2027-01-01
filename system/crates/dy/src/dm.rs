//! Douyin 1-on-1 Direct Message (私信) bridge into 建木 (`douyin:<uid>`).
//!
//! Reuses the already-logged-in `douyin_creator` `diting` session on
//! `https://creator.douyin.com/creator-micro/data/following/chat`:
//! - Strictly 1-on-1 friend/fan DMs (hard-filters group chats & system notices).
//! - Syncs inbound DMs into `/home/chats/douyin:<uid>/{chat.json,messages.jsonl}` so they appear
//!   natively inside 建木 alongside WeChat and `agent://` peers.
//! - Honors per-contact 建木 mode (`direct` = manual reply by owner, `proxy` = zero-tool sandbox
//!   auto-reply by Baize using brand KB).
//! - Always restores the `diting` session back to `/creator-micro/interactive/comment` on exit so
//!   Douyin comment auto-reply is never disrupted.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use baize_common::jianmu::{
    self, JianmuMessage, TRANSPORT_DOUYIN_DM, WX_MODE_DIRECT, WX_MODE_PROXY,
};
use baize_common::send_agent_prompt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::creator::{
    diting_eval_json, diting_navigate, diting_post, effective_brand_kb, ensure_diting_session,
    load_creator_state,
};
use crate::http::http_get;

const CREATOR_CHAT_URL: &str = "https://creator.douyin.com/creator-micro/data/following/chat";
const CREATOR_COMMENT_URL: &str = "https://creator.douyin.com/creator-micro/interactive/comment";
const DEFAULT_AGENT_SOCK: &str = "/run/aginx-agent.sock";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DouyinDmRow {
    pub uid: String,
    pub name: String,
    pub preview: String,
    pub time_label: String,
    pub unread: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DouyinDmSyncReport {
    pub scanned: usize,
    pub skipped_groups: usize,
    pub ingested: usize,
    pub auto_replied: usize,
    pub threads: Vec<DouyinDmRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct DmSeenState {
    #[serde(default)]
    last_fingerprint: BTreeMap<String, String>,
    /// Per-uid rolling set of seen message keys (capped at 40 per contact) so sending an outbound
    /// message NEVER causes earlier inbound previews to be re-ingested on the next sync.
    #[serde(default)]
    seen_keys: BTreeMap<String, Vec<String>>,
}

fn record_seen_key(seen: &mut DmSeenState, uid: &str, key: &str) {
    let k = key.trim();
    if k.is_empty() {
        return;
    }
    seen.last_fingerprint.insert(uid.to_string(), k.to_string());
    let list = seen.seen_keys.entry(uid.to_string()).or_default();
    if !list.iter().any(|x| x == k) {
        list.push(k.to_string());
        if list.len() > 40 {
            let drain = list.len() - 40;
            list.drain(0..drain);
        }
    }
}

fn has_seen_key(seen: &DmSeenState, uid: &str, key: &str) -> bool {
    let k = key.trim();
    if k.is_empty() {
        return false;
    }
    if seen.last_fingerprint.get(uid).map(String::as_str) == Some(k) {
        return true;
    }
    seen.seen_keys
        .get(uid)
        .map(|list| list.iter().any(|x| x == k))
        .unwrap_or(false)
}

fn is_online_status_preview(p: &str) -> bool {
    let p = p.trim();
    p.is_empty()
        || p == "在线"
        || p == "今天在线"
        || p == "刚刚在线"
        || p.ends_with("分钟内在线")
        || p.ends_with("小时内在线")
        || p.ends_with("天内在线")
}

fn seen_state_path(home: &Path) -> PathBuf {
    home.join("dy").join("dm_seen.json")
}

fn load_seen_state(home: &Path) -> DmSeenState {
    fs::read_to_string(seen_state_path(home))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_seen_state(home: &Path, st: &DmSeenState) -> Result<()> {
    let p = seen_state_path(home);
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(st)?)?;
    fs::rename(&tmp, &p)?;
    Ok(())
}

/// Deterministic, path-safe channel UID derived from a Douyin nickname or peer key.
/// Never contains `/`, `..`, or shell/path metacharacters.
pub fn peer_uid_for_name(name: &str) -> String {
    let trimmed = name.trim();
    if !trimmed.is_empty()
        && trimmed.len() <= 32
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return trimmed.to_ascii_lowercase();
    }
    // FNV-1a 64-bit hash -> stable 16-hex ASCII uid
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in trimmed.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("u_{h:016x}")
}

/// Strictly filter out Douyin group chats, group invites, and system notification rows.
pub fn is_group_or_system_row(name: &str, preview: &str) -> bool {
    let n = name.trim();
    let p = preview.trim();
    if n.is_empty() {
        return true;
    }
    // Skip unhydrated PCIM virtual-list rows whose title is still a raw 9+ digit numeric UID
    if n.len() >= 9 && n.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    let sys_names = [
        "抖音创作小助手",
        "抖音小助手",
        "系统通知",
        "陌生人消息",
        "群聊",
        "服务通知",
    ];
    if sys_names.iter().any(|s| n == *s) {
        return true;
    }
    if n.contains("群") && (p.contains("人在线") || p.contains("个朋友在线") || p.contains("进群"))
    {
        return true;
    }
    if p.contains("个朋友在线")
        || p.contains("人在线")
        || p.contains("[群聊邀请]")
        || p.contains("邀请你加入群聊")
        || p.contains("加入了群聊")
        || p.contains("加入群聊")
        || p.contains("新成员可查看历史消息")
        || p.contains("对方回复或关注你之前")
    {
        return true;
    }
    false
}

/// Wait up to `max_wait` for the ByteDance PCIM micro-frontend to mount AND finish async
/// nickname hydration (PCIM initially renders numeric UIDs before `user_profile` resolves).
fn wait_im_mounted(sid: &str, max_wait: Duration) -> Result<()> {
    let t0 = Instant::now();
    let mut items_seen_at: Option<Instant> = None;
    while t0.elapsed() < max_wait {
        let ready = diting_eval_json(
            sid,
            r#"(function(){
              var ready = (document.body && document.body.innerText || '').indexOf('陌生人消息') >= 0;
              var rows = Array.from(document.querySelectorAll("[class*='conversationConversationItemwrapper']"));
              var numericOnly = 0;
              for (var i = 0; i < rows.length && i < 12; i++) {
                var t = rows[i].querySelector("[class*='conversationConversationItemtitle']");
                var name = t ? (t.innerText || '').trim().split(/\n+/)[0].trim() : '';
                if (/^\d{9,}$/.test(name)) numericOnly++;
              }
              return JSON.stringify({ ready: ready, items: rows.length, numeric_only: numericOnly });
            })()"#,
            8_000,
        )
        .ok();
        if let Some(v) = ready {
            let is_ready = v.get("ready").and_then(|b| b.as_bool()).unwrap_or(false);
            let items = v.get("items").and_then(|n| n.as_u64()).unwrap_or(0);
            let numeric_only = v.get("numeric_only").and_then(|n| n.as_u64()).unwrap_or(0);
            if is_ready && items > 0 {
                let first_seen = *items_seen_at.get_or_insert_with(Instant::now);
                // Wait until nicknames hydrate (at most 1 numeric default-named user in top 12),
                // or at least 4.5s after mount so profile RPCs have settled.
                if (numeric_only <= 1 && first_seen.elapsed() >= Duration::from_millis(1200))
                    || first_seen.elapsed() >= Duration::from_millis(4500)
                {
                    return Ok(());
                }
            }
        }
        thread::sleep(Duration::from_millis(700));
    }
    bail!("抖音私信页面加载超时（请确认抖音助手创作者登录态正常）")
}

fn scrape_dm_rows(sid: &str) -> Result<Vec<(String, String, String, u32)>> {
    let js = r#"(function(){
      var rows = Array.from(document.querySelectorAll("[class*='conversationConversationItemwrapper']"));
      var out = [];
      for (var i = 0; i < rows.length && i < 30; i++) {
        var row = rows[i];
        var titleEl = row.querySelector("[class*='conversationConversationItemtitle']");
        var rawTitle = titleEl ? (titleEl.innerText || "").trim() : "";
        var name = rawTitle ? rawTitle.split(/\n+/)[0].trim() : "";
        var lines = (row.innerText || "").split(/\n+/).map(function(s){ return s.trim(); }).filter(Boolean);
        if (!name && lines.length > 0) name = lines[0];
        var timeLbl = lines.length >= 2 ? lines[1] : "";
        var preview = lines.length >= 3 ? lines.slice(2).join(" ") : (lines.length === 2 ? lines[1] : "");
        var badgeEl = row.querySelector("[class*='badge'], [class*='unread'], [class*='Badge']");
        var unread = 0;
        if (badgeEl) {
          var n = parseInt((badgeEl.innerText || "").trim(), 10);
          if (!isNaN(n) && n > 0) unread = n;
        }
        if (name) out.push({ name: name, time: timeLbl, preview: preview, unread: unread });
      }
      return JSON.stringify(out);
    })()"#;
    let val = diting_eval_json(sid, js, 12_000)?;
    let arr = val.as_array().cloned().unwrap_or_default();
    let mut out = Vec::new();
    for item in arr {
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let preview = item
            .get("preview")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let time_lbl = item
            .get("time")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let unread = item.get("unread").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        if !name.is_empty() {
            out.push((name, preview, time_lbl, unread));
        }
    }
    Ok(out)
}

fn send_dm_in_session(sid: &str, peer_name: &str, text: &str) -> Result<()> {
    let target_json = serde_json::to_string(peer_name)?;
    let click_js = format!(
        r#"(function(){{
          var want = {target_json};
          var rows = Array.from(document.querySelectorAll("[class*='conversationConversationItemwrapper']"));
          var hit = rows.find(function(r){{
            var t = r.querySelector("[class*='conversationConversationItemtitle']");
            var tn = t ? (t.innerText || "").trim().split(/\n+/)[0].trim() : "";
            return tn === want;
          }}) || rows.find(function(r){{ return (r.innerText || "").indexOf(want) >= 0; }});
          if (!hit) return JSON.stringify({{ ok: false, err: "未找到联系人: " + want }});
          var pk = Object.keys(hit).find(function(k){{ return k.startsWith("__reactProps$"); }});
          if (pk && hit[pk] && typeof hit[pk].onMouseDown === "function") {{
            hit[pk].onMouseDown({{ preventDefault: function(){{}}, stopPropagation: function(){{}}, currentTarget: hit, target: hit, button: 0 }});
          }}
          hit.click();
          return JSON.stringify({{ ok: true }});
        }})()"#
    );
    let click_res = diting_eval_json(sid, &click_js, 10_000)?;
    if !click_res
        .get("ok")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        let err = click_res
            .get("err")
            .and_then(|v| v.as_str())
            .unwrap_or("打开私信会话失败");
        bail!("{err}");
    }
    thread::sleep(Duration::from_millis(1600));

    // Step 1: Paste text into ByteDance EditorKit (.zone-container / Slate) via ClipboardEvent("paste")
    let text_json = serde_json::to_string(text)?;
    let paste_js = format!(
        r#"(function(){{
          var msg = {text_json};
          var ed = document.querySelector(".zone-container[contenteditable='true']")
                || document.querySelector("[data-slate-editor='true']")
                || document.querySelector("[contenteditable='true'][class*='messageEditorinputArea']")
                || document.querySelector("[contenteditable='true']");
          if (!ed) return JSON.stringify({{ ok: false, err: "未找到私信输入框" }});
          ed.focus();
          try {{
            var dt = new DataTransfer();
            dt.setData("text/plain", msg);
            ed.dispatchEvent(new ClipboardEvent("paste", {{ clipboardData: dt, bubbles: true, cancelable: true }}));
          }} catch(e) {{}}
          return JSON.stringify({{ ok: true }});
        }})()"#
    );
    let paste_res = diting_eval_json(sid, &paste_js, 10_000)?;
    if !paste_res
        .get("ok")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        let err = paste_res
            .get("err")
            .and_then(|v| v.as_str())
            .unwrap_or("未找到私信输入框");
        bail!("{err}");
    }
    thread::sleep(Duration::from_millis(450));

    // Step 2: Verify text is in EditorKit (fallback to execCommand if empty), locate the rightmost
    // Send <svg> button on the editor row (x > edRc.right), and invoke its React onClick + return
    // its screen coordinates for native diting /click_xy fallback.
    let submit_js = format!(
        r#"(function(){{
          var msg = {text_json};
          var ed = document.querySelector(".zone-container[contenteditable='true']")
                || document.querySelector("[data-slate-editor='true']")
                || document.querySelector("[contenteditable='true']");
          if (!ed) return JSON.stringify({{ ok: false, err: "私信输入框消失" }});
          var clean = (ed.innerText || "").replace(/\u200b/g, "").trim();
          if (!clean) {{
            ed.focus();
            try {{ document.execCommand("insertText", false, msg); }} catch(e) {{}}
            clean = (ed.innerText || "").replace(/\u200b/g, "").trim();
          }}
          if (!clean) return JSON.stringify({{ ok: false, err: "私信输入框未能填入文字" }});
          var sendSvg = document.querySelector("svg.e2e-send-msg-btn")
                     || document.querySelector("[class*='messageMsgInputpublishBtn']");
          if (!sendSvg) {{
            var edRc = ed.getBoundingClientRect();
            var svgs = Array.from(document.querySelectorAll("svg")).filter(function(el){{
              var r = el.getBoundingClientRect();
              if (r.width < 18 || r.width > 56 || r.height < 18 || r.height > 56) return false;
              var pk = Object.keys(el).find(function(k){{ return k.startsWith("__reactProps$"); }});
              var hasClick = !!(pk && el[pk] && typeof el[pk].onClick === "function");
              return hasClick && Math.abs(r.top - edRc.top) <= 45 && r.left >= edRc.right - 10;
            }}).sort(function(a, b){{
              return b.getBoundingClientRect().left - a.getBoundingClientRect().left;
            }});
            if (svgs.length > 0) sendSvg = svgs[0];
          }}
          var sx = 0, sy = 0, clicked = false;
          if (sendSvg) {{
            var r = sendSvg.getBoundingClientRect();
            sx = Math.round(r.left + r.width / 2);
            sy = Math.round(r.top + r.height / 2);
            var pk = Object.keys(sendSvg).find(function(k){{ return k.startsWith("__reactProps$"); }});
            try {{
              if (pk && sendSvg[pk] && typeof sendSvg[pk].onClick === "function") {{
                sendSvg[pk].onClick({{ preventDefault: function(){{}}, stopPropagation: function(){{}}, currentTarget: sendSvg, target: sendSvg }});
                clicked = true;
              }}
            }} catch(e) {{}}
          }}
          return JSON.stringify({{ ok: true, clicked: clicked, sx: sx, sy: sy }});
        }})()"#
    );
    let submit_res = diting_eval_json(sid, &submit_js, 10_000)?;
    if !submit_res
        .get("ok")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        let err = submit_res
            .get("err")
            .and_then(|v| v.as_str())
            .unwrap_or("发送私信失败");
        bail!("{err}");
    }
    thread::sleep(Duration::from_millis(700));

    // Step 3: Verify delivery AND wait for `imapi.douyin.com/v1/message/send` + DOM bubble
    // (PCIM renders chat messages in flex column-reverse, so newest bubble is at index 0).
    // NEVER navigate away before the XHR finishes!
    let snippet: String = text.chars().take(12).collect();
    let snippet_json = serde_json::to_string(&snippet)?;
    let verify_js = format!(
        r#"(function(){{
          var want = {snippet_json};
          var ed = document.querySelector(".zone-container[contenteditable='true']")
                || document.querySelector("[data-slate-editor='true']")
                || document.querySelector("[contenteditable='true']");
          var rem = ed ? (ed.innerText || "").replace(/\u200b/g, "").trim() : "";
          var bubbles = Array.from(document.querySelectorAll("[class*='MessageItemTextbubbleTextContent']"));
          var appeared = bubbles.some(function(el){{ return (el.innerText || "").indexOf(want) >= 0; }});
          return JSON.stringify({{ remaining: rem, appeared: appeared }});
        }})()"#
    );
    let mut click_xy_tried = false;
    let mut delivered = false;
    for _ in 0..8 {
        let v = diting_eval_json(sid, &verify_js, 8_000).unwrap_or_default();
        let rem = v.get("remaining").and_then(|x| x.as_str()).unwrap_or("");
        let appeared = v.get("appeared").and_then(|x| x.as_bool()).unwrap_or(false);
        if rem.is_empty() && appeared {
            delivered = true;
            break;
        }
        if !rem.is_empty() && !click_xy_tried {
            click_xy_tried = true;
            let sx = submit_res.get("sx").and_then(|x| x.as_i64()).unwrap_or(0);
            let sy = submit_res.get("sy").and_then(|x| x.as_i64()).unwrap_or(0);
            if sx > 0 && sy > 0 {
                let _ = diting_post(
                    &format!("/session/{sid}/click_xy"),
                    &json!({ "x": sx, "y": sy }),
                    "点击抖音私信发送按钮",
                );
            }
        }
        thread::sleep(Duration::from_millis(550));
    }
    if !delivered {
        bail!("抖音私信未能送达（聊天区未出现发送气泡，请重试）");
    }
    // Give IM SDK a short grace period so server ACK settles before navigating away
    thread::sleep(Duration::from_millis(800));
    Ok(())
}

/// Convert common Douyin bracket text emojis (`[微笑]`, `[赞]`, etc.) into native Unicode emojis.
pub fn map_douyin_emojis(text: &str) -> String {
    if !text.contains('[') {
        return text.to_string();
    }
    const TABLE: &[(&str, &str)] = &[
        ("[微笑]", "😊"),
        ("[大笑]", "😄"),
        ("[笑哭]", "😂"),
        ("[捂脸]", "🤦"),
        ("[赞]", "👍"),
        ("[强]", "👍"),
        ("[爱心]", "❤️"),
        ("[送心]", "💝"),
        ("[比心]", "🫶"),
        ("[玫瑰]", "🌹"),
        ("[抱拳]", "🙏"),
        ("[谢谢]", "🙏"),
        ("[握手]", "🤝"),
        ("[加油]", "💪"),
        ("[鼓掌]", "👏"),
        ("[666]", "🤙"),
        ("[火]", "🔥"),
        ("[思考]", "🤔"),
        ("[惊讶]", "😮"),
        ("[偷笑]", "🤭"),
        ("[奸笑]", "😏"),
        ("[呲牙]", "😁"),
        ("[害羞]", "😳"),
        ("[调皮]", "😜"),
        ("[酷]", "😎"),
        ("[哭]", "😢"),
        ("[流泪]", "😢"),
        ("[发怒]", "😠"),
        ("[OK]", "👌"),
        ("[灵机一动]", "💡"),
    ];
    let mut out = text.to_string();
    for (k, v) in TABLE {
        if out.contains(k) {
            out = out.replace(k, v);
        }
    }
    out
}

/// Parse Douyin's CST relative time label (`"18:48"`, `"昨天 23:08"`, `"前天"`, `"刚刚"`)
/// into an accurate Unix timestamp so 建木's timeline sorts strictly chronologically.
pub fn parse_douyin_time_label(label: &str, now_ts: u64) -> u64 {
    let l = label.trim();
    if l.is_empty() || l == "刚刚" {
        return now_ts;
    }
    // CST = UTC+8
    let cst_now = now_ts + 8 * 3600;
    let day_start_cst = cst_now - (cst_now % 86_400);

    let parse_hm = |s: &str| -> Option<u64> {
        let (hh, mm) = s.trim().split_once(':')?;
        let h: u64 = hh.trim().parse().ok()?;
        let m: u64 = mm.trim().parse().ok()?;
        if h < 24 && m < 60 {
            Some(h * 3600 + m * 60)
        } else {
            None
        }
    };

    if let Some(hm_secs) = parse_hm(l) {
        let mut ts = (day_start_cst + hm_secs).saturating_sub(8 * 3600);
        if ts > now_ts + 120 {
            ts = ts.saturating_sub(86_400);
        }
        return ts;
    }
    if let Some(rest) = l.strip_prefix("昨天") {
        let hm_secs = parse_hm(rest).unwrap_or(12 * 3600);
        return (day_start_cst.saturating_sub(86_400) + hm_secs).saturating_sub(8 * 3600);
    }
    if l.starts_with("前天") {
        let hm_secs = l
            .strip_prefix("前天")
            .and_then(parse_hm)
            .unwrap_or(12 * 3600);
        return (day_start_cst.saturating_sub(2 * 86_400) + hm_secs).saturating_sub(8 * 3600);
    }
    if l.starts_with('周') || l.starts_with("星期") {
        return day_start_cst.saturating_sub(3 * 86_400 + 8 * 3600) + 12 * 3600;
    }
    now_ts
}

fn is_media_preview(preview: &str) -> bool {
    let p = preview.trim();
    p == "[表情]" || p == "[图片]" || p == "[动画表情]"
}

#[derive(Debug, Clone)]
struct ThreadBubble {
    is_self: bool,
    is_image: bool,
    text: String,
    img_url: String,
}

/// Click into a peer's DM thread ONCE and return up to the 10 most recent bubbles in strict
/// chronological order (top-to-bottom by `rect.y`), each annotated with real `is_self`
/// (`cx > paneMid`) and image URL if it is a sticker/photo bubble.
fn scrape_thread_bubbles(sid: &str, peer_name: &str) -> Vec<ThreadBubble> {
    let Ok(target_json) = serde_json::to_string(peer_name) else {
        return Vec::new();
    };
    let click_js = format!(
        r#"(function(){{
          var want = {target_json};
          var rows = Array.from(document.querySelectorAll("[class*='conversationConversationItemwrapper']"));
          var hit = rows.find(function(r){{
            var t = r.querySelector("[class*='conversationConversationItemtitle']");
            var tn = t ? (t.innerText || "").trim().split(/\n+/)[0].trim() : "";
            return tn === want;
          }}) || rows.find(function(r){{ return (r.innerText || "").indexOf(want) >= 0; }});
          if (!hit) return JSON.stringify({{ ok: false }});
          var pk = Object.keys(hit).find(function(k){{ return k.startsWith("__reactProps$"); }});
          if (pk && hit[pk] && typeof hit[pk].onMouseDown === "function") {{
            hit[pk].onMouseDown({{ preventDefault: function(){{}}, stopPropagation: function(){{}}, currentTarget: hit, target: hit, button: 0 }});
          }}
          hit.click();
          return JSON.stringify({{ ok: true }});
        }})()"#
    );
    let Ok(clicked) = diting_eval_json(sid, &click_js, 10_000) else {
        return Vec::new();
    };
    if !clicked.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Vec::new();
    }
    thread::sleep(Duration::from_millis(2000));

    let inspect_js = r#"(function(){
      var ed = document.querySelector(".zone-container[contenteditable='true']") || document.querySelector("[data-slate-editor='true']");
      var edRc = ed ? ed.getBoundingClientRect() : null;
      var paneMid = edRc ? (edRc.left + edRc.width / 2) : 1230;
      var nodes = Array.from(document.querySelectorAll(
        "[class*='MessageItemTextbubbleTextContent'], img[class*='MessageItemEmoji'], img[class*='MessageItemImage'], img[class*='commonMyImageimgReal']"
      ));
      var out = [];
      for (var i = 0; i < nodes.length; i++) {
        var el = nodes[i];
        var r = el.getBoundingClientRect ? el.getBoundingClientRect() : { left: 0, right: 0, top: 0, width: 0, height: 0 };
        if (r.width < 8 || r.height < 8 || r.left < 300) continue;
        var cx = (r.left + r.right) / 2;
        var isSelf = cx > paneMid;
        if (el.tagName === "IMG") {
          if (r.width < 55 || r.height < 55) continue;
          var src = el.currentSrc || el.src || "";
          if (!src || src.indexOf("http") !== 0) continue;
          out.push({ y: Math.round(r.top), is_self: isSelf, is_image: true, text: "[表情]", img_url: src });
        } else {
          var txt = (el.innerText || "").trim();
          if (!txt || txt === "我们已互相关注，可以开始聊天了") continue;
          out.push({ y: Math.round(r.top), is_self: isSelf, is_image: false, text: txt, img_url: "" });
        }
      }
      // Sort ascending by y (oldest top -> newest bottom) and keep last 10
      out.sort(function(a, b){ return a.y - b.y; });
      if (out.length > 10) out = out.slice(out.length - 10);
      return JSON.stringify(out);
    })()"#;
    let Ok(val) = diting_eval_json(sid, inspect_js, 10_000) else {
        return Vec::new();
    };
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .map(|item| ThreadBubble {
            is_self: item.get("is_self").and_then(|v| v.as_bool()).unwrap_or(false),
            is_image: item.get("is_image").and_then(|v| v.as_bool()).unwrap_or(false),
            text: item
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
            img_url: item
                .get("img_url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string(),
        })
        .filter(|b| !b.text.is_empty() || !b.img_url.is_empty())
        .collect()
}

fn download_douyin_media(url: &str) -> Option<Vec<u8>> {
    let url = url.trim();
    if url.is_empty() {
        return None;
    }
    let resp = http_get(
        url,
        &[
            ("Referer", "https://creator.douyin.com/"),
            ("User-Agent", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36"),
        ],
        true,
    )
    .ok()?;
    if resp.status == 200 && resp.body.len() >= 128 && resp.body.len() <= 8 * 1024 * 1024 {
        Some(resp.body)
    } else {
        None
    }
}

/// Upsert a `douyin:<uid>` thread in `/home/chats/` and ingest a new message if unseen.
/// Returns `true` if a new message was ingested.
pub fn ingest_dm_row(
    home: &Path,
    row: &DouyinDmRow,
    seen: &mut BTreeMap<String, String>,
) -> Result<bool> {
    let mut state = DmSeenState {
        last_fingerprint: seen.clone(),
        seen_keys: BTreeMap::new(),
    };
    let ok = ingest_dm_row_with_media(home, row, false, None, &mut state)?;
    *seen = state.last_fingerprint;
    Ok(ok)
}

fn ingest_dm_row_with_media(
    home: &Path,
    row: &DouyinDmRow,
    is_self: bool,
    media_bytes: Option<&[u8]>,
    seen: &mut DmSeenState,
) -> Result<bool> {
    let tid = format!("douyin:{}", row.uid);
    let mut meta = jianmu::read_chat_meta(home, &tid);
    let mut meta_dirty = false;
    if meta.thread_id.is_empty() {
        meta.thread_id = tid.clone();
        meta_dirty = true;
    }
    if meta.transport.is_empty() {
        meta.transport = TRANSPORT_DOUYIN_DM.into();
        meta_dirty = true;
    }
    if meta.uid.is_empty() {
        meta.uid = row.uid.clone();
        meta_dirty = true;
    }
    if meta.peer_uri.is_empty() {
        meta.peer_uri = format!("douyin://{}", row.uid);
        meta_dirty = true;
    }
    if meta.alias.trim().is_empty() {
        meta.alias = row.name.clone();
        meta_dirty = true;
    }
    // Fail-safe default for new Douyin contacts: manual (`direct`), owner can switch to `proxy`
    if meta.mode.trim().is_empty() {
        meta.mode = WX_MODE_DIRECT.into();
        meta_dirty = true;
    }
    if meta_dirty {
        let _ = jianmu::write_chat_meta(home, &tid, &meta);
    }

    let preview = row.preview.trim();
    if is_online_status_preview(preview) {
        return Ok(false);
    }
    let msg_ts = parse_douyin_time_label(&row.time_label, jianmu::now_unix_secs());
    let fp = preview.to_string();
    let ts_fp = format!("{msg_ts}|{fp}");
    let media_ts_key = format!("media|{msg_ts}");

    // Layer 1 dedup: rolling seen_keys set in dm_seen.json (never erased when sending outbound msgs)
    if has_seen_key(seen, &row.uid, &fp)
        || has_seen_key(seen, &row.uid, &ts_fp)
        || (is_media_preview(preview) && has_seen_key(seen, &row.uid, &media_ts_key))
    {
        return Ok(false);
    }

    // Layer 2 dedup: scan the last 30 persisted messages in messages.jsonl (not just last()!)
    // so outbound messages appended after an inbound message NEVER cause the inbound message to
    // be re-ingested when Douyin's conversation list still shows it.
    let rendered_text = map_douyin_emojis(preview);
    let existing = jianmu::read_chat_messages(home, &tid, 30);
    let is_dup_in_history = existing.iter().any(|m| {
        if is_media_preview(preview) && m.kind == "image" {
            let same_ts = (m.ts as i64 - msg_ts as i64).abs() <= 120;
            let same_size = media_bytes
                .map(|b| m.size == Some(b.len() as u64))
                .unwrap_or(false);
            return same_ts || same_size;
        }
        let same_text = m.text.trim() == rendered_text.trim() || m.text.trim() == preview;
        if !same_text {
            return false;
        }
        let same_ts = (m.ts as i64 - msg_ts as i64).abs() <= 300;
        same_ts || m.direction == "out"
    }) || existing
        .last()
        .map(|last| {
            last.text.trim() == rendered_text.trim()
                || last.text.trim() == preview
                || (is_media_preview(preview) && last.kind == "image")
        })
        .unwrap_or(false);

    if is_dup_in_history {
        record_seen_key(seen, &row.uid, &fp);
        record_seen_key(seen, &row.uid, &ts_fp);
        if is_media_preview(preview) {
            record_seen_key(seen, &row.uid, &media_ts_key);
        }
        return Ok(false);
    }

    record_seen_key(seen, &row.uid, &fp);
    record_seen_key(seen, &row.uid, &ts_fp);
    if is_media_preview(preview) {
        record_seen_key(seen, &row.uid, &media_ts_key);
    }

    let direction = if is_self { "out" } else { "in" };
    let sender = if is_self {
        "我 (抖音)".to_string()
    } else {
        row.name.clone()
    };

    if let Some(bytes) = media_bytes
        && let Ok((saved_path, fname)) = jianmu::save_chat_image(home, &tid, "recv", bytes)
    {
        let _ = jianmu::append_message(
            home,
            &JianmuMessage {
                id: jianmu::new_msg_id(),
                thread_id: tid,
                transport: TRANSPORT_DOUYIN_DM.into(),
                peer_uri: format!("douyin://{}", row.uid),
                direction: direction.into(),
                sender,
                ts: msg_ts,
                kind: "image".into(),
                text: String::new(),
                saved_path: Some(saved_path.to_string_lossy().to_string()),
                filename: Some(fname),
                size: Some(bytes.len() as u64),
            },
        );
        return Ok(true);
    }

    let _ = jianmu::append_message(
        home,
        &JianmuMessage {
            id: jianmu::new_msg_id(),
            thread_id: tid,
            transport: TRANSPORT_DOUYIN_DM.into(),
            peer_uri: format!("douyin://{}", row.uid),
            direction: direction.into(),
            sender,
            ts: msg_ts,
            kind: "text".into(),
            text: rendered_text,
            saved_path: None,
            filename: None,
            size: None,
        },
    );
    Ok(true)
}

const DM_SYNC_LOCK_PATH: &str = "/tmp/aginx-dy-dm.lock";

struct DmLockGuard(PathBuf);
impl Drop for DmLockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn acquire_dm_lock() -> Result<DmLockGuard> {
    let p = PathBuf::from(DM_SYNC_LOCK_PATH);
    if let Ok(raw) = fs::read_to_string(&p)
        && let Ok(pid) = raw.trim().parse::<u32>()
    {
        // Only treat lock as active if PID is alive and lock is < 180s old
        let fresh = fs::metadata(&p)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .map(|d| d < Duration::from_secs(180))
            .unwrap_or(false);
        if fresh && Path::new(&format!("/proc/{pid}")).exists() {
            bail!("已有另一轮抖音私信同步正在运行（PID {pid}），本轮跳过");
        }
    }
    let _ = fs::write(&p, format!("{}\n", std::process::id()));
    Ok(DmLockGuard(p))
}

fn draft_dm_auto_reply(home: &Path, uid: &str, peer_name: &str, inbound_text: &str) -> Option<String> {
    draft_dm_auto_reply_at(home, Path::new(DEFAULT_AGENT_SOCK), uid, peer_name, inbound_text)
}

fn draft_dm_auto_reply_at(
    home: &Path,
    sock: &Path,
    uid: &str,
    peer_name: &str,
    inbound_text: &str,
) -> Option<String> {
    let st = load_creator_state(home);
    let kb = effective_brand_kb(home, &st);
    let kb_snippet = if kb.len() > 6000 {
        let mut end = 6000;
        while end > 0 && !kb.is_char_boundary(end) {
            end -= 1;
        }
        &kb[..end]
    } else {
        kb.as_str()
    };
    let tid = format!("douyin:{uid}");
    let recent = jianmu::read_chat_messages(home, &tid, 6);
    let mut history = String::new();
    for m in &recent {
        let who = if m.direction == "out" {
            "我"
        } else {
            peer_name
        };
        let body = if !m.text.trim().is_empty() {
            m.text.trim()
        } else if m.kind == "image" {
            "[表情/图片]"
        } else {
            "[消息]"
        };
        history.push_str(&format!("{who}: {body}\n"));
    }
    let persona = st.reply_persona.trim();
    let persona_block = if persona.is_empty() {
        String::new()
    } else {
        format!("说话风格要求：{persona}\n")
    };
    let prompt = format!(
        "你是白泽（代主人在建木里回复抖音好友私信）。只输出要直接发送的一段简短、口语、自然的中文回复（不超过 60 字），不要加引号、不要解释、不要编造未证实信息；若涉及私人承诺、报价合作或你拿不准的事，礼貌说明已转告主人稍后亲自回复。\n\
         {persona_block}\
         已知产品与事实背景：\n{kb_snippet}\n\n\
         最近聊天记录：\n{history}\n\
         抖音好友「{peer_name}」最新发来私信：\n{inbound_text}"
    );
    let sess = format!("douyin-dm-{uid}");
    let reply = send_agent_prompt(
        sock,
        jianmu::GUEST_PROXY_AGENT,
        &sess,
        &prompt,
        Duration::from_secs(45),
        |_| {},
    )
    .ok()?;
    let clean = reply
        .reply
        .trim()
        .trim_matches('"')
        .trim_matches('「')
        .trim_matches('」')
        .trim();
    if clean.is_empty() {
        None
    } else {
        Some(clean.to_string())
    }
}

/// Sync 1-on-1 Douyin DMs into 建木 (`/home/jianmu/chats/chat-douyin_<uid>/`) and auto-reply for
/// contacts configured in `proxy` mode when `auto_reply == true`.
pub fn sync_dms(home: &Path, auto_reply: bool) -> Result<DouyinDmSyncReport> {
    let _lock = acquire_dm_lock()?;
    let sid = ensure_diting_session(home, false, CREATOR_CHAT_URL)
        .context("无法连接抖音创作者会话")?;
    let _ = diting_navigate(&sid, CREATOR_CHAT_URL);

    let res = (|| -> Result<DouyinDmSyncReport> {
        wait_im_mounted(&sid, Duration::from_secs(20))?;
        let raw_rows = scrape_dm_rows(&sid)?;
        let mut seen = load_seen_state(home);
        let profile = jianmu::read_profile(home);
        let mut report = DouyinDmSyncReport {
            scanned: raw_rows.len(),
            ..Default::default()
        };

        for (name, preview, time_label, unread) in raw_rows {
            if is_group_or_system_row(&name, &preview) {
                report.skipped_groups += 1;
                continue;
            }
            let uid = peer_uid_for_name(&name);
            let row = DouyinDmRow {
                uid: uid.clone(),
                name: name.clone(),
                preview: preview.clone(),
                time_label,
                unread,
            };
            let fp = row.preview.trim();
            let msg_ts_probe = parse_douyin_time_label(&row.time_label, jianmu::now_unix_secs());
            let media_ts_key = format!("media|{msg_ts_probe}");
            let unseen = !is_online_status_preview(fp)
                && !has_seen_key(&seen, &uid, fp)
                && !has_seen_key(&seen, &uid, &media_ts_key);
            if unseen {
                let bubbles = scrape_thread_bubbles(&sid, &name);
                if bubbles.is_empty() {
                    if ingest_dm_row_with_media(home, &row, false, None, &mut seen)? {
                        report.ingested += 1;
                    }
                } else {
                    // Only ingest bubbles AFTER the last known message in this thread so we catch
                    // every message sent between syncs without backfilling ancient pre-sync history.
                    let tid = format!("douyin:{uid}");
                    let existing = jianmu::read_chat_messages(home, &tid, 30);
                    let start_idx = if existing.is_empty() {
                        // First time seeing this thread: ingest only the last 3 bubbles
                        bubbles.len().saturating_sub(3)
                    } else {
                        // Find the latest bubble that already exists in messages.jsonl and start after it
                        let mut last_match: Option<usize> = None;
                        for (i, b) in bubbles.iter().enumerate() {
                            let rendered = map_douyin_emojis(&b.text);
                            let hit = existing.iter().any(|m| {
                                if b.is_image {
                                    m.kind == "image"
                                } else {
                                    m.text.trim() == rendered.trim() || m.text.trim() == b.text.trim()
                                }
                            });
                            if hit {
                                last_match = Some(i);
                            }
                        }
                        match last_match {
                            Some(idx) => idx + 1,
                            None => bubbles.len().saturating_sub(3),
                        }
                    };
                    let mut last_new_inbound: Option<String> = None;
                    for b in bubbles.iter().skip(start_idx) {
                        let b_row = DouyinDmRow {
                            uid: uid.clone(),
                            name: name.clone(),
                            preview: b.text.clone(),
                            time_label: row.time_label.clone(),
                            unread,
                        };
                        let media = if b.is_image && !b.img_url.is_empty() {
                            download_douyin_media(&b.img_url)
                        } else {
                            None
                        };
                        if ingest_dm_row_with_media(home, &b_row, b.is_self, media.as_deref(), &mut seen)? {
                            report.ingested += 1;
                            if !b.is_self {
                                last_new_inbound = Some(b.text.clone());
                            } else {
                                // Owner already replied after friend's message -> do not auto-reply
                                last_new_inbound = None;
                            }
                        }
                    }
                    // Mark conversation-list preview as seen so steady-state sync clicks 0 threads
                    record_seen_key(&mut seen, &uid, fp);
                    let mode = jianmu::effective_channel_mode(home, &profile, "douyin", &uid, false);
                    if auto_reply
                        && mode == WX_MODE_PROXY
                        && let Some(inbound_txt) = last_new_inbound
                        && let Some(reply_text) = draft_dm_auto_reply(home, &uid, &name, &inbound_txt)
                        && send_dm_in_session(&sid, &name, &reply_text).is_ok()
                    {
                        let _ = jianmu::append_message(
                            home,
                            &JianmuMessage {
                                id: jianmu::new_msg_id(),
                                thread_id: tid,
                                transport: TRANSPORT_DOUYIN_DM.into(),
                                peer_uri: format!("douyin://{uid}"),
                                direction: "out".into(),
                                sender: "白泽 (代聊)".into(),
                                ts: jianmu::now_unix_secs(),
                                kind: "text".into(),
                                text: reply_text.clone(),
                                saved_path: None,
                                filename: None,
                                size: None,
                            },
                        );
                        record_seen_key(&mut seen, &uid, &reply_text);
                        report.auto_replied += 1;
                    }
                }
            }
            report.threads.push(row);
        }
        let _ = save_seen_state(home, &seen);
        Ok(report)
    })();

    // Always restore session to comment page so comment auto-reply is never disturbed
    let _ = diting_navigate(&sid, CREATOR_COMMENT_URL);
    res
}

/// Send an outbound 1-on-1 Douyin DM from 建木 (`douyin:<uid>`).
pub fn send_dm(home: &Path, uid_or_name: &str, text: &str) -> Result<Value> {
    let text = text.trim();
    if text.is_empty() {
        bail!("私信内容不能为空");
    }
    let tid = if uid_or_name.starts_with("douyin:") {
        uid_or_name.to_string()
    } else {
        format!("douyin:{uid_or_name}")
    };
    let meta = jianmu::read_chat_meta(home, &tid);
    let display_name = if !meta.alias.trim().is_empty() {
        meta.alias.trim().to_string()
    } else {
        uid_or_name
            .strip_prefix("douyin:")
            .unwrap_or(uid_or_name)
            .to_string()
    };

    let sid = ensure_diting_session(home, false, CREATOR_CHAT_URL)
        .context("无法连接抖音创作者会话")?;
    let _ = diting_navigate(&sid, CREATOR_CHAT_URL);
    let res = (|| -> Result<()> {
        wait_im_mounted(&sid, Duration::from_secs(20))?;
        send_dm_in_session(&sid, &display_name, text)
    })();
    let _ = diting_navigate(&sid, CREATOR_COMMENT_URL);
    res?;

    // Record sent text in seen state (append-only, preserving earlier inbound keys)
    let uid = tid.strip_prefix("douyin:").unwrap_or(uid_or_name).to_string();
    let mut seen = load_seen_state(home);
    record_seen_key(&mut seen, &uid, text);
    let _ = save_seen_state(home, &seen);

    Ok(json!({ "ok": true, "uid": uid, "peer": display_name }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_filter_blocks_groups_and_allows_friends() {
        assert!(is_group_or_system_row("测试交流群", "今天3个朋友在线"));
        assert!(is_group_or_system_row("750053817900", "[群聊邀请]"));
        assert!(is_group_or_system_row("64905403503", "现在9958"));
        assert!(is_group_or_system_row("抖音创作小助手", "欢迎使用"));
        assert!(!is_group_or_system_row("测试好友", "您好 老师 这样的手机去哪里买啊"));
        assert!(!is_group_or_system_row("开发者甲", "协议就是这样写的"));
    }

    #[test]
    fn peer_uid_is_deterministic_and_path_safe() {
        let u1 = peer_uid_for_name("测试好友");
        let u2 = peer_uid_for_name("测试好友");
        assert_eq!(u1, u2);
        assert!(u1.starts_with("u_"));
        assert!(!u1.contains('/') && !u1.contains(".."));
        assert_eq!(peer_uid_for_name("AliceDev"), "alicedev");
    }

    #[test]
    fn ingest_dm_row_defaults_to_direct_dedups_and_preserves_proxy_mode() {
        let dir = std::env::temp_dir().join(format!("baize-dy-dm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let uid = peer_uid_for_name("测试好友");
        let row = DouyinDmRow {
            uid: uid.clone(),
            name: "测试好友".into(),
            preview: "您好老师这样的手机去哪里买".into(),
            time_label: "17:10".into(),
            unread: 1,
        };
        let mut seen = BTreeMap::new();
        assert!(ingest_dm_row(&dir, &row, &mut seen).unwrap());
        // Duplicate sync must be ignored
        assert!(!ingest_dm_row(&dir, &row, &mut seen).unwrap());

        let tid = format!("douyin:{uid}");
        let meta = jianmu::read_chat_meta(&dir, &tid);
        assert_eq!(meta.alias, "测试好友");
        assert_eq!(meta.mode, WX_MODE_DIRECT);

        // User switches friend to `proxy` (auto-reply) -> subsequent sync must preserve it
        let mut updated = meta.clone();
        updated.mode = WX_MODE_PROXY.into();
        jianmu::write_chat_meta(&dir, &tid, &updated).unwrap();
        let row2 = DouyinDmRow {
            preview: "有链接吗".into(),
            time_label: "17:12".into(),
            ..row
        };
        assert!(ingest_dm_row(&dir, &row2, &mut seen).unwrap());
        assert_eq!(jianmu::read_chat_meta(&dir, &tid).mode, WX_MODE_PROXY);

        // Emoji mapping & sticker image ingestion
        assert_eq!(map_douyin_emojis("你好[微笑][赞]"), "你好😊👍");
        let fake_png = b"\x89PNG\r\n\x1a\nfake-sticker-bytes";
        let sticker_row = DouyinDmRow {
            preview: "[表情]".into(),
            time_label: "17:15".into(),
            ..row2
        };
        let mut seen_state = DmSeenState::default();
        assert!(ingest_dm_row_with_media(&dir, &sticker_row, false, Some(fake_png), &mut seen_state).unwrap());
        let msgs = jianmu::read_chat_messages(&dir, &tid, 10);
        let last = msgs.last().unwrap();
        assert_eq!(last.kind, "image");
        assert!(last.saved_path.as_deref().unwrap_or("").contains("Image"));

        // Regression test for duplicate sticker after outbound reply:
        // After owner sends an outbound message ("搞定了"), `last()` is no longer the sticker,
        // and `last_fingerprint` is updated to "搞定了". Subsequent dm-sync seeing the same
        // `[表情]` (17:15) MUST NOT re-ingest it (even with empty seen_state)!
        let _ = jianmu::append_message(
            &dir,
            &JianmuMessage {
                id: jianmu::new_msg_id(),
                thread_id: tid.clone(),
                transport: TRANSPORT_DOUYIN_DM.into(),
                peer_uri: format!("douyin://{uid}"),
                direction: "out".into(),
                sender: "我 (本机)".into(),
                ts: jianmu::now_unix_secs(),
                kind: "text".into(),
                text: "搞定了".into(),
                saved_path: None,
                filename: None,
                size: None,
            },
        );
        record_seen_key(&mut seen_state, &uid, "搞定了");
        assert!(!ingest_dm_row_with_media(&dir, &sticker_row, false, Some(fake_png), &mut seen_state).unwrap());

        // Outbound message sent from owner's other Douyin App (`is_self == true`) must be stored as `out`
        let self_app_row = DouyinDmRow {
            preview: "再测一下".into(),
            time_label: "刚刚".into(),
            ..sticker_row.clone()
        };
        assert!(ingest_dm_row_with_media(&dir, &self_app_row, true, None, &mut seen_state).unwrap());
        let last_self = jianmu::read_chat_messages(&dir, &tid, 1).pop().unwrap();
        assert_eq!(last_self.direction, "out");
        assert_eq!(last_self.sender, "我 (抖音)");

        // Online status previews must be ignored
        let online_row = DouyinDmRow {
            preview: "1小时内在线".into(),
            time_label: "15:00".into(),
            ..sticker_row.clone()
        };
        assert!(!ingest_dm_row_with_media(&dir, &online_row, false, None, &mut seen_state).unwrap());

        // Timeline ordering: today 18:48 > today 10:51 > yesterday 23:08 > 2 days ago
        let now = 1_798_808_000u64;
        let t_today_late = parse_douyin_time_label("18:48", now);
        let t_today_early = parse_douyin_time_label("10:51", now);
        let t_yest = parse_douyin_time_label("昨天 23:08", now);
        let t_2d = parse_douyin_time_label("前天", now);
        assert!(t_today_late > t_today_early);
        assert!(t_today_early > t_yest);
        assert!(t_yest > t_2d);

        // Layer-2 dedup must still prevent duplicates even if seen_state is completely wiped
        // AND outbound message was appended AFTER the sticker!
        let mut empty_seen = DmSeenState::default();
        assert!(!ingest_dm_row_with_media(&dir, &sticker_row, false, Some(fake_png), &mut empty_seen).unwrap());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn draft_dm_auto_reply_uses_guest_proxy_sandbox_and_recent_context() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::net::UnixListener;

        let dir = std::env::temp_dir().join(format!("baize-dy-draft-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("agent.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        let tid = "douyin:u_testpeer".to_string();
        let _ = jianmu::append_message(
            &dir,
            &JianmuMessage {
                id: jianmu::new_msg_id(),
                thread_id: tid,
                transport: TRANSPORT_DOUYIN_DM.into(),
                peer_uri: "douyin://u_testpeer".into(),
                direction: "in".into(),
                sender: "测试好友".into(),
                ts: jianmu::now_unix_secs(),
                kind: "text".into(),
                text: "牛，回头我安装试试".into(),
                saved_path: None,
                filename: None,
                size: None,
            },
        );

        let srv = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let req: Value = serde_json::from_str(&line).unwrap();
            let resp = json!({
                "jsonrpc": "2.0",
                "id": 1,
                "result": {
                    "reply": "「可以的，只要原厂线刷包还在就能刷回安卓」",
                    "steps": 1,
                    "stopReason": "end_turn"
                }
            });
            let _ = writeln!(stream, "{}", resp);
            req
        });

        let drafted = draft_dm_auto_reply_at(
            &dir,
            &sock,
            "u_testpeer",
            "测试好友",
            "假如我手机刷成白泽系统，后面还能刷回来吗？",
        )
        .expect("must return drafted reply");

        let req = srv.join().unwrap();
        // Regression guard: agent MUST be `guest_proxy` (never swapped with message!)
        assert_eq!(req["params"]["agent"], jianmu::GUEST_PROXY_AGENT);
        assert_eq!(req["params"]["conversation"], "douyin-dm-u_testpeer");
        let msg = req["params"]["message"].as_str().unwrap_or("");
        assert!(msg.contains("牛，回头我安装试试"), "must include chat history");
        assert!(
            msg.contains("后面还能刷回来吗"),
            "must include latest inbound message"
        );
        // Trims corner quotes
        assert_eq!(drafted, "可以的，只要原厂线刷包还在就能刷回安卓");

        let _ = fs::remove_dir_all(&dir);
    }
}
