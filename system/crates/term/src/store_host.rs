//! Jailed App Market (`app-store`) host backend for `baize`.
//!
//! Connects the Phone Shell 「应用商店」 (`seed/ui/apps/store/`) to one or more
//! static JSON app registries — defaulting to the domestic DupHub official market
//! (`https://duphub.com/releases/apps/index.json`, direct `NO_PROXY`) while
//! allowing users to add custom third-party or self-hosted sources.
//!
//! Security guarantees:
//! - Only `session == "app-store"` may invoke `store_*` RPCs (enforced in `diting_rpc.rs`).
//! - `store_install` strictly requires a 64-hex SHA-256 checksum (fail-closed) before
//!   delegating to `apps_host::install_baizeapp_bundle_bytes` (tar traversal / symlink /
//!   core-app / `diting ui-check` gates).
//! - `store_remove` delegates to `apps_host::delete_app_jailed` (protects core apps incl. `store`).

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::apps_host::{delete_app_jailed, discover_apps, install_baizeapp_bundle_bytes};
use crate::settings_host::{build_http_client_for, env_pick, parse_env_file, ENV_FILE_PATH};

pub const DEFAULT_STORE_SOURCE_URL: &str = "https://duphub.com/releases/apps/index.json";
pub const DEFAULT_STORE_SOURCE_NAME: &str = "DupHub 官方市场（国内直连）";
const MAX_CATALOG_BYTES: usize = 2 * 1024 * 1024;
const MAX_PACKAGE_BYTES: usize = 64 * 1024 * 1024;
const MAX_SOURCES: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoreSource {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub builtin: bool,
}

fn sources_config_path(home_dir: &Path) -> PathBuf {
    home_dir.join(".config/baize/store_sources.json")
}

pub fn validate_source_url(raw: &str) -> Result<String, String> {
    let u = raw.trim();
    if !(u.starts_with("https://") || u.starts_with("http://")) {
        return Err("市场源地址必须以 https:// 或 http:// 开头".into());
    }
    if u.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("市场源地址不能包含空格或控制字符".into());
    }
    if u.len() > 512 {
        return Err("市场源地址过长".into());
    }
    Ok(u.to_string())
}

pub fn load_store_sources(home_dir: &Path) -> Vec<StoreSource> {
    let builtin = StoreSource {
        name: DEFAULT_STORE_SOURCE_NAME.to_string(),
        url: DEFAULT_STORE_SOURCE_URL.to_string(),
        builtin: true,
    };
    let path = sources_config_path(home_dir);
    let mut list: Vec<StoreSource> = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    // Ensure official DupHub domestic market is always present first (unless already listed)
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    out.push(builtin.clone());
    seen.insert(builtin.url.clone());

    for mut src in list.drain(..) {
        let Ok(clean_url) = validate_source_url(&src.url) else {
            continue;
        };
        if seen.contains(&clean_url) {
            continue;
        }
        if src.name.trim().is_empty() {
            src.name = derive_source_name(&clean_url);
        }
        src.url = clean_url.clone();
        src.builtin = false;
        seen.insert(clean_url);
        out.push(src);
        if out.len() >= MAX_SOURCES {
            break;
        }
    }
    out
}

fn derive_source_name(url: &str) -> String {
    let host = url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("自定义源");
    format!("第三方源 ({host})")
}

pub fn store_sources_save(home_dir: &Path, incoming: &[StoreSource]) -> Result<Value, String> {
    let mut custom = Vec::new();
    let mut seen = std::collections::HashSet::new();
    seen.insert(DEFAULT_STORE_SOURCE_URL.to_string());

    for src in incoming {
        let url = validate_source_url(&src.url)?;
        if seen.contains(&url) {
            continue;
        }
        let name = if src.name.trim().is_empty() {
            derive_source_name(&url)
        } else {
            src.name.trim().chars().take(40).collect()
        };
        seen.insert(url.clone());
        custom.push(StoreSource {
            name,
            url,
            builtin: false,
        });
        if custom.len() >= MAX_SOURCES - 1 {
            break;
        }
    }

    let path = sources_config_path(home_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
    }
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    let raw = serde_json::to_vec_pretty(&custom).map_err(|e| format!("序列化失败: {e}"))?;
    {
        use std::io::Write;
        let mut f = fs::File::create(&tmp).map_err(|e| format!("写入市场源配置失败: {e}"))?;
        f.write_all(&raw).map_err(|e| format!("写入市场源配置失败: {e}"))?;
        let _ = f.sync_all();
    }
    fs::rename(&tmp, &path).map_err(|e| format!("保存市场源配置失败: {e}"))?;

    let all = load_store_sources(home_dir);
    Ok(json!({ "ok": true, "sources": all }))
}

