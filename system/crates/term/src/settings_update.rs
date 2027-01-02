//! Direct GitHub Release & custom-URL self-updaters for `baize` platform binaries
//! and the `diting` UI/browser engine (called exclusively from `settings_host`).
//!
//! Safety guarantees:
//! - Mandatory SHA-256 verification before unpacking a single byte (fail-closed)
//! - D14 contract check on platform tarballs (`platform.json` present, `device.toml` absent)
//! - Whitelist-only atomic file replacement (`write .tmp` -> `chmod` -> `rename(2)`)
//! - Never overwrites `/home` user memory/apps, `/etc/aginx/{device.toml,env,config.toml}`,
//!   `/etc/wifi.conf`, device-specific `aginx-cam-shot`/`aginx-net-join`, or Turnip wrappers
//! - Refuses accidental GPU -> CPU downgrade of `diting` when Turnip GPU mode is active

use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use flate2::read::GzDecoder;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tar::Archive;

use crate::settings_host::{
    build_http_client_for, env_pick, find_bin, parse_env_file, run_cmd_capture, update_env_file,
    ENV_FILE_PATH, UPDATE_CHANNEL_PATH,
};

const DEFAULT_RELEASE_HUB_URL: &str = "https://duphub.com/releases";
const BAIZE_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/yinnho/baize/releases/latest";
const DITING_LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/yinnho/diting/releases/latest";
const LOCAL_DITING_HEALTH_URL: &str = "http://127.0.0.1:8089/health";
const MAX_UPDATE_BYTES: usize = 160 * 1024 * 1024;
const MAX_TAR_ENTRY_BYTES: usize = 64 * 1024 * 1024;
const MAX_TAR_TOTAL_BYTES: usize = 256 * 1024 * 1024;

static UPDATE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
static ATOMIC_WRITE_SEQ: AtomicU64 = AtomicU64::new(1);

struct UpdateInFlightGuard;

impl UpdateInFlightGuard {
    fn acquire() -> Result<Self, String> {
        if UPDATE_IN_FLIGHT
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err("已有系统更新正在进行中，请稍候完成后重试".into());
        }
        Ok(Self)
    }
}

impl Drop for UpdateInFlightGuard {
    fn drop(&mut self) {
        UPDATE_IN_FLIGHT.store(false, Ordering::Release);
    }
}

/// Verify detached Ed25519 signature (`<file>.sig`, base64) against compiled-in `AGINX_PUBKEY_B64`.
pub fn verify_update_signature(bytes: &[u8], sig_b64: &str) -> Result<(), String> {
    aginx_sign::verify(bytes, sig_b64.trim())
        .map_err(|e| format!("Ed25519 签名校验失败（拒绝安装）：{e}"))
}

fn effective_release_hub(env_map: &std::collections::BTreeMap<String, String>) -> String {
    let custom = env_pick(env_map, &["BAIZE_RELEASE_HUB"]);
    if !custom.is_empty() {
        custom.trim_end_matches('/').to_string()
    } else {
        DEFAULT_RELEASE_HUB_URL.to_string()
    }
}

fn is_direct_domestic_hub(url: &str, hub_base: &str) -> bool {
    url.starts_with("https://duphub.com/")
        || (!hub_base.is_empty() && url.starts_with(hub_base))
}

fn parse_sha256_text(raw: &str) -> Result<String, String> {
    let token = raw
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "无效的 SHA-256 校验值（需要 64 位十六进制）：'{}'",
            raw.trim().chars().take(48).collect::<String>()
        ));
    }
    Ok(token)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

fn apply_gh_mirror(url: &str, mirror: &str) -> String {
    let m = mirror.trim().trim_end_matches('/');
    if m.is_empty() {
        return url.to_string();
    }
    if url.starts_with("https://github.com/") || url.starts_with("https://objects.githubusercontent.com/") {
        format!("{m}/{url}")
    } else {
        url.to_string()
    }
}

fn validate_https_or_http_url(label: &str, url: &str) -> Result<String, String> {
    let u = url.trim();
    let allow_http = std::env::var("BAIZE_ALLOW_INSECURE_HTTP").ok().as_deref() == Some("1");
    if !u.starts_with("https://") && !(allow_http && u.starts_with("http://")) {
        return Err(format!("{label} 必须使用 https://（禁止明文 http://）"));
    }
    if u.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("{label} 不能包含空格或控制字符"));
    }
    Ok(u.to_string())
}

/// Probe locally running `diting` version + whether Turnip GPU wrapper mode is active.
pub fn probe_local_diting(root_dir: &Path) -> Value {
    let gpu_bin = root_dir.join("var/lib/diting-gpu/diting-gpu");
    let turnip_so = root_dir.join("var/lib/diting-gpu/vulkan.turnip.so");
    let std_bin = root_dir.join("var/bin/diting");
    let gpu_mode = gpu_bin.is_file();
    let target_path = if gpu_mode {
        "/var/lib/diting-gpu/diting-gpu"
    } else {
        "/var/bin/diting"
    };

    let mut running = false;
    let mut version = String::new();
    let mut commit = String::new();
    let mut v8 = String::new();

    if let Ok(client) = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_millis(1200))
        .build()
        && let Ok(resp) = client.get(LOCAL_DITING_HEALTH_URL).send()
        && resp.status().is_success()
        && let Ok(v) = resp.json::<Value>()
    {
        running = true;
        version = v
            .get("version")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        commit = v
            .get("commit")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        v8 = v
            .get("v8")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
    }

    json!({
        "installed": gpu_bin.is_file() || std_bin.is_file(),
        "running": running,
        "version": version,
        "commit": commit,
        "v8": v8,
        "gpu_mode": gpu_mode,
        "has_turnip": turnip_so.is_file(),
        "target_path": target_path,
    })
}

