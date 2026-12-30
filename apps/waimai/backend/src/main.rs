//! Standalone pure-Rust `baize.app.v1` hybrid backend for `waimai` (外卖助手).
//!
//! Talks strictly over loopback HTTP/1.1 to on-device `diting` (`127.0.0.1:8089`).
//! Persists isolated app state in `$BAIZE_APP_DATA/state.json` (zero OS coupling, zero secrets
//! leaked from parent environment, zero hardcoded personal addresses).
//!
//! Commands:
//!   waimai-cli status
//!   waimai-cli sync-jd
//!   waimai-cli addresses           (sync Eleme saved addresses without overriding JD/custom)
//!   waimai-cli add-address         (reads JSON {city,address,contact,phone} from stdin)
//!   waimai-cli select-address <index>
//!   waimai-cli stores [keyword]
//!   waimai-cli orders

use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const DITING_ADDR_DEFAULT: &str = "127.0.0.1:8089";
const ELEME_ACCOUNT: &str = "waimai_eleme";
const JD_ACCOUNT: &str = "shop_jd";
const MOBILE_UA: &str = "Mozilla/5.0 (Linux; Android 13; Pixel 5) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";

const PROVINCE_PREFIXES: &[&str] = &[
    "黑龙江", "内蒙古", "北京", "天津", "上海", "重庆", "江苏", "浙江", "广东", "福建", "山东",
    "河南", "河北", "湖北", "湖南", "四川", "安徽", "江西", "山西", "陕西", "辽宁", "吉林",
    "广西", "海南", "贵州", "云南", "甘肃", "青海", "宁夏", "新疆", "西藏", "香港", "澳门",
    "台湾",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct SavedAddress {
    address: String,
    #[serde(default)]
    city: String,
    #[serde(default)]
    contact: String,
    #[serde(default)]
    phone: String,
    #[serde(default = "default_source")]
    source: String, // "jd" | "custom" | "eleme"
}

fn default_source() -> String {
    "eleme".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AppState {
    #[serde(default)]
    city: String,
    #[serde(default)]
    current_poi: String,
    #[serde(default)]
    latitude: f64,
    #[serde(default)]
    longitude: f64,
    #[serde(default)]
    selected_idx: usize,
    #[serde(default)]
    addresses: Vec<SavedAddress>,
    #[serde(default)]
    last_live_url: String,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            city: String::new(),
            current_poi: String::new(),
            latitude: 0.0,
            longitude: 0.0,
            selected_idx: 0,
            addresses: Vec::new(),
            last_live_url: String::new(),
        }
    }
}

