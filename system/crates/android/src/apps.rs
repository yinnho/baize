//! Android App-as-Icon Registry (`<home>/android/apps.json`), Direct Launch, Sync & Uninstall.
//!
//! Bridges installed third-party Android packages (`pm list packages -3`) directly onto the
//! Baize Desktop so users tap「微信」or any Android app straight from Baize Home without ever
//! seeing a duplicate Android launcher.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use crate::images::ContainerConfig;
use crate::runtime;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AndroidAppEntry {
    pub package: String,
    pub activity: String,
    pub title: String,
    pub icon: String,
    pub installed_at: u64,
}

/// Validate an Android package name strictly (e.g. `com.tencent.mm`).
pub fn is_valid_android_package(pkg: &str) -> bool {
    let p = pkg.trim();
    if p.len() < 3 || p.len() > 128 || !p.contains('.') {
        return false;
    }
    if p.starts_with('.') || p.ends_with('.') || p.contains("..") {
        return false;
    }
    p.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
}

/// Validate an Android `<pkg>/<activity>` component name strictly (no shell metacharacters).
pub fn is_valid_android_component(comp: &str) -> bool {
    let c = comp.trim();
    let Some((pkg, act)) = c.split_once('/') else {
        return false;
    };
    if !is_valid_android_package(pkg) || act.is_empty() || act.len() > 200 || act.contains("..") {
        return false;
    }
    act.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'$'))
}

/// Path to the persistent host-readable app registry: `<home>/android/apps.json`.
pub fn apps_registry_path(cfg: &ContainerConfig) -> PathBuf {
    cfg.data_dir
        .parent()
        .unwrap_or(&cfg.data_dir)
        .join("apps.json")
}

/// Curated Chinese display names & Baize Desktop icon tokens for popular Android packages,
/// with clean fallback formatting for arbitrary third-party APKs.
pub fn app_display_meta(pkg: &str) -> (String, String) {
    match pkg {
        "com.tencent.mm" => ("微信".into(), "wechat".into()),
        "com.eg.android.AlipayGphone" => ("支付宝".into(), "alipay".into()),
        "com.ss.android.ugc.aweme" => ("抖音".into(), "douyin".into()),
        "com.xingin.xhs" => ("小红书".into(), "xhs".into()),
        "tv.danmaku.bili" => ("哔哩哔哩".into(), "bili".into()),
        "com.taobao.taobao" => ("淘宝".into(), "taobao".into()),
        "com.jingdong.app.mall" => ("京东".into(), "jd".into()),
        "com.xunmeng.pinduoduo" => ("拼多多".into(), "pdd".into()),
        "com.sankuai.meituan" => ("美团".into(), "meituan".into()),
        "com.autonavi.minimap" => ("高德地图".into(), "map".into()),
        "com.baidu.BaiduMap" => ("百度地图".into(), "map".into()),
        "com.tencent.mobileqq" => ("QQ".into(), "qq".into()),
        "com.sina.weibo" => ("微博".into(), "weibo".into()),
        "com.smile.gifmaker" => ("快手".into(), "kuaishou".into()),
        "com.netease.cloudmusic" => ("网易云音乐".into(), "music".into()),
        "com.tencent.qqmusic" => ("QQ音乐".into(), "music".into()),
        "com.tencent.tmgp.sgame" => ("王者荣耀".into(), "game".into()),
        "com.miHoYo.Yuanshen" => ("原神".into(), "game".into()),
        "com.zhihu.android" => ("知乎".into(), "zhihu".into()),
        "com.larus.nova" => ("豆包".into(), "ai".into()),
        "com.deepseek.chat" => ("DeepSeek".into(), "ai".into()),
        "com.feishu.messenger" | "com.ss.android.lark" => ("飞书".into(), "feishu".into()),
        "com.alibaba.android.rimet" => ("钉钉".into(), "dingtalk".into()),
        "com.tencent.wework" => ("企业微信".into(), "wework".into()),
        other => {
            let tail = other
                .rsplit('.')
                .find(|seg| !matches!(*seg, "android" | "app" | "mobile" | "client" | "com" | "cn"))
                .unwrap_or(other);
            let mut chars = tail.chars();
            let title = match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => other.to_string(),
            };
            (title, "android-app".into())
        }
    }
}

/// Internal Baize capsule infrastructure packages excluded from user Desktop app icons.
const INTERNAL_CAPSULE_PACKAGES: &[&str] = &[crate::images::CAPSULE_PKG];

/// Parse `pm list packages -3` stdout into validated sorted package names
/// (excluding internal Baize capsule infrastructure packages).
pub fn parse_pm_list_packages(stdout: &str) -> Vec<String> {
    let mut pkgs = Vec::new();
    for line in stdout.lines() {
        let t = line.trim();
        if let Some(pkg) = t.strip_prefix("package:") {
            let p = pkg.trim();
            if is_valid_android_package(p)
                && !INTERNAL_CAPSULE_PACKAGES.contains(&p)
                && !pkgs.iter().any(|x| x == p)
            {
                pkgs.push(p.to_string());
            }
        }
    }
    pkgs.sort();
    pkgs
}

