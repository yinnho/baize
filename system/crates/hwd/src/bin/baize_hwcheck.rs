//! `baize-hwcheck` — Device profile validator and on-device hardware bring-up
//! certifier for open phone/board porting (D14 · see `PORTING.md`).
//!
//! Modes:
//! - Host / CI mode:
//!     `baize-hwcheck --host-only --profile system/devices/<name>/device.toml`
//!     `baize-hwcheck --all-devices system/devices`
//! - On-device live certification mode (Linux target):
//!     `baize-hwcheck [--profile /etc/aginx/device.toml] [--json | --markdown]`

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hwd::{Capabilities, Device, DeviceTier, ShellMode};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum CheckStatus {
    Pass,
    Fail,
    Warn,
    Skip,
}

impl CheckStatus {
    fn tag(&self) -> &'static str {
        match self {
            CheckStatus::Pass => "PASS",
            CheckStatus::Fail => "FAIL",
            CheckStatus::Warn => "WARN",
            CheckStatus::Skip => "SKIP",
        }
    }

    fn md_icon(&self) -> &'static str {
        match self {
            CheckStatus::Pass => "PASS",
            CheckStatus::Fail => "FAIL",
            CheckStatus::Warn => "WARN",
            CheckStatus::Skip => "SKIP",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
struct CheckItem {
    tier: u8,
    id: String,
    required_for_tier: bool,
    status: CheckStatus,
    detail: String,
}

#[derive(Debug, Clone, Serialize)]
struct Receipt {
    schema: String,
    timestamp_unix: u64,
    mode: String,
    profile_path: String,
    device_name: String,
    model: String,
    soc: String,
    kernel_declared: String,
    kernel_live: Option<String>,
    arch: String,
    boot_style: String,
    shell_mode: ShellMode,
    capabilities: Capabilities,
    declared_tier: DeviceTier,
    certified_tier: String,
    profile_errors: Vec<String>,
    checks: Vec<CheckItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputFormat {
    Text,
    Json,
    Markdown,
}

fn usage() -> &'static str {
    "baize-hwcheck — D14 device profile validator & live hardware certifier\n\
     \n\
     USAGE:\n\
       baize-hwcheck [--profile <path>] [--json | --markdown]\n\
       baize-hwcheck --host-only --profile <path> [--json | --markdown]\n\
       baize-hwcheck --all-devices <devices_dir> [--json]\n"
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut profile_path: Option<PathBuf> = None;
    let mut all_devices_dir: Option<PathBuf> = None;
    let mut host_only = false;
    let mut format = OutputFormat::Text;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print!("{}", usage());
                return;
            }
            "--host-only" => host_only = true,
            "--json" => format = OutputFormat::Json,
            "--markdown" | "--md" => format = OutputFormat::Markdown,
            "--profile" => {
                i += 1;
                let Some(p) = args.get(i) else {
                    eprintln!("baize-hwcheck: --profile requires a path");
                    std::process::exit(2);
                };
                profile_path = Some(PathBuf::from(p));
            }
            "--all-devices" => {
                i += 1;
                let Some(d) = args.get(i) else {
                    eprintln!("baize-hwcheck: --all-devices requires a directory");
                    std::process::exit(2);
                };
                all_devices_dir = Some(PathBuf::from(d));
                host_only = true;
            }
            other => {
                eprintln!("baize-hwcheck: unknown argument '{other}'\n\n{}", usage());
                std::process::exit(2);
            }
        }
        i += 1;
    }

    if let Some(dir) = all_devices_dir {
        std::process::exit(run_all_devices(&dir, format));
    }

    let path = profile_path.unwrap_or_else(hwd::default_path);
    let expected_dir = infer_device_dir_name(&path);
    let dev = match hwd::from_path(&path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };

    let receipt = evaluate(&path, &dev, expected_dir.as_deref(), host_only);
    render_receipt(&receipt, format);

    if !receipt.profile_errors.is_empty() {
        std::process::exit(1);
    }
    if !host_only && receipt.certified_tier == "none" {
        std::process::exit(1);
    }
}

