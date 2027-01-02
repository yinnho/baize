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
use std::fs::{self, OpenOptions, TryLockError};
use std::io::{Read, Seek, SeekFrom, Write};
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
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub conv_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sec_uid: String,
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
    /// Permanent ByteDance PCIM `conversationId` (e.g. `"0:1:<uidA>:<uidB>"`) -> local `<uid>`.
    #[serde(default)]
    conv_to_uid: BTreeMap<String, String>,
    /// Permanent ByteDance PCIM `toParticipantSecUserId` (`"MS4wLjABAAAA..."`) -> local `<uid>`.
    #[serde(default)]
    sec_to_uid: BTreeMap<String, String>,
    /// Reverse lookup: local `<uid>` -> PCIM `conversationId`.
    #[serde(default)]
    uid_to_conv: BTreeMap<String, String>,
    /// Reverse lookup: local `<uid>` -> PCIM `toParticipantSecUserId`.
    #[serde(default)]
    uid_to_sec: BTreeMap<String, String>,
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

fn fnv1a_64_hex(input: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in input.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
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
    format!("u_{}", fnv1a_64_hex(trimmed))
}

/// Derive a permanent path-safe UID from ByteDance PCIM's immutable `conversationId` or `sec_uid`.
/// Falls back to `peer_uid_for_name` only when neither immutable identifier is present.
pub fn stable_uid_for_identity(conv_id: &str, sec_uid: &str, fallback_name: &str) -> String {
    let conv = conv_id.trim();
    if !conv.is_empty() {
        return format!("c_{}", fnv1a_64_hex(conv));
    }
    let sec = sec_uid.trim();
    if !sec.is_empty() {
        return format!("s_{}", fnv1a_64_hex(sec));
    }
    peer_uid_for_name(fallback_name)
}

/// Resolve a contact's local 建木 `<uid>` using permanent PCIM identifiers (`conv_id` / `sec_uid`)
/// while seamlessly binding existing legacy nickname-hashed chats on first sync so upgrading never
/// splits chat history or drops per-contact `proxy` settings.
fn resolve_peer_uid(
    home: &Path,
    seen: &mut DmSeenState,
    name: &str,
    conv_id: &str,
    sec_uid: &str,
) -> String {
    let conv = conv_id.trim();
    let sec = sec_uid.trim();

    let uid = if !conv.is_empty()
        && let Some(existing) = seen.conv_to_uid.get(conv)
    {
        existing.clone()
    } else if !sec.is_empty()
        && let Some(existing) = seen.sec_to_uid.get(sec)
    {
        existing.clone()
    } else {
        let legacy = peer_uid_for_name(name);
        let legacy_tid = format!("douyin:{legacy}");
        let legacy_exists = jianmu::chat_meta_path(home, &legacy_tid).is_file()
            || seen.seen_keys.contains_key(&legacy)
            || seen.last_fingerprint.contains_key(&legacy);
        let legacy_bound_elsewhere = (!conv.is_empty()
            && seen.uid_to_conv.get(&legacy).is_some_and(|c| c != conv))
            || (!sec.is_empty() && seen.uid_to_sec.get(&legacy).is_some_and(|s| s != sec));

        if legacy_exists && !legacy_bound_elsewhere {
            legacy
        } else {
            stable_uid_for_identity(conv, sec, name)
        }
    };

    if !conv.is_empty() {
        seen.conv_to_uid.insert(conv.to_string(), uid.clone());
        seen.uid_to_conv.insert(uid.clone(), conv.to_string());
    }
    if !sec.is_empty() {
        seen.sec_to_uid.insert(sec.to_string(), uid.clone());
        seen.uid_to_sec.insert(uid.clone(), sec.to_string());
    }
    uid
}