fn fetch_json_direct(url: &str, timeout_secs: u64) -> Result<Value, String> {
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(6))
        .build()
        .map_err(|e| format!("初始化直连客户端失败：{e}"))?;
    let resp = client
        .get(url)
        .header("User-Agent", "baize-settings")
        .header("Accept", "application/json")
        .send()
        .map_err(|e| format!("无法连接 {url}：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("{url} 返回 HTTP {}", resp.status().as_u16()));
    }
    resp.json::<Value>()
        .map_err(|e| format!("解析 Release JSON 失败（{url}）：{e}"))
}

fn fetch_github_release_json(
    env_map: &std::collections::BTreeMap<String, String>,
    api_url: &str,
) -> Result<Value, String> {
    let client = build_http_client_for(env_map, api_url, 10, false)?;
    let resp = client
        .get(api_url)
        .header("User-Agent", "baize-settings")
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("无法连接 GitHub API：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub API 返回 HTTP {}", resp.status().as_u16()));
    }
    resp.json::<Value>()
        .map_err(|e| format!("解析 GitHub Release JSON 失败：{e}"))
}

/// Primary: DupHub domestic release hub (`https://duphub.com/releases/<project>/latest.json`, direct no-proxy).
/// Fallback: GitHub Releases API (with configured proxy if any).
fn fetch_latest_release(
    env_map: &std::collections::BTreeMap<String, String>,
    project: &str,
    github_api_url: &str,
) -> Result<(String, Value), String> {
    let hub = effective_release_hub(env_map);
    let hub_url = format!("{hub}/{project}/latest.json");
    match fetch_json_direct(&hub_url, 8) {
        Ok(v) => Ok(("duphub".to_string(), v)),
        Err(hub_err) => match fetch_github_release_json(env_map, github_api_url) {
            Ok(v) => Ok(("github".to_string(), v)),
            Err(gh_err) => Err(format!("DupHub（{hub_err}）与 GitHub（{gh_err}）均连接失败")),
        },
    }
}

fn find_asset<'a>(release: &'a Value, pred: impl Fn(&str) -> bool) -> Option<(String, String, u64)> {
    let arr = release.get("assets")?.as_array()?;
    for item in arr {
        let name = item.get("name")?.as_str()?;
        if pred(name) {
            let url = item.get("browser_download_url")?.as_str()?.to_string();
            let size = item.get("size").and_then(|s| s.as_u64()).unwrap_or(0);
            return Some((name.to_string(), url, size));
        }
    }
    None
}

pub fn settings_save_gh_mirror(env_path: &Path, mirror: &str) -> Result<Value, String> {
    let m = mirror.trim();
    if m.is_empty() {
        update_env_file(env_path, &[("BAIZE_GH_MIRROR", None)])?;
        return Ok(json!({ "saved": true, "gh_mirror": "" }));
    }
    let clean = validate_https_or_http_url("GitHub 下载加速前缀", m)?;
    let trimmed = clean.trim_end_matches('/').to_string();
    update_env_file(env_path, &[("BAIZE_GH_MIRROR", Some(trimmed.as_str()))])?;
    Ok(json!({ "saved": true, "gh_mirror": trimmed }))
}

pub fn settings_update_check() -> Result<Value, String> {
    let channel = fs::read_to_string(UPDATE_CHANNEL_PATH)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let ota_status = if let Some(upd) = find_bin(&["/var/bin/aginx-update", "/usr/bin/aginx-update"])
    {
        if channel.is_empty() {
            json!({
                "configured": false,
                "message": "未配置签名 A/B OTA 频道（日常可直接点击上方「一键更新白泽系统」从 GitHub Releases 热更新）"
            })
        } else {
            match run_cmd_capture(&upd, &["check"]) {
                Ok((code, out)) => json!({
                    "configured": true,
                    "exit_code": code,
                    "update_available": out.contains("update-available"),
                    "up_to_date": out.contains("up-to-date"),
                    "message": out,
                }),
                Err(e) => json!({
                    "configured": true,
                    "error": e,
                }),
            }
        }
    } else {
        json!({
            "configured": !channel.is_empty(),
            "message": "本机未安装 aginx-update，可直接使用上方 GitHub 一键热更新"
        })
    };

    let env_map = parse_env_file(Path::new(ENV_FILE_PATH));
    let gh_mirror = env_pick(&env_map, &["BAIZE_GH_MIRROR"]);
    let release_hub = effective_release_hub(&env_map);

    let github_baize = match fetch_latest_release(&env_map, "baize", BAIZE_LATEST_RELEASE_API) {
        Ok((source, v)) => {
            let tag = v.get("tag_name").and_then(|x| x.as_str()).unwrap_or("");
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let html_url = v.get("html_url").and_then(|x| x.as_str()).unwrap_or("");
            let published = v.get("published_at").and_then(|x| x.as_str()).unwrap_or("");
            let bundle = find_asset(&v, |n| n == "baize-platform-aarch64.tar.gz");
            let sha = find_asset(&v, |n| n == "baize-platform-aarch64.tar.gz.sha256");
            json!({
                "ok": true,
                "source": source,
                "tag": tag,
                "name": name,
                "url": html_url,
                "published_at": published,
                "bundle_url": bundle.as_ref().map(|x| x.1.as_str()).unwrap_or(""),
                "bundle_bytes": bundle.as_ref().map(|x| x.2).unwrap_or(0),
                "sha256_url": sha.as_ref().map(|x| x.1.as_str()).unwrap_or(""),
                "can_direct_update": bundle.is_some() && sha.is_some(),
            })
        }
        Err(e) => json!({
            "ok": false,
            "error": e,
        }),
    };

    let local_diting = probe_local_diting(Path::new("/"));
    let is_gpu = local_diting
        .get("gpu_mode")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let github_diting = match fetch_latest_release(&env_map, "diting", DITING_LATEST_RELEASE_API) {
        Ok((source, v)) => {
            let tag = v.get("tag_name").and_then(|x| x.as_str()).unwrap_or("");
            let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let published = v.get("published_at").and_then(|x| x.as_str()).unwrap_or("");
            let gpu_asset = find_asset(&v, |n| {
                n.contains("aarch64-linux-android") && n.ends_with(".tar.gz")
            });
            let gpu_sha = gpu_asset
                .as_ref()
                .and_then(|(gn, _, _)| find_asset(&v, |n| n == format!("{gn}.sha256")));
            let musl_asset = find_asset(&v, |n| {
                n.contains("aarch64-unknown-linux-musl") && n.ends_with(".tar.gz")
            });
            let musl_sha = musl_asset
                .as_ref()
                .and_then(|(mn, _, _)| find_asset(&v, |n| n == format!("{mn}.sha256")));
            let recommended = if is_gpu {
                if gpu_asset.is_some() { "gpu" } else { "gpu_missing" }
            } else if musl_asset.is_some() {
                "musl"
            } else {
                "none"
            };
            json!({
                "ok": true,
                "source": source,
                "tag": tag,
                "name": name,
                "published_at": published,
                "local": local_diting,
                "recommended_kind": recommended,
                "gpu_asset_name": gpu_asset.as_ref().map(|x| x.0.as_str()).unwrap_or(""),
                "gpu_asset_url": gpu_asset.as_ref().map(|x| x.1.as_str()).unwrap_or(""),
                "gpu_asset_bytes": gpu_asset.as_ref().map(|x| x.2).unwrap_or(0),
                "gpu_sha256_url": gpu_sha.as_ref().map(|x| x.1.as_str()).unwrap_or(""),
                "musl_asset_name": musl_asset.as_ref().map(|x| x.0.as_str()).unwrap_or(""),
                "musl_asset_url": musl_asset.as_ref().map(|x| x.1.as_str()).unwrap_or(""),
                "musl_asset_bytes": musl_asset.as_ref().map(|x| x.2).unwrap_or(0),
                "musl_sha256_url": musl_sha.as_ref().map(|x| x.1.as_str()).unwrap_or(""),
            })
        }
        Err(e) => json!({
            "ok": false,
            "local": local_diting,
            "error": e,
        }),
    };

    Ok(json!({
        "channel": channel,
        "release_hub": release_hub,
        "gh_mirror": gh_mirror,
        "ota": ota_status,
        "github": github_baize,
        "diting": github_diting,
    }))
}

