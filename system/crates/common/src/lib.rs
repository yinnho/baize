//! Shared lightweight foundation contracts for `baize` (`aginx-agent`, `aginx-term`, `aginx-voice`, `aginx-router`).
//!
//! Zero heavy dependencies (no tokio, no HTTP/TLS client, no SQLite) — keeps all consumer binaries
//! lean and eliminates cross-crate schema/protocol drift.

pub mod jianmu;

use std::io::{BufRead, BufReader, Write};
use std::net::SocketAddr;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

pub const DEFAULT_AGENT_SOCKET: &str = "/run/aginx-agent.sock";
pub const DEFAULT_SOCKS_PROXY_ADDR: &str = "127.0.0.1:8800";
pub const DEFAULT_SOCKS_PROXY_URL: &str = "socks5h://127.0.0.1:8800";
pub const DEFAULT_NO_PROXY: &str = "127.0.0.1,localhost,10.0.0.0/8,192.168.0.0/16,duphub.com,brain.aginx.net,api.deepseek.com,api.moonshot.cn,api.minimaxi.com,api.xiaomimimo.com,api.siliconflow.cn,dashscope.aliyuncs.com,*.cn";

/// Resolve the single canonical baize home root: `AGINX_HOME` > `BAIZE_HOME` > `/home`.
pub fn home_dir() -> PathBuf {
    for key in ["AGINX_HOME", "BAIZE_HOME"] {
        if let Ok(v) = std::env::var(key) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
    }
    PathBuf::from("/home")
}

/// Fast non-blocking probe for local `aginx-proxy` SOCKS5 listener (`127.0.0.1:8800`).
pub fn local_socks_proxy_open(addr: &str) -> bool {
    let Ok(sock) = addr.parse::<SocketAddr>() else {
        return false;
    };
    std::net::TcpStream::connect_timeout(&sock, Duration::from_millis(60)).is_ok()
}

/// Validate a user-configured HTTP/SOCKS5 proxy URL (`""` means disabled/direct).
pub fn validate_proxy_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("代理地址不能包含空格或控制字符".into());
    }
    let rest = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .or_else(|| trimmed.strip_prefix("socks5://"))
        .or_else(|| trimmed.strip_prefix("socks5h://"))
        .ok_or_else(|| {
            "代理地址必须以 http://、https://、socks5:// 或 socks5h:// 开头".to_string()
        })?;
    let host_part = rest.rsplit('@').next().unwrap_or(rest).split('/').next().unwrap_or("");
    if host_part.is_empty() || host_part.starts_with(':') {
        return Err("代理地址缺少主机名或 IP（例如 http://192.168.1.5:7890）".into());
    }
    Ok(trimmed.to_string())
}

/// Extract lowercase hostname from an HTTP(S)/SOCKS5 URL.
fn extract_url_host(url: &str) -> String {
    let trimmed = url.trim().to_ascii_lowercase();
    let s = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .or_else(|| trimmed.strip_prefix("socks5h://"))
        .or_else(|| trimmed.strip_prefix("socks5://"))
        .unwrap_or(&trimmed);
    let authority = s.split('/').next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or("").to_string()
    } else {
        host_port.split(':').next().unwrap_or("").to_string()
    }
}

/// True when `proxy_url` points to a private LAN host (`192.168.0.0/16`, `10.0.0.0/8`,
/// `172.16.0.0/12`, or `*.local`). Loopback proxies (`127.0.0.1`, `localhost`, `::1`)
/// and public proxies return `false` because they remain reachable over cellular 4G/5G.
pub fn is_lan_proxy_url(proxy_url: &str) -> bool {
    let host = extract_url_host(proxy_url);
    if host.is_empty() || host == "localhost" || host == "::1" || host.starts_with("127.") {
        return false;
    }
    if host.ends_with(".local") {
        return true;
    }
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        let o = ip.octets();
        return o[0] == 10
            || (o[0] == 192 && o[1] == 168)
            || (o[0] == 172 && (16..=31).contains(&o[1]));
    }
    false
}

