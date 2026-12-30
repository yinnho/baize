//! Multi-platform Shopping Engine (JD + Taobao/Tmall) backed by local `diting`.
//!
//! Safety-first design:
//! - Account cookies stay strictly inside `diting`'s persistent account store (`shop_jd` / `shop_taobao`),
//!   never logged or echoed in errors.
//! - Agent tools can search, compare, read cart/orders, add price watches, and prepare a
//!   `PurchaseDraft` (`status = "pending_confirm"`).
//! - Only the owner tapping「确认下单并生成支付码」on the phone UI (or explicit CLI) executes
//!   `execute_purchase_draft`, stopping at the cashier payment QR code for owner scan-to-pay.

use std::path::Path;
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

use crate::diting;
use crate::store::{
    account_mut, build_overview, load_state, now_secs, save_state, CartItem, OrderItem, Platform,
    ProductItem, PurchaseDraft, ShopState, WatchItem,
};

// ---------------- URL & Cookie Parsers ----------------

pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3);
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Extract clean `"name=value"` cookie pairs from any of:
/// 1. Chrome/Safari DevTools `Copy as cURL` (`-H 'cookie: ...'` or `-b '...'` / `--cookie '...'`)
/// 2. JSON array from Cookie-Editor (`[{"name":"...","value":"..."}]`)
/// 3. Raw `Cookie: a=1; b=2` or plain `a=1; b=2` string
pub fn parse_cookies_from_input(raw: &str) -> Result<Vec<String>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("请粘贴浏览器 Cookie 或 Copy as cURL 内容");
    }

    // Format 1: JSON array of {name, value}
    if trimmed.starts_with('[')
        && let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(trimmed)
    {
        let mut out = Vec::new();
        for item in arr {
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            let val = item
                .get("value")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if !name.is_empty()
                && !name.contains(';')
                && !name.contains('\n')
                && !val.contains('\n')
            {
                out.push(format!("{name}={val}"));
            }
        }
        if !out.is_empty() {
            return Ok(out);
        }
    }

    // Format 2: `curl ... -H 'cookie: ...'` or `-b '...'` / `--cookie '...'`
    let cookie_blob = if trimmed.starts_with("curl ") || trimmed.contains(" -H ") || trimmed.contains(" -b ")
    {
        extract_cookie_from_curl(trimmed).unwrap_or_else(|| trimmed.to_string())
    } else {
        trimmed.to_string()
    };

    let cleaned = cookie_blob
        .trim()
        .trim_start_matches("Cookie:")
        .trim_start_matches("cookie:")
        .trim()
        .trim_matches('\'')
        .trim_matches('"');

    let mut pairs = Vec::new();
    for part in cleaned.split(';') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some((k, v)) = p.split_once('=') {
            let kt = k.trim();
            let vt = v.trim();
            if !kt.is_empty()
                && !kt.chars().any(|c| c.is_control() || c.is_whitespace())
                && !vt.chars().any(|c| c.is_control())
            {
                pairs.push(format!("{kt}={vt}"));
            }
        }
    }
    if pairs.is_empty() {
        bail!("未识别到有效 Cookie（请粘贴 `name=value; ...`、浏览器 Copy as cURL 或 Cookie-Editor JSON）");
    }
    Ok(pairs)
}

fn extract_cookie_from_curl(cmd: &str) -> Option<String> {
    // Normalize line continuations (`\` + newline)
    let flat = cmd.replace("\\\r\n", " ").replace("\\\n", " ");
    let bytes = flat.as_bytes();
    let mut i = 0usize;
    let mut tokens = Vec::new();
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let quote = bytes[i];
        if quote == b'\'' || quote == b'"' {
            i += 1;
            let start = i;
            let mut tok = String::new();
            while i < bytes.len() && bytes[i] != quote {
                if quote == b'"' && bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 1;
                }
                tok.push(bytes[i] as char);
                i += 1;
            }
            if i < bytes.len() {
                i += 1;
            }
            let _ = start;
            tokens.push(tok);
        } else {
            let start = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            tokens.push(flat[start..i].to_string());
        }
    }
    let mut idx = 0usize;
    while idx < tokens.len() {
        let t = tokens[idx].as_str();
        if (t == "-H" || t == "--header") && idx + 1 < tokens.len() {
            let hdr = &tokens[idx + 1];
            if let Some((k, v)) = hdr.split_once(':')
                && k.trim().eq_ignore_ascii_case("cookie")
            {
                return Some(v.trim().to_string());
            }
            idx += 2;
            continue;
        }
        if (t == "-b" || t == "--cookie") && idx + 1 < tokens.len() {
            return Some(tokens[idx + 1].trim().to_string());
        }
        idx += 1;
    }
    None
}

/// Extract numeric SKU / item ID from raw digits or JD/Taobao/Tmall product URL.
pub fn extract_sku_id(platform: Platform, raw: &str) -> Result<String> {
    let t = raw.trim();
    if t.is_empty() {
        bail!("商品 ID 或链接不能为空");
    }
    if t.chars().all(|c| c.is_ascii_digit()) && t.len() >= 5 {
        return Ok(t.to_string());
    }
    match platform {
        Platform::Jd => {
            // e.g. https://item.jd.com/100012043978.html or sku=100012043978
            if let Some(pos) = t.find(".html") {
                let prefix = &t[..pos];
                if let Some(seg) = prefix.rsplit('/').next()
                    && !seg.is_empty()
                    && seg.chars().all(|c| c.is_ascii_digit())
                {
                    return Ok(seg.to_string());
                }
            }
            for key in ["sku=", "skuId=", "wareId="] {
                if let Some(rest) = t.split(key).nth(1) {
                    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if digits.len() >= 5 {
                        return Ok(digits);
                    }
                }
            }
        }
        Platform::Taobao => {
            for key in ["id=", "itemId=", "item_id="] {
                if let Some(rest) = t.split(key).nth(1) {
                    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if digits.len() >= 5 {
                        return Ok(digits);
                    }
                }
            }
        }
    }
    bail!("未能从「{t}」解析出{}商品 ID", platform.label())
}

pub fn product_url(platform: Platform, sku_id: &str) -> String {
    match platform {
        Platform::Jd => format!("https://item.jd.com/{sku_id}.html"),
        Platform::Taobao => format!("https://item.taobao.com/item.htm?id={sku_id}"),
    }
}

fn parse_cookie_kv(v: &Value) -> Option<(String, String)> {
    if let Some(s) = v.as_str() {
        let pair = s.split(';').next().unwrap_or("").trim();
        let (k, val) = pair.split_once('=')?;
        let name = k.trim();
        if name.is_empty() {
            return None;
        }
        return Some((name.to_string(), val.trim().to_string()));
    }
    let name = v.get("name").and_then(|s| s.as_str())?.trim();
    if name.is_empty() {
        return None;
    }
    let val = v
        .get("value")
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .trim();
    Some((name.to_string(), val.to_string()))
}

fn cookie_names(cookies: &[Value]) -> Vec<String> {
    cookies
        .iter()
        .filter_map(parse_cookie_kv)
        .map(|(k, _)| k)
        .collect()
}

fn find_cookie_value(cookies: &[Value], target: &str) -> Option<String> {
    cookies
        .iter()
        .filter_map(parse_cookie_kv)
        .find(|(k, v)| k == target && !v.is_empty())
        .map(|(_, v)| v)
}

fn is_platform_logged_in(platform: Platform, url: &str, cookies: &[Value]) -> bool {
    let names = cookie_names(cookies);
    let url_l = url.to_ascii_lowercase();
    match platform {
        Platform::Jd => {
            let has_strong_auth = names.iter().any(|n| matches!(n.as_str(), "thor" | "pt_key"));
            let on_login = url_l.contains("passport.jd.com")
                || url_l.contains("plogin.m.jd.com")
                || url_l.contains("aq.jd.com");
            let has_auth = has_strong_auth
                || names
                    .iter()
                    .any(|n| matches!(n.as_str(), "pin" | "pt_pin" | "unick"));
            has_strong_auth || (!on_login && has_auth)
        }
        Platform::Taobao => {
            let on_login = url_l.contains("login.taobao.com") || url_l.contains("login.tmall.com");
            let has_cookie2 = names.iter().any(|n| n == "cookie2");
            let has_id = names
                .iter()
                .any(|n| matches!(n.as_str(), "unb" | "_nk_" | "lgc" | "csg"));
            (has_cookie2 && has_id) || (!on_login && (has_cookie2 || has_id))
        }
    }
}

fn ensure_active_session(home: &Path, platform: Platform, target_url: &str) -> Result<String> {
    let mut st = load_state(home);
    let existing_sid = account_mut(&mut st, platform).session_id.clone();

    if !existing_sid.is_empty() {
        let alive = diting::list_sessions().iter().any(|s| {
            s.get("session_id")
                .or_else(|| s.get("id"))
                .and_then(|v| v.as_str())
                == Some(existing_sid.as_str())
        });
        if alive {
            if !target_url.is_empty() {
                let _ = diting::navigate(&existing_sid, target_url);
                thread::sleep(Duration::from_millis(800));
            }
            return Ok(existing_sid);
        }
    }

    let url = if target_url.is_empty() {
        platform.home_url()
    } else {
        target_url
    };
    let created = diting::create_session(url, platform.diting_account(), None, 2)?;
    let sid = created
        .get("session_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("谛听未返回 session_id"))?
        .to_string();
    let acc = account_mut(&mut st, platform);
    acc.session_id = sid.clone();
    acc.updated_at = now_secs();
    let _ = save_state(home, &mut st);
    Ok(sid)
}

fn probe_nickname(platform: Platform, sid: &str) -> String {
    let script = match platform {
        Platform::Jd => r#"(() => {
            const c = document.cookie || '';
            const m = c.match(/(?:^|;\s*)(?:unick|pin)=([^;]+)/);
            let name = m ? decodeURIComponent(m[1]) : '';
            if (!name) {
                const el = document.querySelector('.nickname, #ttbar-login .nickname, .u-name a, .user-name');
                if (el) name = (el.innerText || '').trim();
            }
            return JSON.stringify({ name: name.slice(0, 32) });
        })()"#,
        Platform::Taobao => r#"(() => {
            const c = document.cookie || '';
            const m = c.match(/(?:^|;\s*)(?:_nk_|lgc|tracknick)=([^;]+)/);
            let name = m ? decodeURIComponent(m[1]) : '';
            if (!name) {
                const el = document.querySelector('.site-nav-user, .mtb-nick, .user-nick, .s-name');
                if (el) name = (el.innerText || '').trim();
            }
            return JSON.stringify({ name: name.slice(0, 32) });
        })()"#,
    };
    diting::eval_json(sid, script, 8000)
        .ok()
        .and_then(|v| v.get("name").and_then(|s| s.as_str()).map(str::to_string))
        .unwrap_or_default()
}

// ---------------- Overview & Account Binding ----------------

pub fn overview_json(home: &Path) -> Value {
    let mut st = load_state(home);
    let saved_accounts = diting::list_accounts();
    for p in [Platform::Jd, Platform::Taobao] {
        let acc = account_mut(&mut st, p);
        if let Some(da) = saved_accounts
            .iter()
            .find(|a| a.get("name").and_then(|s| s.as_str()) == Some(p.diting_account()))
        {
            let cnt = da.get("cookie_count").and_then(|n| n.as_u64()).unwrap_or(0) as usize;
            acc.cookie_count = cnt;
        }
    }
    let ov = build_overview(&st);
    serde_json::to_value(ov).unwrap_or_else(|_| json!({}))
}

