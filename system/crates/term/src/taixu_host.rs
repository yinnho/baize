//! Jailed host backend for the optional 「太虚」 (`app-taixu`) App Store manager.
//!
//! Only callable when `session == "app-taixu"` (enforced in `diting_rpc.rs`).
//! Delegates all runtime operations to `/var/bin/aginx-android`, streaming setup
//! progress via `/run/baize-android/setup-progress.json` so users who never install
//! 「太虚」 incur zero disk, RAM, socket, or background process overhead.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{json, Value};

const ANDROID_BIN: &str = "/var/bin/aginx-android";
const SYSTEM_IMG_PATH: &str = "/var/lib/baize-android/images/system.img";
const VENDOR_IMG_PATH: &str = "/var/lib/baize-android/images/vendor.img";
const RUNTIME_VERSION_PATH: &str = "/var/lib/baize-android/runtime-version.txt";
const KEEP_ALIVE_PATH: &str = "/home/android/keep_alive";
const USERDATA_IMG_PATH: &str = "/home/android/userdata.img";
const SETUP_PROGRESS_PATH: &str = "/run/baize-android/setup-progress.json";

static SETUP_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

fn run_android_cmd(args: &[&str]) -> Result<String, String> {
    if !Path::new(ANDROID_BIN).is_file() {
        return Err("系统缺少 /var/bin/aginx-android（请先在设置中更新白泽系统）".into());
    }
    let out = Command::new(ANDROID_BIN)
        .args(args)
        .output()
        .map_err(|e| format!("启动 aginx-android 失败：{e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !out.status.success() {
        let detail = if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("exit {}", out.status)
        };
        return Err(detail);
    }
    Ok(stdout)
}

fn run_android_json(args: &[&str]) -> Option<Value> {
    if !Path::new(ANDROID_BIN).is_file() {
        return None;
    }
    let out = Command::new(ANDROID_BIN).args(args).output().ok()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str::<Value>(stdout.trim()).ok()
}

/// Validate that an APK path stays strictly inside `/home/` or `/tmp/` with `.apk` extension
/// and zero path traversal (`..`).
pub fn validate_apk_path(raw: &str, home_dir: &Path) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("APK 路径不能为空".into());
    }
    let p = Path::new(trimmed);
    if !p.is_absolute() {
        return Err("APK 路径必须是绝对路径".into());
    }
    for comp in p.components() {
        if matches!(comp, Component::ParentDir) {
            return Err("APK 路径不能包含 ..".into());
        }
    }
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase());
    if ext.as_deref() != Some("apk") {
        return Err("仅支持安装 .apk 文件".into());
    }
    if !p.is_file() {
        return Err(format!("找不到 APK 文件：{}", p.display()));
    }
    let canon = fs::canonicalize(p).map_err(|e| format!("解析 APK 真实路径失败：{e}"))?;
    let home_canon = fs::canonicalize(home_dir).unwrap_or_else(|_| home_dir.to_path_buf());
    let tmp_canon = fs::canonicalize("/tmp").unwrap_or_else(|_| PathBuf::from("/tmp"));
    let allowed = canon.starts_with(&home_canon) || canon.starts_with(&tmp_canon);
    if !allowed {
        return Err("安全限制：仅允许安装 /home 或 /tmp 下的 APK 文件（禁止软链逃逸）".into());
    }
    Ok(canon)
}

/// Validate an Android package identifier (e.g. `com.tencent.mm`).
pub fn validate_android_pkg(raw: &str) -> Result<String, String> {
    let pkg = raw.trim();
    if pkg.is_empty() || pkg.len() > 160 || !pkg.contains('.') {
        return Err("无效的安卓包名".into());
    }
    if !pkg
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_'))
    {
        return Err("安卓包名包含非法字符".into());
    }
    if pkg == "com.baize.capsule" {
        return Err("不能卸载太虚核心桥接组件 com.baize.capsule".into());
    }
    Ok(pkg.to_string())
}