/// Deterministic group-chat predicate backed by PCIM React fiber metadata plus text/system heuristics.
pub fn is_group_or_system_identity(name: &str, preview: &str, conv_id: &str, sec_uid: &str, fiber_is_group: bool) -> bool {
    let conv = conv_id.trim();
    let sec = sec_uid.trim();
    if fiber_is_group || (!conv.is_empty() && !conv.starts_with("0:1:") && sec.is_empty()) {
        return true;
    }
    is_group_or_system_row(name, preview)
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

#[derive(Debug, Clone)]
struct ScrapedDmRow {
    name: String,
    preview: String,
    time_label: String,
    unread: u32,
    conv_id: String,
    sec_uid: String,
    is_group: bool,
}

const JS_EXTRACT_FIBER_META: &str = r#"
function extractFiberMeta(row) {
  var convId = "";
  var secUid = "";
  var isGroup = false;
  var fk = Object.keys(row).find(function(k){ return k.indexOf("__reactFiber$") === 0; });
  var cur = fk ? row[fk] : null;
  for (var d = 0; cur && d < 12; d++, cur = cur.return) {
    var mp = cur.memoizedProps || {};
    if (!convId && mp.virtualItem && typeof mp.virtualItem.id === "string" && mp.virtualItem.id) {
      convId = mp.virtualItem.id;
    }
    if (!convId && typeof cur.key === "string" && (/^0:1:\d+:\d+$/.test(cur.key) || /^\d{10,}$/.test(cur.key))) {
      convId = cur.key;
    }
    var c = mp.conversation;
    if (c && typeof c === "object") {
      if (!convId && typeof c.id === "string" && c.id) convId = c.id;
      if (!secUid) {
        var s = c.toParticipantSecUserId || c._toParticipantSecUserId || "";
        if (typeof s === "string" && s) secUid = s;
      }
      if (c.conversationType === 2 || c.type === 2 || c.isGroup === true) {
        isGroup = true;
      }
    }
  }
  if (!isGroup && convId && convId.indexOf("0:1:") !== 0 && !secUid) {
    isGroup = true;
  }
  return { convId: convId, secUid: secUid, isGroup: isGroup };
}
"#;

fn build_click_dm_row_js(peer_name: &str, conv_id: &str, sec_uid: &str) -> Result<String> {
    let target_name = serde_json::to_string(peer_name)?;
    let target_conv = serde_json::to_string(conv_id)?;
    let target_sec = serde_json::to_string(sec_uid)?;
    Ok(format!(
        r#"(function(){{
          {JS_EXTRACT_FIBER_META}
          var wantName = {target_name};
          var wantConv = {target_conv};
          var wantSec = {target_sec};
          var rows = Array.from(document.querySelectorAll("[class*='conversationConversationItemwrapper']"));
          var hit = null;
          if (wantConv) {{
            hit = rows.find(function(r){{ return extractFiberMeta(r).convId === wantConv; }});
          }}
          if (!hit && wantSec) {{
            hit = rows.find(function(r){{ return extractFiberMeta(r).secUid === wantSec; }});
          }}
          if (!hit && wantName) {{
            hit = rows.find(function(r){{
              var m = extractFiberMeta(r);
              if (wantConv && m.convId && m.convId !== wantConv) return false;
              var t = r.querySelector("[class*='conversationConversationItemtitle']");
              var tn = t ? (t.innerText || "").trim().split(/\n+/)[0].trim() : "";
              return tn === wantName;
            }}) || rows.find(function(r){{
              var m = extractFiberMeta(r);
              if (wantConv && m.convId && m.convId !== wantConv) return false;
              return (r.innerText || "").indexOf(wantName) >= 0;
            }});
          }}
          if (!hit) return JSON.stringify({{ ok: false, err: "未找到联系人: " + (wantName || wantConv || wantSec) }});
          var pk = Object.keys(hit).find(function(k){{ return k.startsWith("__reactProps$"); }});
          if (pk && hit[pk] && typeof hit[pk].onMouseDown === "function") {{
            hit[pk].onMouseDown({{ preventDefault: function(){{}}, stopPropagation: function(){{}}, currentTarget: hit, target: hit, button: 0 }});
          }}
          hit.click();
          return JSON.stringify({{ ok: true }});
        }})()"#
    ))
}