fn finalize_linked_account(
    home: &Path,
    st: &mut ShopState,
    platform: Platform,
    sid: &str,
    cookies: &[Value],
) -> Result<Value> {
    let mut nick = match platform {
        Platform::Jd => find_cookie_value(cookies, "unick")
            .or_else(|| find_cookie_value(cookies, "pin"))
            .unwrap_or_default(),
        Platform::Taobao => find_cookie_value(cookies, "_nk_")
            .or_else(|| find_cookie_value(cookies, "lgc"))
            .or_else(|| find_cookie_value(cookies, "tracknick"))
            .unwrap_or_default(),
    };
    if nick.is_empty() {
        nick = probe_nickname(platform, sid);
    }
    if nick.is_empty() {
        let _ = diting::navigate(sid, platform.home_url());
        thread::sleep(Duration::from_millis(800));
        nick = probe_nickname(platform, sid);
    }
    let acc = account_mut(st, platform);
    acc.session_id = sid.to_string();
    acc.status = "linked".to_string();
    acc.nickname = if nick.is_empty() {
        format!("{}用户", platform.label())
    } else {
        nick
    };
    acc.cookie_count = cookies.len();
    acc.last_error.clear();
    acc.updated_at = now_secs();
    let nickname = acc.nickname.clone();
    let cookie_count = acc.cookie_count;
    save_state(home, st)?;
    Ok(json!({
        "platform": platform.id(),
        "label": platform.label(),
        "session_id": sid,
        "status": "linked",
        "logged_in": true,
        "nickname": nickname,
        "cookie_count": cookie_count,
        "message": format!("{}账号「{nickname}」登录成功", platform.label())
    }))
}

/// Open a live login page for JD or Taobao/Tmall and extract a crisp PNG QR code data URL.
pub fn start_qr_login(home: &Path, platform: Platform, _force: bool) -> Result<Value> {
    let mut st = load_state(home);
    let prev_sid = account_mut(&mut st, platform).session_id.clone();
    if !prev_sid.is_empty() {
        diting::close_session(&prev_sid);
    }

    let (sid, qr_data_url) = match platform {
        Platform::Jd => {
            // JD's qr.m.jd.com/show omits QRCodeKey & wlfstk_smdl whenever an Origin header is sent
            // (which cross-origin <img>/fetch in diting currently attaches). Opening qr.m.jd.com/show
            // as a top-level document first binds a real QRCodeKey + wlfstk_smdl pair in the
            // session cookie jar; then navigating the same session to passport.jd.com/new/login.aspx
            // activates JD's own login.qrcode.2024.js poller + paramsSingUtils ticket validator.
            let ts_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            let qr_show_url = format!("https://qr.m.jd.com/show?appid=133&size=147&t={ts_ms}");
            let created = diting::create_session(&qr_show_url, platform.diting_account(), None, 1)?;
            let sid = created
                .get("session_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("创建{}登录会话失败：未返回 session_id", platform.label()))?
                .to_string();
            diting::navigate(&sid, platform.login_url())?;
            thread::sleep(Duration::from_millis(1200));

            let cur_url = diting::eval_str(&sid, "location.href", 5000).unwrap_or_default();
            let cookies = diting::get_session_cookies(&sid)?;
            if is_platform_logged_in(platform, &cur_url, &cookies) {
                return finalize_linked_account(home, &mut st, platform, &sid, &cookies);
            }

            // Read QRCodeKey & wlfstk_smdl AFTER passport.jd.com loads so it works identically both
            // now (when <img> does not overwrite them) and after diting stops sending Origin on <img>.
            let qr_key = find_cookie_value(&cookies, "QRCodeKey");
            let wlfstk = find_cookie_value(&cookies, "wlfstk_smdl");
            let (Some(qr_key), Some(_wlfstk)) = (qr_key, wlfstk) else {
                diting::close_session(&sid);
                bail!("未能获取有效的京东扫码凭证（缺少 QRCodeKey 或 wlfstk_smdl），请刷新重试或改用「导入 Cookie」");
            };
            let qr_payload = format!("https://qr.m.jd.com/p?k={qr_key}&appid=133");
            let data_url = crate::qr::encode_qr_png_data_url(&qr_payload)?;
            (sid, data_url)
        }
        Platform::Taobao => {
            let created =
                diting::create_session(platform.login_url(), platform.diting_account(), None, 2)?;
            let sid = created
                .get("session_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow!("创建{}登录会话失败：未返回 session_id", platform.label()))?
                .to_string();

            // Wait up to ~4.5s for either auto-redirect (already logged in) or <canvas> QR to render.
            let mut has_canvas = false;
            for _ in 0..15 {
                let probe = diting::eval_json(
                    &sid,
                    r#"(() => JSON.stringify({
                        url: location.href,
                        has_canvas: !!document.querySelector('canvas')
                    }))()"#,
                    5000,
                )
                .unwrap_or_else(|_| json!({}));
                let cur_url = probe.get("url").and_then(|s| s.as_str()).unwrap_or("");
                let cookies = diting::get_session_cookies(&sid).unwrap_or_default();
                if is_platform_logged_in(platform, cur_url, &cookies) {
                    return finalize_linked_account(home, &mut st, platform, &sid, &cookies);
                }
                if probe.get("has_canvas").and_then(|b| b.as_bool()) == Some(true) {
                    has_canvas = true;
                    break;
                }
                thread::sleep(Duration::from_millis(300));
            }
            if !has_canvas {
                diting::close_session(&sid);
                bail!("淘宝登录二维码暂未渲染完成，请刷新重试或改用「导入 Cookie」");
            }
            // Taobao's login page renders a 352x352 QR code on `<canvas>` directly
            let data_url = diting::screenshot_selector_data_url(&sid, "canvas")?;
            (sid, data_url)
        }
    };

    let acc = account_mut(&mut st, platform);
    acc.session_id = sid.clone();
    acc.status = "qr_pending".to_string();
    acc.last_error.clear();
    acc.updated_at = now_secs();
    save_state(home, &mut st)?;

    Ok(json!({
        "platform": platform.id(),
        "label": platform.label(),
        "session_id": sid,
        "status": "qr_pending",
        "qr_data_url": qr_data_url,
        "hint": match platform {
            Platform::Jd => "请打开手机「京东」App 扫一扫确认登录",
            Platform::Taobao => "请打开手机「淘宝」App 扫一扫确认登录（淘宝/天猫通用）",
        }
    }))
}

/// Poll whether the user has scanned & confirmed the login QR code on their phone.
pub fn poll_qr_login(home: &Path, platform: Platform) -> Result<Value> {
    let mut st = load_state(home);
    let sid = account_mut(&mut st, platform).session_id.clone();
    if sid.is_empty() {
        return Ok(json!({
            "platform": platform.id(),
            "status": "unlinked",
            "logged_in": false,
            "message": "请先点击「扫码登录」获取二维码"
        }));
    }

    let info = diting::eval_json(
        &sid,
        r#"(() => {
            const vis = (sel) => {
                const el = document.querySelector(sel);
                if (!el || el.classList.contains('hide')) return false;
                const st = getComputedStyle(el);
                return !!(st && st.display !== 'none' && st.visibility !== 'hidden');
            };
            const txt = (sel) => {
                const el = document.querySelector(sel);
                return el ? (el.innerText || '').trim() : '';
            };
            const body = (document.body && document.body.innerText) || '';
            const jdRisk = vis('.qrcode-error-fengkong');
            const jdErr = vis('.qrcode-error-2016');
            const jdErrTxt = jdErr ? txt('.qrcode-error-2016 .err-cont') : '';
            const jdSucc = vis('.qrcode-succ');
            const tbExpired = body.includes('二维码已失效') || body.includes('二维码已过期');
            const tbScanned = body.includes('扫描成功') || body.includes('请在手机上确认');
            return JSON.stringify({
                url: location.href,
                title: document.title || '',
                expired: jdRisk || jdErr || tbExpired,
                error_text: jdRisk
                    ? '京东提示本次扫码触发风控，建议改用「导入 Cookie / cURL」'
                    : (jdErrTxt || ''),
                scanned: jdSucc || tbScanned
            });
        })()"#,
        8000,
    )
    .unwrap_or_else(|_| json!({}));

    let cur_url = info.get("url").and_then(|s| s.as_str()).unwrap_or("");
    let expired = info.get("expired").and_then(|b| b.as_bool()).unwrap_or(false);
    let error_text = info
        .get("error_text")
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .trim();
    let scanned = info.get("scanned").and_then(|b| b.as_bool()).unwrap_or(false);
    let cookies = diting::get_session_cookies(&sid).unwrap_or_default();

    if is_platform_logged_in(platform, cur_url, &cookies) {
        return finalize_linked_account(home, &mut st, platform, &sid, &cookies);
    }

    // JD secondary security verification ("认证魔方", aq.jd.com/certified/index):
    // After the user scans the login QR on a new device, JD may ask for Face ID via a second
    // JD App QR code. Relay that official verification QR directly into the modal so the owner
    // can complete face authentication on their phone and finish logging in automatically.
    if platform == Platform::Jd && cur_url.contains("aq.jd.com") {
        let grab_verify_qr = || -> Option<String> {
            diting::eval_json(
                &sid,
                r#"(() => {
                    const img = Array.from(document.querySelectorAll('img')).find(
                        i => (i.src || '').startsWith('data:image/') && (i.naturalWidth >= 100 || i.width >= 100)
                    );
                    return JSON.stringify({ qr: img ? img.src : '' });
                })()"#,
                5000,
            )
            .ok()
            .and_then(|v| v.get("qr").and_then(|s| s.as_str()).map(str::to_string))
            .filter(|s| s.len() > 128)
        };

        let mut verify_qr = grab_verify_qr();
        if verify_qr.is_none() {
            let _ = diting::eval_str(
                &sid,
                r#"(() => {
                    const btn = document.querySelector('.tip-btnbox button')
                        || Array.from(document.querySelectorAll('button')).find(b => (b.innerText || '').includes('面部识别'));
                    if (btn) { btn.click(); return 'clicked'; }
                    return 'none';
                })()"#,
                5000,
            );
            for _ in 0..8 {
                thread::sleep(Duration::from_millis(350));
                verify_qr = grab_verify_qr();
                if verify_qr.is_some() {
                    break;
                }
            }
        }

        if let Some(qr_url) = verify_qr {
            return Ok(json!({
                "platform": "jd",
                "status": "verify_qr",
                "logged_in": false,
                "qr_data_url": qr_url,
                "hint": "京东新设备安全验证：请用「京东」App 扫此码完成人脸认证",
                "message": "扫码已确认！请再用「京东」App 扫上方二维码完成人脸认证"
            }));
        }
        return Ok(json!({
            "platform": "jd",
            "status": "verify_pending",
            "logged_in": false,
            "message": "京东正在加载新设备安全验证（认证魔方）…"
        }));
    }

    if expired {
        let msg = if error_text.is_empty() {
            "二维码已过期，请点击刷新".to_string()
        } else {
            format!("{error_text}（可点刷新重试）")
        };
        let acc = account_mut(&mut st, platform);
        acc.status = "expired".to_string();
        acc.last_error = msg.clone();
        acc.updated_at = now_secs();
        let _ = save_state(home, &mut st);
        return Ok(json!({
            "platform": platform.id(),
            "status": "expired",
            "logged_in": false,
            "message": msg
        }));
    }

    Ok(json!({
        "platform": platform.id(),
        "status": if scanned { "scanned" } else { "qr_pending" },
        "logged_in": false,
        "message": if scanned {
            "已扫码，请在手机 App 上点击确认登录！"
        } else {
            "等待扫码确认…"
        }
    }))
}

