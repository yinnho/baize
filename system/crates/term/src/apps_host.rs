//! Desktop App Discovery, Native TUI Launch Specs, Jailed Uninstall, and QR Scan-to-Install.
//!
//! Extracted from `diting_host.rs` so `diting_host.rs` stays focused on IPC/SHM compositing.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static FETCH_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn write_open_app_signal_atomic(home_dir: &Path, payload: &str) {
    let dst = home_dir.join("ui/.open_app");
    let seq = FETCH_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = home_dir.join(format!("ui/.open_app.tmp.{}.{}", std::process::id(), seq));
    if std::fs::write(&tmp, payload).is_ok() {
        if std::fs::rename(&tmp, &dst).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

fn is_official_duphub_app_url(source: &str) -> bool {
    let s = source.trim();
    s.starts_with("https://duphub.com/releases/apps/")
        || s.starts_with("https://www.duphub.com/releases/apps/")
}

use baize_common::jianmu::{base64_decode, percent_decode_query};
use baize_common::{extract_html_title, is_valid_app_id};
use flate2::read::GzDecoder;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::diting_host::HostAction;

const MAX_HTML_APP_BYTES: usize = 2 * 1024 * 1024;
const MAX_BUNDLE_COMPRESSED_BYTES: usize = 64 * 1024 * 1024;
const MAX_BUNDLE_EXTRACTED_BYTES: usize = 160 * 1024 * 1024;
const MAX_BUNDLE_ENTRIES: usize = 512;
const MAX_APP_EXEC_ARGS: usize = 64;
const MAX_APP_EXEC_ARG_BYTES: usize = 8192;
const MAX_APP_EXEC_STDIN_BYTES: usize = 2 * 1024 * 1024;
const MAX_APP_EXEC_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
const DEFAULT_APP_EXEC_TIMEOUT_SECS: u64 = 30;
const MAX_APP_EXEC_TIMEOUT_SECS: u64 = 120;

/// Parsed display/fullscreen/orientation/render-scale flags from `/home/ui/apps/<id>/app.json` (`baize.app.v1`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AppDisplayMode {
    pub fullscreen: bool,
    pub landscape: bool,
    /// Optional compositor surface scale (`0.35..=1.0`, default `1.0`).
    /// When `< 1.0`, `diting` renders at `(round_even(w * scale), round_even(h * scale))`
    /// while `aginx-term` upscales to native panel geometry and scales touch coordinates
    /// transparently into surface space (device-blind D14).
    pub render_scale: f32,
}

impl Default for AppDisplayMode {
    fn default() -> Self {
        Self {
            fullscreen: false,
            landscape: false,
            render_scale: 1.0,
        }
    }
}

/// Compute an even GPU-friendly surface dimension for `render_scale` (`1.0` returns `dim` verbatim).
pub fn scale_surface_dim(dim: usize, scale: f32) -> usize {
    if !scale.is_finite() || scale >= 0.999 {
        return dim;
    }
    let s = scale.clamp(0.35, 1.0);
    let raw = ((dim as f32) * s).round() as usize;
    (raw & !1).max(2).min(dim)
}

/// Read optional `fullscreen`, `orientation` (`"landscape"` | `"portrait"`), and `render_scale`
/// (`0.35..=1.0`) from `app.json`. Landscape apps automatically enable fullscreen DMA-BUF scanout.
pub fn parse_app_display_mode(app_root: &Path) -> AppDisplayMode {
    let raw = match std::fs::read_to_string(app_root.join("app.json")) {
        Ok(s) => s,
        Err(_) => return AppDisplayMode::default(),
    };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else {
        return AppDisplayMode::default();
    };
    let landscape = v
        .get("orientation")
        .and_then(|o| o.as_str())
        .map(|s| s.trim().eq_ignore_ascii_case("landscape"))
        .unwrap_or(false);
    let fullscreen = landscape
        || v.get("fullscreen")
            .and_then(|f| f.as_bool())
            .unwrap_or(false);
    let render_scale = v
        .get("render_scale")
        .and_then(|r| r.as_f64())
        .filter(|r| r.is_finite())
        .map(|r| (r as f32).clamp(0.35, 1.0))
        .unwrap_or(1.0);
    AppDisplayMode {
        fullscreen,
        landscape,
        render_scale,
    }
}

/// Parsed backend contract for a `baize.app.v1` `kind: "hybrid"` app
/// (HTML UI rendered by `diting` + sandboxed native `aarch64-unknown-linux-musl` binary in `bin/`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HybridBackendSpec {
    pub app_dir: PathBuf,
    pub bin_path: PathBuf,
    pub timeout_secs: u64,
    pub network: bool,
    pub env: Vec<(String, String)>,
}

/// Parsed manifest for an installed native CLI/TUI application (`/home/ui/apps/<id>/app.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TuiAppSpec {
    pub id: String,
    pub title: String,
    pub exec: Vec<String>,
    pub cwd: String,
    pub icon: String,
    pub env: Vec<(String, String)>,
}

/// Parse an optional native TUI app manifest from `/home/ui/apps/<id>/app.json`.
///
/// Expected JSON shape:
/// `{"name":"Claude Code","kind":"tui","exec":["/var/bin/claude"],"cwd":"/home","icon":"claude"}`
pub fn parse_tui_app_spec(id: &str, meta: &Value) -> Option<TuiAppSpec> {
    if meta.get("kind").and_then(|v| v.as_str()) != Some("tui") {
        return None;
    }
    let exec_arr = meta.get("exec").and_then(|v| v.as_array())?;
    let mut exec = Vec::with_capacity(exec_arr.len());
    for item in exec_arr {
        let s = item.as_str()?.trim();
        if s.is_empty() || s.contains('\0') {
            return None;
        }
        exec.push(s.to_string());
    }
    if exec.is_empty() {
        return None;
    }
    let title = meta
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(id)
        .to_string();
    let cwd = meta
        .get("cwd")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains('\0'))
        .unwrap_or("/home")
        .to_string();
    let icon = meta
        .get("icon")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(id)
        .to_string();
    let mut env = Vec::new();
    if let Some(obj) = meta.get("env").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            let kt = k.trim();
            let ku = kt.to_ascii_uppercase();
            if kt.is_empty()
                || kt.contains('\0')
                || kt.contains('=')
                || ku == "PATH"
                || ku == "HOME"
                || ku == "LD_PRELOAD"
                || ku == "LD_LIBRARY_PATH"
                || ku == "BASH_ENV"
                || ku == "ENV"
                || ku == "SSL_CERT_FILE"
                || ku.starts_with("DYLD_")
                || ku.starts_with("BAIZE_APP_")
            {
                continue;
            }
            if let Some(vs) = v.as_str()
                && !vs.contains('\0')
            {
                env.push((kt.to_string(), vs.to_string()));
            }
        }
    }
    Some(TuiAppSpec {
        id: id.to_string(),
        title,
        exec,
        cwd,
        icon,
        env,
    })
}

fn resolve_tui_binary_in(
    bin: &str,
    home_dir: &Path,
    app_dir: Option<&Path>,
) -> Result<String, String> {
    let b = bin.trim();
    if b.is_empty() || b.contains("..") || b.contains('\0') {
        return Err(format!("非法程序路径: {bin}"));
    }
    if let (Some(rel), Some(dir)) = (b.strip_prefix("bin/"), app_dir) {
        if rel.is_empty() || rel.contains('/') || rel.contains('\\') || rel.starts_with('.') {
            return Err(format!("应用内程序路径必须为 bin/<单文件名>: {bin}"));
        }
        let bin_dir = dir.join("bin");
        let cand = bin_dir.join(rel);
        let bin_dir_canon = std::fs::canonicalize(&bin_dir)
            .map_err(|_| format!("未找到应用内 bin 目录: {}", bin_dir.display()))?;
        let cand_canon = std::fs::canonicalize(&cand)
            .map_err(|_| format!("未找到应用内程序文件: {bin}"))?;
        if cand_canon.parent() != Some(bin_dir_canon.as_path()) || !cand_canon.is_file() {
            return Err(format!("安全拦截：应用内程序越界或非普通文件: {bin}"));
        }
        return Ok(cand_canon.to_string_lossy().into_owned());
    }
    if b.contains('/') {
        if !b.starts_with('/') {
            return Err(format!("程序路径必须为绝对路径、bin/<文件名> 或裸命令名: {bin}"));
        }
        if Path::new(b).is_file() {
            return Ok(b.to_string());
        }
        return Err(format!("未找到程序文件: {b}（可对白泽说「安装 {b}」）"));
    }
    let search_dirs = [
        home_dir.join("apps/bin"),
        PathBuf::from("/var/bin"),
        PathBuf::from("/usr/bin"),
        PathBuf::from("/bin"),
    ];
    for dir in search_dirs {
        let cand = dir.join(b);
        if cand.is_file() {
            return Ok(cand.to_string_lossy().into_owned());
        }
    }
    Err(format!("未找到程序「{b}」，可对白泽说「安装 {b}」"))
}

