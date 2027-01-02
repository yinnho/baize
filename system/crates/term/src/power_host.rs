//! Device-blind (D14) system power, display backlight, USB Type-C DRP role, and
//! low-battery protection host module.
//!
//! Persists user preferences in `<home>/ui/power.toml` so every phone (Xiaomi Mi 8,
//! OnePlus 6, Pixel 5, and future mainline Linux devices) shares one clean power layer
//! with zero model hardcoding:
//! - Display brightness via auto-discovered `/sys/class/backlight/*` (`10%..=100%`).
//! - Configurable idle OLED auto-blank timeout (`0` = 常亮, or `15..=3600` seconds, default `90`).
//! - USB Type-C `preferred_role = sink` (`Try.SNK`) to stop phones reverse-discharging into laptops.
//! - Consecutive-sample low-battery guard (warn at `<= 10%`, graceful poweroff at `<= 3%` x2).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::{json, Value};

pub const DEFAULT_BRIGHTNESS_PCT: u8 = 75;
pub const MIN_BRIGHTNESS_PCT: u8 = 10;
pub const MAX_BRIGHTNESS_PCT: u8 = 100;

pub const DEFAULT_IDLE_BLANK_SECS: u32 = 90;
pub const DEFAULT_TUI_IDLE_BLANK_SECS: u32 = 60;
pub const MIN_IDLE_BLANK_SECS: u32 = 15;
pub const MAX_IDLE_BLANK_SECS: u32 = 3600;

pub const LOW_BATTERY_WARN_PCT: u8 = 10;
pub const LOW_BATTERY_CRIT_PCT: u8 = 3;
pub const LOW_BATTERY_RESET_PCT: u8 = 15;
pub const LOW_BATTERY_CRIT_STREAK: u8 = 2;

pub const SYS_BACKLIGHT_ROOT: &str = "/sys/class/backlight";
pub const SYS_TYPEC_ROOT: &str = "/sys/class/typec";
pub const SYS_POWER_SUPPLY_ROOT: &str = "/sys/class/power_supply";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PowerSettings {
    #[serde(default = "default_brightness_pct")]
    pub brightness_pct: u8,
    #[serde(default = "default_idle_blank_secs")]
    pub idle_blank_secs: u32,
    #[serde(default = "default_true")]
    pub low_battery_guard: bool,
    #[serde(default = "default_true")]
    pub typec_prefer_sink: bool,
}

fn default_brightness_pct() -> u8 {
    DEFAULT_BRIGHTNESS_PCT
}
fn default_idle_blank_secs() -> u32 {
    DEFAULT_IDLE_BLANK_SECS
}
fn default_true() -> bool {
    true
}

impl Default for PowerSettings {
    fn default() -> Self {
        Self {
            brightness_pct: DEFAULT_BRIGHTNESS_PCT,
            idle_blank_secs: DEFAULT_IDLE_BLANK_SECS,
            low_battery_guard: true,
            typec_prefer_sink: true,
        }
    }
}

impl PowerSettings {
    pub fn sanitized(mut self) -> Self {
        self.brightness_pct = clamp_brightness_pct(self.brightness_pct);
        self.idle_blank_secs = clamp_idle_blank_secs(self.idle_blank_secs);
        self
    }
}

pub fn clamp_brightness_pct(pct: u8) -> u8 {
    pct.clamp(MIN_BRIGHTNESS_PCT, MAX_BRIGHTNESS_PCT)
}

pub fn clamp_idle_blank_secs(secs: u32) -> u32 {
    if secs == 0 {
        0
    } else {
        secs.clamp(MIN_IDLE_BLANK_SECS, MAX_IDLE_BLANK_SECS)
    }
}

pub fn power_config_path(home_dir: &Path) -> PathBuf {
    home_dir.join("ui/power.toml")
}

pub fn power_config_mtime(home_dir: &Path) -> Option<SystemTime> {
    fs::metadata(power_config_path(home_dir))
        .ok()
        .and_then(|m| m.modified().ok())
}

pub fn load_power_settings(home_dir: &Path) -> PowerSettings {
    let path = power_config_path(home_dir);
    fs::read_to_string(&path)
        .ok()
        .and_then(|raw| toml::from_str::<PowerSettings>(&raw).ok())
        .map(PowerSettings::sanitized)
        .unwrap_or_default()
}

pub fn save_power_settings(home_dir: &Path, cfg: &PowerSettings) -> Result<PowerSettings, String> {
    let clean = cfg.clone().sanitized();
    let path = power_config_path(home_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    let body = toml::to_string_pretty(&clean).map_err(|e| format!("序列化电源配置失败：{e}"))?;
    let tmp = path.with_extension(format!("toml.tmp.{}", std::process::id()));
    fs::write(&tmp, body.as_bytes()).map_err(|e| format!("写入电源配置失败：{e}"))?;
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("落盘电源配置失败：{e}")
    })?;
    Ok(clean)
}

/// Decide whether the display should auto-blank for power saving.
/// - Returns `false` when already blanked, during `keep_awake` activities (active video,
///   voice calls, camera viewfinder, QR scan, dictation, screen recording), or when user set
///   `idle_blank_secs == 0` (常亮).
/// - At the default `90s`, idle TUI blanks at `60s` while Desktop/Mini-Apps/paused video blank at
///   `90s`. When the user chooses any explicit non-default timeout (`30s`, `300s`, etc.), both
///   modes honor that exact timeout.
pub fn should_idle_blank(
    blanked: bool,
    idle_elapsed: Duration,
    is_tui: bool,
    keep_awake: bool,
    idle_blank_secs: u32,
) -> bool {
    if blanked || keep_awake {
        return false;
    }
    let clamped = clamp_idle_blank_secs(idle_blank_secs);
    if clamped == 0 {
        return false;
    }
    let threshold_secs = if is_tui && clamped == DEFAULT_IDLE_BLANK_SECS {
        DEFAULT_TUI_IDLE_BLANK_SECS
    } else {
        clamped
    };
    idle_elapsed >= Duration::from_secs(threshold_secs as u64)
}