fn is_cellular_iface_name(iface: &str) -> bool {
    iface.starts_with("rmnet") || iface.starts_with("wwan") || iface.starts_with("ccmni")
}

/// Pure, host-testable check against `/proc/net/route` content:
/// returns `true` when `proxy_url` targets a private LAN host, a cellular default route is
/// active, AND no non-cellular interface (Wi-Fi/Ethernet) holds either a default route or an
/// on-link subnet route covering that LAN proxy.
pub fn should_bypass_lan_proxy_for_proc(proxy_url: &str, proc_route: &str) -> bool {
    if !is_lan_proxy_url(proxy_url) {
        return false;
    }
    let proxy_ip_ne = extract_url_host(proxy_url)
        .parse::<std::net::Ipv4Addr>()
        .ok()
        .map(|ip| u32::from_ne_bytes(ip.octets()));

    let mut has_cell_default = false;
    let mut non_cell_reaches = false;

    for line in proc_route.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 8 {
            continue;
        }
        let iface = cols[0];
        if iface == "lo" {
            continue;
        }
        let Ok(dest) = u32::from_str_radix(cols[1], 16) else {
            continue;
        };
        let Ok(flags) = u32::from_str_radix(cols[3], 16) else {
            continue;
        };
        let Ok(mask) = u32::from_str_radix(cols[7], 16) else {
            continue;
        };
        // RTF_UP (0x0001) must be set.
        if (flags & 0x0001) == 0 {
            continue;
        }
        if is_cellular_iface_name(iface) {
            if dest == 0 && mask == 0 {
                has_cell_default = true;
            }
        } else if dest == 0 && mask == 0 {
            non_cell_reaches = true;
        } else if let Some(ip_ne) = proxy_ip_ne
            && mask != 0
            && (ip_ne & mask) == (dest & mask)
        {
            non_cell_reaches = true;
        }
    }
    has_cell_default && !non_cell_reaches
}

/// Live runtime check: returns `true` when `proxy_url` is a private LAN proxy that is
/// unreachable because the device is currently running on cellular 4G/5G without Wi-Fi/Ethernet.
pub fn should_bypass_lan_proxy(proxy_url: &str) -> bool {
    if !is_lan_proxy_url(proxy_url) {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(raw) = std::fs::read_to_string("/proc/net/route") {
            return should_bypass_lan_proxy_for_proc(proxy_url, &raw);
        }
    }
    false
}

/// True when `target_url`'s host should bypass the proxy per a comma-separated `no_proxy` list.
/// Supports exact hosts, `*.suffix` / `.suffix`, and common LAN CIDR shortcuts (`10.0.0.0/8`,
/// `192.168.0.0/16`, `172.16.0.0/12`).
pub fn host_matches_no_proxy(target_url: &str, no_proxy: &str) -> bool {
    let host = extract_url_host(target_url);
    if host.is_empty() {
        return false;
    }
    for raw_rule in no_proxy.split(',') {
        let rule = raw_rule.trim().to_ascii_lowercase();
        if rule.is_empty() {
            continue;
        }
        if rule == "*" || rule == host {
            return true;
        }
        if let Some(suffix) = rule.strip_prefix("*.") {
            if host == suffix || host.ends_with(&format!(".{suffix}")) {
                return true;
            }
        } else if let Some(suffix) = rule.strip_prefix('.') {
            if host == suffix || host.ends_with(&rule) {
                return true;
            }
        } else if rule == "10.0.0.0/8" && host.starts_with("10.") {
            return true;
        } else if rule == "192.168.0.0/16" && host.starts_with("192.168.") {
            return true;
        } else if rule == "172.16.0.0/12"
            && host.starts_with("172.")
            && host
                .split('.')
                .nth(1)
                .and_then(|s| s.parse::<u8>().ok())
                .is_some_and(|n| (16..=31).contains(&n))
        {
            return true;
        }
    }
    false
}