fn download_bytes(
    env_map: &std::collections::BTreeMap<String, String>,
    raw_url: &str,
    timeout_secs: u64,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let hub_base = effective_release_hub(env_map);
    let gh_mirror = env_pick(env_map, &["BAIZE_GH_MIRROR"]);
    let eff_url = apply_gh_mirror(raw_url, &gh_mirror);
    let client = if is_direct_domestic_hub(&eff_url, &hub_base) {
        reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(timeout_secs))
            .connect_timeout(Duration::from_secs(8))
            .build()
            .map_err(|e| format!("初始化直连下载客户端失败：{e}"))?
    } else {
        build_http_client_for(env_map, &eff_url, timeout_secs, false)?
    };
    let mut resp = client
        .get(&eff_url)
        .header("User-Agent", "baize-settings")
        .send()
        .map_err(|e| format!("下载失败（{eff_url}）：{e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "下载返回 HTTP {}（{eff_url}）",
            resp.status().as_u16()
        ));
    }
    let mut buf = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = resp
            .read(&mut chunk)
            .map_err(|e| format!("读取下载流失败：{e}"))?;
        if n == 0 {
            break;
        }
        if buf.len() + n > max_bytes {
            return Err(format!(
                "下载文件超过安全体积上限（{} MB）",
                max_bytes / (1024 * 1024)
            ));
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(buf)
}

fn normalize_tar_rel_path(path: &Path) -> Result<String, String> {
    let mut parts: Vec<String> = Vec::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::Normal(s) => parts.push(s.to_string_lossy().to_string()),
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("更新包包含非法路径：{}", path.display()));
            }
        }
    }
    Ok(parts.join("/"))
}

/// Strict whitelist of platform-owned files eligible for in-place atomic upgrade.
/// NEVER matches `/home/*`, `/etc/aginx/{device.toml,env,config.toml}`, `/var/bin/diting`,
/// `/var/lib/diting-gpu/*`, `/usr/bin/aginx-cam-shot`, `/usr/bin/aginx-net-join`, or bringup scripts.
fn is_whitelisted_platform_path(rel: &str) -> bool {
    if matches!(rel, "var/bin/aginx" | "var/bin/agc" | "var/bin/baize-registry") {
        return true;
    }
    if let Some(name) = rel.strip_prefix("var/bin/") {
        return !name.contains('/') && name.starts_with("aginx-") && name != "diting";
    }
    if let Some(name) = rel.strip_prefix("usr/bin/") {
        if name.contains('/') {
            return false;
        }
        if name.starts_with("baize") {
            return true;
        }
        let stem = name.strip_suffix(".aginxmd").unwrap_or(name);
        return matches!(
            stem,
            "aginx-pkg"
                | "aginx-svc"
                | "aginx-boot-ok"
                | "aginx-download"
                | "aginx-done"
                | "aginx-secret"
                | "aginx-backup"
                | "aginx-log-trim"
                | "aginx-sys-status"
                | "aginx-reboot"
                | "aginx-panel-off"
                | "aginx-net-scan"
        );
    }
    if rel == "usr/libexec/aginx/aginx-svcd" || rel == "usr/libexec/baize-host-entry" {
        return true;
    }
    if matches!(
        rel,
        "etc/aginx/platform.json"
            | "etc/aginx/groups.desc"
            | "etc/ssl/certs/ca-certificates.crt"
    ) {
        return true;
    }
    if rel.starts_with("usr/share/baize/seed/") {
        return true;
    }
    false
}