// ---------------- Backlight discovery & control (D14) ----------------

fn read_u32_file(path: &Path) -> Option<u32> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
}

fn backlight_priority(name: &str) -> u8 {
    let lo = name.to_ascii_lowercase();
    if lo.contains("panel") || lo.contains("dsi") || lo.contains("oled") || lo.contains("amoled") {
        0
    } else if lo.contains("mdp") || lo.contains("qcom") || lo.contains("backlight") || lo.contains("lcd") || lo.contains("edp") {
        1
    } else if lo.contains("kbd") || lo.contains("key") || lo.contains("led") {
        3
    } else {
        2
    }
}

/// Auto-discover the primary display backlight directory under `sys_backlight_root`.
pub fn discover_backlight_dir(sys_backlight_root: &Path) -> Option<PathBuf> {
    let rd = fs::read_dir(sys_backlight_root).ok()?;
    let mut candidates: Vec<(u8, String, PathBuf)> = Vec::new();
    for ent in rd.flatten() {
        let dir = ent.path();
        if !dir.is_dir() {
            continue;
        }
        let Some(max_b) = read_u32_file(&dir.join("max_brightness")) else {
            continue;
        };
        if max_b == 0 || !dir.join("brightness").exists() {
            continue;
        }
        let name = ent.file_name().to_string_lossy().to_string();
        candidates.push((backlight_priority(&name), name, dir));
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    candidates.into_iter().next().map(|(_, _, p)| p)
}

/// Read live display brightness percentage (`0..=100`) from sysfs backlight.
pub fn read_backlight_pct(sys_backlight_root: &Path) -> Option<u8> {
    let dir = discover_backlight_dir(sys_backlight_root)?;
    let max_b = read_u32_file(&dir.join("max_brightness"))?;
    if max_b == 0 {
        return None;
    }
    let cur = read_u32_file(&dir.join("actual_brightness"))
        .or_else(|| read_u32_file(&dir.join("brightness")))?;
    let pct = ((cur as f64 / max_b as f64) * 100.0).round() as u32;
    Some(pct.min(100) as u8)
}

/// Apply display brightness percentage (`10..=100`) to sysfs backlight.
/// Returns the applied clamped percentage.
pub fn apply_backlight_pct(sys_backlight_root: &Path, pct: u8) -> Result<u8, String> {
    let safe_pct = clamp_brightness_pct(pct);
    let Some(dir) = discover_backlight_dir(sys_backlight_root) else {
        return Err("当前设备未暴露 sysfs 背光接口".into());
    };
    let max_b = read_u32_file(&dir.join("max_brightness"))
        .filter(|&v| v > 0)
        .ok_or_else(|| "无法读取背光 max_brightness".to_string())?;
    let raw = ((max_b as u64 * safe_pct as u64 + 50) / 100)
        .max(1)
        .min(max_b as u64);
    fs::write(dir.join("brightness"), format!("{raw}\n"))
        .map_err(|e| format!("写入背光亮度失败：{e}"))?;
    Ok(safe_pct)
}

// ---------------- USB Type-C DRP role control (D14) ----------------

fn parse_bracketed_token(raw: &str) -> String {
    for tok in raw.split_whitespace() {
        if let Some(inner) = tok.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            return inner.to_string();
        }
    }
    raw.trim().to_string()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypecStatus {
    pub supported: bool,
    pub port_name: String,
    pub power_role: String,
    pub preferred_role: String,
}

/// Read the primary USB Type-C port role summary under `typec_root`.
pub fn read_typec_status(typec_root: &Path) -> TypecStatus {
    let Ok(rd) = fs::read_dir(typec_root) else {
        return TypecStatus::default();
    };
    let mut ports: Vec<(String, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("port") && !name.contains('-') {
                Some((name, e.path()))
            } else {
                None
            }
        })
        .collect();
    ports.sort_by(|a, b| a.0.cmp(&b.0));
    let Some((port_name, dir)) = ports.into_iter().next() else {
        return TypecStatus::default();
    };
    let power_role = fs::read_to_string(dir.join("power_role"))
        .map(|s| parse_bracketed_token(&s))
        .unwrap_or_default();
    let preferred_role = fs::read_to_string(dir.join("preferred_role"))
        .map(|s| parse_bracketed_token(&s))
        .unwrap_or_default();
    TypecStatus {
        supported: !power_role.is_empty() || !preferred_role.is_empty(),
        port_name,
        power_role,
        preferred_role,
    }
}

/// Prefer USB Type-C Try.SNK (`preferred_role = sink`) across all DRP ports under `typec_root`
/// so mainline Linux phones charge from laptops/docks instead of reverse-discharging into them,
/// while still permitting pure-sink OTG peripherals. Returns the count of updated ports.
pub fn prefer_typec_sink(typec_root: &Path) -> usize {
    set_typec_prefer_sink(typec_root, true)
}

fn is_dual_role_typec_port(port_dir: &Path, pref_raw: &str, target: &str) -> bool {
    if let Ok(pt) = fs::read_to_string(port_dir.join("port_type")) {
        return pt
            .split_whitespace()
            .any(|t| t.trim_matches(['[', ']']) == "dual");
    }
    if let Ok(pr) = fs::read_to_string(port_dir.join("power_role")) {
        let has_src = pr
            .split_whitespace()
            .any(|t| t.trim_matches(['[', ']']) == "source");
        let has_snk = pr
            .split_whitespace()
            .any(|t| t.trim_matches(['[', ']']) == "sink");
        return has_src && has_snk;
    }
    // Fallback for custom drivers that expose space-separated options inside `preferred_role`
    let tokens: Vec<&str> = pref_raw.split_whitespace().collect();
    if tokens.len() > 1 {
        return tokens
            .iter()
            .any(|t| t.trim_matches(['[', ']']) == target);
    }
    matches!(
        pref_raw.trim(),
        "none" | "source" | "sink"
    )
}