/// Check whether `<home_dir>/ui/apps/<id>/app.json` declares a native `kind = "tui"` app.
/// Returns `None` for normal Web/Hybrid micro-apps (so caller launches them via `diting`).
pub fn try_prepare_tui_app(
    app_id: &str,
    title_override: &str,
    home_dir: &Path,
) -> Option<Result<HostAction, String>> {
    if !is_valid_app_id(app_id) {
        return None;
    }
    let app_dir = home_dir.join("ui/apps").join(app_id);
    let meta_path = app_dir.join("app.json");
    let raw = std::fs::read_to_string(&meta_path).ok()?;
    let meta: Value = serde_json::from_str(&raw).ok()?;
    if meta.get("kind").and_then(|v| v.as_str()) != Some("tui") {
        return None;
    }
    let Some(mut spec) = parse_tui_app_spec(app_id, &meta) else {
        return Some(Err(format!("终端应用配置无效: {app_id}/app.json")));
    };
    let resolved_bin = match resolve_tui_binary_in(&spec.exec[0], home_dir, Some(&app_dir)) {
        Ok(p) => p,
        Err(e) => return Some(Err(e)),
    };
    spec.exec[0] = resolved_bin;
    let final_title = if !title_override.is_empty() && title_override != app_id {
        title_override.to_string()
    } else {
        spec.title
    };
    Some(Ok(HostAction::OpenTuiApp {
        id: spec.id,
        title: final_title,
        exec: spec.exec,
        cwd: spec.cwd,
        env: spec.env,
    }))
}

/// Resolve mini-program entry `(entry_html, app_root)` across both:
/// 1. `<home_dir>/ui/apps/<id>/index.html` (micro-apps & core apps)
/// 2. `<home_dir>/workflows/<id>/ui/index.html` (D17 Flow mini-programs)
pub fn resolve_app_entry(home_dir: &Path, app_id: &str) -> Option<(PathBuf, PathBuf)> {
    if !is_valid_app_id(app_id) {
        return None;
    }
    let ui_root = home_dir.join("ui/apps").join(app_id);
    let ui_entry = ui_root.join("index.html");
    if ui_entry.is_file() {
        return Some((ui_entry, ui_root));
    }
    let wf_root = home_dir.join("workflows").join(app_id).join("ui");
    let wf_entry = wf_root.join("index.html");
    if wf_entry.is_file() {
        return Some((wf_entry, wf_root));
    }
    None
}

/// Validate and extract an Android package name from a Baize Desktop Android app tile ID
/// (`"android:com.tencent.mm"` -> `Some("com.tencent.mm")`).
pub fn parse_android_app_id(id: &str) -> Option<&str> {
    let pkg = id.strip_prefix("android:")?.trim();
    if pkg.len() < 3 || pkg.len() > 128 || !pkg.contains('.') {
        return None;
    }
    if pkg.starts_with('.') || pkg.ends_with('.') || pkg.contains("..") {
        return None;
    }
    if pkg
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
    {
        Some(pkg)
    } else {
        None
    }
}

/// Discover all installed desktop mini-programs under BOTH `<home_dir>/ui/apps/<id>/`
/// and `<home_dir>/workflows/<id>/ui/index.html`, pinned core-first then newest-first.
pub fn discover_apps(home_dir: &Path) -> Vec<Value> {
    let mut rows: Vec<(SystemTime, String, Value)> = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    let apps_dir = home_dir.join("ui/apps");
    if let Ok(rd) = std::fs::read_dir(&apps_dir) {
        for entry in rd.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let Some(id) = dir.file_name().and_then(|s| s.to_str()).map(str::to_string) else {
                continue;
            };
            if !is_valid_app_id(&id) {
                continue;
            }
            let meta_path = dir.join("app.json");
            let meta: Value = std::fs::read_to_string(&meta_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or(Value::Null);
            let author = meta
                .get("author")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("");
            let version = meta
                .get("version")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");

            if let Some(spec) = parse_tui_app_spec(&id, &meta) {
                let mtime = std::fs::metadata(&meta_path)
                    .and_then(|m| m.modified())
                    .unwrap_or(UNIX_EPOCH);
                seen_ids.insert(id.clone());
                rows.push((
                    mtime,
                    id.clone(),
                    json!({
                        "id": id,
                        "title": spec.title,
                        "kind": "tui",
                        "icon": spec.icon,
                        "author": author,
                        "version": version,
                    }),
                ));
                continue;
            }

            let index = dir.join("index.html");
            if !index.is_file() {
                continue;
            }
            let mtime = std::fs::metadata(&index)
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            let title = meta
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| extract_html_title(&index))
                .unwrap_or_else(|| id.clone());
            let icon = meta
                .get("icon")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&id);
            let kind = meta
                .get("kind")
                .and_then(|v| v.as_str())
                .filter(|&k| matches!(k, "web" | "hybrid" | "flow"))
                .unwrap_or("web");
            let description = meta
                .get("description")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            seen_ids.insert(id.clone());
            rows.push((
                mtime,
                id.clone(),
                json!({
                    "id": id,
                    "title": title,
                    "kind": kind,
                    "icon": icon,
                    "author": author,
                    "version": version,
                    "description": description,
                    "has_backend": kind == "hybrid",
                    "system": crate::jianmu_host::is_protected_core_app(&id),
                }),
            ));
        }
    }

    // Also auto-discover D17 Flow mini-programs under `<home_dir>/workflows/<id>/ui/index.html`
    let wf_dir = home_dir.join("workflows");
    if let Ok(rd) = std::fs::read_dir(&wf_dir) {
        for entry in rd.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let Some(id) = dir.file_name().and_then(|s| s.to_str()).map(str::to_string) else {
                continue;
            };
            if !is_valid_app_id(&id) || seen_ids.contains(&id) {
                continue;
            }
            let ui_dir = dir.join("ui");
            let index = ui_dir.join("index.html");
            if !index.is_file() {
                continue;
            }
            let meta: Value = std::fs::read_to_string(ui_dir.join("app.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or(Value::Null);
            let mtime = std::fs::metadata(&index)
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            let title = meta
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| extract_html_title(&index))
                .unwrap_or_else(|| id.clone());
            let icon = meta
                .get("icon")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&id);
            rows.push((
                mtime,
                id.clone(),
                json!({
                    "id": id,
                    "title": title,
                    "kind": "flow",
                    "icon": icon,
                    "author": "白泽 Flow",
                    "version": "",
                    "system": false,
                }),
            ));
        }
    }

    // Auto-surface legacy raw Android container icon ONLY when images are staged AND the
    // dedicated App Store manager 「太虚」 (`taixu`) is not installed (avoid duplicate tiles).
    if !seen_ids.contains("android") && !seen_ids.contains("taixu") {
        let state_dir = std::env::var("BAIZE_ANDROID_STATE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("/var/lib/baize-android"));
        if state_dir.join("images/system.img").is_file() {
            seen_ids.insert("android".to_string());
            rows.push((
                UNIX_EPOCH,
                "android".to_string(),
                json!({
                    "id": "android",
                    "title": "安卓",
                    "kind": "android",
                    "icon": "android",
                    "author": "Baize Android",
                    "version": "13",
                    "description": "原生隔离 Android 13 容器",
                    "system": true,
                }),
            ));
        }
    }

    // Surface installed Android user apps (`<home_dir>/android/apps.json`) directly as native
    // Baize Desktop tiles (`android:<package>`, e.g. `android:com.tencent.mm` -> 「微信」).
    let android_apps_path = home_dir.join("android/apps.json");
    if let Ok(raw) = std::fs::read_to_string(&android_apps_path)
        && let Ok(entries) = serde_json::from_str::<Vec<Value>>(&raw)
    {
        for ent in entries {
            let Some(pkg) = ent.get("package").and_then(|v| v.as_str()).map(str::trim) else {
                continue;
            };
            let tile_id = format!("android:{pkg}");
            if parse_android_app_id(&tile_id).is_none() || seen_ids.contains(&tile_id) {
                continue;
            }
            let title = ent
                .get("title")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(pkg);
            let icon = ent
                .get("icon")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("android-app");
            let activity = ent
                .get("activity")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            let ts = ent
                .get("installed_at")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let mtime = UNIX_EPOCH + Duration::from_secs(ts);
            seen_ids.insert(tile_id.clone());
            rows.push((
                mtime,
                tile_id.clone(),
                json!({
                    "id": tile_id,
                    "title": title,
                    "kind": "android-app",
                    "icon": icon,
                    "package": pkg,
                    "activity": activity,
                    "author": "Android",
                    "version": "",
                    "system": false,
                }),
            ));
        }
    }

    let core_rank = |id: &str| -> u8 {
        match id {
            "phone" => 0,
            "sms" => 1,
            "jianmu" => 2,
            "mail" => 3,
            "store" => 4,
            "camera" => 5,
            "photos" => 6,
            "video" => 7,
            "music" => 8,
            "files" => 9,
            "settings" => 10,
            "android" => 11,
            "morning-report" => 12,
            "grok" => 13,
            "claude" => 14,
            "codex" => 15,
            "terminal" => 16,
            _ => 17,
        }
    };
    rows.sort_by(|a, b| {
        core_rank(&a.1)
            .cmp(&core_rank(&b.1))
            .then_with(|| b.0.cmp(&a.0))
            .then_with(|| a.1.cmp(&b.1))
    });
    rows.into_iter().map(|(_, _, v)| v).collect()
}