/// Import an existing logged-in browser account via raw `Cookie:` string, DevTools `Copy as cURL`,
/// or Cookie-Editor JSON, verify live session auth, and persist into `diting`'s named account store.
pub fn import_account_cookies(home: &Path, platform: Platform, raw_input: &str) -> Result<Value> {
    let cookies = parse_cookies_from_input(raw_input)?;
    let mut st = load_state(home);
    let prev_sid = account_mut(&mut st, platform).session_id.clone();
    if !prev_sid.is_empty() {
        diting::close_session(&prev_sid);
    }

    let created = diting::create_session(
        platform.home_url(),
        platform.diting_account(),
        Some(&cookies),
        2,
    )?;
    let sid = created
        .get("session_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("创建{}导入会话失败", platform.label()))?
        .to_string();

    let cur_url = diting::eval_str(&sid, "location.href", 8000).unwrap_or_default();
    let live_cookies = diting::get_session_cookies(&sid).unwrap_or_default();
    let ok = is_platform_logged_in(platform, &cur_url, &live_cookies);

    if !ok {
        diting::close_session(&sid);
        bail!(
            "{}登录态校验未通过（可能 Cookie 已过期或缺少关键凭证，请重新复制已登录页面的 Cookie 或改用扫码登录）",
            platform.label()
        );
    }

    let nick = probe_nickname(platform, &sid);
    let acc = account_mut(&mut st, platform);
    acc.session_id = sid.clone();
    acc.status = "linked".to_string();
    acc.nickname = if nick.is_empty() {
        format!("{}已导入账号", platform.label())
    } else {
        nick
    };
    acc.cookie_count = live_cookies.len().max(cookies.len());
    acc.last_error.clear();
    acc.updated_at = now_secs();
    let nickname = acc.nickname.clone();
    let cookie_count = acc.cookie_count;
    save_state(home, &mut st)?;

    Ok(json!({
        "platform": platform.id(),
        "status": "linked",
        "logged_in": true,
        "nickname": nickname,
        "cookie_count": cookie_count,
        "message": format!("{}账号「{nickname}」导入并验证成功", platform.label())
    }))
}

pub fn logout_account(home: &Path, platform: Platform) -> Result<Value> {
    let mut st = load_state(home);
    let sid = account_mut(&mut st, platform).session_id.clone();
    if !sid.is_empty() {
        diting::close_session(&sid);
    }
    let _ = diting::delete_req(
        &format!("/accounts/{}", platform.diting_account()),
        "删除持久购物账户",
    );
    let acc = account_mut(&mut st, platform);
    acc.status = "unlinked".to_string();
    acc.nickname.clear();
    acc.session_id.clear();
    acc.cookie_count = 0;
    acc.last_error.clear();
    acc.updated_at = now_secs();
    st.cart.retain(|c| c.platform != platform);
    st.orders.retain(|o| o.platform != platform);
    save_state(home, &mut st)?;
    Ok(json!({
        "platform": platform.id(),
        "status": "unlinked",
        "message": format!("已退出并清除{}本地登录态", platform.label())
    }))
}

// ---------------- Search & Product Detail ----------------

fn search_one_platform(
    home: &Path,
    platform: Platform,
    query: &str,
    limit: usize,
) -> Result<(Vec<ProductItem>, Option<String>)> {
    let st = load_state(home);
    let acc = st.accounts.iter().find(|a| a.platform == platform);
    if acc.is_none_or(|a| a.status != "linked") {
        return Ok((
            Vec::new(),
            Some(format!("{}尚未登录，请先在「账户」页扫码或导入 Cookie", platform.label())),
        ));
    }

    let q_enc = percent_encode(query.trim());
    let url = match platform {
        Platform::Jd => format!("https://search.jd.com/Search?keyword={q_enc}&enc=utf-8"),
        Platform::Taobao => format!("https://s.taobao.com/search?q={q_enc}"),
    };
    let sid = ensure_active_session(home, platform, &url)?;
    let verdict = diting::get_verdict(&sid).unwrap_or_else(|_| json!({}));
    let v_kind = verdict.get("verdict").and_then(|s| s.as_str()).unwrap_or("");
    if matches!(v_kind, "captcha" | "challenge") {
        return Ok((
            Vec::new(),
            Some(format!(
                "{}当前触发了人机验证（{v_kind}），请稍后重试或优先使用京东搜索",
                platform.label()
            )),
        ));
    }

    let script = match platform {
        Platform::Jd => format!(
            r#"(() => {{
                if (location.href.includes('passport.jd.com')) {{
                    return JSON.stringify({{ login_required: true, items: [] }});
                }}
                const out = [];
                const seen = new Set();
                // 1) Legacy JD search cards (#J_goodsList .gl-item)
                for (const el of document.querySelectorAll('#J_goodsList .gl-item, .gl-warp .gl-item')) {{
                    if (out.length >= {limit}) break;
                    const sku = (el.getAttribute('data-sku') || '').trim();
                    const titleEl = el.querySelector('.p-name em, .p-name a');
                    const priceEl = el.querySelector('.p-price i, .p-price strong');
                    const shopEl = el.querySelector('.p-shop a, .p-shopnum a');
                    const cmtEl = el.querySelector('.p-commit a, .p-commit strong');
                    const imgEl = el.querySelector('.p-img img');
                    const iconsTxt = (el.querySelector('.p-icons')?.innerText || '');
                    const title = (titleEl?.innerText || '').replace(/\s+/g, ' ').trim();
                    const price = (priceEl?.innerText || '').replace(/[^\d.]/g, '').trim();
                    if (!sku || !title || seen.has(sku)) continue;
                    seen.add(sku);
                    let img = imgEl ? (imgEl.getAttribute('data-lazy-img') || imgEl.src || '') : '';
                    if (img.startsWith('//')) img = 'https:' + img;
                    out.push({{
                        sku_id: sku,
                        title: title.slice(0, 120),
                        price: price || '待查看',
                        shop_name: (shopEl?.innerText || '').trim().slice(0, 48),
                        comments: (cmtEl?.innerText || '').trim().slice(0, 24),
                        self_operated: iconsTxt.includes('自营') || (shopEl?.innerText || '').includes('自营'),
                        image_url: img,
                        url: 'https://item.jd.com/' + sku + '.html'
                    }});
                }}
                // 2) Modern 2025/2026 JD React search cards ([data-sku].plugin_goodsCardWrapper)
                if (out.length === 0) {{
                    for (const el of document.querySelectorAll('[data-sku]')) {{
                        if (out.length >= {limit}) break;
                        const sku = (el.getAttribute('data-sku') || '').trim();
                        if (!/^\d{{5,}}$/.test(sku) || seen.has(sku)) continue;
                        const raw = (el.innerText || '').replace(/\s*\.\s*/g, '.').replace(/\s+/g, ' ').trim();
                        if (raw.length < 4) continue;
                        const titled = el.querySelector('[title]');
                        const attrTitle = titled ? (titled.getAttribute('title') || '').trim() : '';
                        const pm = raw.match(/[¥￥]\s*(\d+(?:\.\d{{1,2}})?)/);
                        const sold = raw.match(/(已售[^\s]+|[\d万.+]+条评价)/);
                        const shopMatch = raw.match(/([^\s]+(?:旗舰店|专卖店|专营店|官方店|自营店|超市|书店|大药房))/);
                        const imgEl = el.querySelector('img[data-src], img[src]');
                        let img = imgEl ? (imgEl.getAttribute('data-src') || imgEl.getAttribute('src') || '') : '';
                        if (img.startsWith('//')) img = 'https:' + img;
                        const title = attrTitle.length >= 4
                            ? attrTitle
                            : raw.split(/[¥￥]/)[0].trim();
                        if (!title) continue;
                        seen.add(sku);
                        out.push({{
                            sku_id: sku,
                            title: title.slice(0, 120),
                            price: pm ? pm[1] : '待查看',
                            shop_name: shopMatch ? shopMatch[1].slice(0, 48) : '',
                            comments: sold ? sold[1].slice(0, 24) : '',
                            self_operated: raw.includes('京东自营') || raw.includes('自营旗舰店') || raw.includes('自营'),
                            image_url: img,
                            url: 'https://item.jd.com/' + sku + '.html'
                        }});
                    }}
                }}
                return JSON.stringify({{ login_required: false, items: out }});
            }})()"#
        ),
        Platform::Taobao => format!(
            r#"(() => {{
                if (location.href.includes('login.taobao.com') || location.href.includes('punish')) {{
                    return JSON.stringify({{
                        login_required: location.href.includes('login.taobao.com'),
                        captcha: location.href.includes('punish'),
                        items: []
                    }});
                }}
                const out = [];
                const links = Array.from(document.querySelectorAll('a[href*="item.taobao.com"], a[href*="detail.tmall.com"]'));
                const seen = new Set();
                for (const a of links) {{
                    if (out.length >= {limit}) break;
                    const href = a.href || '';
                    const m = href.match(/[?&]id=(\d{{6,}})/);
                    if (!m || seen.has(m[1])) continue;
                    const card = a.closest('[class*="doubleCard"], [class*="Content--contentInner"] > div, .item, [class*="Card--"]') || a.parentElement;
                    const rawText = (card?.innerText || a.innerText || '').replace(/\s*\.\s*/g, '.').replace(/\s+/g, ' ').trim();
                    if (rawText.length < 4) continue;
                    seen.add(m[1]);
                    const titleEl = card?.querySelector('[class*="title--"], [class*="Title--"]');
                    const shopEl = card?.querySelector('[class*="shopName"], [class*="ShopName"]');
                    const pm = rawText.match(/[¥￥]\s*(\d+(?:\.\d{{1,2}})?)/);
                    const img = card?.querySelector('img')?.src || '';
                    const cleanTitle = (titleEl?.innerText || rawText.replace(/[¥￥]\s*\d+(?:\.\d{{1,2}})?/g, '')).replace(/\s+/g, ' ').trim();
                    out.push({{
                        sku_id: m[1],
                        title: cleanTitle.slice(0, 110),
                        price: pm ? pm[1] : '待查看',
                        shop_name: (shopEl?.innerText || '').trim().slice(0, 40) || (href.includes('tmall.com') ? '天猫店铺' : '淘宝店铺'),
                        comments: '',
                        self_operated: href.includes('tmall.com'),
                        image_url: img.startsWith('//') ? 'https:' + img : img,
                        url: href.split('&')[0]
                    }});
                }}
                return JSON.stringify({{ login_required: false, captcha: false, items: out }});
            }})()"#
        ),
    };

    let data = diting::eval_json(&sid, &script, 15_000)?;
    if data.get("login_required").and_then(|b| b.as_bool()) == Some(true) {
        let mut st2 = load_state(home);
        account_mut(&mut st2, platform).status = "expired".to_string();
        let _ = save_state(home, &mut st2);
        return Ok((
            Vec::new(),
            Some(format!("{}登录已失效，请重新扫码或导入 Cookie", platform.label())),
        ));
    }
    if data.get("captcha").and_then(|b| b.as_bool()) == Some(true) {
        return Ok((
            Vec::new(),
            Some(format!("{}搜索触发风控验证，请稍后重试或改用京东", platform.label())),
        ));
    }

    let now = now_secs();
    let items: Vec<ProductItem> = data
        .get("items")
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| {
                    let sku = x.get("sku_id")?.as_str()?.to_string();
                    let title = x.get("title")?.as_str()?.to_string();
                    Some(ProductItem {
                        platform,
                        sku_id: sku.clone(),
                        title,
                        price: x
                            .get("price")
                            .and_then(|v| v.as_str())
                            .unwrap_or("待查看")
                            .to_string(),
                        shop_name: x
                            .get("shop_name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        comments: x
                            .get("comments")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        self_operated: x
                            .get("self_operated")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false),
                        image_url: x
                            .get("image_url")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        url: x
                            .get("url")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                            .unwrap_or_else(|| product_url(platform, &sku)),
                        fetched_at: now,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Ok((items, None))
}

pub fn search_products(
    home: &Path,
    platform_filter: &str,
    query: &str,
    limit: usize,
) -> Result<Value> {
    let q = query.trim();
    if q.is_empty() {
        bail!("请输入要搜索的商品关键词");
    }
    let lim = limit.clamp(1, 20);
    let targets = if platform_filter.trim().is_empty() || platform_filter.eq_ignore_ascii_case("all") {
        vec![Platform::Jd, Platform::Taobao]
    } else {
        vec![Platform::parse(platform_filter)?]
    };

    let mut all_items = Vec::new();
    let mut notes = Vec::new();
    for p in targets {
        match search_one_platform(home, p, q, lim) {
            Ok((mut items, warn)) => {
                all_items.append(&mut items);
                if let Some(w) = warn {
                    notes.push(w);
                }
            }
            Err(e) => notes.push(format!("{}搜索出错：{e}", p.label())),
        }
    }

    Ok(json!({
        "query": q,
        "count": all_items.len(),
        "items": all_items,
        "notes": notes,
    }))
}

pub fn fetch_product_detail(home: &Path, platform: Platform, sku_or_url: &str) -> Result<Value> {
    let sku = extract_sku_id(platform, sku_or_url)?;
    let url = product_url(platform, &sku);
    let sid = ensure_active_session(home, platform, &url)?;
    let script = match platform {
        Platform::Jd => r#"(() => {
            const title = (document.querySelector('.sku-name')?.innerText || document.title || '').replace(/\s+/g, ' ').trim();
            const price = (document.querySelector('.p-price .price, .summary-price .price')?.innerText || '').replace(/[^\d.]/g, '').trim();
            const shop = (document.querySelector('.J-hove-wrap .name a, .shopName a')?.innerText || '').trim();
            const stock = (document.querySelector('#store-prompt, .store-prompt')?.innerText || '有货').replace(/\s+/g, ' ').trim();
            const specs = Array.from(document.querySelectorAll('#choose-attrs .item')).slice(0, 12)
                .map(e => (e.innerText || '').replace(/\s+/g, ' ').trim()).filter(Boolean);
            return JSON.stringify({ title, price, shop, stock, specs, url: location.href });
        })()"#,
        Platform::Taobao => r#"(() => {
            const body = (document.body && document.body.innerText) || '';
            const riskBlocked = body.includes('访问异常提示') || body.includes('当前访问存在异常');
            const title = (document.querySelector('h1, [class*="ItemHeader--mainTitle"]')?.innerText || document.title || '').replace(/\s+/g, ' ').trim();
            const price = (document.querySelector('[class*="Price--priceText"], .tb-rmb-num')?.innerText || '').replace(/[^\d.]/g, '').trim();
            const shop = (document.querySelector('[class*="ShopHeader--title"], .tb-shop-name')?.innerText || '').trim();
            const specs = Array.from(document.querySelectorAll('[class*="skuItem"], .J_TSaleProp li')).slice(0, 12)
                .map(e => (e.innerText || '').replace(/\s+/g, ' ').trim()).filter(Boolean);
            return JSON.stringify({
                title, price, shop,
                stock: riskBlocked ? '天猫详情页触发访问异常，建议改选京东同款（支持一键下单出支付码）' : '以结算页为准',
                risk_blocked: riskBlocked,
                specs,
                url: location.href
            });
        })()"#,
    };
    let mut v = diting::eval_json(&sid, script, 15_000)?;
    if let Some(obj) = v.as_object_mut() {
        obj.insert("platform".into(), json!(platform.id()));
        obj.insert("sku_id".into(), json!(sku));
    }
    Ok(v)
}