/// Set or release `preferred_role = sink` across all dual-role ports under `typec_root`.
/// Handles standard Linux `drivers/usb/typec/class.c` ABI (`port_type = [dual] source sink`,
/// `preferred_role = none|source|sink`) as well as bracketed multi-option formats.
pub fn set_typec_prefer_sink(typec_root: &Path, prefer_sink: bool) -> usize {
    let Ok(rd) = fs::read_dir(typec_root) else {
        return 0;
    };
    let target = if prefer_sink { "sink" } else { "none" };
    let mut updated = 0usize;
    for ent in rd.flatten() {
        let name = ent.file_name();
        let name_s = name.to_string_lossy();
        if !name_s.starts_with("port") || name_s.contains('-') {
            continue;
        }
        let dir = ent.path();
        let pref = dir.join("preferred_role");
        let Ok(cur) = fs::read_to_string(&pref) else {
            continue;
        };
        if !is_dual_role_typec_port(&dir, &cur, target) {
            continue;
        }
        let active = parse_bracketed_token(&cur);
        if active == target {
            continue;
        }
        if fs::write(&pref, target).is_ok() {
            eprintln!("aginx-term: typec {name_s} preferred_role -> {target}");
            updated += 1;
        }
    }
    updated
}

// ---------------- Universal low-battery guard (D14) ----------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LowBatteryAction {
    None,
    Warn(u8),
    Shutdown(u8),
}

/// Pure state machine that warns once at `<= 10%` unplugged and triggers a clean graceful
/// shutdown after `LOW_BATTERY_CRIT_STREAK` (2) consecutive unplugged readings `<= 3%`.
#[derive(Debug, Default, Clone)]
pub struct LowBatteryGuard {
    warned: bool,
    crit_streak: u8,
}

impl LowBatteryGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn evaluate(
        &mut self,
        battery_pct: Option<u8>,
        charging: bool,
        enabled: bool,
    ) -> LowBatteryAction {
        let Some(pct) = battery_pct else {
            self.crit_streak = 0;
            return LowBatteryAction::None;
        };
        if charging {
            self.warned = false;
            self.crit_streak = 0;
            return LowBatteryAction::None;
        }
        if pct >= LOW_BATTERY_RESET_PCT {
            self.warned = false;
            self.crit_streak = 0;
            return LowBatteryAction::None;
        }
        if pct <= LOW_BATTERY_CRIT_PCT {
            self.crit_streak = self.crit_streak.saturating_add(1);
            if enabled && self.crit_streak >= LOW_BATTERY_CRIT_STREAK {
                return LowBatteryAction::Shutdown(pct);
            }
            if !self.warned {
                self.warned = true;
                return LowBatteryAction::Warn(pct);
            }
            return LowBatteryAction::None;
        }
        self.crit_streak = 0;
        if pct <= LOW_BATTERY_WARN_PCT && !self.warned {
            self.warned = true;
            return LowBatteryAction::Warn(pct);
        }
        LowBatteryAction::None
    }
}

// ---------------- Settings RPC helpers ----------------