/// Compare two dotted SemVer strings (e.g. `"0.2.0"` vs `"0.1.5"`).
/// Returns true iff `remote` is strictly newer than `local`.
pub fn is_newer_version(remote: &str, local: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim()
            .trim_start_matches('v')
            .split(['.', '-', '+'])
            .take(3)
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    };
    let r = parse(remote);
    let l = parse(local);
    if r.is_empty() {
        return false;
    }
    if l.is_empty() {
        return true;
    }
    for i in 0..3 {
        let rv = *r.get(i).unwrap_or(&0);
        let lv = *l.get(i).unwrap_or(&0);
        if rv != lv {
            return rv > lv;
        }
    }
    false
}

pub fn is_direct_domestic_store_url(url: &str) -> bool {
    baize_common::host_matches_no_proxy(url, "duphub.com,*.duphub.com,127.0.0.1,localhost")
}

fn format_err_chain(err: &dyn Error) -> String {
    let mut parts = vec![err.to_string()];
    let mut cur = err.source();
    while let Some(s) = cur {
        let txt = s.to_string();
        if !parts.last().is_some_and(|p| p.contains(&txt)) {
            parts.push(txt);
        }
        cur = s.source();
    }
    parts.join(" → ")
}

fn safe_store_redirect_policy() -> reqwest::redirect::Policy {
    let allow_http = std::env::var("BAIZE_ALLOW_INSECURE_HTTP").ok().as_deref() == Some("1");
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("重定向次数过多（上限 5 次）");
        }
        let target = attempt.url().as_str().to_string();
        if !allow_http
            && !is_direct_domestic_store_url(&target)
            && validate_public_https_url(&target).is_err()
        {
            return attempt.error(format!("安全拦截：拒绝重定向至非公网 HTTPS 地址 ({target})"));
        }
        attempt.follow()
    })
}

fn build_direct_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .no_proxy()
        .redirect(safe_store_redirect_policy())
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| format!("初始化直连 HTTP 客户端失败: {e}"))
}

fn read_response_capped(
    resp: reqwest::blocking::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("服务器返回 HTTP {}", status.as_u16()));
    }
    let mut buf = Vec::new();
    let mut limited = resp.take((max_bytes + 1) as u64);
    limited
        .read_to_end(&mut buf)
        .map_err(|e| format!("读取响应失败: {e}"))?;
    if buf.len() > max_bytes {
        return Err(format!("文件体积超过上限（{} MB）", max_bytes / (1024 * 1024)));
    }
    Ok(buf)
}

fn fetch_bytes_capped(url: &str, max_bytes: usize, timeout_secs: u64) -> Result<Vec<u8>, String> {
    // Official domestic DupHub market & loopback always connect directly, immune to stale/offline proxies.
    if is_direct_domestic_store_url(url) {
        let client = build_direct_client(timeout_secs)?;
        let resp = client
            .get(url)
            .header("User-Agent", "baize-store/0.1")
            .send()
            .map_err(|e| format!("直连 {url} 失败: {}", format_err_chain(&e)))?;
        return read_response_capped(resp, max_bytes);
    }

    let env_map = parse_env_file(Path::new(ENV_FILE_PATH));
    let has_proxy = !env_pick(&env_map, &["BAIZE_PROXY_URL", "HTTPS_PROXY", "ALL_PROXY"]).is_empty();
    let client = build_http_client_for(&env_map, url, timeout_secs, false)?;
    match client
        .get(url)
        .header("User-Agent", "baize-store/0.1")
        .send()
    {
        Ok(resp) => read_response_capped(resp, max_bytes),
        Err(first_err) if has_proxy => {
            // If configured proxy is temporarily offline, fall back once to direct connection.
            let direct = build_direct_client(timeout_secs)?;
            match direct
                .get(url)
                .header("User-Agent", "baize-store/0.1")
                .send()
            {
                Ok(resp) => read_response_capped(resp, max_bytes),
                Err(direct_err) => Err(format!(
                    "请求 {url} 失败（代理：{}；直连：{}）",
                    format_err_chain(&first_err),
                    format_err_chain(&direct_err)
                )),
            }
        }
        Err(e) => Err(format!("请求 {url} 失败: {}", format_err_chain(&e))),
    }
}

