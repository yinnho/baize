//! Jailed OS-level host RPC handlers for the built-in 设置 (`app-settings`) mini-app.
//!
//! Only `session == "app-settings"` may invoke `settings_*` RPCs (enforced by `diting_rpc.rs`).
//! Manages:
//! - BYOK OpenAI-compatible LLM configuration (`/etc/aginx/env`, 0600, keys masked on read)
//! - Voice ASR configuration (`/etc/aginx/env` keys + `/home/ui/voice.toml` provider)
//! - System version, OTA update channel, `aginx-update check/apply`, and GitHub Release checks
//! - Live `baize-hwcheck --json` hardware tier receipt & whitelisted service restart / reboot

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

pub const ENV_FILE_PATH: &str = "/etc/aginx/env";
pub const CONFIG_TOML_PATH: &str = "/etc/aginx/config.toml";
pub const UPDATE_CHANNEL_PATH: &str = "/etc/aginx/update-channel";
pub const PLATFORM_JSON_PATH: &str = "/etc/aginx/platform.json";
pub const VERSION_FILE_PATH: &str = "/etc/aginx-version";
const DEFAULT_BRAIN_URL: &str = "https://brain.aginx.net";

pub use crate::settings_update::{
    probe_local_diting, settings_save_gh_mirror, settings_update_check,
    settings_update_diting_direct, settings_update_platform_direct,
};

const RESTARTABLE_SERVICES: &[&str] = &[
    "aginx-agent",
    "aginx-channels",
    "diting",
    "aginx-voice",
    "aginx-term",
];

/// Mask a secret key before returning status to the WebView (raw keys never leave Rust).
pub fn mask_secret(secret: &str) -> String {
    let s = secret.trim();
    if s.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= 8 {
        return "••••".to_string();
    }
    let head: String = chars.iter().take(4).collect();
    let tail: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{head}••••{tail}")
}

/// Build an OpenAI-compatible Chat Completions URL without duplicating `/v1`.
pub fn completions_url(base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    if base.ends_with("/chat/completions") {
        return base.to_string();
    }
    let last_seg = base.rsplit('/').next().unwrap_or("");
    let is_version_seg = last_seg.len() >= 2
        && last_seg.starts_with('v')
        && last_seg[1..].bytes().all(|b| b.is_ascii_digit());
    if is_version_seg {
        format!("{base}/chat/completions")
    } else {
        format!("{base}/v1/chat/completions")
    }
}

pub fn is_local_endpoint(base_url: &str) -> bool {
    let stripped = base_url
        .trim()
        .to_ascii_lowercase()
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .to_string();
    let host_port = stripped.split('/').next().unwrap_or("");
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host.starts_with("192.168.")
        || host.starts_with("10.")
        || host.ends_with(".local")
        || (host.starts_with("172.")
            && host
                .split('.')
                .nth(1)
                .and_then(|s| s.parse::<u8>().ok())
                .is_some_and(|n| (16..=31).contains(&n)))
}

pub fn detect_provider(base_url: &str) -> &'static str {
    let u = base_url.trim().to_ascii_lowercase();
    if u.is_empty() || u.contains("brain.aginx.net") {
        "aginxbrain"
    } else if u.contains("api.deepseek.com") {
        "deepseek"
    } else if u.contains("api.moonshot.cn") || u.contains("api.moonshot.ai") || u.contains("api.kimi.com") {
        "kimi"
    } else if u.contains("api.minimaxi.com") || u.contains("api.minimax.io") || u.contains("api.minimax.chat") {
        "minimax"
    } else if u.contains("api.xiaomimimo.com") {
        "mimo"
    } else if u.contains("api.siliconflow.cn") || u.contains("siliconflow.com") {
        "siliconflow"
    } else if u.contains("dashscope.aliyuncs.com") {
        "qwen"
    } else if u.contains("openrouter.ai") {
        "openrouter"
    } else if u.contains("api.openai.com") {
        "openai"
    } else if u.contains("open.bigmodel.cn") {
        "zhipu"
    } else if u.contains(":11434") || is_local_endpoint(&u) {
        "ollama"
    } else {
        "custom"
    }
}

/// Read configured proxy env vars from `/etc/aginx/env` for TUI child processes (`pty.rs`).
/// Automatically bypasses unreachable LAN proxies (`192.168.x.x` / `10.x.x.x`) when only 4G is up.
pub fn configured_tui_proxy_env() -> Option<Vec<(String, String)>> {
    let map = parse_env_file(Path::new(ENV_FILE_PATH));
    let url = env_pick(&map, &["BAIZE_PROXY_URL", "HTTPS_PROXY", "ALL_PROXY"]);
    if url.is_empty() || baize_common::should_bypass_lan_proxy(&url) {
        return None;
    }
    let no_proxy = {
        let v = env_pick(&map, &["BAIZE_NO_PROXY", "NO_PROXY"]);
        if v.is_empty() {
            baize_common::DEFAULT_NO_PROXY.to_string()
        } else {
            v
        }
    };
    Some(vec![
        ("HTTPS_PROXY".into(), url.clone()),
        ("HTTP_PROXY".into(), url.clone()),
        ("ALL_PROXY".into(), url.clone()),
        ("https_proxy".into(), url.clone()),
        ("http_proxy".into(), url.clone()),
        ("all_proxy".into(), url),
        ("NO_PROXY".into(), no_proxy.clone()),
        ("no_proxy".into(), no_proxy),
    ])
}

pub(crate) fn build_http_client_for(
    env_map: &BTreeMap<String, String>,
    target_url: &str,
    timeout_secs: u64,
    is_llm_call: bool,
) -> Result<reqwest::blocking::Client, String> {
    let mut b = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(8));

    let proxy_for_llm = env_pick(env_map, &["BAIZE_PROXY_FOR_LLM"]);
    let allow_proxy = !is_llm_call || !matches!(proxy_for_llm.as_str(), "0" | "false" | "off" | "no");
    if allow_proxy {
        let proxy_url = env_pick(env_map, &["BAIZE_PROXY_URL", "HTTPS_PROXY", "ALL_PROXY"]);
        if !proxy_url.is_empty() && !baize_common::should_bypass_lan_proxy(&proxy_url) {
            let no_proxy = {
                let v = env_pick(env_map, &["BAIZE_NO_PROXY", "NO_PROXY"]);
                if v.is_empty() {
                    baize_common::DEFAULT_NO_PROXY.to_string()
                } else {
                    v
                }
            };
            let always_direct = baize_common::host_matches_no_proxy(target_url, "duphub.com,*.duphub.com");
            if !always_direct && !baize_common::host_matches_no_proxy(target_url, &no_proxy) {
                let p = reqwest::Proxy::all(&proxy_url)
                    .map_err(|e| format!("代理地址无效（{proxy_url}）：{e}"))?;
                b = b.proxy(p);
            }
        }
    }
    b.build().map_err(|e| format!("初始化 HTTP 客户端失败：{e}"))
}