fn infer_device_dir_name(path: &Path) -> Option<String> {
    if path.file_name().and_then(|s| s.to_str()) != Some("device.toml") {
        return None;
    }
    let parent = path.parent()?;
    let grandparent = parent.parent()?;
    if grandparent.file_name().and_then(|s| s.to_str()) == Some("devices") {
        parent.file_name().and_then(|s| s.to_str()).map(String::from)
    } else {
        None
    }
}

fn run_all_devices(dir: &Path, format: OutputFormat) -> i32 {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("baize-hwcheck: cannot read {}: {e}", dir.display());
            return 2;
        }
    };

    let mut profiles: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let toml_path = p.join("device.toml");
        if toml_path.is_file() {
            profiles.push((name.to_string(), toml_path));
        }
    }
    profiles.sort_by(|a, b| a.0.cmp(&b.0));

    if profiles.is_empty() {
        eprintln!(
            "baize-hwcheck: no devices/*/device.toml found under {}",
            dir.display()
        );
        return 1;
    }

    let mut receipts = Vec::new();
    let mut failed = false;
    for (dir_name, path) in profiles {
        match hwd::from_path(&path) {
            Ok(dev) => {
                let r = evaluate(&path, &dev, Some(&dir_name), true);
                if !r.profile_errors.is_empty() {
                    failed = true;
                }
                if format == OutputFormat::Text {
                    let status = if r.profile_errors.is_empty() {
                        "PASS"
                    } else {
                        "FAIL"
                    };
                    println!(
                        "[{status}] {:<14} model={:<18} boot={:<12} shell={:<8} declared={}",
                        r.device_name,
                        r.model,
                        r.boot_style,
                        r.shell_mode.as_str(),
                        r.declared_tier.as_str()
                    );
                    for err in &r.profile_errors {
                        eprintln!("       ! {err}");
                    }
                }
                receipts.push(r);
            }
            Err(e) => {
                failed = true;
                eprintln!("[FAIL] {dir_name}: {e}");
            }
        }
    }

    if format == OutputFormat::Json {
        println!(
            "{}",
            serde_json::to_string_pretty(&receipts).unwrap_or_else(|_| "[]".into())
        );
    } else if format == OutputFormat::Markdown {
        println!("| Device | Model | Boot Style | Shell | Declared Tier | Schema |");
        println!("|---|---|---|---|---|---|");
        for r in &receipts {
            let st = if r.profile_errors.is_empty() {
                "PASS"
            } else {
                "FAIL"
            };
            println!(
                "| `{}` | {} | `{}` | `{}` | `{}` | **{}** |",
                r.device_name,
                r.model,
                r.boot_style,
                r.shell_mode.as_str(),
                r.declared_tier.as_str(),
                st
            );
        }
    }

    if failed { 1 } else { 0 }
}