/// Merge remote catalog entries from one or more registries with locally installed apps.
pub fn merge_catalog_with_installed(
    remote_entries: Vec<Value>,
    installed_apps: &[Value],
) -> (Vec<Value>, Vec<Value>) {
    let mut installed_map: BTreeMap<String, Value> = BTreeMap::new();
    for app in installed_apps {
        if let Some(id) = app.get("id").and_then(|v| v.as_str()) {
            installed_map.insert(id.to_string(), app.clone());
        }
    }

    let mut seen = std::collections::HashSet::new();
    let mut catalog = Vec::new();

    for mut item in remote_entries {
        let id = item
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if id.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        if crate::jianmu_host::is_protected_core_app(&id) {
            continue;
        }
        let remote_ver = item
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or("0.1.0")
            .to_string();
        let (status, installed_ver) = match installed_map.get(&id) {
            Some(local) => {
                let lv = local
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let st = if !lv.is_empty() && is_newer_version(&remote_ver, &lv) {
                    "update_available"
                } else {
                    "installed"
                };
                (st, lv)
            }
            None => ("not_installed", String::new()),
        };
        if let Some(obj) = item.as_object_mut() {
            obj.insert("status".into(), json!(status));
            obj.insert("installed_version".into(), json!(installed_ver));
        }
        catalog.push(item);
    }

    // List all locally installed non-system apps (including sideloaded/QR/AI-generated apps)
    let installed_third_party: Vec<Value> = installed_apps
        .iter()
        .filter(|a| {
            let id = a.get("id").and_then(|v| v.as_str()).unwrap_or("");
            !id.is_empty() && !crate::jianmu_host::is_protected_core_app(id)
        })
        .cloned()
        .collect();

    (catalog, installed_third_party)
}

/// Fetch all configured market registries and join against installed apps.
pub fn store_catalog(home_dir: &Path) -> Result<Value, String> {
    let sources = load_store_sources(home_dir);
    let installed = discover_apps(home_dir);

    let mut remote_entries = Vec::new();
    let mut source_errors = Vec::new();

    for src in &sources {
        match fetch_bytes_capped(&src.url, MAX_CATALOG_BYTES, 15) {
            Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(doc) => {
                    let arr = doc
                        .get("apps")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();
                    for mut entry in arr {
                        let entry_id = entry
                            .get("id")
                            .and_then(|v| v.as_str())
                            .map(str::trim)
                            .unwrap_or("");
                        // Only the built-in official DupHub source may publish privileged `taixu`.
                        if entry_id == "taixu" && !src.builtin {
                            continue;
                        }
                        if let Some(obj) = entry.as_object_mut() {
                            obj.insert("source_name".into(), json!(src.name));
                            obj.insert("source_url".into(), json!(src.url));
                        }
                        remote_entries.push(entry);
                    }
                }
                Err(e) => {
                    source_errors.push(json!({
                        "source": src.name,
                        "url": src.url,
                        "error": format!("索引 JSON 解析失败: {e}"),
                    }));
                }
            },
            Err(e) => {
                source_errors.push(json!({
                    "source": src.name,
                    "url": src.url,
                    "error": e,
                }));
            }
        }
    }

    let (catalog, installed_third_party) =
        merge_catalog_with_installed(remote_entries, &installed);

    Ok(json!({
        "ok": true,
        "catalog": catalog,
        "installed": installed_third_party,
        "sources": sources,
        "source_errors": source_errors,
    }))
}

fn is_forbidden_ssrf_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0xC0) == 64) // CGNAT 100.64/10
        }
        std::net::IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || ((v6.segments()[0] & 0xfe00) == 0xfc00) // ULA fc00::/7
                || ((v6.segments()[0] & 0xffc0) == 0xfe80) // link-local fe80::/10
        }
    }
}

