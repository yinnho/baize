//! Zero-dependency HTTP/1.1 client to the on-device `diting` browser engine (`127.0.0.1:8089`).
//!
//! Talks strictly to local loopback `diting` (or `DITING_URL` override for unit tests),
//! supporting persistent named accounts (`shop_jd`, `shop_taobao`), direct China egress
//! (`use_proxy: false`), JS evaluation, element screenshot cropping, and cookie import.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};

const DEFAULT_DITING_URL: &str = "http://127.0.0.1:8089";

pub fn diting_base_url() -> String {
    std::env::var("DITING_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_DITING_URL.to_string())
}

fn parse_http_host_port(base: &str) -> Result<(String, String)> {
    let stripped = base
        .strip_prefix("http://")
        .ok_or_else(|| anyhow!("DITING_URL must use http:// (local loopback), got {base}"))?;
    let (host_port, prefix) = match stripped.find('/') {
        Some(idx) => (&stripped[..idx], &stripped[idx..]),
        None => (stripped, ""),
    };
    let hp = if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{host_port}:80")
    };
    Ok((hp, prefix.trim_end_matches('/').to_string()))
}

fn http_call(
    method: &str,
    path: &str,
    body: Option<&[u8]>,
    timeout_secs: u64,
) -> Result<(u16, Vec<u8>)> {
    let base = diting_base_url();
    let (addr, prefix) = parse_http_host_port(&base)?;
    let full_path = format!("{prefix}{path}");

    let mut stream = TcpStream::connect(&addr)
        .with_context(|| format!("连接本机谛听（{addr}）失败，请确认 diting 服务运行中"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(timeout_secs)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    let body_bytes = body.unwrap_or(&[]);
    let mut req = format!(
        "{method} {full_path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nAccept: application/json\r\n"
    );
    if body.is_some() {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            body_bytes.len()
        ));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes())?;
    if !body_bytes.is_empty() {
        stream.write_all(body_bytes)?;
    }
    stream.flush()?;

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line)?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| anyhow!("谛听返回无效 HTTP 状态行: {}", status_line.trim()))?;

    let mut chunked = false;
    let mut content_len: Option<usize> = None;
    loop {
        let mut h = String::new();
        let n = reader.read_line(&mut h)?;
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
            if reader.read_line(&mut sz_line)? == 0 {
                break;
            }
            let hex = sz_line.trim().split(';').next().unwrap_or("").trim();
            let sz = usize::from_str_radix(hex, 16).unwrap_or(0);
            if sz == 0 {
                break;
            }
            let start = out.len();
            out.resize(start + sz, 0);
            reader.read_exact(&mut out[start..start + sz])?;
            let mut crlf = [0u8; 2];
            let _ = reader.read_exact(&mut crlf);
        }
    } else if let Some(len) = content_len {
        out.resize(len, 0);
        reader.read_exact(&mut out)?;
    } else {
        reader.read_to_end(&mut out)?;
    }

    Ok((status, out))
}

pub fn post_json(path: &str, payload: &Value, action: &str, timeout_secs: u64) -> Result<Value> {
    let raw_req = serde_json::to_vec(payload)?;
    let (status, bytes) = http_call("POST", path, Some(&raw_req), timeout_secs)?;
    let text = String::from_utf8_lossy(&bytes);
    if (200..300).contains(&status) {
        if text.trim().is_empty() {
            return Ok(json!({ "ok": true }));
        }
        return serde_json::from_str(&text).or_else(|_| Ok(json!({ "raw": text.to_string() })));
    }
    if let Ok(v) = serde_json::from_str::<Value>(&text)
        && let Some(err) = v.get("error").and_then(|x| x.as_str())
    {
        bail!("{action}失败（HTTP {status}）：{err}");
    }
    let clip: String = text.chars().take(180).collect();
    bail!("{action}失败（HTTP {status}）：{clip}");
}

pub fn get_json(path: &str, action: &str, timeout_secs: u64) -> Result<Value> {
    let (status, bytes) = http_call("GET", path, None, timeout_secs)?;
    let text = String::from_utf8_lossy(&bytes);
    if (200..300).contains(&status) {
        if text.trim().is_empty() {
            return Ok(json!({ "ok": true }));
        }
        return serde_json::from_str(&text).or_else(|_| Ok(json!({ "raw": text.to_string() })));
    }
    let clip: String = text.chars().take(180).collect();
    bail!("{action}失败（HTTP {status}）：{clip}");
}

