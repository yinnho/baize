//! Standalone pure-Rust `baize.app.v1` hybrid backend for `waimai` (外卖助手).
//!
//! Talks strictly over loopback HTTP/1.1 & RFC 6455 WebSocket to on-device `diting`
//! (`127.0.0.1:8089`). Persists isolated app state in `$BAIZE_APP_DATA/state.json`
//! (zero OS coupling, zero secrets leaked from parent environment, zero hardcoded personal data).
//!
//! Commands:
//!   waimai-cli status
//!   waimai-cli sync-jd
//!   waimai-cli addresses                (sync Eleme saved addresses without overriding JD/custom)
//!   waimai-cli add-address              (reads JSON {city,address,contact,phone} from stdin)
//!   waimai-cli select-address <index>
//!   waimai-cli stores [keyword]
//!   waimai-cli challenge-frame <sid> [keyword]
//!   waimai-cli challenge-touch <sid> [keyword]  (stdin JSON {kind:"drag"|"tap",points:[{x,y,dt_ms}]})
//!   waimai-cli challenge-close <sid>
//!   waimai-cli orders

use std::env;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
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
    #[serde(default)]
    active_challenge_sid: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TouchPoint {
    x: f64,
    y: f64,
    #[serde(default)]
    dt_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TouchReplayReq {
    #[serde(default = "default_drag_kind")]
    kind: String, // "drag" | "tap"
    #[serde(default)]
    points: Vec<TouchPoint>,
}

fn default_drag_kind() -> String {
    "drag".to_string()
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
    if let Some(pos) = s.find('市') {
        let before = &s[..pos];
        let mut start_byte = 0usize;
        for marker in [
            "省", "自治区", "江苏", "浙江", "广东", "福建", "山东", "河南", "河北", "湖北",
            "湖南", "四川", "安徽", "江西", "山西", "陕西", "辽宁", "吉林", "黑龙江", "广西",
            "海南", "贵州", "云南", "甘肃", "青海",
        ] {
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

/// Approximate city center coordinates for geolocation/timezone hint when no explicit lat/lon is stored.
fn default_coords_for_city(city: &str) -> Option<(f64, f64)> {
    for (kw, lat, lon) in [
        ("南京", 32.0603, 118.7969),
        ("北京", 39.9042, 116.4074),
        ("上海", 31.2304, 121.4737),
        ("深圳", 22.5431, 114.0579),
        ("广州", 23.1291, 113.2644),
        ("杭州", 30.2741, 120.1551),
        ("苏州", 31.2989, 120.5853),
        ("成都", 30.5728, 104.0668),
        ("武汉", 30.5928, 114.3055),
        ("西安", 34.3416, 108.9398),
        ("重庆", 29.5630, 106.5516),
        ("天津", 39.0842, 117.2009),
        ("珠海", 22.2710, 113.5767),
    ] {
        if city.contains(kw) {
            return Some((lat, lon));
        }
    }
    None
}

/// Parse a JD order-center delivery line like `<recipient><province><city><district><detail>`.
fn parse_jd_delivery_line(raw: &str) -> Option<SavedAddress> {
    let cleaned = raw.replace('\n', " ").trim().to_string();
    if cleaned.chars().count() < 8 {
        return None;
    }
    let mut split_at: Option<usize> = None;
    for &prov in PROVINCE_PREFIXES {
        if let Some(idx) = cleaned.find(prov) {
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

fn is_valid_session_id(sid: &str) -> bool {
    !sid.is_empty()
        && sid.len() <= 64
        && sid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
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

/// Encode an RFC 6455 client-masked WebSocket frame (`opcode = 0x1` text, `0x8` close).
fn build_ws_client_frame(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let len = payload.len();
    let mut frame = Vec::with_capacity(len + 14);
    frame.push(0x80 | (opcode & 0x0f));
    if len < 126 {
        frame.push(0x80 | (len as u8));
    } else if len <= 65535 {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(len as u64).to_be_bytes());
    }
    frame.extend_from_slice(&mask);
    for (i, &b) in payload.iter().enumerate() {
        frame.push(b ^ mask[i & 3]);
    }
    frame
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Sanitize user-recorded finger trajectory and subdivide large sparse jumps (>36 CSS px)
/// so cross-origin slider handlers receive continuous touch motion while preserving human timing.
fn prepare_touch_trajectory(points: &[TouchPoint]) -> Result<Vec<TouchPoint>, String> {
    if points.is_empty() {
        return Err("触摸轨迹为空".into());
    }
    let mut clean: Vec<TouchPoint> = Vec::with_capacity(points.len());
    for p in points.iter().take(240) {
        if !p.x.is_finite() || !p.y.is_finite() {
            return Err("触摸坐标包含无效数值".into());
        }
        clean.push(TouchPoint {
            x: (p.x.clamp(0.0, 2000.0) * 10.0).round() / 10.0,
            y: (p.y.clamp(0.0, 2000.0) * 10.0).round() / 10.0,
            dt_ms: p.dt_ms.min(250),
        });
    }
    if clean.len() == 1 {
        return Ok(clean);
    }

    let mut dense: Vec<TouchPoint> = Vec::with_capacity(clean.len() + 16);
    dense.push(clean[0].clone());
    for p in &clean[1..] {
        let prev = dense.last().unwrap().clone();
        let dx = p.x - prev.x;
        let dy = p.y - prev.y;
        let dist = (dx * dx + dy * dy).sqrt();
        if dist > 36.0 {
            let steps = ((dist / 22.0).ceil() as usize).clamp(2, 12);
            let seg_dt = p.dt_ms.clamp(12, 180);
            let step_dt = (seg_dt / steps as u64).max(8);
            for s in 1..=steps {
                let t = s as f64 / steps as f64;
                dense.push(TouchPoint {
                    x: ((prev.x + dx * t) * 10.0).round() / 10.0,
                    y: ((prev.y + dy * t) * 10.0).round() / 10.0,
                    dt_ms: step_dt,
                });
            }
        } else {
            dense.push(TouchPoint {
                x: p.x,
                y: p.y,
                dt_ms: p.dt_ms.clamp(8, 65),
            });
        }
    }
    Ok(dense)
}

/// Replay real human `TouchEvent`s over `diting`'s native `/session/{sid}/live/ws` socket
/// so cross-origin challenge iframes receive authentic TouchEvent + PointerEvent sequences.
fn diting_ws_touch_replay(sid: &str, req: &TouchReplayReq) -> Result<usize, String> {
    if !is_valid_session_id(sid) {
        return Err("无效的会话 ID".into());
    }
    let pts = prepare_touch_trajectory(&req.points)?;
    let addr = diting_addr();
    let mut stream =
        TcpStream::connect(&addr).map_err(|e| format!("连接谛听 WS 失败 ({addr}): {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(1);
    let key_bytes = nanos.to_le_bytes();
    let ws_key = base64_encode(&key_bytes);

    let handshake = format!(
        "GET /session/{sid}/live/ws HTTP/1.1\r\n\
         Host: {addr}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: {ws_key}\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );
    stream
        .write_all(handshake.as_bytes())
        .map_err(|e| format!("发送 WS 握手失败: {e}"))?;
    stream.flush().map_err(|e| format!("刷新 WS 握手失败: {e}"))?;

    // Read HTTP 101 response headers
    let mut header_buf = Vec::with_capacity(512);
    let mut byte = [0u8; 1];
    while header_buf.len() < 8192 {
        stream
            .read_exact(&mut byte)
            .map_err(|e| format!("读取 WS 握手失败: {e}"))?;
        header_buf.push(byte[0]);
        if header_buf.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let head_str = String::from_utf8_lossy(&header_buf);
    let first_line = head_str.lines().next().unwrap_or("");
    if !first_line.contains("101") {
        return Err(format!("谛听 WS 握手失败（会话可能已过期）：{first_line}"));
    }

    // Drain server frames non-blockingly between sends so TCP receive buffer never fills
    let _ = stream.set_nonblocking(true);
    let mut drain_buf = [0u8; 4096];
    let drain = |s: &mut TcpStream, buf: &mut [u8]| {
        for _ in 0..8 {
            match s.read(buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    };

    let mut mask_state = (nanos as u32) ^ 0x5a3c_91e7;
    let mut next_mask = || -> [u8; 4] {
        mask_state = mask_state.wrapping_mul(1664525).wrapping_add(1013904223);
        mask_state.to_le_bytes()
    };

    let mut send_touch = |phase: &str, x: f64, y: f64| -> Result<(), String> {
        drain(&mut stream, &mut drain_buf);
        let msg = format!(
            "{{\"op\":\"touch\",\"phase\":\"{phase}\",\"x\":{x:.1},\"y\":{y:.1}}}"
        );
        let frame = build_ws_client_frame(0x1, msg.as_bytes(), next_mask());
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
        stream
            .write_all(&frame)
            .map_err(|e| format!("发送触摸帧失败 ({phase}): {e}"))?;
        let _ = stream.flush();
        let _ = stream.set_nonblocking(true);
        Ok(())
    };

    let is_tap = req.kind == "tap" || pts.len() == 1;
    let mut sent = 0usize;
    let start_t = Instant::now();

    if is_tap {
        let p = &pts[0];
        send_touch("down", p.x, p.y)?;
        sent += 1;
        thread::sleep(Duration::from_millis(45));
        send_touch("up", p.x, p.y)?;
        sent += 1;
    } else {
        let first = &pts[0];
        send_touch("down", first.x, first.y)?;
        sent += 1;
        thread::sleep(Duration::from_millis(26));

        for p in &pts[1..] {
            if start_t.elapsed() < Duration::from_millis(2800) {
                let wait_ms = p.dt_ms.clamp(8, 60);
                thread::sleep(Duration::from_millis(wait_ms));
            } else {
                thread::sleep(Duration::from_millis(4));
            }
            send_touch("move", p.x, p.y)?;
            sent += 1;
        }
        let last = pts.last().unwrap();
        thread::sleep(Duration::from_millis(32));
        send_touch("up", last.x, last.y)?;
        sent += 1;
    }

    thread::sleep(Duration::from_millis(120));
    drain(&mut stream, &mut drain_buf);
    let close_frame = build_ws_client_frame(0x8, &[], next_mask());
    let _ = stream.set_nonblocking(false);
    let _ = stream.write_all(&close_frame);
    let _ = stream.flush();
    Ok(sent)
}

fn resolved_coords(st: &AppState) -> Option<(f64, f64)> {
    let (display_city, _) = active_city_and_address(st);
    if st.latitude.abs() > 0.01 && st.longitude.abs() > 0.01 {
        Some((st.latitude, st.longitude))
    } else {
        default_coords_for_city(&display_city)
    }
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
    if let Some((lat, lon)) = resolved_coords(st) {
        payload["geolocation"] = json!({ "latitude": lat, "longitude": lon });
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

fn session_needs_human(sid: &str) -> bool {
    diting_get_json(&format!("/session/{sid}/challenges"), 8)
        .ok()
        .and_then(|v| v.get("needs_human").and_then(|b| b.as_bool()))
        .unwrap_or(false)
}

/// Format raw multi-line Eleme card text (which often duplicates tags in MorJS) into a crisp display object.
fn format_eleme_store_card(raw: &str) -> Option<Value> {
    let mut lines: Vec<String> = Vec::new();
    for line in raw.lines() {
        let s = line.trim();
        if s.is_empty() {
            continue;
        }
        // Merge standalone "分" onto preceding numeric rating (e.g. "4.9" + "分" -> "4.9分")
        if s == "分" {
            if let Some(prev) = lines.last_mut() {
                if !prev.ends_with('分') && prev.chars().all(|c| c.is_ascii_digit() || c == '.') {
                    prev.push('分');
                    continue;
                }
            }
        }
        if !lines.iter().any(|x| x == s) {
            lines.push(s.to_string());
        }
    }
    if lines.len() < 2 {
        return None;
    }
    let name = lines[0].clone();
    if name.chars().count() < 2
        || name.contains("为你推荐")
        || name.contains("正在获取定位")
        || name.contains("美食果蔬医药")
    {
        return None;
    }

    let mut rating = String::new();
    let mut sales = String::new();
    let mut delivery: Vec<String> = Vec::new();
    let mut tags: Vec<String> = Vec::new();

    for l in &lines[1..] {
        if rating.is_empty()
            && l.ends_with('分')
            && l.len() <= 8
            && l.chars().next().is_some_and(|c| c.is_ascii_digit())
        {
            rating = l.clone();
        } else if sales.is_empty() && l.contains("月售") {
            sales = l.clone();
        } else if l.contains("起送")
            || l.contains("配送")
            || l.contains("免配送")
            || (l.contains("分钟") && (l.contains("km") || l.contains("m")))
        {
            if delivery.len() < 4 {
                delivery.push(l.clone());
            }
        } else if tags.len() < 3 && l.chars().count() <= 24 {
            tags.push(l.clone());
        }
    }

    let mut summary = name.clone();
    if !rating.is_empty() {
        summary.push_str(&format!(" · {rating}"));
    }
    if !sales.is_empty() {
        summary.push_str(&format!(" · {sales}"));
    }
    if !delivery.is_empty() {
        summary.push_str(&format!(" · {}", delivery.join(" · ")));
    }

    Some(json!({
        "name": name,
        "rating": rating,
        "sales": sales,
        "delivery": delivery.join(" · "),
        "tags": tags,
        "summary": summary,
    }))
}

fn is_hard_denied_punish_url(url: &str) -> bool {
    (url.contains("_____tmd_____/punish") || url.contains("sufei-punish"))
        && url.contains("x5step=2")
}

fn keyword_synonyms(kw: &str) -> Vec<&'static str> {
    let k = kw.trim();
    if k.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<&'static str> = Vec::new();
    for (trigger, syns) in [
        ("汉堡", &["汉堡", "肯德基", "麦当劳", "塔斯汀", "华莱士", "汉堡王", "炸鸡", "宅急送", "麦乐送"][..]),
        ("快餐", &["快餐", "肯德基", "麦当劳", "盖浇饭", "饭盒", "便当", "煲仔", "米饭", "鸡排"][..]),
        ("简餐", &["简餐", "盖浇饭", "饭盒", "盖饭", "粉丝汤", "鸭血", "面馆", "米线", "麻辣烫", "饺子", "家常菜", "粥", "炒菜"][..]),
        ("粉面", &["粉丝", "鸭血", "面", "粉", "米线", "螺蛳粉", "馄饨", "饺子"][..]),
        ("咖啡", &["咖啡", "瑞幸", "库迪", "星巴克", "Manner", "manner", "幸运咖", "拿铁", "美式"][..]),
        ("奶茶", &["奶茶", "茶", "蜜雪", "霸王茶姬", "喜茶", "奈雪", "一点点", "古茗", "茶百道", "沪上阿姨", "书亦", "益禾堂", "茶颜"][..]),
        ("超市", &["超市", "便利店", "盒马", "永辉", "沃尔玛", "大润发", "山姆", "百佳", "百货"][..]),
        ("生鲜", &["生鲜", "鲜生", "盒马", "超市", "水果", "买菜", "蔬", "便利店"][..]),
        ("水果", &["水果", "鲜果", "果切", "百果园", "鲜丰", "板栗", "炒货", "零食"][..]),
        ("零食", &["零食", "炒货", "板栗", "薛记", "便利店", "坚果", "甜品", "烘焙", "蛋糕"][..]),
    ] {
        if k.contains(trigger) || trigger.contains(k) {
            out.extend_from_slice(syns);
        }
    }
    out
}

fn store_matches_keyword(card: &Value, kw: &str) -> bool {
    let k = kw.trim();
    if k.is_empty() {
        return true;
    }
    let name = card.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let summary = card.get("summary").and_then(|v| v.as_str()).unwrap_or("");
    let tags = card
        .get("tags")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    let hay = format!("{name} {summary} {tags}");
    let hay_low = hay.to_ascii_lowercase();
    for token in k.split(|c: char| c.is_whitespace() || c == '/' || c == '、' || c == ',') {
        let t = token.trim();
        if t.is_empty() {
            continue;
        }
        if hay.contains(t) || hay_low.contains(&t.to_ascii_lowercase()) {
            return true;
        }
        for syn in keyword_synonyms(t) {
            if hay.contains(syn) || hay_low.contains(&syn.to_ascii_lowercase()) {
                return true;
            }
        }
    }
    false
}

/// Poll Eleme `minisite` DOM and scroll `.mor-comp-page-content` to harvest up to 35 nearby stores,
/// while detecting punish slider or `x5step=2` hard-deny overlays immediately.
/// Returns `(stores, has_punish, is_hard_denied)`.
fn extract_eleme_stores_and_gate(
    sid: &str,
    max_polls: usize,
    poll_ms: u64,
    scroll_pages: usize,
) -> (Vec<Value>, bool, bool) {
    let script = format!(
        r#"(async () => {{
  const readGate = () => {{
    const ifrs = Array.from(document.querySelectorAll('iframe')).map(f => f.src || '');
    const punishIfr = ifrs.find(s => s.includes('punish') || s.includes('_____tmd_____')) || '';
    const baxia = !!document.querySelector('.baxia-dialog, #baxia-dialog-content');
    const bodyTxt = (document.body && document.body.innerText) || '';
    const denied = punishIfr.includes('x5step=2') || bodyTxt.includes('亲，访问被拒绝');
    return {{ punish: !!punishIfr || baxia || denied, denied }};
  }};
  const grabCards = () => {{
    const raw = [];
    for (const el of document.querySelectorAll('.card-takeaway-big, div, section, li, a, article, tiga-view')) {{
      const t = (el.innerText || '').trim();
      if (t.length < 18 || t.length > 900) continue;
      if (t.includes('美食果蔬医药') || t.includes('为你推荐附近的商家') || t.includes('正在获取定位')) continue;
      if (!(t.includes('起送') && t.includes('月售'))) continue;
      const childHas = Array.from(el.children).some(c => {{
        const ct = (c.innerText || '');
        return ct.includes('起送') && ct.includes('月售');
      }});
      if (!childHas) raw.push(t);
    }}
    return raw;
  }};
  let g = readGate();
  let raw = grabCards();
  for (let i = 0; i < {max_polls}; i++) {{
    if (g.punish || raw.length > 0) break;
    await new Promise(r => setTimeout(r, {poll_ms}));
    g = readGate();
    raw = grabCards();
  }}
  if (!g.punish && raw.length > 0 && {scroll_pages} > 0) {{
    let prevCnt = raw.length;
    for (let s = 0; s < {scroll_pages}; s++) {{
      const scrollers = Array.from(document.querySelectorAll('.mor-comp-page-content, *')).filter(
        e => e.scrollHeight > e.clientHeight + 100
      );
      if (scrollers.length === 0) break;
      for (const sc of scrollers) {{
        sc.scrollTop = sc.scrollHeight;
        sc.dispatchEvent(new Event('scroll', {{ bubbles: true }}));
      }}
      await new Promise(r => setTimeout(r, 1100));
      g = readGate();
      raw = grabCards();
      if (g.punish || raw.length <= prevCnt || raw.length >= 35) break;
      prevCnt = raw.length;
    }}
  }}
  return JSON.stringify({{ punish: g.punish, denied: g.denied, raw: raw.slice(0, 40) }});
}})()"#
    );
    let ev = diting_post_json(
        &format!("/session/{sid}/eval"),
        &json!({ "script": script, "timeout_ms": 18000 }),
        24,
    );
    let mut stores: Vec<Value> = Vec::new();
    let mut seen_names: Vec<String> = Vec::new();
    let mut dom_punish = false;
    let mut dom_denied = false;

    if let Ok(v) = &ev {
        let raw_s = v.get("result").and_then(|x| x.as_str()).unwrap_or("{}");
        if let Ok(p) = serde_json::from_str::<Value>(raw_s) {
            dom_punish = p.get("punish").and_then(|b| b.as_bool()).unwrap_or(false);
            dom_denied = p.get("denied").and_then(|b| b.as_bool()).unwrap_or(false);
            if let Some(arr) = p.get("raw").and_then(|x| x.as_array()) {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        if let Some(card) = format_eleme_store_card(s) {
                            let name = card
                                .get("name")
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_string();
                            if !name.is_empty() && !seen_names.contains(&name) {
                                seen_names.push(name);
                                stores.push(card);
                            }
                        }
                    }
                }
            }
        }
    }
    (stores, dom_punish, dom_denied)
}

fn filter_and_rank_stores(stores: Vec<Value>, keyword: &str) -> (Vec<Value>, usize, usize) {
    let total = stores.len();
    let kw = keyword.trim();
    if kw.is_empty() {
        return (stores, total, total);
    }
    let mut matched: Vec<Value> = Vec::new();
    let mut others: Vec<Value> = Vec::new();
    for mut card in stores {
        let is_hit = store_matches_keyword(&card, kw);
        if let Some(obj) = card.as_object_mut() {
            obj.insert("matched".into(), json!(is_hit));
        }
        if is_hit {
            matched.push(card);
        } else {
            others.push(card);
        }
    }
    let hit_cnt = matched.len();
    matched.extend(others);
    (matched, hit_cnt, total)
}

fn capture_session_screenshot(sid: &str) -> Result<(u32, u32, String), String> {
    let resp = diting_post_json(&format!("/session/{sid}/screenshot"), &json!({}), 18)?;
    let w = resp.get("width").and_then(|v| v.as_u64()).unwrap_or(390) as u32;
    let h = resp.get("height").and_then(|v| v.as_u64()).unwrap_or(844) as u32;
    let fmt = resp
        .get("format")
        .and_then(|v| v.as_str())
        .filter(|f| matches!(*f, "png" | "jpeg" | "jpg" | "webp"))
        .unwrap_or("png");
    let b64 = resp
        .get("image_base64")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "截图返回为空".to_string())?;
    Ok((w, h, format!("data:image/{fmt};base64,{b64}")))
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
        "active_challenge_sid": st.active_challenge_sid,
    }))
}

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

fn net_has_hard_deny(net: &Value) -> bool {
    let Some(reqs) = net.get("requests").and_then(|v| v.as_array()) else {
        return false;
    };
    reqs.iter().any(|r| {
        let u = r.get("url").and_then(|v| v.as_str()).unwrap_or("");
        is_hard_denied_punish_url(u)
    })
}

fn cmd_stores(keyword: &str) -> Result<Value, String> {
    let sp = state_path();
    let mut st = load_state(&sp);
    if !st.active_challenge_sid.is_empty() {
        diting_delete(&format!("/session/{}", st.active_challenge_sid));
        st.active_challenge_sid.clear();
        save_state(&sp, &st);
    }

    // Always pull from unlocked `h5.ele.me/minisite/` with multi-page inner scroll (25-35 nearby stores)
    // instead of `h5.ele.me/minisearch` whose MTOP recommend API currently hard-denies with `x5step=2`.
    let sid = create_eleme_session(&st, 5)?;
    let (raw_stores, dom_punish, dom_denied) = extract_eleme_stores_and_gate(&sid, 5, 700, 4);
    let net = diting_get_json(&format!("/session/{sid}/network"), 10).unwrap_or(Value::Null);
    let denied = dom_denied || net_has_hard_deny(&net);
    let challenge = dom_punish || has_punish_challenge(&net) || session_needs_human(&sid);

    if challenge && raw_stores.is_empty() {
        thread::sleep(Duration::from_millis(600));
        let (w, h, img_url) = capture_session_screenshot(&sid)?;
        let live_url = format!("http://{}/live?session={sid}", diting_addr());
        st.last_live_url = live_url.clone();
        st.active_challenge_sid = sid.clone();
        save_state(&sp, &st);
        let hint = if denied {
            "阿里风控返回「亲，访问被拒绝」(x5step=2，无滑块)，请关闭后稍等几秒再试"
        } else {
            "请直接在画面上按住白色滑块，向右拖到最右端松手完成验证"
        };
        return Ok(json!({
            "ok": true,
            "challenge": true,
            "denied": denied,
            "session_id": sid,
            "width": w,
            "height": h,
            "image_data_url": img_url,
            "live_url": live_url,
            "keyword": keyword.trim(),
            "stores": [],
            "hint": hint
        }));
    }

    diting_delete(&format!("/session/{sid}"));
    let (stores, matched_count, total_count) = filter_and_rank_stores(raw_stores, keyword);
    let kw = keyword.trim();
    let filter_note = if kw.is_empty() {
        format!("已为你拉取附近 {total_count} 家营业商家")
    } else if matched_count > 0 {
        format!("在附近 {total_count} 家商家中找到 {matched_count} 家匹配「{kw}」（已置顶）")
    } else {
        format!("附近推荐流 {total_count} 家商家中暂未刷到「{kw}」，已为你展示全部附近商家")
    };
    Ok(json!({
        "ok": true,
        "challenge": false,
        "denied": false,
        "keyword": kw,
        "matched_count": matched_count,
        "total_count": total_count,
        "filter_note": filter_note,
        "stores": stores,
    }))
}

fn cmd_challenge_frame(sid: &str, keyword: &str) -> Result<Value, String> {
    if !is_valid_session_id(sid) {
        return Err("无效的验证会话 ID".into());
    }
    let sp = state_path();
    let mut st = load_state(&sp);

    let (mut raw_stores, dom_punish, dom_denied) = extract_eleme_stores_and_gate(sid, 2, 600, 3);
    let needs = dom_punish || session_needs_human(sid);
    if !needs || !raw_stores.is_empty() {
        if raw_stores.is_empty() {
            let (more, _, _) = extract_eleme_stores_and_gate(sid, 4, 700, 3);
            raw_stores = more;
        }
        diting_delete(&format!("/session/{sid}"));
        if st.active_challenge_sid == sid {
            st.active_challenge_sid.clear();
            save_state(&sp, &st);
        }
        let (stores, matched_count, total_count) = filter_and_rank_stores(raw_stores, keyword);
        return Ok(json!({
            "ok": true,
            "challenge": false,
            "solved": true,
            "matched_count": matched_count,
            "total_count": total_count,
            "stores": stores,
            "hint": "安全验证已通过！"
        }));
    }

    let (w, h, img_url) = capture_session_screenshot(sid)?;
    Ok(json!({
        "ok": true,
        "challenge": true,
        "denied": dom_denied,
        "solved": false,
        "session_id": sid,
        "width": w,
        "height": h,
        "image_data_url": img_url,
        "hint": if dom_denied {
            "当前触发阿里「访问被拒绝」(x5step=2)，请关闭弹窗后重试"
        } else {
            "已刷新验证画面，请按住白色滑块向右拖到最右端"
        }
    }))
}

fn cmd_challenge_touch(sid: &str, keyword: &str) -> Result<Value, String> {
    if !is_valid_session_id(sid) {
        return Err("无效的验证会话 ID".into());
    }
    let mut input = String::new();
    let _ = io::stdin().read_to_string(&mut input);
    let req: TouchReplayReq = serde_json::from_str(input.trim())
        .map_err(|_| "无效的触摸事件 JSON".to_string())?;

    let sent_events = diting_ws_touch_replay(sid, &req)?;

    // Give Eleme / Alibaba baxia verification script time to validate & dismiss iframe
    thread::sleep(Duration::from_millis(1600));

    let sp = state_path();
    let mut st = load_state(&sp);
    let (mut raw_stores, dom_punish, dom_denied) = extract_eleme_stores_and_gate(sid, 2, 700, 3);
    let needs = dom_punish || session_needs_human(sid);

    if !needs || !raw_stores.is_empty() {
        if raw_stores.is_empty() {
            let (more, _, _) = extract_eleme_stores_and_gate(sid, 4, 700, 3);
            raw_stores = more;
        }
        diting_delete(&format!("/session/{sid}"));
        if st.active_challenge_sid == sid {
            st.active_challenge_sid.clear();
            save_state(&sp, &st);
        }
        let (stores, matched_count, total_count) = filter_and_rank_stores(raw_stores, keyword);
        return Ok(json!({
            "ok": true,
            "challenge": false,
            "solved": true,
            "sent_events": sent_events,
            "matched_count": matched_count,
            "total_count": total_count,
            "stores": stores,
            "hint": "安全滑块验证通过！"
        }));
    }

    let (w, h, img_url) = capture_session_screenshot(sid)?;
    Ok(json!({
        "ok": true,
        "challenge": true,
        "denied": dom_denied,
        "solved": false,
        "sent_events": sent_events,
        "session_id": sid,
        "width": w,
        "height": h,
        "image_data_url": img_url,
        "hint": if dom_denied {
            "风控页返回「访问被拒绝」(x5step=2)，请关闭弹窗后重试"
        } else {
            "验证未通过或滑块已重置，请按住滑块匀速拖到最右端再松手"
        }
    }))
}

fn cmd_challenge_close(sid: &str) -> Result<Value, String> {
    if is_valid_session_id(sid) {
        diting_delete(&format!("/session/{sid}"));
    }
    let sp = state_path();
    let mut st = load_state(&sp);
    if st.active_challenge_sid == sid || sid.is_empty() {
        st.active_challenge_sid.clear();
        save_state(&sp, &st);
    }
    Ok(json!({ "ok": true }))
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
        "challenge-frame" => cmd_challenge_frame(
            args.get(1).map(String::as_str).unwrap_or(""),
            args.get(2).map(String::as_str).unwrap_or(""),
        ),
        "challenge-touch" => cmd_challenge_touch(
            args.get(1).map(String::as_str).unwrap_or(""),
            args.get(2).map(String::as_str).unwrap_or(""),
        ),
        "challenge-close" => cmd_challenge_close(args.get(1).map(String::as_str).unwrap_or("")),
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
    fn parse_eleme_addresses_extracts_city_and_entries_with_inferred_cities() {
        let sample = "收货地址\n南京市\n请输入收货地址\n测试广场\n测试园区A座101\n编辑\n张先生\n13800138000\n上海市浦东新区示例路88号\n编辑\n李女士\n13900139000\n";
        let (city, poi, addrs) = parse_eleme_addresses_text(sample);
        assert_eq!(city, "南京市");
        assert_eq!(poi, "测试广场");
        assert_eq!(addrs.len(), 2);
        assert_eq!(addrs[0].address, "测试园区A座101");
        assert_eq!(addrs[1].city, "上海市");
    }

    #[test]
    fn parse_jd_delivery_line_splits_recipient_and_city_cleanly() {
        let a = parse_jd_delivery_line("王小明江苏南京市建邺区示例路100号").unwrap();
        assert_eq!(a.contact, "王小明");
        assert_eq!(a.city, "南京市");
        assert_eq!(a.address, "江苏南京市建邺区示例路100号");
        assert_eq!(a.source, "jd");
        assert!(parse_jd_delivery_line("短文本").is_none());
    }

    #[test]
    fn punish_detector_positive_and_negative() {
        let hit = json!({"requests": [{"url": "https://waimai-guide.ele.me/_____tmd_____/punish?x5secdata=abc"}]});
        let clean = json!({"requests": [{"url": "https://h5.ele.me/minisite/"}]});
        assert!(has_punish_challenge(&hit));
        assert!(!has_punish_challenge(&clean));
    }

    #[test]
    fn ws_client_frame_masks_and_unmasks_short_and_medium_payloads() {
        let mask = [0x12, 0x34, 0x56, 0x78];
        let payload = br#"{"op":"touch","phase":"down","x":45.5,"y":520.0}"#;
        let frame = build_ws_client_frame(0x1, payload, mask);
        assert_eq!(frame[0], 0x81);
        assert_eq!(frame[1], 0x80 | (payload.len() as u8));
        assert_eq!(&frame[2..6], &mask);
        let unmasked: Vec<u8> = frame[6..]
            .iter()
            .enumerate()
            .map(|(i, &b)| b ^ mask[i & 3])
            .collect();
        assert_eq!(unmasked, payload);

        let med = vec![b'A'; 300];
        let mframe = build_ws_client_frame(0x1, &med, mask);
        assert_eq!(mframe[1], 0x80 | 126);
        assert_eq!(u16::from_be_bytes([mframe[2], mframe[3]]), 300);
        assert_eq!(mframe.len(), 4 + 4 + 300);
    }

    #[test]
    fn touch_trajectory_validates_and_subdivides_sparse_drag() {
        assert!(prepare_touch_trajectory(&[]).is_err());
        assert!(prepare_touch_trajectory(&[TouchPoint {
            x: f64::NAN,
            y: 10.0,
            dt_ms: 0
        }])
        .is_err());

        // Sparse 2-point drag across 220px should subdivide smoothly while keeping exact endpoints
        let pts = prepare_touch_trajectory(&[
            TouchPoint { x: 40.0, y: 520.0, dt_ms: 0 },
            TouchPoint { x: 260.0, y: 524.0, dt_ms: 120 },
        ])
        .unwrap();
        assert!(pts.len() >= 10);
        assert_eq!(pts.first().unwrap().x, 40.0);
        assert_eq!(pts.last().unwrap().x, 260.0);
    }

    #[test]
    fn session_id_rejects_path_traversal() {
        assert!(is_valid_session_id("s_255"));
        assert!(!is_valid_session_id("../accounts"));
        assert!(!is_valid_session_id(""));
    }

    #[test]
    fn format_store_card_deduplicates_morjs_lines_and_parses_fields() {
        let raw = "示例鲜生(园区站)\n4.9\n分\n月售8000+\n30分钟2.5km\n起送¥19\n满49免配送费\n商家自配送\n商家自配送\n24小时营业\n24小时营业\n";
        let card = format_eleme_store_card(raw).unwrap();
        assert_eq!(card["name"], "示例鲜生(园区站)");
        assert_eq!(card["rating"], "4.9分");
        assert_eq!(card["sales"], "月售8000+");
        assert!(card["delivery"].as_str().unwrap().contains("起送¥19"));
        assert!(format_eleme_store_card("为你推荐附近的商家\nfoo").is_none());
    }

    #[test]
    fn keyword_synonym_filter_and_hard_deny_detector() {
        let kfc = json!({"name": "肯德基宅急送(示例店)", "summary": "肯德基 · 4.8分", "tags": ["炸鸡"]});
        let hema = json!({"name": "盒马鲜生(示例站)", "summary": "盒马 · 4.9分", "tags": ["24小时营业"]});
        let (ranked, hits, total) = filter_and_rank_stores(vec![hema, kfc], "汉堡");
        assert_eq!(total, 2);
        assert_eq!(hits, 1);
        assert_eq!(ranked[0]["name"], "肯德基宅急送(示例店)");
        assert_eq!(ranked[0]["matched"], true);
        assert_eq!(ranked[1]["matched"], false);

        assert!(is_hard_denied_punish_url("https://waimai-guide.ele.me/_____tmd_____/punish?x5secdata=a&x5step=2"));
        assert!(!is_hard_denied_punish_url("https://waimai-guide.ele.me/_____tmd_____/punish?x5secdata=a&x5step=1"));
    }
}