fn scrape_dm_rows(sid: &str) -> Result<Vec<ScrapedDmRow>> {
    let js = format!(
        r#"(function(){{
      {JS_EXTRACT_FIBER_META}
      var rows = Array.from(document.querySelectorAll("[class*='conversationConversationItemwrapper']"));
      var out = [];
      for (var i = 0; i < rows.length && i < 30; i++) {{
        var row = rows[i];
        var titleEl = row.querySelector("[class*='conversationConversationItemtitle']");
        var rawTitle = titleEl ? (titleEl.innerText || "").trim() : "";
        var name = rawTitle ? rawTitle.split(/\n+/)[0].trim() : "";
        var lines = (row.innerText || "").split(/\n+/).map(function(s){{ return s.trim(); }}).filter(Boolean);
        if (!name && lines.length > 0) name = lines[0];
        var timeLbl = lines.length >= 2 ? lines[1] : "";
        var preview = lines.length >= 3 ? lines.slice(2).join(" ") : (lines.length === 2 ? lines[1] : "");
        var badgeEl = row.querySelector("[class*='badge'], [class*='unread'], [class*='Badge']");
        var unread = 0;
        if (badgeEl) {{
          var n = parseInt((badgeEl.innerText || "").trim(), 10);
          if (!isNaN(n) && n > 0) unread = n;
        }}
        var meta = extractFiberMeta(row);
        if (name) out.push({{
          name: name,
          time: timeLbl,
          preview: preview,
          unread: unread,
          conv_id: meta.convId,
          sec_uid: meta.secUid,
          is_group: meta.isGroup
        }});
      }}
      return JSON.stringify(out);
    }})()"#
    );
    let val = diting_eval_json(sid, &js, 12_000)?;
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
        let time_label = item
            .get("time")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let unread = item.get("unread").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let conv_id = item
            .get("conv_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let sec_uid = item
            .get("sec_uid")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let is_group = item
            .get("is_group")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !name.is_empty() {
            out.push(ScrapedDmRow {
                name,
                preview,
                time_label,
                unread,
                conv_id,
                sec_uid,
                is_group,
            });
        }
    }
    Ok(out)
}