fn data_dir() -> PathBuf {
    env::var("BAIZE_APP_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

fn state_path() -> PathBuf {
    data_dir().join("state.json")
}

fn load_state(path: &Path) -> AppState {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(path: &Path, st: &AppState) {
    if let Some(p) = path.parent() {
        let _ = fs::create_dir_all(p);
    }
    if let Ok(raw) = serde_json::to_vec_pretty(st) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, raw).is_ok() {
            let _ = fs::rename(&tmp, path);
        }
    }
}

/// Infer city name from a Chinese shipping address so city & street never mismatch.
fn extract_city_from_address(addr: &str) -> String {
    let s = addr.trim();
    if s.is_empty() {
        return String::new();
    }
    // Check explicit `<prefix><X>市` first (e.g. `江苏南京市建邺区...` -> `南京市`)
    if let Some(pos) = s.find('市') {
        let before = &s[..pos];
        let mut start_byte = 0usize;
        for marker in ["省", "自治区", "江苏", "浙江", "广东", "福建", "山东", "河南", "河北", "湖北", "湖南", "四川", "安徽", "江西", "山西", "陕西", "辽宁", "吉林", "黑龙江", "广西", "海南", "贵州", "云南", "甘肃", "青海"] {
            if let Some(idx) = before.find(marker) {
                let after_marker = idx + marker.len();
                if after_marker < before.len() && after_marker >= start_byte {
                    start_byte = after_marker;
                }
            }
        }
        let cand = before[start_byte..].trim();
        let char_cnt = cand.chars().count();
        if (2..=6).contains(&char_cnt) {
            return format!("{cand}市");
        }
    }
    // Fallback well-known city keywords for addresses omitting "市"
    for (kw, city) in [
        ("北京", "北京市"),
        ("上海", "上海市"),
        ("深圳", "深圳市"),
        ("广州", "广州市"),
        ("南京", "南京市"),
        ("杭州", "杭州市"),
        ("苏州", "苏州市"),
        ("成都", "成都市"),
        ("武汉", "武汉市"),
        ("西安", "西安市"),
        ("重庆", "重庆市"),
        ("天津", "天津市"),
        ("珠海", "珠海市"),
        ("张江", "上海市"),
        ("蓝靛厂", "北京市"),
    ] {
        if s.contains(kw) {
            return city.to_string();
        }
    }
    String::new()
}

/// Parse a JD order-center delivery line like `<recipient><province><city><district><detail>`.
fn parse_jd_delivery_line(raw: &str) -> Option<SavedAddress> {
    let cleaned = raw.replace('\n', " ").trim().to_string();
    if cleaned.chars().count() < 8 {
        return None;
    }
    // Find earliest province/municipality marker to split recipient from full address
    let mut split_at: Option<usize> = None;
    for &prov in PROVINCE_PREFIXES {
        if let Some(idx) = cleaned.find(prov) {
            // Recipient prefix before province is at most ~24 bytes (~8 CJK chars)
            if idx <= 24 && split_at.is_none_or(|cur| idx < cur) {
                split_at = Some(idx);
            }
        }
    }
    let idx = split_at?;
    let contact = cleaned[..idx].trim().to_string();
    let address = cleaned[idx..].trim().to_string();
    if address.chars().count() < 6 {
        return None;
    }
    let city = extract_city_from_address(&address);
    Some(SavedAddress {
        address,
        city,
        contact,
        phone: String::new(),
        source: "jd".to_string(),
    })
}

fn diting_addr() -> String {
    env::var("DITING_URL")
        .ok()
        .map(|s| {
            s.trim()
                .trim_start_matches("http://")
                .trim_end_matches('/')
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DITING_ADDR_DEFAULT.to_string())
}

fn http_req(
    method: &str,
    path: &str,
    body: Option<&[u8]>,
    timeout_secs: u64,
) -> Result<(u16, Vec<u8>), String> {
    let addr = diting_addr();
    let mut stream =
        TcpStream::connect(&addr).map_err(|e| format!("无法连接本机谛听 ({addr}): {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(timeout_secs)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let b = body.unwrap_or(&[]);
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nAccept: application/json\r\n"
    );
    if body.is_some() {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            b.len()
        ));
    }
    req.push_str("\r\n");
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("发送失败: {e}"))?;
    if !b.is_empty() {
        stream
            .write_all(b)
            .map_err(|e| format!("写入请求体失败: {e}"))?;
    }
    stream.flush().map_err(|e| format!("刷新失败: {e}"))?;

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader
        .read_line(&mut status_line)
        .map_err(|e| format!("读取响应失败: {e}"))?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("无效 HTTP 响应: {}", status_line.trim()))?;

    let mut chunked = false;
    let mut content_len: Option<usize> = None;
    loop {
        let mut h = String::new();
        let n = reader
            .read_line(&mut h)
            .map_err(|e| format!("读取头失败: {e}"))?;
        if n == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vl = v.trim().to_ascii_lowercase();
            if kl == "transfer-encoding" && vl.contains("chunked") {
                chunked = true;
            } else if kl == "content-length" {
                content_len = vl.parse::<usize>().ok();
            }
        }
    }

    let mut out = Vec::new();
    if chunked {
        loop {
            let mut sz_line = String::new();
            if reader.read_line(&mut sz_line).unwrap_or(0) == 0 {
                break;
            }
            let hex = sz_line.trim().split(';').next().unwrap_or("").trim();
            let sz = usize::from_str_radix(hex, 16).unwrap_or(0);
            if sz == 0 {
                break;
            }
            let start = out.len();
            out.resize(start + sz, 0);
            reader
                .read_exact(&mut out[start..start + sz])
                .map_err(|e| format!("读取块失败: {e}"))?;
            let mut crlf = [0u8; 2];
            let _ = reader.read_exact(&mut crlf);
        }
    } else if let Some(len) = content_len {
        out.resize(len, 0);
        reader
            .read_exact(&mut out)
            .map_err(|e| format!("读取体失败: {e}"))?;
    } else {
        let _ = reader.read_to_end(&mut out);
    }
    Ok((status, out))
}