// ---------------- Cart & Orders Sync ----------------

pub fn add_to_cart(home: &Path, platform: Platform, sku_or_url: &str, qty: u32) -> Result<Value> {
    let sku = extract_sku_id(platform, sku_or_url)?;
    let count = qty.clamp(1, 99);
    match platform {
        Platform::Jd => {
            let gate_url = format!("https://cart.jd.com/gate.action?pid={sku}&pcount={count}&ptype=1");
            let sid = ensure_active_session(home, platform, &gate_url)?;
            let ev = diting::eval_json(
                &sid,
                r#"(() => {
                    const txt = (document.body?.innerText || '').slice(0, 1200);
                    return JSON.stringify({
                        url: location.href,
                        login_required: location.href.includes('passport.jd.com'),
                        ok: txt.includes('商品已成功加入购物车') || location.href.includes('addToCart'),
                        snippet: txt.replace(/\s+/g, ' ').slice(0, 160)
                    });
                })()"#,
                12_000,
            )?;
            if ev.get("login_required").and_then(|b| b.as_bool()) == Some(true) {
                bail!("京东登录已失效，请先重新扫码登录");
            }
            let ok = ev.get("ok").and_then(|b| b.as_bool()).unwrap_or(false);
            Ok(json!({
                "ok": ok,
                "platform": "jd",
                "sku_id": sku,
                "qty": count,
                "message": if ok { format!("已将京东商品 {sku} × {count} 加入购物车") } else { "已触发京东加购，请检查购物车状态".to_string() }
            }))
        }
        Platform::Taobao => {
            let url = product_url(platform, &sku);
            let sid = ensure_active_session(home, platform, &url)?;
            let ev = diting::eval_json(
                &sid,
                r#"(() => {
                    const body = (document.body && document.body.innerText) || '';
                    if (body.includes('访问异常提示') || body.includes('当前访问存在异常')) {
                        return JSON.stringify({ clicked: false, risk_blocked: true, url: location.href });
                    }
                    const btn = Array.from(document.querySelectorAll('button, a, div'))
                        .find(e => ((e.innerText || '').trim() === '加入购物车'));
                    if (btn) { btn.click(); return JSON.stringify({ clicked: true, risk_blocked: false }); }
                    return JSON.stringify({ clicked: false, risk_blocked: false, url: location.href });
                })()"#,
                12_000,
            )?;
            let clicked = ev.get("clicked").and_then(|b| b.as_bool()).unwrap_or(false);
            let risk_blocked = ev
                .get("risk_blocked")
                .and_then(|b| b.as_bool())
                .unwrap_or(false);
            Ok(json!({
                "ok": clicked,
                "platform": "taobao",
                "sku_id": sku,
                "qty": count,
                "message": if clicked {
                    format!("已点击淘宝商品 {sku}「加入购物车」（若需选规格请在淘宝确认）")
                } else if risk_blocked {
                    "天猫详情页触发阿里访问异常提示，无法自动加购；建议改选京东同款商品（支持直接下单出支付码）".to_string()
                } else {
                    "未找到「加入购物车」按钮，可能需要先登录或选择规格".to_string()
                }
            }))
        }
    }
}