fn atomic_write_file(dst: &Path, bytes: &[u8], mode: u32) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("创建目录 {} 失败：{e}", parent.display()))?;
    }
    let file_name = dst
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let seq = ATOMIC_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dst.with_file_name(format!(".{file_name}.baize-upd.{}.{seq}", std::process::id()));
    {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(mode);
        }
        let mut f = opts
            .open(&tmp)
            .map_err(|e| format!("创建临时文件 {} 失败：{e}", tmp.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = f.set_permissions(fs::Permissions::from_mode(mode));
        }
        f.write_all(bytes)
            .map_err(|e| format!("写入临时文件 {} 失败：{e}", tmp.display()))?;
        let _ = f.sync_all();
    }
    fs::rename(&tmp, dst).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("原子替换 {} 失败：{e}", dst.display())
    })?;
    Ok(())
}

fn is_safe_ui_asset_rel(rel: &str) -> bool {
    if rel.is_empty() || rel.starts_with('/') || rel.contains('\\') || rel.contains('\0') {
        return false;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.is_empty() || parts.len() > 3 {
        return false;
    }
    for seg in &parts {
        if seg.is_empty()
            || *seg == "."
            || *seg == ".."
            || seg.starts_with('.')
            || !seg
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return false;
        }
    }
    let fname = parts[parts.len() - 1].to_ascii_lowercase();
    matches!(
        Path::new(&fname).extension().and_then(|e| e.to_str()),
        Some("html" | "css" | "js" | "json" | "svg" | "png" | "jpg" | "jpeg" | "webp" | "woff2")
    )
}

/// Verify SHA-256 + D14 invariants and atomically apply whitelisted files from a
/// `baize-platform-aarch64.tar.gz` bundle into `root_dir` (never clobbering user `/home` or BSP).
pub fn apply_platform_tarball_to_root(
    root_dir: &Path,
    home_dir: &Path,
    tar_gz_bytes: &[u8],
    expected_sha256: &str,
    tag_label: &str,
) -> Result<Value, String> {
    let want_sha = parse_sha256_text(expected_sha256)?;
    let got_sha = sha256_hex(tar_gz_bytes);
    if got_sha != want_sha {
        return Err(format!(
            "SHA-256 校验失败（拒绝安装）！期望 {want_sha}，实测 {got_sha}"
        ));
    }

    // Pass 1: Validate D14 contract (must contain platform.json; must NOT contain device.toml)
    let mut has_platform_json = false;
    let mut platform_commit = String::new();
    let mut platform_profile = String::new();
    {
        let dec = GzDecoder::new(tar_gz_bytes);
        let mut ar = Archive::new(dec);
        let entries = ar
            .entries()
            .map_err(|e| format!("读取 tar.gz 条目失败：{e}"))?;
        for entry in entries {
            let mut e = entry.map_err(|e| format!("解析 tar 条目失败：{e}"))?;
            let path = e
                .path()
                .map_err(|e| format!("读取条目路径失败：{e}"))?
                .into_owned();
            let rel = normalize_tar_rel_path(&path)?;
            if rel == "etc/aginx/device.toml" {
                return Err("安全拦截：平台更新包违规包含 etc/aginx/device.toml（违反 D14）".into());
            }
            if rel == "etc/aginx/platform.json" && e.header().entry_type().is_file() {
                has_platform_json = true;
                let mut raw = String::new();
                let _ = e.read_to_string(&mut raw);
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    platform_commit = v
                        .get("commit")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    platform_profile = v
                        .get("profile")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                }
            }
        }
    }
    if !has_platform_json {
        return Err("无效的白泽平台更新包：缺少 etc/aginx/platform.json".into());
    }

    // Pass 2: Atomically replace only whitelisted platform files (bounded against gzip bombs)
    let mut updated_count: usize = 0;
    let mut total_extracted: usize = 0;
    let mut updated_bins: Vec<String> = Vec::new();
    let mut settings_ui_synced = false;
    {
        let dec = GzDecoder::new(tar_gz_bytes);
        let mut ar = Archive::new(dec);
        let entries = ar
            .entries()
            .map_err(|e| format!("解压 tar.gz 失败：{e}"))?;
        for entry in entries {
            let e = entry.map_err(|e| format!("读取解压条目失败：{e}"))?;
            if !e.header().entry_type().is_file() {
                continue;
            }
            let path = e
                .path()
                .map_err(|e| format!("读取路径失败：{e}"))?
                .into_owned();
            let rel = normalize_tar_rel_path(&path)?;
            if !is_whitelisted_platform_path(&rel) {
                continue;
            }
            let mode = e.header().mode().unwrap_or(0o644) & 0o777;
            let mut data = Vec::new();
            e.take((MAX_TAR_ENTRY_BYTES + 1) as u64)
                .read_to_end(&mut data)
                .map_err(|err| format!("读取 {rel} 内容失败：{err}"))?;
            if data.len() > MAX_TAR_ENTRY_BYTES {
                return Err(format!("安全拦截：条目 {rel} 超过单文件解压上限（64 MB）"));
            }
            total_extracted = total_extracted.saturating_add(data.len());
            if total_extracted > MAX_TAR_TOTAL_BYTES {
                return Err("安全拦截：平台更新包总解压体积超过上限（256 MB）".into());
            }
            let dst = root_dir.join(&rel);
            atomic_write_file(&dst, &data, mode)?;
            updated_count += 1;
            if rel.starts_with("var/bin/") && !rel.ends_with(".aginxmd") {
                if let Some(name) = rel.strip_prefix("var/bin/") {
                    updated_bins.push(name.to_string());
                }
            }
            if rel == "usr/share/baize/seed/ui/tokens.css" {
                let _ = atomic_write_file(&home_dir.join("ui/tokens.css"), &data, 0o644);
            }
            // Dynamically refresh EVERY built-in first-party system app UI shipped in the
            // platform tarball (`usr/share/baize/seed/ui/apps/<app_id>/{index.html,app.json,style.css,js/*.js,...}`)
            // so modular & newly introduced system apps stay in sync on OTA while never
            // touching user memory, knowledge, chats, photos, files, SMS inbox, or custom apps.
            if let Some(rest) = rel.strip_prefix("usr/share/baize/seed/ui/apps/")
                && let Some((app_id, fname)) = rest.split_once('/')
                && baize_common::is_valid_app_id(app_id)
                && is_safe_ui_asset_rel(fname)
            {
                let ui_dst = home_dir.join("ui/apps").join(app_id).join(fname);
                if atomic_write_file(&ui_dst, &data, 0o644).is_ok() && app_id == "settings" {
                    settings_ui_synced = true;
                }
            }
            // Refresh default Home desktop only when absent or still the stock baize template
            // (preserves user-customized / Agent-rewritten personal home screens).
            if rel == "usr/share/baize/seed/ui/home/index.html" {
                let home_ui = home_dir.join("ui/home/index.html");
                let is_stock = fs::read_to_string(&home_ui)
                    .map(|s| s.contains("<title>baize · 白泽桌面</title>"))
                    .unwrap_or(true);
                if is_stock {
                    let _ = atomic_write_file(&home_ui, &data, 0o644);
                }
            }
        }
    }

    if updated_count == 0 {
        return Err("更新包中未找到任何可安装的白泽平台文件".into());
    }

    // Update `/etc/aginx-version` stamp cleanly while preserving codename
    let ver_path = root_dir.join("etc/aginx-version");
    let codename = fs::read_to_string(&ver_path)
        .ok()
        .and_then(|s| s.split_whitespace().nth(1).map(str::to_string))
        .unwrap_or_else(|| "arm64".to_string());
    let tag_s = if tag_label.trim().is_empty() {
        "custom"
    } else {
        tag_label.trim()
    };
    let rev_s = if platform_commit.is_empty() {
        "unknown"
    } else {
        platform_commit.as_str()
    };
    let _ = atomic_write_file(
        &ver_path,
        format!("baize {codename} {tag_s} ({rev_s}) {platform_profile}\n").as_bytes(),
        0o644,
    );

    Ok(json!({
        "ok": true,
        "sha256": got_sha,
        "tag": tag_s,
        "commit": platform_commit,
        "profile": platform_profile,
        "updated_files": updated_count,
        "updated_bins": updated_bins,
        "settings_ui_synced": settings_ui_synced,
    }))
}

