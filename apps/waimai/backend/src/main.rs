//! Standalone pure-Rust `baize.app.v1` hybrid backend for `waimai` (外卖助手).
//!
//! Talks strictly over loopback HTTP/1.1 to Pixel 5's on-device `diting` (`127.0.0.1:8089`).
//! Persists isolated app state in `$BAIZE_APP_DATA/state.json` (zero OS coupling, zero secrets
//! leaked from parent environment).
//!
//! Commands:
//!   waimai-cli status
//!   waimai-cli addresses
//!   waimai-cli select-address <index>
//!   waimai-cli stores [keyword]
//!   waimai-cli orders

use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const DITING_ADDR_DEFAULT: &str = "127.0.0.1:8089";
const ELEME_ACCOUNT: &str = "waimai_eleme";
const MOBILE_UA: &str = "Mozilla/5.0 (Linux; Android 13; Pixel 5) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SavedAddress {
    address: String,
    contact: String,
    phone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AppState {
    city: String,
    current_poi: String,
    latitude: f64,
    longitude: f64,
    selected_idx: usize,
    addresses: Vec<SavedAddress>,
    last_live_url: String,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            city: "南京市".into(),
            current_poi: String::new(),
            latitude: 31.999969,
            longitude: 118.736212,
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

fn http_req(method: &str, path: &str, body: Option<&[u8]>, timeout_secs: u64) -> Result<(u16, Vec<u8>), String> {
    let addr = diting_addr();
    let mut stream = TcpStream::connect(&addr)
        .map_err(|e| format!("无法连接本机谛听 ({addr}): {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(timeout_secs)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let b = body.unwrap_or(&[]);
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nAccept: application/json\r\n");
    if body.is_some() {
        req.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", b.len()));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).map_err(|e| format!("发送失败: {e}"))?;
    if !b.is_empty() {
        stream.write_all(b).map_err(|e| format!("写入请求体失败: {e}"))?;
    }
    stream.flush().map_err(|e| format!("刷新失败: {e}"))?;

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line).map_err(|e| format!("读取响应失败: {e}"))?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("无效 HTTP 响应: {}", status_line.trim()))?;

    let mut chunked = false;
    let mut content_len: Option<usize> = None;
    loop {
        let mut h = String::new();
        let n = reader.read_line(&mut h).map_err(|e| format!("读取头失败: {e}"))?;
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
            reader.read_exact(&mut out[start..start + sz]).map_err(|e| format!("读取块失败: {e}"))?;
            let mut crlf = [0u8; 2];
            let _ = reader.read_exact(&mut crlf);
        }
    } else if let Some(len) = content_len {
        out.resize(len, 0);
        reader.read_exact(&mut out).map_err(|e| format!("读取体失败: {e}"))?;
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
        return Err(format!("POST {path} 返回 HTTP {status}: {}", clip.chars().take(120).collect::<String>()));
    }
    serde_json::from_slice(&bytes).map_err(|e| format!("JSON 解析失败: {e}"))
}

fn diting_delete(path: &str) {
    let _ = http_req("DELETE", path, None, 10);
}

fn create_eleme_session(st: &AppState, wait_secs: u64) -> Result<String, String> {
    let resp = diting_post_json(
        "/session/create",
        &json!({
            "url": "https://h5.ele.me/minisite/",
            "account": ELEME_ACCOUNT,
            "mobile": true,
            "user_agent": MOBILE_UA,
            "locale": "zh-CN",
            "geolocation": { "latitude": st.latitude, "longitude": st.longitude },
            "use_proxy": false,
            "wait_secs": wait_secs,
            "persistent": false
        }),
        35,
    )?;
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
        .unwrap_or_else(|| "南京市".into());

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
        // Pattern: <address line> / "编辑" / <contact> / <11-digit phone>
        if line == "编辑" && i >= 1 && i + 2 < lines.len() {
            let addr = lines[i - 1].clone();
            let contact = lines[i + 1].clone();
            let phone = lines[i + 2].clone();
            if addr != "删除" && phone.chars().all(|c| c.is_ascii_digit() || c == '*') && phone.len() >= 7 {
                addresses.push(SavedAddress {
                    address: addr,
                    contact,
                    phone,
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
            } else if name == "shop_jd" {
                jd_cookies = cnt;
            }
        }
    }
    let active_addr = st
        .addresses
        .get(st.selected_idx)
        .map(|a| a.address.clone())
        .or_else(|| {
            if st.current_poi.is_empty() {
                None
            } else {
                Some(st.current_poi.clone())
            }
        })
        .unwrap_or_else(|| "南京市建邺区（点击同步收货地址）".into());

    Ok(json!({
        "ok": true,
        "diting_ready": health.is_some(),
        "diting_version": health.as_ref().and_then(|h| h.get("version")).and_then(|v| v.as_str()).unwrap_or(""),
        "eleme_linked": eleme_cookies >= 10,
        "eleme_cookies": eleme_cookies,
        "jd_linked": jd_cookies >= 10,
        "city": st.city,
        "current_poi": st.current_poi,
        "active_address": active_addr,
        "selected_idx": st.selected_idx,
        "addresses": st.addresses,
        "last_live_url": st.last_live_url,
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
    let (city, current_poi, addresses) = parse_eleme_addresses_text(text);

    if !city.is_empty() {
        st.city = city.clone();
    }
    if !current_poi.is_empty() {
        st.current_poi = current_poi.clone();
    }
    if !addresses.is_empty() {
        st.addresses = addresses.clone();
        if st.selected_idx >= st.addresses.len() {
            st.selected_idx = 0;
        }
    }
    save_state(&sp, &st);

    Ok(json!({
        "ok": true,
        "city": st.city,
        "current_poi": st.current_poi,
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
        return Err("地址序号超出范围，请先同步地址".into());
    }
    st.selected_idx = idx;
    save_state(&sp, &st);
    Ok(json!({
        "ok": true,
        "selected_idx": idx,
        "active_address": st.addresses[idx].address,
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
        // Leave session alive briefly for human /live takeover when user wants to inspect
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
        "addresses" => cmd_addresses(),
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
    fn parses_real_eleme_address_page_text_and_detects_punish() {
        let sample = "南京市\n请输入收货地址\n奥体中心东门\n删除\n建邺区示例园区1栋 A1-101\n编辑\n张测试 (先生)\n13800138000\n删除\n鼓楼区示范大厦 B座202\n编辑\n张 (先生)\n13800138000\n查看更多地址\n";
        let (city, poi, addrs) = parse_eleme_addresses_text(sample);
        assert_eq!(city, "南京市");
        assert_eq!(poi, "奥体中心东门");
        assert_eq!(addrs.len(), 2);
        assert_eq!(addrs[0].address, "建邺区示例园区1栋 A1-101");
        assert_eq!(addrs[0].contact, "张测试 (先生)");
        assert_eq!(addrs[1].address, "鼓楼区示范大厦 B座202");

        let net_punish = json!({"requests": [{"url": "https://waimai-guide.ele.me//h5/mtop.alsc.eleme.miniapp.homepagev1/1.0/5.0/_____tmd_____/punish?x5secdata=abc"}]});
        let net_clean = json!({"requests": [{"url": "https://waimai-guide.ele.me/h5/mtop.alsc.personal.address.query/1.0/"}]});
        assert!(has_punish_challenge(&net_punish));
        assert!(!has_punish_challenge(&net_clean));
    }
}