fn send_dm_in_session(
    sid: &str,
    peer_name: &str,
    conv_id: &str,
    sec_uid: &str,
    text: &str,
) -> Result<()> {
    let click_js = build_click_dm_row_js(peer_name, conv_id, sec_uid)?;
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
fn scrape_thread_bubbles(
    sid: &str,
    peer_name: &str,
    conv_id: &str,
    sec_uid: &str,
) -> Vec<ThreadBubble> {
    let Ok(click_js) = build_click_dm_row_js(peer_name, conv_id, sec_uid) else {
        return Vec::new();
    };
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

fn is_allowed_douyin_media_url(raw: &str) -> bool {
    let u = raw.trim();
    let Some(rest) = u.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.contains('@') || authority.is_empty() {
        return false;
    }
    let host = authority
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    const ALLOWED_SUFFIXES: &[&str] = &[
        ".douyinpic.com",
        ".byteimg.com",
        ".snssdk.com",
        ".ibytedtos.com",
        ".bytedance.com",
        ".douyin.com",
        ".iesdouyin.com",
        ".pstatp.com",
        ".bytecdn.cn",
        ".douyinvod.com",
    ];
    ALLOWED_SUFFIXES
        .iter()
        .any(|suf| host.ends_with(suf) && host.len() > suf.len())
}

fn download_douyin_media(url: &str) -> Option<Vec<u8>> {
    let url = url.trim();
    if !is_allowed_douyin_media_url(url) {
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
        ..Default::default()
    };
    let ok = ingest_dm_row_with_media(home, row, false, None, &mut state)?;
    *seen = state.last_fingerprint;
    Ok(ok)
}

fn sync_dm_chat_meta(home: &Path, uid: &str, name: &str) {
    let tid = format!("douyin:{uid}");
    let clean_name = name.trim().to_string();
    let _ = jianmu::update_chat_meta(home, &tid, |meta| {
        if meta.thread_id.is_empty() {
            meta.thread_id = tid.clone();
        }
        if meta.transport.is_empty() {
            meta.transport = TRANSPORT_DOUYIN_DM.into();
        }
        if meta.uid.is_empty() {
            meta.uid = uid.to_string();
        }
        if meta.peer_uri.is_empty() {
            meta.peer_uri = format!("douyin://{uid}");
        }
        if !clean_name.is_empty() && meta.alias.trim() != clean_name {
            meta.alias = clean_name.clone();
        }
        // Fail-safe default for new Douyin contacts: manual (`direct`), owner can switch to `proxy`
        if meta.mode.trim().is_empty() {
            meta.mode = WX_MODE_DIRECT.into();
        }
    });
}

fn ingest_dm_row_with_media(
    home: &Path,
    row: &DouyinDmRow,
    is_self: bool,
    media_bytes: Option<&[u8]>,
    seen: &mut DmSeenState,
) -> Result<bool> {
    let tid = format!("douyin:{}", row.uid);
    sync_dm_chat_meta(home, &row.uid, &row.name);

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

    let ext_id = format!(
        "dy:{}:{}:{}",
        row.uid,
        direction,
        fnv1a_64_hex(&format!(
            "{}|{}|{}",
            msg_ts,
            preview,
            media_bytes.map(|b| b.len()).unwrap_or(0)
        ))
    );

    if let Some(bytes) = media_bytes
        && let Ok((saved_path, fname)) = jianmu::save_chat_image(home, &tid, "recv", bytes)
    {
        let inserted = jianmu::bus::try_ingest_message(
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
                external_id: Some(ext_id),
                status: Some(jianmu::MSG_STATUS_SENT.into()),
            },
        )
        .unwrap_or(true);
        return Ok(inserted);
    }

    let inserted = jianmu::bus::try_ingest_message(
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
            external_id: Some(ext_id),
            status: Some(jianmu::MSG_STATUS_SENT.into()),
        },
    )
    .unwrap_or(true);
    Ok(inserted)
}

/// OS-native exclusive `flock` guard shared by `sync_dms` (non-blocking), `send_dm`
/// (bounded wait), and `submit_publish_task` (bounded wait) so background cron sync, foreground
/// manual send, and video uploads never collide on the single `#66 douyin_creator` `diting` tab
/// or corrupt `dm_seen.json`.
///
/// The lock file is intentionally NOT unlinked on drop so concurrent openers always lock the same
/// inode; the kernel automatically releases the lock on drop or abnormal process exit.
pub(crate) struct DmLockGuard(fs::File);
impl Drop for DmLockGuard {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub(crate) fn acquire_dm_lock_at(path: &Path, wait_timeout: Duration) -> Result<DmLockGuard> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut opts = OpenOptions::new();
    opts.create(true).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(path)
        .with_context(|| format!("打开抖音创作者互斥锁失败: {}", path.display()))?;

    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => {
                let _ = file.set_len(0);
                let _ = file.seek(SeekFrom::Start(0));
                let _ = writeln!(file, "{}", std::process::id());
                let _ = file.flush();
                return Ok(DmLockGuard(file));
            }
            Err(TryLockError::WouldBlock) => {
                if wait_timeout.is_zero() || start.elapsed() >= wait_timeout {
                    let mut holder = String::new();
                    let _ = file.seek(SeekFrom::Start(0));
                    let _ = file.read_to_string(&mut holder);
                    let pid = holder.trim();
                    if pid.is_empty() {
                        bail!("抖音私信通道正忙（另一轮同步或发送进行中），请稍后重试");
                    } else {
                        bail!("抖音私信通道正忙（PID {pid} 占用中），本轮跳过");
                    }
                }
                thread::sleep(Duration::from_millis(120));
            }
            Err(TryLockError::Error(e)) => {
                return Err(e).with_context(|| format!("获取抖音私信互斥锁失败: {}", path.display()));
            }
        }
    }
}

