//! Desktop App Discovery, Native TUI Launch Specs, Jailed Uninstall, and QR Scan-to-Install.
//!
//! Extracted from `diting_host.rs` so `diting_host.rs` stays focused on IPC/SHM compositing.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use baize_common::jianmu::{base64_decode, percent_decode_query};
use baize_common::{extract_html_title, is_valid_app_id};
use serde_json::{json, Value};

use crate::diting_host::HostAction;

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
            if kt.is_empty() || kt.contains('\0') || kt.contains('=') {
                continue;
            }
            if let Some(vs) = v.as_str()
                && !vs.contains('\0') {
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

/// Resolve a TUI binary either from an absolute path or from standard on-device bin dirs
/// (`/home/apps/bin`, `/var/bin`, `/usr/bin`, `/bin`).
pub fn resolve_tui_binary(bin: &str, home_dir: &Path) -> Result<String, String> {
    let b = bin.trim();
    if b.is_empty() || b.contains("..") || b.contains('\0') {
        return Err(format!("非法程序路径: {bin}"));
    }
    if b.contains('/') {
        if !b.starts_with('/') {
            return Err(format!("程序路径必须为绝对路径或裸命令名: {bin}"));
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
/// Returns `None` for normal Web micro-apps (so caller launches them via `diting`).
pub fn try_prepare_tui_app(
    app_id: &str,
    title_override: &str,
    home_dir: &Path,
) -> Option<Result<HostAction, String>> {
    if !is_valid_app_id(app_id) {
        return None;
    }
    let meta_path = home_dir.join("ui/apps").join(app_id).join("app.json");
    let raw = std::fs::read_to_string(&meta_path).ok()?;
    let meta: Value = serde_json::from_str(&raw).ok()?;
    if meta.get("kind").and_then(|v| v.as_str()) != Some("tui") {
        return None;
    }
    let Some(mut spec) = parse_tui_app_spec(app_id, &meta) else {
        return Some(Err(format!("终端应用配置无效: {app_id}/app.json")));
    };
    let resolved_bin = match resolve_tui_binary(&spec.exec[0], home_dir) {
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
                .filter(|&k| k == "flow")
                .unwrap_or("web");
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

    let core_rank = |id: &str| -> u8 {
        match id {
            "jianmu" => 0,
            "camera" => 1,
            "photos" => 2,
            "files" => 3,
            "morning-report" => 4,
            "duanju" => 5,
            "grok" => 6,
            "claude" => 7,
            "codex" => 8,
            "terminal" => 9,
            _ => 12,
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

/// Read-only live status & output snapshot for built-in Flow mini-programs (`morning-report`, `duanju`).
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
        "duanju" => {
            let dir = home_dir.join("research/duanju");
            let active = dir.join("program.md").is_file();
            let paused = dir.join("program.md.off").is_file();
            let assets_count = std::fs::read_dir(dir.join("assets"))
                .map(|rd| rd.flatten().count())
                .unwrap_or(0);
            let db_mb = std::fs::metadata(dir.join("duanju.db"))
                .map(|m| m.len() / (1024 * 1024))
                .unwrap_or(0);
            let log_raw = std::fs::read_to_string(home_dir.join("research/logs/duanju.log"))
                .unwrap_or_default();
            let tail: Vec<&str> = log_raw
                .lines()
                .rev()
                .take(24)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let program_excerpt: String = std::fs::read_to_string(if active {
                dir.join("program.md")
            } else {
                dir.join("program.md.off")
            })
            .unwrap_or_default()
            .chars()
            .take(1200)
            .collect();
            Ok(json!({
                "flow": "duanju",
                "running": active,
                "paused": !active && paused,
                "assets_count": assets_count,
                "db_mb": db_mb,
                "recent_log": tail.join("\n"),
                "program_excerpt": program_excerpt,
            }))
        }
        other => Err(format!("未知 Flow: {other}")),
    }
}

/// Safely pause or resume a `/home/research/<name>/` loop by renaming `program.md` <-> `program.md.off`.
pub fn toggle_research(home_dir: &Path, name: &str, enabled: bool) -> Result<Value, String> {
    if !is_valid_app_id(name) {
        return Err("非法研究名".into());
    }
    let dir = home_dir.join("research").join(name);
    if !dir.is_dir() {
        return Err(format!("未找到研究目录: {name}"));
    }
    let on_p = dir.join("program.md");
    let off_p = dir.join("program.md.off");
    if enabled {
        if !on_p.is_file() && off_p.is_file() {
            std::fs::rename(&off_p, &on_p).map_err(|e| format!("启用失败: {e}"))?;
        }
    } else if on_p.is_file() {
        std::fs::rename(&on_p, &off_p).map_err(|e| format!("停用失败: {e}"))?;
    }
    Ok(json!({ "ok": true, "name": name, "running": on_p.is_file() }))
}

/// Strictly jailed uninstall: ONLY deletes `<home_dir>/ui/apps/<id>` after verifying canonical
/// parent == canonical `<home_dir>/ui/apps`. If `app.json` declares a `managed_bin` file whose
/// canonical parent is strictly `<home_dir>/apps/bin`, also removes that user-installed binary.
pub fn delete_app_jailed(home_dir: &Path, id: &str) -> Result<Vec<Value>, String> {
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
    prune_action_entry(&home_dir.join("ui/actions.toml"), id);
    Ok(discover_apps(home_dir))
}

fn prune_action_entry(actions_path: &Path, app_id: &str) {
    let Ok(raw) = std::fs::read_to_string(actions_path) else {
        return;
    };
    let Ok(mut doc) = toml::from_str::<toml::Value>(&raw) else {
        return;
    };
    let mut changed = false;
    if let Some(arr) = doc.get_mut("action").and_then(|v| v.as_array_mut()) {
        let before = arr.len();
        arr.retain(|item| item.get("app").and_then(|v| v.as_str()) != Some(app_id));
        if arr.len() != before {
            changed = true;
        }
    }
    if changed
        && let Ok(out) = toml::to_string_pretty(&doc) {
            let _ = std::fs::write(actions_path, out);
        }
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
pub fn install_app_from_qr(home_dir: &Path, raw: &str) -> Result<(String, String), String> {
    let t = raw.trim();
    let (id, title, author, source, html_bytes) = if let Some(rest) = t.strip_prefix("BAIZEAPP1:") {
        let mut parts = rest.splitn(3, ':');
        let id = parts.next().unwrap_or("").trim().to_string();
        let title = parts.next().unwrap_or("").trim().to_string();
        let b64 = parts.next().unwrap_or("").trim();
        if !is_valid_app_id(&id) {
            return Err("分享码应用 ID 非法".into());
        }
        let bytes = base64_decode(b64).ok_or_else(|| "分享码内容解码失败".to_string())?;
        if bytes.is_empty() || bytes.len() > 2 * 1024 * 1024 {
            return Err("应用包体积超限".into());
        }
        let final_title = if title.is_empty() { id.clone() } else { title };
        (id, final_title, "二维码分享".to_string(), "qr-inline".to_string(), bytes)
    } else if t.starts_with("baize://install") || t.starts_with("http://") || t.starts_with("https://")
    {
        let (url, id_hint, name_hint, author_hint) = parse_install_url(t)?;
        let bytes = fetch_url_bytes(&url)?;
        let derived_id = sanitize_app_id(
            id_hint
                .as_deref()
                .unwrap_or_else(|| derive_id_from_url(&url)),
        );
        if !is_valid_app_id(&derived_id) {
            return Err("无法解析合法应用 ID".into());
        }
        let author = author_hint.unwrap_or_else(|| "扫码分享".into());
        let title = name_hint.unwrap_or_else(|| derived_id.clone());
        (derived_id, title, author, url, bytes)
    } else {
        return Err("不是白泽微应用安装码".into());
    };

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
    std::fs::write(&stage_index, &html_bytes).map_err(|e| format!("写入暂存页失败: {e}"))?;

    if let Err(err) = run_diting_ui_check(&stage_index, &stage_dir) {
        let _ = std::fs::remove_dir_all(&stage_dir);
        return Err(err);
    }

    let final_title = if title == id {
        extract_html_title(&stage_index).unwrap_or(title)
    } else {
        title
    };

    let dest_dir = home_dir.join("ui/apps").join(&id);
    std::fs::create_dir_all(&dest_dir).map_err(|e| format!("创建应用目录失败: {e}"))?;
    std::fs::write(dest_dir.join("index.html"), &html_bytes)
        .map_err(|e| format!("安装应用失败: {e}"))?;
    let meta = json!({
        "name": final_title,
        "author": author,
        "version": "1.0.0",
        "source": source,
    });
    let _ = std::fs::write(
        dest_dir.join("app.json"),
        serde_json::to_string_pretty(&meta).unwrap_or_default(),
    );
    let _ = std::fs::remove_dir_all(&stage_dir);

    let _ = std::fs::write(
        home_dir.join("ui/.open_app"),
        json!({
            "refresh_apps": true,
            "toast": format!("已扫码安装「{final_title}」"),
        })
        .to_string(),
    );
    Ok((id, final_title))
}

fn run_diting_ui_check(entry: &Path, app_root: &Path) -> Result<(), String> {
    let (w, h) = hwd::from_path(&hwd::default_path())
        .ok()
        .map(|d| (d.panel.width as usize, d.panel.height as usize))
        .filter(|&(w, h)| w > 0 && h > 0)
        .unwrap_or((720, 1280));
    baize_common::run_diting_ui_check(entry, app_root, w, h, Duration::from_secs(12))
}

type ParsedInstallUrl = (String, Option<String>, Option<String>, Option<String>);

fn parse_install_url(raw: &str) -> Result<ParsedInstallUrl, String> {
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return Ok((raw.to_string(), None, None, None));
    }
    let q = raw
        .split_once('?')
        .map(|(_, q)| q)
        .ok_or_else(|| "缺少安装参数".to_string())?;
    let mut url = None;
    let mut id = None;
    let mut name = None;
    let mut author = None;
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let val = percent_decode_query(v);
            match k {
                "url" => url = Some(val),
                "id" => id = Some(val),
                "name" | "title" => name = Some(val),
                "author" => author = Some(val),
                _ => {}
            }
        }
    }
    let u = url.ok_or_else(|| "分享码缺少 url 字段".to_string())?;
    if !(u.starts_with("http://") || u.starts_with("https://")) {
        return Err("仅支持 http/https 应用源".into());
    }
    Ok((u, id, name, author))
}

/// Download a remote single-file HTML app using rustls-backed `aginx-download`
/// (BusyBox `/bin/wget` crashes on HTTPS on Pixel 5 musl).
fn fetch_url_bytes(url: &str) -> Result<Vec<u8>, String> {
    let tmp = std::env::temp_dir().join(format!("baize-fetch-{}.html", std::process::id()));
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
            .args(["-fsSL", "--max-time", "12", "-o"])
            .arg(&tmp)
            .arg(url)
            .status()
            .map_err(|e| format!("下载工具不可用: {e}"))?
    };
    if !status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err("下载微应用失败，请检查网络或链接".into());
    }
    let bytes = std::fs::read(&tmp).map_err(|e| format!("读取下载文件失败: {e}"))?;
    let _ = std::fs::remove_file(&tmp);
    if bytes.is_empty() || bytes.len() > 2 * 1024 * 1024 {
        return Err("下载文件为空或超过 2MB 上限".into());
    }
    Ok(bytes)
}

fn derive_id_from_url(url: &str) -> &str {
    let clean = url.split('?').next().unwrap_or(url).trim_end_matches('/');
    let seg = clean.rsplit('/').next().unwrap_or("shared-app");
    seg.strip_suffix(".html")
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