/// Parse `KEY=VALUE` lines from an env file (ignores blanks and `#` comments).
pub fn parse_env_file(path: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Ok(raw) = fs::read_to_string(path) else {
        return map;
    };
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let body = trimmed.strip_prefix("export ").unwrap_or(trimmed).trim();
        let Some((k, v)) = body.split_once('=') else {
            continue;
        };
        let key = k.trim();
        if key.is_empty() {
            continue;
        }
        let mut val = v.trim().to_string();
        if val.len() >= 2
            && ((val.starts_with('"') && val.ends_with('"'))
                || (val.starts_with('\'') && val.ends_with('\'')))
        {
            val = val[1..val.len() - 1].to_string();
        }
        map.insert(key.to_string(), val);
    }
    map
}

fn validate_env_value(name: &str, val: &str) -> Result<(), String> {
    if val.contains('\n') || val.contains('\r') || val.contains('\0') {
        return Err(format!("配置项 {name} 包含非法换行或控制字符"));
    }
    Ok(())
}

/// Atomically merge key updates into `path` (preserving comments & unrelated variables,
/// enforcing `0600` permissions on Unix). `None` removes the key; `Some(v)` sets `KEY=v`.
pub fn update_env_file(path: &Path, updates: &[(&str, Option<&str>)]) -> Result<(), String> {
    for &(k, v) in updates {
        if k.is_empty()
            || !k
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(format!("非法环境变量名：{k}"));
        }
        if let Some(val) = v {
            validate_env_value(k, val)?;
        }
    }

    let existing = fs::read_to_string(path).unwrap_or_else(|_| "HOME=/home\n".to_string());
    let mut pending: BTreeMap<&str, Option<&str>> = updates.iter().copied().collect();
    let mut out_lines: Vec<String> = Vec::new();

    for line in existing.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            out_lines.push(line.to_string());
            continue;
        }
        let body = trimmed.strip_prefix("export ").unwrap_or(trimmed).trim();
        if let Some((k, _)) = body.split_once('=') {
            let key = k.trim();
            if let Some(new_val) = pending.remove(key) {
                if let Some(val) = new_val {
                    out_lines.push(format!("{key}={val}"));
                }
                continue;
            }
        }
        out_lines.push(line.to_string());
    }

    for (key, new_val) in pending {
        if let Some(val) = new_val {
            out_lines.push(format!("{key}={val}"));
        }
    }

    let mut content = out_lines.join("\n");
    if !content.ends_with('\n') {
        content.push('\n');
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    static ENV_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let seq = ENV_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("env.tmp.{}.{seq}", std::process::id()));
    {
        use std::io::Write;
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts
            .open(&tmp)
            .map_err(|e| format!("创建临时配置失败：{e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = f.set_permissions(fs::Permissions::from_mode(0o600));
        }
        f.write_all(content.as_bytes())
            .map_err(|e| format!("写入临时配置失败：{e}"))?;
        let _ = f.sync_all();
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("原子落盘配置失败：{e}")
    })?;
    Ok(())
}