fn diting_get_json(path: &str, timeout_secs: u64) -> Result<Value, String> {
    let (status, bytes) = http_req("GET", path, None, timeout_secs)?;
    if !(200..300).contains(&status) {
        return Err(format!("GET {path} 返回 HTTP {status}"));
    }
    serde_json::from_slice(&bytes).map_err(|e| format!("JSON 解析失败: {e}"))
}

fn diting_post_json(path: &str, payload: &Value, timeout_secs: u64) -> Result<Value, String> {
    let raw = serde_json::to_vec(payload).map_err(|e| e.to_string())?;
    let (status, bytes) = http_req("POST", path, Some(&raw), timeout_secs)?;
    if !(200..300).contains(&status) {
        let clip = String::from_utf8_lossy(&bytes);
        return Err(format!(
            "POST {path} 返回 HTTP {status}: {}",
            clip.chars().take(120).collect::<String>()
        ));
    }
    serde_json::from_slice(&bytes).map_err(|e| format!("JSON 解析失败: {e}"))
}

fn diting_delete(path: &str) {
    let _ = http_req("DELETE", path, None, 10);
}

fn create_eleme_session(st: &AppState, wait_secs: u64) -> Result<String, String> {
    let mut payload = json!({
        "url": "https://h5.ele.me/minisite/",
        "account": ELEME_ACCOUNT,
        "mobile": true,
        "user_agent": MOBILE_UA,
        "locale": "zh-CN",
        "use_proxy": false,
        "wait_secs": wait_secs,
        "persistent": false
    });
    if st.latitude.abs() > 0.01 && st.longitude.abs() > 0.01 {
        payload["geolocation"] = json!({ "latitude": st.latitude, "longitude": st.longitude });
    }
    let resp = diting_post_json("/session/create", &payload, 35)?;
    resp.get("session_id")
        .or_else(|| resp.get("id"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| "创建饿了么谛听会话失败".into())
}

/// Parse Eleme H5 address list page text into `(city, current_poi, Vec<SavedAddress>)`.
fn parse_eleme_addresses_text(raw: &str) -> (String, String, Vec<SavedAddress>) {
    let lines: Vec<String> = raw
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let city = lines
        .iter()
        .find(|l| l.ends_with('市') && l.chars().count() <= 8)
        .cloned()
        .unwrap_or_default();

    let mut current_poi = String::new();
    let mut addresses = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        if line == "请输入收货地址" && i + 1 < lines.len() {
            let cand = &lines[i + 1];
            if cand != "删除" && cand != "编辑" && !cand.contains("收货地址") {
                current_poi = cand.clone();
            }
        }
        if line == "编辑" && i >= 1 && i + 2 < lines.len() {
            let addr = lines[i - 1].clone();
            let contact = lines[i + 1].clone();
            let phone = lines[i + 2].clone();
            if addr != "删除"
                && phone.chars().all(|c| c.is_ascii_digit() || c == '*')
                && phone.len() >= 7
            {
                let inferred_city = extract_city_from_address(&addr);
                addresses.push(SavedAddress {
                    address: addr,
                    city: inferred_city,
                    contact,
                    phone,
                    source: "eleme".to_string(),
                });
                i += 3;
                continue;
            }
        }
        i += 1;
    }
    (city, current_poi, addresses)
}