fn evaluate(
    path: &Path,
    dev: &Device,
    expected_dir: Option<&str>,
    host_only: bool,
) -> Receipt {
    let profile_errors = dev.validate(expected_dir);
    let caps = dev.capabilities();
    let declared_tier = dev.declared_tier();
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut checks = Vec::new();
    checks.push(CheckItem {
        tier: 0,
        id: "profile.schema".into(),
        required_for_tier: true,
        status: if profile_errors.is_empty() {
            CheckStatus::Pass
        } else {
            CheckStatus::Fail
        },
        detail: if profile_errors.is_empty() {
            format!(
                "valid D14 profile (boot_style={}, shell={}, declared={})",
                dev.device.boot_style,
                caps.shell_mode.as_str(),
                declared_tier.as_str()
            )
        } else {
            profile_errors.join("; ")
        },
    });

    let effective_host_only = host_only || !cfg!(target_os = "linux");
    let kernel_live = if effective_host_only {
        None
    } else {
        fs::read_to_string("/proc/sys/kernel/osrelease")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };

    if !effective_host_only {
        run_live_probes(dev, &caps, &mut checks);
    }

    let certified_tier = if effective_host_only {
        if profile_errors.is_empty() {
            format!("host-valid ({})", declared_tier.as_str())
        } else {
            "invalid".into()
        }
    } else {
        compute_certified_tier(&checks)
    };

    Receipt {
        schema: "baize.hwcheck.v1".into(),
        timestamp_unix: ts,
        mode: if effective_host_only {
            "host".into()
        } else {
            "live".into()
        },
        profile_path: path.display().to_string(),
        device_name: dev.device.name.clone(),
        model: dev.device.model.clone(),
        soc: dev.device.soc.clone(),
        kernel_declared: dev.device.kernel.clone(),
        kernel_live,
        arch: std::env::consts::ARCH.into(),
        boot_style: dev.device.boot_style.clone(),
        shell_mode: caps.shell_mode,
        capabilities: caps,
        declared_tier,
        certified_tier,
        profile_errors,
        checks,
    }
}

fn compute_certified_tier(checks: &[CheckItem]) -> String {
    let tier_ok = |t: u8| -> bool {
        let reqs: Vec<&CheckItem> = checks
            .iter()
            .filter(|c| c.tier == t && c.required_for_tier)
            .collect();
        !reqs.is_empty()
            && reqs
                .iter()
                .all(|c| matches!(c.status, CheckStatus::Pass | CheckStatus::Warn))
    };

    if !tier_ok(0) {
        return "none".into();
    }
    if !tier_ok(1) {
        return "tier0".into();
    }
    if !tier_ok(2) {
        return "tier1".into();
    }
    if !tier_ok(3) {
        return "tier2".into();
    }
    "tier3".into()
}

fn run_live_probes(dev: &Device, caps: &Capabilities, checks: &mut Vec<CheckItem>) {
    // ---- Tier 0: Linux kernel, RAM, control plane ----
    let osrel = fs::read_to_string("/proc/sys/kernel/osrelease")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    checks.push(CheckItem {
        tier: 0,
        id: "t0.kernel".into(),
        required_for_tier: true,
        status: if !osrel.is_empty() {
            CheckStatus::Pass
        } else {
            CheckStatus::Fail
        },
        detail: format!("arch={} kernel={}", std::env::consts::ARCH, osrel),
    });

    let (mem_tot, mem_avail) = read_meminfo_mib();
    checks.push(CheckItem {
        tier: 0,
        id: "t0.memory".into(),
        required_for_tier: true,
        status: if mem_tot >= 1024 {
            CheckStatus::Pass
        } else if mem_tot > 0 {
            CheckStatus::Warn
        } else {
            CheckStatus::Fail
        },
        detail: format!("total={} MiB available={} MiB", mem_tot, mem_avail),
    });

    let ctrl = detect_control_plane();
    checks.push(CheckItem {
        tier: 0,
        id: "t0.control_plane".into(),
        required_for_tier: true,
        status: if !ctrl.is_empty() {
            CheckStatus::Pass
        } else {
            CheckStatus::Warn
        },
        detail: if ctrl.is_empty() {
            "no adbd/dropbear/sshd detected in /proc".into()
        } else {
            ctrl.join(", ")
        },
    });

    // ---- Tier 1: Minimal usable baize device ----
    if caps.shell_mode == ShellMode::Phone {
        checks.push(probe_drm(dev));
        checks.push(probe_input_node(
            1,
            "t1.touch",
            true,
            &dev.input.term.touch_device,
        ));
        checks.push(probe_input_node(
            1,
            "t1.power_key",
            true,
            &dev.input.term.power_device,
        ));
    } else {
        checks.push(CheckItem {
            tier: 1,
            id: "t1.headless".into(),
            required_for_tier: true,
            status: CheckStatus::Pass,
            detail: "shell_mode=terminal (panel=0x0, headless box profile)".into(),
        });
    }

    checks.push(probe_network(dev));
    checks.push(probe_battery(dev, caps.shell_mode == ShellMode::Phone));

    // ---- Tier 2: Multimedia (ALSA audio) + GPU / Vulkan ----
    checks.push(probe_audio(dev));
    checks.push(probe_gpu());

    // ---- Tier 3: Camera + Cellular ----
    checks.push(probe_camera(dev));
    checks.push(probe_cellular());
}

