//! Phone Shell runtime configuration (`/home/ui/theme.toml`), palette resolution,
//! network health helper, live voice state model, and device telemetry sampling.

use std::fs;
use std::path::{Path, PathBuf};

use crate::gfx::blend_rgb;

pub const WARN_NET_PATH: &str = "/run/aginx-warn/net";

/// D14/D18 hardware gate: Phone Shell only runs when `hwd` reports `ShellMode::Phone`.
pub fn should_start_phone_shell(dev: &hwd::Device) -> bool {
    dev.capabilities().shell_mode == hwd::ShellMode::Phone
}

/// Resolve `/home` root for Phone Shell (`AGINX_HOME` > `BAIZE_HOME` > `/home`).
pub fn resolve_home_dir() -> PathBuf {
    baize_common::home_dir()
}

/// Read the active network warning written by `net-watch` (`/run/aginx-warn/net`), if any.
pub fn read_net_warning(path: &Path) -> Option<String> {
    let raw = fs::read_to_string(path).ok()?;
    let line = raw.lines().next().unwrap_or("").trim();
    if line.is_empty() {
        None
    } else {
        Some(line.to_string())
    }
}

/// Real-time network health: boot `internet ok` AND no active `net-watch` warning file.
pub fn live_net_ok(boot_state_ok: bool, warn_net_path: &Path) -> bool {
    boot_state_ok && read_net_warning(warn_net_path).is_none()
}

/// Live hands-free voice wake state written by `aginx-voice` to `/run/aginx-voice/state`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceLiveStatus {
    pub mode: String,
    pub state: String,
    pub wake_word: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct ThemeConfig {
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default = "default_accent")]
    pub accent: String,
    #[serde(default)]
    pub accent2: String,
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default = "default_persona")]
    pub persona_label: String,
    /// Optional global typography multiplier (`0.8..=1.65`, default `1.0`).
    #[serde(default)]
    pub font_scale: Option<f32>,
}

fn default_mode() -> String {
    "dark".to_string()
}
fn default_accent() -> String {
    "#22d3ee".to_string()
}
fn default_title() -> String {
    "baize · 白泽".to_string()
}
fn default_persona() -> String {
    "白泽".to_string()
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            accent: default_accent(),
            accent2: String::new(),
            title: default_title(),
            persona_label: default_persona(),
            font_scale: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: u32,
    pub card_top: u32,
    pub pill_top: u32,
    pub pill_bot: u32,
    pub border_lo: u32,
    pub ink: u32,
    pub dim: u32,
    pub accent: u32,
}

#[derive(Debug, Clone, Default)]
pub struct PhoneUiConfig {
    pub theme: ThemeConfig,
    pub fell_back: bool,
}

impl PhoneUiConfig {
    pub fn load(home_dir: &Path) -> Self {
        let mut cfg = Self::default();
        let theme_path = home_dir.join("ui/theme.toml");
        if theme_path.exists() {
            match fs::read_to_string(&theme_path)
                .ok()
                .and_then(|s| toml::from_str::<ThemeConfig>(&s).ok())
            {
                Some(t) => cfg.theme = t,
                None => cfg.fell_back = true,
            }
        }
        cfg
    }

    pub fn effective_font_scale(&self) -> f32 {
        self.theme
            .font_scale
            .filter(|v| v.is_finite())
            .unwrap_or(1.0)
            .clamp(0.8, 1.65)
    }

    pub fn palette(&self) -> Palette {
        let accent = parse_hex_rgb(&self.theme.accent).unwrap_or(0x0022_D3EE);
        if self.theme.mode.eq_ignore_ascii_case("light") {
            Palette {
                bg: 0x00F1_F5F9,
                card_top: 0x00FF_FFFF,
                pill_top: 0x00FF_FFFF,
                pill_bot: 0x00E2_E8F0,
                border_lo: 0x00CB_D5E1,
                ink: 0x000F_172A,
                dim: 0x0064_748B,
                accent,
            }
        } else {
            Palette {
                bg: 0x000A_2138,
                card_top: 0x0013_1B27,
                pill_top: 0x0017_202E,
                pill_bot: 0x000D_131D,
                border_lo: blend_rgb(0x0018_212F, accent, 45),
                ink: 0x00F8_FAFC,
                dim: 0x007C_8CA3,
                accent,
            }
        }
    }
}