fn has_punish_challenge(net: &Value) -> bool {
    let Some(reqs) = net.get("requests").and_then(|v| v.as_array()) else {
        return false;
    };
    reqs.iter().any(|r| {
        let u = r.get("url").and_then(|v| v.as_str()).unwrap_or("");
        u.contains("_____tmd_____/punish") || u.contains("sufei-punish")
    })
}

fn active_city_and_address(st: &AppState) -> (String, String) {
    if let Some(a) = st.addresses.get(st.selected_idx) {
        let c = if !a.city.is_empty() {
            a.city.clone()
        } else {
            let inferred = extract_city_from_address(&a.address);
            if !inferred.is_empty() {
                inferred
            } else {
                st.city.clone()
            }
        };
        return (c, a.address.clone());
    }
    if !st.current_poi.is_empty() {
        return (st.city.clone(), st.current_poi.clone());
    }
    (
        st.city.clone(),
        "点击「收货地址」同步京东地址或手动添加".to_string(),
    )
}

fn cmd_status() -> Result<Value, String> {
    let sp = state_path();
    let st = load_state(&sp);
    let health = diting_get_json("/health", 5).ok();
    let accounts = diting_get_json("/accounts", 5).ok();
    let mut eleme_cookies = 0u64;
    let mut jd_cookies = 0u64;
    if let Some(arr) = accounts
        .as_ref()
        .and_then(|v| v.get("accounts"))
        .and_then(|v| v.as_array())
    {
        for a in arr {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let cnt = a.get("cookie_count").and_then(|v| v.as_u64()).unwrap_or(0);
            if name == ELEME_ACCOUNT {
                eleme_cookies = cnt;
            } else if name == JD_ACCOUNT {
                jd_cookies = cnt;
            }
        }
    }
    let (display_city, active_addr) = active_city_and_address(&st);

    Ok(json!({
        "ok": true,
        "diting_ready": health.is_some(),
        "diting_version": health.as_ref().and_then(|h| h.get("version")).and_then(|v| v.as_str()).unwrap_or(""),
        "eleme_linked": eleme_cookies >= 10,
        "eleme_cookies": eleme_cookies,
        "jd_linked": jd_cookies >= 10,
        "jd_cookies": jd_cookies,
        "city": display_city,
        "current_poi": st.current_poi,
        "active_address": active_addr,
        "selected_idx": st.selected_idx,
        "addresses": st.addresses,
        "last_live_url": st.last_live_url,
    }))
}