fn read_meminfo_mib() -> (u64, u64) {
    let Ok(txt) = fs::read_to_string("/proc/meminfo") else {
        return (0, 0);
    };
    let mut tot = 0u64;
    let mut avail = 0u64;
    for line in txt.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            tot = parse_first_u64(rest) / 1024;
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail = parse_first_u64(rest) / 1024;
        }
    }
    (tot, avail)
}

fn parse_first_u64(s: &str) -> u64 {
    s.split_whitespace()
        .next()
        .and_then(|t| t.parse::<u64>().ok())
        .unwrap_or(0)
}

fn detect_control_plane() -> Vec<String> {
    let mut found = Vec::new();
    let targets = ["adbd", "dropbear", "sshd", "aginx-svcd"];
    let mut seen = [false; 4];
    if let Ok(entries) = fs::read_dir("/proc") {
        for e in entries.flatten() {
            let name = e.file_name();
            let Some(pid) = name.to_str() else { continue };
            if !pid.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let comm = fs::read_to_string(e.path().join("comm"))
                .unwrap_or_default()
                .trim()
                .to_string();
            for (idx, t) in targets.iter().enumerate() {
                if comm == *t && !seen[idx] {
                    seen[idx] = true;
                    found.push((*t).to_string());
                }
            }
        }
    }
    found
}

fn probe_drm(dev: &Device) -> CheckItem {
    let card = dev
        .paths
        .drm_card
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("/dev/dri/card0");
    if !Path::new(card).exists() {
        return CheckItem {
            tier: 1,
            id: "t1.drm_display".into(),
            required_for_tier: true,
            status: CheckStatus::Fail,
            detail: format!("DRM node {card} not found"),
        };
    }

    let mut connected: Option<(String, String)> = None;
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for e in entries.flatten() {
            let fname = e.file_name().to_string_lossy().to_string();
            if !fname.starts_with("card") || !fname.contains('-') {
                continue;
            }
            let st = fs::read_to_string(e.path().join("status"))
                .unwrap_or_default()
                .trim()
                .to_string();
            if st == "connected" {
                let mode = fs::read_to_string(e.path().join("modes"))
                    .unwrap_or_default()
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                connected = Some((fname, mode));
                break;
            }
        }
    }

    let declared = format!("{}x{}", dev.panel.width, dev.panel.height);
    match connected {
        Some((conn, mode)) if !mode.is_empty() => {
            let matches_panel = mode == declared || mode.starts_with(&declared);
            CheckItem {
                tier: 1,
                id: "t1.drm_display".into(),
                required_for_tier: true,
                status: if matches_panel {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Warn
                },
                detail: format!("{card} connected={conn} mode={mode} (profile={declared})"),
            }
        }
        Some((conn, _)) => CheckItem {
            tier: 1,
            id: "t1.drm_display".into(),
            required_for_tier: true,
            status: CheckStatus::Pass,
            detail: format!("{card} connected={conn} (sysfs modes empty; profile={declared})"),
        },
        None => CheckItem {
            tier: 1,
            id: "t1.drm_display".into(),
            required_for_tier: true,
            status: CheckStatus::Warn,
            detail: format!(
                "{card} exists but no sysfs connector reported status=connected (profile={declared})"
            ),
        },
    }
}