pub(crate) fn env_pick(file_map: &BTreeMap<String, String>, keys: &[&str]) -> String {
    for k in keys {
        if let Some(v) = file_map.get(*k) {
            let t = v.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
        if let Ok(v) = std::env::var(k) {
            let t = v.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    String::new()
}

/// Active model label for the desktop status bar (`ui_config.rs`).
pub fn active_model_badge() -> Option<String> {
    let map = parse_env_file(Path::new(ENV_FILE_PATH));
    let m = env_pick(&map, &["BAIZE_LLM_MODEL", "AGINXBRAIN_MODEL", "OPENAI_MODEL"]);
    if m.is_empty() {
        return None;
    }
    let short = m.rsplit('/').next().unwrap_or(&m);
    let trimmed: String = short.chars().take(18).collect();
    Some(trimmed.to_ascii_uppercase())
}

pub(crate) fn find_bin(candidates: &[&str]) -> Option<PathBuf> {
    for c in candidates {
        let p = Path::new(c);
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    None
}

pub(crate) fn run_cmd_capture(bin: &Path, args: &[&str]) -> Result<(i32, String), String> {
    let out = Command::new(bin)
        .args(args)
        .output()
        .map_err(|e| format!("执行 {} 失败：{e}", bin.display()))?;
    let code = out.status.code().unwrap_or(-1);
    let mut text = String::from_utf8_lossy(&out.stdout).to_string();
    let err = String::from_utf8_lossy(&out.stderr);
    if !err.trim().is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&err);
    }
    Ok((code, text.trim().to_string()))
}

fn read_voice_toml_field(home: &Path, key: &str) -> String {
    let p = home.join("ui/voice.toml");
    let Ok(raw) = fs::read_to_string(&p) else {
        return String::new();
    };
    let Ok(val) = raw.parse::<toml::Value>() else {
        return String::new();
    };
    val.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string()
}

fn read_service_states() -> Value {
    let Some(svc_bin) = find_bin(&["/usr/bin/aginx-svc", "/var/bin/aginx-svc"]) else {
        return json!([]);
    };
    let Ok((_, out)) = run_cmd_capture(&svc_bin, &["list"]) else {
        return json!([]);
    };
    let mut rows = Vec::new();
    for line in out.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 && RESTARTABLE_SERVICES.contains(&parts[0]) {
            rows.push(json!({
                "name": parts[0],
                "state": parts[1],
                "detail": parts[2..].join(" "),
            }));
        }
    }
    Value::Array(rows)
}

fn read_mem_summary() -> (u64, u64) {
    let Ok(raw) = fs::read_to_string("/proc/meminfo") else {
        return (0, 0);
    };
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    for line in raw.lines() {
        let mut it = line.split_whitespace();
        let Some(k) = it.next() else { continue };
        let Some(v) = it.next().and_then(|s| s.parse::<u64>().ok()) else {
            continue;
        };
        if k == "MemTotal:" {
            total_kb = v;
        } else if k == "MemAvailable:" {
            avail_kb = v;
        }
    }
    (total_kb / 1024, avail_kb / 1024)
}

fn read_net_ip() -> String {
    let Ok(out) = Command::new("ip").args(["-4", "addr", "show"]).output() else {
        return String::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("inet ") {
            let ip = rest.split('/').next().unwrap_or("").trim();
            if !ip.is_empty() && !ip.starts_with("127.") {
                return ip.to_string();
            }
        }
    }
    String::new()
}

pub fn settings_overview(home: &Path) -> Value {
    let env_map = parse_env_file(Path::new(ENV_FILE_PATH));
    let base_url_raw = env_pick(&env_map, &["BAIZE_LLM_URL", "AGINXBRAIN_URL", "OPENAI_BASE_URL"]);
    let base_url = if base_url_raw.is_empty() {
        DEFAULT_BRAIN_URL.to_string()
    } else {
        base_url_raw
    };
    let provider = detect_provider(&base_url);
    let is_first_party = provider == "aginxbrain";
    let raw_key = if is_first_party {
        env_pick(&env_map, &["BAIZE_LLM_API_KEY", "AGINXBRAIN_API_KEY", "OPENAI_API_KEY"])
    } else {
        env_pick(&env_map, &["BAIZE_LLM_API_KEY", "OPENAI_API_KEY", "AGINXBRAIN_API_KEY"])
    };
    let model_raw = env_pick(&env_map, &["BAIZE_LLM_MODEL", "AGINXBRAIN_MODEL", "OPENAI_MODEL"]);
    let model = if model_raw.is_empty() {
        "opus".to_string()
    } else {
        model_raw
    };
    let fast_model = env_pick(&env_map, &["BAIZE_FAST_MODEL", "AGINXBRAIN_FAST_MODEL"]);

    let sf_key = env_pick(&env_map, &["SILICONFLOW_API_KEY"]);
    let groq_key = env_pick(&env_map, &["GROQ_API_KEY"]);
    let asr_provider = {
        let p = read_voice_toml_field(home, "asr_provider");
        if p.is_empty() { "auto".to_string() } else { p }
    };

    let proxy_url = env_pick(&env_map, &["BAIZE_PROXY_URL", "HTTPS_PROXY", "ALL_PROXY"]);
    let proxy_no_proxy = {
        let v = env_pick(&env_map, &["BAIZE_NO_PROXY", "NO_PROXY"]);
        if v.is_empty() {
            baize_common::DEFAULT_NO_PROXY.to_string()
        } else {
            v
        }
    };
    let proxy_for_llm = !matches!(
        env_pick(&env_map, &["BAIZE_PROXY_FOR_LLM"]).as_str(),
        "0" | "false" | "off" | "no"
    );
    let local_aginx_proxy_open =
        baize_common::local_socks_proxy_open(baize_common::DEFAULT_SOCKS_PROXY_ADDR);

    let version_str = fs::read_to_string(VERSION_FILE_PATH)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let platform_json: Value = fs::read_to_string(PLATFORM_JSON_PATH)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let update_channel = fs::read_to_string(UPDATE_CHANNEL_PATH)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let has_updater = find_bin(&["/var/bin/aginx-update", "/usr/bin/aginx-update"]).is_some();
    let has_hwcheck = find_bin(&["/usr/bin/baize-hwcheck", "/var/bin/baize-hwcheck"]).is_some();

    let device_info = match hwd::from_path(&hwd::default_path()) {
        Ok(d) => json!({
            "codename": d.device.name,
            "model": d.device.model,
            "soc": d.device.soc,
            "boot_style": d.device.boot_style,
            "shell_mode": d.capabilities().shell_mode.as_str(),
            "declared_tier": d.declared_tier().as_str(),
        }),
        Err(_) => json!({
            "codename": "unknown",
            "model": "Linux ARM64",
            "soc": "-",
            "boot_style": "-",
            "shell_mode": "phone",
            "declared_tier": "tier0",
        }),
    };

    let kernel = Command::new("uname")
        .arg("-r")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let (mem_total_mb, mem_avail_mb) = read_mem_summary();

    let gh_mirror = env_pick(&env_map, &["BAIZE_GH_MIRROR"]);
    let relay_info = read_relay_overview(home, Path::new(CONFIG_TOML_PATH));
    let diting_info = probe_local_diting(Path::new("/"));
    let wifi_info = crate::settings_wifi::wifi_status(Path::new(crate::settings_wifi::WIFI_CONF_PATH));
    let cellular_info = crate::settings_cellular::cellular_status_json(Path::new(
        crate::settings_cellular::CELLULAR_CONF_PATH,
    ));
    let power_info = crate::power_host::power_status_json(home);

    json!({
        "wifi": wifi_info,
        "cellular": cellular_info,
        "power": power_info,
        "llm": {
            "provider": provider,
            "base_url": base_url,
            "endpoint_preview": completions_url(&base_url),
            "model": model,
            "fast_model": fast_model,
            "api_key_set": !raw_key.is_empty(),
            "api_key_masked": mask_secret(&raw_key),
            "is_local": is_local_endpoint(&base_url),
        },
        "voice": {
            "asr_provider": asr_provider,
            "siliconflow_set": !sf_key.is_empty(),
            "siliconflow_masked": mask_secret(&sf_key),
            "groq_set": !groq_key.is_empty(),
            "groq_masked": mask_secret(&groq_key),
        },
        "proxy": {
            "enabled": !proxy_url.is_empty(),
            "url": proxy_url,
            "no_proxy": proxy_no_proxy,
            "for_llm": proxy_for_llm,
            "local_aginx_proxy_open": local_aginx_proxy_open,
            "lan_bypassed": !proxy_url.is_empty() && baize_common::should_bypass_lan_proxy(&proxy_url),
        },
        "relay": relay_info,
        "diting": diting_info,
        "system": {
            "version": version_str,
            "platform_commit": platform_json.get("commit").and_then(|v| v.as_str()).unwrap_or(""),
            "platform_profile": platform_json.get("profile").and_then(|v| v.as_str()).unwrap_or(""),
            "update_channel": update_channel,
            "gh_mirror": gh_mirror,
            "has_updater": has_updater,
            "has_hwcheck": has_hwcheck,
            "kernel": kernel,
            "ip": read_net_ip(),
            "mem_total_mb": mem_total_mb,
            "mem_avail_mb": mem_avail_mb,
            "device": device_info,
            "services": read_service_states(),
        }
    })
}

fn validate_host_or_domain(label: &str, raw: &str) -> Result<String, String> {
    let s = raw
        .trim()
        .trim_start_matches("agent://")
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("relay://")
        .split('/')
        .next()
        .unwrap_or("")
        .trim();
    if s.is_empty() {
        return Err(format!("{label} 不能为空"));
    }
    if s.chars().any(|c| c.is_whitespace() || c.is_control())
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']'))
    {
        return Err(format!("{label} 格式无效：{s}"));
    }
    Ok(s.to_string())
}