pub fn delete_req(path: &str, action: &str) -> Result<Value> {
    let (status, bytes) = http_call("DELETE", path, None, 15)?;
    let text = String::from_utf8_lossy(&bytes);
    if (200..300).contains(&status) || status == 404 {
        return serde_json::from_str(&text).or_else(|_| Ok(json!({ "ok": true })));
    }
    let clip: String = text.chars().take(160).collect();
    bail!("{action}失败（HTTP {status}）：{clip}");
}

pub fn create_session(
    url: &str,
    account: &str,
    cookies: Option<&[String]>,
    wait_secs: u64,
) -> Result<Value> {
    let mut body = json!({
        "url": url,
        "account": account,
        "persistent": true,
        "keepalive": false,
        "ttl_secs": 300,
        "use_proxy": false,
        "wait_secs": wait_secs,
    });
    if let Some(c) = cookies
        && !c.is_empty()
    {
        body["cookies"] = json!(c);
    }
    post_json("/session/create", &body, "创建购物会话", 30)
}

pub fn navigate(sid: &str, url: &str) -> Result<Value> {
    post_json(
        &format!("/session/{sid}/navigate"),
        &json!({ "url": url, "wait_until": "networkidle2" }),
        "跳转购物页面",
        30,
    )
}

pub fn eval_str(sid: &str, script: &str, timeout_ms: u64) -> Result<String> {
    let v = post_json(
        &format!("/session/{sid}/eval"),
        &json!({ "script": script, "timeout_ms": timeout_ms }),
        "执行页面脚本",
        (timeout_ms / 1000).max(15) + 10,
    )?;
    if let Some(err) = v.get("error").and_then(|x| x.as_str()) {
        bail!("页面脚本执行失败：{err}");
    }
    match v.get("result") {
        Some(Value::String(s)) => Ok(s.clone()),
        Some(Value::Null) | None => Ok(String::new()),
        Some(other) => Ok(other.to_string()),
    }
}

pub fn eval_json(sid: &str, script: &str, timeout_ms: u64) -> Result<Value> {
    let raw = eval_str(sid, script, timeout_ms)?;
    if raw.trim().is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_str(&raw).with_context(|| {
        let clip: String = raw.chars().take(160).collect();
        format!("解析页面返回 JSON 失败：{clip}")
    })
}

pub fn screenshot_selector_data_url(sid: &str, selector: &str) -> Result<String> {
    let v = post_json(
        &format!("/session/{sid}/screenshot"),
        &json!({ "selector": selector }),
        "截取页面二维码",
        20,
    )?;
    if let Some(b64) = v
        .get("image_base64")
        .or_else(|| v.get("base64"))
        .or_else(|| v.get("data"))
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
    {
        if b64.starts_with("data:image/") {
            return Ok(b64.to_string());
        }
        return Ok(format!("data:image/png;base64,{b64}"));
    }
    bail!("未能从页面截取二维码图像")
}

pub fn get_session_cookies(sid: &str) -> Result<Vec<Value>> {
    let v = get_json(&format!("/session/{sid}/cookies"), "读取会话 Cookie", 15)?;
    let arr = v
        .get("cookies")
        .and_then(|c| c.as_array())
        .or_else(|| v.as_array())
        .cloned()
        .unwrap_or_default();
    Ok(arr)
}

pub fn get_verdict(sid: &str) -> Result<Value> {
    get_json(&format!("/session/{sid}/verdict"), "检测页面状态", 15)
}

pub fn close_session(sid: &str) {
    if !sid.is_empty() {
        let _ = post_json(&format!("/session/{sid}/close"), &json!({}), "关闭会话", 8);
    }
}

pub fn list_accounts() -> Vec<Value> {
    get_json("/accounts", "查询持久账户", 10)
        .ok()
        .and_then(|v| v.get("accounts").and_then(|a| a.as_array()).cloned())
        .unwrap_or_default()
}

pub fn list_sessions() -> Vec<Value> {
    get_json("/sessions", "列举会话", 10)
        .ok()
        .and_then(|v| {
            v.get("sessions")
                .and_then(|a| a.as_array())
                .or_else(|| v.as_array())
                .cloned()
        })
        .unwrap_or_default()
}