pub(crate) fn acquire_creator_tab_lock(home: &Path, wait_timeout: Duration) -> Result<DmLockGuard> {
    acquire_dm_lock_at(&crate::store::dy_root(home).join(".tab.lock"), wait_timeout)
}

fn acquire_dm_lock(home: &Path, wait_timeout: Duration) -> Result<DmLockGuard> {
    acquire_creator_tab_lock(home, wait_timeout)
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
    let exec_policy = jianmu::policy::resolve_reply_execution_policy(
        "douyin",
        false,
        WX_MODE_PROXY,
        None,
        "system",
    );
    let sess = format!("douyin-dm-{uid}");
    let reply = send_agent_prompt(
        sock,
        &exec_policy.agent,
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
        return None;
    }
    // Guardrail: reject overly long or credential/payment-leaking drafts from guest_proxy.
    let lower = clean.to_ascii_lowercase();
    if lower.contains("sk-")
        || lower.contains("bearer ")
        || lower.contains("api_key")
        || lower.contains("password")
    {
        return None;
    }
    let capped: String = clean.chars().take(120).collect();
    Some(capped)
}

/// Sync 1-on-1 Douyin DMs into 建木 (`/home/jianmu/chats/chat-douyin_<uid>/`) and auto-reply for
/// contacts configured in `proxy` mode when `auto_reply == true`.
pub fn sync_dms(home: &Path, auto_reply: bool) -> Result<DouyinDmSyncReport> {
    let _lock = acquire_dm_lock(home, Duration::ZERO)?;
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

        for scraped in raw_rows {
            if is_group_or_system_identity(
                &scraped.name,
                &scraped.preview,
                &scraped.conv_id,
                &scraped.sec_uid,
                scraped.is_group,
            ) {
                report.skipped_groups += 1;
                continue;
            }
            let uid = resolve_peer_uid(
                home,
                &mut seen,
                &scraped.name,
                &scraped.conv_id,
                &scraped.sec_uid,
            );
            let tid = format!("douyin:{uid}");
            // Keep existing thread's display alias synced when a friend renames on Douyin.
            if jianmu::chat_meta_path(home, &tid).is_file() {
                sync_dm_chat_meta(home, &uid, &scraped.name);
            }
            let row = DouyinDmRow {
                uid: uid.clone(),
                name: scraped.name.clone(),
                preview: scraped.preview.clone(),
                time_label: scraped.time_label,
                unread: scraped.unread,
                conv_id: scraped.conv_id.clone(),
                sec_uid: scraped.sec_uid.clone(),
            };
            let fp = row.preview.trim();
            let msg_ts_probe = parse_douyin_time_label(&row.time_label, jianmu::now_unix_secs());
            let media_ts_key = format!("media|{msg_ts_probe}");
            let unseen = !is_online_status_preview(fp)
                && !has_seen_key(&seen, &uid, fp)
                && !has_seen_key(&seen, &uid, &media_ts_key);
            if unseen {
                let bubbles = scrape_thread_bubbles(&sid, &scraped.name, &scraped.conv_id, &scraped.sec_uid);
                if bubbles.is_empty() {
                    if ingest_dm_row_with_media(home, &row, false, None, &mut seen)? {
                        report.ingested += 1;
                    }
                } else {
                    // Only ingest bubbles AFTER the last known message in this thread so we catch
                    // every message sent between syncs without backfilling ancient pre-sync history.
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
                            name: scraped.name.clone(),
                            preview: b.text.clone(),
                            time_label: row.time_label.clone(),
                            unread: row.unread,
                            conv_id: scraped.conv_id.clone(),
                            sec_uid: scraped.sec_uid.clone(),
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
                        && let Some(reply_text) = draft_dm_auto_reply(home, &uid, &scraped.name, &inbound_txt)
                        && send_dm_in_session(&sid, &scraped.name, &scraped.conv_id, &scraped.sec_uid, &reply_text).is_ok()
                    {
                        let _ = jianmu::bus::try_ingest_message(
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
                                status: Some(jianmu::MSG_STATUS_SENT.into()),
                                ..Default::default()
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
    // Wait up to 25s if background dm-sync cron currently owns the `#66` tab.
    let _lock = acquire_dm_lock(home, Duration::from_secs(25))?;

    let tid = if uid_or_name.starts_with("douyin:") {
        uid_or_name.to_string()
    } else {
        format!("douyin:{uid_or_name}")
    };
    let uid = tid.strip_prefix("douyin:").unwrap_or(uid_or_name).to_string();
    let meta = jianmu::read_chat_meta(home, &tid);
    let display_name = if !meta.alias.trim().is_empty() {
        meta.alias.trim().to_string()
    } else {
        uid.clone()
    };
    let seen_snap = load_seen_state(home);
    let conv_id = seen_snap.uid_to_conv.get(&uid).cloned().unwrap_or_default();
    let sec_uid = seen_snap.uid_to_sec.get(&uid).cloned().unwrap_or_default();

    let sid = ensure_diting_session(home, false, CREATOR_CHAT_URL)
        .context("无法连接抖音创作者会话")?;
    let _ = diting_navigate(&sid, CREATOR_CHAT_URL);
    let res = (|| -> Result<()> {
        wait_im_mounted(&sid, Duration::from_secs(20))?;
        send_dm_in_session(&sid, &display_name, &conv_id, &sec_uid, text)
    })();
    let _ = diting_navigate(&sid, CREATOR_COMMENT_URL);
    res?;

    // Record sent text in seen state (append-only, preserving earlier inbound keys)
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
            conv_id: String::new(),
            sec_uid: String::new(),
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
                ..Default::default()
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
                ..Default::default()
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

    #[test]
    fn dm_flock_blocks_concurrent_sync_and_unblocks_waiting_send() {
        let dir = std::env::temp_dir().join(format!("baize-dy-dmflock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let lock_path = dir.join("dm.lock");

        // Holder acquires exclusive flock
        let holder = acquire_dm_lock_at(&lock_path, Duration::ZERO).expect("initial lock succeeds");

        // Negative: non-blocking sync_dms attempt MUST fail immediately while lock is held
        let err = acquire_dm_lock_at(&lock_path, Duration::ZERO)
            .err()
            .expect("concurrent non-blocking lock must fail");
        assert!(
            err.to_string().contains("占用中") || err.to_string().contains("正忙"),
            "unexpected lock error: {err}"
        );

        // Positive: send_dm waiting lock blocks until holder releases, then succeeds cleanly
        let waiter_path = lock_path.clone();
        let releaser = thread::spawn(move || {
            thread::sleep(Duration::from_millis(260));
            drop(holder);
        });
        let t0 = Instant::now();
        let acquired = acquire_dm_lock_at(&waiter_path, Duration::from_secs(3))
            .expect("waiting lock must succeed after holder drops");
        assert!(
            t0.elapsed() >= Duration::from_millis(200),
            "waiting lock returned prematurely before holder released"
        );
        drop(acquired);
        releaser.join().unwrap();

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stable_peer_uid_migrates_legacy_chat_and_survives_nickname_rename() {
        let dir = std::env::temp_dir().join(format!("baize-dy-id-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // 1. Deterministic PCIM group detection catches groups even without "群" in title
        assert!(is_group_or_system_identity(
            "AginxOS",
            "大家好",
            "7000000000000000001",
            "",
            false
        ));
        assert!(!is_group_or_system_identity(
            "AginxOS",
            "你好",
            "0:1:10000000001:20000000002",
            "MS4wLjABAAAAabc123",
            false
        ));

        // 2. Existing legacy nickname-hashed thread on disk migrates in-place without splitting
        let legacy_uid = peer_uid_for_name("测试好友甲");
        let legacy_tid = format!("douyin:{legacy_uid}");
        let mut legacy_meta = jianmu::read_chat_meta(&dir, &legacy_tid);
        legacy_meta.thread_id = legacy_tid.clone();
        legacy_meta.transport = TRANSPORT_DOUYIN_DM.into();
        legacy_meta.uid = legacy_uid.clone();
        legacy_meta.alias = "测试好友甲".into();
        legacy_meta.mode = WX_MODE_PROXY.into();
        jianmu::write_chat_meta(&dir, &legacy_tid, &legacy_meta).unwrap();

        let mut seen = DmSeenState::default();
        let conv_a = "0:1:10000000001:20000000002";
        let sec_a = "MS4wLjABAAAA_demo_peer_a";
        let uid_first = resolve_peer_uid(&dir, &mut seen, "测试好友甲", conv_a, sec_a);
        assert_eq!(uid_first, legacy_uid, "must reuse legacy chat directory in place");

        // 3. Friend renames themselves on Douyin -> resolves to the EXACT same uid & updates alias
        let uid_renamed = resolve_peer_uid(&dir, &mut seen, "测试好友甲Pro", conv_a, sec_a);
        assert_eq!(uid_renamed, legacy_uid, "nickname rename must keep same thread uid");
        sync_dm_chat_meta(&dir, &uid_renamed, "测试好友甲Pro");
        let updated_meta = jianmu::read_chat_meta(&dir, &legacy_tid);
        assert_eq!(updated_meta.alias, "测试好友甲Pro", "alias must refresh after rename");
        assert_eq!(updated_meta.mode, WX_MODE_PROXY, "proxy mode must be preserved");

        // 4. Another distinct person with the exact same nickname gets a separate permanent c_ uid
        let conv_b = "0:1:10000000001:9999999999999999";
        let sec_b = "MS4wLjABAAAA_other_person";
        let uid_other = resolve_peer_uid(&dir, &mut seen, "测试好友甲", conv_b, sec_b);
        assert_ne!(uid_other, legacy_uid, "distinct person with same nickname must not collide");
        assert!(uid_other.starts_with("c_"));

        // 5. Click script prioritizes conv_id/sec_uid before nickname fallback
        let click_js = build_click_dm_row_js("测试好友甲", conv_a, sec_a).unwrap();
        assert!(click_js.contains(conv_a));
        assert!(click_js.contains(sec_a));

        // 6. Media download URL allowlist blocks SSRF targets
        assert!(is_allowed_douyin_media_url("https://p3-pc-sign.douyinpic.com/img.jpg"));
        assert!(!is_allowed_douyin_media_url("http://127.0.0.1:8089/health"));
        assert!(!is_allowed_douyin_media_url("https://attacker.com/x.douyinpic.com"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn creator_tab_lock_blocks_concurrent_dm_sync_during_publish_and_releases_on_drop() {
        let dir = std::env::temp_dir().join(format!("baize-dy-tablock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let lock_path = dir.join("creator-tab.lock");

        // Positive: publish-submit acquires exclusive tab lock
        let publish_guard = acquire_dm_lock_at(&lock_path, Duration::from_secs(1))
            .expect("publish-submit must acquire exclusive creator tab lock");

        // Negative: background dm-sync (non-blocking Duration::ZERO) MUST fail while upload holds lock
        let err = acquire_dm_lock_at(&lock_path, Duration::ZERO)
            .err()
            .expect("dm-sync must not hijack creator tab while publish-submit holds lock");
        assert!(
            err.to_string().contains("占用中") || err.to_string().contains("正忙"),
            "unexpected lock contention error: {err}"
        );

        // Positive: once publish-submit drops its guard, dm-sync immediately succeeds
        drop(publish_guard);
        let dm_guard = acquire_dm_lock_at(&lock_path, Duration::ZERO)
            .expect("dm-sync must succeed immediately after publish guard drops");
        drop(dm_guard);

        let _ = fs::remove_dir_all(&dir);
    }
}