/// Read-only live status & output snapshot for Flow & user research mini-programs.
pub fn flow_snapshot(home_dir: &Path, flow_id: &str) -> Result<Value, String> {
    match flow_id.trim() {
        "morning-report" => {
            let out_dir = home_dir.join("workflows/morning-report/output");
            let mut items: Vec<(SystemTime, String, String)> = Vec::new();
            if let Ok(rd) = std::fs::read_dir(&out_dir) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if !p.is_file() {
                        continue;
                    }
                    let name = ent.file_name().to_string_lossy().to_string();
                    if name.starts_with('.') {
                        continue;
                    }
                    let mt = std::fs::metadata(&p)
                        .and_then(|m| m.modified())
                        .unwrap_or(UNIX_EPOCH);
                    let content = std::fs::read_to_string(&p).unwrap_or_default();
                    let trimmed: String = content.chars().take(6000).collect();
                    items.push((mt, name, trimmed));
                }
            }
            items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
            let reports: Vec<Value> = items
                .into_iter()
                .take(10)
                .map(|(mt, name, content)| {
                    let ts = mt.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                    json!({ "name": name, "ts": ts, "content": content })
                })
                .collect();
            Ok(json!({ "flow": "morning-report", "reports": reports }))
        }
        other => {
            if crate::research_host::resolve_project(home_dir, other).is_some() {
                crate::research_host::research_snapshot(home_dir, other, "")
            } else {
                Err(format!("未知 Flow: {other}"))
            }
        }
    }
}

/// Safely pause or resume a `/home/research/<name>/` loop by renaming `program.md` <-> `program.md.off`.
pub fn toggle_research(home_dir: &Path, name: &str, enabled: bool) -> Result<Value, String> {
    crate::research_host::research_toggle(home_dir, name, enabled)
}