/// Sync real shipping addresses from the user's logged-in JD (`shop_jd`) order center,
/// placing the latest JD shipping address first as the active delivery address.
fn cmd_sync_jd() -> Result<Value, String> {
    let sp = state_path();
    let mut st = load_state(&sp);
    let resp = diting_post_json(
        "/session/create",
        &json!({
            "url": "https://order.jd.com/center/list.action",
            "account": JD_ACCOUNT,
            "use_proxy": false,
            "wait_secs": 4,
            "persistent": false
        }),
        35,
    )?;
    let sid = resp
        .get("session_id")
        .or_else(|| resp.get("id"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| "创建京东谛听会话失败".to_string())?;

    let ev = diting_post_json(
        &format!("/session/{sid}/eval"),
        &json!({
            "script": "(() => { if (location.href.includes('passport.jd.com')) return JSON.stringify({error:'京东未登录，请先在「智能购物」中扫码登录京东'}); const seen = new Set(); const raw = []; for (const el of document.querySelectorAll('[class*=\"deliveryInfo\"], [class*=\"deliveryTextGroup\"], [class*=\"consignee\"]')) { const t = (el.innerText || '').trim().replace(/\\s+/g, ' '); if (t.length >= 10 && t.length <= 160 && !seen.has(t)) { seen.add(t); raw.push(t); } } return JSON.stringify({href: location.href, raw: raw.slice(0, 12)}); })()",
            "timeout_ms": 12000
        }),
        20,
    );
    diting_delete(&format!("/session/{sid}"));

    let ev_val = ev?;
    let raw_str = ev_val.get("result").and_then(|v| v.as_str()).unwrap_or("{}");
    let parsed: Value = serde_json::from_str(raw_str).unwrap_or(Value::Null);
    if let Some(err) = parsed.get("error").and_then(|v| v.as_str()) {
        return Err(err.to_string());
    }

    let mut jd_addrs: Vec<SavedAddress> = Vec::new();
    if let Some(arr) = parsed.get("raw").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(s) = item.as_str() {
                if let Some(a) = parse_jd_delivery_line(s) {
                    if !jd_addrs.iter().any(|x| x.address == a.address) {
                        jd_addrs.push(a);
                    }
                }
            }
        }
    }
    if jd_addrs.is_empty() {
        return Err("未在京东订单中心读到收货地址，请确认「智能购物」已登录京东或手动填写地址".into());
    }

    // Place JD addresses first, keep custom addresses, and retain Eleme addresses below
    let mut merged = jd_addrs.clone();
    for old in &st.addresses {
        if old.source != "jd" && !merged.iter().any(|x| x.address == old.address) {
            merged.push(old.clone());
        }
    }
    st.addresses = merged;
    st.selected_idx = 0;
    if !jd_addrs[0].city.is_empty() {
        st.city = jd_addrs[0].city.clone();
    }
    st.current_poi.clear();
    save_state(&sp, &st);

    Ok(json!({
        "ok": true,
        "synced_jd_count": jd_addrs.len(),
        "city": st.city,
        "active_address": jd_addrs[0].address,
        "selected_idx": st.selected_idx,
        "addresses": st.addresses,
    }))
}

fn cmd_add_address() -> Result<Value, String> {
    let mut input = String::new();
    let _ = io::stdin().read_to_string(&mut input);
    let body: Value = serde_json::from_str(input.trim())
        .map_err(|_| "请输入合法的地址 JSON".to_string())?;
    let address = body
        .get("address")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if address.chars().count() < 4 {
        return Err("详细收货地址至少 4 个字".into());
    }
    let mut city = body
        .get("city")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if city.is_empty() {
        city = extract_city_from_address(&address);
    }
    let contact = body
        .get("contact")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let phone = body
        .get("phone")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    let sp = state_path();
    let mut st = load_state(&sp);
    let entry = SavedAddress {
        address: address.clone(),
        city: city.clone(),
        contact,
        phone,
        source: "custom".to_string(),
    };
    st.addresses.retain(|a| a.address != entry.address);
    st.addresses.insert(0, entry);
    st.selected_idx = 0;
    if !city.is_empty() {
        st.city = city.clone();
    }
    save_state(&sp, &st);

    Ok(json!({
        "ok": true,
        "city": st.city,
        "active_address": address,
        "selected_idx": 0,
        "addresses": st.addresses,
    }))
}