/// Strict app-id validator: ASCII alphanumeric, `-`, `_` only, 1..=48 chars (immune to path traversal).
pub fn is_valid_app_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && !id.starts_with('.')
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Extract clean short display title from HTML `<title>...</title>` text.
pub fn extract_html_title_str(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title>")? + 7;
    let end = lower[start..].find("</title>")? + start;
    let raw = html.get(start..end)?.trim();
    let clean = raw.split(['·', '|', '-', '—']).next().unwrap_or(raw).trim();
    if clean.is_empty() {
        None
    } else {
        Some(clean.chars().take(12).collect())
    }
}

/// Read `<title>` from an HTML file on disk.
pub fn extract_html_title(path: &Path) -> Option<String> {
    let html = std::fs::read_to_string(path).ok()?;
    extract_html_title_str(&html)
}

/// Truncate UTF-8 text safely on char boundaries, preserving head and tail.
pub fn truncate_utf8_head_tail(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let half = max_bytes / 2;
    let mut head_end = half;
    while head_end > 0 && !text.is_char_boundary(head_end) {
        head_end -= 1;
    }
    let mut tail_start = text.len().saturating_sub(half);
    while tail_start < text.len() && !text.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    format!(
        "{}\n...[truncated {} bytes]...\n{}",
        &text[..head_end],
        text.len() - head_end - (text.len() - tail_start),
        &text[tail_start..]
    )
}

/// Mandatory sandboxed `diting ui-check --sandbox` verification gate with hard timeout (12s).
///
/// Shared by both `aginx-agent` (`ui_write`) and `aginx-term` (QR app install) so untrusted
/// or broken HTML can never hang the host or brick the screen.
pub fn run_diting_ui_check(
    entry: &Path,
    app_root: &Path,
    width: usize,
    height: usize,
    timeout: Duration,
) -> Result<(), String> {
    let bin = std::env::var("DITING_BIN").unwrap_or_else(|_| "/var/bin/diting".to_string());
    if !Path::new(&bin).is_file() {
        return Ok(());
    }
    let mut child = Command::new(&bin)
        .args([
            "ui-check",
            &entry.to_string_lossy(),
            "--width",
            &width.to_string(),
            "--height",
            &height.to_string(),
            "--sandbox",
            "--app-root",
            &app_root.to_string_lossy(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("无法执行 {bin} ui-check: {e}"))?;

    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("diting ui-check 超时 ({}s)", timeout.as_secs()));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => return Err(format!("ui-check 等待异常: {e}")),
        }
    }

    let out = child
        .wait_with_output()
        .map_err(|e| format!("ui-check 读取输出失败: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() {
        let detail = if !stdout.is_empty() {
            stdout
        } else if !stderr.is_empty() {
            stderr
        } else {
            format!("exit code {:?}", out.status.code())
        };
        return Err(truncate_utf8_head_tail(&detail, 1200));
    }
    if let Ok(v) = serde_json::from_str::<Value>(&stdout)
        && v.get("ok").and_then(|b| b.as_bool()) == Some(false)
    {
        return Err(truncate_utf8_head_tail(&stdout, 1200));
    }
    Ok(())
}