pub fn read_relay_overview(home: &Path, config_path: &Path) -> Value {
    let agent_uri =
        baize_common::jianmu::service::resolve_my_agent_base_uri_with_sys(home, config_path);
    let raw = fs::read_to_string(config_path).unwrap_or_default();
    let parsed: Option<toml::Value> = toml::from_str(&raw).ok();
    let tbl = parsed
        .as_ref()
        .and_then(|v| v.get("relay"))
        .and_then(|v| v.as_table());

    let mut mode = "off".to_string();
    let mut direct_host = String::new();
    let mut domain = String::new();
    let mut id = String::new();
    let mut secret = String::new();

    if let Some(r) = tbl {
        let disabled = r.get("enabled").and_then(|v| v.as_bool()) == Some(false)
            || r.get("mode").and_then(|v| v.as_str()).map(str::trim) == Some("off");
        id = r
            .get("id")
            .or_else(|| r.get("subdomain"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        domain = r
            .get("domain")
            .or_else(|| r.get("server"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        secret = r
            .get("device_secret")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        let explicit_mode = r
            .get("mode")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        if disabled {
            mode = "off".to_string();
        } else if explicit_mode == "direct"
            || (id.is_empty() && !agent_uri.is_empty())
        {
            mode = "direct".to_string();
            direct_host = agent_uri
                .trim_start_matches("agent://")
                .split('/')
                .next()
                .unwrap_or(&domain)
                .to_string();
        } else if !id.is_empty() || !domain.is_empty() || !agent_uri.is_empty() {
            mode = "relay".to_string();
            if domain.is_empty() && !id.is_empty() {
                domain = "relay.aginx.net".to_string();
            }
        }
    } else if !agent_uri.is_empty() {
        mode = "direct".to_string();
        direct_host = agent_uri
            .trim_start_matches("agent://")
            .split('/')
            .next()
            .unwrap_or("")
            .to_string();
    }

    json!({
        "mode": mode,
        "enabled": mode != "off" && !agent_uri.is_empty(),
        "agent_uri": agent_uri,
        "direct_host": direct_host,
        "domain": domain,
        "id": id,
        "secret_set": !secret.is_empty(),
        "secret_masked": mask_secret(&secret),
    })
}

/// Configure `agent://` direct static IP/domain or custom `aginx-relay` server in `/etc/aginx/config.toml`
/// while preserving all unrelated tables (`[server]`, `[auth]`, etc.) and enforcing `0600` permissions.
pub fn settings_save_relay(
    config_path: &Path,
    mode: &str,
    direct_host: &str,
    domain: &str,
    device_id: &str,
    device_secret: Option<&str>,
    restart_gateway: bool,
) -> Result<Value, String> {
    let mut root_tbl: toml::map::Map<String, toml::Value> = fs::read_to_string(config_path)
        .ok()
        .and_then(|s| toml::from_str::<toml::Value>(&s).ok())
        .and_then(|v| v.as_table().cloned())
        .unwrap_or_default();

    let existing_secret = root_tbl
        .get("relay")
        .and_then(|v| v.as_table())
        .and_then(|t| t.get("device_secret"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let clean_mode = mode.trim();
    let resulting_uri: String;

    match clean_mode {
        "off" | "" => {
            root_tbl.remove("relay");
            resulting_uri = String::new();
        }
        "direct" => {
            let host = validate_host_or_domain("固定 IP 或域名", direct_host)?;
            resulting_uri = format!("agent://{host}/system");
            let mut r = toml::map::Map::new();
            r.insert("mode".into(), toml::Value::String("direct".into()));
            r.insert("domain".into(), toml::Value::String(host));
            r.insert("agent_uri".into(), toml::Value::String(resulting_uri.clone()));
            root_tbl.insert("relay".into(), toml::Value::Table(r));
        }
        "relay" => {
            let dom = validate_host_or_domain("中继服务器域名或 IP", domain)?;
            let id = device_id.trim();
            if id.is_empty()
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            {
                return Err("设备 ID 只能包含字母、数字、- 和 _，且不能为空".into());
            }
            let final_secret = match device_secret.map(str::trim) {
                Some("__CLEAR__") => String::new(),
                Some(s) if !s.is_empty() => {
                    if s.chars().any(|c| c.is_whitespace() || c.is_control()) {
                        return Err("中继设备密钥不能包含空格或控制字符".into());
                    }
                    s.to_string()
                }
                _ => existing_secret,
            };
            resulting_uri = format!("agent://{id}.{dom}/system");
            let mut r = toml::map::Map::new();
            r.insert("mode".into(), toml::Value::String("relay".into()));
            r.insert("id".into(), toml::Value::String(id.to_string()));
            r.insert("domain".into(), toml::Value::String(dom));
            r.insert("agent_uri".into(), toml::Value::String(resulting_uri.clone()));
            if !final_secret.is_empty() {
                r.insert("device_secret".into(), toml::Value::String(final_secret));
            }
            root_tbl.insert("relay".into(), toml::Value::Table(r));
        }
        other => return Err(format!("不支持的互联模式：{other}")),
    }

    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    let rendered = toml::to_string_pretty(&toml::Value::Table(root_tbl))
        .map_err(|e| format!("序列化 config.toml 失败：{e}"))?;
    let tmp = config_path.with_extension(format!("toml.tmp.{}", std::process::id()));
    fs::write(&tmp, rendered.as_bytes()).map_err(|e| format!("写入临时配置失败：{e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, config_path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("原子保存 config.toml 失败：{e}")
    })?;

    if restart_gateway
        && let Some(svc) = find_bin(&["/usr/bin/aginx-svc", "/var/bin/aginx-svc"])
    {
        let _ = Command::new(svc).args(["restart", "aginx-gateway"]).status();
    }

    Ok(json!({
        "saved": true,
        "mode": if clean_mode.is_empty() { "off" } else { clean_mode },
        "agent_uri": resulting_uri,
    }))
}

pub fn settings_save_llm(
    env_path: &Path,
    base_url: &str,
    model: &str,
    fast_model: &str,
    api_key: Option<&str>,
    restart_agent: bool,
) -> Result<Value, String> {
    let url = base_url.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("API 地址必须以 https:// 或 http:// 开头".into());
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("API 地址不能包含空格或控制字符".into());
    }
    let mdl = model.trim();
    if mdl.is_empty() {
        return Err("模型名称不能为空（例如 deepseek-chat / Qwen/Qwen2.5-72B-Instruct）".into());
    }
    if mdl.chars().any(|c| c.is_control()) {
        return Err("模型名称包含非法控制字符".into());
    }
    let fm = fast_model.trim();
    if fm.chars().any(|c| c.is_control()) {
        return Err("快速模型名称包含非法控制字符".into());
    }

    let mut updates: Vec<(&str, Option<&str>)> = vec![
        ("BAIZE_LLM_URL", Some(url)),
        ("BAIZE_LLM_MODEL", Some(mdl)),
        ("BAIZE_FAST_MODEL", if fm.is_empty() { None } else { Some(fm) }),
    ];

    if let Some(k) = api_key {
        let kt = k.trim();
        if kt == "__CLEAR__" {
            updates.push(("BAIZE_LLM_API_KEY", None));
        } else if !kt.is_empty() {
            updates.push(("BAIZE_LLM_API_KEY", Some(kt)));
        }
    }

    update_env_file(env_path, &updates)?;

    let mut restarted = false;
    if restart_agent
        && let Some(svc) = find_bin(&["/usr/bin/aginx-svc", "/var/bin/aginx-svc"])
    {
        restarted = Command::new(svc)
            .args(["restart", "aginx-agent"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    }

    Ok(json!({
        "saved": true,
        "restarted": restarted,
        "provider": detect_provider(url),
        "endpoint": completions_url(url),
        "model": mdl,
    }))
}

pub fn settings_test_llm(
    env_path: &Path,
    base_url: &str,
    model: &str,
    api_key_override: Option<&str>,
) -> Result<Value, String> {
    let env_map = parse_env_file(env_path);
    let url = {
        let u = base_url.trim();
        if !u.is_empty() {
            u.to_string()
        } else {
            let saved = env_pick(&env_map, &["BAIZE_LLM_URL", "AGINXBRAIN_URL", "OPENAI_BASE_URL"]);
            if saved.is_empty() {
                DEFAULT_BRAIN_URL.to_string()
            } else {
                saved
            }
        }
    };
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("API 地址必须以 https:// 或 http:// 开头".into());
    }
    let mdl = {
        let m = model.trim();
        if !m.is_empty() {
            m.to_string()
        } else {
            let saved = env_pick(&env_map, &["BAIZE_LLM_MODEL", "AGINXBRAIN_MODEL", "OPENAI_MODEL"]);
            if saved.is_empty() { "opus".to_string() } else { saved }
        }
    };
    let key = match api_key_override.map(str::trim).filter(|s| !s.is_empty() && *s != "__CLEAR__") {
        Some(k) => k.to_string(),
        None => {
            if detect_provider(&url) == "aginxbrain" {
                env_pick(&env_map, &["BAIZE_LLM_API_KEY", "AGINXBRAIN_API_KEY", "OPENAI_API_KEY"])
            } else {
                env_pick(&env_map, &["BAIZE_LLM_API_KEY", "OPENAI_API_KEY", "AGINXBRAIN_API_KEY"])
            }
        }
    };
    if key.is_empty() && !is_local_endpoint(&url) {
        return Err("请先填入 API Key 再测试连接（本地 Ollama 无需 Key）".into());
    }

    let endpoint = completions_url(&url);
    let client = build_http_client_for(&env_map, &endpoint, 15, true)?;

    let body = json!({
        "model": mdl,
        "messages": [{"role": "user", "content": "Reply with OK only."}],
        "max_tokens": 16,
        "stream": false
    });
    let started = Instant::now();
    let mut req = client.post(&endpoint).json(&body);
    if !key.is_empty() {
        req = req.bearer_auth(&key);
    }
    let resp = req
        .send()
        .map_err(|e| format!("连接失败（{endpoint}）：{e}"))?;
    let latency_ms = started.elapsed().as_millis() as u64;
    let status = resp.status().as_u16();
    let raw = resp.text().unwrap_or_default();
    if !(200..300).contains(&status) {
        let snippet: String = raw.chars().take(240).collect();
        return Err(format!("HTTP {status}：{snippet}"));
    }
    let parsed: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    let reply = parsed
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("OK")
        .chars()
        .take(80)
        .collect::<String>();

    Ok(json!({
        "ok": true,
        "status": status,
        "latency_ms": latency_ms,
        "endpoint": endpoint,
        "model": mdl,
        "reply": reply,
    }))
}

pub fn settings_save_voice(
    home: &Path,
    env_path: &Path,
    asr_provider: &str,
    siliconflow_key: Option<&str>,
    groq_key: Option<&str>,
) -> Result<Value, String> {
    let provider = match asr_provider.trim() {
        "" | "auto" => "auto",
        "siliconflow" => "siliconflow",
        "groq" => "groq",
        "openai" => "openai",
        "local" => "local",
        other => return Err(format!("不支持的语音识别引擎：{other}")),
    };

    let mut updates: Vec<(&str, Option<&str>)> = Vec::new();
    if let Some(k) = siliconflow_key {
        let kt = k.trim();
        if kt == "__CLEAR__" {
            updates.push(("SILICONFLOW_API_KEY", None));
        } else if !kt.is_empty() {
            updates.push(("SILICONFLOW_API_KEY", Some(kt)));
        }
    }
    if let Some(k) = groq_key {
        let kt = k.trim();
        if kt == "__CLEAR__" {
            updates.push(("GROQ_API_KEY", None));
        } else if !kt.is_empty() {
            updates.push(("GROQ_API_KEY", Some(kt)));
        }
    }
    if !updates.is_empty() {
        update_env_file(env_path, &updates)?;
    }

    // Update only `asr_provider` in `/home/ui/voice.toml` (never store any API key there).
    let voice_path = home.join("ui/voice.toml");
    let mut table: toml::map::Map<String, toml::Value> = fs::read_to_string(&voice_path)
        .ok()
        .and_then(|s| s.parse::<toml::Value>().ok())
        .and_then(|v| v.as_table().cloned())
        .unwrap_or_default();
    table.insert(
        "asr_provider".into(),
        toml::Value::String(provider.to_string()),
    );
    if let Some(parent) = voice_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let rendered = toml::to_string_pretty(&toml::Value::Table(table))
        .map_err(|e| format!("序列化 voice.toml 失败：{e}"))?;
    fs::write(&voice_path, rendered).map_err(|e| format!("保存 voice.toml 失败：{e}"))?;

    if let Some(svc) = find_bin(&["/usr/bin/aginx-svc", "/var/bin/aginx-svc"]) {
        let _ = Command::new(svc).args(["restart", "aginx-voice"]).status();
    }
    Ok(json!({ "saved": true, "asr_provider": provider }))
}

pub fn settings_update_channel_save(channel_path: &Path, url: &str) -> Result<Value, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        let _ = fs::remove_file(channel_path);
        return Ok(json!({ "saved": true, "channel": "" }));
    }
    if !trimmed.starts_with("https://") {
        return Err("OTA 频道地址必须以 https:// 开头".into());
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("OTA 频道地址不能包含空格或控制字符".into());
    }
    if let Some(parent) = channel_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    fs::write(channel_path, format!("{trimmed}\n")).map_err(|e| format!("写入频道失败：{e}"))?;
    Ok(json!({ "saved": true, "channel": trimmed }))
}

pub fn settings_update_apply() -> Result<Value, String> {
    let Some(upd) = find_bin(&["/var/bin/aginx-update", "/usr/bin/aginx-update"]) else {
        return Err("未找到 aginx-update；社区 pmos-ride 机型请下载最新 baize-platform-aarch64.tar.gz 覆盖升级".into());
    };
    let channel = fs::read_to_string(UPDATE_CHANNEL_PATH)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if channel.is_empty() {
        return Err("尚未配置 /etc/aginx/update-channel，无法执行 A/B 签名升级".into());
    }
    let (code, out) = run_cmd_capture(&upd, &["apply", &channel])?;
    if code != 0 {
        return Err(format!("升级未完成（exit={code}）：{out}"));
    }
    Ok(json!({ "ok": true, "output": out }))
}

pub fn settings_save_proxy(
    env_path: &Path,
    url: &str,
    no_proxy: &str,
    for_llm: bool,
    restart_agent: bool,
) -> Result<Value, String> {
    let clean_url = baize_common::validate_proxy_url(url)?;
    let clean_no_proxy = no_proxy.trim();
    if clean_no_proxy.chars().any(|c| c.is_control()) {
        return Err("NO_PROXY 包含非法控制字符".into());
    }
    let effective_no_proxy = if clean_no_proxy.is_empty() {
        baize_common::DEFAULT_NO_PROXY
    } else {
        clean_no_proxy
    };

    if clean_url.is_empty() {
        update_env_file(
            env_path,
            &[
                ("BAIZE_PROXY_URL", None),
                ("BAIZE_NO_PROXY", None),
                ("BAIZE_PROXY_FOR_LLM", None),
                ("HTTP_PROXY", None),
                ("HTTPS_PROXY", None),
                ("ALL_PROXY", None),
                ("NO_PROXY", None),
                ("http_proxy", None),
                ("https_proxy", None),
                ("all_proxy", None),
                ("no_proxy", None),
            ],
        )?;
    } else {
        let llm_flag = if for_llm { "1" } else { "0" };
        update_env_file(
            env_path,
            &[
                ("BAIZE_PROXY_URL", Some(clean_url.as_str())),
                ("BAIZE_NO_PROXY", Some(effective_no_proxy)),
                ("BAIZE_PROXY_FOR_LLM", Some(llm_flag)),
                ("HTTP_PROXY", Some(clean_url.as_str())),
                ("HTTPS_PROXY", Some(clean_url.as_str())),
                ("ALL_PROXY", Some(clean_url.as_str())),
                ("NO_PROXY", Some(effective_no_proxy)),
                ("http_proxy", Some(clean_url.as_str())),
                ("https_proxy", Some(clean_url.as_str())),
                ("all_proxy", Some(clean_url.as_str())),
                ("no_proxy", Some(effective_no_proxy)),
            ],
        )?;
    }

    let mut restarted = false;
    if restart_agent
        && let Some(svc) = find_bin(&["/usr/bin/aginx-svc", "/var/bin/aginx-svc"])
    {
        restarted = Command::new(svc)
            .args(["restart", "aginx-agent"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    }

    Ok(json!({
        "saved": true,
        "enabled": !clean_url.is_empty(),
        "url": clean_url,
        "no_proxy": effective_no_proxy,
        "for_llm": for_llm,
        "restarted": restarted,
    }))
}

pub fn settings_test_proxy(env_path: &Path, url_override: &str) -> Result<Value, String> {
    let env_map = parse_env_file(env_path);
    let raw = if !url_override.trim().is_empty() {
        url_override.trim().to_string()
    } else {
        env_pick(&env_map, &["BAIZE_PROXY_URL", "HTTPS_PROXY", "ALL_PROXY"])
    };
    let clean_url = baize_common::validate_proxy_url(&raw)?;
    if clean_url.is_empty() {
        return Err("请先填入代理地址（例如 http://192.168.1.5:7890 或 socks5h://127.0.0.1:8800）".into());
    }
    if baize_common::should_bypass_lan_proxy(&clean_url) {
        return Err(format!(
            "当前仅使用 4G 移动网络，无法访问家里/局域网代理（{clean_url}）；已为你自动绕过并走 4G 直连，连回 Wi-Fi 后自动恢复"
        ));
    }
    let proxy = reqwest::Proxy::all(&clean_url)
        .map_err(|e| format!("代理地址无效：{e}"))?;
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .proxy(proxy)
        .timeout(Duration::from_secs(12))
        .connect_timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| format!("初始化代理客户端失败：{e}"))?;

    let probe_url = "https://api.github.com/zen";
    let started = Instant::now();
    let resp = client
        .get(probe_url)
        .header("User-Agent", "baize-settings")
        .send()
        .map_err(|e| format!("代理连接失败（{clean_url}）：{e}"))?;
    let latency_ms = started.elapsed().as_millis() as u64;
    let status = resp.status().as_u16();
    let body: String = resp.text().unwrap_or_default().trim().chars().take(100).collect();
    if !(200..400).contains(&status) {
        return Err(format!("代理已连上，但目标返回 HTTP {status}：{body}"));
    }
    Ok(json!({
        "ok": true,
        "proxy": clean_url,
        "target": probe_url,
        "status": status,
        "latency_ms": latency_ms,
        "preview": body,
    }))
}

pub fn settings_hwcheck() -> Result<Value, String> {
    let Some(bin) = find_bin(&["/usr/bin/baize-hwcheck", "/var/bin/baize-hwcheck"]) else {
        return Err("本机未安装 baize-hwcheck（请更新到 v0.1.1+ 通用平台包）".into());
    };
    let (code, out) = run_cmd_capture(&bin, &["--json"])?;
    if let Ok(parsed) = serde_json::from_str::<Value>(&out) {
        return Ok(parsed);
    }
    Err(format!("baize-hwcheck 输出解析失败（exit={code}）：{out}"))
}

pub fn settings_restart_service(name: &str) -> Result<Value, String> {
    let trimmed = name.trim();
    if !RESTARTABLE_SERVICES.contains(&trimmed) {
        return Err(format!("安全拦截：不允许重启未知服务 '{trimmed}'"));
    }
    let Some(svc) = find_bin(&["/usr/bin/aginx-svc", "/var/bin/aginx-svc"]) else {
        return Err("未找到 /usr/bin/aginx-svc".into());
    };
    let (code, out) = run_cmd_capture(&svc, &["restart", trimmed])?;
    if code != 0 {
        return Err(format!("重启 {trimmed} 失败：{out}"));
    }
    Ok(json!({ "ok": true, "service": trimmed, "output": out }))
}

pub fn settings_reboot(confirm: bool) -> Result<Value, String> {
    if !confirm {
        return Err("需要二次确认后才能重启设备".into());
    }
    let bin = find_bin(&["/usr/bin/aginx-reboot", "/sbin/reboot"])
        .ok_or_else(|| "未找到重启命令".to_string())?;
    let is_aginx = bin.to_string_lossy().contains("aginx-reboot");
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(600));
        let mut cmd = Command::new(bin);
        if is_aginx {
            cmd.arg("reboot");
        }
        let _ = cmd.status();
    });
    Ok(json!({ "ok": true, "rebooting": true }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_update_preserves_comments_and_unrelated_keys_and_masks_secrets() {
        let dir = std::env::temp_dir().join(format!("baize-settings-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let env_file = dir.join("env");
        fs::write(
            &env_file,
            "# keep comment\nHOME=/home\nSILICONFLOW_API_KEY=sk-sf-1234567890\nBAIZE_LLM_MODEL=old\n",
        )
        .unwrap();

        settings_save_llm(
            &env_file,
            "https://api.deepseek.com/v1",
            "deepseek-chat",
            "",
            Some("sk-ds-abcdef123456"),
            false,
        )
        .unwrap();

        let map = parse_env_file(&env_file);
        assert_eq!(map.get("HOME").map(String::as_str), Some("/home"));
        assert_eq!(
            map.get("SILICONFLOW_API_KEY").map(String::as_str),
            Some("sk-sf-1234567890")
        );
        assert_eq!(
            map.get("BAIZE_LLM_URL").map(String::as_str),
            Some("https://api.deepseek.com/v1")
        );
        assert_eq!(
            map.get("BAIZE_LLM_MODEL").map(String::as_str),
            Some("deepseek-chat")
        );
        assert_eq!(
            map.get("BAIZE_LLM_API_KEY").map(String::as_str),
            Some("sk-ds-abcdef123456")
        );
        let raw = fs::read_to_string(&env_file).unwrap();
        assert!(raw.contains("# keep comment"));

        // Saving again with empty api_key MUST preserve existing key
        settings_save_llm(
            &env_file,
            "https://api.deepseek.com/v1",
            "deepseek-reasoner",
            "deepseek-chat",
            Some(""),
            false,
        )
        .unwrap();
        let map2 = parse_env_file(&env_file);
        assert_eq!(
            map2.get("BAIZE_LLM_API_KEY").map(String::as_str),
            Some("sk-ds-abcdef123456")
        );
        assert_eq!(
            map2.get("BAIZE_FAST_MODEL").map(String::as_str),
            Some("deepseek-chat")
        );

        // Masking never exposes full key
        assert_eq!(mask_secret("sk-ds-abcdef123456"), "sk-d••••3456");
        assert_eq!(mask_secret("short"), "••••");
        assert_eq!(mask_secret(""), "");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_rejects_bad_urls_injection_and_unknown_services() {
        let dir = std::env::temp_dir().join(format!("baize-settings-neg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let env_file = dir.join("env");

        assert!(settings_save_llm(&env_file, "ftp://evil", "m", "", None, false).is_err());
        assert!(settings_save_llm(&env_file, "https://ok.com\nEVIL=1", "m", "", None, false).is_err());
        assert!(settings_save_llm(&env_file, "https://ok.com", "", "", None, false).is_err());
        assert!(settings_save_llm(
            &env_file,
            "https://ok.com",
            "m",
            "",
            Some("sk-good\nEVIL=1"),
            false
        )
        .is_err());
        assert!(settings_update_channel_save(&dir.join("ch"), "http://insecure").is_err());
        assert!(settings_restart_service("sshd; rm -rf /").is_err());
        assert!(settings_reboot(false).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn provider_detection_and_completions_url_cover_mainstream_backends() {
        assert_eq!(detect_provider("https://api.deepseek.com/v1"), "deepseek");
        assert_eq!(detect_provider("https://api.moonshot.cn/v1"), "kimi");
        assert_eq!(detect_provider("https://api.moonshot.ai/v1"), "kimi");
        assert_eq!(detect_provider("https://api.minimaxi.com/v1"), "minimax");
        assert_eq!(detect_provider("https://api.minimax.io/v1"), "minimax");
        assert_eq!(detect_provider("https://api.xiaomimimo.com/v1"), "mimo");
        assert_eq!(detect_provider("https://api.siliconflow.cn/v1"), "siliconflow");
        assert_eq!(detect_provider("https://dashscope.aliyuncs.com/compatible-mode/v1"), "qwen");
        assert_eq!(detect_provider("https://openrouter.ai/api/v1"), "openrouter");
        assert_eq!(detect_provider("http://192.168.1.10:11434/v1"), "ollama");
        assert_eq!(detect_provider("https://brain.aginx.net"), "aginxbrain");
        assert_eq!(
            completions_url("https://api.deepseek.com/v1"),
            "https://api.deepseek.com/v1/chat/completions"
        );
        assert_eq!(
            completions_url("https://api.xiaomimimo.com/v1"),
            "https://api.xiaomimimo.com/v1/chat/completions"
        );
        assert_eq!(
            completions_url("https://brain.aginx.net"),
            "https://brain.aginx.net/v1/chat/completions"
        );
    }

    #[test]
    fn proxy_save_enable_disable_validation_and_no_proxy_bypass() {
        let dir = std::env::temp_dir().join(format!("baize-proxy-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let env_file = dir.join("env");
        fs::write(&env_file, "HOME=/home\n").unwrap();

        // Enable SOCKS5 proxy
        settings_save_proxy(
            &env_file,
            "socks5h://127.0.0.1:8800",
            "",
            true,
            false,
        )
        .unwrap();
        let m = parse_env_file(&env_file);
        assert_eq!(m.get("BAIZE_PROXY_URL").map(String::as_str), Some("socks5h://127.0.0.1:8800"));
        assert_eq!(m.get("HTTPS_PROXY").map(String::as_str), Some("socks5h://127.0.0.1:8800"));
        assert_eq!(m.get("BAIZE_PROXY_FOR_LLM").map(String::as_str), Some("1"));

        // Domestic LLMs bypass proxy while overseas endpoints use proxy
        let np = m.get("NO_PROXY").unwrap();
        assert!(baize_common::host_matches_no_proxy("https://api.deepseek.com/v1", np));
        assert!(baize_common::host_matches_no_proxy("https://api.moonshot.cn/v1", np));
        assert!(baize_common::host_matches_no_proxy("https://api.minimaxi.com/v1", np));
        assert!(baize_common::host_matches_no_proxy("https://api.xiaomimimo.com/v1", np));
        assert!(baize_common::host_matches_no_proxy("http://192.168.1.10:11434/v1", np));
        assert!(!baize_common::host_matches_no_proxy("https://api.openai.com/v1", np));
        assert!(!baize_common::host_matches_no_proxy("https://openrouter.ai/api/v1", np));

        // Disable proxy cleanly removes all proxy keys while keeping HOME
        settings_save_proxy(&env_file, "", "", true, false).unwrap();
        let m2 = parse_env_file(&env_file);
        assert_eq!(m2.get("HOME").map(String::as_str), Some("/home"));
        assert!(!m2.contains_key("BAIZE_PROXY_URL"));
        assert!(!m2.contains_key("HTTPS_PROXY"));

        // Negative: invalid scheme / injection rejected
        assert!(settings_save_proxy(&env_file, "ftp://1.2.3.4:21", "", true, false).is_err());
        assert!(settings_save_proxy(&env_file, "http://1.2.3.4:8080\nEVIL=1", "", true, false).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_relay_direct_static_ip_custom_domain_and_off() {
        let dir = std::env::temp_dir().join(format!("baize-settings-relay-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("config.toml");
        let home = dir.join("home");
        fs::create_dir_all(&home).unwrap();
        fs::write(&cfg, "[server]\naccess = \"private\"\n\n[auth]\njwt_secret = \"keep-me\"\n").unwrap();

        // 1. Direct static IP mode preserves [server] and [auth]
        let r1 = settings_save_relay(&cfg, "direct", "203.0.113.8:7788", "", "", None, false).unwrap();
        assert_eq!(r1["agent_uri"], "agent://203.0.113.8:7788/system");
        let ov1 = read_relay_overview(&home, &cfg);
        assert_eq!(ov1["mode"], "direct");
        assert_eq!(ov1["direct_host"], "203.0.113.8:7788");
        assert!(fs::read_to_string(&cfg).unwrap().contains("keep-me"));

        // 2. Self-hosted custom relay mode with secret preservation on blank update
        let r2 = settings_save_relay(&cfg, "relay", "", "relay.mycorp.io", "mybox", Some("sec-123456"), false).unwrap();
        assert_eq!(r2["agent_uri"], "agent://mybox.relay.mycorp.io/system");
        settings_save_relay(&cfg, "relay", "", "relay.mycorp.io", "mybox", Some(""), false).unwrap();
        let ov2 = read_relay_overview(&home, &cfg);
        assert_eq!(ov2["mode"], "relay");
        assert_eq!(ov2["domain"], "relay.mycorp.io");
        assert_eq!(ov2["secret_set"], true);

        // 3. Turn off removes [relay] cleanly while keeping [server] & [auth]
        settings_save_relay(&cfg, "off", "", "", "", None, false).unwrap();
        let ov3 = read_relay_overview(&home, &cfg);
        assert_eq!(ov3["mode"], "off");
        assert_eq!(ov3["agent_uri"], "");
        assert!(fs::read_to_string(&cfg).unwrap().contains("keep-me"));

        // Negative: bad host / bad id rejected
        assert!(settings_save_relay(&cfg, "direct", "bad host\nEVIL=1", "", "", None, false).is_err());
        assert!(settings_save_relay(&cfg, "relay", "", "relay.ok.io", "bad/id", None, false).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