/// Parse `cmd package resolve-activity --brief <pkg>` stdout into `<pkg>/<activity>`.
pub fn parse_resolved_activity(stdout: &str, pkg: &str) -> Option<String> {
    for line in stdout.lines().rev() {
        let t = line.trim();
        if t.starts_with(pkg) && t.contains('/') {
            return Some(t.to_string());
        }
    }
    None
}

pub fn load_registry(path: &Path) -> Vec<AndroidAppEntry> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<AndroidAppEntry>>(&s).ok())
        .unwrap_or_default()
}

pub fn save_registry(path: &Path, entries: &[AndroidAppEntry]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    let body = serde_json::to_string_pretty(entries)?;
    {
        use std::io::Write;
        let mut f = fs::File::create(&tmp)?;
        f.write_all(body.as_bytes())?;
        let _ = f.sync_all();
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Query all installed third-party Android packages inside the running container and persist
/// `<home>/android/apps.json` for instant zero-IPC discovery by Baize Desktop.
pub fn sync_installed_apps(cfg: &ContainerConfig) -> Result<Vec<AndroidAppEntry>> {
    let reg_path = apps_registry_path(cfg);
    let existing = load_registry(&reg_path);

    let (rc, list_out) = runtime::exec_capture_in_container(
        cfg,
        &[
            "/system/bin/pm".into(),
            "list".into(),
            "packages".into(),
            "-3".into(),
        ],
    )?;
    if rc != 0 {
        bail!("pm list packages -3 exited with status {rc}");
    }
    let pkgs = parse_pm_list_packages(&list_out);
    let ts = now_secs();
    let mut entries = Vec::with_capacity(pkgs.len());
    for pkg in pkgs {
        let activity = runtime::exec_capture_in_container(
            cfg,
            &[
                "/system/bin/cmd".into(),
                "package".into(),
                "resolve-activity".into(),
                "--brief".into(),
                pkg.clone(),
            ],
        )
        .ok()
        .and_then(|(_, out)| parse_resolved_activity(&out, &pkg))
        .unwrap_or_default();

        let prev = existing.iter().find(|e| e.package == pkg);
        let (title, icon) = app_display_meta(&pkg);
        entries.push(AndroidAppEntry {
            package: pkg,
            activity,
            title: prev.map(|p| p.title.clone()).unwrap_or(title),
            icon: prev.map(|p| p.icon.clone()).unwrap_or(icon),
            installed_at: prev.map(|p| p.installed_at).unwrap_or(ts),
        });
    }
    save_registry(&reg_path, &entries)?;
    Ok(entries)
}

/// Wait until Android container reports `sys.boot_completed == 1` (up to `timeout_secs`).
fn wait_for_boot_completed(cfg: &ContainerConfig, timeout_secs: u64) -> bool {
    for _ in 0..(timeout_secs * 2) {
        if let Ok((0, out)) = runtime::exec_capture_in_container(
            cfg,
            &["/system/bin/getprop".into(), "sys.boot_completed".into()],
        ) {
            if out.trim() == "1" {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    false
}

/// Ensure container is running/thawed and launch `<pkg>` directly into fullscreen foreground.
pub fn launch_package(
    cfg: &ContainerConfig,
    pkg: &str,
    activity_override: Option<&str>,
) -> Result<String> {
    if !is_valid_android_package(pkg) {
        bail!("invalid Android package name: {pkg}");
    }
    let st = runtime::status(cfg);
    match st.state.as_str() {
        "frozen" => {
            let _ = runtime::freeze(cfg, false);
        }
        "stopped" => {
            let _ = runtime::start(cfg)?;
            let _ = wait_for_boot_completed(cfg, 35);
        }
        _ => {
            let _ = wait_for_boot_completed(cfg, 25);
        }
    }

    let reg = load_registry(&apps_registry_path(cfg));
    let component = activity_override
        .filter(|a| !a.trim().is_empty())
        .map(str::to_string)
        .or_else(|| {
            reg.iter()
                .find(|e| e.package == pkg && !e.activity.is_empty())
                .map(|e| e.activity.clone())
        })
        .or_else(|| {
            runtime::exec_capture_in_container(
                cfg,
                &[
                    "/system/bin/cmd".into(),
                    "package".into(),
                    "resolve-activity".into(),
                    "--brief".into(),
                    pkg.to_string(),
                ],
            )
            .ok()
            .and_then(|(_, out)| parse_resolved_activity(&out, pkg))
        });

    // Primary: direct `am start` execve as uid=2000 (zero shell interpolation)
    if let Some(ref comp) = component {
        if !is_valid_android_component(comp) {
            bail!("invalid Android component name: {comp}");
        }
        if let Ok((0, _)) = runtime::exec_capture_as_shell(
            cfg,
            &[
                "/system/bin/am".into(),
                "start".into(),
                "--user".into(),
                "0".into(),
                "-a".into(),
                "android.intent.action.MAIN".into(),
                "-c".into(),
                "android.intent.category.LAUNCHER".into(),
                "-f".into(),
                "0x10200000".into(),
                "-n".into(),
                comp.clone(),
            ],
        ) {
            return Ok(comp.clone());
        }
    }

    // Fallback: direct `monkey` execve as uid=2000 (handles activity-alias launchers)
    let (rc, out) = runtime::exec_capture_as_shell(
        cfg,
        &[
            "/system/bin/monkey".into(),
            "-p".into(),
            pkg.to_string(),
            "-c".into(),
            "android.intent.category.LAUNCHER".into(),
            "1".into(),
        ],
    )?;
    if rc == 0 {
        Ok(component.unwrap_or_else(|| pkg.to_string()))
    } else {
        bail!("failed to launch {pkg} (rc={rc}): {}", out.trim());
    }
}

/// Uninstall `<pkg>` inside Android container (if running/thawable) and remove it from `apps.json`.
pub fn uninstall_package(cfg: &ContainerConfig, pkg: &str) -> Result<Vec<AndroidAppEntry>> {
    if !is_valid_android_package(pkg) {
        bail!("invalid Android package name: {pkg}");
    }
    let st = runtime::status(cfg);
    let was_frozen = st.state == "frozen";
    if st.state != "stopped" {
        if was_frozen {
            let _ = runtime::freeze(cfg, false);
        }
        let _ = runtime::exec_capture_as_shell(
            cfg,
            &[
                "/system/bin/pm".into(),
                "uninstall".into(),
                "--user".into(),
                "0".into(),
                pkg.to_string(),
            ],
        );
        if was_frozen {
            let _ = runtime::freeze(cfg, true);
        }
    }
    let reg_path = apps_registry_path(cfg);
    let mut entries = load_registry(&reg_path);
    entries.retain(|e| e.package != pkg);
    save_registry(&reg_path, &entries)?;
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_package_validation_and_parsing_positive_and_negative() {
        // Positive valid package & component names
        assert!(is_valid_android_package("com.tencent.mm"));
        assert!(is_valid_android_package("com.eg.android.AlipayGphone"));
        assert!(is_valid_android_package("tv.danmaku.bili"));
        assert!(is_valid_android_component("com.tencent.mm/.ui.LauncherUI"));
        assert!(is_valid_android_component("com.tencent.mm/com.tencent.mm.ui.LauncherUI"));

        // Negative invalid / injection attempts
        assert!(!is_valid_android_package(""));
        assert!(!is_valid_android_package("wechat"));
        assert!(!is_valid_android_package(".com.bad"));
        assert!(!is_valid_android_package("com..bad"));
        assert!(!is_valid_android_package("com.bad;rm -rf /"));
        assert!(!is_valid_android_package("../etc/passwd"));
        assert!(!is_valid_android_component("com.tencent.mm/.ui;id"));
        assert!(!is_valid_android_component("com.tencent.mm/'$(id)'"));
        assert!(!is_valid_android_component("no_slash"));

        // Display metadata mapping
        assert_eq!(app_display_meta("com.tencent.mm"), ("微信".into(), "wechat".into()));
        assert_eq!(
            app_display_meta("com.eg.android.AlipayGphone"),
            ("支付宝".into(), "alipay".into())
        );
        assert_eq!(
            app_display_meta("org.example.coolapp"),
            ("Coolapp".into(), "android-app".into())
        );

        // `pm list packages -3` parsing filters garbage & internal capsule pkg & sorts deterministically
        let pm_out = "package:com.tencent.mm\npackage:com.baize.capsule\npackage:invalid_no_dot\npackage:com.ss.android.ugc.aweme\npackage:com.tencent.mm\n";
        assert_eq!(
            parse_pm_list_packages(pm_out),
            vec!["com.ss.android.ugc.aweme", "com.tencent.mm"]
        );

        // `cmd package resolve-activity --brief` parsing
        let res_out = "priority=0 preferredOrder=0 match=0x108000\ncom.tencent.mm/.ui.LauncherUI\n";
        assert_eq!(
            parse_resolved_activity(res_out, "com.tencent.mm").as_deref(),
            Some("com.tencent.mm/.ui.LauncherUI")
        );
        assert_eq!(parse_resolved_activity("No activity found\n", "com.tencent.mm"), None);

        // Registry persistence roundtrip
        let tmp = std::env::temp_dir().join(format!("baize-andr-apps-{}.json", std::process::id()));
        let entries = vec![AndroidAppEntry {
            package: "com.tencent.mm".into(),
            activity: "com.tencent.mm/.ui.LauncherUI".into(),
            title: "微信".into(),
            icon: "wechat".into(),
            installed_at: 12345,
        }];
        save_registry(&tmp, &entries).unwrap();
        assert_eq!(load_registry(&tmp), entries);
        let _ = fs::remove_file(&tmp);
    }
}