/// Strict SSRF-safe public HTTPS validator for untrusted 商号 URLs (`app_manifest_url` & `package_url`).
pub fn validate_public_https_url(raw: &str) -> Result<String, String> {
    let clean = validate_source_url(raw)?;
    if !clean.starts_with("https://") {
        return Err("安全拦截：外部商号应用地址必须使用 https://（禁止明文 http://）".into());
    }
    let rest = &clean["https://".len()..];
    let authority = rest.split('/').next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        host_port
            .trim_start_matches('[')
            .split(']')
            .next()
            .unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    }
    .trim()
    .to_ascii_lowercase();

    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return Err(format!("安全拦截：禁止访问本地/内网域名 {host}"));
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>()
        && is_forbidden_ssrf_ip(ip)
    {
        return Err(format!("安全拦截：禁止访问私网/回环 IP {ip}"));
    }
    // DNS rebinding guard: if host resolves locally, reject any private/loopback target IP
    if let Ok(addrs) = std::net::ToSocketAddrs::to_socket_addrs(&(host.as_str(), 443)) {
        for addr in addrs {
            if is_forbidden_ssrf_ip(addr.ip()) {
                return Err(format!(
                    "安全拦截：域名 {host} 解析到私网/回环 IP {}",
                    addr.ip()
                ));
            }
        }
    }
    Ok(clean)
}

/// Fetch and validate a 商号 companion `baize.app.v1` manifest JSON (`app_manifest_url`).
/// Returns `(package_url, sha256_hex)` — strictly requires public HTTPS + 64-hex SHA-256 (fail-closed).
pub fn fetch_merchant_app_manifest(manifest_url: &str) -> Result<(String, String), String> {
    let clean_url = validate_public_https_url(manifest_url)?;
    let bytes = fetch_bytes_capped(&clean_url, MAX_CATALOG_BYTES, 15)?;
    let doc: Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("商号应用清单 JSON 解析失败: {e}"))?;
    let pkg_url = doc
        .get("package_url")
        .or_else(|| doc.get("download_url"))
        .or_else(|| doc.get("url"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "商号应用清单缺少 package_url / download_url".to_string())?;
    let clean_pkg = validate_public_https_url(pkg_url)?;
    let sha = doc
        .get("sha256")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_ascii_lowercase();
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("安全拦截：商号应用清单缺少有效的 64 位 SHA-256 校验值".into());
    }
    Ok((clean_pkg, sha))
}

/// Download, SHA-256 verify, sandbox-check, and install a `.baizeapp.tar.gz` from the market.
pub fn store_install(home_dir: &Path, url: &str, sha256: &str) -> Result<Value, String> {
    let allow_http = std::env::var("BAIZE_ALLOW_INSECURE_HTTP").ok().as_deref() == Some("1");
    let clean_url = if allow_http || is_direct_domestic_store_url(url) {
        let u = validate_source_url(url)?;
        if !allow_http && !u.starts_with("https://") {
            return Err("安全拦截：市场应用下载必须使用 https://".into());
        }
        u
    } else {
        validate_public_https_url(url)?
    };
    let clean_sha = sha256.trim().to_ascii_lowercase();
    if clean_sha.len() != 64 || !clean_sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("安全拦截：市场安装必须提供 64 位 SHA-256 校验值".into());
    }

    let bytes = fetch_bytes_capped(&clean_url, MAX_PACKAGE_BYTES, 90)?;
    let (id, title, kind) =
        install_baizeapp_bundle_bytes(home_dir, &bytes, Some(&clean_sha), &clean_url)?;
    let apps = discover_apps(home_dir);

    Ok(json!({
        "ok": true,
        "id": id,
        "title": title,
        "kind": kind,
        "apps": apps,
    }))
}