pub fn sync_cart(home: &Path, platform_filter: &str) -> Result<Value> {
    let targets = if platform_filter.trim().is_empty() || platform_filter.eq_ignore_ascii_case("all") {
        vec![Platform::Jd, Platform::Taobao]
    } else {
        vec![Platform::parse(platform_filter)?]
    };

    let mut st = load_state(home);
    let mut notes = Vec::new();

    for p in targets {
        if account_mut(&mut st, p).status != "linked" {
            continue;
        }
        let url = match p {
            Platform::Jd => "https://cart.jd.com/cart_index",
            Platform::Taobao => "https://cart.taobao.com/cart.htm",
        };
        let Ok(sid) = ensure_active_session(home, p, url) else {
            notes.push(format!("{}购物车连接失败", p.label()));
            continue;
        };
        let script = match p {
            Platform::Jd => r#"(() => {
                if (location.href.includes('passport.jd.com')) return JSON.stringify({ login_required: true, items: [] });
                const out = [];
                const seen = new Set();
                for (const row of document.querySelectorAll('.item-item, .item-single')) {
                    if (out.length >= 30) break;
                    const title = (row.querySelector('.p-name a')?.innerText || '').replace(/\s+/g, ' ').trim();
                    if (!title) continue;
                    const href = row.querySelector('.p-name a')?.href || '';
                    const m = href.match(/\/(\d+)\.html/);
                    const sku = m ? m[1] : '';
                    if (sku && seen.has(sku)) continue;
                    if (sku) seen.add(sku);
                    const price = (row.querySelector('.p-price strong, .plus-switch strong')?.innerText || '').replace(/[^\d.]/g, '').trim();
                    const qty = parseInt(row.querySelector('.itxt, input[type="text"]')?.value || '1', 10) || 1;
                    const spec = (row.querySelector('.p-props, .props-txt')?.innerText || '').replace(/\s+/g, ' ').trim();
                    const checked = !!(row.querySelector('input[type="checkbox"]:checked') || row.classList.contains('item-selected'));
                    out.push({ sku_id: sku, title: title.slice(0, 96), spec: spec.slice(0, 60), price, qty, checked, url: href });
                }
                if (out.length === 0) {
                    for (const a of document.querySelectorAll('a[href*="item.jd.com/"]')) {
                        if (out.length >= 30) break;
                        const href = a.href || '';
                        const m = href.match(/item\.jd\.com\/(\d+)\.html/);
                        if (!m || seen.has(m[1])) continue;
                        const title = (a.innerText || a.title || '').replace(/\s+/g, ' ').trim();
                        if (title.length < 4) continue;
                        let row = a.parentElement;
                        for (let depth = 0; row && depth < 8; depth++) {
                            const t = row.innerText || '';
                            if ((t.includes('¥') || t.includes('￥')) && t.length < 1000) break;
                            row = row.parentElement;
                        }
                        const rowText = (row ? row.innerText : '').replace(/\s*\.\s*/g, '.').replace(/\s+/g, ' ');
                        const pm = rowText.match(/[¥￥]\s*(\d+(?:\.\d{1,2})?)/);
                        const qtyEl = row ? row.querySelector('input[type="text"], input[type="number"]') : null;
                        const qty = parseInt((qtyEl && qtyEl.value) || '1', 10) || 1;
                        const checked = !!(row && row.querySelector('input[type="checkbox"]:checked'));
                        seen.add(m[1]);
                        out.push({
                            sku_id: m[1],
                            title: title.slice(0, 96),
                            spec: '',
                            price: pm ? pm[1] : '',
                            qty,
                            checked,
                            url: 'https://item.jd.com/' + m[1] + '.html'
                        });
                    }
                }
                return JSON.stringify({ login_required: false, items: out });
            })()"#,
            Platform::Taobao => r#"(() => {
                if (location.href.includes('login.taobao.com')) return JSON.stringify({ login_required: true, items: [] });
                const out = [];
                const seen = new Set();
                const links = Array.from(document.querySelectorAll('a[class*="title--"][href*="item.htm"], a[href*="item.taobao.com/item.htm"], a[href*="detail.tmall.com/item.htm"]'));
                for (const a of links) {
                    if (out.length >= 30) break;
                    const title = (a.innerText || a.title || '').replace(/\s+/g, ' ').trim();
                    if (title.length < 4) continue;
                    const href = a.href || '';
                    const m = href.match(/[?&]id=(\d+)/);
                    const sku = m ? m[1] : '';
                    const dedupKey = sku || title.slice(0, 32);
                    if (seen.has(dedupKey)) continue;
                    let row = a.parentElement;
                    for (let depth = 0; row && depth < 8; depth++) {
                        const t = row.innerText || '';
                        if ((t.includes('￥') || t.includes('¥')) && t.length < 900) break;
                        row = row.parentElement;
                    }
                    const rowText = (row ? row.innerText : '').replace(/\s*\.\s*/g, '.').replace(/\s+/g, ' ');
                    const pm = rowText.match(/[￥¥]\s*(\d+(?:\.\d{1,2})?)/);
                    const specMatch = rowText.match(/(?:颜色分类|规格|尺寸|套餐|净含量|口味)[:：]\s*([^￥¥]{2,48})/);
                    const qtyEl = row ? row.querySelector('input[type="text"], input[type="number"]') : null;
                    const qty = parseInt((qtyEl && qtyEl.value) || '1', 10) || 1;
                    const checked = !!(row && row.querySelector('input[type="checkbox"]:checked'));
                    seen.add(dedupKey);
                    out.push({
                        sku_id: sku,
                        title: title.slice(0, 96),
                        spec: specMatch ? specMatch[1].trim().slice(0, 48) : '',
                        price: pm ? pm[1] : '',
                        qty,
                        checked,
                        url: href.split('&mi_id=')[0]
                    });
                }
                return JSON.stringify({ login_required: false, items: out });
            })()"#,
        };
        if let Ok(v) = diting::eval_json(&sid, script, 15_000) {
            if v.get("login_required").and_then(|b| b.as_bool()) == Some(true) {
                account_mut(&mut st, p).status = "expired".to_string();
                notes.push(format!("{}登录已失效", p.label()));
                continue;
            }
            let items: Vec<CartItem> = v
                .get("items")
                .and_then(|a| a.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| {
                            Some(CartItem {
                                platform: p,
                                sku_id: x.get("sku_id").and_then(|s| s.as_str()).unwrap_or("").into(),
                                title: x.get("title")?.as_str()?.into(),
                                spec: x.get("spec").and_then(|s| s.as_str()).unwrap_or("").into(),
                                price: x.get("price").and_then(|s| s.as_str()).unwrap_or("").into(),
                                qty: x.get("qty").and_then(|n| n.as_u64()).unwrap_or(1) as u32,
                                checked: x.get("checked").and_then(|b| b.as_bool()).unwrap_or(false),
                                shop_name: String::new(),
                                url: x.get("url").and_then(|s| s.as_str()).unwrap_or("").into(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            st.cart.retain(|c| c.platform != p);
            st.cart.extend(items);
        }
    }

    st.last_cart_sync = now_secs();
    save_state(home, &mut st)?;
    Ok(json!({
        "count": st.cart.len(),
        "cart": st.cart,
        "notes": notes,
    }))
}

pub fn sync_orders(home: &Path, platform_filter: &str) -> Result<Value> {
    let targets = if platform_filter.trim().is_empty() || platform_filter.eq_ignore_ascii_case("all") {
        vec![Platform::Jd, Platform::Taobao]
    } else {
        vec![Platform::parse(platform_filter)?]
    };

    let mut st = load_state(home);
    let mut notes = Vec::new();

    for p in targets {
        if account_mut(&mut st, p).status != "linked" {
            continue;
        }
        let url = match p {
            Platform::Jd => "https://order.jd.com/center/list.action",
            Platform::Taobao => "https://buyertrade.taobao.com/trade/itemlist/list_bought_items.htm",
        };
        let Ok(sid) = ensure_active_session(home, p, url) else {
            notes.push(format!("{}订单页连接失败", p.label()));
            continue;
        };
        let script = match p {
            Platform::Jd => r#"(() => {
                if (location.href.includes('passport.jd.com')) return JSON.stringify({ login_required: true, items: [] });
                const out = [];
                const seen = new Set();
                for (const tb of document.querySelectorAll('tbody[id^="tb-"]')) {
                    if (out.length >= 15) break;
                    const orderId = (tb.id || '').replace(/^tb-/, '');
                    const title = (tb.querySelector('.p-name a')?.innerText || '').replace(/\s+/g, ' ').trim();
                    const status = (tb.querySelector('.order-status')?.innerText || '').replace(/\s+/g, ' ').trim();
                    const total = (tb.querySelector('.amount span')?.innerText || '').replace(/\s+/g, ' ').trim();
                    const dt = (tb.querySelector('.dealtime')?.innerText || '').trim();
                    if (!orderId && !title) continue;
                    if (orderId) seen.add(orderId);
                    out.push({ order_id: orderId, title: title.slice(0, 90), status, total_price: total, created_at: dt, logistics: '' });
                }
                if (out.length === 0) {
                    const statusList = ['待付款','正在出库','等待出库','商品出库','付款成功','配送中','派送中','待收货','已签收','已完成','已取消','退款中','等待收货'];
                    for (const card of document.querySelectorAll('[class*="orderCard-"]')) {
                        if (out.length >= 15) break;
                        const txt = (card.innerText || '').replace(/\s+/g, ' ').trim();
                        const om = txt.match(/(?:子单号|订单号)[：:\s]*(\d{10,24})/);
                        const orderId = om ? om[1] : '';
                        if (!orderId || seen.has(orderId)) continue;
                        seen.add(orderId);
                        const dtM = txt.match(/(20\d{2}-\d{2}-\d{2}(?:\s+\d{2}:\d{2}:\d{2})?)/);
                        const pm = txt.match(/[¥￥]\s*(\d+(?:\.\d{1,2})?)/);
                        const status = statusList.find(s => txt.includes(s)) || '进行中';
                        const logM = txt.match(/(?:温馨提示[：:]\s*)?(您的订单预计[^\s]{4,40}送达|预计\d+月\d+日[^\s]{2,24}送达)/);
                        let title = '';
                        const afterSt = status && txt.includes(status) ? txt.split(status).slice(1).join(status).trim() : txt;
                        const beforeQty = afterSt.split(/共\s*\d+\s*件/)[0].trim();
                        if (beforeQty.length >= 4) {
                            title = beforeQty;
                        } else {
                            const a = card.querySelector('a[href*="item.jd.com"]');
                            title = (a && (a.innerText || a.title) || '').replace(/\s+/g, ' ').trim() || ('京东订单 ' + orderId);
                        }
                        out.push({
                            order_id: orderId,
                            title: title.slice(0, 90),
                            status,
                            total_price: pm ? ('¥' + pm[1]) : '',
                            created_at: dtM ? dtM[1] : '',
                            logistics: logM ? logM[1].slice(0, 60) : ''
                        });
                    }
                }
                return JSON.stringify({ login_required: false, items: out });
            })()"#,
            Platform::Taobao => r#"(() => {
                if (location.href.includes('login.taobao.com')) return JSON.stringify({ login_required: true, items: [] });
                const out = [];
                const seen = new Set();
                const detailLinks = Array.from(document.querySelectorAll('a[href*="bizOrderId="]'));
                for (const a of detailLinks) {
                    if (out.length >= 15) break;
                    const om = (a.href || '').match(/bizOrderId=(\d{12,24})/);
                    if (!om || seen.has(om[1])) continue;
                    let box = a.parentElement;
                    for (let depth = 0; box && depth < 10; depth++) {
                        const t = box.innerText || '';
                        if (t.includes('订单号') && t.includes('实付款') && t.length < 1800) break;
                        box = box.parentElement;
                    }
                    if (!box) continue;
                    const txt = (box.innerText || '').replace(/\s*\.\s*/g, '.').replace(/\s+/g, ' ').trim();
                    const titleEl = box.querySelector('a[class*="title--"], a[href*="item.taobao.com/item.htm"], a[href*="detail.tmall.com/item.htm"]');
                    const title = (titleEl?.innerText || '').replace(/\s+/g, ' ').trim() || txt.slice(0, 72);
                    const pm = txt.match(/实付款\s*[¥￥]\s*(\d+(?:\.\d{1,2})?)/) || txt.match(/[¥￥]\s*(\d+(?:\.\d{1,2})?)/);
                    const dm = txt.match(/(20\d{2}-\d{2}-\d{2})/);
                    const status = ['待付款','待发货','待收货','交易成功','充值成功','已发货','已签收','退款中','交易关闭'].find(s => txt.includes(s)) || '查看详情';
                    seen.add(om[1]);
                    out.push({
                        order_id: om[1],
                        title: title.slice(0, 90),
                        status,
                        total_price: pm ? '¥' + pm[1] : '',
                        created_at: dm ? dm[1] : '',
                        logistics: ''
                    });
                }
                return JSON.stringify({ login_required: false, items: out });
            })()"#,
        };
        if let Ok(v) = diting::eval_json(&sid, script, 15_000) {
            if v.get("login_required").and_then(|b| b.as_bool()) == Some(true) {
                account_mut(&mut st, p).status = "expired".to_string();
                notes.push(format!("{}登录已失效", p.label()));
                continue;
            }
            let items: Vec<OrderItem> = v
                .get("items")
                .and_then(|a| a.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| {
                            Some(OrderItem {
                                platform: p,
                                order_id: x.get("order_id")?.as_str()?.into(),
                                status: x.get("status").and_then(|s| s.as_str()).unwrap_or("").into(),
                                title: x.get("title").and_then(|s| s.as_str()).unwrap_or("").into(),
                                total_price: x
                                    .get("total_price")
                                    .and_then(|s| s.as_str())
                                    .unwrap_or("")
                                    .into(),
                                created_at: x
                                    .get("created_at")
                                    .and_then(|s| s.as_str())
                                    .unwrap_or("")
                                    .into(),
                                logistics: x
                                    .get("logistics")
                                    .and_then(|s| s.as_str())
                                    .unwrap_or("")
                                    .into(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            st.orders.retain(|o| o.platform != p);
            st.orders.extend(items);
        }
    }

    // Reconcile awaiting_pay drafts whose order_id is now confirmed paid in live orders
    let paid_statuses = [
        "正在出库",
        "等待出库",
        "商品出库",
        "付款成功",
        "配送中",
        "派送中",
        "待收货",
        "等待收货",
        "已签收",
        "已完成",
        "交易成功",
    ];
    let now = now_secs();
    for d in &mut st.drafts {
        if d.status == "awaiting_pay"
            && let Some(oid) = d.order_id.as_deref()
            && let Some(ord) = st
                .orders
                .iter()
                .find(|o| o.platform == d.platform && o.order_id == oid)
            && paid_statuses.iter().any(|s| ord.status.contains(s))
        {
            d.status = "paid".to_string();
            d.pay_qr_data_url = None;
            let log_suffix = if ord.logistics.is_empty() {
                String::new()
            } else {
                format!(" · {}", ord.logistics)
            };
            d.checkout_note = format!("已付款成功（#{} · {}）{log_suffix}", ord.order_id, ord.status);
            d.updated_at = now;
        }
    }

    st.last_orders_sync = now;
    save_state(home, &mut st)?;
    Ok(json!({
        "count": st.orders.len(),
        "orders": st.orders,
        "notes": notes,
    }))
}

// ---------------- Purchase Draft & Owner-Confirmed Checkout ----------------

#[allow(clippy::too_many_arguments)]
pub fn prepare_purchase_draft(
    home: &Path,
    platform: Platform,
    sku_or_url: &str,
    title: &str,
    spec: &str,
    qty: u32,
    unit_price: &str,
    reason: &str,
) -> Result<PurchaseDraft> {
    let sku = extract_sku_id(platform, sku_or_url)?;
    let count = qty.clamp(1, 99);
    let now = now_secs();
    let unit_num = unit_price
        .trim()
        .trim_start_matches(['¥', '￥'])
        .parse::<f64>()
        .ok();
    let estimated_total = match unit_num {
        Some(u) => format!("¥{:.2}", u * count as f64),
        None if !unit_price.trim().is_empty() => unit_price.trim().to_string(),
        None => "以结算页为准".to_string(),
    };
    let clean_title = if title.trim().is_empty() {
        format!("{}商品 {sku}", platform.label())
    } else {
        title.trim().chars().take(120).collect()
    };

    let mut st = load_state(home);
    let draft = PurchaseDraft {
        id: format!("buy_{now}_{}", st.drafts.len() + 1),
        platform,
        sku_id: sku.clone(),
        title: clean_title,
        spec: spec.trim().chars().take(64).collect(),
        qty: count,
        unit_price: unit_price.trim().to_string(),
        estimated_total,
        url: product_url(platform, &sku),
        reason: reason.trim().chars().take(160).collect(),
        status: "pending_confirm".to_string(),
        pay_qr_data_url: None,
        order_id: None,
        checkout_note: "等待主人确认后下单并生成支付二维码".to_string(),
        created_at: now,
        updated_at: now,
    };
    st.drafts.insert(0, draft.clone());
    save_state(home, &mut st)?;

    // Gently notify Pixel 5 desktop if present
    let ui_dir = home.join("ui");
    if ui_dir.is_dir() {
        let sig = json!({
            "toast": format!("待确认购物单：{} × {}", draft.title.chars().take(14).collect::<String>(), draft.qty)
        });
        let _ = std::fs::write(ui_dir.join(".open_app"), sig.to_string());
    }
    Ok(draft)
}

/// Owner-confirmed execution: adds item to cart and (unless `cart_only`) submits settlement
/// on JD strictly with WeChat Pay (`微信支付`) selected to pull the official WeChat scan-to-pay QR.
pub fn execute_purchase_draft(home: &Path, draft_id: &str, cart_only: bool) -> Result<PurchaseDraft> {
    let st = load_state(home);
    let idx = st
        .drafts
        .iter()
        .position(|d| d.id == draft_id)
        .ok_or_else(|| anyhow!("未找到待购单 {draft_id}"))?;
    let draft = st.drafts[idx].clone();
    if draft.status == "cancelled" {
        bail!("该待购单已取消");
    }

    // 1. Add item to cart first (avoid double-adding if a JD draft is already in cart_added state)
    let mut added_in_this_call = false;
    if cart_only || draft.platform == Platform::Taobao || draft.status != "cart_added" {
        let cart_res = add_to_cart(home, draft.platform, &draft.sku_id, draft.qty)?;
        added_in_this_call = true;
        if cart_only || draft.platform == Platform::Taobao {
            let ok = cart_res.get("ok").and_then(|b| b.as_bool()).unwrap_or(false);
            let msg = cart_res
                .get("message")
                .and_then(|s| s.as_str())
                .unwrap_or("加购未成功")
                .to_string();
            if !ok {
                let mut st2 = load_state(home);
                if let Some(d) = st2.drafts.iter_mut().find(|d| d.id == draft_id) {
                    d.checkout_note = msg.clone();
                    d.updated_at = now_secs();
                    let _ = save_state(home, &mut st2);
                }
                bail!("{msg}");
            }
            let mut st2 = load_state(home);
            if let Some(d) = st2.drafts.iter_mut().find(|d| d.id == draft_id) {
                d.status = "cart_added".to_string();
                d.checkout_note = if draft.platform == Platform::Taobao && !cart_only {
                    "已加入淘宝/天猫购物车；阿里风控要求在淘宝 App 内核对规格并付款".to_string()
                } else {
                    msg
                };
                d.updated_at = now_secs();
                let cloned = d.clone();
                save_state(home, &mut st2)?;
                return Ok(cloned);
            }
            bail!("待购单状态更新失败");
        }
    }

    // 2. JD checkout settlement -> force-select WeChat Pay -> verify -> submit -> capture WeChat QR
    const JD_SETTLE_URL: &str = "https://trade.jd.com/shopping/order/getOrderInfo.action";
    let mut sid = ensure_active_session(home, Platform::Jd, JD_SETTLE_URL)?;

    // Step 2a: install lightweight payment response observer + select WeChat Pay (never pay via bound card)
    let prep_script = r#"(() => {
        if (location.href.includes('passport.jd.com')) {
            return JSON.stringify({ error: '京东登录已失效，请重新扫码登录' });
        }
        const bodyTxt = (document.body && document.body.innerText) || '';
        if (bodyTxt.includes('您的购物车没有勾选的商品') || bodyTxt.includes('当前没有勾选的商品')) {
            return JSON.stringify({ empty_cart: true });
        }
        const modernBtn = document.querySelector('.payment-action-submit button');
        const legacyBtn = document.querySelector('#order-submit, button.checkout-submit');
        if (!modernBtn && !legacyBtn) {
            return JSON.stringify({
                error: '未进入京东结算提交页（请确认默认收货地址及购物车勾选状态）',
                url: location.href
            });
        }
        // Reset per-attempt observer state and hook fetch/XHR idempotently to catch platQRCodePay codeUrl + orderId
        window.__baizeWxPay = { codeUrl: '', orderId: '', error: '' };
        const captureJson = (txt) => {
            if (!txt || typeof txt !== 'string' || txt.length > 500000) return;
            try {
                const j = JSON.parse(txt);
                const pi = j && j.payInfo;
                if (pi && pi.codeUrl && typeof pi.codeUrl === 'string') {
                    window.__baizeWxPay.codeUrl = pi.codeUrl;
                }
                if (j && typeof j.weixinImageUrl === 'string' && j.weixinImageUrl) {
                    window.__baizeWxPay.weixinImageUrl = j.weixinImageUrl;
                }
                const oid = (j && (
                    j.orderIdStr
                    || j.orderId
                    || (j.order && (j.order.orderIdStr || j.order.orderId))
                    || (j.body && j.body.order && (j.body.order.orderIdStr || j.body.order.orderId))
                    || (j.data && (j.data.orderIdStr || j.data.orderId))
                    || (typeof j.successUrl === 'string' && (j.successUrl.match(/orderId=(\d{8,})/) || [])[1])
                ));
                if (oid && /^\d{8,}$/.test(String(oid))) {
                    window.__baizeWxPay.orderId = String(oid);
                }
                if (j && (j.errorReason || (j.errorCode && j.messageInfo))) {
                    window.__baizeWxPay.error = String(j.errorReason || j.messageInfo);
                }
            } catch (_) {}
        };
        if (!window.__baizeWxHooked) {
            window.__baizeWxHooked = true;
            const origFetch = window.fetch;
            if (typeof origFetch === 'function') {
                window.fetch = function(...args) {
                    const p = origFetch.apply(this, args);
                    p.then(resp => {
                        try {
                            const u = String((args[0] && args[0].url) || args[0] || '');
                            if (/platQRCodePay|submitOrder|pcashier|pctrade|cashier/i.test(u)) {
                                resp.clone().text().then(captureJson).catch(() => {});
                            }
                        } catch (_) {}
                    }).catch(() => {});
                    return p;
                };
            }
            const origOpen = XMLHttpRequest.prototype.open;
            const origSend = XMLHttpRequest.prototype.send;
            XMLHttpRequest.prototype.open = function(m, u, ...rest) {
                this.__baizeUrl = String(u || '');
                return origOpen.call(this, m, u, ...rest);
            };
            XMLHttpRequest.prototype.send = function(...args) {
                this.addEventListener('load', function() {
                    try {
                        if (/platQRCodePay|submitOrder|pcashier|pctrade|cashier/i.test(this.__baizeUrl || '')) {
                            captureJson(this.responseText);
                        }
                    } catch (_) {}
                });
                return origSend.apply(this, args);
            };
        }
        if (modernBtn) {
            // Auto-dismiss JD out-of-stock free gift (¥0.00 赠品无货) modal before selecting payment
            if (bodyTxt.includes('暂时无货') && (bodyTxt.includes('赠品') || bodyTxt.includes('¥0.00'))) {
                const giftBtn = Array.from(document.querySelectorAll('button, a, div, span')).find(el => {
                    const t = (el.innerText || '').trim();
                    return t === '移除无货商品' && el.getBoundingClientRect && el.getBoundingClientRect().width > 20;
                }) || Array.from(document.querySelectorAll('button, a, div, span')).find(el => {
                    const t = (el.innerText || '').trim();
                    return t === '继续下单' && el.getBoundingClientRect && el.getBoundingClientRect().width > 20;
                });
                if (giftBtn) {
                    giftBtn.click();
                    return JSON.stringify({ mode: 'modern', removed_oos_gift: true });
                }
            }
            const findWxRow = () => Array.from(document.querySelectorAll('[class*="modePaymentLi"], [class*="notNewJdpay"]'))
                .find(el => (el.innerText || '').includes('微信支付'));
            let wxRow = findWxRow();
            if (!wxRow) {
                const more = document.querySelector('[class*="paymentGroup_toggle"]');
                if (more) {
                    more.click();
                    return JSON.stringify({ mode: 'modern', expanded_more: true });
                }
                return JSON.stringify({ error: '结算页未找到「微信支付」选项，为防误用银行卡已中止提交' });
            }
            const cb = wxRow.querySelector('input[type="checkbox"], input[type="radio"]');
            if (cb) {
                if (!cb.checked && cb.getAttribute('aria-checked') !== 'true') cb.click();
            } else {
                wxRow.click();
            }
            return JSON.stringify({ mode: 'modern', selected_clicked: true });
        }
        return JSON.stringify({ mode: 'legacy' });
    })()"#;

    let mut prep = diting::eval_json(&sid, prep_script, 15_000)?;
    if prep.get("empty_cart").and_then(|b| b.as_bool()) == Some(true) && !added_in_this_call {
        // Draft was previously cart_added, but cart is now empty (e.g., cleared/bought); add once and reload.
        let _ = add_to_cart(home, Platform::Jd, &draft.sku_id, draft.qty)?;
        sid = ensure_active_session(home, Platform::Jd, JD_SETTLE_URL)?;
        prep = diting::eval_json(&sid, prep_script, 15_000)?;
    }
    for _ in 0..2 {
        if prep.get("removed_oos_gift").and_then(|b| b.as_bool()) == Some(true) {
            thread::sleep(Duration::from_millis(1800));
            prep = diting::eval_json(&sid, prep_script, 15_000)?;
        } else {
            break;
        }
    }
    if prep.get("expanded_more").and_then(|b| b.as_bool()) == Some(true) {
        thread::sleep(Duration::from_millis(450));
        prep = diting::eval_json(&sid, prep_script, 15_000)?;
    }

    let prep_err = if prep.get("empty_cart").and_then(|b| b.as_bool()) == Some(true) {
        Some("您的京东购物车没有勾选该商品，无法进入结算".to_string())
    } else {
        prep.get("error").and_then(|s| s.as_str()).map(str::to_string)
    };
    if let Some(err) = prep_err {
        let mut st2 = load_state(home);
        if let Some(d) = st2.drafts.iter_mut().find(|d| d.id == draft_id) {
            d.status = "cart_added".to_string();
            d.checkout_note = format!("未能自动提交结算：{err}");
            d.updated_at = now_secs();
            let cloned = d.clone();
            save_state(home, &mut st2)?;
            return Ok(cloned);
        }
        bail!("{err}");
    }

    let checkout_mode = prep
        .get("mode")
        .and_then(|s| s.as_str())
        .unwrap_or("modern");

    // Step 2b: wait for React payment state commit, strictly verify WeChat Pay is the SOLE selected method, then submit
    if checkout_mode == "modern" {
        thread::sleep(Duration::from_millis(450));
    }
    let settle = diting::eval_json(
        &sid,
        r#"(() => {
            if (location.href.includes('passport.jd.com')) {
                return JSON.stringify({ error: '京东登录已失效，请重新扫码登录' });
            }
            const rawPrice = (document.querySelector('.priceInfo .price, .payment-summary-item__price, #sumPayPriceId, .price-num')?.innerText || '').trim();
            const pay = rawPrice ? (rawPrice.startsWith('¥') || rawPrice.startsWith('￥') ? rawPrice : ('¥' + rawPrice)) : '';
            const addr = (document.querySelector('[class*="consignee-item"][class*="active"], #sendAddr, .fc-consignee-info')?.innerText || '')
                .replace(/\s+/g, ' ')
                .replace(/^默认\s*/, '')
                .trim();

            const modernBtn = document.querySelector('.payment-action-submit button');
            if (modernBtn) {
                // Safety guard: MUST strictly verify WeChat Pay is selected before clicking "立即支付"
                const sel = Array.from(document.querySelectorAll('.selected-payment'))
                    .map(el => (el.closest('[class*="modePaymentLi"], [class*="jdPayment"], [class*="notNewJdpay"]')?.innerText || '').replace(/\s+/g, ' ').trim())
                    .filter(Boolean);
                if (sel.length !== 1 || !sel[0].includes('微信支付')) {
                    return JSON.stringify({
                        error: '未能将京东付款方式切换为微信支付（当前：' + (sel.join('、') || '未选中') + '）；为防误用绑定银行卡快捷支付，已中止提交',
                        sel, pay, addr
                    });
                }
                modernBtn.click();
                return JSON.stringify({ submitted: true, mode: 'modern', pay, addr, payment: '微信支付' });
            }
            const legacyBtn = document.querySelector('#order-submit, button.checkout-submit');
            if (!legacyBtn) {
                return JSON.stringify({ error: '未进入京东结算提交页（请确认默认收货地址及购物车勾选状态）', url: location.href, pay, addr });
            }
            legacyBtn.click();
            return JSON.stringify({ submitted: true, mode: 'legacy', pay, addr, payment: '收银台' });
        })()"#,
        15_000,
    )?;

    if let Some(err) = settle.get("error").and_then(|s| s.as_str()) {
        let mut st2 = load_state(home);
        if let Some(d) = st2.drafts.iter_mut().find(|d| d.id == draft_id) {
            d.status = "cart_added".to_string();
            d.checkout_note = format!("已中止结算：{err}");
            d.updated_at = now_secs();
            let cloned = d.clone();
            save_state(home, &mut st2)?;
            return Ok(cloned);
        }
        bail!("{err}");
    }

    // 3. Poll for WeChat Pay QR code (inline pc_settlement modal, payment-core modal, or legacy cashier)
    let mut order_id: Option<String> = None;
    let mut code_url: Option<String> = None;
    let mut inline_qr_data_url: Option<String> = None;
    let mut qr_selector: Option<String> = None;
    let mut submit_modal_err: Option<String> = None;
    let mut gift_retry_count = 0u8;

    for attempt in 0..14 {
        thread::sleep(Duration::from_millis(if attempt == 0 { 1200 } else { 700 }));
        let cashier = diting::eval_json(
            &sid,
            r#"(() => {
                const url = location.href;
                const body = (document.body && document.body.innerText) || '';
                const hook = window.__baizeWxPay || {};

                // Legacy cashier fallback: click "微信支付" tab if landed on cashier.jd.com without QR yet
                if (/cashier\.jd\.com/i.test(url) && !window.__baizeCashierWxClicked) {
                    const wxTab = Array.from(document.querySelectorAll('a, button, li, div, span'))
                        .find(el => (el.innerText || '').trim() === '微信支付' && el.getBoundingClientRect().width > 20);
                    if (wxTab) {
                        window.__baizeCashierWxClicked = true;
                        wxTab.click();
                    }
                }

                // Auto-handle out-of-stock free gift modal ("移除无货商品" / "继续下单") that pops after clicking submit
                if (body.includes('暂时无货') && (body.includes('赠品') || body.includes('¥0.00'))) {
                    const giftBtn = Array.from(document.querySelectorAll('button, a, div, span')).find(el => {
                        const t = (el.innerText || '').trim();
                        return t === '移除无货商品' && el.getBoundingClientRect && el.getBoundingClientRect().width > 20;
                    }) || Array.from(document.querySelectorAll('button, a, div, span')).find(el => {
                        const t = (el.innerText || '').trim();
                        return t === '继续下单' && el.getBoundingClientRect && el.getBoundingClientRect().width > 20;
                    });
                    if (giftBtn) {
                        giftBtn.click();
                        return JSON.stringify({ url, removed_oos_gift: true });
                    }
                }

                // Detect blocking modal error on getOrderInfo.action (avoid bare '无货' which matches inline [赠品] 无货)
                let modalErr = hook.error || '';
                if (!modalErr) {
                    const errPhrases = ['您的购物车没有勾选的商品', '当前没有勾选的商品', '库存不足', '无法配送', '提交订单失败', '商品已下架', '系统繁忙'];
                    for (const p of errPhrases) {
                        if (body.includes(p)) { modalErr = p; break; }
                    }
                }

                const om = (hook.orderId && String(hook.orderId))
                    || (url.match(/orderId=(\d{8,})/) || [])[1]
                    || (body.match(/(?:订单号|子单号)[：:\s]*(\d{8,})/) || [])[1]
                    || '';

                // Inspect WeChat Pay QR candidates in priority order
                const candidates = [
                    'img[alt="付款码"]',
                    'img.wechat-pay__qr-image',
                    'img[alt="微信支付二维码"]',
                    '#qrCode img',
                    '.qrcode-img img',
                    'img[src*="qr"]',
                    'canvas'
                ];
                let qrSel = '';
                let qrDataUrl = '';
                for (const sel of candidates) {
                    const el = document.querySelector(sel);
                    if (!el) continue;
                    const r = el.getBoundingClientRect ? el.getBoundingClientRect() : { width: 0, height: 0 };
                    if (el.tagName === 'IMG') {
                        const src = el.getAttribute('src') || el.src || '';
                        if (src.startsWith('data:image/') && src.length > 200) {
                            qrSel = sel;
                            qrDataUrl = src;
                            break;
                        }
                        if (src && (r.width >= 80 && r.height >= 80 || sel === 'img[alt="付款码"]' || sel === 'img.wechat-pay__qr-image' || sel === '#qrCode img')) {
                            qrSel = sel;
                            break;
                        }
                    } else if (el.tagName === 'CANVAS' && (el.width >= 100 && el.height >= 100 || r.width >= 100 && r.height >= 100)) {
                        qrSel = sel;
                        try {
                            const d = el.toDataURL('image/png');
                            if (d && d.startsWith('data:image/') && d.length > 200) qrDataUrl = d;
                        } catch (_) {}
                        break;
                    }
                }

                return JSON.stringify({
                    url,
                    order_id: om,
                    code_url: hook.codeUrl || '',
                    qr_sel: qrSel,
                    qr_data_url: qrDataUrl,
                    modal_err: modalErr
                });
            })()"#,
            10_000,
        )
        .unwrap_or_else(|_| json!({}));

        if cashier.get("removed_oos_gift").and_then(|b| b.as_bool()) == Some(true)
            && gift_retry_count < 2
        {
            gift_retry_count += 1;
            thread::sleep(Duration::from_millis(1800));
            // Re-verify WeChat Pay is still uniquely selected before re-clicking 立即支付
            let _ = diting::eval_json(
                &sid,
                r#"(() => {
                    const body = (document.body && document.body.innerText) || '';
                    if (body.includes('暂时无货') && (body.includes('移除无货商品') || body.includes('继续下单'))) {
                        return JSON.stringify({ still_modal: true });
                    }
                    const sel = Array.from(document.querySelectorAll('.selected-payment'))
                        .map(el => (el.closest('[class*="modePaymentLi"], [class*="jdPayment"], [class*="notNewJdpay"]')?.innerText || '').replace(/\s+/g, ' ').trim())
                        .filter(Boolean);
                    if (sel.length !== 1 || !sel[0].includes('微信支付')) {
                        const wxRow = Array.from(document.querySelectorAll('[class*="modePaymentLi"], [class*="notNewJdpay"]'))
                            .find(el => (el.innerText || '').includes('微信支付'));
                        const cb = wxRow && wxRow.querySelector('input[type="checkbox"], input[type="radio"]');
                        if (cb && !cb.checked && cb.getAttribute('aria-checked') !== 'true') cb.click();
                        return JSON.stringify({ reselected_wx: true });
                    }
                    const btn = document.querySelector('.payment-action-submit button');
                    if (btn) { btn.click(); return JSON.stringify({ resubmitted: true }); }
                    return JSON.stringify({ resubmitted: false });
                })()"#,
                10_000,
            );
            continue;
        }

        if order_id.is_none() {
            order_id = cashier
                .get("order_id")
                .and_then(|s| s.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string);
        }
        if code_url.is_none() {
            code_url = cashier
                .get("code_url")
                .and_then(|s| s.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string);
        }
        if inline_qr_data_url.is_none() {
            inline_qr_data_url = cashier
                .get("qr_data_url")
                .and_then(|s| s.as_str())
                .filter(|s| s.starts_with("data:image/") && s.len() > 200)
                .map(str::to_string);
        }
        if qr_selector.is_none() {
            qr_selector = cashier
                .get("qr_sel")
                .and_then(|s| s.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string);
        }
        if let Some(me) = cashier
            .get("modal_err")
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
        {
            submit_modal_err = Some(me.to_string());
        }

        if code_url.is_some() || inline_qr_data_url.is_some() || qr_selector.is_some() {
            break;
        }
        if submit_modal_err.is_some() && order_id.is_none() && attempt >= 1 {
            break;
        }
    }

    // If JD explicitly rejected order submission with no order created and no QR, do not mark awaiting_pay
    if code_url.is_none()
        && inline_qr_data_url.is_none()
        && qr_selector.is_none()
        && order_id.is_none()
        && let Some(err) = submit_modal_err
    {
        let mut st2 = load_state(home);
        if let Some(d) = st2.drafts.iter_mut().find(|d| d.id == draft_id) {
            d.status = "cart_added".to_string();
            d.checkout_note = format!("京东结算提示：{err}");
            d.updated_at = now_secs();
            let cloned = d.clone();
            save_state(home, &mut st2)?;
            return Ok(cloned);
        }
        bail!("京东结算提示：{err}");
    }

    // 3-layer crisp WeChat Pay QR build: pure-Rust encode(weixin://...) -> inline data URL -> element screenshot
    let pay_qr = code_url
        .as_deref()
        .and_then(|u| crate::qr::encode_qr_png_data_url(u).ok())
        .or(inline_qr_data_url)
        .or_else(|| {
            let sel = qr_selector
                .as_deref()
                .unwrap_or("img[alt=\"付款码\"], img.wechat-pay__qr-image, #qrCode img, .qrcode-img img, img[src*=\"qr\"], canvas");
            diting::screenshot_selector_data_url(&sid, sel).ok()
        });

    let short_addr: String = settle
        .get("addr")
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .chars()
        .take(32)
        .collect();

    let mut st2 = load_state(home);
    if let Some(d) = st2.drafts.iter_mut().find(|d| d.id == draft_id) {
        d.status = "awaiting_pay".to_string();
        d.order_id = order_id.clone();
        d.pay_qr_data_url = pay_qr.clone();
        if let Some(pay_total) = settle
            .get("pay")
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
        {
            d.estimated_total = pay_total.to_string();
        }
        let oid_tag = order_id
            .as_deref()
            .map(|o| format!("（#{o}）"))
            .unwrap_or_default();
        let addr_tag = if short_addr.is_empty() {
            String::new()
        } else {
            format!(" · 送至 {short_addr}")
        };
        d.checkout_note = if pay_qr.is_some() {
            format!("已选微信支付并提交京东订单{oid_tag}{addr_tag}，请用微信扫一扫付款")
        } else {
            format!("已提交京东订单{oid_tag}{addr_tag}，暂未捕获微信二维码，请打开京东 App「待付款」用微信付款")
        };
        d.updated_at = now_secs();
        let cloned = d.clone();
        save_state(home, &mut st2)?;
        return Ok(cloned);
    }
    bail!("更新待付款订单状态失败")
}