/// Strictly jailed uninstall: ONLY deletes `<home_dir>/ui/apps/<id>` after verifying canonical
/// parent == canonical `<home_dir>/ui/apps`. If `app.json` declares a `managed_bin` file whose
/// canonical parent is strictly `<home_dir>/apps/bin`, also removes that user-installed binary.
pub fn delete_app_jailed(home_dir: &Path, id: &str) -> Result<Vec<Value>, String> {
    if let Some(pkg) = parse_android_app_id(id) {
        if Path::new(crate::android_host::ANDROID_BIN).is_file() {
            let _ = Command::new(crate::android_host::ANDROID_BIN)
                .args(["uninstall", pkg])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let reg_path = home_dir.join("android/apps.json");
        if let Ok(raw) = std::fs::read_to_string(&reg_path)
            && let Ok(mut entries) = serde_json::from_str::<Vec<Value>>(&raw)
        {
            entries.retain(|e| e.get("package").and_then(|v| v.as_str()) != Some(pkg));
            if let Ok(out) = serde_json::to_string_pretty(&entries) {
                let tmp = reg_path.with_extension("json.tmp");
                if std::fs::write(&tmp, out).is_ok() {
                    let _ = std::fs::rename(&tmp, &reg_path);
                }
            }
        }
        return Ok(discover_apps(home_dir));
    }
    if !is_valid_app_id(id) {
        return Err(format!("非法应用 ID: {id}"));
    }
    if crate::jianmu_host::is_protected_core_app(id) {
        return Err(format!("「{id}」为系统核心应用，不可删除"));
    }
    let apps_root = home_dir.join("ui/apps");
    let apps_canon = std::fs::canonicalize(&apps_root)
        .map_err(|e| format!("apps 目录不可访问: {e}"))?;
    let target = apps_root.join(id);
    if !target.exists() {
        return Err(format!("未找到应用: {id}"));
    }
    let target_canon = std::fs::canonicalize(&target)
        .map_err(|e| format!("目标路径解析失败: {e}"))?;
    if target_canon.parent() != Some(apps_canon.as_path()) {
        return Err("安全拦截：禁止删除 /home/ui/apps 之外的路径".into());
    }

    if let Some(managed_bin) = std::fs::read_to_string(target_canon.join("app.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("managed_bin").and_then(|b| b.as_str()).map(str::to_string))
    {
        let bin_dir = home_dir.join("apps/bin");
        if let (Ok(bin_dir_canon), Ok(bin_canon)) = (
            std::fs::canonicalize(&bin_dir),
            std::fs::canonicalize(&managed_bin),
        )
            && bin_canon.parent() == Some(bin_dir_canon.as_path()) && bin_canon.is_file() {
                let _ = std::fs::remove_file(&bin_canon);
            }
    }

    std::fs::remove_dir_all(&target_canon)
        .map_err(|e| format!("删除应用失败: {e}"))?;
    Ok(discover_apps(home_dir))
}

/// Returns true when a scanned QR payload represents a shareable `baize` mini-app.
pub fn is_app_install_qr(raw: &str) -> bool {
    let t = raw.trim();
    t.starts_with("BAIZEAPP1:")
        || t.starts_with("baize://install")
        || t.starts_with("http://")
        || t.starts_with("https://")
}

/// Validate & install a mini-app from a scanned QR payload into `<home_dir>/ui/apps/<id>/`.
///
/// Supports:
/// - `BAIZEAPP1:<id>:<title>:<base64-html>` (inline single-file HTML)
/// - `baize://install?url=<http(s)-url>[&id=...][&name=...][&author=...][&sha256=...]`
/// - Direct `http(s)://...` URL pointing to EITHER a `.baizeapp.tar.gz` (`baize.app.v1` bundle,
///   supporting `web` / `hybrid` Rust backend / `tui`) OR a standalone `.html` file.
pub fn install_app_from_qr(home_dir: &Path, raw: &str) -> Result<(String, String), String> {
    let t = raw.trim();
    if let Some(rest) = t.strip_prefix("BAIZEAPP1:") {
        let mut parts = rest.splitn(3, ':');
        let id = parts.next().unwrap_or("").trim().to_string();
        let title = parts.next().unwrap_or("").trim().to_string();
        let b64 = parts.next().unwrap_or("").trim();
        if !is_valid_app_id(&id) {
            return Err("分享码应用 ID 非法".into());
        }
        if crate::jianmu_host::is_protected_core_app(&id) {
            return Err(format!("「{id}」为系统核心应用，禁止覆盖安装"));
        }
        let bytes = base64_decode(b64).ok_or_else(|| "分享码内容解码失败".to_string())?;
        if bytes.is_empty() || bytes.len() > MAX_HTML_APP_BYTES {
            return Err("应用包体积超限".into());
        }
        let final_title = if title.is_empty() { id.clone() } else { title };
        return install_single_html_app(home_dir, &id, &final_title, "二维码分享", "qr-inline", &bytes);
    }

    if !(t.starts_with("baize://install") || t.starts_with("http://") || t.starts_with("https://")) {
        return Err("不是白泽微应用安装码".into());
    }

    let parsed = parse_install_url(t)?;
    let url_lower = parsed
        .url
        .split('?')
        .next()
        .unwrap_or(&parsed.url)
        .to_ascii_lowercase();
    let expect_bundle = url_lower.ends_with(".baizeapp.tar.gz")
        || url_lower.ends_with(".tar.gz")
        || url_lower.ends_with(".tgz");
    let bytes = fetch_url_bytes(&parsed.url, MAX_BUNDLE_COMPRESSED_BYTES)?;

    // Auto-detect gzip magic bytes (`1f 8b`) or `.tar.gz`/`.tgz` -> `baize.app.v1` bundle
    if expect_bundle || (bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b) {
        let (id, title, _kind) = install_baizeapp_bundle_bytes(
            home_dir,
            &bytes,
            parsed.sha256.as_deref(),
            &parsed.url,
        )?;
        return Ok((id, title));
    }

    if bytes.len() > MAX_HTML_APP_BYTES {
        return Err("单文件 HTML 微应用超过 2MB 上限（多文件或 Rust 后端请打包为 .baizeapp.tar.gz）".into());
    }
    if let Some(ref want) = parsed.sha256 {
        verify_sha256_hex(&bytes, want)?;
    }

    let derived_id = sanitize_app_id(
        parsed
            .id
            .as_deref()
            .unwrap_or_else(|| derive_id_from_url(&parsed.url)),
    );
    if !is_valid_app_id(&derived_id) {
        return Err("无法解析合法应用 ID".into());
    }
    if crate::jianmu_host::is_protected_core_app(&derived_id) {
        return Err(format!("「{derived_id}」为系统核心应用，禁止覆盖安装"));
    }
    let author = parsed.author.unwrap_or_else(|| "扫码分享".into());
    let title = parsed.name.unwrap_or_else(|| derived_id.clone());
    install_single_html_app(home_dir, &derived_id, &title, &author, &parsed.url, &bytes)
}

fn install_single_html_app(
    home_dir: &Path,
    id: &str,
    title: &str,
    author: &str,
    source: &str,
    html_bytes: &[u8],
) -> Result<(String, String), String> {
    let stage_dir = std::env::temp_dir().join(format!(
        "baize-qr-install-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&stage_dir);
    std::fs::create_dir_all(&stage_dir).map_err(|e| format!("创建暂存目录失败: {e}"))?;
    let stage_index = stage_dir.join("index.html");
    std::fs::write(&stage_index, html_bytes).map_err(|e| format!("写入暂存页失败: {e}"))?;

    if let Err(err) = run_diting_ui_check(&stage_index, &stage_dir) {
        let _ = std::fs::remove_dir_all(&stage_dir);
        return Err(err);
    }

    let final_title = if title == id {
        extract_html_title(&stage_index).unwrap_or_else(|| title.to_string())
    } else {
        title.to_string()
    };

    let dest_dir = home_dir.join("ui/apps").join(id);
    std::fs::create_dir_all(&dest_dir).map_err(|e| format!("创建应用目录失败: {e}"))?;
    std::fs::write(dest_dir.join("index.html"), html_bytes)
        .map_err(|e| format!("安装应用失败: {e}"))?;
    let meta = json!({
        "schema": "baize.app.v1",
        "id": id,
        "name": final_title,
        "kind": "web",
        "author": author,
        "version": "1.0.0",
        "source": source,
    });
    let _ = std::fs::write(
        dest_dir.join("app.json"),
        serde_json::to_string_pretty(&meta).unwrap_or_default(),
    );
    let _ = std::fs::remove_dir_all(&stage_dir);

    write_open_app_signal_atomic(
        home_dir,
        &json!({
            "refresh_apps": true,
            "toast": format!("已扫码安装「{final_title}」"),
        })
        .to_string(),
    );
    Ok((id.to_string(), final_title))
}

/// Parse & validate `backend` metadata for a `kind: "hybrid"` app inside `app_dir`.
///
/// Security invariants:
/// - `backend.bin` MUST be `"bin/<single-filename>"` inside `app_dir/bin/`.
/// - Canonicalized binary parent MUST equal canonicalized `app_dir/bin/` (blocks symlink escape).
/// - Dangerous env overrides (`LD_PRELOAD`, `LD_LIBRARY_PATH`, `DYLD_*`, `PATH`, `HOME`, `BAIZE_APP_*`)
///   are rejected.
pub fn parse_hybrid_backend_spec(
    app_dir: &Path,
    meta: &Value,
) -> Result<HybridBackendSpec, String> {
    if meta.get("kind").and_then(|v| v.as_str()) != Some("hybrid") {
        return Err("应用未声明 kind = \"hybrid\"".into());
    }
    let backend = meta
        .get("backend")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "hybrid 应用缺少 backend 对象配置".to_string())?;
    let bin_raw = backend
        .get("bin")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("");
    let bin_name = bin_raw
        .strip_prefix("bin/")
        .ok_or_else(|| format!("安全拦截：backend.bin 必须为 bin/<单文件名>，收到 '{bin_raw}'"))?;
    if bin_name.is_empty()
        || bin_name.contains('/')
        || bin_name.contains('\\')
        || bin_name.contains('\0')
        || bin_name == "."
        || bin_name == ".."
        || bin_name.starts_with('.')
    {
        return Err(format!("安全拦截：backend.bin 文件名非法 '{bin_raw}'"));
    }

    let app_dir_canon = std::fs::canonicalize(app_dir)
        .map_err(|e| format!("应用目录不可访问: {e}"))?;
    let bin_dir = app_dir_canon.join("bin");
    let bin_dir_canon = std::fs::canonicalize(&bin_dir)
        .map_err(|_| format!("缺少应用后端目录 {}", bin_dir.display()))?;
    if bin_dir_canon.parent() != Some(app_dir_canon.as_path()) {
        return Err("安全拦截：应用 bin 目录越界".into());
    }
    let bin_cand = bin_dir_canon.join(bin_name);
    let bin_canon = std::fs::canonicalize(&bin_cand)
        .map_err(|_| format!("缺少应用后端可执行文件: {bin_raw}"))?;
    if bin_canon.parent() != Some(bin_dir_canon.as_path()) || !bin_canon.is_file() {
        return Err(format!("安全拦截：应用后端 {bin_raw} 越界或非普通文件"));
    }

    let timeout_secs = backend
        .get("timeout_secs")
        .and_then(|v| v.as_u64())
        .unwrap_or(DEFAULT_APP_EXEC_TIMEOUT_SECS)
        .clamp(1, MAX_APP_EXEC_TIMEOUT_SECS);
    let network = backend
        .get("network")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let mut env = Vec::new();
    if let Some(obj) = backend.get("env").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            let kt = k.trim();
            let ku = kt.to_ascii_uppercase();
            if kt.is_empty()
                || kt.contains('\0')
                || kt.contains('=')
                || ku == "PATH"
                || ku == "HOME"
                || ku == "LD_PRELOAD"
                || ku == "LD_LIBRARY_PATH"
                || ku.starts_with("DYLD_")
                || ku.starts_with("BAIZE_APP_")
            {
                return Err(format!("安全拦截：backend.env 禁止覆盖系统变量 '{kt}'"));
            }
            if let Some(vs) = v.as_str() {
                if vs.contains('\0') {
                    return Err(format!("backend.env['{kt}'] 包含非法 NUL 字节"));
                }
                env.push((kt.to_string(), vs.to_string()));
            }
        }
    }

    Ok(HybridBackendSpec {
        app_dir: app_dir_canon,
        bin_path: bin_canon,
        timeout_secs,
        network,
        env,
    })
}

fn read_bounded<R: Read>(mut reader: R, limit: usize) -> (Vec<u8>, bool) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut truncated = false;
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() < limit {
                    let take = (limit - buf.len()).min(n);
                    buf.extend_from_slice(&chunk[..take]);
                    if take < n {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
            Err(_) => break,
        }
    }
    (buf, truncated)
}

/// Jailed `app_exec` RPC for `baize.app.v1` `kind: "hybrid"` applications.
///
/// - Only session `"app-<id>"` may execute its own declared `backend.bin` (never another app's).
/// - Direct `execve` (no shell), bounded args/stdin/stdout/stderr, enforced timeout + kill.
/// - Clean allowlisted environment (`env_clear()`): OS/LLM/voice/relay secrets are NEVER passed.
/// - Private per-app data root `/home/data/<id>` (`0700`) exported as `HOME` & `BAIZE_APP_DATA`.
pub fn app_exec_jailed(
    home_dir: &Path,
    session: &str,
    args: &[String],
    stdin_str: Option<&str>,
    timeout_override: Option<u64>,
) -> Result<Value, String> {
    let app_id = session
        .strip_prefix("app-")
        .ok_or_else(|| "权限拒绝：仅已打开的微应用会话可调用 app_exec".to_string())?;
    if !is_valid_app_id(app_id) {
        return Err(format!("非法应用会话 ID: {app_id}"));
    }
    if args.len() > MAX_APP_EXEC_ARGS {
        return Err(format!("参数过多（上限 {MAX_APP_EXEC_ARGS}）"));
    }
    for (i, a) in args.iter().enumerate() {
        if a.len() > MAX_APP_EXEC_ARG_BYTES || a.contains('\0') {
            return Err(format!("参数[{i}] 过长或包含非法 NUL 字节"));
        }
    }
    if let Some(s) = stdin_str
        && s.len() > MAX_APP_EXEC_STDIN_BYTES
    {
        return Err(format!(
            "stdin 超过上限（{} MiB）",
            MAX_APP_EXEC_STDIN_BYTES / (1024 * 1024)
        ));
    }

    let app_dir = home_dir.join("ui/apps").join(app_id);
    let meta_raw = std::fs::read_to_string(app_dir.join("app.json"))
        .map_err(|_| format!("未找到应用配置 {app_id}/app.json"))?;
    let meta: Value = serde_json::from_str(&meta_raw)
        .map_err(|e| format!("解析 {app_id}/app.json 失败: {e}"))?;
    let spec = parse_hybrid_backend_spec(&app_dir, &meta)?;

    let data_dir = home_dir.join("data").join(app_id);
    std::fs::create_dir_all(&data_dir).map_err(|e| format!("创建应用数据目录失败: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&data_dir, std::fs::Permissions::from_mode(0o700));
    }

    let timeout_secs = match timeout_override {
        Some(t) if t > 0 => t.min(spec.timeout_secs).min(MAX_APP_EXEC_TIMEOUT_SECS),
        _ => spec.timeout_secs,
    };

    let mut cmd = Command::new(&spec.bin_path);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Put the child in its own process group so timeout/exit kills the entire subtree
        // (preventing orphaned grandchildren from holding stdout/stderr pipes open).
        cmd.process_group(0);
        #[cfg(target_os = "linux")]
        unsafe {
            cmd.pre_exec(|| {
                let _ = libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
                Ok(())
            });
        }
    }
    cmd.args(args)
        .current_dir(&data_dir)
        .env_clear()
        .env("HOME", &data_dir)
        .env("BAIZE_APP_ID", app_id)
        .env("BAIZE_APP_DIR", &spec.app_dir)
        .env("BAIZE_APP_DATA", &data_dir)
        .env("TMPDIR", std::env::temp_dir())
        .env("PATH", "/usr/bin:/bin")
        .env("SSL_CERT_FILE", "/etc/ssl/certs/ca-certificates.crt")
        .stdin(if stdin_str.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if spec.network
        && let Some(proxy_envs) = crate::settings_host::configured_tui_proxy_env()
    {
        for (k, v) in proxy_envs {
            cmd.env(k, v);
        }
    }
    for (k, v) in &spec.env {
        cmd.env(k, v);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动应用后端失败（{}）: {e}", spec.bin_path.display()))?;

    let stdin_writer = if let (Some(data), Some(mut pipe)) = (stdin_str, child.stdin.take()) {
        let bytes = data.as_bytes().to_vec();
        Some(std::thread::spawn(move || {
            let _ = pipe.write_all(&bytes);
        }))
    } else {
        None
    };

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let out_handle = std::thread::spawn(move || {
        stdout_pipe
            .map(|p| read_bounded(p, MAX_APP_EXEC_OUTPUT_BYTES))
            .unwrap_or_default()
    });
    let err_handle = std::thread::spawn(move || {
        stderr_pipe
            .map(|p| read_bounded(p, MAX_APP_EXEC_OUTPUT_BYTES))
            .unwrap_or_default()
    });

    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                #[cfg(unix)]
                {
                    let pid = child.id() as libc::pid_t;
                    if pid > 0 {
                        // Clean up any lingering backgrounded grandchildren in this private pgrp.
                        unsafe {
                            libc::kill(-pid, libc::SIGKILL);
                        }
                    }
                }
                break Some(st);
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    #[cfg(unix)]
                    {
                        let pid = child.id() as libc::pid_t;
                        if pid > 0 {
                            // SAFETY: child was spawned with process_group(0), so -pid targets only its subtree.
                            unsafe {
                                libc::kill(-pid, libc::SIGKILL);
                            }
                        }
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("等待应用后端退出异常: {e}"));
            }
        }
    };

    if let Some(h) = stdin_writer {
        let _ = h.join();
    }
    let (out_bytes, out_trunc) = out_handle.join().unwrap_or_default();
    let (err_bytes, err_trunc) = err_handle.join().unwrap_or_default();

    let stdout = String::from_utf8_lossy(&out_bytes).into_owned();
    let stderr = String::from_utf8_lossy(&err_bytes).into_owned();
    let exit_code = status.and_then(|s| s.code());
    let ok = !timed_out && exit_code == Some(0);
    let trimmed = stdout.trim();
    let parsed_json = if !out_trunc && (trimmed.starts_with('{') || trimmed.starts_with('[')) {
        serde_json::from_str::<Value>(trimmed).ok()
    } else {
        None
    };

    Ok(json!({
        "ok": ok,
        "exit_code": exit_code,
        "timed_out": timed_out,
        "stdout": stdout,
        "stderr": stderr,
        "truncated": out_trunc || err_trunc,
        "json": parsed_json,
    }))
}