/// Safely uninstall a third-party app from the Phone Store (protects core apps incl. `store`).
pub fn store_remove(home_dir: &Path, id: &str) -> Result<Value, String> {
    let clean_id = id.trim();
    if clean_id == "taixu" {
        crate::taixu_host::cleanup_runtime_on_store_uninstall();
    }
    let apps = delete_app_jailed(home_dir, clean_id)?;
    Ok(json!({
        "ok": true,
        "id": clean_id,
        "apps": apps,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_and_url_validation_work_positive_and_negative() {
        assert!(is_newer_version("0.2.0", "0.1.5"));
        assert!(is_newer_version("1.0.0", "0.9.9"));
        assert!(is_newer_version("v0.1.6", "0.1.5"));
        assert!(!is_newer_version("0.1.5", "0.1.5"));
        assert!(!is_newer_version("0.1.4", "0.1.5"));

        assert!(validate_source_url("https://duphub.com/releases/apps/index.json").is_ok());
        assert!(validate_source_url("http://192.168.1.5:8080/apps/index.json").is_ok());
        assert!(validate_source_url("file:///etc/passwd").is_err());
        assert!(validate_source_url("https://example.com/bad url").is_err());

        // Domestic DupHub always bypasses user proxy; third-party overseas hosts do not
        assert!(is_direct_domestic_store_url("https://duphub.com/releases/apps/index.json"));
        assert!(is_direct_domestic_store_url("https://cdn.duphub.com/a.tar.gz"));
        assert!(!is_direct_domestic_store_url("https://github.com/yinnho/baize/releases"));
    }

    #[test]
    fn catalog_merge_detects_install_update_and_filters_core_apps() {
        let remote = vec![
            json!({"id": "waimai", "name": "外卖助手", "version": "0.2.0", "kind": "hybrid"}),
            json!({"id": "sysmon", "name": "硬件监控", "version": "0.1.0", "kind": "hybrid"}),
            json!({"id": "pomodoro", "name": "番茄钟", "version": "0.1.0", "kind": "web"}),
            // Core app spoof must be stripped from market catalog
            json!({"id": "store", "name": "假商店", "version": "9.9.9", "kind": "web"}),
            json!({"id": "settings", "name": "假设置", "version": "9.9.9", "kind": "web"}),
        ];
        let installed = vec![
            json!({"id": "waimai", "title": "外卖助手", "version": "0.1.0", "kind": "hybrid"}),
            json!({"id": "sysmon", "title": "硬件监控", "version": "0.1.0", "kind": "hybrid"}),
            json!({"id": "store", "title": "应用商店", "version": "1.0.0", "kind": "web"}),
            json!({"id": "sudoku", "title": "数独", "version": "", "kind": "web"}),
        ];

        let (cat, third_party) = merge_catalog_with_installed(remote, &installed);
        assert_eq!(cat.len(), 3);
        assert_eq!(cat[0]["id"], "waimai");
        assert_eq!(cat[0]["status"], "update_available");
        assert_eq!(cat[0]["installed_version"], "0.1.0");
        assert_eq!(cat[1]["id"], "sysmon");
        assert_eq!(cat[1]["status"], "installed");
        assert_eq!(cat[2]["id"], "pomodoro");
        assert_eq!(cat[2]["status"], "not_installed");

        // Core `store` must not appear in third-party removable list, `sudoku` must appear
        assert!(!third_party.iter().any(|a| a["id"] == "store"));
        assert!(third_party.iter().any(|a| a["id"] == "sudoku"));
    }

    #[test]
    fn store_install_rejects_missing_or_short_sha256_and_sources_persist() {
        let dir = std::env::temp_dir().join(format!("baize-store-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // Fail-closed on missing or invalid sha256
        assert!(store_install(&dir, "https://duphub.com/releases/apps/a.baizeapp.tar.gz", "").is_err());
        assert!(store_install(&dir, "https://duphub.com/releases/apps/a.baizeapp.tar.gz", "deadbeef").is_err());

        // Built-in DupHub source always present even after saving custom sources
        let custom = vec![StoreSource {
            name: "社区源".into(),
            url: "https://apps.example.org/index.json".into(),
            builtin: false,
        }];
        store_sources_save(&dir, &custom).unwrap();
        let loaded = load_store_sources(&dir);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].url, DEFAULT_STORE_SOURCE_URL);
        assert!(loaded[0].builtin);
        assert_eq!(loaded[1].url, "https://apps.example.org/index.json");

        // Core `store` protected from uninstall
        assert!(store_remove(&dir, "store").is_err());

        // External merchant companion app URLs must enforce public HTTPS + SSRF block
        assert!(validate_public_https_url("http://example.com/manifest.json").is_err());
        assert!(validate_public_https_url("https://127.0.0.1/manifest.json").is_err());
        assert!(validate_public_https_url("https://192.168.1.10/manifest.json").is_err());
        assert!(validate_public_https_url("https://localhost/manifest.json").is_err());
        assert!(validate_public_https_url("https://10.0.0.5/manifest.json").is_err());
        assert!(validate_public_https_url("https://169.254.169.254/latest/meta-data").is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