pub fn settings_update_platform_direct(
    root_dir: &Path,
    home_dir: &Path,
    env_path: &Path,
    url_override: Option<&str>,
    sha256_override: Option<&str>,
    restart_services: bool,
) -> Result<Value, String> {
    let _guard = UpdateInFlightGuard::acquire()?;
    let env_map = parse_env_file(env_path);
    let (bundle_url, sha_url, sig_url, tag_label) = match url_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(u) => {
            let clean = validate_https_or_http_url("平台包地址", u)?;
            (
                clean.clone(),
                format!("{clean}.sha256"),
                Some(format!("{clean}.sig")),
                "custom".to_string(),
            )
        }
        None => {
            let (_, rel) = fetch_latest_release(&env_map, "baize", BAIZE_LATEST_RELEASE_API)?;
            let tag = rel
                .get("tag_name")
                .and_then(|x| x.as_str())
                .unwrap_or("latest")
                .to_string();
            let (_, bu, _) = find_asset(&rel, |n| n == "baize-platform-aarch64.tar.gz")
                .ok_or_else(|| format!("Release {tag} 未包含 baize-platform-aarch64.tar.gz"))?;
            let (_, su, _) = find_asset(&rel, |n| n == "baize-platform-aarch64.tar.gz.sha256")
                .ok_or_else(|| {
                    format!("Release {tag} 缺少 baize-platform-aarch64.tar.gz.sha256（拒绝无校验安装）")
                })?;
            let sig = find_asset(&rel, |n| n == "baize-platform-aarch64.tar.gz.sig").map(|x| x.1);
            (bu, su, sig, tag)
        }
    };

    let expected_sha = match sha256_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => parse_sha256_text(s)?,
        None => {
            let sha_bytes = download_bytes(&env_map, &sha_url, 20, 4096)?;
            let sha_text = String::from_utf8_lossy(&sha_bytes);
            parse_sha256_text(&sha_text)?
        }
    };

    let tar_gz_bytes = download_bytes(&env_map, &bundle_url, 240, MAX_UPDATE_BYTES)?;
    // Verify Ed25519 signature whenever `.sig` is published (or always when `BAIZE_REQUIRE_OTA_SIG=1`).
    let require_sig = std::env::var("BAIZE_REQUIRE_OTA_SIG").ok().as_deref() == Some("1");
    let mut sig_verified = false;
    if let Some(ref s_url) = sig_url {
        match download_bytes(&env_map, s_url, 15, 2048) {
            Ok(sig_bytes) => {
                let sig_str = String::from_utf8_lossy(&sig_bytes);
                verify_update_signature(&tar_gz_bytes, &sig_str)?;
                sig_verified = true;
            }
            Err(e) if require_sig => {
                return Err(format!("安全拦截：已启用强签名策略，但下载 .sig 失败：{e}"));
            }
            Err(_) => {}
        }
    } else if require_sig {
        return Err("安全拦截：已启用强签名策略，但 Release 缺少 .sig 签名文件".into());
    }

    let mut res =
        apply_platform_tarball_to_root(root_dir, home_dir, &tar_gz_bytes, &expected_sha, &tag_label)?;
    if let Some(obj) = res.as_object_mut() {
        obj.insert("sig_verified".into(), json!(sig_verified));
    }

    if restart_services {
        let mut restarted: Vec<&str> = Vec::new();
        if let Some(svc) = find_bin(&["/usr/bin/aginx-svc", "/var/bin/aginx-svc"]) {
            for name in [
                "aginx-secretd",
                "aginx-gateway",
                "aginx-agent",
                "aginx-channels",
                "aginx-voice",
                "aginx-fg",
            ] {
                if Command::new(&svc)
                    .args(["restart", name])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
                {
                    restarted.push(name);
                }
            }
            // Delay restarting aginx-term so this RPC reply reaches Settings UI cleanly first!
            let svc_bg = svc.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1500));
                let _ = Command::new(svc_bg).args(["restart", "aginx-term"]).status();
            });
        }
        if let Some(obj) = res.as_object_mut() {
            obj.insert("restarted_services".into(), json!(restarted));
            obj.insert("restarting_term".into(), json!(true));
        }
    }

    Ok(res)
}