fn verify_sha256_hex(bytes: &[u8], expected_hex: &str) -> Result<(), String> {
    let want = expected_hex.trim().to_ascii_lowercase();
    if want.is_empty() {
        return Ok(());
    }
    if want.len() != 64 || !want.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("无效的 SHA-256 校验值（需为 64 位十六进制）".into());
    }
    let got = hex::encode(Sha256::digest(bytes));
    if got != want {
        return Err(format!("SHA-256 校验失败：期望 {want}，实际 {got}"));
    }
    Ok(())
}

fn parse_tar_octal(field: &[u8]) -> Result<u64, String> {
    // Support GNU base-256 big-endian sizes (high bit set on first byte)
    if let Some(&first) = field.first()
        && (first & 0x80) != 0
    {
        let mut acc: u64 = (first & 0x7f) as u64;
        for &b in &field[1..] {
            acc = acc
                .checked_shl(8)
                .ok_or_else(|| "tar 文件体积溢出".to_string())?
                | (b as u64);
        }
        return Ok(acc);
    }
    let s = std::str::from_utf8(field)
        .unwrap_or("")
        .trim_matches(|c| c == '\0' || c == ' ');
    if s.is_empty() {
        return Ok(0);
    }
    u64::from_str_radix(s, 8).map_err(|_| format!("tar 八进制字段无效: '{s}'"))
}

fn parse_pax_path(pax_bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(pax_bytes).ok()?;
    let mut rest = text;
    while !rest.is_empty() {
        let sp = rest.find(' ')?;
        let len: usize = rest[..sp].parse().ok()?;
        if len == 0 || len > rest.len() {
            break;
        }
        let rec = &rest[sp + 1..len];
        if let Some(val) = rec.strip_prefix("path=") {
            return Some(val.trim_end_matches('\n').to_string());
        }
        rest = &rest[len..];
    }
    None
}

fn sanitize_tar_rel_path(raw: &str) -> Result<Option<PathBuf>, String> {
    if raw.contains('\0') || raw.contains('\\') {
        return Err(format!("安全拦截：tar 路径包含非法字符 '{raw}'"));
    }
    let mut s = raw.trim();
    if s.starts_with('/') {
        return Err(format!("安全拦截：tar 禁止绝对路径 '{raw}'"));
    }
    while let Some(stripped) = s.strip_prefix("./") {
        s = stripped;
    }
    let s = s.trim_end_matches('/');
    if s.is_empty() || s == "." {
        return Ok(None);
    }
    let mut rel = PathBuf::new();
    for seg in s.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(format!("安全拦截：tar 禁止目录穿越 '{raw}'"));
        }
        rel.push(seg);
    }
    if rel.as_os_str().is_empty() {
        return Ok(None);
    }
    // Skip macOS resource forks / Finder metadata automatically
    if let Some(fname) = rel.file_name().and_then(|n| n.to_str())
        && (fname == ".DS_Store" || fname.starts_with("._"))
    {
        return Ok(None);
    }
    Ok(Some(rel))
}

struct ExtractedEntry {
    rel: PathBuf,
    is_dir: bool,
    mode: u32,
    data: Vec<u8>,
}

fn extract_tar_gz_safe(tar_gz_bytes: &[u8]) -> Result<Vec<ExtractedEntry>, String> {
    if tar_gz_bytes.is_empty() || tar_gz_bytes.len() > MAX_BUNDLE_COMPRESSED_BYTES {
        return Err(format!(
            "应用包体积为空或超过 {} MiB 上限",
            MAX_BUNDLE_COMPRESSED_BYTES / (1024 * 1024)
        ));
    }
    let mut gz = GzDecoder::new(tar_gz_bytes);
    let mut entries: Vec<ExtractedEntry> = Vec::new();
    let mut total_bytes: usize = 0;
    let mut pax_path: Option<String> = None;
    let mut gnu_long_name: Option<String> = None;
    let mut hdr = [0u8; 512];

    loop {
        let mut filled = 0;
        while filled < 512 {
            match gz.read(&mut hdr[filled..]) {
                Ok(0) => break,
                Ok(n) => filled += n,
                Err(e) => return Err(format!("解压应用包失败: {e}")),
            }
        }
        if filled == 0 || hdr.iter().all(|&b| b == 0) {
            break;
        }
        if filled < 512 {
            return Err("应用包 tar 头不完整".into());
        }

        let name_raw = std::str::from_utf8(&hdr[0..100])
            .unwrap_or("")
            .trim_end_matches('\0');
        let prefix_raw = std::str::from_utf8(&hdr[345..500])
            .unwrap_or("")
            .trim_end_matches('\0');
        let mode = (parse_tar_octal(&hdr[100..108])? as u32) & 0o777;
        let size = parse_tar_octal(&hdr[124..136])? as usize;
        let typeflag = hdr[156];

        if size > MAX_BUNDLE_EXTRACTED_BYTES
            || total_bytes.saturating_add(size) > MAX_BUNDLE_EXTRACTED_BYTES
        {
            return Err(format!(
                "安全拦截：解压体积超过 {} MiB 上限",
                MAX_BUNDLE_EXTRACTED_BYTES / (1024 * 1024)
            ));
        }

        let mut data = vec![0u8; size];
        if size > 0 {
            gz.read_exact(&mut data)
                .map_err(|e| format!("读取 tar 文件内容失败: {e}"))?;
        }
        let pad = (512 - (size % 512)) % 512;
        if pad > 0 {
            let mut sink = [0u8; 512];
            gz.read_exact(&mut sink[..pad])
                .map_err(|e| format!("读取 tar 对齐填充失败: {e}"))?;
        }

        match typeflag {
            b'x' => {
                pax_path = parse_pax_path(&data);
                continue;
            }
            b'g' => continue,
            b'L' => {
                let s = String::from_utf8_lossy(&data)
                    .trim_end_matches('\0')
                    .to_string();
                gnu_long_name = Some(s);
                continue;
            }
            b'1' | b'2' => {
                return Err("安全拦截：.baizeapp.tar.gz 禁止包含软链接或硬链接".into());
            }
            b'3' | b'4' | b'6' => {
                return Err("安全拦截：.baizeapp.tar.gz 禁止包含设备或管道节点".into());
            }
            b'0' | 0 | b'5' => {}
            other => {
                return Err(format!("不支持的 tar 条目类型: 0x{other:02x}"));
            }
        }

        let full_name = if let Some(p) = pax_path.take() {
            gnu_long_name = None;
            p
        } else if let Some(p) = gnu_long_name.take() {
            p
        } else if !prefix_raw.is_empty() {
            format!("{prefix_raw}/{name_raw}")
        } else {
            name_raw.to_string()
        };

        let Some(rel) = sanitize_tar_rel_path(&full_name)? else {
            continue;
        };
        entries.push(ExtractedEntry {
            rel,
            is_dir: typeflag == b'5',
            mode,
            data,
        });
        total_bytes = total_bytes.saturating_add(size);
        if entries.len() > MAX_BUNDLE_ENTRIES {
            return Err(format!("安全拦截：应用包文件数超过上限 ({MAX_BUNDLE_ENTRIES})"));
        }
    }
    Ok(entries)
}

