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
        if let Ok(m) = std::env::var("AGINXBRAIN_MODEL") {
            let trimmed = m.trim();
            if !trimmed.is_empty() {
                t.model_tag = trimmed.to_ascii_uppercase();
            }
        }
        if let Ok(cap) = fs::read_to_string("/sys/class/power_supply/battery/capacity")
            && let Ok(v) = cap.trim().parse::<u8>()
        {
            t.battery_pct = Some(v.min(100));
        }
        if let Ok(st) = fs::read_to_string("/sys/class/power_supply/battery/status") {
            let s = st.trim();
            t.charging = s.eq_ignore_ascii_case("charging") || s.eq_ignore_ascii_case("full");
        }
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