fn probe_input_node(tier: u8, id: &str, required: bool, path: &str) -> CheckItem {
    let p = path.trim();
    if p.is_empty() {
        return CheckItem {
            tier,
            id: id.into(),
            required_for_tier: required,
            status: if required {
                CheckStatus::Fail
            } else {
                CheckStatus::Skip
            },
            detail: "not configured in device.toml".into(),
        };
    }
    if !Path::new(p).exists() {
        return CheckItem {
            tier,
            id: id.into(),
            required_for_tier: required,
            status: CheckStatus::Fail,
            detail: format!("input node {p} missing"),
        };
    }
    let ev_name = Path::new(p)
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|base| fs::read_to_string(format!("/sys/class/input/{base}/device/name")).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "unknown".into());
    CheckItem {
        tier,
        id: id.into(),
        required_for_tier: required,
        status: CheckStatus::Pass,
        detail: format!("{p} ({ev_name})"),
    }
}

fn probe_network(dev: &Device) -> CheckItem {
    let preferred = dev
        .paths
        .wlan
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut up_ifaces = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/net") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name == "lo" {
                continue;
            }
            let st = fs::read_to_string(e.path().join("operstate"))
                .unwrap_or_default()
                .trim()
                .to_string();
            if st == "up" {
                up_ifaces.push(name);
            }
        }
    }
    up_ifaces.sort();

    let has_default_route = fs::read_to_string("/proc/net/route")
        .ok()
        .map(|txt| {
            txt.lines().skip(1).any(|line| {
                let cols: Vec<&str> = line.split_whitespace().collect();
                cols.len() >= 4 && cols[1] == "00000000"
            })
        })
        .unwrap_or(false);

    if let Some(w) = preferred {
        let w_up = up_ifaces.iter().any(|x| x == w);
        if w_up && has_default_route {
            return CheckItem {
                tier: 1,
                id: "t1.network".into(),
                required_for_tier: true,
                status: CheckStatus::Pass,
                detail: format!("{w} operstate=up default_route=yes (all_up={up_ifaces:?})"),
            };
        }
    }

    if !up_ifaces.is_empty() && has_default_route {
        CheckItem {
            tier: 1,
            id: "t1.network".into(),
            required_for_tier: true,
            status: CheckStatus::Pass,
            detail: format!("up={up_ifaces:?} default_route=yes"),
        }
    } else if !up_ifaces.is_empty() {
        CheckItem {
            tier: 1,
            id: "t1.network".into(),
            required_for_tier: true,
            status: CheckStatus::Warn,
            detail: format!("up={up_ifaces:?} but no IPv4 default route in /proc/net/route"),
        }
    } else {
        CheckItem {
            tier: 1,
            id: "t1.network".into(),
            required_for_tier: true,
            status: CheckStatus::Fail,
            detail: "no non-loopback interface in operstate=up".into(),
        }
    }
}

fn probe_battery(dev: &Device, is_phone: bool) -> CheckItem {
    let ps = dev.paths.power_supply.trim();
    if ps.is_empty() {
        return CheckItem {
            tier: 1,
            id: "t1.battery".into(),
            required_for_tier: false,
            status: if is_phone {
                CheckStatus::Warn
            } else {
                CheckStatus::Skip
            },
            detail: "paths.power_supply empty (DC-powered or not yet wired)".into(),
        };
    }
    let cap = hwd::battery_pct(ps);
    let st = fs::read_to_string(format!("{ps}/status"))
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "unknown".into());
    match cap {
        Some(pct) => CheckItem {
            tier: 1,
            id: "t1.battery".into(),
            required_for_tier: is_phone,
            status: CheckStatus::Pass,
            detail: format!("{ps} capacity={pct}% status={st}"),
        },
        None => CheckItem {
            tier: 1,
            id: "t1.battery".into(),
            required_for_tier: is_phone,
            status: CheckStatus::Fail,
            detail: format!("cannot read {ps}/capacity"),
        },
    }
}