/// Extract & verify `diting` ELF binary (from `.tar.gz` or raw ELF) and atomically replace
/// `/var/lib/diting-gpu/diting-gpu` (in GPU wrapper mode) or `/var/bin/diting` (in musl mode).
pub fn apply_diting_package_to_root(
    root_dir: &Path,
    pkg_bytes: &[u8],
    is_tar_gz: bool,
    expected_sha256: &str,
) -> Result<Value, String> {
    let want_sha = parse_sha256_text(expected_sha256)?;
    let got_sha = sha256_hex(pkg_bytes);
    if got_sha != want_sha {
        return Err(format!(
            "diting SHA-256 校验失败（拒绝安装）！期望 {want_sha}，实测 {got_sha}"
        ));
    }

    let elf_bytes: Vec<u8> = if is_tar_gz {
        let dec = GzDecoder::new(pkg_bytes);
        let mut ar = Archive::new(dec);
        let entries = ar
            .entries()
            .map_err(|e| format!("解压 diting tar.gz 失败：{e}"))?;
        let mut found: Option<Vec<u8>> = None;
        for entry in entries {
            let e = entry.map_err(|e| format!("读取 diting tar 条目失败：{e}"))?;
            if !e.header().entry_type().is_file() {
                continue;
            }
            let path = e
                .path()
                .map_err(|e| format!("读取条目路径失败：{e}"))?
                .into_owned();
            let _ = normalize_tar_rel_path(&path)?;
            let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if fname == "diting" || fname == "diting-gpu" {
                let mut data = Vec::new();
                e.take((MAX_UPDATE_BYTES + 1) as u64)
                    .read_to_end(&mut data)
                    .map_err(|err| format!("提取 diting 二进制失败：{err}"))?;
                if data.len() > MAX_UPDATE_BYTES {
                    return Err("安全拦截：diting 二进制解压体积超限".into());
                }
                found = Some(data);
                break;
            }
        }
        found.ok_or_else(|| "压缩包内未找到 diting 可执行文件".to_string())?
    } else {
        pkg_bytes.to_vec()
    };

    if elf_bytes.len() < 64 || &elf_bytes[0..4] != b"\x7fELF" {
        return Err("安全拦截：提取到的文件不是合法的 ELF 可执行文件，已中止替换".into());
    }

    let gpu_dst = root_dir.join("var/lib/diting-gpu/diting-gpu");
    let gpu_mode = gpu_dst.is_file();
    let target = if gpu_mode {
        gpu_dst
    } else {
        root_dir.join("var/bin/diting")
    };
    atomic_write_file(&target, &elf_bytes, 0o755)?;

    Ok(json!({
        "ok": true,
        "sha256": got_sha,
        "gpu_mode": gpu_mode,
        "target_path": target.display().to_string(),
        "elf_bytes": elf_bytes.len(),
    }))
}