/// Unified validation for `/home/ui/voice.toml` (shared contract between `aginx-agent` and `aginx-voice`).
pub fn validate_voice_toml(val: &toml::Value) -> Result<(), String> {
    if let Some(mode) = val.get("mode").and_then(|v| v.as_str()) {
        if mode != "wake" && mode != "ptt" {
            return Err(format!("voice.toml mode must be 'wake' or 'ptt', got '{mode}'"));
        }
    } else if val.get("mode").is_some() {
        return Err("voice.toml mode must be a string ('wake' or 'ptt')".into());
    }
    if let Some(ww) = val.get("wake_words") {
        let arr = ww
            .as_array()
            .ok_or_else(|| "voice.toml wake_words must be a string array".to_string())?;
        if arr.is_empty() {
            return Err("voice.toml wake_words cannot be empty".into());
        }
        for (i, item) in arr.iter().enumerate() {
            let s = item
                .as_str()
                .map(str::trim)
                .ok_or_else(|| format!("voice.toml wake_words[{i}] must be a string"))?;
            if s.is_empty() || s.chars().count() > 16 {
                return Err(format!("voice.toml wake_words[{i}] must be 1..=16 characters"));
            }
        }
    }
    if let Some(sec) = val.get("awake_window_secs") {
        let n = sec
            .as_integer()
            .ok_or_else(|| "voice.toml awake_window_secs must be an integer".to_string())?;
        if !(3..=60).contains(&n) {
            return Err(format!(
                "voice.toml awake_window_secs must be in 3..=60, got {n}"
            ));
        }
    }
    if let Some(prov) = val.get("asr_provider") {
        let p = prov
            .as_str()
            .map(str::trim)
            .ok_or_else(|| "voice.toml asr_provider must be a string".to_string())?;
        const VALID_ASR: &[&str] = &["auto", "siliconflow", "groq", "openai", "custom", "local"];
        if !VALID_ASR.contains(&p) {
            return Err(format!(
                "voice.toml asr_provider must be one of {VALID_ASR:?}, got '{p}'"
            ));
        }
    }
    if val.get("api_key").is_some() || val.get("asr_api_key").is_some() {
        return Err(
            "voice.toml must not store secrets/api_key; configure SILICONFLOW_API_KEY or GROQ_API_KEY in /etc/aginx/env"
                .into(),
        );
    }
    Ok(())
}

/// Unified validation for `/home/ui/layout.toml`.
pub fn validate_layout_toml(val: &toml::Value) -> Result<(), String> {
    const VALID_BLOCKS: &[&str] = &[
        "status_bar",
        "clock_hero",
        "beast_orb",
        "metric_row",
        "chat_feed",
        "widgets",
        "quote",
        "action_grid",
        "voice_bar",
        "spacer",
    ];
    let blocks = val
        .get("block")
        .and_then(|b| b.as_array())
        .ok_or_else(|| "layout.toml must declare non-empty [[block]] entries".to_string())?;
    if blocks.is_empty() {
        return Err("layout.toml [[block]] list cannot be empty".into());
    }
    for (i, b) in blocks.iter().enumerate() {
        let kind = b.get("type").and_then(|t| t.as_str()).unwrap_or("");
        if !VALID_BLOCKS.contains(&kind) {
            return Err(format!(
                "layout.toml block[{i}] unknown type '{kind}'; valid: {}",
                VALID_BLOCKS.join(", ")
            ));
        }
    }
    Ok(())
}

/// Reply returned by L1 native `aginx-agent` over `/run/aginx-agent.sock` (JSON-RPC 2.0 NDJSON).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentTurnReply {
    pub reply: String,
    pub ui_reloaded: bool,
    pub steps: u64,
    pub stop_reason: String,
}

/// Progress event emitted by `aginx-agent serve` (`method: "agent/event"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentStreamEvent {
    Chunk(String),
    ToolStatus { name: String, status: String },
    UiReload,
}