fn probe_audio(dev: &Device) -> CheckItem {
    let cap = dev.audio.capture_pcm.trim();
    let play = dev.audio.playback_pcm.trim();
    if cap.is_empty() && play.is_empty() {
        return CheckItem {
            tier: 2,
            id: "t2.audio".into(),
            required_for_tier: true,
            status: CheckStatus::Skip,
            detail: "not configured in device.toml [audio]".into(),
        };
    }
    let cap_ok = cap.is_empty() || Path::new(cap).exists();
    let play_ok = play.is_empty() || Path::new(play).exists();
    let cards = fs::read_to_string("/proc/asound/cards")
        .ok()
        .map(|s| {
            s.lines()
                .filter(|l| l.contains('['))
                .map(str::trim)
                .collect::<Vec<_>>()
                .join("; ")
        })
        .unwrap_or_default();

    if cap_ok && play_ok {
        CheckItem {
            tier: 2,
            id: "t2.audio".into(),
            required_for_tier: true,
            status: CheckStatus::Pass,
            detail: format!(
                "capture={} playback={} rate={}Hz cards=[{}]",
                cap, play, dev.audio.rate, cards
            ),
        }
    } else {
        CheckItem {
            tier: 2,
            id: "t2.audio".into(),
            required_for_tier: true,
            status: CheckStatus::Fail,
            detail: format!(
                "missing ALSA node (capture={} ok={}, playback={} ok={})",
                cap, cap_ok, play, play_ok
            ),
        }
    }
}

fn probe_gpu() -> CheckItem {
    let has_kgsl = Path::new("/dev/kgsl-3d0").exists();
    let has_render = Path::new("/dev/dri/renderD128").exists();
    let has_turnip = Path::new("/var/lib/diting-gpu/vulkan.turnip.so").exists()
        || Path::new("/usr/lib/libvulkan_freedreno.so").exists()
        || Path::new("/usr/lib64/libvulkan_freedreno.so").exists();
    let diting_ok = probe_loopback_http("127.0.0.1:8089", "/health");

    let mut notes = Vec::new();
    if has_kgsl {
        notes.push("/dev/kgsl-3d0");
    }
    if has_render {
        notes.push("/dev/dri/renderD128");
    }
    if has_turnip {
        notes.push("turnip-icd");
    }
    let diting_note = match diting_ok {
        Some(commit) => format!("diting={commit}"),
        None => "diting=offline".into(),
    };

    if has_kgsl || has_render {
        CheckItem {
            tier: 2,
            id: "t2.gpu".into(),
            required_for_tier: true,
            status: CheckStatus::Pass,
            detail: format!("nodes=[{}] {}", notes.join(","), diting_note),
        }
    } else {
        CheckItem {
            tier: 2,
            id: "t2.gpu".into(),
            required_for_tier: true,
            status: CheckStatus::Fail,
            detail: format!("no /dev/kgsl-3d0 or /dev/dri/renderD128 ({diting_note})"),
        }
    }
}

fn probe_loopback_http(addr_str: &str, path: &str) -> Option<String> {
    let addr: SocketAddr = addr_str.parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(800)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));
    let req = format!("GET {path} HTTP/1.1\r\nHost: {addr_str}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).ok()?;
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    let body = resp.split("\r\n\r\n").nth(1)?;
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let ver = v.get("version").and_then(|x| x.as_str()).unwrap_or("?");
    let commit = v.get("commit").and_then(|x| x.as_str()).unwrap_or("?");
    Some(format!("{ver}@{commit}"))
}