pub fn settings_update_diting_direct(
    root_dir: &Path,
    env_path: &Path,
    url_override: Option<&str>,
    sha256_override: Option<&str>,
    allow_cpu_fallback: bool,
    restart_services: bool,
) -> Result<Value, String> {
    let _guard = UpdateInFlightGuard::acquire()?;
    let env_map = parse_env_file(env_path);
    let gpu_mode = root_dir.join("var/lib/diting-gpu/diting-gpu").is_file();

    let (pkg_url, sha_url, tag_label) = match url_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(u) => {
            let clean = validate_https_or_http_url("diting 包地址", u)?;
            (clean.clone(), format!("{clean}.sha256"), "custom".to_string())
        }
        None => {
            let (_, rel) = fetch_latest_release(&env_map, "diting", DITING_LATEST_RELEASE_API)?;
            let tag = rel
                .get("tag_name")
                .and_then(|x| x.as_str())
                .unwrap_or("latest")
                .to_string();
            let gpu_asset = find_asset(&rel, |n| {
                n.contains("aarch64-linux-android") && n.ends_with(".tar.gz")
            });
            let musl_asset = find_asset(&rel, |n| {
                n.contains("aarch64-unknown-linux-musl") && n.ends_with(".tar.gz")
            });
            let picked = if gpu_mode {
                if let Some(g) = gpu_asset {
                    g
                } else if allow_cpu_fallback {
                    musl_asset.ok_or_else(|| format!("diting {tag} 未包含任何 ARM64 Linux/Android 资产"))?
                } else {
                    return Err(format!(
                        "保护拦截：本机正运行 Turnip GPU 版 diting，但 Release {tag} 暂未上传 aarch64-linux-android-gpu 包（拒绝降级为 CPU 版）。可在下方粘贴 GPU 版 tar.gz 下载链接直接更新。"
                    ));
                }
            } else {
                musl_asset.ok_or_else(|| {
                    format!("diting {tag} 未包含 aarch64-unknown-linux-musl.tar.gz")
                })?
            };
            let sha = find_asset(&rel, |n| n == format!("{}.sha256", picked.0))
                .map(|x| x.1)
                .unwrap_or_else(|| format!("{}.sha256", picked.1));
            (picked.1, sha, tag)
        }
    };

    let expected_sha = match sha256_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => parse_sha256_text(s)?,
        None => {
            let sha_bytes = download_bytes(&env_map, &sha_url, 20, 4096)?;
            let sha_text = String::from_utf8_lossy(&sha_bytes);
            parse_sha256_text(&sha_text)?
        }
    };

    let is_tar_gz = pkg_url.ends_with(".tar.gz") || pkg_url.ends_with(".tgz");
    let pkg_bytes = download_bytes(&env_map, &pkg_url, 240, MAX_UPDATE_BYTES)?;
    let mut res = apply_diting_package_to_root(root_dir, &pkg_bytes, is_tar_gz, &expected_sha)?;
    if let Some(obj) = res.as_object_mut() {
        obj.insert("tag".into(), json!(tag_label));
    }

    if restart_services {
        if let Some(svc) = find_bin(&["/usr/bin/aginx-svc", "/var/bin/aginx-svc"]) {
            // Delay restarting diting + aginx-term so Settings UI receives the success toast cleanly
            let svc_bg = svc.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1200));
                let _ = Command::new(&svc_bg).args(["restart", "diting"]).status();
                std::thread::sleep(Duration::from_millis(800));
                let _ = Command::new(&svc_bg).args(["restart", "aginx-term"]).status();
            });
            if let Some(obj) = res.as_object_mut() {
                obj.insert("restarting_diting".into(), json!(true));
            }
        }
    }

    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use tar::Builder;

    fn make_tar_gz(files: &[(&str, &[u8], u32)]) -> Vec<u8> {
        let enc = GzEncoder::new(Vec::new(), Compression::default());
        let mut tar = Builder::new(enc);
        for &(path, bytes, mode) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(bytes.len() as u64);
            h.set_mode(mode);
            h.set_cksum();
            tar.append_data(&mut h, path, bytes).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn platform_update_applies_whitelisted_files_and_protects_home_and_bsp() {
        let dir = std::env::temp_dir().join(format!("baize-upd-plat-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let root = dir.join("root");
        let home = root.join("home");
        fs::create_dir_all(root.join("etc/aginx")).unwrap();
        fs::create_dir_all(root.join("var/bin")).unwrap();
        fs::create_dir_all(root.join("usr/bin")).unwrap();
        fs::create_dir_all(&home).unwrap();

        // Pre-existing user/BSP files that MUST NOT be touched
        fs::write(root.join("etc/aginx/device.toml"), "[device]\nname=\"custom\"\n").unwrap();
        fs::write(root.join("etc/aginx/env"), "BAIZE_LLM_API_KEY=secret\n").unwrap();
        fs::write(root.join("var/bin/diting"), "#!/bin/sh\nexec turnip\n").unwrap();
        fs::write(root.join("usr/bin/aginx-cam-shot"), b"DEVICE_CAM_BIN").unwrap();
        fs::write(home.join("AGENTS.md"), "MY_PERSONAL_SOUL").unwrap();

        let tgz = make_tar_gz(&[
            ("etc/aginx/platform.json", br#"{"commit":"abc1234","profile":"full"}"#, 0o644),
            ("var/bin/aginx-agent", b"\x7fELF_NEW_AGENT", 0o755),
            ("var/bin/diting", b"SHOULD_BE_IGNORED", 0o755),
            ("usr/bin/aginx-cam-shot", b"SHOULD_BE_IGNORED", 0o755),
            ("usr/bin/baize-hwcheck", b"\x7fELF_NEW_HWCHECK", 0o755),
            ("usr/share/baize/seed/ui/apps/settings/index.html", b"<h1>NEW SETTINGS</h1>", 0o644),
            ("usr/share/baize/seed/ui/apps/sms/index.html", b"<h1>NEW SMS</h1>", 0o644),
            ("usr/share/baize/seed/ui/apps/sms/app.json", r#"{"name":"短信"}"#.as_bytes(), 0o644),
            ("usr/share/baize/seed/ui/apps/douyin/index.html", b"<h1>NEW DY</h1>", 0o644),
            ("usr/share/baize/seed/ui/apps/jianmu/index.html", b"<h1>JIANMU</h1>", 0o644),
            ("usr/share/baize/seed/ui/apps/jianmu/style.css", b"body{}", 0o644),
            ("usr/share/baize/seed/ui/apps/jianmu/js/main.js", b"console.log(1);", 0o644),
            ("usr/share/baize/seed/ui/apps/jianmu/js/evil.sh", b"#!/bin/sh", 0o755),
            ("usr/share/baize/seed/ui/home/index.html", "<title>baize · 白泽桌面</title>NEW".as_bytes(), 0o644),
            ("home/AGENTS.md", b"SHOULD_NOT_OVERWRITE_HOME", 0o644),
            ("etc/aginx/env", b"SHOULD_NOT_OVERWRITE_ENV", 0o600),
        ]);
        let sha = sha256_hex(&tgz);

        // Negative: bad SHA-256 must fail closed without modifying anything
        assert!(
            apply_platform_tarball_to_root(&root, &home, &tgz, &"0".repeat(64), "v0.1.4").is_err()
        );
        assert!(!root.join("var/bin/aginx-agent").exists());

        // Positive: valid SHA-256 installs only whitelisted files
        let out = apply_platform_tarball_to_root(&root, &home, &tgz, &sha, "v0.1.4").unwrap();
        assert_eq!(out["ok"], true);
        assert_eq!(out["commit"], "abc1234");
        assert_eq!(out["settings_ui_synced"], true);
        assert_eq!(fs::read(root.join("var/bin/aginx-agent")).unwrap(), b"\x7fELF_NEW_AGENT");
        assert_eq!(fs::read(root.join("usr/bin/baize-hwcheck")).unwrap(), b"\x7fELF_NEW_HWCHECK");
        assert_eq!(fs::read(home.join("ui/apps/settings/index.html")).unwrap(), b"<h1>NEW SETTINGS</h1>");
        assert_eq!(fs::read(home.join("ui/apps/sms/index.html")).unwrap(), b"<h1>NEW SMS</h1>");
        assert_eq!(fs::read(home.join("ui/apps/sms/app.json")).unwrap(), r#"{"name":"短信"}"#.as_bytes());
        assert_eq!(fs::read(home.join("ui/apps/douyin/index.html")).unwrap(), b"<h1>NEW DY</h1>");
        assert_eq!(fs::read(home.join("ui/apps/jianmu/style.css")).unwrap(), b"body{}");
        assert_eq!(fs::read(home.join("ui/apps/jianmu/js/main.js")).unwrap(), b"console.log(1);");
        assert!(!home.join("ui/apps/jianmu/js/evil.sh").exists(), "executable .sh must never sync into /home/ui/apps");
        assert!(!is_safe_ui_asset_rel("../escape.js"));
        assert!(!is_safe_ui_asset_rel("js/.hidden.js"));
        assert!(!is_safe_ui_asset_rel("a/b/c/too_deep.js"));
        assert_eq!(fs::read_to_string(home.join("ui/home/index.html")).unwrap(), "<title>baize · 白泽桌面</title>NEW");
        // Negative: custom user home page without stock marker MUST NOT be overwritten
        fs::write(home.join("ui/home/index.html"), "<title>My Custom Desktop</title>").unwrap();
        let _ = apply_platform_tarball_to_root(&root, &home, &tgz, &sha, "v0.1.7").unwrap();
        assert_eq!(fs::read_to_string(home.join("ui/home/index.html")).unwrap(), "<title>My Custom Desktop</title>");
        // Protected paths untouched!
        assert_eq!(fs::read_to_string(home.join("AGENTS.md")).unwrap(), "MY_PERSONAL_SOUL");
        assert_eq!(fs::read_to_string(root.join("etc/aginx/env")).unwrap(), "BAIZE_LLM_API_KEY=secret\n");
        assert_eq!(fs::read_to_string(root.join("var/bin/diting")).unwrap(), "#!/bin/sh\nexec turnip\n");
        assert_eq!(fs::read(root.join("usr/bin/aginx-cam-shot")).unwrap(), b"DEVICE_CAM_BIN");

        // Negative: D14 violation (bundle containing device.toml) MUST be rejected
        let bad_d14 = make_tar_gz(&[
            ("etc/aginx/platform.json", br#"{"commit":"bad"}"#, 0o644),
            ("etc/aginx/device.toml", b"[device]\nname=\"oops\"\n", 0o644),
        ]);
        let bad_sha = sha256_hex(&bad_d14);
        assert!(apply_platform_tarball_to_root(&root, &home, &bad_d14, &bad_sha, "bad").is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn diting_update_preserves_turnip_wrapper_and_rejects_bad_elf_or_sha() {
        let dir = std::env::temp_dir().join(format!("baize-upd-diting-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let root = dir.join("root");
        fs::create_dir_all(root.join("var/lib/diting-gpu")).unwrap();
        fs::create_dir_all(root.join("var/bin")).unwrap();
        fs::write(root.join("var/lib/diting-gpu/diting-gpu"), b"\x7fELF_OLD_GPU").unwrap();
        fs::write(root.join("var/bin/diting"), "#!/bin/sh\nexec /var/lib/diting-gpu/diting-gpu \"$@\"\n").unwrap();

        let mut fake_elf = vec![0x7f, b'E', b'L', b'F'];
        fake_elf.extend_from_slice(&[0x99u8; 128]);
        let tgz = make_tar_gz(&[("diting-v0.23.0/diting", &fake_elf, 0o755)]);
        let sha = sha256_hex(&tgz);

        // Positive: GPU mode swaps /var/lib/diting-gpu/diting-gpu and keeps wrapper intact
        let out = apply_diting_package_to_root(&root, &tgz, true, &sha).unwrap();
        assert_eq!(out["ok"], true);
        assert_eq!(out["gpu_mode"], true);
        assert_eq!(fs::read(root.join("var/lib/diting-gpu/diting-gpu")).unwrap(), fake_elf);
        assert!(fs::read_to_string(root.join("var/bin/diting")).unwrap().contains("diting-gpu"));

        // Negative: non-ELF HTML error page inside tarball MUST be rejected
        let bad_elf_tgz = make_tar_gz(&[("diting", b"<html>404 Not Found</html>", 0o755)]);
        let bad_sha = sha256_hex(&bad_elf_tgz);
        assert!(apply_diting_package_to_root(&root, &bad_elf_tgz, true, &bad_sha).is_err());
        // Negative: bad SHA rejected
        assert!(apply_diting_package_to_root(&root, &tgz, true, &"a".repeat(64)).is_err());
        // Negative: plaintext http:// rejected by default and invalid Ed25519 signature fails closed
        assert!(validate_https_or_http_url("test", "http://example.com/a.tar.gz").is_err());
        assert!(validate_https_or_http_url("test", "https://example.com/a.tar.gz").is_ok());
        assert!(verify_update_signature(b"payload", "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==").is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