pub fn sample_live_battery() -> (Option<u8>, bool) {
    let configured_ps = hwd::from_path(&hwd::default_path())
        .ok()
        .map(|d| d.paths.power_supply.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    crate::ui_config::sample_battery_from(Path::new(SYS_POWER_SUPPLY_ROOT), configured_ps.as_deref())
}

pub fn power_status_json(home_dir: &Path) -> Value {
    let configured_ps = hwd::from_path(&hwd::default_path())
        .ok()
        .map(|d| d.paths.power_supply.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    power_status_json_with_roots(
        home_dir,
        Path::new(SYS_BACKLIGHT_ROOT),
        Path::new(SYS_TYPEC_ROOT),
        Path::new(SYS_POWER_SUPPLY_ROOT),
        configured_ps.as_deref(),
    )
}

pub fn power_status_json_with_roots(
    home_dir: &Path,
    backlight_root: &Path,
    typec_root: &Path,
    ps_root: &Path,
    configured_ps: Option<&Path>,
) -> Value {
    let cfg = load_power_settings(home_dir);
    let bl_dir = discover_backlight_dir(backlight_root);
    let bl_node = bl_dir
        .as_ref()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let live_brightness = read_backlight_pct(backlight_root);
    let brightness_pct = live_brightness
        .map(clamp_brightness_pct)
        .unwrap_or(cfg.brightness_pct);
    let typec = read_typec_status(typec_root);
    let (battery_pct, charging) = crate::ui_config::sample_battery_from(ps_root, configured_ps);

    json!({
        "brightness_pct": brightness_pct,
        "saved_brightness_pct": cfg.brightness_pct,
        "backlight_supported": bl_dir.is_some(),
        "backlight_node": bl_node,
        "idle_blank_secs": cfg.idle_blank_secs,
        "low_battery_guard": cfg.low_battery_guard,
        "typec_prefer_sink": cfg.typec_prefer_sink,
        "typec_supported": typec.supported,
        "typec_port": typec.port_name,
        "typec_power_role": typec.power_role,
        "typec_preferred_role": typec.preferred_role,
        "battery_pct": battery_pct,
        "charging": charging,
    })
}

pub fn settings_save_power(
    home_dir: &Path,
    brightness_pct: Option<u8>,
    idle_blank_secs: Option<u32>,
    low_battery_guard: Option<bool>,
    typec_prefer_sink: Option<bool>,
) -> Result<Value, String> {
    let configured_ps = hwd::from_path(&hwd::default_path())
        .ok()
        .map(|d| d.paths.power_supply.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    settings_save_power_with_roots(
        home_dir,
        Path::new(SYS_BACKLIGHT_ROOT),
        Path::new(SYS_TYPEC_ROOT),
        Path::new(SYS_POWER_SUPPLY_ROOT),
        configured_ps.as_deref(),
        brightness_pct,
        idle_blank_secs,
        low_battery_guard,
        typec_prefer_sink,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn settings_save_power_with_roots(
    home_dir: &Path,
    backlight_root: &Path,
    typec_root: &Path,
    ps_root: &Path,
    configured_ps: Option<&Path>,
    brightness_pct: Option<u8>,
    idle_blank_secs: Option<u32>,
    low_battery_guard: Option<bool>,
    typec_prefer_sink: Option<bool>,
) -> Result<Value, String> {
    let mut cfg = load_power_settings(home_dir);
    if let Some(b) = brightness_pct {
        cfg.brightness_pct = clamp_brightness_pct(b);
    }
    if let Some(s) = idle_blank_secs {
        cfg.idle_blank_secs = clamp_idle_blank_secs(s);
    }
    if let Some(g) = low_battery_guard {
        cfg.low_battery_guard = g;
    }
    if let Some(sink) = typec_prefer_sink {
        cfg.typec_prefer_sink = sink;
    }

    let saved = save_power_settings(home_dir, &cfg)?;

    let mut backlight_note = String::new();
    if brightness_pct.is_some() && discover_backlight_dir(backlight_root).is_some() {
        if let Err(e) = apply_backlight_pct(backlight_root, saved.brightness_pct) {
            backlight_note = e;
        }
    }
    if let Some(sink) = typec_prefer_sink {
        let _ = set_typec_prefer_sink(typec_root, sink);
    }

    let mut out =
        power_status_json_with_roots(home_dir, backlight_root, typec_root, ps_root, configured_ps);
    if let Some(obj) = out.as_object_mut() {
        obj.insert("ok".into(), json!(true));
        if !backlight_note.is_empty() {
            obj.insert("warning".into(), json!(backlight_note));
        }
    }
    Ok(out)
}

// ---------------- Device-blind fullscreen game performance guard (D14) ----------------

pub const SYS_KGSL_ROOT: &str = "/sys/class/kgsl";
pub const SYS_DEVFREQ_ROOT: &str = "/sys/class/devfreq";
pub const SYS_CPU_ROOT: &str = "/sys/devices/system/cpu";
pub const PROC_ROOT: &str = "/proc";

fn parse_max_u64_token(raw: &str) -> Option<u64> {
    raw.split_whitespace()
        .filter_map(|t| t.parse::<u64>().ok())
        .max()
}

/// Auto-discover `(all_cores, big_cores)` from `<cpu_root>/cpu*/cpufreq/cpuinfo_max_freq` (or
/// `scaling_max_freq`). Any CPU whose max frequency is at least 85% of the highest cluster's max
/// frequency is classified as a big/prime core (e.g. `cpu6..7` on 1+1+6 SDM765G/888, `cpu4..7`
/// on 4+4 SDM845).
pub fn discover_big_cores(cpu_root: &Path) -> (Vec<u32>, Vec<u32>) {
    discover_core_tiers(cpu_root).0
}

/// Auto-discover `((all_cores, big_cores), prime_cores)` where `prime_cores` are the top-tier
/// cores (`>= 95%` of max cluster frequency, e.g. `cpu7` on 1+1+6 SDM765G, `cpu4..7` on 4+4
/// SDM845) so single-threaded V8/WebGL2 render loops pin cleanly to the fastest core without
/// contending against `aginx-term` on the secondary big core.
pub fn discover_prime_cores(cpu_root: &Path) -> Vec<u32> {
    discover_core_tiers(cpu_root).1
}

fn discover_core_tiers(cpu_root: &Path) -> ((Vec<u32>, Vec<u32>), Vec<u32>) {
    let Ok(rd) = fs::read_dir(cpu_root) else {
        return ((Vec::new(), Vec::new()), Vec::new());
    };
    let mut cpus: Vec<(u32, u64)> = Vec::new();
    for ent in rd.flatten() {
        let name = ent.file_name();
        let s = name.to_string_lossy();
        let Some(id) = s.strip_prefix("cpu").and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        let cf = ent.path().join("cpufreq");
        let max_f = fs::read_to_string(cf.join("cpuinfo_max_freq"))
            .or_else(|_| fs::read_to_string(cf.join("scaling_max_freq")))
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(0);
        cpus.push((id, max_f));
    }
    cpus.sort_by_key(|c| c.0);
    let all_cores: Vec<u32> = cpus.iter().map(|c| c.0).collect();
    let top_freq = cpus.iter().map(|c| c.1).max().unwrap_or(0);
    if top_freq == 0 {
        return ((all_cores.clone(), all_cores.clone()), all_cores);
    }
    let big_cores: Vec<u32> = cpus
        .iter()
        .filter(|&&(_, f)| f.saturating_mul(100) >= top_freq.saturating_mul(85))
        .map(|&(id, _)| id)
        .collect();
    let prime_cores: Vec<u32> = cpus
        .iter()
        .filter(|&&(_, f)| f.saturating_mul(100) >= top_freq.saturating_mul(95))
        .map(|&(id, _)| id)
        .collect();
    let pin_cores = if prime_cores.is_empty() {
        big_cores.clone()
    } else {
        prime_cores
    };
    ((all_cores, big_cores), pin_cores)
}

fn save_and_write_sysfs(
    saved: &mut Vec<(PathBuf, String)>,
    path: PathBuf,
    target: &str,
) -> bool {
    let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
    if saved.iter().any(|(p, _)| p == &canon) {
        return false;
    }
    let Ok(cur_raw) = fs::read_to_string(&canon) else {
        return false;
    };
    let cur = cur_raw.trim().to_string();
    if cur.is_empty() || cur == target {
        return false;
    }
    if fs::write(&canon, format!("{target}\n")).is_ok() {
        saved.push((canon, cur));
        true
    } else {
        false
    }
}

#[cfg(target_os = "linux")]
fn apply_tid_affinity(tid: i32, cores: &[u32]) -> bool {
    if tid <= 0 || cores.is_empty() {
        return false;
    }
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        for &c in cores {
            if (c as usize) < 1024 {
                libc::CPU_SET(c as usize, &mut set);
            }
        }
        libc::sched_setaffinity(tid, std::mem::size_of::<libc::cpu_set_t>(), &set) == 0
    }
}

#[cfg(not(target_os = "linux"))]
fn apply_tid_affinity(_tid: i32, _cores: &[u32]) -> bool {
    false
}

fn pin_surface_app_threads(proc_root: &Path, big_cores: &[u32], pinned: &mut Vec<i32>) {
    if big_cores.is_empty() {
        return;
    }
    let Ok(pids) = fs::read_dir(proc_root) else {
        return;
    };
    for p_ent in pids.flatten() {
        let pname = p_ent.file_name();
        if pname.to_str().and_then(|s| s.parse::<u32>().ok()).is_none() {
            continue;
        }
        let Ok(tasks) = fs::read_dir(p_ent.path().join("task")) else {
            continue;
        };
        for t_ent in tasks.flatten() {
            let tname = t_ent.file_name();
            let Some(tid) = tname.to_str().and_then(|s| s.parse::<i32>().ok()) else {
                continue;
            };
            if pinned.contains(&tid) {
                continue;
            }
            let Ok(comm) = fs::read_to_string(t_ent.path().join("comm")) else {
                continue;
            };
            // Linux truncates task comm to 15 bytes ("ui-surface-app-")
            if comm.trim().starts_with("ui-surface-app-") && apply_tid_affinity(tid, big_cores) {
                pinned.push(tid);
            }
        }
    }
}

/// RAII + state-synced performance guard that locks GPU & big-core minimum frequencies and pins
/// `diting` `ui-surface-app-*` threads to big/prime cores ONLY while an active fullscreen
/// non-Home micro-app is visible on screen, restoring 100% of original sysfs baselines on exit
/// or screen blanking (`0 mW` idle/Home power overhead).
#[derive(Debug, Default)]
pub struct GamePerfGuard {
    active: bool,
    saved_sysfs: Vec<(PathBuf, String)>,
    all_cores: Vec<u32>,
    big_cores: Vec<u32>,
    pinned_tids: Vec<i32>,
    last_repin: Option<std::time::Instant>,
}

impl GamePerfGuard {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(dead_code)]
    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn sync(&mut self, want_active: bool) {
        self.sync_with_roots(
            want_active,
            Path::new(SYS_KGSL_ROOT),
            Path::new(SYS_DEVFREQ_ROOT),
            Path::new(SYS_CPU_ROOT),
            Path::new(PROC_ROOT),
        );
    }

    pub fn sync_with_roots(
        &mut self,
        want_active: bool,
        kgsl_root: &Path,
        devfreq_root: &Path,
        cpu_root: &Path,
        proc_root: &Path,
    ) {
        if want_active {
            if !self.active {
                self.active = true;
                self.saved_sysfs.clear();
                self.pinned_tids.clear();

                // 1. Adreno KGSL GPU floor (`min_pwrlevel = 0` + highest available frequency)
                if let Ok(rd) = fs::read_dir(kgsl_root) {
                    let mut nodes: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
                    nodes.sort();
                    for dir in nodes {
                        let _ = save_and_write_sysfs(
                            &mut self.saved_sysfs,
                            dir.join("min_pwrlevel"),
                            "0",
                        );
                        let max_gpu = fs::read_to_string(dir.join("gpu_available_frequencies"))
                            .or_else(|_| {
                                fs::read_to_string(dir.join("devfreq/available_frequencies"))
                            })
                            .ok()
                            .and_then(|s| parse_max_u64_token(&s));
                        if let Some(mf) = max_gpu {
                            let _ = save_and_write_sysfs(
                                &mut self.saved_sysfs,
                                dir.join("devfreq/min_freq"),
                                &mf.to_string(),
                            );
                        }
                    }
                }

                // 2. Generic Linux devfreq GPU fallback (Mali / Panfrost / non-KGSL Adreno)
                if let Ok(rd) = fs::read_dir(devfreq_root) {
                    let mut nodes: Vec<(String, PathBuf)> = rd
                        .flatten()
                        .map(|e| (e.file_name().to_string_lossy().to_ascii_lowercase(), e.path()))
                        .collect();
                    nodes.sort_by(|a, b| a.0.cmp(&b.0));
                    for (name, dir) in nodes {
                        if !(name.contains("gpu")
                            || name.contains("kgsl")
                            || name.contains("mali")
                            || name.contains("adreno"))
                        {
                            continue;
                        }
                        if let Some(mf) = fs::read_to_string(dir.join("available_frequencies"))
                            .ok()
                            .and_then(|s| parse_max_u64_token(&s))
                        {
                            let _ = save_and_write_sysfs(
                                &mut self.saved_sysfs,
                                dir.join("min_freq"),
                                &mf.to_string(),
                            );
                        }
                    }
                }

                // 3. Big/Prime CPU cluster floor + `ui-surface-app-*` prime-core affinity pin
                let ((all_c, big_c), prime_c) = discover_core_tiers(cpu_root);
                for &cid in &big_c {
                    let cf = cpu_root.join(format!("cpu{cid}/cpufreq"));
                    let max_f = fs::read_to_string(cf.join("scaling_max_freq"))
                        .or_else(|_| fs::read_to_string(cf.join("cpuinfo_max_freq")))
                        .ok()
                        .and_then(|s| s.trim().parse::<u64>().ok());
                    if let Some(mf) = max_f {
                        let _ = save_and_write_sysfs(
                            &mut self.saved_sysfs,
                            cf.join("scaling_min_freq"),
                            &mf.to_string(),
                        );
                    }
                }
                self.all_cores = all_c;
                self.big_cores = prime_c;
                pin_surface_app_threads(proc_root, &self.big_cores, &mut self.pinned_tids);
                self.last_repin = Some(std::time::Instant::now());
            } else {
                let interval = if self.pinned_tids.is_empty() {
                    Duration::from_millis(350)
                } else {
                    Duration::from_secs(3)
                };
                if self.last_repin.is_none_or(|t| t.elapsed() >= interval) {
                    pin_surface_app_threads(proc_root, &self.big_cores, &mut self.pinned_tids);
                    self.last_repin = Some(std::time::Instant::now());
                }
            }
        } else if self.active {
            self.restore();
        }
    }

    pub fn restore(&mut self) {
        if !self.active && self.saved_sysfs.is_empty() && self.pinned_tids.is_empty() {
            return;
        }
        self.active = false;
        for (path, orig) in self.saved_sysfs.drain(..).rev() {
            let _ = fs::write(&path, format!("{orig}\n"));
        }
        for tid in self.pinned_tids.drain(..) {
            let _ = apply_tid_affinity(tid, &self.all_cores);
        }
        self.last_repin = None;
    }
}

impl Drop for GamePerfGuard {
    fn drop(&mut self) {
        self.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("baize-power-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn power_settings_toml_roundtrip_and_clamping() {
        let home = mk_tmp("toml");
        // Default when missing
        assert_eq!(load_power_settings(&home), PowerSettings::default());

        // Clamp unsafe values: brightness=0 -> 10 (never pitch black while awake); idle=3 -> 15
        let saved = save_power_settings(
            &home,
            &PowerSettings {
                brightness_pct: 0,
                idle_blank_secs: 3,
                low_battery_guard: false,
                typec_prefer_sink: false,
            },
        )
        .unwrap();
        assert_eq!(saved.brightness_pct, MIN_BRIGHTNESS_PCT);
        assert_eq!(saved.idle_blank_secs, MIN_IDLE_BLANK_SECS);
        assert!(!saved.low_battery_guard);
        assert!(!saved.typec_prefer_sink);
        assert_eq!(load_power_settings(&home), saved);

        // Explicit 0 means "never auto-blank" (常亮), preserved as 0
        let never = save_power_settings(
            &home,
            &PowerSettings {
                brightness_pct: 120,
                idle_blank_secs: 0,
                low_battery_guard: true,
                typec_prefer_sink: true,
            },
        )
        .unwrap();
        assert_eq!(never.brightness_pct, MAX_BRIGHTNESS_PCT);
        assert_eq!(never.idle_blank_secs, 0);

        // Negative: corrupt TOML falls back cleanly to defaults
        fs::write(power_config_path(&home), "not valid = [toml").unwrap();
        assert_eq!(load_power_settings(&home), PowerSettings::default());

        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn idle_blank_respects_timeout_and_never_mode() {
        // Default 90s: Desktop at 90s, TUI at 60s
        assert!(!should_idle_blank(false, Duration::from_secs(89), false, false, 90));
        assert!(should_idle_blank(false, Duration::from_secs(90), false, false, 90));
        assert!(!should_idle_blank(false, Duration::from_secs(59), true, false, 90));
        assert!(should_idle_blank(false, Duration::from_secs(60), true, false, 90));

        // Explicit 30s & 300s govern both Desktop and TUI uniformly
        assert!(should_idle_blank(false, Duration::from_secs(30), false, false, 30));
        assert!(should_idle_blank(false, Duration::from_secs(30), true, false, 30));
        assert!(!should_idle_blank(false, Duration::from_secs(120), true, false, 300));
        assert!(should_idle_blank(false, Duration::from_secs(300), true, false, 300));

        // Negative: 0 (常亮), keep_awake=true, or already blanked NEVER blank
        assert!(!should_idle_blank(false, Duration::from_secs(99999), false, false, 0));
        assert!(!should_idle_blank(false, Duration::from_secs(99999), true, false, 0));
        assert!(!should_idle_blank(false, Duration::from_secs(600), false, true, 30));
        assert!(!should_idle_blank(true, Duration::from_secs(600), false, false, 30));
    }

    #[test]
    fn backlight_discovery_read_and_write_positive_and_negative() {
        let root = mk_tmp("bl");
        // Keyboard LED should lose priority to DSI panel backlight
        let kbd = root.join("kbd_backlight");
        fs::create_dir_all(&kbd).unwrap();
        fs::write(kbd.join("max_brightness"), "255\n").unwrap();
        fs::write(kbd.join("brightness"), "10\n").unwrap();

        let panel = root.join("ae94000.dsi.0");
        fs::create_dir_all(&panel).unwrap();
        fs::write(panel.join("max_brightness"), "1023\n").unwrap();
        fs::write(panel.join("brightness"), "512\n").unwrap();

        assert_eq!(discover_backlight_dir(&root), Some(panel.clone()));
        assert_eq!(read_backlight_pct(&root), Some(50));

        // Positive: applying 80% maps cleanly to round(1023 * 80 / 100) = 818
        assert_eq!(apply_backlight_pct(&root, 80).unwrap(), 80);
        assert_eq!(fs::read_to_string(panel.join("brightness")).unwrap().trim(), "818");
        assert_eq!(read_backlight_pct(&root), Some(80));

        // Positive: unsafe 0% clamps to 10% (102), never blacking out awake OLED
        assert_eq!(apply_backlight_pct(&root, 0).unwrap(), 10);
        assert_eq!(fs::read_to_string(panel.join("brightness")).unwrap().trim(), "102");

        // Negative: missing backlight root returns None / Err cleanly
        let missing = root.join("no-such-backlight");
        assert_eq!(discover_backlight_dir(&missing), None);
        assert_eq!(read_backlight_pct(&missing), None);
        assert!(apply_backlight_pct(&missing, 50).is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn typec_sink_preference_and_status_positive_and_negative() {
        let root = mk_tmp("typec");
        let p0 = root.join("port0");
        let p1 = root.join("port1");
        let p2 = root.join("port2");
        let partner = root.join("port0-partner");
        for d in [&p0, &p1, &p2, &partner] {
            fs::create_dir_all(d).unwrap();
        }
        // Standard Linux kernel ABI (`drivers/usb/typec/class.c`):
        // port0: dual-role currently `preferred_role = none` -> MUST switch to `sink`
        fs::write(p0.join("port_type"), "[dual] source sink\n").unwrap();
        fs::write(p0.join("power_role"), "[source] sink\n").unwrap();
        fs::write(p0.join("preferred_role"), "none\n").unwrap();
        // port1: dual-role already `preferred_role = sink` -> idempotent skip
        fs::write(p1.join("port_type"), "[dual] source sink\n").unwrap();
        fs::write(p1.join("power_role"), "source [sink]\n").unwrap();
        fs::write(p1.join("preferred_role"), "sink\n").unwrap();
        // port2: source-only port (`port_type = [source]`) -> MUST NOT touch
        fs::write(p2.join("port_type"), "[source]\n").unwrap();
        fs::write(p2.join("preferred_role"), "source\n").unwrap();

        let st = read_typec_status(&root);
        assert!(st.supported);
        assert_eq!(st.port_name, "port0");
        assert_eq!(st.power_role, "source");
        assert_eq!(st.preferred_role, "none");

        // Only port0 switches to sink; port1 already sink, port2 is source-only
        assert_eq!(prefer_typec_sink(&root), 1);
        assert_eq!(fs::read_to_string(p0.join("preferred_role")).unwrap(), "sink");
        assert_eq!(fs::read_to_string(p1.join("preferred_role")).unwrap(), "sink\n");
        assert_eq!(fs::read_to_string(p2.join("preferred_role")).unwrap(), "source\n");

        // Releasing sink preference switches both dual-role ports back to `none`, leaving source-only untouched
        assert_eq!(set_typec_prefer_sink(&root, false), 2);
        assert_eq!(fs::read_to_string(p0.join("preferred_role")).unwrap(), "none");
        assert_eq!(fs::read_to_string(p1.join("preferred_role")).unwrap(), "none");
        assert_eq!(fs::read_to_string(p2.join("preferred_role")).unwrap(), "source\n");

        // Negative: nonexistent root returns 0 & unsupported status
        assert_eq!(prefer_typec_sink(&root.join("missing")), 0);
        assert!(!read_typec_status(&root.join("missing")).supported);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn low_battery_guard_state_machine_positive_and_negative() {
        let mut g = LowBatteryGuard::new();

        // Healthy battery -> no action
        assert_eq!(g.evaluate(Some(50), false, true), LowBatteryAction::None);

        // Hits 10% unplugged -> one-shot warning; 9% does not spam
        assert_eq!(g.evaluate(Some(10), false, true), LowBatteryAction::Warn(10));
        assert_eq!(g.evaluate(Some(9), false, true), LowBatteryAction::None);

        // Single transient 3% dip followed by bounce to 8% MUST NOT shut down
        assert_eq!(g.evaluate(Some(3), false, true), LowBatteryAction::None);
        assert_eq!(g.evaluate(Some(8), false, true), LowBatteryAction::None);

        // Two consecutive <=3% readings while unplugged trigger clean Shutdown
        assert_eq!(g.evaluate(Some(3), false, true), LowBatteryAction::None);
        assert_eq!(g.evaluate(Some(2), false, true), LowBatteryAction::Shutdown(2));

        // Plugging in charger resets streak and warning immediately
        assert_eq!(g.evaluate(Some(2), true, true), LowBatteryAction::None);
        assert_eq!(g.evaluate(Some(3), false, true), LowBatteryAction::Warn(3));

        // Guard disabled (`enabled=false`) never triggers Shutdown even on consecutive <=3%
        let mut disabled = LowBatteryGuard::new();
        assert_eq!(disabled.evaluate(Some(2), false, false), LowBatteryAction::Warn(2));
        assert_eq!(disabled.evaluate(Some(1), false, false), LowBatteryAction::None);
        assert_eq!(disabled.evaluate(Some(1), false, false), LowBatteryAction::None);

        // Negative: missing fuel gauge (`None`) never warns or shuts down
        assert_eq!(g.evaluate(None, false, true), LowBatteryAction::None);
    }

    #[test]
    fn settings_save_power_updates_toml_and_backlight_end_to_end() {
        let root = mk_tmp("rpc");
        let home = root.join("home");
        let bl = root.join("backlight");
        let tc = root.join("typec");
        let ps = root.join("power_supply");
        fs::create_dir_all(bl.join("panel0-backlight")).unwrap();
        fs::write(bl.join("panel0-backlight/max_brightness"), "1000\n").unwrap();
        fs::write(bl.join("panel0-backlight/brightness"), "600\n").unwrap();
        fs::create_dir_all(tc.join("port0")).unwrap();
        fs::write(tc.join("port0/port_type"), "[dual] source sink\n").unwrap();
        fs::write(tc.join("port0/power_role"), "source [sink]\n").unwrap();
        fs::write(tc.join("port0/preferred_role"), "none\n").unwrap();
        fs::create_dir_all(ps.join("battery")).unwrap();
        fs::write(ps.join("battery/type"), "Battery\n").unwrap();
        fs::write(ps.join("battery/capacity"), "82\n").unwrap();
        fs::write(ps.join("battery/status"), "Discharging\n").unwrap();

        let out = settings_save_power_with_roots(
            &home,
            &bl,
            &tc,
            &ps,
            None,
            Some(45),
            Some(300),
            Some(true),
            Some(true),
        )
        .unwrap();
        assert_eq!(out["ok"], json!(true));
        assert_eq!(out["brightness_pct"], json!(45));
        assert_eq!(out["idle_blank_secs"], json!(300));
        assert_eq!(out["backlight_supported"], json!(true));
        assert_eq!(out["battery_pct"], json!(82));
        assert_eq!(out["charging"], json!(false));
        assert_eq!(
            fs::read_to_string(bl.join("panel0-backlight/brightness"))
                .unwrap()
                .trim(),
            "450"
        );
        assert_eq!(fs::read_to_string(tc.join("port0/preferred_role")).unwrap(), "sink");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn game_perf_guard_boosts_gpu_and_big_cores_and_restores_exact_baseline_on_exit() {
        let root = mk_tmp("gameperf");
        let kgsl = root.join("kgsl");
        let devfreq = root.join("devfreq");
        let cpu = root.join("cpu");
        let proc_dir = root.join("proc");

        // Simulate Adreno KGSL sysfs (e.g. Pixel 5 / Mi 8 / OP6)
        let k3d = kgsl.join("kgsl-3d0");
        fs::create_dir_all(k3d.join("devfreq")).unwrap();
        fs::write(k3d.join("min_pwrlevel"), "3\n").unwrap();
        fs::write(
            k3d.join("gpu_available_frequencies"),
            "625000000 545000000 490000000 275000000 \n",
        )
        .unwrap();
        fs::write(k3d.join("devfreq/min_freq"), "275000000\n").unwrap();

        // Simulate 1+1+6 tri-cluster CPU sysfs: cpu0..5 @ 1.80GHz, cpu6 @ 2.21GHz, cpu7 @ 2.40GHz
        for id in 0..8u32 {
            let cf = cpu.join(format!("cpu{id}/cpufreq"));
            fs::create_dir_all(&cf).unwrap();
            let (min_f, max_f) = match id {
                0..=5 => ("300000\n", "1804800\n"),
                6 => ("652800\n", "2208000\n"),
                _ => ("844800\n", "2400000\n"),
            };
            fs::write(cf.join("cpuinfo_max_freq"), max_f).unwrap();
            fs::write(cf.join("scaling_min_freq"), min_f).unwrap();
        }

        let (all_cores, big_cores) = discover_big_cores(&cpu);
        assert_eq!(all_cores, vec![0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(big_cores, vec![6, 7]);
        assert_eq!(discover_prime_cores(&cpu), vec![7]);

        let mut guard = GamePerfGuard::new();
        // Negative: syncing false while inactive touches nothing
        guard.sync_with_roots(false, &kgsl, &devfreq, &cpu, &proc_dir);
        assert!(!guard.is_active());
        assert_eq!(fs::read_to_string(k3d.join("min_pwrlevel")).unwrap().trim(), "3");

        // Positive: entering fullscreen game boosts KGSL + big cores while leaving little cores at 300MHz
        guard.sync_with_roots(true, &kgsl, &devfreq, &cpu, &proc_dir);
        assert!(guard.is_active());
        assert_eq!(fs::read_to_string(k3d.join("min_pwrlevel")).unwrap().trim(), "0");
        assert_eq!(
            fs::read_to_string(k3d.join("devfreq/min_freq")).unwrap().trim(),
            "625000000"
        );
        assert_eq!(
            fs::read_to_string(cpu.join("cpu0/cpufreq/scaling_min_freq"))
                .unwrap()
                .trim(),
            "300000"
        );
        assert_eq!(
            fs::read_to_string(cpu.join("cpu6/cpufreq/scaling_min_freq"))
                .unwrap()
                .trim(),
            "2208000"
        );
        assert_eq!(
            fs::read_to_string(cpu.join("cpu7/cpufreq/scaling_min_freq"))
                .unwrap()
                .trim(),
            "2400000"
        );

        // Positive: exiting game to Home / blanking screen restores 100% of original stock baselines
        guard.sync_with_roots(false, &kgsl, &devfreq, &cpu, &proc_dir);
        assert!(!guard.is_active());
        assert_eq!(fs::read_to_string(k3d.join("min_pwrlevel")).unwrap().trim(), "3");
        assert_eq!(
            fs::read_to_string(k3d.join("devfreq/min_freq")).unwrap().trim(),
            "275000000"
        );
        assert_eq!(
            fs::read_to_string(cpu.join("cpu6/cpufreq/scaling_min_freq"))
                .unwrap()
                .trim(),
            "652800"
        );
        assert_eq!(
            fs::read_to_string(cpu.join("cpu7/cpufreq/scaling_min_freq"))
                .unwrap()
                .trim(),
            "844800"
        );

        let _ = fs::remove_dir_all(&root);
    }
}