fn probe_camera(dev: &Device) -> CheckItem {
    let sensor = dev.camera.rear_sensor.trim();
    let cam_bin = ["/usr/bin/aginx-cam-shot", "/var/bin/aginx-cam-shot"]
        .iter()
        .find(|p| Path::new(p).exists())
        .copied();
    let has_v4l2 = Path::new("/dev/video0").exists();

    if sensor.is_empty() && cam_bin.is_none() && !has_v4l2 {
        return CheckItem {
            tier: 3,
            id: "t3.camera".into(),
            required_for_tier: true,
            status: CheckStatus::Skip,
            detail: "camera not configured in device.toml [camera]".into(),
        };
    }

    if let Some(bin) = cam_bin {
        CheckItem {
            tier: 3,
            id: "t3.camera".into(),
            required_for_tier: true,
            status: CheckStatus::Pass,
            detail: format!("backend={bin} sensor={sensor} v4l2={has_v4l2}"),
        }
    } else if has_v4l2 {
        CheckItem {
            tier: 3,
            id: "t3.camera".into(),
            required_for_tier: true,
            status: CheckStatus::Warn,
            detail: format!(
                "/dev/video0 present (sensor={sensor}) but aginx-cam-shot CLI wrapper not installed"
            ),
        }
    } else {
        CheckItem {
            tier: 3,
            id: "t3.camera".into(),
            required_for_tier: true,
            status: CheckStatus::Fail,
            detail: format!(
                "sensor={sensor} declared in device.toml but neither aginx-cam-shot nor /dev/video0 found"
            ),
        }
    }
}

fn probe_cellular() -> CheckItem {
    let mut found = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/net") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("rmnet") || name.starts_with("wwan") || name.starts_with("ccmni") {
                found.push(name);
            }
        }
    }
    if Path::new("/etc/init.d/radio-bringup").exists() {
        found.push("radio-bringup".into());
    }
    if !found.is_empty() {
        CheckItem {
            tier: 3,
            id: "t3.cellular".into(),
            required_for_tier: false,
            status: CheckStatus::Pass,
            detail: found.join(", "),
        }
    } else {
        CheckItem {
            tier: 3,
            id: "t3.cellular".into(),
            required_for_tier: false,
            status: CheckStatus::Skip,
            detail: "Wi-Fi only (no rmnet/wwan interface detected)".into(),
        }
    }
}

fn render_receipt(r: &Receipt, format: OutputFormat) {
    match format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(r).unwrap_or_else(|_| "{}".into())
            );
        }
        OutputFormat::Markdown => {
            println!("### `baize-hwcheck` Hardware Receipt — `{}` ({})", r.device_name, r.model);
            println!();
            println!(
                "- **Certified Tier**: `{}` (declared: `{}`, mode: `{}`)",
                r.certified_tier,
                r.declared_tier.as_str(),
                r.mode
            );
            println!(
                "- **SoC / Kernel / Boot**: `{}` · `{}` (live: `{}`) · `{}` · `{}`",
                r.soc,
                r.kernel_declared,
                r.kernel_live.as_deref().unwrap_or("n/a"),
                r.boot_style,
                r.arch
            );
            println!(
                "- **Shell Mode**: `{}` (display={}, touch={}, audio={}, camera={}, battery={})",
                r.shell_mode.as_str(),
                r.capabilities.has_display,
                r.capabilities.has_touch,
                r.capabilities.has_audio,
                r.capabilities.has_camera,
                r.capabilities.has_battery
            );
            println!();
            println!("| Tier | Check | Status | Detail |");
            println!("|---|---|---|---|");
            for c in &r.checks {
                println!(
                    "| T{} | `{}` | **{}** | {} |",
                    c.tier,
                    c.id,
                    c.status.md_icon(),
                    c.detail.replace('|', "\\|")
                );
            }
        }
        OutputFormat::Text => {
            println!(
                "baize-hwcheck ({}) — {} [{}] boot={} shell={}",
                r.mode,
                r.device_name,
                r.model,
                r.boot_style,
                r.shell_mode.as_str()
            );
            println!(
                "  certified_tier={}  declared_tier={}  arch={}",
                r.certified_tier,
                r.declared_tier.as_str(),
                r.arch
            );
            for c in &r.checks {
                println!(
                    "  [{}] T{} {:<18} {}",
                    c.status.tag(),
                    c.tier,
                    c.id,
                    c.detail
                );
            }
        }
    }
}