fn scan_synced_android_apps(home_dir: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    let mut seen_pkgs = std::collections::HashSet::new();

    // 1. Primary registry populated by `aginx-android sync-apps`: `<home>/android/apps.json`
    let reg_path = home_dir.join("android/apps.json");
    if let Ok(raw) = fs::read_to_string(&reg_path)
        && let Ok(entries) = serde_json::from_str::<Vec<Value>>(&raw)
    {
        for ent in entries {
            let Some(pkg) = ent.get("package").and_then(|x| x.as_str()).map(str::trim) else {
                continue;
            };
            if pkg.is_empty() || !seen_pkgs.insert(pkg.to_string()) {
                continue;
            }
            let name = ent
                .get("title")
                .and_then(|x| x.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(pkg)
                .to_string();
            out.push(json!({
                "id": format!("android:{pkg}"),
                "name": name,
                "package": pkg,
            }));
        }
    }

    // 2. Fallback scan of `<home>/ui/apps/*/app.json` entries declaring `android_package`
    let apps_dir = home_dir.join("ui/apps");
    if let Ok(rd) = fs::read_dir(&apps_dir) {
        for ent in rd.flatten() {
            let dir = ent.path();
            if !dir.is_dir() {
                continue;
            }
            let Ok(raw) = fs::read_to_string(dir.join("app.json")) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            if let Some(pkg) = v.get("android_package").and_then(|x| x.as_str())
                && !pkg.is_empty()
                && seen_pkgs.insert(pkg.to_string())
            {
                let id = v
                    .get("id")
                    .and_then(|x| x.as_str())
                    .unwrap_or_default()
                    .to_string();
                let name = v
                    .get("name")
                    .and_then(|x| x.as_str())
                    .unwrap_or(pkg)
                    .to_string();
                out.push(json!({
                    "id": id,
                    "name": name,
                    "package": pkg,
                }));
            }
        }
    }

    out.sort_by(|a, b| {
        a.get("name")
            .and_then(|v| v.as_str())
            .cmp(&b.get("name").and_then(|v| v.as_str()))
    });
    out
}

fn scan_local_apks(home_dir: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    let dirs = [
        home_dir.join("Downloads"),
        home_dir.join("downloads"),
        home_dir.join("files"),
        home_dir.join("android"),
        PathBuf::from("/tmp"),
    ];
    let mut seen = std::collections::HashSet::new();
    for d in &dirs {
        let Ok(rd) = fs::read_dir(d) else {
            continue;
        };
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_file() {
                continue;
            }
            let is_apk = p
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("apk"));
            if !is_apk {
                continue;
            }
            let ps = p.to_string_lossy().to_string();
            if !seen.insert(ps.clone()) {
                continue;
            }
            let size_bytes = ent.metadata().map(|m| m.len()).unwrap_or(0);
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("app.apk")
                .to_string();
            out.push(json!({
                "name": name,
                "path": ps,
                "size_mb": (size_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0,
            }));
        }
    }
    out.sort_by(|a, b| {
        a.get("name")
            .and_then(|v| v.as_str())
            .cmp(&b.get("name").and_then(|v| v.as_str()))
    });
    out
}

