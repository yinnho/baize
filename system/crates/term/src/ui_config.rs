//! Declarative Phone Shell UI configuration (`/home/ui/{theme,actions,widgets,layout}.toml`),
//! color palette resolution, network status helper, and device telemetry sampling.
//!
//! Shared across `diting_host`, `diting_ipc`, `diting_rpc`, `ime_ui`, `tui_render`, and `phone_ui`
//! so none of the modern `diting`/IME subsystems need to depend on the Safe Shell renderer.

use std::fs;
use std::path::{Path, PathBuf};

use baize_common::extract_html_title;
use serde::{Deserialize, Serialize};
use serde_json::Value;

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

// ============================================================================
// Declarative `/home/ui/` Config Schema (theme + actions + widgets + layout)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeConfig {
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default = "default_accent")]
    pub accent: String,
    #[serde(default)]
    pub accent2: String,
    #[serde(default = "default_style")]
    pub style: String,
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default = "default_greeting")]
    pub greeting: String,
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
fn default_style() -> String {
    "aurora".to_string()
}
fn default_title() -> String {
    "baize · 白泽".to_string()
}
fn default_greeting() -> String {
    "随时待命，说出或点选指令".to_string()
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
            style: default_style(),
            title: default_title(),
            greeting: default_greeting(),
            persona_label: default_persona(),
            font_scale: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuickAction {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub prompt: String,
    /// Optional `diting` web mini-app id under `/home/ui/apps/<app>/index.html` (e.g. `"sudoku"`).
    #[serde(default)]
    pub app: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct ActionsFile {
    #[serde(default)]
    action: Vec<QuickAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WidgetCard {
    #[serde(default)]
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub badge: String,
    #[serde(default)]
    pub action_prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MetricSpec {
    /// "battery" | "memory" | "turns" | "uptime" | "model" | "net" | "custom"
    pub source: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub sub: String,
    #[serde(default)]
    pub bar: bool,
    #[serde(default)]
    pub pct: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LayoutBlock {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub variant: String,
    #[serde(default)]
    pub size: String,
    #[serde(default)]
    pub ring: String,
    #[serde(default)]
    pub cols: Option<usize>,
    #[serde(default)]
    pub flex: Option<u32>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub subtext: String,
    #[serde(default)]
    pub show_greeting: Option<bool>,
    #[serde(default)]
    pub max_messages: Option<usize>,
    #[serde(default)]
    pub items: Vec<MetricSpec>,
}

impl LayoutBlock {
    pub fn simple(kind: &str) -> Self {
        Self {
            kind: kind.to_string(),
            variant: String::new(),
            size: String::new(),
            ring: String::new(),
            cols: None,
            flex: None,
            title: String::new(),
            text: String::new(),
            subtext: String::new(),
            show_greeting: None,
            max_messages: None,
            items: Vec::new(),
        }
    }
}

pub const VALID_BLOCK_TYPES: &[&str] = &[
    "status_bar",
    "clock_hero",
    "beast_orb",
    "metric_row",
    "chat_feed",
    "widgets",
    "quote",
    "action_grid",
    "voice_bar",
    "spacer",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LayoutConfig {
    /// Optional visual style override: "aurora" | "cyber" | "zen"
    #[serde(default)]
    pub style: String,
    /// Optional global typography scale override (`0.8..=1.65`, overrides `theme.font_scale`).
    #[serde(default)]
    pub font_scale: Option<f32>,
    #[serde(default, rename = "block")]
    pub blocks: Vec<LayoutBlock>,
}

impl Default for LayoutConfig {
    /// Built-in default OLED Aurora Bento companion layout.
    fn default() -> Self {
        let mut status = LayoutBlock::simple("status_bar");
        status.variant = "pill".into();

        let mut beast = LayoutBlock::simple("beast_orb");
        beast.size = "md".into();
        beast.ring = "orbit".into();
        beast.show_greeting = Some(true);

        let mut metrics = LayoutBlock::simple("metric_row");
        metrics.cols = Some(2);
        metrics.items = vec![
            MetricSpec {
                source: "battery".into(),
                label: "系统脉搏".into(),
                value: String::new(),
                sub: String::new(),
                bar: true,
                pct: None,
            },
            MetricSpec {
                source: "memory".into(),
                label: "白泽记忆".into(),
                value: String::new(),
                sub: String::new(),
                bar: true,
                pct: None,
            },
        ];

        let mut widgets = LayoutBlock::simple("widgets");
        widgets.cols = Some(1);
        widgets.flex = Some(1);

        let mut actions = LayoutBlock::simple("action_grid");
        actions.cols = Some(3);
        actions.size = "normal".into();

        let mut voice = LayoutBlock::simple("voice_bar");
        voice.variant = "bar".into();

        Self {
            style: String::new(),
            font_scale: None,
            blocks: vec![status, beast, metrics, widgets, actions, voice],
        }
    }
}

impl LayoutConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.blocks.is_empty() {
            return Err("layout.toml must declare at least one [[block]]".into());
        }
        for (i, b) in self.blocks.iter().enumerate() {
            if !VALID_BLOCK_TYPES.contains(&b.kind.as_str()) {
                return Err(format!(
                    "block[{i}] has unknown type '{}'; valid: {}",
                    b.kind,
                    VALID_BLOCK_TYPES.join(", ")
                ));
            }
        }
        Ok(())
    }

    pub fn has_chat_feed(&self) -> bool {
        self.blocks.iter().any(|b| b.kind == "chat_feed")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualStyle {
    Aurora,
    Cyber,
    Zen,
}

impl VisualStyle {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "cyber" | "terminal" | "hud" => Self::Cyber,
            "zen" | "minimal" | "calm" => Self::Zen,
            _ => Self::Aurora,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PhoneUiConfig {
    pub theme: ThemeConfig,
    pub layout: LayoutConfig,
    pub actions: Vec<QuickAction>,
    pub widgets: Vec<WidgetCard>,
    pub fell_back: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub style: VisualStyle,
    pub bg: u32,
    pub card_top: u32,
    pub card_bot: u32,
    pub pill_top: u32,
    pub pill_bot: u32,
    pub border_hi: u32,
    pub border_lo: u32,
    pub ink: u32,
    pub ink_sub: u32,
    pub dim: u32,
    pub accent: u32,
    pub accent2: u32,
    pub warn: u32,
    pub listen: u32,
    pub card_radius_px: usize,
    pub is_light: bool,
}

fn companion_accent(primary: u32) -> u32 {
    let r = ((primary >> 16) & 0xFF) as i32;
    let g = ((primary >> 8) & 0xFF) as i32;
    let b = (primary & 0xFF) as i32;
    if g > r + 40 && g >= b {
        0x000E_A5E9
    } else if b > r + 40 {
        0x0081_8CF8
    } else if r > b + 40 && g > 100 {
        0x00F4_3F5E
    } else {
        0x0022_D3EE
    }
}

impl PhoneUiConfig {
    pub fn load(home_dir: &Path) -> Self {
        let ui_dir = home_dir.join("ui");
        let mut cfg = Self {
            theme: ThemeConfig::default(),
            layout: LayoutConfig::default(),
            actions: vec![
                QuickAction {
                    key: "brief".into(),
                    label: "读晨报".into(),
                    prompt: "给我一份极简晨报摘要".into(),
                    app: String::new(),
                },
                QuickAction {
                    key: "status".into(),
                    label: "看状态".into(),
                    prompt: "简短汇报一下当前白泽状态和今天记忆库里最近的要点".into(),
                    app: String::new(),
                },
                QuickAction {
                    key: "skin".into(),
                    label: "换极光".into(),
                    prompt: "请用 ui_write 切换 /home/ui/theme.toml 或 layout.toml 风格，然后简短回复".into(),
                    app: String::new(),
                },
            ],
            widgets: Vec::new(),
            fell_back: false,
            warnings: Vec::new(),
        };

        let theme_path = ui_dir.join("theme.toml");
        if theme_path.exists() {
            match fs::read_to_string(&theme_path)
                .ok()
                .and_then(|s| toml::from_str::<ThemeConfig>(&s).ok())
            {
                Some(t) => cfg.theme = t,
                None => {
                    cfg.fell_back = true;
                    cfg.warnings.push("theme.toml 异常，已回落安全壳".into());
                }
            }
        }

        let layout_path = ui_dir.join("layout.toml");
        if layout_path.exists() {
            match fs::read_to_string(&layout_path)
                .ok()
                .and_then(|s| toml::from_str::<LayoutConfig>(&s).ok())
            {
                Some(l) if l.validate().is_ok() => cfg.layout = l,
                _ => {
                    cfg.fell_back = true;
                    cfg.warnings.push("layout.toml 异常，已回落默认布局".into());
                }
            }
        }

        let actions_path = ui_dir.join("actions.toml");
        if actions_path.exists() {
            match fs::read_to_string(&actions_path)
                .ok()
                .and_then(|s| toml::from_str::<ActionsFile>(&s).ok())
            {
                Some(a) if !a.action.is_empty() => cfg.actions = a.action,
                Some(_) => {}
                None => {
                    cfg.fell_back = true;
                    cfg.warnings.push("actions.toml 异常，已跳过快捷按钮".into());
                }
            }
        }

        // Auto-discover generated mini-apps under `/home/ui/apps/<id>/index.html`
        // (newest first) so newly created games/tools are ALWAYS visible on screen
        // even if `actions.toml` was not manually updated.
        let apps_dir = ui_dir.join("apps");
        if apps_dir.is_dir() {
            if let Ok(rd) = fs::read_dir(&apps_dir) {
                let mut found: Vec<(std::time::SystemTime, String, PathBuf)> = Vec::new();
                for entry in rd.flatten() {
                    let p = entry.path();
                    if !p.is_dir() {
                        continue;
                    }
                    let Some(id) = p.file_name().and_then(|s| s.to_str()).map(str::to_string) else {
                        continue;
                    };
                    if id.is_empty() || id.starts_with('.') || id.contains("..") {
                        continue;
                    }
                    let index = p.join("index.html");
                    if !index.is_file() {
                        continue;
                    }
                    let mtime = fs::metadata(&index)
                        .and_then(|m| m.modified())
                        .unwrap_or(std::time::UNIX_EPOCH);
                    found.push((mtime, id, index));
                }
                found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                for (_, id, index) in found {
                    if cfg.actions.iter().any(|a| a.app == id) {
                        continue;
                    }
                    let label = extract_html_title(&index).unwrap_or_else(|| id.clone());
                    cfg.actions.push(QuickAction {
                        key: format!("app-{id}"),
                        label,
                        prompt: String::new(),
                        app: id,
                    });
                }
            }
        }

        let widgets_dir = ui_dir.join("widgets");
        if widgets_dir.is_dir() {
            if let Ok(rd) = fs::read_dir(&widgets_dir) {
                let mut paths: Vec<_> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("toml"))
                    .collect();
                paths.sort();
                for p in paths {
                    let stem = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("widget")
                        .to_string();
                    match fs::read_to_string(&p)
                        .ok()
                        .and_then(|s| toml::from_str::<WidgetCard>(&s).ok())
                    {
                        Some(mut w) => {
                            if w.id.is_empty() {
                                w.id = stem;
                            }
                            cfg.widgets.push(w);
                        }
                        None => {
                            cfg.fell_back = true;
                            cfg.warnings.push(format!("widgets/{stem}.toml 异常，已忽略"));
                        }
                    }
                }
            }
        }
        cfg
    }

    pub fn effective_style(&self) -> VisualStyle {
        if !self.layout.style.trim().is_empty() {
            VisualStyle::parse(&self.layout.style)
        } else {
            VisualStyle::parse(&self.theme.style)
        }
    }

    pub fn effective_font_scale(&self) -> f32 {
        self.layout
            .font_scale
            .or(self.theme.font_scale)
            .filter(|v| v.is_finite())
            .unwrap_or(1.0)
            .clamp(0.8, 1.65)
    }

    pub fn palette(&self) -> Palette {
        let style = self.effective_style();
        let accent = parse_hex_rgb(&self.theme.accent).unwrap_or(match style {
            VisualStyle::Cyber => 0x0000_F5D4,
            VisualStyle::Zen => 0x00F5_9E0B,
            VisualStyle::Aurora => 0x0022_D3EE,
        });
        let accent2 = parse_hex_rgb(&self.theme.accent2).unwrap_or_else(|| companion_accent(accent));
        let card_radius_px = match style {
            VisualStyle::Cyber => 12,
            VisualStyle::Zen => 28,
            VisualStyle::Aurora => 30,
        };
        if self.theme.mode.eq_ignore_ascii_case("light") {
            Palette {
                style,
                bg: 0x00F1_F5F9,
                card_top: 0x00FF_FFFF,
                card_bot: 0x00E8_EFF6,
                pill_top: 0x00FF_FFFF,
                pill_bot: 0x00E2_E8F0,
                border_hi: 0x00FF_FFFF,
                border_lo: 0x00CB_D5E1,
                ink: 0x000F_172A,
                ink_sub: 0x0033_4155,
                dim: 0x0064_748B,
                accent,
                accent2,
                warn: 0x00D9_7706,
                listen: 0x00EA_580C,
                card_radius_px,
                is_light: true,
            }
        } else {
            match style {
                VisualStyle::Cyber => Palette {
                    style,
                    bg: 0x0002_0507,
                    card_top: 0x0009_141C,
                    card_bot: 0x0005_0B10,
                    pill_top: 0x000D_1C26,
                    pill_bot: 0x0007_1016,
                    border_hi: blend_rgb(0x001E_3A4C, accent, 145),
                    border_lo: blend_rgb(0x000E_1F2B, accent, 45),
                    ink: 0x00EC_FEFF,
                    ink_sub: 0x00A5_F3FC,
                    dim: 0x005B_7B8C,
                    accent,
                    accent2,
                    warn: 0x00F5_9E0B,
                    listen: 0x00F9_7316,
                    card_radius_px,
                    is_light: false,
                },
                VisualStyle::Zen => Palette {
                    style,
                    bg: 0x0007_0605,
                    card_top: 0x0015_1310,
                    card_bot: 0x000E_0D0B,
                    pill_top: 0x001A_1714,
                    pill_bot: 0x0012_100D,
                    border_hi: blend_rgb(0x002E_2924, accent, 50),
                    border_lo: 0x001E_1B17,
                    ink: 0x00FA_F7F2,
                    ink_sub: 0x00D6_CEC4,
                    dim: 0x008A_8176,
                    accent,
                    accent2,
                    warn: 0x00F5_9E0B,
                    listen: 0x00F9_7316,
                    card_radius_px,
                    is_light: false,
                },
                VisualStyle::Aurora => Palette {
                    style,
                    bg: 0x0002_0407,
                    card_top: 0x0013_1B27,
                    card_bot: 0x000A_0F17,
                    pill_top: 0x0017_202E,
                    pill_bot: 0x000D_131D,
                    border_hi: blend_rgb(0x002E_3C50, accent, 55),
                    border_lo: 0x0018_212F,
                    ink: 0x00F8_FAFC,
                    ink_sub: 0x00CB_D5E1,
                    dim: 0x007C_8CA3,
                    accent,
                    accent2,
                    warn: 0x00F5_9E0B,
                    listen: 0x00F9_7316,
                    card_radius_px,
                    is_light: false,
                },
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

/// Live chat message shown inside declarative `chat_feed` blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub is_user: bool,
    pub text: String,
}

/// Read recent user/assistant messages from `/home/sessions/system/phone/log.jsonl`.
pub fn load_recent_chat_history(home_dir: &Path, limit: usize) -> Vec<ChatMessage> {
    let path = home_dir.join("sessions/system/phone/log.jsonl");
    let Ok(raw) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in raw.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let role = v.get("role").and_then(|r| r.as_str()).unwrap_or("");
        let content = v
            .get("content")
            .and_then(|c| c.as_str())
            .unwrap_or("")
            .trim();
        if content.is_empty() {
            continue;
        }
        if role == "user" {
            out.push(ChatMessage {
                is_user: true,
                text: content.to_string(),
            });
        } else if role == "assistant" {
            out.push(ChatMessage {
                is_user: false,
                text: content.to_string(),
            });
        }
    }
    if out.len() > limit {
        out.drain(0..(out.len() - limit));
    }
    out
}

/// Live telemetry shown in Top HUD & declarative `metric_row` blocks (cached, zero per-frame I/O).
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
        if let Ok(cap) = fs::read_to_string("/sys/class/power_supply/battery/capacity") {
            if let Ok(v) = cap.trim().parse::<u8>() {
                t.battery_pct = Some(v.min(100));
            }
        }
        if let Ok(st) = fs::read_to_string("/sys/class/power_supply/battery/status") {
            let s = st.trim();
            t.charging = s.eq_ignore_ascii_case("charging") || s.eq_ignore_ascii_case("full");
        }
        if let Ok(up) = fs::read_to_string("/proc/uptime") {
            if let Some(secs) = up.split_whitespace().next().and_then(|s| s.parse::<f64>().ok()) {
                let mins = (secs as u64) / 60;
                if mins >= 60 {
                    t.uptime_label = format!("在线 {}h{}m", mins / 60, mins % 60);
                } else {
                    t.uptime_label = format!("在线 {}m", mins.max(1));
                }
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