fn cmd_addresses() -> Result<Value, String> {
    let sp = state_path();
    let mut st = load_state(&sp);
    let sid = create_eleme_session(&st, 4)?;
    let res = diting_post_json(
        &format!("/session/{sid}/eval"),
        &json!({
            "script": "(async () => { const el = Array.from(document.querySelectorAll('*')).find(e => e.children.length === 0 && ((e.innerText||'').includes('正在获取定位') || (e.innerText||'').includes('请选择'))); if (el) { el.click(); await new Promise(r => setTimeout(r, 2800)); } return JSON.stringify({href: location.href, text: (document.body && document.body.innerText) || ''}); })()",
            "timeout_ms": 12000
        }),
        20,
    );
    diting_delete(&format!("/session/{sid}"));

    let ev = res?;
    let raw_str = ev.get("result").and_then(|v| v.as_str()).unwrap_or("{}");
    let parsed: Value = serde_json::from_str(raw_str).unwrap_or(Value::Null);
    let text = parsed.get("text").and_then(|v| v.as_str()).unwrap_or("");
    let (city, current_poi, eleme_addrs) = parse_eleme_addresses_text(text);

    // Keep user-pinned JD & custom addresses at the top; refresh Eleme addresses below
    let pinned: Vec<SavedAddress> = st
        .addresses
        .iter()
        .filter(|a| a.source == "jd" || a.source == "custom")
        .cloned()
        .collect();
    let had_pinned = !pinned.is_empty();

    let mut merged = pinned;
    for a in eleme_addrs {
        if !merged.iter().any(|x| x.address == a.address) {
            merged.push(a);
        }
    }
    if !merged.is_empty() {
        st.addresses = merged;
        if st.selected_idx >= st.addresses.len() {
            st.selected_idx = 0;
        }
    }
    if !had_pinned {
        if !city.is_empty() {
            st.city = city;
        }
        if !current_poi.is_empty() {
            st.current_poi = current_poi;
        }
    }
    save_state(&sp, &st);

    let (display_city, active_addr) = active_city_and_address(&st);
    Ok(json!({
        "ok": true,
        "city": display_city,
        "active_address": active_addr,
        "selected_idx": st.selected_idx,
        "count": st.addresses.len(),
        "addresses": st.addresses,
    }))
}

fn cmd_select_address(idx_str: &str) -> Result<Value, String> {
    let sp = state_path();
    let mut st = load_state(&sp);
    let idx = idx_str
        .trim()
        .parse::<usize>()
        .map_err(|_| "无效的地址序号".to_string())?;
    if idx >= st.addresses.len() {
        return Err("地址序号超出范围，请先同步或添加地址".into());
    }
    st.selected_idx = idx;
    let c = if !st.addresses[idx].city.is_empty() {
        st.addresses[idx].city.clone()
    } else {
        extract_city_from_address(&st.addresses[idx].address)
    };
    if !c.is_empty() {
        st.city = c;
    }
    save_state(&sp, &st);
    let (display_city, active_addr) = active_city_and_address(&st);
    Ok(json!({
        "ok": true,
        "selected_idx": idx,
        "city": display_city,
        "active_address": active_addr,
    }))
}

fn cmd_stores(keyword: &str) -> Result<Value, String> {
    let sp = state_path();
    let mut st = load_state(&sp);
    let sid = create_eleme_session(&st, 5)?;

    let ev = diting_post_json(
        &format!("/session/{sid}/eval"),
        &json!({
            "script": "(async () => { await new Promise(r => setTimeout(r, 1500)); const text = (document.body && document.body.innerText) || ''; const cards = Array.from(document.querySelectorAll('a, div')).filter(e => { const t = (e.innerText || '').trim(); return t.length > 15 && t.length < 180 && (t.includes('起送') || t.includes('月售') || t.includes('分钟')); }).map(e => e.innerText.trim().replace(/\\n+/g, ' · ')).slice(0, 15); return JSON.stringify({href: location.href, text: text.slice(0, 800), cards}); })()",
            "timeout_ms": 12000
        }),
        20,
    );
    let net = diting_get_json(&format!("/session/{sid}/network"), 10).unwrap_or(Value::Null);
    let challenge = has_punish_challenge(&net);

    let mut stores: Vec<String> = Vec::new();
    if let Ok(v) = &ev {
        let raw = v.get("result").and_then(|x| x.as_str()).unwrap_or("{}");
        if let Ok(p) = serde_json::from_str::<Value>(raw) {
            if let Some(arr) = p.get("cards").and_then(|x| x.as_array()) {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        if keyword.trim().is_empty() || s.contains(keyword.trim()) {
                            stores.push(s.to_string());
                        }
                    }
                }
            }
        }
    }

    if challenge && stores.is_empty() {
        let live_url = format!("http://{}/live?session={sid}", diting_addr());
        st.last_live_url = live_url.clone();
        save_state(&sp, &st);
        return Ok(json!({
            "ok": true,
            "challenge": true,
            "session_id": sid,
            "live_url": live_url,
            "keyword": keyword.trim(),
            "stores": [],
            "hint": "饿了么商家列表触发阿里 sufeiPunish 滑块验证（已在 docs/DITING-NEXT-REQUIREMENTS.md 登记 P0-5 引擎修复需求）；你也可以在局域网浏览器打开 /live 查看实时验证框。"
        }));
    }

    diting_delete(&format!("/session/{sid}"));
    Ok(json!({
        "ok": true,
        "challenge": false,
        "keyword": keyword.trim(),
        "stores": stores,
    }))
}