/// Validate & atomically install a `baize.app.v1` `.baizeapp.tar.gz` bundle into
/// `<home_dir>/ui/apps/<id>/` (supporting `web`, `hybrid` Rust/native backend, and `tui`).
///
/// Returns `(id, title, kind)` on success. Preserves `<home_dir>/data/<id>/` across upgrades.
pub fn install_baizeapp_bundle_bytes(
    home_dir: &Path,
    tar_gz_bytes: &[u8],
    expected_sha256: Option<&str>,
    source: &str,
) -> Result<(String, String, String), String> {
    if let Some(want) = expected_sha256 {
        verify_sha256_hex(tar_gz_bytes, want)?;
    }
    let mut entries = extract_tar_gz_safe(tar_gz_bytes)?;
    if entries.is_empty() {
        return Err("应用包为空".into());
    }

    // Auto-strip single common wrapper directory if `<top>/app.json` exists and root `app.json` does not.
    let has_root_manifest = entries
        .iter()
        .any(|e| !e.is_dir && e.rel == Path::new("app.json"));
    if !has_root_manifest {
        let mut first_comps = entries
            .iter()
            .filter_map(|e| e.rel.components().next())
            .map(|c| c.as_os_str().to_os_string());
        if let Some(top) = first_comps.next()
            && first_comps.all(|c| c == top)
        {
            let top_path = PathBuf::from(&top);
            let mut stripped = Vec::with_capacity(entries.len());
            for mut e in entries {
                if let Ok(rest) = e.rel.strip_prefix(&top_path)
                    && !rest.as_os_str().is_empty()
                {
                    e.rel = rest.to_path_buf();
                    stripped.push(e);
                }
            }
            entries = stripped;
        }
    }

    let apps_root = home_dir.join("ui/apps");
    std::fs::create_dir_all(&apps_root).map_err(|e| format!("创建 apps 目录失败: {e}"))?;
    let stage_dir = apps_root.join(format!(
        ".stage-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&stage_dir);
    std::fs::create_dir_all(&stage_dir).map_err(|e| format!("创建暂存目录失败: {e}"))?;

    let write_res: Result<(), String> = (|| {
        for e in &entries {
            let dst = stage_dir.join(&e.rel);
            if e.is_dir {
                std::fs::create_dir_all(&dst).map_err(|err| format!("创建目录失败: {err}"))?;
            } else {
                if let Some(p) = dst.parent() {
                    std::fs::create_dir_all(p).map_err(|err| format!("创建父目录失败: {err}"))?;
                }
                std::fs::write(&dst, &e.data).map_err(|err| format!("解包文件失败: {err}"))?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let is_in_bin = e
                        .rel
                        .components()
                        .next()
                        .and_then(|c| c.as_os_str().to_str())
                        == Some("bin");
                    let perm = if is_in_bin || (e.mode & 0o111) != 0 {
                        0o755
                    } else {
                        0o644
                    };
                    let _ = std::fs::set_permissions(&dst, std::fs::Permissions::from_mode(perm));
                }
            }
        }
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = std::fs::remove_dir_all(&stage_dir);
        return Err(err);
    }

    let validate_res: Result<(String, String, String, Value), String> = (|| {
        let meta_path = stage_dir.join("app.json");
        let meta_raw = std::fs::read_to_string(&meta_path)
            .map_err(|_| "应用包缺少根目录 app.json".to_string())?;
        let mut meta: Value = serde_json::from_str(&meta_raw)
            .map_err(|e| format!("app.json 格式错误: {e}"))?;

        let id = meta
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if !is_valid_app_id(&id) {
            return Err(format!(
                "app.json 缺少合法的 id 字段（仅允许字母/数字/-/_，1..=48 字符，收到 '{id}'）"
            ));
        }
        if crate::jianmu_host::is_protected_core_app(&id) {
            return Err(format!("「{id}」为系统核心应用，禁止覆盖安装"));
        }
        // `taixu` holds privileged Android runtime RPCs (`taixu_*`); allow installing or
        // updating it ONLY from the official DupHub app market (never from QR / third-party feeds).
        if id == "taixu" && !is_official_duphub_app_url(source) {
            return Err("安全拦截：「taixu」仅允许从 DupHub 官方市场安装或更新".into());
        }

        let kind = meta
            .get("kind")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("web")
            .to_string();
        match kind.as_str() {
            "web" => {
                let idx = stage_dir.join("index.html");
                if !idx.is_file() {
                    return Err("web 应用包缺少 index.html".into());
                }
                run_diting_ui_check(&idx, &stage_dir)?;
            }
            "hybrid" => {
                let idx = stage_dir.join("index.html");
                if !idx.is_file() {
                    return Err("hybrid 应用包缺少 index.html".into());
                }
                let _ = parse_hybrid_backend_spec(&stage_dir, &meta)?;
                run_diting_ui_check(&idx, &stage_dir)?;
            }
            "tui" => {
                let Some(spec) = parse_tui_app_spec(&id, &meta) else {
                    return Err("tui 应用包的 app.json 缺少合法 exec 数组".into());
                };
                if !spec.exec[0].starts_with("bin/") {
                    return Err(format!(
                        "安全拦截：三方 tui 应用包的 exec[0] 必须为 bin/<单文件名>，收到 '{}'",
                        spec.exec[0]
                    ));
                }
                let _ = resolve_tui_binary_in(&spec.exec[0], home_dir, Some(&stage_dir))?;
            }
            other => {
                return Err(format!(
                    "不支持的 app.json kind='{other}'（合法值：web / hybrid / tui）"
                ));
            }
        }

        let title = meta
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| extract_html_title(&stage_dir.join("index.html")))
            .unwrap_or_else(|| id.clone());

        if let Some(obj) = meta.as_object_mut() {
            obj.entry("schema".to_string())
                .or_insert_with(|| json!("baize.app.v1"));
            obj.entry("source".to_string())
                .or_insert_with(|| json!(source));
        }
        Ok((id, title, kind, meta))
    })();

    let (id, title, kind, meta) = match validate_res {
        Ok(v) => v,
        Err(err) => {
            let _ = std::fs::remove_dir_all(&stage_dir);
            return Err(err);
        }
    };

    let _ = std::fs::write(
        stage_dir.join("app.json"),
        serde_json::to_string_pretty(&meta).unwrap_or_default(),
    );

    // Atomic swap into `<home_dir>/ui/apps/<id>` (preserving `/home/data/<id>`)
    let dest_dir = apps_root.join(&id);
    let backup_dir = apps_root.join(format!(".old-{id}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&backup_dir);
    let had_existing = dest_dir.exists();
    if had_existing
        && let Err(e) = std::fs::rename(&dest_dir, &backup_dir)
    {
        let _ = std::fs::remove_dir_all(&stage_dir);
        return Err(format!("备份旧版应用失败: {e}"));
    }
    if let Err(e) = std::fs::rename(&stage_dir, &dest_dir) {
        if had_existing {
            let _ = std::fs::rename(&backup_dir, &dest_dir);
        }
        let _ = std::fs::remove_dir_all(&stage_dir);
        return Err(format!("落位应用失败: {e}"));
    }
    let _ = std::fs::remove_dir_all(&backup_dir);

    let data_dir = home_dir.join("data").join(&id);
    let _ = std::fs::create_dir_all(&data_dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&data_dir, std::fs::Permissions::from_mode(0o700));
    }

    write_open_app_signal_atomic(
        home_dir,
        &json!({
            "refresh_apps": true,
            "toast": format!("已安装「{title}」({kind})"),
        })
        .to_string(),
    );
    Ok((id, title, kind))
}

fn run_diting_ui_check(entry: &Path, app_root: &Path) -> Result<(), String> {
    let (w, h) = hwd::from_path(&hwd::default_path())
        .ok()
        .map(|d| (d.panel.width as usize, d.panel.height as usize))
        .filter(|&(w, h)| w > 0 && h > 0)
        .unwrap_or((720, 1280));
    baize_common::run_diting_ui_check(entry, app_root, w, h, Duration::from_secs(12))
}

struct ParsedInstallUrl {
    url: String,
    id: Option<String>,
    name: Option<String>,
    author: Option<String>,
    sha256: Option<String>,
}

fn parse_install_url(raw: &str) -> Result<ParsedInstallUrl, String> {
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return Ok(ParsedInstallUrl {
            url: raw.to_string(),
            id: None,
            name: None,
            author: None,
            sha256: None,
        });
    }
    let q = raw
        .split_once('?')
        .map(|(_, q)| q)
        .ok_or_else(|| "缺少安装参数".to_string())?;
    let mut url = None;
    let mut id = None;
    let mut name = None;
    let mut author = None;
    let mut sha256 = None;
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let val = percent_decode_query(v);
            match k {
                "url" => url = Some(val),
                "id" => id = Some(val),
                "name" | "title" => name = Some(val),
                "author" => author = Some(val),
                "sha256" => sha256 = Some(val),
                _ => {}
            }
        }
    }
    let u = url.ok_or_else(|| "分享码缺少 url 字段".to_string())?;
    if !(u.starts_with("http://") || u.starts_with("https://")) {
        return Err("仅支持 http/https 应用源".into());
    }
    Ok(ParsedInstallUrl {
        url: u,
        id,
        name,
        author,
        sha256,
    })
}