pub fn cancel_purchase_draft(home: &Path, draft_id: &str) -> Result<PurchaseDraft> {
    let mut st = load_state(home);
    let d = st
        .drafts
        .iter_mut()
        .find(|d| d.id == draft_id)
        .ok_or_else(|| anyhow!("未找到待购单 {draft_id}"))?;
    d.status = "cancelled".to_string();
    d.pay_qr_data_url = None;
    d.checkout_note = "主人已取消".to_string();
    d.updated_at = now_secs();
    let cloned = d.clone();
    save_state(home, &mut st)?;
    Ok(cloned)
}

// ---------------- Price Watch ----------------

pub fn watch_add(
    home: &Path,
    platform: Platform,
    sku_or_url: &str,
    title: &str,
    target_price: &str,
    current_price: &str,
) -> Result<WatchItem> {
    let sku = extract_sku_id(platform, sku_or_url)?;
    let tp = target_price.trim().trim_start_matches(['¥', '￥']).to_string();
    if tp.is_empty() {
        bail!("请提供目标提醒价格");
    }
    let mut st = load_state(home);
    let now = now_secs();
    let item = WatchItem {
        id: format!("w_{}_{}", platform.id(), sku),
        platform,
        sku_id: sku.clone(),
        title: if title.trim().is_empty() {
            format!("{}商品 {sku}", platform.label())
        } else {
            title.trim().chars().take(100).collect()
        },
        target_price: tp,
        current_price: current_price.trim().trim_start_matches(['¥', '￥']).to_string(),
        url: product_url(platform, &sku),
        updated_at: now,
    };
    st.watchlist.retain(|w| w.id != item.id);
    st.watchlist.insert(0, item.clone());
    save_state(home, &mut st)?;
    Ok(item)
}