pub fn taixu_status(home_dir: &Path) -> Result<Value, String> {
    let binary_present = Path::new(ANDROID_BIN).is_file();
    let images_ready =
        Path::new(SYSTEM_IMG_PATH).is_file() && Path::new(VENDOR_IMG_PATH).is_file();
    let preflight = run_android_json(&["check"]);
    let container = run_android_json(&["status"]);
    let raw_state = container
        .as_ref()
        .and_then(|v| v.get("state"))
        .and_then(|v| v.as_str())
        .unwrap_or("stopped");
    let state = if !images_ready {
        "not_installed"
    } else {
        raw_state
    };
    let init_pid = container
        .as_ref()
        .and_then(|v| v.get("init_pid"))
        .and_then(|v| v.as_i64());
    let memory_mb = container
        .as_ref()
        .and_then(|v| v.get("memory_bytes"))
        .and_then(|v| v.as_u64())
        .map(|b| (b as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0);

    let runtime_version = fs::read_to_string(RUNTIME_VERSION_PATH)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            container
                .as_ref()
                .and_then(|v| v.get("runtime"))
                .and_then(|r| r.get("version"))
                .and_then(|x| x.as_str())
                .map(String::from)
        })
        .unwrap_or_default();

    let keep_alive = Path::new(KEEP_ALIVE_PATH).exists();
    let has_userdata = Path::new(USERDATA_IMG_PATH).is_file();
    let setup_progress = fs::read_to_string(SETUP_PROGRESS_PATH)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok());
    let setup_running = SETUP_IN_FLIGHT.load(Ordering::Relaxed);

    let apps = scan_synced_android_apps(home_dir);
    let local_apks = scan_local_apks(home_dir);

    Ok(json!({
        "ok": true,
        "binary_present": binary_present,
        "images_ready": images_ready,
        "state": state,
        "init_pid": init_pid,
        "memory_mb": memory_mb,
        "runtime_version": runtime_version,
        "keep_alive": keep_alive,
        "has_userdata": has_userdata,
        "setup_running": setup_running,
        "setup_progress": setup_progress,
        "preflight": preflight,
        "apps": apps,
        "local_apks": local_apks,
    }))
}

pub fn taixu_setup_start(keep_alive: bool) -> Result<Value, String> {
    if !Path::new(ANDROID_BIN).is_file() {
        return Err("系统缺少 /var/bin/aginx-android（请先更新白泽系统）".into());
    }
    if SETUP_IN_FLIGHT
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Ok(json!({ "ok": true, "already_running": true }));
    }

    std::thread::spawn(move || {
        let mut args = vec!["setup-runtime"];
        if !keep_alive {
            args.push("--no-keep-alive");
        }
        let _ = Command::new(ANDROID_BIN).args(&args).status();
        let _ = Command::new(ANDROID_BIN).arg("sync-apps").status();
        SETUP_IN_FLIGHT.store(false, Ordering::SeqCst);
    });

    Ok(json!({ "ok": true, "started": true }))
}