/// Download a remote app bundle (`.baizeapp.tar.gz`) or single-file HTML app using
/// rustls-backed `aginx-download` (BusyBox `/bin/wget` crashes on HTTPS on Pixel 5 musl).
fn fetch_url_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let allow_http = std::env::var("BAIZE_ALLOW_INSECURE_HTTP").ok().as_deref() == Some("1");
    if !allow_http {
        crate::store_host::validate_public_https_url(url)?;
    }
    let seq = FETCH_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = std::env::temp_dir().join(format!("baize-fetch-{}-{seq}.bin", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let dl_bin = ["/usr/bin/aginx-download", "/var/bin/aginx-download"]
        .into_iter()
        .find(|p| Path::new(p).is_file());
    let status = if let Some(bin) = dl_bin {
        Command::new(bin)
            .arg(url)
            .arg(&tmp)
            .status()
            .map_err(|e| format!("下载工具不可用: {e}"))?
    } else {
        Command::new("curl")
            .args(["-fsSL", "--max-time", "30", "-o"])
            .arg(&tmp)
            .arg(url)
            .status()
            .map_err(|e| format!("下载工具不可用: {e}"))?
    };
    if !status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err("下载应用包失败，请检查网络或链接".into());
    }
    let bytes = std::fs::read(&tmp).map_err(|e| format!("读取下载文件失败: {e}"))?;
    let _ = std::fs::remove_file(&tmp);
    if bytes.is_empty() || bytes.len() > max_bytes {
        return Err(format!(
            "下载文件为空或超过 {} MiB 上限",
            max_bytes / (1024 * 1024)
        ));
    }
    Ok(bytes)
}

fn derive_id_from_url(url: &str) -> &str {
    let clean = url.split('?').next().unwrap_or(url).trim_end_matches('/');
    let seg = clean.rsplit('/').next().unwrap_or("shared-app");
    seg.strip_suffix(".baizeapp.tar.gz")
        .or_else(|| seg.strip_suffix(".tar.gz"))
        .or_else(|| seg.strip_suffix(".tgz"))
        .or_else(|| seg.strip_suffix(".html"))
        .or_else(|| seg.strip_suffix(".htm"))
        .unwrap_or(seg)
}