fn cmd_orders() -> Result<Value, String> {
    let sp = state_path();
    let st = load_state(&sp);
    let sid = create_eleme_session(&st, 4)?;
    let res = diting_post_json(
        &format!("/session/{sid}/eval"),
        &json!({
            "script": "(async () => { const tab = Array.from(document.querySelectorAll('*')).find(e => e.children.length === 0 && (e.innerText || '').trim() === '订单'); if (tab) { tab.click(); await new Promise(r => setTimeout(r, 2500)); } return JSON.stringify({href: location.href, text: (document.body && document.body.innerText || '').slice(0, 1000)}); })()",
            "timeout_ms": 12000
        }),
        20,
    );
    diting_delete(&format!("/session/{sid}"));
    let ev = res?;
    let raw = ev.get("result").and_then(|x| x.as_str()).unwrap_or("{}");
    let parsed: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    Ok(json!({
        "ok": true,
        "href": parsed.get("href").and_then(|v| v.as_str()).unwrap_or(""),
        "text": parsed.get("text").and_then(|v| v.as_str()).unwrap_or(""),
    }))
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("status");
    let result = match cmd {
        "status" => cmd_status(),
        "sync-jd" => cmd_sync_jd(),
        "addresses" => cmd_addresses(),
        "add-address" => cmd_add_address(),
        "select-address" => cmd_select_address(args.get(1).map(String::as_str).unwrap_or("")),
        "stores" => cmd_stores(args.get(1).map(String::as_str).unwrap_or("")),
        "orders" => cmd_orders(),
        other => Err(format!("未知命令：{other}")),
    };
    match result {
        Ok(v) => println!("{v}"),
        Err(e) => {
            println!("{}", json!({ "ok": false, "error": e }));
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jd_and_eleme_addresses_without_city_mismatch() {
        let jd = parse_jd_delivery_line("张测试江苏南京市建邺区示范街道示例花园9号楼101").unwrap();
        assert_eq!(jd.contact, "张测试");
        assert_eq!(jd.city, "南京市");
        assert_eq!(jd.source, "jd");
        assert_eq!(jd.address, "江苏南京市建邺区示范街道示例花园9号楼101");

        assert_eq!(extract_city_from_address("深圳南山区科技园A座"), "深圳市");
        assert_eq!(extract_city_from_address("江苏南京市建邺区奥体大街1号"), "南京市");
        assert_eq!(extract_city_from_address("上海浦东张江高科示范路8号"), "上海市");

        let sample = "南京市\n请输入收货地址\n奥体中心东门\n删除\n深圳南山区示例园区1栋 A1-101\n编辑\n张测试 (先生)\n13800138000\n";
        let (_city, _poi, addrs) = parse_eleme_addresses_text(sample);
        assert_eq!(addrs.len(), 1);
        assert_eq!(addrs[0].city, "深圳市");
        assert_eq!(addrs[0].source, "eleme");

        let net_punish = json!({"requests": [{"url": "https://waimai-guide.ele.me//h5/mtop.alsc.eleme.miniapp.homepagev1/1.0/5.0/_____tmd_____/punish?x5secdata=abc"}]});
        let net_clean = json!({"requests": [{"url": "https://waimai-guide.ele.me/h5/mtop.alsc.personal.address.query/1.0/"}]});
        assert!(has_punish_challenge(&net_punish));
        assert!(!has_punish_challenge(&net_clean));
    }
}