/// Synchronous NDJSON JSON-RPC 2.0 client for `/run/aginx-agent.sock`
/// (shared by `aginx-term` and `aginx-voice`; zero tokio dependency).
pub fn send_agent_prompt<F>(
    socket_path: &Path,
    agent: &str,
    conv: &str,
    message: &str,
    read_timeout: Duration,
    mut on_event: F,
) -> Result<AgentTurnReply, String>
where
    F: FnMut(AgentStreamEvent),
{
    let mut stream = UnixStream::connect(socket_path)
        .map_err(|e| format!("无法连接 aginx-agent ({}): {e}", socket_path.display()))?;
    let _ = stream.set_read_timeout(Some(read_timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "prompt",
        "params": {
            "agent": agent,
            "conversation": conv,
            "message": message,
        }
    });
    let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .map_err(|e| format!("发送请求失败: {e}"))?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);
    let mut buf = String::new();
    let mut ui_reloaded = false;

    loop {
        buf.clear();
        let n = reader
            .read_line(&mut buf)
            .map_err(|e| format!("读取响应失败: {e}"))?;
        if n == 0 {
            return Err("aginx-agent 连接意外关闭".into());
        }
        let trimmed = buf.trim();
        if trimmed.is_empty() {
            continue;
        }
        let v: Value =
            serde_json::from_str(trimmed).map_err(|e| format!("响应 JSON 无效: {e}"))?;
        if v.get("method").and_then(|m| m.as_str()) == Some("agent/event") {
            if let Some(p) = v.get("params") {
                match p.get("event").and_then(|e| e.as_str()) {
                    Some("chunk") => {
                        if let Some(t) = p.get("text").and_then(|x| x.as_str()) {
                            on_event(AgentStreamEvent::Chunk(t.to_string()));
                        }
                    }
                    Some("tool_status") => {
                        on_event(AgentStreamEvent::ToolStatus {
                            name: p.get("name").and_then(|x| x.as_str()).unwrap_or("").into(),
                            status: p.get("status").and_then(|x| x.as_str()).unwrap_or("").into(),
                        });
                    }
                    Some("ui_reload") => {
                        ui_reloaded = true;
                        on_event(AgentStreamEvent::UiReload);
                    }
                    _ => {}
                }
            }
            continue;
        }
        if let Some(err) = v.get("error") {
            let msg = err
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("agent error");
            return Err(msg.to_string());
        }
        if let Some(res) = v.get("result") {
            return Ok(AgentTurnReply {
                reply: res
                    .get("reply")
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_string(),
                ui_reloaded: ui_reloaded
                    || res
                        .get("uiReloaded")
                        .and_then(|b| b.as_bool())
                        .unwrap_or(false),
                steps: res.get("steps").and_then(|n| n.as_u64()).unwrap_or(1),
                stop_reason: res
                    .get("stopReason")
                    .and_then(|s| s.as_str())
                    .unwrap_or("")
                    .to_string(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn app_id_and_html_title_positive_and_negative() {
        assert!(is_valid_app_id("claude"));
        assert!(is_valid_app_id("game-2048_v2"));
        assert!(!is_valid_app_id(""));
        assert!(!is_valid_app_id("../etc"));
        assert!(!is_valid_app_id(".hidden"));
        assert!(!is_valid_app_id("bad/slash"));

        assert_eq!(
            extract_html_title_str("<html><title>数独 · baize</title></html>").as_deref(),
            Some("数独")
        );
        assert_eq!(extract_html_title_str("<html><body>no title</body></html>"), None);
    }

    #[test]
    fn ui_check_enforces_timeout_and_passes_valid_html() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("baize-common-uicheck-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let stub = dir.join("fake-diting.sh");
        std::fs::write(
            &stub,
            "#!/bin/sh\nif grep -q HANG \"$2\"; then sleep 10; fi\necho '{\"ok\":true}'\n",
        )
        .unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();

        let ok_html = dir.join("ok.html");
        let hang_html = dir.join("hang.html");
        std::fs::write(&ok_html, "<html>ok</html>").unwrap();
        std::fs::write(&hang_html, "<html>HANG</html>").unwrap();

        unsafe { std::env::set_var("DITING_BIN", &stub) };
        assert!(run_diting_ui_check(&ok_html, &dir, 720, 1280, Duration::from_secs(2)).is_ok());
        let err = run_diting_ui_check(&hang_html, &dir, 720, 1280, Duration::from_secs(1))
            .expect_err("hanging ui-check must time out");
        assert!(err.contains("超时"));
        unsafe { std::env::remove_var("DITING_BIN") };
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn agent_rpc_roundtrip_streams_events_and_returns_reply() {
        let dir = std::env::temp_dir().join(format!("baize-common-rpc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("agent.sock");
        let listener = UnixListener::bind(&sock).unwrap();

        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let req: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(req["method"], "prompt");
            assert_eq!(req["params"]["agent"], "system");
            assert_eq!(req["params"]["conversation"], "s1");
            assert_eq!(req["params"]["message"], "hi");
            writeln!(
                s,
                "{}",
                json!({"jsonrpc":"2.0","method":"agent/event","params":{"event":"tool_status","name":"knowledge_list","status":"running"}})
            )
            .unwrap();
            writeln!(
                s,
                "{}",
                json!({"jsonrpc":"2.0","method":"agent/event","params":{"event":"chunk","text":"你好"}})
            )
            .unwrap();
            writeln!(
                s,
                "{}",
                json!({"jsonrpc":"2.0","id":1,"result":{"reply":"你好，主人","uiReloaded":true,"steps":2,"stopReason":"end_turn"}})
            )
            .unwrap();
            s.flush().unwrap();
        });

        let mut events = Vec::new();
        let rep = send_agent_prompt(&sock, "system", "s1", "hi", Duration::from_secs(5), |ev| {
            events.push(ev)
        })
        .unwrap();
        assert_eq!(rep.reply, "你好，主人");
        assert!(rep.ui_reloaded);
        assert_eq!(rep.steps, 2);
        assert_eq!(rep.stop_reason, "end_turn");
        assert_eq!(events.len(), 2);

        srv.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lan_proxy_bypass_positive_and_negative() {
        assert!(is_lan_proxy_url("socks5h://192.168.1.5:7891"));
        assert!(is_lan_proxy_url("http://10.0.0.2:7890"));
        assert!(is_lan_proxy_url("http://172.16.8.9:8080"));
        assert!(is_lan_proxy_url("http://router.local:7890"));
        // Loopback and public hosts must NEVER be classified as unreachable LAN proxies.
        assert!(!is_lan_proxy_url("socks5h://127.0.0.1:8800"));
        assert!(!is_lan_proxy_url("http://localhost:7890"));
        assert!(!is_lan_proxy_url("https://proxy.example.com:8443"));
        assert!(!is_lan_proxy_url("http://172.32.0.1:8080"));

        // Pure 4G route table (rmnet_data0 default + synthetic CGNAT 10.10.20.0/24, NO wlan0)
        let pure_4g = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
rmnet_data0\t00000000\t00000000\t0001\t0\t0\t500\t00000000\t0\t0\t0
rmnet_data0\t00140A0A\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0
";
        assert!(should_bypass_lan_proxy_for_proc(
            "socks5h://192.168.1.5:7891",
            pure_4g
        ));
        assert!(should_bypass_lan_proxy_for_proc(
            "http://10.0.0.5:7890",
            pure_4g
        ));
        // On-device 127.0.0.1:8800 and public proxy stay active on pure 4G
        assert!(!should_bypass_lan_proxy_for_proc(
            "socks5h://127.0.0.1:8800",
            pure_4g
        ));
        assert!(!should_bypass_lan_proxy_for_proc(
            "https://proxy.example.com:8443",
            pure_4g
        ));

        // Wi-Fi + 4G active simultaneously: LAN proxy MUST remain active (not bypassed)
        let wifi_and_4g = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
wlan0\t00000000\t0103A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0
rmnet_data0\t00000000\t00000000\t0001\t0\t0\t500\t00000000\t0\t0\t0
wlan0\t0003A8C0\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0
";
        assert!(!should_bypass_lan_proxy_for_proc(
            "socks5h://192.168.1.5:7891",
            wifi_and_4g
        ));

        // Local-only Wi-Fi subnet covering 192.168.1.0/24 + 4G default: 192.168.1.5 reachable!
        let lan_only_wifi_plus_4g = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
rmnet_data0\t00000000\t00000000\t0001\t0\t0\t500\t00000000\t0\t0\t0
wlan0\t0001A8C0\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0
";
        assert!(!should_bypass_lan_proxy_for_proc(
            "socks5h://192.168.1.5:7891",
            lan_only_wifi_plus_4g
        ));
        // But 10.0.0.5 is NOT on 192.168.1.0/24 -> bypassed
        assert!(should_bypass_lan_proxy_for_proc(
            "http://10.0.0.5:7890",
            lan_only_wifi_plus_4g
        ));
    }
}