pub fn taixu_action(home_dir: &Path, action: &str) -> Result<Value, String> {
    match action {
        "start" => {
            let out = run_android_cmd(&["start"])?;
            // Wait up to 45s for boot_completed=1, then activate BaizeCapsule + sync desktop apps
            for _ in 0..45 {
                if let Ok(prop) = run_android_cmd(&["exec", "/system/bin/getprop", "sys.boot_completed"]) {
                    if prop.trim() == "1" {
                        break;
                    }
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
            let _ = run_android_cmd(&["capsule-setup"]);
            let _ = run_android_cmd(&["sync-apps"]);
            let mut st = taixu_status(home_dir)?;
            if let Some(obj) = st.as_object_mut() {
                obj.insert("detail".into(), json!(out));
            }
            Ok(st)
        }
        "stop" => {
            let _ = run_android_cmd(&["stop"])?;
            taixu_status(home_dir)
        }
        "freeze" => {
            let _ = run_android_cmd(&["freeze"])?;
            taixu_status(home_dir)
        }
        "thaw" => {
            let _ = run_android_cmd(&["thaw"])?;
            taixu_status(home_dir)
        }
        "capsule_setup" => {
            let _ = run_android_cmd(&["capsule-setup"])?;
            let _ = run_android_cmd(&["sync-apps"]);
            taixu_status(home_dir)
        }
        "sync_apps" => {
            let _ = run_android_cmd(&["sync-apps"])?;
            taixu_status(home_dir)
        }
        other => Err(format!("不支持的太虚操作：{other}")),
    }
}

pub fn taixu_set_keep_alive(home_dir: &Path, enabled: bool) -> Result<Value, String> {
    let flag = Path::new(KEEP_ALIVE_PATH);
    if enabled {
        if let Some(p) = flag.parent() {
            fs::create_dir_all(p).map_err(|e| format!("创建目录失败：{e}"))?;
        }
        fs::write(flag, b"1\n").map_err(|e| format!("写入自启标志失败：{e}"))?;
    } else if flag.exists() {
        fs::remove_file(flag).map_err(|e| format!("移除自启标志失败：{e}"))?;
    }
    taixu_status(home_dir)
}

pub fn taixu_install_apk(home_dir: &Path, apk_path: &str) -> Result<Value, String> {
    let clean = validate_apk_path(apk_path, home_dir)?;
    let ps = clean.to_string_lossy().to_string();
    let out = run_android_cmd(&["install", &ps])?;
    let _ = run_android_cmd(&["sync-apps"]);
    let mut st = taixu_status(home_dir)?;
    if let Some(obj) = st.as_object_mut() {
        obj.insert("installed_apk".into(), json!(ps));
        obj.insert("detail".into(), json!(out));
    }
    Ok(st)
}

pub fn taixu_uninstall_app(home_dir: &Path, package: &str) -> Result<Value, String> {
    let pkg = validate_android_pkg(package)?;
    let _ = run_android_cmd(&["uninstall", &pkg])?;
    taixu_status(home_dir)
}

pub fn taixu_uninstall_runtime(home_dir: &Path, purge_data: bool) -> Result<Value, String> {
    let mut args = vec!["uninstall-runtime"];
    if purge_data {
        args.push("--purge-data");
    }
    let _ = run_android_cmd(&args)?;
    taixu_status(home_dir)
}

/// Best-effort hook invoked when `taixu` itself is removed from the App Store:
/// stops the container and reclaims the 1.1 GB runtime images while keeping `/home/android/userdata.img`.
pub fn cleanup_runtime_on_store_uninstall() {
    if Path::new(ANDROID_BIN).is_file() {
        let _ = Command::new(ANDROID_BIN).arg("uninstall-runtime").status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apk_path_and_package_validation_positive_and_negative() {
        let td = std::env::temp_dir().join(format!("baize-taixu-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&td);
        fs::create_dir_all(td.join("Downloads")).unwrap();
        let apk = td.join("Downloads/weixin.apk");
        fs::write(&apk, b"PK\x03\x04").unwrap();

        // Positive
        assert!(validate_apk_path(apk.to_str().unwrap(), &td).is_ok());
        assert_eq!(validate_android_pkg("com.tencent.mm").unwrap(), "com.tencent.mm");

        // Negative: traversal, non-apk, outside home/tmp, symlink escape, capsule protection
        assert!(validate_apk_path("/home/../etc/passwd.apk", &td).is_err());
        assert!(validate_apk_path("/etc/hosts", &td).is_err());
        assert!(validate_apk_path("relative.apk", &td).is_err());
        #[cfg(unix)]
        {
            let link_apk = td.join("Downloads/escape.apk");
            let _ = std::os::unix::fs::symlink("/etc/hosts", &link_apk);
            assert!(
                validate_apk_path(link_apk.to_str().unwrap(), &td).is_err(),
                "symlink pointing outside home/tmp MUST be rejected"
            );
        }
        assert!(validate_android_pkg("com.baize.capsule").is_err());
        assert!(validate_android_pkg("bad;rm -rf /").is_err());

        // Positive: reads `<home>/android/apps.json` into `android:<pkg>` tile entries
        fs::create_dir_all(td.join("android")).unwrap();
        fs::write(
            td.join("android/apps.json"),
            r#"[{"package":"com.tencent.mm","title":"微信","icon":"wechat","installed_at":1}]"#,
        )
        .unwrap();
        let synced = scan_synced_android_apps(&td);
        assert_eq!(synced.len(), 1);
        assert_eq!(synced[0]["id"], "android:com.tencent.mm");
        assert_eq!(synced[0]["name"], "微信");

        let _ = fs::remove_dir_all(&td);
    }
}