pub fn parse_hex_rgb(raw: &str) -> Option<u32> {
    let hex = raw.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

/// Live device telemetry pushed to Web Desktop (`window.baize.sys()`), cached to avoid per-frame I/O.
#[derive(Debug, Clone)]
pub struct DeviceTelemetry {
    pub battery_pct: Option<u8>,
    pub charging: bool,
    pub knowledge_count: usize,
    pub today_turns: usize,
    pub model_tag: String,
    pub uptime_label: String,
}

impl Default for DeviceTelemetry {
    fn default() -> Self {
        Self {
            battery_pct: None,
            charging: false,
            knowledge_count: 0,
            today_turns: 0,
            model_tag: "OPUS".to_string(),
            uptime_label: "在线".to_string(),
        }
    }
}

impl DeviceTelemetry {
    pub fn sample(home_dir: &Path) -> Self {
        let mut t = Self::default();
        if let Some(m) = read_active_model_label() {
            t.model_tag = m;
        }
        let configured_ps = hwd::from_path(&hwd::default_path())
            .ok()
            .map(|d| d.paths.power_supply.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let (bat_pct, charging) =
            sample_battery_from(Path::new("/sys/class/power_supply"), configured_ps.as_deref());
        t.battery_pct = bat_pct;
        t.charging = charging;
        if let Ok(up) = fs::read_to_string("/proc/uptime")
            && let Some(secs) = up
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<f64>().ok())
        {
            let mins = (secs as u64) / 60;
            if mins >= 60 {
                t.uptime_label = format!("在线 {}h{}m", mins / 60, mins % 60);
            } else {
                t.uptime_label = format!("在线 {}m", mins.max(1));
            }
        }
        let kdir = home_dir.join("knowledge");
        if let Ok(rd) = fs::read_dir(&kdir) {
            t.knowledge_count = rd
                .flatten()
                .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("md"))
                .count();
        }
        let qpath = home_dir.join("sessions/quality.jsonl");
        if let Ok(raw) = fs::read_to_string(&qpath) {
            t.today_turns = raw.lines().filter(|l| !l.trim().is_empty()).count();
        }
        t
    }
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn read_capacity_u8(dir: &Path) -> Option<u8> {
    read_trimmed(&dir.join("capacity"))?
        .parse::<u8>()
        .ok()
        .map(|v| v.min(100))
}

fn is_system_battery_dir(dir: &Path) -> bool {
    let Some(ty) = read_trimmed(&dir.join("type")) else {
        return false;
    };
    if !ty.eq_ignore_ascii_case("battery") {
        return false;
    }
    if let Some(pres) = read_trimmed(&dir.join("present"))
        && pres == "0"
    {
        return false;
    }
    if let Some(scope) = read_trimmed(&dir.join("scope"))
        && scope.eq_ignore_ascii_case("device")
    {
        return false;
    }
    read_capacity_u8(dir).is_some()
}

fn resolve_battery_dir(sys_root: &Path, configured: Option<&Path>) -> Option<PathBuf> {
    // 1. Honor device.toml [paths].power_supply when present and readable.
    if let Some(cfg) = configured
        && read_capacity_u8(cfg).is_some()
    {
        return Some(cfg.to_path_buf());
    }
    // 2. Auto-discover any present system Battery node under /sys/class/power_supply/
    //    (handles mainline fuel gauges like bq27411-0, qcom-battery, max17042, rk817-battery).
    if let Ok(rd) = fs::read_dir(sys_root) {
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        // Prefer canonical "battery" if it's a valid Battery node, otherwise first sorted match.
        if let Some(canon) = entries.iter().find(|p| {
            p.file_name().and_then(|n| n.to_str()) == Some("battery") && is_system_battery_dir(p)
        }) {
            return Some(canon.clone());
        }
        if let Some(found) = entries.into_iter().find(|p| is_system_battery_dir(p)) {
            return Some(found);
        }
    }
    // 3. Legacy direct fallback when type file is absent.
    let legacy = sys_root.join("battery");
    if read_capacity_u8(&legacy).is_some() {
        return Some(legacy);
    }
    None
}

fn charger_summary(sys_root: &Path) -> (bool, bool) {
    let Ok(rd) = fs::read_dir(sys_root) else {
        return (false, false);
    };
    let mut has_any_charger = false;
    let mut any_online = false;
    for ent in rd.flatten() {
        let p = ent.path();
        let Some(ty) = read_trimmed(&p.join("type")) else {
            continue;
        };
        if !(ty.eq_ignore_ascii_case("usb")
            || ty.eq_ignore_ascii_case("mains")
            || ty.eq_ignore_ascii_case("wireless"))
        {
            continue;
        }
        has_any_charger = true;
        let online = read_trimmed(&p.join("online")).as_deref() == Some("1");
        if online {
            any_online = true;
        }
        let chg_status = read_trimmed(&p.join("status"))
            .map(|s| s.eq_ignore_ascii_case("charging") || s.eq_ignore_ascii_case("full"))
            .unwrap_or(false);
        if online && chg_status {
            return (true, true);
        }
    }
    (has_any_charger, any_online)
}

/// Read battery percentage (`0..=100`) and charging flag from sysfs `power_supply`.
/// Honors `device.toml` `[paths].power_supply` first, then auto-discovers mainline battery nodes.
/// External USB/Mains/Wireless chargers reporting `online=1` and `status=Charging` also count as
/// charging so 500mA USB load spikes (where a fuel gauge briefly sees net discharge) do not flicker
/// the indicator back to "电池供电". Conversely, if external charger nodes exist and ALL report
/// `online=0` while `current_now < -50mA` (e.g., mainline `qcom-battery` false "Charging" quirk
/// during reverse Type-C sourcing), report not-charging accurately.
pub fn sample_battery_from(sys_root: &Path, configured: Option<&Path>) -> (Option<u8>, bool) {
    let Some(bat_dir) = resolve_battery_dir(sys_root, configured) else {
        return (None, false);
    };
    let pct = read_capacity_u8(&bat_dir);
    let mut bat_charging = read_trimmed(&bat_dir.join("status"))
        .map(|s| s.eq_ignore_ascii_case("charging") || s.eq_ignore_ascii_case("full"))
        .unwrap_or(false);
    let (has_chargers, any_online) = charger_summary(sys_root);
    if has_chargers && !any_online && bat_charging {
        if let Some(ua) = read_trimmed(&bat_dir.join("current_now")).and_then(|s| s.parse::<i64>().ok())
            && ua < -50_000
        {
            bat_charging = false;
        }
    }
    let charging = bat_charging || any_online;
    (pct, charging)
}

fn read_active_model_label() -> Option<String> {
    crate::settings_host::active_model_badge()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_ps(root: &Path, name: &str, files: &[(&str, &str)]) -> PathBuf {
        let d = root.join(name);
        fs::create_dir_all(&d).unwrap();
        for (k, v) in files {
            fs::write(d.join(k), v).unwrap();
        }
        d
    }

    #[test]
    fn battery_sampling_reads_configured_mainline_gauge_and_autodiscovers_when_stale() {
        let root = std::env::temp_dir().join(format!("baize-term-ps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        // OnePlus 6 layout: bq27411-0 (Battery) + pmi8998-charger (USB), no /battery dir
        let bq = mk_ps(
            &root,
            "bq27411-0",
            &[
                ("type", "Battery\n"),
                ("present", "1\n"),
                ("capacity", "89\n"),
                ("status", "Charging\n"),
            ],
        );
        mk_ps(
            &root,
            "pmi8998-charger",
            &[
                ("type", "USB\n"),
                ("online", "1\n"),
                ("status", "Charging\n"),
            ],
        );
        // Peripheral Bluetooth device battery must be ignored in favor of main battery
        mk_ps(
            &root,
            "aaa-bt-headset",
            &[
                ("type", "Battery\n"),
                ("scope", "Device\n"),
                ("capacity", "12\n"),
                ("status", "Discharging\n"),
            ],
        );

        // Positive 1: explicit device.toml [paths].power_supply works directly
        assert_eq!(sample_battery_from(&root, Some(&bq)), (Some(89), true));

        // Positive 2: stale/missing configured path falls back to auto-discovering bq27411-0
        // and skips scope=Device peripheral batteries
        let missing = root.join("battery");
        assert_eq!(sample_battery_from(&root, Some(&missing)), (Some(89), true));

        // Positive 3: 500mA USB load spike (gauge briefly Discharging while USB charger online+Charging)
        // must stay charging=true (no UI flicker)
        fs::write(bq.join("status"), "Discharging\n").unwrap();
        assert_eq!(sample_battery_from(&root, Some(&bq)), (Some(89), true));

        // Positive 4: truly unplugged (USB charger online=0, gauge Discharging) -> charging=false
        fs::write(root.join("pmi8998-charger/online"), "0\n").unwrap();
        assert_eq!(sample_battery_from(&root, Some(&bq)), (Some(89), false));

        // Positive 5: charger plugged back in while gauge Unknown -> charging=true
        fs::write(root.join("pmi8998-charger/online"), "1\n").unwrap();
        fs::write(bq.join("status"), "Unknown\n").unwrap();
        assert_eq!(sample_battery_from(&root, Some(&bq)), (Some(89), true));

        // Positive 6: mainline qcom-battery false-"Charging" quirk during reverse Type-C sourcing
        // (battery reports Charging, but ALL external chargers online=0 and current_now = -907mA)
        // must report charging=false, while online=1 stays charging=true.
        fs::write(root.join("pmi8998-charger/online"), "0\n").unwrap();
        fs::write(bq.join("status"), "Charging\n").unwrap();
        fs::write(bq.join("current_now"), "-907000\n").unwrap();
        assert_eq!(sample_battery_from(&root, Some(&bq)), (Some(89), false));
        fs::write(root.join("pmi8998-charger/online"), "1\n").unwrap();
        assert_eq!(sample_battery_from(&root, Some(&bq)), (Some(89), true));

        // Negative: DC-only board with only USB/Mains supplies returns (None, false)
        let dc_root = root.join("dc-only");
        mk_ps(
            &dc_root,
            "pmi8998-charger",
            &[("type", "USB\n"), ("online", "1\n"), ("status", "Charging\n")],
        );
        assert_eq!(sample_battery_from(&dc_root, None), (None, false));

        let _ = fs::remove_dir_all(&root);
    }
}