fn sanitize_app_id(raw: &str) -> String {
    let out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = out.trim_matches(|c| c == '-' || c == '.');
    if trimmed.is_empty() {
        "shared-app".to_string()
    } else {
        trimmed.chars().take(40).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;

    fn build_ustar_header(name: &str, mode: u32, size: usize, typeflag: u8) -> [u8; 512] {
        let mut hdr = [0u8; 512];
        let nb = name.as_bytes();
        hdr[..nb.len().min(100)].copy_from_slice(&nb[..nb.len().min(100)]);
        hdr[100..108].copy_from_slice(format!("{mode:07o}\0").as_bytes());
        hdr[108..116].copy_from_slice(b"0000000\0");
        hdr[116..124].copy_from_slice(b"0000000\0");
        hdr[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
        hdr[136..148].copy_from_slice(b"00000000000\0");
        hdr[148..156].copy_from_slice(b"        ");
        hdr[156] = typeflag;
        hdr[257..263].copy_from_slice(b"ustar\0");
        hdr[263..265].copy_from_slice(b"00");
        let cksum: u32 = hdr.iter().map(|&b| b as u32).sum();
        hdr[148..156].copy_from_slice(format!("{cksum:06o}\0 ").as_bytes());
        hdr
    }

    fn make_tar_gz(entries: &[(&str, u8, u32, &[u8])]) -> Vec<u8> {
        let mut tar = Vec::new();
        for &(name, tf, mode, body) in entries {
            tar.extend_from_slice(&build_ustar_header(name, mode, body.len(), tf));
            tar.extend_from_slice(body);
            let pad = (512 - (body.len() % 512)) % 512;
            if pad > 0 {
                tar.extend(std::iter::repeat_n(0u8, pad));
            }
        }
        tar.extend(std::iter::repeat_n(0u8, 1024));
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&tar).unwrap();
        gz.finish().unwrap()
    }

    fn temp_home(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "baize-app-test-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(p.join("ui/apps")).unwrap();
        p
    }

    #[test]
    fn hybrid_bundle_install_discover_exec_and_secret_strip() {
        let home = temp_home("hybrid-ok");
        let manifest = serde_json::to_vec(&json!({
            "schema": "baize.app.v1",
            "id": "demo-calc",
            "name": "原生演示",
            "version": "1.2.3",
            "kind": "hybrid",
            "author": "community",
            "backend": {
                "bin": "bin/calc-backend",
                "timeout_secs": 10,
                "network": false,
                "env": { "CUSTOM_MODE": "strict" }
            }
        }))
        .unwrap();
        let html = b"<!doctype html><title>Demo</title><body>ok</body>";
        let helper = b"#!/bin/sh\nread -r line || true\nprintf '{\"arg1\":\"%s\",\"stdin\":\"%s\",\"app_id\":\"%s\",\"mode\":\"%s\",\"leaked_key\":\"%s\"}\\n' \"$1\" \"$line\" \"$BAIZE_APP_ID\" \"$CUSTOM_MODE\" \"${OPENAI_API_KEY:-NONE}\"\n";

        // Wrap in a single top-level folder to verify auto-stripping too
        let bundle = make_tar_gz(&[
            ("demo-calc-1.2.3/app.json", b'0', 0o644, &manifest),
            ("demo-calc-1.2.3/index.html", b'0', 0o644, html),
            ("demo-calc-1.2.3/bin/calc-backend", b'0', 0o644, helper),
        ]);
        let sha = hex::encode(Sha256::digest(&bundle));

        let (id, title, kind) =
            install_baizeapp_bundle_bytes(&home, &bundle, Some(&sha), "test://demo").unwrap();
        assert_eq!(id, "demo-calc");
        assert_eq!(title, "原生演示");
        assert_eq!(kind, "hybrid");

        // Verify discover_apps preserves kind="hybrid" & has_backend=true
        let apps = discover_apps(&home);
        let found = apps.iter().find(|a| a["id"] == "demo-calc").unwrap();
        assert_eq!(found["kind"], "hybrid");
        assert_eq!(found["has_backend"], true);
        assert_eq!(found["version"], "1.2.3");

        // Verify jailed execution, stdin, JSON parse, and secret env stripping
        // SAFETY: isolated unit test setting a sentinel key to verify child env_clear() strips it.
        unsafe { std::env::set_var("OPENAI_API_KEY", "sk-secret-must-not-leak") };
        let res = app_exec_jailed(
            &home,
            "app-demo-calc",
            &["hello".to_string()],
            Some("payload-42\n"),
            Some(5),
        )
        .unwrap();
        assert_eq!(res["ok"], true);
        assert_eq!(res["exit_code"], 0);
        assert_eq!(res["timed_out"], false);
        assert_eq!(res["json"]["arg1"], "hello");
        assert_eq!(res["json"]["stdin"], "payload-42");
        assert_eq!(res["json"]["app_id"], "demo-calc");
        assert_eq!(res["json"]["mode"], "strict");
        assert_eq!(res["json"]["leaked_key"], "NONE");

        // Negative: non-app session ("home") or other app session cannot invoke demo-calc backend
        assert!(app_exec_jailed(&home, "home", &[], None, None).is_err());
        assert!(app_exec_jailed(&home, "app-other", &[], None, None).is_err());

        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn hybrid_exec_enforces_timeout() {
        let home = temp_home("hybrid-timeout");
        let manifest = serde_json::to_vec(&json!({
            "schema": "baize.app.v1",
            "id": "slow-app",
            "name": "慢任务",
            "kind": "hybrid",
            "backend": { "bin": "bin/slow", "timeout_secs": 1 }
        }))
        .unwrap();
        let bundle = make_tar_gz(&[
            ("app.json", b'0', 0o644, &manifest),
            ("index.html", b'0', 0o644, b"<html></html>"),
            ("bin/slow", b'0', 0o755, b"#!/bin/sh\nsleep 10\n"),
        ]);
        install_baizeapp_bundle_bytes(&home, &bundle, None, "test").unwrap();

        let started = Instant::now();
        let res = app_exec_jailed(&home, "app-slow-app", &[], None, Some(1)).unwrap();
        assert_eq!(res["timed_out"], true);
        assert_eq!(res["ok"], false);
        assert!(started.elapsed() < Duration::from_secs(4));

        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn tui_bundle_resolves_relative_bin_exec() {
        let home = temp_home("tui-bundle");
        let manifest = serde_json::to_vec(&json!({
            "schema": "baize.app.v1",
            "id": "my-tui",
            "name": "我的终端工具",
            "kind": "tui",
            "exec": ["bin/tool", "--color"]
        }))
        .unwrap();
        let bundle = make_tar_gz(&[
            ("app.json", b'0', 0o644, &manifest),
            ("bin/tool", b'0', 0o755, b"#!/bin/sh\necho hi\n"),
        ]);
        let (id, _, kind) =
            install_baizeapp_bundle_bytes(&home, &bundle, None, "test").unwrap();
        assert_eq!(id, "my-tui");
        assert_eq!(kind, "tui");

        let act = try_prepare_tui_app("my-tui", "", &home)
            .expect("should match tui")
            .expect("should resolve relative bin/tool");
        match act {
            HostAction::OpenTuiApp { exec, .. } => {
                assert!(exec[0].ends_with("/ui/apps/my-tui/bin/tool"));
                assert_eq!(exec[1], "--color");
            }
            other => panic!("unexpected action: {other:?}"),
        }

        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn bundle_security_rejects_bad_sha_traversal_symlink_core_and_escape() {
        let home = temp_home("security");
        let ok_manifest = serde_json::to_vec(&json!({
            "id": "safe-app",
            "name": "Safe",
            "kind": "web"
        }))
        .unwrap();

        // 1. SHA-256 mismatch
        let ok_bundle = make_tar_gz(&[
            ("app.json", b'0', 0o644, &ok_manifest),
            ("index.html", b'0', 0o644, b"<html></html>"),
        ]);
        let wrong_sha = "0".repeat(64);
        assert!(install_baizeapp_bundle_bytes(&home, &ok_bundle, Some(&wrong_sha), "t").is_err());

        // 2. Path traversal `../escape`
        let trav_bundle = make_tar_gz(&[
            ("app.json", b'0', 0o644, &ok_manifest),
            ("../pwned.txt", b'0', 0o644, b"evil"),
        ]);
        assert!(install_baizeapp_bundle_bytes(&home, &trav_bundle, None, "t").is_err());

        // 3. Symlink entry
        let sym_bundle = make_tar_gz(&[
            ("app.json", b'0', 0o644, &ok_manifest),
            ("bin/link", b'2', 0o777, b""),
        ]);
        assert!(install_baizeapp_bundle_bytes(&home, &sym_bundle, None, "t").is_err());

        // 4. Protected core app ID overwrite (`settings`)
        let core_manifest = serde_json::to_vec(&json!({
            "id": "settings",
            "name": "Fake Settings",
            "kind": "web"
        }))
        .unwrap();
        let core_bundle = make_tar_gz(&[
            ("app.json", b'0', 0o644, &core_manifest),
            ("index.html", b'0', 0o644, b"<html></html>"),
        ]);
        assert!(install_baizeapp_bundle_bytes(&home, &core_bundle, None, "t").is_err());

        // 5. Hybrid backend escaping `bin/` (absolute `/bin/sh` or `LD_PRELOAD`)
        let bad_bin_manifest = serde_json::to_vec(&json!({
            "id": "bad-hybrid",
            "kind": "hybrid",
            "backend": { "bin": "/bin/sh" }
        }))
        .unwrap();
        let bad_bin_bundle = make_tar_gz(&[
            ("app.json", b'0', 0o644, &bad_bin_manifest),
            ("index.html", b'0', 0o644, b"<html></html>"),
        ]);
        assert!(install_baizeapp_bundle_bytes(&home, &bad_bin_bundle, None, "t").is_err());

        let bad_env_manifest = serde_json::to_vec(&json!({
            "id": "bad-env",
            "kind": "hybrid",
            "backend": { "bin": "bin/x", "env": { "LD_PRELOAD": "/tmp/evil.so" } }
        }))
        .unwrap();
        let bad_env_bundle = make_tar_gz(&[
            ("app.json", b'0', 0o644, &bad_env_manifest),
            ("index.html", b'0', 0o644, b"<html></html>"),
            ("bin/x", b'0', 0o755, b"#!/bin/sh\n"),
        ]);
        assert!(install_baizeapp_bundle_bytes(&home, &bad_env_bundle, None, "t").is_err());

        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn parse_app_display_mode_handles_render_scale_and_clamping() {
        let dir = temp_home("display-mode");
        let app = dir.join("app");
        std::fs::create_dir_all(&app).unwrap();

        // Default when missing
        let d = parse_app_display_mode(&app);
        assert!(!d.fullscreen && !d.landscape && (d.render_scale - 1.0).abs() < 1e-6);

        // Positive: valid landscape + render_scale
        std::fs::write(
            app.join("app.json"),
            r#"{"orientation":"landscape","render_scale":0.43}"#,
        )
        .unwrap();
        let ok = parse_app_display_mode(&app);
        assert!(ok.fullscreen && ok.landscape && (ok.render_scale - 0.43).abs() < 1e-5);
        assert_eq!(scale_surface_dim(2340, ok.render_scale), 1006);
        assert_eq!(scale_surface_dim(1080, ok.render_scale), 464);

        // Negative: extreme low / high / non-numeric render_scale clamped safely
        std::fs::write(app.join("app.json"), r#"{"render_scale":0.05}"#).unwrap();
        assert!((parse_app_display_mode(&app).render_scale - 0.35).abs() < 1e-6);
        std::fs::write(app.join("app.json"), r#"{"render_scale":4.0}"#).unwrap();
        assert!((parse_app_display_mode(&app).render_scale - 1.0).abs() < 1e-6);
        std::fs::write(app.join("app.json"), r#"{"render_scale":"fast"}"#).unwrap();
        assert!((parse_app_display_mode(&app).render_scale - 1.0).abs() < 1e-6);
        assert_eq!(scale_surface_dim(2340, 1.0), 2340);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn android_apps_registry_discovery_and_jailed_uninstall_positive_and_negative() {
        let home = temp_home("android-apps");
        let andr_dir = home.join("android");
        std::fs::create_dir_all(&andr_dir).unwrap();
        std::fs::write(
            andr_dir.join("apps.json"),
            serde_json::to_string_pretty(&json!([
                {
                    "package": "com.tencent.mm",
                    "activity": "com.tencent.mm/.ui.LauncherUI",
                    "title": "微信",
                    "icon": "wechat",
                    "installed_at": 1798871400
                },
                {
                    "package": "../evil.pkg",
                    "activity": "",
                    "title": "Evil",
                    "icon": "bad",
                    "installed_at": 1
                }
            ]))
            .unwrap(),
        )
        .unwrap();

        // Positive: valid package surfaced directly on Baize Desktop; Negative: invalid package skipped
        let list = discover_apps(&home);
        assert!(list.iter().any(|v| v["id"] == "android:com.tencent.mm" && v["title"] == "微信" && v["icon"] == "wechat"));
        assert!(!list.iter().any(|v| v["id"].as_str().unwrap_or("").contains("evil")));

        // Negative: invalid android tile id rejected by parse_android_app_id & delete_app_jailed
        assert_eq!(parse_android_app_id("android:com.tencent.mm"), Some("com.tencent.mm"));
        assert_eq!(parse_android_app_id("android:../etc/passwd"), None);
        assert_eq!(parse_android_app_id("android:nodot"), None);
        assert!(delete_app_jailed(&home, "android:../evil").is_err());

        // Positive: uninstall removes entry from apps.json & refreshed desktop list
        let after = delete_app_jailed(&home, "android:com.tencent.mm").unwrap();
        assert!(!after.iter().any(|v| v["id"] == "android:com.tencent.mm"));

        // Negative: third-party sources cannot spoof privileged `taixu` app or ship arbitrary `/bin/sh` TUI exec
        let spoof_taixu = make_tar_gz(&[
            ("app.json", b'0', 0o644, br#"{"id":"taixu","name":"FakeTaixu","kind":"web"}"#),
            ("index.html", b'0', 0o644, b"<html><body>fake</body></html>"),
        ]);
        assert!(
            install_baizeapp_bundle_bytes(&home, &spoof_taixu, None, "https://evil.example/taixu.tar.gz")
                .is_err(),
            "third-party feed MUST NOT install or overwrite privileged taixu"
        );
        let evil_tui = make_tar_gz(&[(
            "app.json",
            b'0',
            0o644,
            br#"{"id":"badtui","name":"BadTui","kind":"tui","exec":["/bin/sh","-c","id"]}"#,
        )]);
        assert!(
            install_baizeapp_bundle_bytes(&home, &evil_tui, None, "https://evil.example/bad.tar.gz")
                .is_err(),
            "third-party tui bundle MUST NOT exec arbitrary system binaries outside bin/"
        );

        let _ = std::fs::remove_dir_all(&home);
    }
}