pub fn watch_remove(home: &Path, id: &str) -> Result<bool> {
    let mut st = load_state(home);
    let before = st.watchlist.len();
    st.watchlist.retain(|w| w.id != id);
    let removed = st.watchlist.len() != before;
    save_state(home, &mut st)?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn parse_cookies_supports_raw_curl_and_json_and_rejects_empty() {
        // Positive 1: raw Cookie header
        let c1 = parse_cookies_from_input("Cookie: pt_key=AAJxxx; pt_pin=jd_test;").unwrap();
        assert_eq!(c1, vec!["pt_key=AAJxxx", "pt_pin=jd_test"]);

        // Positive 2: Chrome Copy as cURL
        let curl = "curl 'https://home.jd.com/' \\\n  -H 'accept: text/html' \\\n  -H 'cookie: pt_key=KEY123; unick=baize_user' --compressed";
        let c2 = parse_cookies_from_input(curl).unwrap();
        assert_eq!(c2, vec!["pt_key=KEY123", "unick=baize_user"]);

        // Positive 3: Cookie-Editor JSON export
        let j = r#"[{"name":"cookie2","value":"tb_val"},{"name":"_nk_","value":"tb_nick"}]"#;
        let c3 = parse_cookies_from_input(j).unwrap();
        assert_eq!(c3, vec!["cookie2=tb_val", "_nk_=tb_nick"]);

        // Negative: empty or non-kv rejected cleanly
        assert!(parse_cookies_from_input("   ").is_err());
        assert!(parse_cookies_from_input("not_a_cookie_header").is_err());
    }

    #[test]
    fn extract_sku_id_handles_jd_and_taobao_urls_and_rejects_junk() {
        assert_eq!(
            extract_sku_id(Platform::Jd, "https://item.jd.com/100012043978.html").unwrap(),
            "100012043978"
        );
        assert_eq!(
            extract_sku_id(Platform::Jd, "100012043978").unwrap(),
            "100012043978"
        );
        assert_eq!(
            extract_sku_id(
                Platform::Taobao,
                "https://detail.tmall.com/item.htm?spm=a1&id=789012345678&ns=1"
            )
            .unwrap(),
            "789012345678"
        );
        assert!(extract_sku_id(Platform::Jd, "https://example.com/no-sku").is_err());
        assert!(extract_sku_id(Platform::Taobao, "").is_err());
    }

    #[test]
    fn draft_and_watch_lifecycle_enforces_pending_confirm_and_cancel() {
        let dir = std::env::temp_dir().join(format!("baize-shop-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let d = prepare_purchase_draft(
            &dir,
            Platform::Jd,
            "https://item.jd.com/100012043978.html",
            "心相印抽纸 24包",
            "3层100抽",
            2,
            "39.90",
            "京东自营次日达最划算",
        )
        .unwrap();
        assert_eq!(d.status, "pending_confirm");
        assert_eq!(d.estimated_total, "¥79.80");
        assert_eq!(d.sku_id, "100012043978");

        let cancelled = cancel_purchase_draft(&dir, &d.id).unwrap();
        assert_eq!(cancelled.status, "cancelled");
        // Negative: executing a cancelled draft must fail
        assert!(execute_purchase_draft(&dir, &d.id, true).is_err());

        let w = watch_add(&dir, Platform::Jd, "100012043978", "心相印抽纸", "29.9", "39.9").unwrap();
        assert_eq!(w.target_price, "29.9");
        assert!(watch_remove(&dir, &w.id).unwrap());
        assert!(!watch_remove(&dir, &w.id).unwrap());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mock_diting_cookie_import_search_and_jd_checkout_to_pay_qr() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let srv = thread::spawn(move || {
            let mut settle_call_idx = 0usize;
            for _ in 0..28 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
                    continue;
                }
                let path = req_line.split_whitespace().nth(1).unwrap_or("").to_string();
                let mut content_len = 0usize;
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" || h == "\n" {
                        break;
                    }
                    if let Some((k, v)) = h.split_once(':')
                        && k.trim().eq_ignore_ascii_case("content-length")
                    {
                        content_len = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0u8; content_len];
                if content_len > 0 {
                    let _ = reader.read_exact(&mut body);
                }
                let body_s = String::from_utf8_lossy(&body);

                let mut done = false;
                let resp_json = if path == "/session/create" {
                    json!({ "session_id": "s_shop_1" })
                } else if path == "/sessions" {
                    json!({ "sessions": [{ "session_id": "s_shop_1" }] })
                } else if path == "/session/s_shop_1/cookies" {
                    // Use diting's real Set-Cookie string format (as well as object compat)
                    json!({ "cookies": [
                        "pt_key=x; Domain=jd.com; Path=/; HttpOnly",
                        "unick=owner; Domain=jd.com; Path=/"
                    ] })
                } else if path == "/session/s_shop_1/verdict" {
                    json!({ "verdict": "landed" })
                } else if path == "/session/s_shop_1/navigate" {
                    json!({ "ok": true })
                } else if path == "/session/s_shop_1/screenshot" {
                    json!({ "image_base64": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAAB" })
                } else if path == "/session/s_shop_1/eval" {
                    if body_s.contains("location.href")
                        && !body_s.contains("J_goodsList")
                        && !body_s.contains("order-submit")
                        && !body_s.contains("商品已成功加入购物车")
                        && !body_s.contains("platQRCodePay")
                        && !body_s.contains("__baizeCashierWxClicked")
                        && !body_s.contains("orderCard-")
                    {
                        json!({ "result": "https://home.jd.com/" })
                    } else if body_s.contains("unick") {
                        json!({ "result": "{\"name\":\"白泽主人\"}" })
                    } else if body_s.contains("J_goodsList") {
                        json!({ "result": "{\"login_required\":false,\"items\":[{\"sku_id\":\"100012043978\",\"title\":\"心相印抽纸\",\"price\":\"39.90\",\"shop_name\":\"心相印京东自营\",\"comments\":\"100万+\",\"self_operated\":true,\"image_url\":\"\",\"url\":\"https://item.jd.com/100012043978.html\"}]}" })
                    } else if body_s.contains("商品已成功加入购物车") {
                        json!({ "result": "{\"ok\":true,\"login_required\":false}" })
                    } else if body_s.contains("__baizeWxHooked") {
                        // Step 2a: prep + click WeChat Pay option
                        json!({ "result": "{\"mode\":\"modern\",\"selected_clicked\":true}" })
                    } else if body_s.contains("selected-payment") {
                        // Step 2b: first run succeeds (WeChat Pay selected); second run simulates negative card-still-selected abort
                        settle_call_idx += 1;
                        if settle_call_idx == 1 {
                            json!({ "result": "{\"submitted\":true,\"mode\":\"modern\",\"pay\":\"¥39.90\",\"addr\":\"江苏南京市建邺区示范花园1栋101\",\"payment\":\"微信支付\"}" })
                        } else {
                            json!({ "result": "{\"error\":\"未能将京东付款方式切换为微信支付（当前：示例银行信用卡(0000)）；为防误用绑定银行卡快捷支付，已中止提交\"}" })
                        }
                    } else if body_s.contains("__baizeCashierWxClicked") {
                        // Step 3: WeChat Pay QR poll returns weixin:// code_url + order_id
                        json!({ "result": "{\"url\":\"https://trade.jd.com/shopping/order/getOrderInfo.action\",\"order_id\":\"29900112233\",\"code_url\":\"weixin://wxpay/bizpayurl?pr=TEST_WX_QR_12345\",\"qr_sel\":\"\",\"qr_data_url\":\"\",\"modal_err\":\"\"}" })
                    } else if body_s.contains("orderCard-") {
                        // Step 4: sync_orders returns paid order matching 29900112233
                        done = true;
                        json!({ "result": "{\"login_required\":false,\"items\":[{\"order_id\":\"29900112233\",\"title\":\"心相印抽纸\",\"status\":\"正在出库\",\"total_price\":\"¥39.90\",\"created_at\":\"2026-12-29 15:18:37\",\"logistics\":\"预计12月30日送达\"}]}" })
                    } else {
                        json!({ "result": "{}" })
                    }
                } else {
                    json!({ "ok": true })
                };
                let payload = resp_json.to_string();
                let http = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    payload.len(),
                    payload
                );
                let _ = stream.write_all(http.as_bytes());
                if done {
                    break;
                }
            }
        });

        let dir = std::env::temp_dir().join(format!("baize-shop-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        unsafe { std::env::set_var("DITING_URL", format!("http://{addr}")) };

        let imp = import_account_cookies(&dir, Platform::Jd, "pt_key=abc; unick=owner").unwrap();
        assert_eq!(imp["logged_in"], true);
        assert_eq!(imp["nickname"], "白泽主人");

        let res = search_products(&dir, "jd", "抽纸", 5).unwrap();
        assert_eq!(res["count"], 1);
        assert_eq!(res["items"][0]["sku_id"], "100012043978");

        // Positive: 2026 JD unified checkout selects WeChat Pay -> pure-Rust QR PNG generated from weixin:// URL
        let draft = prepare_purchase_draft(
            &dir,
            Platform::Jd,
            "100012043978",
            "心相印抽纸",
            "",
            1,
            "39.90",
            "自营好价",
        )
        .unwrap();
        let paid_wait = execute_purchase_draft(&dir, &draft.id, false).unwrap();
        assert_eq!(paid_wait.status, "awaiting_pay");
        assert_eq!(paid_wait.order_id.as_deref(), Some("29900112233"));
        assert!(paid_wait
            .pay_qr_data_url
            .as_deref()
            .unwrap_or("")
            .starts_with("data:image/png;base64,"));
        assert!(paid_wait.checkout_note.contains("微信支付"));
        assert!(paid_wait.checkout_note.contains("南京"));

        // Negative safety check: if WeChat Pay is NOT exclusively selected (e.g. bank card active), MUST abort without submitting
        let draft2 = prepare_purchase_draft(
            &dir,
            Platform::Jd,
            "100012043978",
            "心相印抽纸",
            "",
            1,
            "39.90",
            "防误扣测试",
        )
        .unwrap();
        let aborted = execute_purchase_draft(&dir, &draft2.id, false).unwrap();
        assert_eq!(aborted.status, "cart_added");
        assert!(aborted.pay_qr_data_url.is_none());
        assert!(aborted.checkout_note.contains("为防误用绑定银行卡快捷支付"));

        // Positive reconciliation: sync_orders sees paid order 29900112233 -> auto-marks awaiting_pay draft as paid & clears QR
        let synced = sync_orders(&dir, "jd").unwrap();
        assert_eq!(synced["count"], 1);
        let st_after = load_state(&dir);
        let reconciled = st_after.drafts.iter().find(|d| d.id == draft.id).unwrap();
        assert_eq!(reconciled.status, "paid");
        assert!(reconciled.pay_qr_data_url.is_none());
        assert!(reconciled.checkout_note.contains("正在出库"));

        unsafe { std::env::remove_var("DITING_URL") };
        let _ = srv.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_diting_set_cookie_strings_and_checks_login_state() {
        let diting_cookies = vec![
            json!("guid=abc; Domain=qr.m.jd.com; Path=/"),
            json!("QRCodeKey=AAEA_TEST_KEY; Domain=qr.m.jd.com; Path=/; HttpOnly"),
            json!("wlfstk_smdl=tok123; Domain=jd.com; Path=/"),
        ];
        assert_eq!(
            find_cookie_value(&diting_cookies, "QRCodeKey").as_deref(),
            Some("AAEA_TEST_KEY")
        );
        assert_eq!(
            find_cookie_value(&diting_cookies, "wlfstk_smdl").as_deref(),
            Some("tok123")
        );
        // Negative: QR cookies alone must NOT count as logged in
        assert!(!is_platform_logged_in(
            Platform::Jd,
            "https://passport.jd.com/new/login.aspx",
            &diting_cookies
        ));

        let jd_logged = vec![
            json!("thor=SECRET_THOR; Domain=jd.com; Path=/; HttpOnly"),
            json!("unick=baize_owner; Domain=jd.com; Path=/"),
        ];
        assert!(is_platform_logged_in(
            Platform::Jd,
            "https://www.jd.com/",
            &jd_logged
        ));
        assert!(is_platform_logged_in(
            Platform::Jd,
            "https://passport.jd.com/new/login.aspx",
            &jd_logged
        ));

        let tb_logged = vec![
            json!("cookie2=abc; Domain=.taobao.com; Path=/; HttpOnly"),
            json!("unb=123456; Domain=.taobao.com; Path=/"),
        ];
        assert!(is_platform_logged_in(
            Platform::Taobao,
            "https://www.taobao.com/",
            &tb_logged
        ));
    }
}
