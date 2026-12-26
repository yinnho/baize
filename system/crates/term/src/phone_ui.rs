//! L3 Phone Shell v3 — Declarative Composable Layout Engine (`/home/ui/layout.toml`)
//! + OLED Aurora / Cyber / Zen Renderers & `aginx-agent` UDS runtime (SHELL.md).
//!
//! Truly "千人千界面" (structural freedom, not just color skinning):
//! - Any screen is composed from ordered `[[block]]` entries in `/home/ui/layout.toml`:
//!   `status_bar`, `clock_hero`, `beast_orb`, `metric_row`, `chat_feed`, `widgets`,
//!   `quote`, `action_grid`, `voice_bar`, `spacer`
//! - Distinct visual atmosphere engines: `aurora` (OLED nebula + frosted glass),
//!   `cyber` (tactical dot-grid + sharp neon HUD), `zen` (warm obsidian + serene minimalism)
//! - Safe Shell fallback: malformed TOML or unknown/empty layout degrades safely to the
//!   built-in default layout with a non-blocking amber badge — never bricks the screen.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use baize_common::{
    extract_html_title, send_agent_prompt as common_send_agent_prompt, AgentStreamEvent as ShellStreamEvent,
    AgentTurnReply,
};
pub use baize_common::DEFAULT_AGENT_SOCKET;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{cjk, draw_text, fill_rect, text_w};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl Rect {
    pub fn contains(&self, px: usize, py: usize) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

#[derive(Debug, Clone)]
pub struct ApprovalPrompt {
    pub title: String,
    pub detail: String,
}

/// Interactive hit-test map produced dynamically by the declarative layout composer.
#[derive(Debug, Clone)]
pub struct PhoneLayout {
    pub pad: usize,
    pub block_rects: Vec<Rect>,
    pub widget_rects: Vec<Rect>,
    pub reply_sheet: Rect,
    pub dismiss_pill: Rect,
    pub action_rects: Vec<Rect>,
    pub voice_dock: Option<Rect>,
    pub approve_rect: Rect,
    pub reject_rect: Rect,
}

impl PhoneLayout {
    pub fn compute(w: usize, h: usize, cfg: &PhoneUiConfig) -> Self {
        let pad = (w * 44 / 1000).max(24);
        let usable_w = w.saturating_sub(pad * 2);
        let gap = (w * 20 / 1000).max(14);
        let top_pad = (h * 20 / 1000).max(22);
        let bot_pad = (h * 22 / 1000).max(24);
        let avail_h = h.saturating_sub(top_pad + bot_pad);

        // Pass 1: estimate natural heights & total flex weight across all declared blocks
        let blocks = &cfg.layout.blocks;
        let mut base_heights: Vec<usize> = Vec::with_capacity(blocks.len());
        let mut flexes: Vec<u32> = Vec::with_capacity(blocks.len());

        for b in blocks {
            let (bh, fl) = match b.kind.as_str() {
                "status_bar" => {
                    if b.variant == "hidden" {
                        (0, 0)
                    } else {
                        ((h * 26 / 1000).clamp(44, 66), 0)
                    }
                }
                "clock_hero" => {
                    let mult = if b.size == "md" { 105 } else { 145 };
                    ((h * mult / 1000).clamp(130, 340), b.flex.unwrap_or(0))
                }
                "beast_orb" => match b.size.as_str() {
                    "compact" => ((h * 58 / 1000).clamp(76, 136), 0),
                    "sm" => ((h * 190 / 1000).clamp(210, 440), b.flex.unwrap_or(0)),
                    "lg" => ((h * 380 / 1000).clamp(360, 860), b.flex.unwrap_or(0)),
                    _ => ((h * 335 / 1000).clamp(320, 770), b.flex.unwrap_or(0)),
                },
                "metric_row" => {
                    let cols = b.cols.unwrap_or(b.items.len().max(1)).clamp(1, 4);
                    let bh = if cols >= 3 {
                        (h * 78 / 1000).clamp(112, 186)
                    } else {
                        (h * 98 / 1000).clamp(136, 230)
                    };
                    (bh, b.flex.unwrap_or(0))
                }
                "chat_feed" => ((h * 180 / 1000).clamp(200, 420), b.flex.unwrap_or(2)),
                "widgets" => {
                    let count = cfg.widgets.len().min(4);
                    let cols = b.cols.unwrap_or(1).clamp(1, 2);
                    let rows = if count == 0 { 0 } else { (count + cols - 1) / cols };
                    let per_row = (h * 90 / 1000).clamp(108, 214);
                    let natural = if rows == 0 {
                        0
                    } else {
                        rows * per_row + rows.saturating_sub(1) * gap
                    };
                    (natural, b.flex.unwrap_or(0))
                }
                "quote" => ((h * 84 / 1000).clamp(104, 198), b.flex.unwrap_or(0)),
                "action_grid" => {
                    let cols = b.cols.unwrap_or(3).clamp(1, 3);
                    let count = cfg.actions.len().min(9);
                    let rows = if count == 0 { 0 } else { (count + cols - 1) / cols };
                    let row_h = match b.size.as_str() {
                        "large" => (h * 82 / 1000).clamp(110, 194),
                        "compact" => (h * 36 / 1000).clamp(54, 84),
                        _ => (h * 44 / 1000).clamp(64, 102),
                    };
                    let total = if rows == 0 {
                        0
                    } else {
                        rows * row_h + rows.saturating_sub(1) * gap
                    };
                    (total, b.flex.unwrap_or(0))
                }
                "voice_bar" => match b.variant.as_str() {
                    "orb" => ((h * 82 / 1000).clamp(106, 188), 0),
                    "compact" => ((h * 42 / 1000).clamp(62, 98), 0),
                    _ => ((h * 54 / 1000).clamp(76, 126), 0),
                },
                "spacer" => (12, b.flex.unwrap_or(1).max(1)),
                _ => (0, 0),
            };
            base_heights.push(bh);
            flexes.push(fl);
        }

        // Compute visible blocks & distribute leftover vertical space to flex blocks
        let visible_count = base_heights
            .iter()
            .zip(flexes.iter())
            .filter(|&(&bh, &fl)| bh > 0 || fl > 0)
            .count();
        let total_gaps = visible_count.saturating_sub(1) * gap;
        let sum_base: usize = base_heights.iter().sum();
        let sum_flex: u32 = flexes.iter().sum();

        let mut final_heights = base_heights.clone();
        let mut top_content_spacer = 0usize;
        let mut footer_dock_spacer = 0usize;
        let mut footer_start = blocks.len();
        while footer_start > 0
            && matches!(
                blocks[footer_start - 1].kind.as_str(),
                "action_grid" | "voice_bar"
            )
        {
            footer_start -= 1;
        }
        let first_content_idx = blocks
            .iter()
            .position(|b| b.kind != "status_bar")
            .unwrap_or(0);

        if sum_base + total_gaps < avail_h {
            let extra = avail_h - (sum_base + total_gaps);
            if sum_flex > 0 {
                for i in 0..blocks.len() {
                    if flexes[i] > 0 {
                        final_heights[i] += extra * (flexes[i] as usize) / (sum_flex as usize);
                    }
                }
            } else if footer_start > first_content_idx && footer_start < blocks.len() {
                // Layouts without explicit `flex` blocks (e.g. Zen Clock):
                // gently lift hero content off the top bar and dock trailing controls
                // (`action_grid` + `voice_bar`) cleanly into the bottom thumb zone so
                // controls never crowd into mid-screen or collide with overlays.
                top_content_spacer = (extra * 26 / 100).min(h * 10 / 100);
                footer_dock_spacer = extra.saturating_sub(top_content_spacer);
            }
        } else if sum_base + total_gaps > avail_h && sum_base > 0 {
            // Gracefully scale down proportional heights on shorter screens (e.g. 720x1280)
            let budget = avail_h.saturating_sub(total_gaps).max(200);
            for fh in &mut final_heights {
                *fh = (*fh * budget) / sum_base;
            }
        }

        // Pass 2: place blocks vertically and collect interactive rects
        let mut block_rects = Vec::with_capacity(blocks.len());
        let mut widget_rects = Vec::new();
        let mut action_rects = Vec::new();
        let mut voice_dock = None;
        let mut cur_y = top_pad;

        for (i, b) in blocks.iter().enumerate() {
            if i == first_content_idx && top_content_spacer > 0 {
                cur_y += top_content_spacer;
            }
            if i == footer_start && footer_dock_spacer > 0 {
                cur_y += footer_dock_spacer;
            }
            let bh = final_heights[i];
            if bh == 0 {
                block_rects.push(Rect { x: pad, y: cur_y, w: usable_w, h: 0 });
                continue;
            }
            let r = Rect { x: pad, y: cur_y, w: usable_w, h: bh };
            block_rects.push(r);

            match b.kind.as_str() {
                "widgets" => {
                    let count = cfg.widgets.len().min(4);
                    let cols = b.cols.unwrap_or(1).clamp(1, 2);
                    let rows = if count == 0 { 0 } else { (count + cols - 1) / cols };
                    if rows > 0 {
                        let max_row_h = if rows == 1 {
                            (h * 150 / 1000).clamp(140, 340)
                        } else {
                            (h * 98 / 1000).clamp(104, 226)
                        };
                        let each_h = (bh.saturating_sub(gap * (rows - 1)) / rows).min(max_row_h);
                        let col_w = (usable_w.saturating_sub(gap * (cols - 1))) / cols;
                        let used_h = rows * each_h + gap * (rows - 1);
                        let start_y = r.y + bh.saturating_sub(used_h) / 2;
                        for wi in 0..count {
                            let row = wi / cols;
                            let col = wi % cols;
                            widget_rects.push(Rect {
                                x: pad + col * (col_w + gap),
                                y: start_y + row * (each_h + gap),
                                w: col_w,
                                h: each_h,
                            });
                        }
                    }
                }
                "action_grid" => {
                    let cols = b.cols.unwrap_or(3).clamp(1, 3);
                    let count = cfg.actions.len().min(9);
                    let rows = if count == 0 { 0 } else { (count + cols - 1) / cols };
                    if rows > 0 {
                        let each_h = bh.saturating_sub(gap * (rows - 1)) / rows;
                        for ai in 0..count {
                            let row = ai / cols;
                            let col = ai % cols;
                            let row_items = (count - row * cols).min(cols);
                            let col_w = (usable_w.saturating_sub(gap * (row_items - 1))) / row_items;
                            action_rects.push(Rect {
                                x: pad + col * (col_w + gap),
                                y: r.y + row * (each_h + gap),
                                w: col_w,
                                h: each_h,
                            });
                        }
                    }
                }
                "voice_bar" => {
                    voice_dock = Some(r);
                }
                _ => {}
            }
            cur_y += bh + gap;
        }

        // Full modal Reply Sheet overlay bounds (independent of underlying block positions;
        // rendered over a full-screen dim scrim so underlying controls never bleed or collide).
        let sheet_top = (h * 18 / 100).max(top_pad + 92);
        let sheet_bot = (h * 86 / 100).min(h.saturating_sub(bot_pad + 44));
        let reply_sheet = Rect {
            x: pad,
            y: sheet_top,
            w: usable_w,
            h: sheet_bot.saturating_sub(sheet_top).max(320),
        };
        let dp_w = (w * 150 / 1000).clamp(118, 176);
        let dp_h = (h * 26 / 1000).clamp(44, 62);
        let dismiss_pill = Rect {
            x: reply_sheet.x + reply_sheet.w.saturating_sub(dp_w + 24),
            y: reply_sheet.y + 34,
            w: dp_w,
            h: dp_h,
        };

        let btn_w = usable_w.saturating_sub(gap) / 2;
        let btn_h = (h * 42 / 1000).clamp(72, 98);
        let btn_y = (h * 64 / 100).min(h.saturating_sub(btn_h + pad));
        let reject_rect = Rect { x: pad, y: btn_y, w: btn_w, h: btn_h };
        let approve_rect = Rect { x: pad + btn_w + gap, y: btn_y, w: btn_w, h: btn_h };

        Self {
            pad,
            block_rects,
            widget_rects,
            reply_sheet,
            dismiss_pill,
            action_rects,
            voice_dock,
            approve_rect,
            reject_rect,
        }
    }

    #[cfg(test)]
    pub fn hit_action<'a>(&self, cfg: &'a PhoneUiConfig, x: usize, y: usize) -> Option<&'a QuickAction> {
        for (i, r) in self.action_rects.iter().enumerate() {
            if r.contains(x, y) {
                return cfg.actions.get(i);
            }
        }
        None
    }

    #[cfg(test)]
    pub fn hit_approval(&self, x: usize, y: usize) -> Option<bool> {
        if self.approve_rect.contains(x, y) {
            Some(true)
        } else if self.reject_rect.contains(x, y) {
            Some(false)
        } else {
            None
        }
    }
}

/// Live hands-free wake-word & listening status published atomically by
/// `aginx-voice` at `/run/aginx-voice/state`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceLiveStatus {
    pub mode: String,      // "wake" | "ptt"
    pub state: String,     // "standby" | "awake" | "listening" | "recognizing" | "speaking" | "ptt"
    pub wake_word: String, // customizable live wake word (e.g. "白泽" or user-renamed)
}

pub struct FrameMeta<'a> {
    pub time: &'a str,
    pub net: bool,
    pub net_warn: Option<&'a str>,
    pub breath: u8,
    pub phase: u8,
    pub holding: bool,
    pub thinking: bool,
    pub active_action: Option<usize>,
    pub prompt_echo: Option<&'a str>,
    pub live_line: Option<&'a str>,
    pub reply_body: Option<&'a str>,
    pub tool_status: Option<&'a str>,
    pub chat_history: &'a [ChatMessage],
    pub telemetry: &'a DeviceTelemetry,
    pub approval: Option<&'a ApprovalPrompt>,
    pub voice_status: Option<&'a VoiceLiveStatus>,
}

// ============================================================================
// Pure-Rust OLED Aurora / Cyber / Zen 2D Primitives
// ============================================================================

#[inline(always)]
pub(crate) fn blend_rgb(dst: u32, src: u32, alpha: u32) -> u32 {
    if alpha == 0 {
        return dst;
    }
    if alpha >= 255 {
        return src & 0x00FF_FFFF;
    }
    let a = alpha as i32;
    let dr = ((dst >> 16) & 0xFF) as i32;
    let dg = ((dst >> 8) & 0xFF) as i32;
    let db = (dst & 0xFF) as i32;
    let sr = ((src >> 16) & 0xFF) as i32;
    let sg = ((src >> 8) & 0xFF) as i32;
    let sb = (src & 0xFF) as i32;
    let nr = (dr + (((sr - dr) * a + 128) >> 8)).clamp(0, 255) as u32;
    let ng = (dg + (((sg - dg) * a + 128) >> 8)).clamp(0, 255) as u32;
    let nb = (db + (((sb - db) * a + 128) >> 8)).clamp(0, 255) as u32;
    (nr << 16) | (ng << 8) | nb
}

/// Full-screen translucent modal backdrop scrim separating floating modals from home controls.
fn fill_scrim(pix: &mut [u32], pitch: usize, w: usize, h: usize, tint: u32, alpha: u32) {
    for y in 0..h {
        let row_off = y * pitch;
        if row_off + w > pix.len() {
            break;
        }
        for px in &mut pix[row_off..row_off + w] {
            *px = blend_rgb(*px, tint, alpha);
        }
    }
}

#[inline(always)]
fn add_glow_rgb(dst: u32, src: u32, alpha: u32) -> u32 {
    if alpha == 0 {
        return dst;
    }
    let nr = (((dst >> 16) & 0xFF) + ((((src >> 16) & 0xFF) * alpha) >> 8)).min(255);
    let ng = (((dst >> 8) & 0xFF) + ((((src >> 8) & 0xFF) * alpha) >> 8)).min(255);
    let nb = ((dst & 0xFF) + (((src & 0xFF) * alpha) >> 8)).min(255);
    (nr << 16) | (ng << 8) | nb
}

#[inline(always)]
fn lerp_rgb(c0: u32, c1: u32, t_256: u32) -> u32 {
    blend_rgb(c0, c1, t_256.min(255))
}

fn paint_cyber_grid(pix: &mut [u32], pitch: usize, w: usize, h: usize, accent: u32) {
    let step = (w / 24).max(28);
    let dot_c = blend_rgb(0x0002_0507, accent, 42);
    let mut y = step / 2;
    while y < h {
        let row = y * pitch;
        let mut x = step / 2;
        while x < w {
            pix[row + x] = dot_c;
            if x + 1 < w {
                pix[row + x + 1] = dot_c;
            }
            x += step;
        }
        y += step;
    }
}

fn paint_radial_glow(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    cx: i32,
    cy: i32,
    radius: i32,
    color: u32,
    peak_alpha: u32,
    is_light: bool,
) {
    if radius <= 0 || peak_alpha == 0 {
        return;
    }
    let x0 = (cx - radius).max(0) as usize;
    let x1 = (cx + radius).min(w as i32 - 1).max(0) as usize;
    let y0 = (cy - radius).max(0) as usize;
    let y1 = (cy + radius).min(h as i32 - 1).max(0) as usize;
    let r2 = (radius as i64) * (radius as i64);

    for py in y0..=y1 {
        let dy = py as i64 - cy as i64;
        let dy2 = dy * dy;
        let row = py * pitch;
        for px in x0..=x1 {
            let dx = px as i64 - cx as i64;
            let d2 = dx * dx + dy2;
            if d2 >= r2 {
                continue;
            }
            let inv = (((r2 - d2) << 8) / r2) as u32;
            let falloff = (inv * inv) >> 8;
            let a = (falloff * peak_alpha) >> 8;
            if a == 0 {
                continue;
            }
            let idx = row + px;
            pix[idx] = if is_light {
                blend_rgb(pix[idx], color, a)
            } else {
                add_glow_rgb(pix[idx], color, a)
            };
        }
    }
}

pub(crate) fn fill_circle_aa(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    r: f32,
    color: u32,
    alpha: u32,
) {
    let x0 = (cx - r - 1.5).floor().max(0.0) as usize;
    let x1 = (cx + r + 1.5).ceil().min((w.saturating_sub(1)) as f32).max(0.0) as usize;
    let y0 = (cy - r - 1.5).floor().max(0.0) as usize;
    let y1 = (cy + r + 1.5).ceil().min((h.saturating_sub(1)) as f32).max(0.0) as usize;
    for py in y0..=y1 {
        let dy = py as f32 + 0.5 - cy;
        let row = py * pitch;
        for px in x0..=x1 {
            let dx = px as f32 + 0.5 - cx;
            let dist = (dx * dx + dy * dy).sqrt();
            let cov = (r + 0.5 - dist).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let a = ((cov * alpha as f32).round() as u32).min(255);
            pix[row + px] = blend_rgb(pix[row + px], color, a);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_orbital_hud(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    cx: i32,
    cy: i32,
    r_inner: i32,
    r_outer: i32,
    c1: u32,
    c2: u32,
    phase_0_32: u8,
    thinking: bool,
    holding: bool,
    minimal: bool,
    is_light: bool,
) {
    let fcx = cx as f32;
    let fcy = cy as f32;
    let ri = r_inner as f32;
    let ro = r_outer as f32;
    let pad = 6;
    let x0 = (cx - r_outer - pad).max(0) as usize;
    let x1 = (cx + r_outer + pad).min(w.saturating_sub(1) as i32).max(0) as usize;
    let y0 = (cy - r_outer - pad).max(0) as usize;
    let y1 = (cy + r_outer + pad).min(h.saturating_sub(1) as i32).max(0) as usize;

    let r_min_sq = ((r_inner - 5).max(0) as f32).powi(2);
    let r_max_sq = ((r_outer + 5) as f32).powi(2);

    let speed = if thinking { 2.0 } else { 1.0 };
    let head = ((phase_0_32 as f32 * speed) / 32.0 * std::f32::consts::TAU)
        .rem_euclid(std::f32::consts::TAU);
    let arc_span = if thinking { 2.15 } else if holding { 3.6 } else { 1.15 };

    for py in y0..=y1 {
        let dy = py as f32 + 0.5 - fcy;
        let dy2 = dy * dy;
        let row = py * pitch;
        for px in x0..=x1 {
            let dx = px as f32 + 0.5 - fcx;
            let d2 = dx * dx + dy2;
            if d2 < r_min_sq || d2 > r_max_sq {
                continue;
            }
            let d = d2.sqrt();

            let di = (d - ri).abs();
            if di < 2.2 {
                let cov = (1.0 - di / 2.2).clamp(0.0, 1.0);
                let base_a = if holding { 130.0 } else if thinking { 95.0 } else { 50.0 };
                let a = (cov * base_a) as u32;
                let idx = row + px;
                pix[idx] = if is_light {
                    blend_rgb(pix[idx], c1, a)
                } else {
                    add_glow_rgb(pix[idx], c1, a)
                };
            }

            if minimal {
                continue;
            }

            let do_ = (d - ro).abs();
            if do_ < 3.6 {
                let mut angle = dy.atan2(dx);
                if angle < 0.0 {
                    angle += std::f32::consts::TAU;
                }
                let trail = (head - angle).rem_euclid(std::f32::consts::TAU);

                if do_ < 1.6 {
                    let base_cov = (1.0 - do_ / 1.6).clamp(0.0, 1.0);
                    let a = (base_cov * 38.0) as u32;
                    let idx = row + px;
                    pix[idx] = if is_light {
                        blend_rgb(pix[idx], c2, a)
                    } else {
                        add_glow_rgb(pix[idx], c2, a)
                    };
                }

                if trail <= arc_span {
                    let t = 1.0 - (trail / arc_span);
                    let width = 1.6 + t * 1.9;
                    if do_ < width {
                        let rcov = (1.0 - do_ / width).clamp(0.0, 1.0);
                        let intensity = t * t * rcov;
                        let peak = if thinking { 245.0 } else if holding { 235.0 } else { 140.0 };
                        let a = (intensity * peak) as u32;
                        let seg_col = if t > 0.85 {
                            lerp_rgb(c1, 0x00FF_FFFF, ((t - 0.85) / 0.15 * 220.0) as u32)
                        } else {
                            lerp_rgb(c2, c1, (t * 255.0) as u32)
                        };
                        let idx = row + px;
                        pix[idx] = if is_light {
                            blend_rgb(pix[idx], seg_col, a)
                        } else {
                            add_glow_rgb(pix[idx], seg_col, a)
                        };
                    }
                }
            }
        }
    }

    if !minimal {
        for &(tx, ty) in &[
            (fcx, fcy - ro),
            (fcx + ro, fcy),
            (fcx, fcy + ro),
            (fcx - ro, fcy),
        ] {
            fill_circle_aa(pix, pitch, w, h, tx, ty, 3.0, c1, if thinking { 200 } else { 115 });
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fill_glass_rect(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    rect: Rect,
    radius: usize,
    top_col: u32,
    bot_col: u32,
    border_hi: u32,
    border_lo: u32,
    fill_alpha: u32,
    sheen_col: Option<u32>,
) {
    if rect.w == 0 || rect.h == 0 {
        return;
    }
    let r = radius.min(rect.w / 2).min(rect.h / 2);
    let rf = r as f32;
    let x0 = rect.x;
    let y0 = rect.y;
    let x1 = (rect.x + rect.w).min(w);
    let y1 = (rect.y + rect.h).min(h);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let rh = rect.h.max(1) as u32;
    let border_w = 1.6_f32;

    for py in y0..y1 {
        let ly = py - y0;
        let t_v = ((ly as u32) * 255) / rh;
        let row_fill = lerp_rgb(top_col, bot_col, t_v);
        let row_border = lerp_rgb(border_hi, border_lo, t_v);
        let row = py * pitch;

        let in_top_corner = ly < r;
        let in_bot_corner = ly >= rect.h.saturating_sub(r);
        let is_edge_row = ly <= 1 || ly + 2 >= rect.h;

        if !in_top_corner && !in_bot_corner && !is_edge_row {
            pix[row + x0] = blend_rgb(pix[row + x0], row_border, 220);
            if x0 + 1 < x1 {
                pix[row + x0 + 1] = blend_rgb(pix[row + x0 + 1], row_border, 95);
            }
            let ix0 = (x0 + 2).min(x1);
            let ix1 = x1.saturating_sub(2).max(ix0);
            if fill_alpha >= 255 {
                pix[row + ix0..row + ix1].fill(row_fill);
            } else {
                for px in ix0..ix1 {
                    pix[row + px] = blend_rgb(pix[row + px], row_fill, fill_alpha);
                }
            }
            if x1 >= 2 && x1 - 2 >= x0 {
                pix[row + x1 - 2] = blend_rgb(pix[row + x1 - 2], row_border, 95);
            }
            if x1 >= 1 && x1 - 1 >= x0 {
                pix[row + x1 - 1] = blend_rgb(pix[row + x1 - 1], row_border, 220);
            }
            continue;
        }

        for px in x0..x1 {
            let lx = px - x0;
            let in_left = lx < r;
            let in_right = lx >= rect.w.saturating_sub(r);

            let sd = if (in_top_corner || in_bot_corner) && (in_left || in_right) {
                let cx = if in_left { rf } else { rect.w as f32 - rf };
                let cy = if in_top_corner { rf } else { rect.h as f32 - rf };
                let dx = lx as f32 + 0.5 - cx;
                let dy = ly as f32 + 0.5 - cy;
                (dx * dx + dy * dy).sqrt() - rf
            } else {
                let dl = -(lx as f32 + 0.5);
                let dr = (lx as f32 + 0.5) - rect.w as f32;
                let dt = -(ly as f32 + 0.5);
                let db = (ly as f32 + 0.5) - rect.h as f32;
                dl.max(dr).max(dt).max(db)
            };

            if sd > 0.75 {
                continue;
            }
            let outer_cov = (0.5 - sd).clamp(0.0, 1.0);
            let idx = row + px;

            let mut fill_c = row_fill;
            if let Some(sc) = sheen_col {
                if ly < 36 {
                    let s_amt = ((36 - ly) * 20) / 36;
                    fill_c = blend_rgb(fill_c, sc, s_amt as u32);
                }
            }

            let fa = ((fill_alpha as f32) * outer_cov) as u32;
            let mut out = blend_rgb(pix[idx], fill_c, fa);

            if sd > -border_w - 0.5 {
                let inner_cov = (sd + border_w + 0.5).clamp(0.0, 1.0);
                let b_alpha = (outer_cov * inner_cov * 235.0) as u32;
                out = blend_rgb(out, row_border, b_alpha);
            }
            pix[idx] = out;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_waveform(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    start_x: usize,
    cy: usize,
    max_h: usize,
    col1: u32,
    col2: u32,
    phase: u8,
    holding: bool,
) {
    let bars: usize = 7;
    let bar_w: usize = 6;
    let bar_gap: usize = 8;
    for i in 0..bars {
        let wave_phase = ((phase as f32 * if holding { 0.75 } else { 0.35 }) + i as f32 * 0.9).sin();
        let envelope = 1.0 - ((i as f32 - 3.0).abs() / 4.2);
        let frac = if holding {
            (0.38 + 0.62 * wave_phase.abs()) * envelope.max(0.45)
        } else {
            (0.24 + 0.36 * (0.5 + 0.5 * wave_phase)) * envelope.max(0.35)
        };
        let bh = ((max_h as f32 * frac).round() as usize).max(10);
        let bx = start_x + i * (bar_w + bar_gap);
        let by = cy.saturating_sub(bh / 2);
        let col = lerp_rgb(col1, col2, (i as u32 * 255) / (bars as u32 - 1));
        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            Rect { x: bx, y: by, w: bar_w, h: bh },
            bar_w / 2,
            col,
            col,
            col,
            col,
            245,
            None,
        );
    }
}

// ============================================================================
// Proportional Anti-Aliased Typography & Markdown Wrapping
// ============================================================================

pub(crate) fn ui_measure(s: &str, px: f32, tracking: i32) -> i32 {
    if cjk::has_font() {
        cjk::measure_prop(s, px, tracking)
    } else {
        let sc = (px / 10.0).round().max(1.0) as usize;
        text_w(s, sc) as i32
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn ui_text(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    x: i32,
    y: i32,
    s: &str,
    px: f32,
    tracking: i32,
    bold: bool,
    color: u32,
) -> i32 {
    if cjk::has_font() {
        cjk::draw_prop(pix, pitch, w, h, x, y, s, px, tracking, bold, color)
    } else {
        let sc = (px / 10.0).round().max(1.0) as usize;
        draw_text(pix, pitch, w, h, font, x, y, s, sc, color)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn ui_text_centered(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    cx: i32,
    y: i32,
    s: &str,
    px: f32,
    tracking: i32,
    bold: bool,
    color: u32,
) {
    let tw = ui_measure(s, px, tracking);
    ui_text(pix, pitch, w, h, font, cx - tw / 2, y, s, px, tracking, bold, color);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyledLine {
    pub text: String,
    pub is_bullet: bool,
    pub is_heading: bool,
}

pub fn wrap_styled_lines(raw: &str, max_px: i32, px: f32, max_lines: usize) -> Vec<StyledLine> {
    let mut lines: Vec<StyledLine> = Vec::new();
    for raw_para in raw.lines() {
        let trimmed = raw_para.trim();
        if trimmed.is_empty() {
            continue;
        }
        let is_heading = trimmed.starts_with('#')
            || (trimmed.starts_with("**") && trimmed.ends_with("**") && trimmed.len() > 4);
        let (is_bullet, body_raw) = if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("• "))
            .or_else(|| trimmed.strip_prefix("* "))
        {
            (true, rest.trim())
        } else {
            (false, trimmed.trim_start_matches('#').trim())
        };
        let cleaned = body_raw.replace("**", "").replace('`', "");
        let indent_px = if is_bullet { 24 } else { 0 };
        let eff_max = (max_px - indent_px).max(80);

        let mut cur = String::new();
        let mut first_sub = true;
        for ch in cleaned.chars() {
            let mut probe = cur.clone();
            probe.push(ch);
            if ui_measure(&probe, px, 0) > eff_max && !cur.is_empty() {
                lines.push(StyledLine {
                    text: std::mem::take(&mut cur),
                    is_bullet: is_bullet && first_sub,
                    is_heading: is_heading && first_sub,
                });
                first_sub = false;
                if lines.len() >= max_lines {
                    return lines;
                }
            }
            cur.push(ch);
        }
        if !cur.is_empty() {
            lines.push(StyledLine {
                text: cur,
                is_bullet: is_bullet && first_sub,
                is_heading: is_heading && first_sub,
            });
            if lines.len() >= max_lines {
                return lines;
            }
        }
    }
    lines
}

// ============================================================================
// Declarative Block Renderer (`render_phone_shell`)
// ============================================================================

fn resolve_metric(spec: &MetricSpec, meta: &FrameMeta<'_>) -> (String, String, String, u8) {
    match spec.source.as_str() {
        "battery" => {
            let label = if spec.label.is_empty() { "系统脉搏" } else { &spec.label };
            let val = match meta.telemetry.battery_pct {
                Some(v) => format!("{v}%"),
                None => if meta.net { "在线".into() } else { "离线".into() },
            };
            let sub = if !spec.sub.is_empty() {
                spec.sub.clone()
            } else if !meta.net {
                "网络重连中".into()
            } else if meta.telemetry.charging {
                "充电中 · WLAN 绿".into()
            } else {
                format!("WLAN 绿 · {}", meta.telemetry.uptime_label)
            };
            (label.into(), val, sub, meta.telemetry.battery_pct.unwrap_or(80))
        }
        "memory" => {
            let label = if spec.label.is_empty() { "白泽记忆" } else { &spec.label };
            let val = format!("{} 件", meta.telemetry.knowledge_count);
            let sub = if !spec.sub.is_empty() {
                spec.sub.clone()
            } else {
                format!("{} · 累计 {} 轮", meta.telemetry.model_tag, meta.telemetry.today_turns)
            };
            let pct = (meta.telemetry.knowledge_count.min(160) * 100 / 160).max(18) as u8;
            (label.into(), val, sub, pct)
        }
        "turns" => {
            let label = if spec.label.is_empty() { "对话轮次" } else { &spec.label };
            let val = format!("{} 轮", meta.telemetry.today_turns);
            let sub = if !spec.sub.is_empty() { spec.sub.clone() } else { meta.telemetry.model_tag.clone() };
            let pct = (meta.telemetry.today_turns.min(30) * 100 / 30).max(15) as u8;
            (label.into(), val, sub, pct)
        }
        "uptime" => {
            let label = if spec.label.is_empty() { "运行状态" } else { &spec.label };
            let val = meta.telemetry.uptime_label.replace("在线 ", "");
            let sub = if !spec.sub.is_empty() { spec.sub.clone() } else { "稳态 0 断链".into() };
            (label.into(), val, sub, 92)
        }
        "model" => {
            let label = if spec.label.is_empty() { "原生大脑" } else { &spec.label };
            let val = meta.telemetry.model_tag.clone();
            let sub = if !spec.sub.is_empty() { spec.sub.clone() } else { "原生 SSE 就绪".into() };
            (label.into(), val, sub, 100)
        }
        "net" => {
            let label = if spec.label.is_empty() { "网络链路" } else { &spec.label };
            let val = if meta.net { "畅通".into() } else { "离线".into() };
            let sub = meta.net_warn.unwrap_or("WLAN 绿 · 零扩面").to_string();
            (label.into(), val, sub, if meta.net { 100 } else { 15 })
        }
        _ => {
            let label = if spec.label.is_empty() { "指标" } else { &spec.label };
            let val = if spec.value.is_empty() { "—".into() } else { spec.value.clone() };
            (label.into(), val, spec.sub.clone(), spec.pct.unwrap_or(50))
        }
    }
}

/// Render the full declarative Phone Shell onto an in-memory DRM framebuffer (`&mut [u32]`).
pub fn render_phone_shell(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    cfg: &PhoneUiConfig,
    meta: &FrameMeta<'_>,
) -> PhoneLayout {
    let pal = cfg.palette();
    let layout = PhoneLayout::compute(w, h, cfg);
    let pad = layout.pad;
    let cx = w as i32 / 2;
    let sf = (w as f32 / 1080.0).clamp(0.62, 1.25); // D14-exempt: reference scale basis
    let font_scale = cfg.effective_font_scale();
    let text_sf = sf * font_scale;
    let status_sf = sf * font_scale.min(1.22);
    let metric_sf = sf * font_scale.min(1.30);
    let card_r = ((pal.card_radius_px as f32) * sf).round() as usize;

    let primary_glow = if meta.holding {
        pal.listen
    } else if !meta.net {
        pal.warn
    } else {
        pal.accent
    };
    let secondary_glow = if meta.holding { 0x00EB_3300 } else { pal.accent2 };

    // 1. Style-driven Background Atmosphere
    fill_rect(pix, pitch, w, h, 0, 0, w as i32, h as i32, pal.bg);
    match pal.style {
        VisualStyle::Cyber => {
            paint_cyber_grid(pix, pitch, w, h, primary_glow);
            paint_radial_glow(pix, pitch, w, h, cx, (h as i32) * 18 / 100, (w as i32) * 52 / 100, primary_glow, 48, pal.is_light);
        }
        VisualStyle::Zen => {
            paint_radial_glow(pix, pitch, w, h, cx, (h as i32) * 32 / 100, (w as i32) * 62 / 100, primary_glow, 44, pal.is_light);
        }
        VisualStyle::Aurora => {
            // Subtle top-ambient wash so even layouts without beast_orb feel alive
            if !cfg.layout.blocks.iter().any(|b| b.kind == "beast_orb" && b.size != "compact") {
                paint_radial_glow(pix, pitch, w, h, cx, (h as i32) * 16 / 100, (w as i32) * 58 / 100, primary_glow, 58, pal.is_light);
                paint_radial_glow(pix, pitch, w, h, cx + (w as i32) / 4, (h as i32) * 10 / 100, (w as i32) * 42 / 100, secondary_glow, 40, pal.is_light);
            }
        }
    }

    let has_inline_chat = cfg.layout.has_chat_feed();
    let show_reply_overlay = meta.reply_body.is_some() && !has_inline_chat;

    // 2. Render each declared block in order
    let mut widget_cursor = 0usize;
    let mut action_cursor = 0usize;

    for (bi, block) in cfg.layout.blocks.iter().enumerate() {
        let rect = layout.block_rects[bi];
        if rect.h == 0 {
            continue;
        }

        match block.kind.as_str() {
            "status_bar" => {
                render_status_bar(pix, pitch, w, h, font, cfg, meta, &pal, rect, &block.variant, status_sf);
            }
            "clock_hero" => {
                render_clock_hero(pix, pitch, w, h, font, meta, &pal, rect, block, text_sf);
            }
            "beast_orb" => {
                render_beast_orb(
                    pix, pitch, w, h, font, cfg, meta, &pal, rect, block,
                    primary_glow, secondary_glow, text_sf,
                );
            }
            "metric_row" => {
                render_metric_row(pix, pitch, w, h, font, meta, &pal, rect, block, card_r, metric_sf);
            }
            "chat_feed" => {
                render_chat_feed(
                    pix, pitch, w, h, font, cfg, meta, &pal, rect, block,
                    primary_glow, card_r, text_sf,
                );
            }
            "widgets" => {
                let count = cfg.widgets.len().min(4);
                for wi in 0..count {
                    if let Some(&wrect) = layout.widget_rects.get(widget_cursor) {
                        widget_cursor += 1;
                        render_widget_card(
                            pix, pitch, w, h, font, &pal, wrect, &cfg.widgets[wi], wi, card_r, text_sf,
                        );
                    }
                }
            }
            "quote" => {
                render_quote_block(pix, pitch, w, h, font, &pal, rect, block, card_r, text_sf);
            }
            "action_grid" => {
                let count = cfg.actions.len().min(9);
                let pill_r = if pal.style == VisualStyle::Cyber {
                    (14.0 * sf).round() as usize
                } else {
                    (32.0 * sf).round() as usize
                };
                for ai in 0..count {
                    if let Some(&arect) = layout.action_rects.get(action_cursor) {
                        action_cursor += 1;
                        render_action_pill(
                            pix, pitch, w, h, font, meta, &pal, arect, &cfg.actions[ai],
                            ai, &block.size, pill_r, text_sf,
                        );
                    }
                }
            }
            "voice_bar" => {
                render_voice_bar(
                    pix, pitch, w, h, font, cfg, meta, &pal, rect, &block.variant,
                    primary_glow, secondary_glow, text_sf,
                );
            }
            "spacer" | _ => {}
        }
    }

    // 3. Full Modal Floating Reply Sheet (when layout does NOT have an inline `chat_feed`)
    if show_reply_overlay {
        if let Some(reply) = meta.reply_body {
            let (scrim_tint, scrim_alpha) = if pal.is_light {
                (0x000F_172A, 150)
            } else {
                (0x0002_0408, 212)
            };
            fill_scrim(pix, pitch, w, h, scrim_tint, scrim_alpha);
            render_reply_sheet(
                pix, pitch, w, h, font, cfg, meta, &pal,
                layout.reply_sheet, layout.dismiss_pill, reply, primary_glow, text_sf,
            );
        }
    }

    // 4. Subtle flagship home indicator bar
    let ind_w = (w * 20 / 100).clamp(120, 220);
    let ind_y = h.saturating_sub((16.0 * sf).round().max(12.0) as usize);
    fill_glass_rect(
        pix, pitch, w, h,
        Rect { x: (w.saturating_sub(ind_w)) / 2, y: ind_y, w: ind_w, h: 6 },
        3, pal.dim, pal.dim, pal.dim, pal.dim, 95, None,
    );

    // 5. Optional High-Risk Approval Modal Overlay (always owned by Phone Shell / Safe Shell)
    if let Some(ap) = meta.approval {
        fill_scrim(pix, pitch, w, h, 0x0002_0408, 215);
        render_approval_modal(
            pix, pitch, w, h, font, &pal, &layout, ap, pad, card_r, sf,
        );
    }

    layout
}

#[allow(clippy::too_many_arguments)]
fn render_status_bar(
    pix: &mut [u32], pitch: usize, w: usize, h: usize, font: &[[u8; 8]; 128],
    cfg: &PhoneUiConfig, meta: &FrameMeta<'_>, pal: &Palette,
    rect: Rect, variant: &str, sf: f32,
) {
    let px_time = 34.0 * sf;
    let px_pill = 21.0 * sf;
    let mid_y = rect.y + rect.h / 2;

    // Left clock
    ui_text(
        pix, pitch, w, h, font,
        rect.x as i32 + 4, (mid_y as f32 - px_time * 0.52) as i32,
        meta.time, px_time, 1, true, pal.ink,
    );

    // Center Dynamic Status Pill (or subtle text in minimal variant)
    let pill_label = if let Some(nw) = meta.net_warn {
        nw.to_string()
    } else if !meta.net {
        "离线 · 等待联网".to_string()
    } else if meta.holding {
        format!("{} · 聆听中", cfg.theme.persona_label)
    } else if meta.thinking {
        format!("{} · 思考中", cfg.theme.persona_label)
    } else {
        format!("{} · {}", cfg.theme.persona_label, meta.telemetry.model_tag)
    };
    let (dyn_border, dot_col, dyn_ink) = if !meta.net || meta.net_warn.is_some() {
        (pal.warn, pal.warn, pal.warn)
    } else if meta.holding {
        (pal.listen, pal.listen, pal.ink)
    } else {
        (pal.border_hi, pal.accent, pal.ink)
    };

    if variant == "minimal" {
        ui_text_centered(
            pix, pitch, w, h, font, w as i32 / 2,
            (mid_y as f32 - px_pill * 0.56) as i32,
            &pill_label, px_pill, 1, false,
            if !meta.net { pal.warn } else { pal.dim },
        );
    } else {
        let pill_tw = ui_measure(&pill_label, px_pill, 0) as usize;
        let dyn_w = (pill_tw + (60.0 * sf) as usize).min(w * 56 / 100);
        let dyn_h = (50.0 * sf).round().min(rect.h as f32) as usize;
        let dyn_rect = Rect {
            x: (w.saturating_sub(dyn_w)) / 2,
            y: mid_y.saturating_sub(dyn_h / 2),
            w: dyn_w,
            h: dyn_h,
        };
        let r = if pal.style == VisualStyle::Cyber { 10 } else { dyn_h / 2 };
        fill_glass_rect(
            pix, pitch, w, h, dyn_rect, r,
            pal.pill_top, pal.pill_bot, dyn_border, pal.border_lo, 225, Some(dot_col),
        );
        let dot_x = (dyn_rect.x + (22.0 * sf) as usize) as f32;
        fill_circle_aa(pix, pitch, w, h, dot_x, mid_y as f32, 8.5 * sf, dot_col, 60);
        fill_circle_aa(pix, pitch, w, h, dot_x, mid_y as f32, 5.0 * sf, dot_col, 255);
        ui_text(
            pix, pitch, w, h, font,
            (dyn_rect.x + (38.0 * sf) as usize) as i32,
            (mid_y as f32 - px_pill * 0.56) as i32,
            &pill_label, px_pill, 0, true, dyn_ink,
        );
    }

    // Right battery indicator
    let bat_pct = meta.telemetry.battery_pct;
    let bat_col = match bat_pct {
        Some(v) if v <= 20 && !meta.telemetry.charging => pal.warn,
        _ if meta.telemetry.charging => 0x0022_C55E,
        _ => pal.ink_sub,
    };
    let bat_txt = match bat_pct {
        Some(v) => format!("{v}%"),
        None => "AC".to_string(),
    };
    let bw_icon = (42.0 * sf).round() as usize;
    let bh_icon = (20.0 * sf).round() as usize;
    let bat_tw = ui_measure(&bat_txt, px_pill, 0) as usize;
    let icon_x = (rect.x + rect.w).saturating_sub(bw_icon + 6);
    let icon_y = mid_y.saturating_sub(bh_icon / 2);
    fill_rect(pix, pitch, w, h, (icon_x + bw_icon + 1) as i32, mid_y.saturating_sub(4) as i32, 3, 8, bat_col);
    fill_glass_rect(
        pix, pitch, w, h,
        Rect { x: icon_x, y: icon_y, w: bw_icon, h: bh_icon },
        5, pal.card_bot, pal.card_bot, bat_col, bat_col, 180, None,
    );
    let inner_w = (bw_icon.saturating_sub(8) * (bat_pct.unwrap_or(100) as usize) / 100).max(4);
    fill_rect(pix, pitch, w, h, (icon_x + 4) as i32, (icon_y + 4) as i32, inner_w as i32, bh_icon.saturating_sub(8) as i32, bat_col);
    if meta.telemetry.charging {
        fill_circle_aa(pix, pitch, w, h, icon_x.saturating_sub(bat_tw + 20) as f32, mid_y as f32, 4.2 * sf, 0x0022_C55E, 255);
    }
    ui_text(
        pix, pitch, w, h, font,
        icon_x.saturating_sub(bat_tw + 10) as i32, (mid_y as f32 - px_pill * 0.56) as i32,
        &bat_txt, px_pill, 0, true, bat_col,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_clock_hero(
    pix: &mut [u32], pitch: usize, w: usize, h: usize, font: &[[u8; 8]; 128],
    meta: &FrameMeta<'_>, pal: &Palette, rect: Rect, block: &LayoutBlock, sf: f32,
) {
    let cx = w as i32 / 2;
    let px_big = if block.size == "md" { 96.0 * sf } else { 142.0 * sf };
    let px_sub = 26.0 * sf;
    let cy = (rect.y + rect.h / 2) as i32;

    paint_radial_glow(
        pix, pitch, w, h, cx, cy, (rect.h as i32 * 95 / 100).max(160),
        pal.accent, 42, pal.is_light,
    );
    ui_text_centered(
        pix, pitch, w, h, font, cx,
        cy - (px_big * 0.72) as i32,
        meta.time, px_big, 4, true, pal.ink,
    );
    let sub = if !block.subtext.is_empty() {
        block.subtext.clone()
    } else {
        format!("{} · {} 条记忆在线", meta.telemetry.uptime_label, meta.telemetry.knowledge_count)
    };
    ui_text_centered(
        pix, pitch, w, h, font, cx,
        cy + (px_big * 0.56) as i32,
        &sub, px_sub, 1, false, pal.dim,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_beast_orb(
    pix: &mut [u32], pitch: usize, w: usize, h: usize, font: &[[u8; 8]; 128],
    cfg: &PhoneUiConfig, meta: &FrameMeta<'_>, pal: &Palette,
    rect: Rect, block: &LayoutBlock, primary_glow: u32, secondary_glow: u32, sf: f32,
) {
    // Compact horizontal companion header (used by Chat-Stream & Zen-Clock layouts!)
    if block.size == "compact" {
        let card_r = ((pal.card_radius_px as f32) * sf).round() as usize;
        fill_glass_rect(
            pix, pitch, w, h, rect, card_r,
            pal.card_top, pal.card_bot, pal.border_hi, pal.border_lo, 225, Some(primary_glow),
        );
        let br = ((rect.h as i32) * 38 / 100).clamp(24, 50);
        let bcx = (rect.x + (br as usize) + (28.0 * sf) as usize) as i32;
        let bcy = (rect.y + rect.h / 2) as i32;
        paint_radial_glow(pix, pitch, w, h, bcx, bcy, br * 2, primary_glow, 90, pal.is_light);
        paint_beast_smooth(
            pix, pitch, w, h,
            BeastDisc { cx: bcx, cy: bcy, r: br },
            meta.holding, meta.breath, meta.thinking,
        );
        let tx = bcx + br + (22.0 * sf) as i32;
        let title = if meta.holding {
            "正在聆听，松开即可发送…"
        } else if let Some(ll) = meta.live_line {
            ll
        } else {
            &cfg.theme.title
        };
        ui_text(
            pix, pitch, w, h, font, tx,
            (rect.y + rect.h * 22 / 100) as i32,
            title, 27.0 * sf, 0, true, pal.ink,
        );
        let sub = if let Some(st) = meta.tool_status {
            st.to_string()
        } else {
            format!("{} · {} 条记忆在线", meta.telemetry.model_tag, meta.telemetry.knowledge_count)
        };
        ui_text(
            pix, pitch, w, h, font, tx,
            (rect.y + rect.h * 56 / 100) as i32,
            &sub, 20.0 * sf, 0, false,
            if meta.tool_status.is_some() { primary_glow } else { pal.dim },
        );
        return;
    }

    // Full hero centered OLED aurora + orbital ring + feathered SCIS beast
    let cx = w as i32 / 2;
    let show_greeting = block.show_greeting.unwrap_or(true);
    let text_band = if show_greeting { (104.0 * sf) as i32 } else { 12 };
    let max_orbit = ((rect.h as i32 - text_band) / 2).clamp(96, 278);
    let beast_r = match block.size.as_str() {
        "sm" => (max_orbit * 66 / 100).clamp(72, 138),
        "lg" => (max_orbit * 76 / 100).clamp(110, 212),
        _ => (max_orbit * 73 / 100).clamp(96, 198),
    };
    let orbit_r = (beast_r + (beast_r * 38 / 100).clamp(32, 74)).min(max_orbit);
    let beast_cy = rect.y as i32 + ((rect.h as i32 - text_band) / 2).max(orbit_r);

    let breath_boost = (meta.breath as u32).min(16) * 2;
    let main_peak = if meta.thinking {
        118 + breath_boost
    } else if meta.holding {
        138 + breath_boost
    } else {
        78 + breath_boost
    };
    let aura_r = (orbit_r as f32 * 1.72) as i32;
    paint_radial_glow(
        pix, pitch, w, h,
        cx + orbit_r / 2, beast_cy - orbit_r / 3,
        (aura_r * 85) / 100, secondary_glow, (main_peak * 62) / 100, pal.is_light,
    );
    paint_radial_glow(
        pix, pitch, w, h,
        cx - orbit_r / 8, beast_cy + orbit_r / 10,
        aura_r, primary_glow, main_peak, pal.is_light,
    );

    if block.ring != "none" {
        let inner_r = beast_r + (beast_r * 16 / 100).max(16);
        paint_orbital_hud(
            pix, pitch, w, h, cx, beast_cy, inner_r, orbit_r,
            primary_glow, secondary_glow, meta.phase, meta.thinking, meta.holding,
            block.ring == "minimal" || pal.style == VisualStyle::Zen,
            pal.is_light,
        );
    }

    paint_beast_smooth(
        pix, pitch, w, h,
        BeastDisc { cx, cy: beast_cy, r: beast_r },
        meta.holding, meta.breath, meta.thinking,
    );

    if show_greeting {
        let px_hero = 29.0 * sf;
        let px_chip = 20.0 * sf;
        let hero_text_y = beast_cy + orbit_r + (18.0 * sf) as i32;
        let headline = if meta.holding {
            "正在聆听，松开即可发送…"
        } else if let Some(ll) = meta.live_line {
            ll
        } else {
            &cfg.theme.greeting
        };
        ui_text_centered(
            pix, pitch, w, h, font, cx, hero_text_y, headline, px_hero, 0, true,
            if meta.holding { pal.listen } else if meta.live_line.is_some() { pal.ink } else { pal.ink_sub },
        );

        let chip_text = if cfg.fell_back {
            Some(("SAFE SHELL · 配置已安全回落".to_string(), pal.warn))
        } else if let Some(st) = meta.tool_status {
            Some((st.to_string(), primary_glow))
        } else if meta.reply_body.is_none() {
            Some((
                format!("{} · {} 条记忆在线", meta.telemetry.uptime_label, meta.telemetry.knowledge_count),
                pal.dim,
            ))
        } else {
            None
        };
        if let Some((ct, col)) = chip_text {
            let chip_y = hero_text_y + (42.0 * sf) as i32;
            if meta.tool_status.is_some() || cfg.fell_back {
                let cw = (ui_measure(&ct, px_chip, 0) as usize + (58.0 * sf) as usize).min(w - layout_pad(w) * 2);
                let ch = (36.0 * sf).round() as usize;
                let crect = Rect { x: (w.saturating_sub(cw)) / 2, y: chip_y as usize, w: cw, h: ch };
                fill_glass_rect(
                    pix, pitch, w, h, crect, ch / 2,
                    pal.pill_top, pal.pill_bot, col, pal.border_lo, 220, Some(col),
                );
                fill_circle_aa(pix, pitch, w, h, (crect.x + (18.0 * sf) as usize) as f32, (crect.y + ch / 2) as f32, 4.2 * sf, col, 255);
                ui_text(
                    pix, pitch, w, h, font,
                    (crect.x + (32.0 * sf) as usize) as i32,
                    crect.y as i32 + ((ch as f32 - px_chip) * 0.44) as i32,
                    &ct, px_chip, 0, false, col,
                );
            } else {
                ui_text_centered(pix, pitch, w, h, font, cx, chip_y + 4, &ct, px_chip, 0, false, col);
            }
        }
    }
}

fn layout_pad(w: usize) -> usize {
    (w * 44 / 1000).max(24)
}

#[allow(clippy::too_many_arguments)]
fn render_metric_row(
    pix: &mut [u32], pitch: usize, w: usize, h: usize, font: &[[u8; 8]; 128],
    meta: &FrameMeta<'_>, pal: &Palette, rect: Rect, block: &LayoutBlock,
    card_r: usize, sf: f32,
) {
    let default_items = [
        MetricSpec { source: "battery".into(), label: "系统脉搏".into(), value: String::new(), sub: String::new(), bar: true, pct: None },
        MetricSpec { source: "memory".into(), label: "白泽记忆".into(), value: String::new(), sub: String::new(), bar: true, pct: None },
    ];
    let items: &[MetricSpec] = if block.items.is_empty() { &default_items } else { &block.items };
    let cols = block.cols.unwrap_or(items.len()).clamp(1, 4).min(items.len());
    let gap = (w * 20 / 1000).max(14);
    let col_w = (rect.w.saturating_sub(gap * (cols - 1))) / cols;
    let compact = cols >= 3;

    let px_kicker = if compact { 18.0 * sf } else { 21.0 * sf };
    let px_val = if compact { 32.0 * sf } else { 44.0 * sf };
    let px_sub = if compact { 17.0 * sf } else { 20.0 * sf };

    for i in 0..cols {
        let cr = Rect {
            x: rect.x + i * (col_w + gap),
            y: rect.y,
            w: if i + 1 == cols { rect.w.saturating_sub(i * (col_w + gap)) } else { col_w },
            h: rect.h,
        };
        let tint = if i % 2 == 0 { pal.accent } else { pal.accent2 };
        let (label, val, sub, pct) = resolve_metric(&items[i], meta);
        fill_glass_rect(
            pix, pitch, w, h, cr, card_r,
            pal.card_top, pal.card_bot,
            blend_rgb(pal.border_hi, tint, 55), pal.border_lo, 235, Some(tint),
        );

        let lx = (cr.x + (22.0 * sf) as usize) as i32;
        fill_circle_aa(pix, pitch, w, h, lx as f32 + 4.5 * sf, (cr.y + (32.0 * sf) as usize) as f32, 4.4 * sf, tint, 255);
        ui_text(
            pix, pitch, w, h, font,
            lx + (16.0 * sf) as i32, (cr.y + (20.0 * sf) as usize) as i32,
            &label, px_kicker, 0, true, tint,
        );
        ui_text(
            pix, pitch, w, h, font,
            lx, (cr.y + (if compact { 58.0 } else { 68.0 } * sf) as usize) as i32,
            &val, px_val, 0, true, pal.ink,
        );

        if items[i].bar && cr.h >= 130 {
            let bar_y = cr.y + cr.h.saturating_sub((58.0 * sf) as usize);
            let bar_w = cr.w.saturating_sub((44.0 * sf) as usize);
            let bar_h = (7.0 * sf).round().max(4.0) as usize;
            fill_glass_rect(
                pix, pitch, w, h, Rect { x: lx as usize, y: bar_y, w: bar_w, h: bar_h },
                bar_h / 2, pal.border_lo, pal.border_lo, pal.border_lo, pal.border_lo, 210, None,
            );
            let fw = (bar_w * (pct as usize) / 100).max(bar_h);
            let c2 = if i % 2 == 0 { pal.accent2 } else { pal.accent };
            fill_glass_rect(
                pix, pitch, w, h, Rect { x: lx as usize, y: bar_y, w: fw, h: bar_h },
                bar_h / 2, tint, c2, tint, c2, 255, None,
            );
        }

        if !sub.is_empty() {
            let max_chars = if compact { 12 } else { 20 };
            let clipped: String = sub.chars().take(max_chars).collect();
            ui_text(
                pix, pitch, w, h, font,
                lx, cr.y.saturating_add(cr.h).saturating_sub((36.0 * sf) as usize) as i32,
                &clipped, px_sub, 0, false, pal.dim,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_chat_feed(
    pix: &mut [u32], pitch: usize, w: usize, h: usize, font: &[[u8; 8]; 128],
    cfg: &PhoneUiConfig, meta: &FrameMeta<'_>, pal: &Palette,
    rect: Rect, block: &LayoutBlock, primary_glow: u32, card_r: usize, sf: f32,
) {
    // Container frosted glass backdrop
    fill_glass_rect(
        pix, pitch, w, h, rect, card_r,
        pal.card_top, pal.card_bot,
        if meta.thinking { primary_glow } else { pal.border_hi },
        pal.border_lo, 228, Some(primary_glow),
    );

    let inner_pad = (24.0 * sf) as usize;
    let hdr_y = rect.y + (20.0 * sf) as usize;
    fill_circle_aa(pix, pitch, w, h, (rect.x + inner_pad + 6) as f32, (hdr_y + (12.0 * sf) as usize) as f32, 5.0 * sf, primary_glow, 255);
    let hdr = if !block.title.is_empty() {
        block.title.clone()
    } else {
        format!("{} · 对话流", cfg.theme.persona_label)
    };
    ui_text(
        pix, pitch, w, h, font,
        (rect.x + inner_pad + (20.0 * sf) as usize) as i32, hdr_y as i32,
        &hdr, 23.0 * sf, 0, true, primary_glow,
    );
    if let Some(st) = meta.tool_status {
        let tw = ui_measure(st, 18.0 * sf, 0) as usize;
        ui_text(
            pix, pitch, w, h, font,
            (rect.x + rect.w).saturating_sub(tw + inner_pad) as i32, (hdr_y + 3) as i32,
            st, 18.0 * sf, 0, false, pal.accent2,
        );
    }

    let div_y = hdr_y + (38.0 * sf) as usize;
    fill_rect(pix, pitch, w, h, (rect.x + inner_pad) as i32, div_y as i32, rect.w.saturating_sub(inner_pad * 2) as i32, 1, pal.border_lo);

    // Combine persisted history + active live prompt/reply into visible chat stream
    let mut msgs: Vec<ChatMessage> = meta.chat_history.to_vec();
    if let Some(pe) = meta.prompt_echo {
        if msgs.last().map(|m| !m.is_user || m.text != pe).unwrap_or(true) {
            msgs.push(ChatMessage { is_user: true, text: pe.to_string() });
        }
    }
    if let Some(rb) = meta.reply_body {
        msgs.push(ChatMessage { is_user: false, text: rb.to_string() });
    }
    if msgs.is_empty() {
        msgs.push(ChatMessage {
            is_user: false,
            text: format!("你好，我是{}。点下方指令或按住说话，对话会直接出现在这里。", cfg.theme.persona_label),
        });
    }

    let max_msgs = block.max_messages.unwrap_or(6).clamp(2, 10);
    if msgs.len() > max_msgs {
        msgs.drain(0..(msgs.len() - max_msgs));
    }

    // Measure bubbles bottom-up so the latest message ALWAYS stays pinned to the bottom!
    let px_msg = 23.0 * sf;
    let line_h = (34.0 * sf).round() as usize;
    let bubble_pad_x = (22.0 * sf) as usize;
    let bubble_pad_y = (14.0 * sf) as usize;
    let bubble_gap = (14.0 * sf) as usize;
    let max_bubble_w = rect.w.saturating_sub(inner_pad * 2) * 84 / 100;
    let top_limit = div_y + (16.0 * sf) as usize;
    let bot_limit = rect.y + rect.h - (18.0 * sf) as usize;

    struct LaidBubble {
        is_user: bool,
        lines: Vec<StyledLine>,
        w: usize,
        h: usize,
    }
    let mut laid: Vec<LaidBubble> = Vec::new();
    let mut used_h = 0usize;
    let avail = bot_limit.saturating_sub(top_limit);

    for m in msgs.iter().rev() {
        let lines = wrap_styled_lines(&m.text, (max_bubble_w - bubble_pad_x * 2) as i32, px_msg, 8);
        if lines.is_empty() {
            continue;
        }
        let max_lw = lines
            .iter()
            .map(|l| ui_measure(&l.text, px_msg, 0) as usize + if l.is_bullet { 20 } else { 0 })
            .max()
            .unwrap_or(80);
        let bw = (max_lw + bubble_pad_x * 2).min(max_bubble_w).max(120);
        let bh = lines.len() * line_h + bubble_pad_y * 2;
        let needed = bh + if laid.is_empty() { 0 } else { bubble_gap };
        if used_h + needed > avail && !laid.is_empty() {
            break;
        }
        used_h += needed;
        laid.push(LaidBubble { is_user: m.is_user, lines, w: bw, h: bh });
    }
    laid.reverse();

    let mut cy = bot_limit.saturating_sub(used_h).max(top_limit);
    let br_px = if pal.style == VisualStyle::Cyber { 10 } else { (22.0 * sf) as usize };

    for b in &laid {
        let bx = if b.is_user {
            (rect.x + rect.w - inner_pad).saturating_sub(b.w)
        } else {
            rect.x + inner_pad
        };
        let brect = Rect { x: bx, y: cy, w: b.w, h: b.h };
        if b.is_user {
            fill_glass_rect(
                pix, pitch, w, h, brect, br_px,
                blend_rgb(pal.pill_top, pal.accent, 65),
                blend_rgb(pal.pill_bot, pal.accent2, 50),
                pal.accent, pal.border_lo, 240, Some(pal.accent),
            );
        } else {
            fill_glass_rect(
                pix, pitch, w, h, brect, br_px,
                pal.pill_top, pal.pill_bot,
                pal.border_hi, pal.border_lo, 232, None,
            );
        }
        for (li, l) in b.lines.iter().enumerate() {
            let mut tx = (brect.x + bubble_pad_x) as i32;
            let ty = (brect.y + bubble_pad_y + li * line_h) as i32;
            if l.is_bullet {
                fill_circle_aa(pix, pitch, w, h, tx as f32 + 5.0 * sf, ty as f32 + px_msg * 0.56, 3.6 * sf, primary_glow, 240);
                tx += (18.0 * sf) as i32;
            }
            ui_text(
                pix, pitch, w, h, font, tx, ty, &l.text, px_msg, 0,
                l.is_heading, if b.is_user { pal.ink } else { pal.ink_sub },
            );
        }
        cy += b.h + bubble_gap;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_widget_card(
    pix: &mut [u32], pitch: usize, w: usize, h: usize, font: &[[u8; 8]; 128],
    pal: &Palette, rect: Rect, widget: &WidgetCard, idx: usize, card_r: usize, sf: f32,
) {
    let tint = if idx % 2 == 0 { pal.accent } else { pal.accent2 };
    fill_glass_rect(
        pix, pitch, w, h, rect, card_r,
        pal.card_top, pal.card_bot,
        blend_rgb(pal.border_hi, tint, 45), pal.border_lo, 235, Some(tint),
    );
    let wx = rect.x + (26.0 * sf) as usize;
    let wy = rect.y + (24.0 * sf) as usize;
    let cap_h = (26.0 * sf).round() as usize;
    fill_glass_rect(
        pix, pitch, w, h,
        Rect { x: wx, y: wy + 2, w: (6.0 * sf).round().max(4.0) as usize, h: cap_h },
        3, tint, tint, tint, tint, 255, None,
    );
    ui_text(
        pix, pitch, w, h, font,
        (wx + (18.0 * sf) as usize) as i32, wy as i32,
        &widget.title, 26.0 * sf, 0, true, pal.ink,
    );

    let badge_txt = if !widget.badge.is_empty() {
        widget.badge.as_str()
    } else if idx == 0 {
        "LIVE"
    } else {
        "AUTO"
    };
    let btw = ui_measure(badge_txt, 16.0 * sf, 1) as usize;
    let bp_w = btw + (22.0 * sf) as usize;
    let bp_h = (28.0 * sf).round() as usize;
    let bp = Rect {
        x: rect.x + rect.w.saturating_sub(bp_w + (22.0 * sf) as usize),
        y: wy,
        w: bp_w,
        h: bp_h,
    };
    fill_glass_rect(
        pix, pitch, w, h, bp, bp_h / 2,
        pal.pill_top, pal.pill_bot, blend_rgb(pal.border_lo, tint, 110), pal.border_lo, 210, None,
    );
    ui_text_centered(
        pix, pitch, w, h, font,
        (bp.x + bp.w / 2) as i32,
        (bp.y as f32 + (bp.h as f32 - 16.0 * sf) * 0.42) as i32,
        badge_txt, 16.0 * sf, 1, true, tint,
    );

    let btop = wy + (44.0 * sf) as usize;
    let footer_h = (32.0 * sf) as usize;
    let bavail = (rect.y + rect.h).saturating_sub(btop + footer_h + 8);
    let bline_h = (34.0 * sf).round() as usize;
    let bmax = (bavail / bline_h).max(1);
    let wlines = wrap_styled_lines(&widget.content, rect.w.saturating_sub((56.0 * sf) as usize) as i32, 22.0 * sf, bmax);
    for (li, l) in wlines.iter().enumerate() {
        ui_text(pix, pitch, w, h, font, wx as i32, (btop + li * bline_h) as i32, &l.text, 22.0 * sf, 0, false, pal.ink_sub);
    }
    if rect.h >= 130 {
        ui_text(
            pix, pitch, w, h, font,
            wx as i32, (rect.y + rect.h).saturating_sub((34.0 * sf) as usize) as i32,
            "轻点卡片 · 展开详情", 17.0 * sf, 0, false, pal.dim,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_quote_block(
    pix: &mut [u32], pitch: usize, w: usize, h: usize, font: &[[u8; 8]; 128],
    pal: &Palette, rect: Rect, block: &LayoutBlock, card_r: usize, sf: f32,
) {
    if pal.style != VisualStyle::Zen {
        fill_glass_rect(
            pix, pitch, w, h, rect, card_r,
            pal.card_top, pal.card_bot, pal.border_hi, pal.border_lo, 220, Some(pal.accent),
        );
    } else {
        // Ultra-serene hairline accent bar on Zen style
        let bar_w = (72.0 * sf) as i32;
        fill_rect(pix, pitch, w, h, (w as i32 - bar_w) / 2, rect.y as i32 + 12, bar_w, 3, pal.accent);
    }
    let cx = w as i32 / 2;
    let mut ty = rect.y + (28.0 * sf) as usize;
    if !block.title.is_empty() {
        ui_text_centered(pix, pitch, w, h, font, cx, ty as i32, &block.title, 20.0 * sf, 2, true, pal.accent);
        ty += (34.0 * sf) as usize;
    }
    let body = if !block.text.is_empty() { &block.text } else { "心如止水，一念生发。" };
    let lines = wrap_styled_lines(body, rect.w.saturating_sub(64) as i32, 27.0 * sf, 3);
    for (i, l) in lines.iter().enumerate() {
        ui_text_centered(pix, pitch, w, h, font, cx, (ty + i * (38.0 * sf) as usize) as i32, &l.text, 27.0 * sf, 0, false, pal.ink);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_action_pill(
    pix: &mut [u32], pitch: usize, w: usize, h: usize, font: &[[u8; 8]; 128],
    meta: &FrameMeta<'_>, pal: &Palette, rect: Rect, act: &QuickAction,
    idx: usize, size_mode: &str, pill_r: usize, sf: f32,
) {
    let is_active = meta.active_action == Some(idx);
    let dot_col = match idx % 3 {
        0 => pal.accent,
        1 => pal.accent2,
        _ => 0x00A8_55F7,
    };
    if is_active {
        paint_radial_glow(
            pix, pitch, w, h,
            (rect.x + rect.w / 2) as i32, (rect.y + rect.h / 2) as i32,
            (rect.w as i32 * 55 / 100).max(90), pal.accent, 85, pal.is_light,
        );
        fill_glass_rect(
            pix, pitch, w, h, rect, pill_r,
            pal.accent, pal.accent2, 0x00FF_FFFF, pal.accent, 255, Some(0x00FF_FFFF),
        );
    } else {
        fill_glass_rect(
            pix, pitch, w, h, rect, pill_r,
            pal.pill_top, pal.pill_bot,
            blend_rgb(pal.border_hi, dot_col, 65), pal.border_lo, 235, Some(dot_col),
        );
    }
    let fg = if is_active { 0x0002_060A } else { pal.ink };
    let px_label = match size_mode {
        "large" => 36.0 * sf,
        "compact" => 22.0 * sf,
        _ => 25.0 * sf,
    }
    .min((rect.h as f32) * 0.52);
    let lw = ui_measure(&act.label, px_label, 0);
    let total_w = lw + (24.0 * sf) as i32;
    let sx = (rect.x + rect.w / 2) as i32 - total_w / 2;
    let mid_y = (rect.y + rect.h / 2) as f32;
    fill_circle_aa(
        pix, pitch, w, h, sx as f32 + 5.0 * sf, mid_y,
        if size_mode == "large" { 6.0 * sf } else { 4.5 * sf },
        if is_active { 0x0002_060A } else { dot_col }, 255,
    );
    ui_text(
        pix, pitch, w, h, font,
        sx + (20.0 * sf) as i32, (mid_y - px_label * 0.56) as i32,
        &act.label, px_label, 0, true, fg,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_voice_bar(
    pix: &mut [u32], pitch: usize, w: usize, h: usize, font: &[[u8; 8]; 128],
    cfg: &PhoneUiConfig, meta: &FrameMeta<'_>, pal: &Palette, rect: Rect, variant: &str,
    primary_glow: u32, secondary_glow: u32, sf: f32,
) {
    let vs = meta.voice_status;
    let wake_word = vs
        .map(|s| s.wake_word.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if cfg.theme.persona_label.trim().is_empty() {
                "白泽"
            } else {
                cfg.theme.persona_label.as_str()
            }
        });
    let vstate = vs.map(|s| s.state.as_str()).unwrap_or("ptt");
    let wake_mode = vs.is_some_and(|s| s.mode == "wake");
    let awake_or_listening = meta.holding || matches!(vstate, "awake" | "listening");
    let recognizing = meta.live_line == Some("识别语音中…") || vstate == "recognizing";
    let speaking = vstate == "speaking";

    let cx = (rect.x + rect.w / 2) as i32;
    let cy = (rect.y + rect.h / 2) as i32;
    paint_radial_glow(
        pix, pitch, w, h, cx, cy, (w as i32) * 38 / 100,
        if awake_or_listening { pal.listen } else { primary_glow },
        if awake_or_listening { 96 } else if speaking { 60 } else { 36 },
        pal.is_light,
    );

    if variant == "orb" {
        let d = rect.h.min((164.0 * sf) as usize);
        let orb = Rect { x: (w.saturating_sub(d)) / 2, y: rect.y + (rect.h - d) / 2, w: d, h: d };
        let col = if awake_or_listening { pal.listen } else { primary_glow };
        fill_glass_rect(
            pix, pitch, w, h, orb, d / 2,
            blend_rgb(pal.pill_top, col, 45), pal.pill_bot,
            col, blend_rgb(pal.border_lo, col, 90), 245, Some(col),
        );
        let wave_w = (7 * 6 + 6 * 8) as usize;
        paint_waveform(
            pix, pitch, w, h,
            (w.saturating_sub(wave_w)) / 2, cy as usize,
            (52.0 * sf).round() as usize, col, secondary_glow, meta.phase,
            awake_or_listening || recognizing || speaking,
        );
        return;
    }

    let vd_r = if pal.style == VisualStyle::Cyber { (16.0 * sf) as usize } else { rect.h / 2 };
    let (vd_top, vd_bot, vd_border, vd_sheen) = if awake_or_listening {
        (0x003B_1709, 0x001E_0A05, pal.listen, pal.listen)
    } else {
        (
            blend_rgb(pal.pill_top, primary_glow, 22),
            pal.pill_bot,
            blend_rgb(primary_glow, secondary_glow, 110),
            primary_glow,
        )
    };
    fill_glass_rect(
        pix, pitch, w, h, rect, vd_r,
        vd_top, vd_bot, vd_border, blend_rgb(pal.border_lo, vd_border, 90), 242, Some(vd_sheen),
    );
    let px_voice = (25.0 * sf).min((rect.h as f32) * 0.44);
    let voice_label: String = if meta.holding {
        "正在聆听 · 松开发送语音".into()
    } else if vstate == "listening" {
        "正在聆听 · 说完自动发送".into()
    } else if vstate == "awake" {
        format!("{wake_word}已唤醒 · 请直接说话")
    } else if recognizing {
        "识别语音中 · 请稍候".into()
    } else if speaking {
        format!("{wake_word}播报中 · 按住可打断")
    } else if meta.thinking {
        format!("{wake_word}思考中 · 说话可排队")
    } else if wake_mode {
        format!("说「{wake_word}」唤醒 · 或按住说话")
    } else {
        format!("按住说话 · 随时呼叫{wake_word}")
    };
    let wave_w = (7 * 6 + 6 * 8) as usize;
    let vtw = ui_measure(&voice_label, px_voice, 0) as usize;
    let group_w = wave_w + (24.0 * sf) as usize + vtw;
    let group_x = rect.x + rect.w.saturating_sub(group_w) / 2;
    paint_waveform(
        pix, pitch, w, h,
        group_x, cy as usize, (46.0 * sf).round() as usize,
        if awake_or_listening { pal.listen } else { primary_glow },
        if awake_or_listening { 0x00EB_3300 } else { secondary_glow },
        meta.phase, awake_or_listening || recognizing || speaking,
    );
    ui_text(
        pix, pitch, w, h, font,
        (group_x + wave_w + (24.0 * sf) as usize) as i32,
        (cy as f32 - px_voice * 0.56) as i32,
        &voice_label, px_voice, 0, true,
        if awake_or_listening {
            pal.listen
        } else if recognizing || speaking {
            primary_glow
        } else {
            pal.ink
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn render_reply_sheet(
    pix: &mut [u32], pitch: usize, w: usize, h: usize, font: &[[u8; 8]; 128],
    cfg: &PhoneUiConfig, meta: &FrameMeta<'_>, pal: &Palette,
    sheet: Rect, dp: Rect, reply: &str, primary_glow: u32, sf: f32,
) {
    let r = if pal.style == VisualStyle::Cyber { (16.0 * sf) as usize } else { (38.0 * sf) as usize };
    fill_glass_rect(
        pix, pitch, w, h, sheet, r,
        pal.card_top, pal.card_bot, primary_glow, pal.border_hi, 253, Some(primary_glow),
    );
    // Top modal drag-handle pill
    let handle_w = (88.0 * sf).round() as usize;
    let handle_h = 6usize;
    fill_glass_rect(
        pix, pitch, w, h,
        Rect { x: sheet.x + sheet.w.saturating_sub(handle_w) / 2, y: sheet.y + 14, w: handle_w, h: handle_h },
        3, pal.border_hi, pal.border_hi, pal.border_hi, pal.border_hi, 180, None,
    );

    let hdr_mid = dp.y + dp.h / 2;
    fill_circle_aa(pix, pitch, w, h, (sheet.x + (32.0 * sf) as usize) as f32, hdr_mid as f32, 6.5 * sf, primary_glow, 255);
    let hdr_title = format!("{} · {}", cfg.theme.persona_label, meta.telemetry.model_tag);
    ui_text(
        pix, pitch, w, h, font,
        (sheet.x + (52.0 * sf) as usize) as i32,
        (hdr_mid as f32 - 27.0 * sf * 0.56) as i32,
        &hdr_title, 27.0 * sf, 0, true, primary_glow,
    );
    fill_glass_rect(
        pix, pitch, w, h, dp, dp.h / 2,
        pal.pill_top, pal.pill_bot, primary_glow, pal.border_hi, 245, Some(primary_glow),
    );
    let dp_px = (22.0 * sf).min((dp.h as f32) * 0.54);
    ui_text_centered(
        pix, pitch, w, h, font,
        (dp.x + dp.w / 2) as i32,
        (dp.y as f32 + (dp.h as f32 - dp_px) * 0.44) as i32,
        "X 收起", dp_px, 1, true, pal.ink,
    );

    let div_y = dp.y + dp.h + (16.0 * sf) as usize;
    fill_rect(pix, pitch, w, h, (sheet.x + (28.0 * sf) as usize) as i32, div_y as i32, sheet.w.saturating_sub((56.0 * sf) as usize) as i32, 1, pal.border_lo);

    let mut body_y = div_y + (20.0 * sf) as usize;
    if let Some(pe) = meta.prompt_echo {
        let clipped: String = format!("问：{pe}").chars().take(34).collect();
        ui_text(pix, pitch, w, h, font, (sheet.x + (30.0 * sf) as usize) as i32, body_y as i32, &clipped, 20.0 * sf, 0, false, pal.dim);
        body_y += (38.0 * sf) as usize;
    }

    let footer_h = (54.0 * sf).round() as usize;
    let px_body = 26.0 * sf;
    let line_h = (42.0 * sf).round() as usize;
    let avail_h = (sheet.y + sheet.h).saturating_sub(body_y + footer_h);
    let styled = wrap_styled_lines(reply, sheet.w.saturating_sub((64.0 * sf) as usize) as i32, px_body, (avail_h / line_h).max(2));
    for (i, line) in styled.iter().enumerate() {
        let ly = body_y + i * line_h;
        let mut tx = (sheet.x + (30.0 * sf) as usize) as i32;
        if line.is_bullet {
            fill_circle_aa(pix, pitch, w, h, tx as f32 + 6.0 * sf, ly as f32 + px_body * 0.56, 4.2 * sf, primary_glow, 240);
            tx += (22.0 * sf) as i32;
        }
        ui_text(pix, pitch, w, h, font, tx, ly as i32, &line.text, px_body, 0, line.is_heading, if line.is_heading { pal.ink } else { pal.ink_sub });
    }

    let hint_y = sheet.y + sheet.h.saturating_sub((38.0 * sf).round() as usize);
    ui_text_centered(
        pix, pitch, w, h, font,
        (sheet.x + sheet.w / 2) as i32,
        hint_y as i32,
        "轻点「收起」或空白处关闭浮窗", 18.0 * sf, 0, false, pal.dim,
    );
}

#[allow(clippy::too_many_arguments)]
fn render_approval_modal(
    pix: &mut [u32], pitch: usize, w: usize, h: usize, font: &[[u8; 8]; 128],
    pal: &Palette, layout: &PhoneLayout, ap: &ApprovalPrompt,
    pad: usize, card_r: usize, sf: f32,
) {
    let cx = w as i32 / 2;
    let modal_y = h * 34 / 100;
    let modal_h = h * 40 / 100;
    let modal = Rect { x: pad, y: modal_y, w: w.saturating_sub(pad * 2), h: modal_h };
    fill_glass_rect(pix, pitch, w, h, modal, card_r, 0x001B_1412, 0x000E_0A0A, pal.warn, pal.border_lo, 248, Some(pal.warn));
    ui_text_centered(pix, pitch, w, h, font, cx, (modal_y + (44.0 * sf) as usize) as i32, &ap.title, 34.0 * sf, 0, true, pal.warn);
    ui_text_centered(pix, pitch, w, h, font, cx, (modal_y + (110.0 * sf) as usize) as i32, &ap.detail, 26.0 * sf, 0, false, pal.ink);
    fill_glass_rect(pix, pitch, w, h, layout.reject_rect, layout.reject_rect.h / 2, 0x007F_1D1D, 0x0045_0A0A, 0x00EF_4444, 0x007F_1D1D, 245, None);
    ui_text_centered(pix, pitch, w, h, font, (layout.reject_rect.x + layout.reject_rect.w / 2) as i32, (layout.reject_rect.y as f32 + (layout.reject_rect.h as f32 - 25.0 * sf) * 0.44) as i32, "拒绝", 25.0 * sf, 0, true, 0x00FE_E2E2);
    fill_glass_rect(pix, pitch, w, h, layout.approve_rect, layout.approve_rect.h / 2, pal.accent, pal.accent2, 0x00FF_FFFF, pal.accent, 255, None);
    ui_text_centered(pix, pitch, w, h, font, (layout.approve_rect.x + layout.approve_rect.w / 2) as i32, (layout.approve_rect.y as f32 + (layout.approve_rect.h as f32 - 25.0 * sf) * 0.44) as i32, "确认执行", 25.0 * sf, 0, true, 0x0002_060A);
}

// ============================================================================
// Live Phone Shell Runtime & Synchronous UDS Client
// ============================================================================

#[derive(Debug, Default)]
struct LiveAgentState {
    busy: bool,
    active_action: Option<usize>,
    prompt_echo: Option<String>,
    live_line: Option<String>,
    reply_body: Option<String>,
    tool_status: Option<String>,
    queued_voice_prompt: Option<String>,
    ui_reload_pending: bool,
    chat_reload_pending: bool,
    dirty: bool,
}

const DEFAULT_VOICE_DIR: &str = "/run/aginx-voice";

/// Live Phone Shell runtime wired into `aginx-term`'s DRM event loop.
pub struct PhoneShellRuntime {
    pub home_dir: PathBuf,
    pub socket_path: PathBuf,
    pub net_warn_path: PathBuf,
    pub voice_dir: PathBuf,
    pub cfg: PhoneUiConfig,
    pub telemetry: DeviceTelemetry,
    pub chat_history: Vec<ChatMessage>,
    pub last_layout: Option<PhoneLayout>,
    pub voice_status: Option<VoiceLiveStatus>,
    shared: Arc<Mutex<LiveAgentState>>,
    last_fs_check: Instant,
    last_net_check: Instant,
    last_tel_check: Instant,
    last_voice_state_check: Option<Instant>,
    last_net_warn: Option<String>,
    voice_marker_at: Option<Instant>,
    recognizing_until: Option<Instant>,
    voice_notice_until: Option<Instant>,
    screen_wake_pending: bool,
}

impl PhoneShellRuntime {
    pub fn new(home_dir: PathBuf, socket_path: PathBuf) -> Self {
        Self::with_paths(
            home_dir,
            socket_path,
            PathBuf::from(WARN_NET_PATH),
            PathBuf::from(DEFAULT_VOICE_DIR),
        )
    }

    pub fn with_paths(
        home_dir: PathBuf,
        socket_path: PathBuf,
        net_warn_path: PathBuf,
        voice_dir: PathBuf,
    ) -> Self {
        let cfg = PhoneUiConfig::load(&home_dir);
        let telemetry = DeviceTelemetry::sample(&home_dir);
        let chat_history = load_recent_chat_history(&home_dir, 8);
        let last_net_warn = read_net_warning(&net_warn_path);
        Self {
            home_dir,
            socket_path,
            net_warn_path,
            voice_dir,
            cfg,
            telemetry,
            chat_history,
            last_layout: None,
            voice_status: None,
            shared: Arc::new(Mutex::new(LiveAgentState::default())),
            last_fs_check: Instant::now(),
            last_net_check: Instant::now(),
            last_tel_check: Instant::now(),
            last_voice_state_check: None,
            last_net_warn,
            voice_marker_at: None,
            recognizing_until: None,
            voice_notice_until: None,
            screen_wake_pending: false,
        }
    }

    /// True while voice wake/listening/recognizing/speaking is active so the
    /// bottom waveform stays animated smoothly.
    #[cfg(test)]
    pub fn is_voice_active(&self) -> bool {
        self.voice_status.as_ref().is_some_and(|s| {
            matches!(
                s.state.as_str(),
                "awake" | "listening" | "recognizing" | "speaking"
            )
        })
    }

    /// Consumes a one-shot screen-wake flag raised when hands-free wake word
    /// triggers or a voice utterance arrives while the OLED is blanked.
    pub fn take_screen_wake(&mut self) -> bool {
        std::mem::take(&mut self.screen_wake_pending)
    }

    pub fn is_active(&self) -> bool {
        if std::env::var("BAIZE_PHONE_UI").as_deref() == Ok("1") {
            return true;
        }
        self.home_dir.join("ui").is_dir() || self.socket_path.exists()
    }

    fn ensure_voice_marker(&mut self) {
        if !self.is_active() {
            return;
        }
        let due = self
            .voice_marker_at
            .map_or(true, |t| t.elapsed() >= Duration::from_secs(10));
        if due {
            self.voice_marker_at = Some(Instant::now());
            let marker = self.voice_dir.join("phone_ui");
            let _ = fs::create_dir_all(&self.voice_dir);
            let _ = fs::write(&marker, "1\n");
        }
    }

    pub fn show_notice(&mut self, msg: &str) {
        if let Ok(mut st) = self.shared.lock() {
            if !st.busy {
                st.live_line = Some(msg.to_string());
                st.dirty = true;
            }
        }
        self.voice_notice_until = Some(Instant::now() + Duration::from_secs(4));
    }

    /// Force reload `/home/ui/` configuration (e.g. after Web Desktop deletes or installs an app).
    pub fn reload_ui_config(&mut self) {
        self.cfg = PhoneUiConfig::load(&self.home_dir);
        self.telemetry = DeviceTelemetry::sample(&self.home_dir);
    }

    /// Dismiss any active reply overlay state (called from Web Desktop `window.baize.dismissReply()`).
    pub fn dismiss_reply(&mut self) {
        if let Ok(mut st) = self.shared.lock() {
            st.reply_body = None;
            st.prompt_echo = None;
            st.live_line = None;
            st.dirty = true;
        }
    }

    /// Live JSON telemetry + voice + reply snapshot pushed to fullscreen Web Desktop (`window.baize.sys()`).
    pub fn web_sys_snapshot(&self, time: &str, date: &str, boot_net_ok: bool) -> serde_json::Value {
        let net = live_net_ok(boot_net_ok, &self.net_warn_path);
        let (busy, prompt_echo, reply_body, live_line) = self
            .shared
            .lock()
            .map(|st| {
                (
                    st.busy,
                    st.prompt_echo.clone().unwrap_or_default(),
                    st.reply_body.clone().unwrap_or_default(),
                    st.live_line.clone().unwrap_or_default(),
                )
            })
            .unwrap_or_default();
        let persona_label = self
            .voice_status
            .as_ref()
            .map(|v| v.wake_word.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.cfg.theme.title.clone());
        let wake_word = persona_label.clone();
        let voice_state = self
            .voice_status
            .as_ref()
            .map(|v| v.state.as_str())
            .unwrap_or("standby");
        let voice_mode = self
            .voice_status
            .as_ref()
            .map(|v| v.mode.as_str())
            .unwrap_or("wake");
        serde_json::json!({
            "time": time,
            "date": date,
            "battery_pct": self.telemetry.battery_pct,
            "charging": self.telemetry.charging,
            "net": net,
            "knowledge_count": self.telemetry.knowledge_count,
            "today_turns": self.telemetry.today_turns,
            "model_tag": self.telemetry.model_tag,
            "persona_label": persona_label,
            "wake_word": wake_word,
            "voice_state": voice_state,
            "voice_mode": voice_mode,
            "busy": busy,
            "prompt_echo": prompt_echo,
            "reply_body": reply_body,
            "live_line": live_line,
        })
    }

    fn poll_voice_state(&mut self) -> bool {
        let due = self
            .last_voice_state_check
            .map_or(true, |t| t.elapsed() >= Duration::from_millis(120));
        if !due {
            return false;
        }
        self.last_voice_state_check = Some(Instant::now());
        let state_path = self.voice_dir.join("state");
        let parsed = fs::read_to_string(&state_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .map(|v| VoiceLiveStatus {
                mode: v
                    .get("mode")
                    .and_then(|s| s.as_str())
                    .unwrap_or("ptt")
                    .to_string(),
                state: v
                    .get("state")
                    .and_then(|s| s.as_str())
                    .unwrap_or("ptt")
                    .to_string(),
                wake_word: v
                    .get("wake_word")
                    .and_then(|s| s.as_str())
                    .unwrap_or("白泽")
                    .to_string(),
            });
        if parsed != self.voice_status {
            let became_awake = parsed
                .as_ref()
                .is_some_and(|s| matches!(s.state.as_str(), "awake" | "listening"));
            let was_awake = self
                .voice_status
                .as_ref()
                .is_some_and(|s| matches!(s.state.as_str(), "awake" | "listening"));
            if became_awake && !was_awake {
                self.screen_wake_pending = true;
            }
            self.voice_status = parsed;
            return true;
        }
        false
    }

    fn poll_voice_heard(&mut self) -> bool {
        let heard = self.voice_dir.join("heard");
        if !heard.exists() {
            return false;
        }
        let claimed = self.voice_dir.join("heard.reading");
        if fs::rename(&heard, &claimed).is_err() {
            return false;
        }
        let raw = fs::read_to_string(&claimed).ok();
        let _ = fs::remove_file(&claimed);
        let Some(raw) = raw else {
            return false;
        };
        let Ok(v) = serde_json::from_str::<Value>(&raw) else {
            return false;
        };
        self.recognizing_until = None;
        if let Some(text) = v.get("text").and_then(|s| s.as_str()).map(str::trim) {
            if !text.is_empty() {
                self.voice_notice_until = None;
                self.screen_wake_pending = true;
                self.trigger_voice_prompt(text);
                return true;
            }
        }
        if let Some(err) = v.get("error").and_then(|s| s.as_str()).map(str::trim) {
            if !err.is_empty() {
                if let Ok(mut st) = self.shared.lock() {
                    if !st.busy {
                        st.live_line = Some(err.to_string());
                        st.dirty = true;
                    }
                }
                self.voice_notice_until = Some(Instant::now() + Duration::from_secs(3));
                return true;
            }
        }
        false
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        self.ensure_voice_marker();
        if self.poll_voice_state() {
            changed = true;
        }
        if self.poll_voice_heard() {
            changed = true;
        }
        // Drain 1-slot queued follow-up voice prompt once current agent turn completes
        let next_queued = self.shared.lock().ok().and_then(|mut st| {
            if !st.busy {
                st.queued_voice_prompt.take()
            } else {
                None
            }
        });
        if let Some(prompt) = next_queued {
            self.trigger_voice_prompt(&prompt);
            changed = true;
        }
        if let Some(until) = self.recognizing_until {
            if Instant::now() >= until {
                self.recognizing_until = None;
                if let Ok(mut st) = self.shared.lock() {
                    if !st.busy && st.live_line.as_deref() == Some("识别语音中…") {
                        st.live_line = Some("语音服务未响应，请重试".into());
                        st.dirty = true;
                    }
                }
                self.voice_notice_until = Some(Instant::now() + Duration::from_secs(3));
                changed = true;
            }
        }
        if let Some(until) = self.voice_notice_until {
            if Instant::now() >= until {
                self.voice_notice_until = None;
                if let Ok(mut st) = self.shared.lock() {
                    if !st.busy && st.reply_body.is_none() {
                        st.live_line = None;
                        st.dirty = true;
                    }
                }
                changed = true;
            }
        }
        let mut need_reload = false;
        let mut need_chat = false;
        if let Ok(mut st) = self.shared.lock() {
            if st.dirty {
                st.dirty = false;
                changed = true;
            }
            if st.ui_reload_pending {
                st.ui_reload_pending = false;
                need_reload = true;
            }
            if st.chat_reload_pending {
                st.chat_reload_pending = false;
                need_chat = true;
            }
        }
        if need_chat {
            self.chat_history = load_recent_chat_history(&self.home_dir, 8);
            changed = true;
        }
        if self.last_net_check.elapsed() >= Duration::from_secs(2) {
            self.last_net_check = Instant::now();
            let cur_warn = read_net_warning(&self.net_warn_path);
            if cur_warn != self.last_net_warn {
                self.last_net_warn = cur_warn;
                changed = true;
            }
        }
        if self.last_tel_check.elapsed() >= Duration::from_secs(10) {
            self.last_tel_check = Instant::now();
            let fresh_tel = DeviceTelemetry::sample(&self.home_dir);
            if fresh_tel.battery_pct != self.telemetry.battery_pct
                || fresh_tel.charging != self.telemetry.charging
                || fresh_tel.knowledge_count != self.telemetry.knowledge_count
                || fresh_tel.today_turns != self.telemetry.today_turns
                || fresh_tel.uptime_label != self.telemetry.uptime_label
            {
                self.telemetry = fresh_tel;
                changed = true;
            }
        }
        if need_reload || self.last_fs_check.elapsed() >= Duration::from_secs(3) {
            self.last_fs_check = Instant::now();
            let fresh = PhoneUiConfig::load(&self.home_dir);
            if fresh.theme != self.cfg.theme
                || fresh.layout != self.cfg.layout
                || fresh.actions != self.cfg.actions
                || fresh.widgets != self.cfg.widgets
                || fresh.fell_back != self.cfg.fell_back
            {
                self.cfg = fresh;
                changed = true;
            }
        }
        changed
    }

    /// True when the full-modal floating Reply Sheet is currently displayed above the home screen.
    pub fn is_reply_overlay_open(&self) -> bool {
        if self.cfg.layout.has_chat_feed() {
            return false;
        }
        self.shared
            .lock()
            .map(|st| st.reply_body.is_some())
            .unwrap_or(false)
    }

    pub fn hit_action(&self, x: usize, y: usize) -> Option<(usize, QuickAction)> {
        if self.is_reply_overlay_open() {
            return None;
        }
        let layout = self.last_layout.as_ref()?;
        for (i, r) in layout.action_rects.iter().enumerate() {
            if r.contains(x, y) {
                return self.cfg.actions.get(i).cloned().map(|a| (i, a));
            }
        }
        None
    }

    pub fn hit_widget_action(&self, x: usize, y: usize) -> Option<QuickAction> {
        if self.is_reply_overlay_open() {
            return None;
        }
        if let Ok(st) = self.shared.lock() {
            if st.busy {
                return None;
            }
        }
        let layout = self.last_layout.as_ref()?;
        for (i, r) in layout.widget_rects.iter().enumerate() {
            if r.contains(x, y) {
                if let Some(w) = self.cfg.widgets.get(i) {
                    let prompt = if !w.action_prompt.trim().is_empty() {
                        w.action_prompt.clone()
                    } else {
                        format!("请围绕「{}」给我一份简明最新进展", w.title)
                    };
                    return Some(QuickAction {
                        key: w.id.clone(),
                        label: w.title.clone(),
                        prompt,
                        app: String::new(),
                    });
                }
            }
        }
        None
    }

    /// Strict modal touch capture for the floating Reply Sheet.
    ///
    /// When the overlay is open, ALWAYS returns `true` so touches NEVER click through
    /// to underlying `action_grid`, `widgets`, or `voice_bar` buttons.
    /// - Tapping the `X 收起` pill (with generous thumb padding) always dismisses.
    /// - When idle (`!busy`), tapping anywhere (sheet or dimmed backdrop) dismisses.
    pub fn handle_reply_overlay_tap(&mut self, x: usize, y: usize) -> bool {
        if !self.is_reply_overlay_open() {
            return false;
        }
        let hit_dismiss = self.last_layout.as_ref().map_or(false, |l| {
            let pad = 28usize;
            let x0 = l.dismiss_pill.x.saturating_sub(pad);
            let y0 = l.dismiss_pill.y.saturating_sub(pad);
            x >= x0
                && x <= l.dismiss_pill.x + l.dismiss_pill.w + pad
                && y >= y0
                && y <= l.dismiss_pill.y + l.dismiss_pill.h + pad
        });
        if let Ok(mut st) = self.shared.lock() {
            if st.reply_body.is_some() && (hit_dismiss || !st.busy) {
                st.reply_body = None;
                st.prompt_echo = None;
                st.live_line = None;
                st.dirty = true;
            }
        }
        true
    }

    /// Hit-test the declarative bottom Voice Bar / Voice Orb with generous thumb padding.
    pub fn hit_voice_bar(&self, x: usize, y: usize) -> bool {
        let Some(r) = self.last_layout.as_ref().and_then(|l| l.voice_dock) else {
            return false;
        };
        let pad_x = 24usize;
        let pad_y = 20usize;
        let x0 = r.x.saturating_sub(pad_x);
        let y0 = r.y.saturating_sub(pad_y);
        x >= x0 && x <= r.x + r.w + pad_x && y >= y0 && y <= r.y + r.h + pad_y
    }

    pub fn on_voice_hold_start(&mut self) {
        self.recognizing_until = None;
        self.voice_notice_until = None;
        let _ = fs::remove_file(self.voice_dir.join("speak"));
        if let Ok(mut st) = self.shared.lock() {
            if !st.busy {
                st.live_line = Some("正在聆听，松开即可发送…".into());
                st.dirty = true;
            }
        }
    }

    pub fn on_voice_released(&mut self) {
        self.voice_notice_until = None;
        self.recognizing_until = Some(Instant::now() + Duration::from_secs(12));
        if let Ok(mut st) = self.shared.lock() {
            if !st.busy {
                st.live_line = Some("识别语音中…".into());
                st.dirty = true;
            }
        }
    }

    pub fn trigger_action(&mut self, idx: Option<usize>, act: &QuickAction) {
        self.trigger_prompt_inner(idx, &act.label, &act.prompt, false);
    }

    pub fn trigger_voice_prompt(&mut self, text: &str) {
        let trimmed = text.trim();
        if trimmed == "取消排队" {
            if let Ok(mut st) = self.shared.lock() {
                st.queued_voice_prompt = None;
                st.live_line = Some("已取消排队指令".into());
                st.dirty = true;
            }
            return;
        }
        // 0-LLM 极速本地快车道（借鉴 dsh-skydive-win/instant.mjs）：纯本机可立即完成的
        // 独立短指令（字号/风格/明暗/时间/电量/朗读开关/打开或退出已有微应用）<20ms 直接生效，不走大模型。
        if let Some((reply, should_speak, show_sheet)) = self.try_instant_local_command_ex(trimmed) {
            if let Ok(mut st) = self.shared.lock() {
                st.prompt_echo = Some(trimmed.to_string());
                st.live_line = Some(reply.clone());
                if show_sheet && !self.cfg.layout.has_chat_feed() {
                    st.reply_body = Some(reply.clone());
                } else {
                    st.reply_body = None;
                }
                st.dirty = true;
            }
            self.voice_notice_until = Some(Instant::now() + Duration::from_secs(4));
            if should_speak {
                let _ = fs::create_dir_all(&self.voice_dir);
                let tmp = self.voice_dir.join("speak.tmp");
                let dst = self.voice_dir.join("speak");
                if fs::write(&tmp, reply.as_bytes()).is_ok() {
                    let _ = fs::rename(&tmp, &dst);
                }
            }
            return;
        }
        if let Ok(mut st) = self.shared.lock() {
            if st.busy {
                st.queued_voice_prompt = Some(trimmed.to_string());
                let preview: String = trimmed.chars().take(14).collect();
                st.live_line = Some(format!("已排队：{preview}"));
                st.dirty = true;
                return;
            }
        }
        let short: String = trimmed.chars().take(18).collect();
        let label = if trimmed.chars().count() > 18 {
            format!("「{short}…」")
        } else {
            format!("「{short}」")
        };
        self.trigger_prompt_inner(None, &label, trimmed, true);
    }

    /// 0-LLM 本地快车道：返回 `(reply, should_speak, show_reply_sheet)`。
    pub fn try_instant_local_command_ex(&mut self, raw: &str) -> Option<(String, bool, bool)> {
        let clean: String = raw
            .chars()
            .filter(|c| {
                !c.is_whitespace()
                    && !matches!(c, '，' | ',' | '。' | '.' | '！' | '!' | '？' | '?' | '、')
            })
            .collect();
        if clean.is_empty() || clean.chars().count() > 14 {
            return None;
        }

        // 0a. 极速退出当前微应用 / 恢复主屏（写 /home/ui/.open_app -> DitingHost::poll 毫秒级关闭）
        if matches!(
            clean.as_str(),
            "恢复主屏" | "回到主屏" | "回主屏" | "返回主屏" | "退出游戏" | "关闭游戏" | "退出微应用" | "退出应用"
        ) {
            self.write_open_app_signal(&json!({ "close": true }));
            return Some(("已回到主屏。".into(), true, false));
        }

        // 0b. 极速打开已安装微应用（如「打开数独」「玩数独」「打开极速飞车」「数独」；
        //     仅当明确是打开/玩/直接叫名且不含「做/写/改/加/删」创作动词时走 0-LLM 秒开）
        let is_create_or_edit = ["做", "写", "改", "换", "删", "去", "加", "造", "新"]
            .iter()
            .any(|k| clean.contains(k));
        if !is_create_or_edit {
            let target_name = clean
                .strip_prefix("打开")
                .or_else(|| clean.strip_prefix("玩一下"))
                .or_else(|| clean.strip_prefix("玩个"))
                .or_else(|| clean.strip_prefix("玩"))
                .or_else(|| clean.strip_prefix("启动"))
                .or_else(|| clean.strip_prefix("进入"))
                .unwrap_or(clean.as_str())
                .trim_end_matches("小游戏")
                .trim_end_matches("游戏");
            if !target_name.is_empty() && target_name.chars().count() >= 2 {
                let fresh = PhoneUiConfig::load(&self.home_dir);
                if let Some(act) = fresh.actions.iter().find(|a| {
                    !a.app.is_empty()
                        && (a.label == target_name
                            || a.app.eq_ignore_ascii_case(target_name)
                            || a.label.contains(target_name)
                            || target_name.contains(&a.label))
                }) {
                    let app_id = act.app.clone();
                    let label = act.label.clone();
                    self.cfg = fresh;
                    self.write_open_app_signal(&json!({ "app": app_id, "title": label }));
                    return Some((format!("正在打开{label}。"), true, false));
                }
            }
        }

        self.try_instant_local_command(raw)
            .map(|(msg, speak)| (msg, speak, true))
    }

    fn write_open_app_signal(&self, payload: &Value) {
        let ui_dir = self.home_dir.join("ui");
        let _ = fs::create_dir_all(&ui_dir);
        let tmp = ui_dir.join(".open_app.tmp");
        let dst = ui_dir.join(".open_app");
        if let Ok(s) = serde_json::to_string(payload) {
            if fs::write(&tmp, s.as_bytes()).is_ok() {
                let _ = fs::rename(&tmp, &dst);
            }
        }
    }

    /// 0-LLM 本地快车道：仅匹配独立短指令（≤14 字且不含多步连接词），直接修改
    /// `/home/ui/{theme,voice}.toml` 或读取本机实时状态并立刻热重载。
    pub fn try_instant_local_command(&mut self, raw: &str) -> Option<(String, bool)> {
        let clean: String = raw
            .chars()
            .filter(|c| {
                !c.is_whitespace()
                    && !matches!(c, '，' | ',' | '。' | '.' | '！' | '!' | '？' | '?' | '、')
            })
            .collect();
        if clean.is_empty() || clean.chars().count() > 14 {
            return None;
        }
        // 多步复合句一律交给大模型，绝不误截
        for multi in ["然后", "并且", "顺便", "接着", "再帮", "帮我写", "游戏", "晨报", "天气"] {
            if clean.contains(multi) {
                return None;
            }
        }

        // 1. 本地时间直报
        if matches!(
            clean.as_str(),
            "现在几点" | "现在几点了" | "几点了" | "几点" | "看下时间" | "看看时间" | "报时"
        ) {
            let tz = std::env::var("TZ")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| fs::read_to_string("/etc/TZ").ok().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "CST-8".to_string());
            let clk = crate::read_clock(&tz);
            let spoken = clk.time.replace(':', "点");
            return Some((format!("现在是 {spoken} 分（{}）。", clk.date), true));
        }

        // 2. 电量直报
        if matches!(
            clean.as_str(),
            "电量多少" | "还有多少电" | "电量" | "看看电量" | "看下电量" | "电池多少"
        ) {
            self.telemetry = DeviceTelemetry::sample(&self.home_dir);
            let msg = match self.telemetry.battery_pct {
                Some(pct) if self.telemetry.charging => format!("当前电量 {pct}%，正在充电。"),
                Some(pct) => format!("当前电量 {pct}%。"),
                None => "暂时读不到电池电量。".into(),
            };
            return Some((msg, true));
        }

        // 3. 全局字号秒调（font_scale）
        let is_font = clean.contains("字号") || clean.contains("字体") || clean.contains("字调");
        if is_font {
            let cur = self.cfg.effective_font_scale();
            let target = if clean.contains("恢复") || clean.contains("默认") || clean.contains("重置") {
                Some(1.0f32)
            } else if clean.contains("放大") || clean.contains("调大") || clean.contains("大一点") || clean.contains("变大") {
                Some((cur + 0.15).min(1.65))
            } else if clean.contains("缩小") || clean.contains("调小") || clean.contains("小一点") || clean.contains("变小") {
                Some((cur - 0.15).max(0.8))
            } else {
                None
            };
            if let Some(next_scale) = target {
                let rounded = (next_scale * 100.0).round() / 100.0;
                if self.patch_toml_kv("theme.toml", "font_scale", toml::Value::Float(rounded as f64)).is_ok() {
                    let _ = self.remove_toml_key("layout.toml", "font_scale");
                    self.cfg = PhoneUiConfig::load(&self.home_dir);
                    return Some((format!("已将全局字号调为 {:.2} 倍。", rounded), true));
                }
            }
        }

        // 4. 视觉风格 / 明暗模式秒切
        let style_hit = if clean.contains("禅意") {
            Some(("zen", "禅意"))
        } else if clean.contains("赛博") {
            Some(("cyber", "赛博"))
        } else if clean.contains("极光") {
            Some(("aurora", "极光"))
        } else {
            None
        };
        if let Some((style_key, style_cn)) = style_hit {
            if clean.contains("切") || clean.contains("换") || clean.contains("模式") || clean.contains("风格") {
                if self.patch_toml_kv("theme.toml", "style", toml::Value::String(style_key.into())).is_ok() {
                    let _ = self.patch_toml_kv("layout.toml", "style", toml::Value::String(style_key.into()));
                    self.cfg = PhoneUiConfig::load(&self.home_dir);
                    return Some((format!("已切换为{style_cn}风格。"), true));
                }
            }
        }
        if matches!(clean.as_str(), "浅色模式" | "亮色模式" | "切浅色模式" | "换成浅色模式" | "白色主题") {
            if self.patch_toml_kv("theme.toml", "mode", toml::Value::String("light".into())).is_ok() {
                self.cfg = PhoneUiConfig::load(&self.home_dir);
                return Some(("已切换为浅色模式。".into(), true));
            }
        }
        if matches!(clean.as_str(), "深色模式" | "暗色模式" | "切深色模式" | "换成深色模式" | "黑色主题") {
            if self.patch_toml_kv("theme.toml", "mode", toml::Value::String("dark".into())).is_ok() {
                self.cfg = PhoneUiConfig::load(&self.home_dir);
                return Some(("已切换为深色模式。".into(), true));
            }
        }

        // 5. 语音开关秒切（/home/ui/voice.toml 热重载）
        if matches!(clean.as_str(), "关闭自动朗读" | "关闭语音播报" | "静音播报" | "不要朗读") {
            if self.patch_toml_kv("voice.toml", "auto_speak", toml::Value::Boolean(false)).is_ok() {
                return Some(("已关闭语音自动朗读。".into(), false));
            }
        }
        if matches!(clean.as_str(), "开启自动朗读" | "打开自动朗读" | "开启语音播报") {
            if self.patch_toml_kv("voice.toml", "auto_speak", toml::Value::Boolean(true)).is_ok() {
                return Some(("已开启语音自动朗读。".into(), true));
            }
        }
        if matches!(clean.as_str(), "切回按住说话" | "关闭语音唤醒" | "关闭唤醒模式") {
            if self.patch_toml_kv("voice.toml", "mode", toml::Value::String("ptt".into())).is_ok() {
                return Some(("已切回按住说话模式。".into(), true));
            }
        }
        if matches!(clean.as_str(), "开启语音唤醒" | "打开语音唤醒" | "切回唤醒模式") {
            if self.patch_toml_kv("voice.toml", "mode", toml::Value::String("wake".into())).is_ok() {
                return Some(("已开启免手触语音唤醒。".into(), true));
            }
        }

        None
    }

    fn patch_toml_kv(&self, rel: &str, key: &str, val: toml::Value) -> Result<(), String> {
        let ui_dir = self.home_dir.join("ui");
        fs::create_dir_all(&ui_dir).map_err(|e| e.to_string())?;
        let path = ui_dir.join(rel);
        let mut table = fs::read_to_string(&path)
            .ok()
            .and_then(|s| toml::from_str::<toml::Table>(&s).ok())
            .unwrap_or_default();
        table.insert(key.to_string(), val);
        let out = toml::to_string_pretty(&table).map_err(|e| e.to_string())?;
        let tmp = ui_dir.join(format!("{rel}.tmp"));
        fs::write(&tmp, out).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn remove_toml_key(&self, rel: &str, key: &str) -> Result<(), String> {
        let path = self.home_dir.join("ui").join(rel);
        let Ok(raw) = fs::read_to_string(&path) else {
            return Ok(());
        };
        let Ok(mut table) = toml::from_str::<toml::Table>(&raw) else {
            return Ok(());
        };
        if table.remove(key).is_some() {
            let out = toml::to_string_pretty(&table).map_err(|e| e.to_string())?;
            fs::write(&path, out).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn trigger_prompt_inner(
        &mut self,
        idx: Option<usize>,
        label: &str,
        prompt_text: &str,
        speak_reply: bool,
    ) {
        if let Ok(mut st) = self.shared.lock() {
            if st.busy {
                return;
            }
            st.busy = true;
            st.active_action = idx;
            st.prompt_echo = Some(prompt_text.to_string());
            st.live_line = Some(format!("正在执行：{label}…"));
            st.reply_body = Some(format!("已发送「{label}」，白泽正在思考与调用工具…"));
            st.tool_status = Some("connecting aginx-agent".into());
            st.dirty = true;
        }
        let sock = self.socket_path.clone();
        let voice_dir = self.voice_dir.clone();
        let home_dir_owned = self.home_dir.clone();
        let prompt = prompt_text.to_string();
        let shared = Arc::clone(&self.shared);
        let inline_chat = self.cfg.layout.has_chat_feed();
        // Mirror voice/quick prompts into 建木 `self:baize` so voice and text chat live in one stream
        let _ = baize_common::jianmu::append_message(
            &home_dir_owned,
            &baize_common::jianmu::JianmuMessage {
                id: baize_common::jianmu::new_msg_id(),
                thread_id: baize_common::jianmu::THREAD_SELF_BAIZE.into(),
                transport: baize_common::jianmu::TRANSPORT_LOCAL_AGENT.into(),
                peer_uri: "local://baize".into(),
                direction: "out".into(),
                sender: "我".into(),
                ts: baize_common::jianmu::now_unix_secs(),
                kind: if speak_reply { "voice" } else { "text" }.into(),
                text: prompt.clone(),
                saved_path: None,
                filename: None,
                size: None,
            },
        );
        std::thread::spawn(move || {
            let mut acc = String::new();
            let res = send_agent_prompt(&sock, "system", "phone", &prompt, |ev| {
                if let Ok(mut st) = shared.lock() {
                    match ev {
                        ShellStreamEvent::Chunk(t) => {
                            acc.push_str(&t);
                            st.live_line = Some("正在回复…".into());
                            st.reply_body = Some(acc.clone());
                            st.dirty = true;
                        }
                        ShellStreamEvent::ToolStatus { name, status } => {
                            st.tool_status = Some(format!("[{name}] {status}"));
                            st.dirty = true;
                        }
                        ShellStreamEvent::UiReload => {
                            st.ui_reload_pending = true;
                            st.dirty = true;
                        }
                    }
                }
            });
            let mut tts_text: Option<String> = None;
            let mut jianmu_reply: Option<String> = None;
            if let Ok(mut st) = shared.lock() {
                st.busy = false;
                st.active_action = None;
                st.chat_reload_pending = true;
                match res {
                    Ok(done) => {
                        if !done.reply.trim().is_empty() {
                            jianmu_reply = Some(done.reply.clone());
                        }
                        if speak_reply && !done.reply.trim().is_empty() {
                            tts_text = Some(done.reply.clone());
                        }
                        if inline_chat {
                            st.reply_body = None;
                            st.prompt_echo = None;
                            st.live_line = None;
                        } else if !done.reply.is_empty() {
                            st.live_line = Some("已完成".into());
                            st.reply_body = Some(done.reply);
                        }
                        st.tool_status = None;
                        if done.ui_reloaded {
                            st.ui_reload_pending = true;
                        }
                    }
                    Err(e) => {
                        st.live_line = Some("执行失败".into());
                        st.reply_body = Some(e);
                        st.tool_status = None;
                    }
                }
                st.dirty = true;
            }
            if let Some(reply) = jianmu_reply {
                let _ = baize_common::jianmu::append_message(
                    &home_dir_owned,
                    &baize_common::jianmu::JianmuMessage {
                        id: baize_common::jianmu::new_msg_id(),
                        thread_id: baize_common::jianmu::THREAD_SELF_BAIZE.into(),
                        transport: baize_common::jianmu::TRANSPORT_LOCAL_AGENT.into(),
                        peer_uri: "local://baize".into(),
                        direction: "in".into(),
                        sender: "白泽".into(),
                        ts: baize_common::jianmu::now_unix_secs(),
                        kind: "text".into(),
                        text: reply,
                        saved_path: None,
                        filename: None,
                        size: None,
                    },
                );
            }
            if let Some(reply) = tts_text {
                let _ = fs::create_dir_all(&voice_dir);
                let tmp = voice_dir.join("speak.tmp");
                let dst = voice_dir.join("speak");
                if fs::write(&tmp, reply.as_bytes()).is_ok() {
                    let _ = fs::rename(&tmp, &dst);
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        pix: &mut [u32],
        pitch: usize,
        w: usize,
        h: usize,
        font: &[[u8; 8]; 128],
        time: &str,
        net: bool,
        breath: u8,
        phase: u8,
        holding: bool,
    ) {
        let (busy, active_action, prompt_echo, live_line, reply_body, tool_status) = self
            .shared
            .lock()
            .map(|s| {
                (
                    s.busy,
                    s.active_action,
                    s.prompt_echo.clone(),
                    s.live_line.clone(),
                    s.reply_body.clone(),
                    s.tool_status.clone(),
                )
            })
            .unwrap_or((false, None, None, None, None, None));

        let effective_net = net && self.last_net_warn.is_none();
        let layout = render_phone_shell(
            pix,
            pitch,
            w,
            h,
            font,
            &self.cfg,
            &FrameMeta {
                time,
                net: effective_net,
                net_warn: self.last_net_warn.as_deref(),
                breath,
                phase,
                holding,
                thinking: busy,
                active_action,
                prompt_echo: prompt_echo.as_deref(),
                live_line: live_line.as_deref(),
                reply_body: reply_body.as_deref(),
                tool_status: tool_status.as_deref(),
                chat_history: &self.chat_history,
                telemetry: &self.telemetry,
                approval: None,
                voice_status: self.voice_status.as_ref(),
            },
        );
        self.last_layout = Some(layout);
    }
}

/// Synchronous UDS bridge from `aginx-term` to `aginx-agent serve` (delegates to `baize-common`).
pub fn send_agent_prompt<F>(
    socket_path: &Path,
    agent: &str,
    conv: &str,
    message: &str,
    on_event: F,
) -> Result<AgentTurnReply, String>
where
    F: FnMut(ShellStreamEvent),
{
    common_send_agent_prompt(
        socket_path,
        agent,
        conv,
        message,
        Duration::from_secs(120),
        on_event,
    )
}

#[derive(Clone, Copy, Debug)]
struct BeastDisc {
    cx: i32,
    cy: i32,
    r: i32,
}

fn beast_frames() -> &'static [aginx_img::Bitmap; 3] {
    use std::sync::OnceLock;
    static FRAMES: OnceLock<[aginx_img::Bitmap; 3]> = OnceLock::new();
    FRAMES.get_or_init(|| {
        let dec = |bytes: &[u8]| aginx_img::decode_scaled(bytes, 640, 700).expect("beast frame");
        [
            dec(include_bytes!("../assets/beast-idle.jpg")),
            dec(include_bytes!("../assets/beast-blink.jpg")),
            dec(include_bytes!("../assets/beast-hold.jpg")),
        ]
    })
}

fn blit_beast_smooth(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    bm: &aginx_img::Bitmap,
    cx: i32,
    cy: i32,
    dest_h: i32,
) {
    if bm.w < 2 || bm.h < 2 || dest_h <= 0 {
        return;
    }
    let dest_w = (dest_h * bm.w as i32 / bm.h as i32).max(1);
    let x0 = cx - dest_w / 2;
    let y0 = cy - dest_h / 2;
    let key = bm.pix[0] & 0x00ff_ffff;
    let kr = ((key >> 16) & 0xff) as i32;
    let kg = ((key >> 8) & 0xff) as i32;
    let kb = (key & 0xff) as i32;

    let bw = bm.w as usize;
    let bh = bm.h as usize;
    let max_sx = (bw - 1) as f32;
    let max_sy = (bh - 1) as f32;

    for dy in 0..dest_h {
        let py = y0 + dy;
        if py < 0 || py >= h as i32 {
            continue;
        }
        let fy = ((dy as f32 + 0.5) * bh as f32 / dest_h as f32 - 0.5).clamp(0.0, max_sy);
        let sy0 = fy as usize;
        let sy1 = (sy0 + 1).min(bh - 1);
        let wy = ((fy - sy0 as f32) * 256.0) as i32;
        let iwy = 256 - wy;
        let row_dst = py as usize * pitch;
        let srow0 = sy0 * bw;
        let srow1 = sy1 * bw;

        for dx in 0..dest_w {
            let px = x0 + dx;
            if px < 0 || px >= w as i32 {
                continue;
            }
            let fx = ((dx as f32 + 0.5) * bw as f32 / dest_w as f32 - 0.5).clamp(0.0, max_sx);
            let sx0 = fx as usize;
            let sx1 = (sx0 + 1).min(bw - 1);
            let wx = ((fx - sx0 as f32) * 256.0) as i32;
            let iwx = 256 - wx;

            let c00 = bm.pix[srow0 + sx0];
            let c10 = bm.pix[srow0 + sx1];
            let c01 = bm.pix[srow1 + sx0];
            let c11 = bm.pix[srow1 + sx1];

            let bilerp = |sh: u32| -> i32 {
                let v00 = ((c00 >> sh) & 0xff) as i32;
                let v10 = ((c10 >> sh) & 0xff) as i32;
                let v01 = ((c01 >> sh) & 0xff) as i32;
                let v11 = ((c11 >> sh) & 0xff) as i32;
                let top = (v00 * iwx + v10 * wx) >> 8;
                let bot = (v01 * iwx + v11 * wx) >> 8;
                (top * iwy + bot * wy) >> 8
            };

            let r = bilerp(16);
            let g = bilerp(8);
            let b = bilerp(0);

            let diff = (r - kr).abs().max((g - kg).abs()).max((b - kb).abs());
            if diff <= 18 {
                continue;
            }
            let idx = row_dst + px as usize;
            if diff >= 58 {
                pix[idx] = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
            } else {
                let a = (diff - 18) * 255 / 40;
                let dst = pix[idx];
                let dr = ((dst >> 16) & 0xff) as i32;
                let dg = ((dst >> 8) & 0xff) as i32;
                let db = (dst & 0xff) as i32;
                let nr = (dr + (((r - dr) * a + 128) >> 8)).clamp(0, 255) as u32;
                let ng = (dg + (((g - dg) * a + 128) >> 8)).clamp(0, 255) as u32;
                let nb = (db + (((b - db) * a + 128) >> 8)).clamp(0, 255) as u32;
                pix[idx] = (nr << 16) | (ng << 8) | nb;
            }
        }
    }
}

fn paint_beast_smooth(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    d: BeastDisc,
    holding: bool,
    breath: u8,
    thinking: bool,
) {
    let frames = beast_frames();
    let idx = if holding {
        2
    } else if !thinking && breath <= 1 {
        1
    } else {
        0
    };
    let bob = if holding {
        0
    } else {
        (breath as i32 - 8) * (d.r / 72).max(1)
    };
    let idle_h = (d.r * 2 * 98 / 100).max(56);
    let dest_h = if holding { idle_h * 108 / 100 } else { idle_h };
    let cy = d.cy + bob / 4;
    blit_beast_smooth(pix, pitch, w, h, &frames[idx], d.cx, cy, dest_h);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    #[test]
    fn hardware_gate_enables_phone_and_rejects_headless_box() {
        let phone_dev = hwd::from_path(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../devices/redfin/device.toml"), // D14-exempt
        )
        .unwrap();
        let box_dev = hwd::from_path(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../devices/panther-x2/device.toml"), // D14-exempt
        )
        .unwrap();

        assert!(should_start_phone_shell(&phone_dev));
        assert!(!should_start_phone_shell(&box_dev));
    }

    #[test]
    fn declarative_layout_transforms_screen_structure_and_falls_back_on_invalid() {
        let dir = std::env::temp_dir().join(format!("baize-layout-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui")).unwrap();

        // Positive: Zen giant-clock + inline chat_feed layout completely replaces default Bento
        fs::write(
            dir.join("ui/layout.toml"),
            r#"
style = "cyber"
[[block]]
type = "status_bar"
variant = "minimal"
[[block]]
type = "clock_hero"
size = "lg"
subtext = "专注模式"
[[block]]
type = "chat_feed"
flex = 1
[[block]]
type = "action_grid"
cols = 2
size = "large"
[[block]]
type = "voice_bar"
variant = "orb"
"#,
        )
        .unwrap();

        let cfg = PhoneUiConfig::load(&dir);
        assert!(!cfg.fell_back);
        assert_eq!(cfg.effective_style(), VisualStyle::Cyber);
        assert!(cfg.layout.has_chat_feed());
        assert_eq!(cfg.layout.blocks.len(), 5);

        let tel = DeviceTelemetry::default();
        let (w, h) = (720usize, 1280usize);
        let mut pix = vec![0u32; w * h];
        let font = [[0u8; 8]; 128];
        let layout = render_phone_shell(
            &mut pix, w, w, h, &font, &cfg,
            &FrameMeta {
                time: "10:35", net: true, net_warn: None, breath: 8, phase: 4,
                holding: false, thinking: false, active_action: None,
                prompt_echo: None, live_line: None, reply_body: None, tool_status: None,
                chat_history: &[ChatMessage { is_user: true, text: "你好白泽".into() }],
                telemetry: &tel, approval: None, voice_status: None,
            },
        );
        assert_eq!(layout.block_rects.len(), 5);
        assert!(layout.voice_dock.is_some());
        assert_eq!(layout.action_rects.len(), 3);

        // Negative: unknown block type must trigger Safe Shell fallback to default layout
        fs::write(dir.join("ui/layout.toml"), "[[block]]\ntype = \"bogus_widget\"\n").unwrap();
        let bad = PhoneUiConfig::load(&dir);
        assert!(bad.fell_back);
        assert_eq!(bad.layout.blocks.len(), LayoutConfig::default().blocks.len());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_ui_loads_declarative_config_renders_and_hit_tests() {
        let dir = std::env::temp_dir().join(format!("baize-phone-ui-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui/widgets")).unwrap();
        fs::write(
            dir.join("ui/theme.toml"),
            "mode = \"dark\"\naccent = \"#22c55e\"\ntitle = \"白泽手机\"\ngreeting = \"你好主人\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("ui/actions.toml"),
            "[[action]]\nkey = \"brief\"\nlabel = \"晨报\"\nprompt = \"读早报\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("ui/widgets/01-brief.toml"),
            "title = \"今日晨报\"\ncontent = \"一切正常\"\n",
        )
        .unwrap();

        let cfg = PhoneUiConfig::load(&dir);
        assert!(!cfg.fell_back);
        assert_eq!(cfg.palette().accent, 0x0022_C55E);
        assert_eq!(cfg.widgets.len(), 1);
        assert_eq!(cfg.actions.len(), 1);

        let tel = DeviceTelemetry {
            battery_pct: Some(82),
            charging: true,
            knowledge_count: 132,
            today_turns: 8,
            model_tag: "OPUS".into(),
            uptime_label: "在线 2h15m".into(),
        };

        let (w, h) = (720usize, 1280usize);
        let mut pix = vec![0u32; w * h];
        let font = [[0u8; 8]; 128];
        let approval = ApprovalPrompt {
            title: "发布确认".into(),
            detail: "确认发布公众号草稿？".into(),
        };
        let layout = render_phone_shell(
            &mut pix, w, w, h, &font, &cfg,
            &FrameMeta {
                time: "08:15", net: true, net_warn: None, breath: 8, phase: 6,
                holding: false, thinking: false, active_action: Some(0),
                prompt_echo: Some("读早报"), live_line: None,
                reply_body: Some("**晨报摘要**\n- 机身全绿\n- 太史公等发令"),
                tool_status: Some("[ui_write] running"),
                chat_history: &[], telemetry: &tel, approval: Some(&approval), voice_status: None,
            },
        );

        assert!(pix.iter().any(|&c| c != cfg.palette().bg));
        let r = layout.action_rects[0];
        let hit = layout.hit_action(&cfg, r.x + 10, r.y + 10).unwrap();
        assert_eq!(hit.key, "brief");
        assert_eq!(layout.hit_approval(layout.approve_rect.x + 10, layout.approve_rect.y + 10), Some(true));
        assert_eq!(layout.hit_approval(layout.reject_rect.x + 10, layout.reject_rect.y + 10), Some(false));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_ui_malformed_toml_triggers_safe_shell_fallback() {
        let dir = std::env::temp_dir().join(format!("baize-phone-ui-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui")).unwrap();
        fs::write(dir.join("ui/theme.toml"), "accent = [broken").unwrap();

        let cfg = PhoneUiConfig::load(&dir);
        assert!(cfg.fell_back);
        assert_eq!(cfg.theme.title, "baize · 白泽");
        assert_eq!(cfg.palette().accent, 0x0022_D3EE);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_runtime_triggers_action_and_hot_reloads_ui() {
        let dir = std::env::temp_dir().join(format!("baize-phone-rt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui")).unwrap();
        fs::write(dir.join("ui/theme.toml"), "title = \"旧标题\"\n").unwrap();
        fs::write(
            dir.join("ui/actions.toml"),
            "[[action]]\nkey = \"theme\"\nlabel = \"换主题\"\nprompt = \"换个新标题\"\n",
        )
        .unwrap();

        let sock = dir.join("agent.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let ui_theme = dir.join("ui/theme.toml");

        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut req = String::new();
            let _ = r.read_line(&mut req).unwrap();

            fs::write(&ui_theme, "title = \"白泽新皮肤\"\naccent = \"#f97316\"\n").unwrap();

            for line in [
                r#"{"jsonrpc":"2.0","method":"agent/event","params":{"event":"tool_status","name":"ui_write","status":"running"}}"#,
                r#"{"jsonrpc":"2.0","method":"agent/event","params":{"event":"ui_reload"}}"#,
                r#"{"jsonrpc":"2.0","method":"agent/event","params":{"event":"chunk","text":"已换新皮肤"}}"#,
                r#"{"jsonrpc":"2.0","id":1,"result":{"reply":"已换新皮肤","stopReason":"end_turn","steps":2,"uiReloaded":true}}"#,
            ] {
                writeln!(s, "{line}").unwrap();
            }
            s.flush().unwrap();
        });

        let mut rt = PhoneShellRuntime::new(dir.clone(), sock.clone());
        assert!(rt.is_active());
        assert_eq!(rt.cfg.theme.title, "旧标题");

        let act = rt.cfg.actions[0].clone();
        rt.trigger_action(Some(0), &act);

        for _ in 0..80 {
            rt.poll();
            if rt.cfg.theme.title == "白泽新皮肤" {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }

        srv.join().unwrap();
        assert_eq!(rt.cfg.theme.title, "白泽新皮肤");
        assert_eq!(rt.cfg.palette().accent, 0x00F9_7316);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_net_status_tracks_net_watch_warn_file() {
        let dir = std::env::temp_dir().join(format!("baize-phone-netwarn-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let warn = dir.join("net");

        assert!(live_net_ok(true, &warn));
        assert_eq!(read_net_warning(&warn), None);

        fs::write(&warn, "无网络 · 自动重连中\n").unwrap();
        assert!(!live_net_ok(true, &warn));
        assert_eq!(read_net_warning(&warn).as_deref(), Some("无网络 · 自动重连中"));

        let _ = fs::remove_file(&warn);
        assert!(!live_net_ok(false, &warn));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_runtime_voice_handoff_runs_agent_emits_speak_and_handles_asr_error() {
        let dir = std::env::temp_dir().join(format!("baize-phone-voice-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let voice_dir = dir.join("voice");
        fs::create_dir_all(dir.join("ui")).unwrap();
        fs::create_dir_all(&voice_dir).unwrap();

        let sock = dir.join("agent.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut req = String::new();
            r.read_line(&mut req).unwrap();
            let v: Value = serde_json::from_str(&req).unwrap();
            assert_eq!(v["params"]["message"], "帮我改成禅意时钟");
            writeln!(
                s,
                r#"{{"jsonrpc":"2.0","id":1,"result":{{"reply":"已为你切换禅意大时钟。","uiReloaded":false}}}}"#
            )
            .unwrap();
            s.flush().unwrap();
        });

        let mut rt = PhoneShellRuntime::with_paths(
            dir.clone(),
            sock.clone(),
            dir.join("net-warn"),
            voice_dir.clone(),
        );
        // Render once so voice_dock geometry exists and test hit_voice_bar
        let (w, h) = (720usize, 1280usize);
        let mut pix = vec![0u32; w * h];
        let font = [[0u8; 8]; 128];
        rt.render(&mut pix, w, w, h, &font, "11:25", true, 8, 2, false);
        let vd = rt.last_layout.as_ref().unwrap().voice_dock.unwrap();
        assert!(rt.hit_voice_bar(vd.x + vd.w / 2, vd.y + vd.h / 2));
        assert!(!rt.hit_voice_bar(vd.x + vd.w / 2, 40));

        // Positive: poll writes phone_ui marker, consumes heard text, streams agent, emits speak
        rt.on_voice_released();
        fs::write(
            voice_dir.join("heard"),
            r#"{"seq":1,"text":"帮我改成禅意时钟"}"#,
        )
        .unwrap();

        let speak_path = voice_dir.join("speak");
        for _ in 0..80 {
            rt.poll();
            if speak_path.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        srv.join().unwrap();
        assert!(voice_dir.join("phone_ui").exists());
        assert_eq!(
            fs::read_to_string(&speak_path).unwrap(),
            "已为你切换禅意大时钟。"
        );
        let _ = fs::remove_file(&speak_path);

        // Negative: ASR miss error clears recognizing without emitting speak
        rt.on_voice_released();
        fs::write(
            voice_dir.join("heard"),
            r#"{"seq":2,"error":"没听清，请按住再说一次"}"#,
        )
        .unwrap();
        assert!(rt.poll());
        assert!(!speak_path.exists());
        assert_eq!(
            rt.shared.lock().unwrap().live_line.as_deref(),
            Some("没听清，请按住再说一次")
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn font_scale_resolves_layout_over_theme_and_clamps_bounds() {
        let dir = std::env::temp_dir().join(format!("baize-font-scale-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ui")).unwrap();

        // Theme-only scale
        fs::write(dir.join("ui/theme.toml"), "font_scale = 1.35\n").unwrap();
        let c1 = PhoneUiConfig::load(&dir);
        assert!((c1.effective_font_scale() - 1.35).abs() < 1e-4);

        // Layout overrides theme
        fs::write(
            dir.join("ui/layout.toml"),
            "font_scale = 1.5\n[[block]]\ntype = \"chat_feed\"\nflex = 1\n",
        )
        .unwrap();
        let c2 = PhoneUiConfig::load(&dir);
        assert!((c2.effective_font_scale() - 1.5).abs() < 1e-4);

        // Extreme values clamp safely (negative bounds check)
        fs::write(
            dir.join("ui/layout.toml"),
            "font_scale = 99.0\n[[block]]\ntype = \"chat_feed\"\nflex = 1\n",
        )
        .unwrap();
        let c3 = PhoneUiConfig::load(&dir);
        assert!((c3.effective_font_scale() - 1.65).abs() < 1e-4);

        fs::write(
            dir.join("ui/layout.toml"),
            "font_scale = 0.1\n[[block]]\ntype = \"chat_feed\"\nflex = 1\n",
        )
        .unwrap();
        let c4 = PhoneUiConfig::load(&dir);
        assert!((c4.effective_font_scale() - 0.8).abs() < 1e-4);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_shell_voice_state_wakes_screen_and_tracks_custom_wake_word() {
        let dir = std::env::temp_dir().join(format!("baize-voice-state-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let voice_dir = dir.join("voice");
        fs::create_dir_all(dir.join("ui")).unwrap();
        fs::create_dir_all(&voice_dir).unwrap();

        let mut rt = PhoneShellRuntime::with_paths(
            dir.clone(),
            dir.join("missing.sock"),
            dir.join("net-warn"),
            voice_dir.clone(),
        );

        // Standby state: does not wake screen, records custom wake_word
        fs::write(
            voice_dir.join("state"),
            r#"{"mode":"wake","state":"standby","wake_word":"小星"}"#,
        )
        .unwrap();
        assert!(rt.poll());
        assert!(!rt.take_screen_wake());
        assert!(!rt.is_voice_active());
        assert_eq!(rt.voice_status.as_ref().unwrap().wake_word, "小星");

        // Transition to awake raises one-shot screen wake flag + activates waveform
        std::thread::sleep(Duration::from_millis(130));
        fs::write(
            voice_dir.join("state"),
            r#"{"mode":"wake","state":"awake","wake_word":"小星"}"#,
        )
        .unwrap();
        assert!(rt.poll());
        assert!(rt.is_voice_active());
        assert!(rt.take_screen_wake());
        assert!(!rt.take_screen_wake()); // consumed once

        // Renders cleanly with live custom wake status
        let (w, h) = (720usize, 1280usize);
        let mut pix = vec![0u32; w * h];
        let font = [[0u8; 8]; 128];
        rt.render(&mut pix, w, w, h, &font, "14:30", true, 8, 4, false);
        assert!(rt.last_layout.as_ref().unwrap().voice_dock.is_some());

        // Busy voice prompt queues cleanly and "取消排队" clears it
        rt.shared.lock().unwrap().busy = true;
        rt.trigger_voice_prompt("查一下北京天气");
        assert_eq!(
            rt.shared.lock().unwrap().queued_voice_prompt.as_deref(),
            Some("查一下北京天气")
        );
        rt.trigger_voice_prompt("取消排队");
        assert!(rt.shared.lock().unwrap().queued_voice_prompt.is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn instant_local_fast_path_handles_simple_commands_and_passes_complex_to_llm() {
        let dir = std::env::temp_dir().join(format!("baize-instant-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let voice_dir = dir.join("voice");
        fs::create_dir_all(dir.join("ui")).unwrap();
        fs::create_dir_all(&voice_dir).unwrap();
        fs::write(dir.join("ui/theme.toml"), "mode = \"dark\"\nstyle = \"aurora\"\nfont_scale = 1.0\n").unwrap();

        let mut rt = PhoneShellRuntime::with_paths(
            dir.clone(),
            dir.join("missing.sock"),
            dir.join("net-warn"),
            voice_dir.clone(),
        );

        // Positive 1: font scale bump runs locally without touching socket
        let (msg, speak) = rt.try_instant_local_command("把字号放大一点。").expect("instant font bump");
        assert!(speak && msg.contains("1.15"));
        assert!((rt.cfg.effective_font_scale() - 1.15).abs() < 1e-3);

        // Positive 2: style & light mode switch locally
        let (msg, _) = rt.try_instant_local_command("切禅意风格").expect("instant style");
        assert!(msg.contains("禅意"));
        assert_eq!(rt.cfg.effective_style(), VisualStyle::Zen);
        let (msg, _) = rt.try_instant_local_command("浅色模式").expect("instant light");
        assert!(msg.contains("浅色"));
        assert_eq!(rt.cfg.theme.mode, "light");

        // Positive 3: mute auto_speak writes voice.toml and sets should_speak=false
        let (_, speak) = rt.try_instant_local_command("关闭自动朗读").expect("instant mute");
        assert!(!speak);
        assert!(fs::read_to_string(dir.join("ui/voice.toml")).unwrap().contains("auto_speak = false"));

        // Negative: compound / weather / long queries MUST return None so LLM handles them
        assert!(rt.try_instant_local_command("把字号放大一点然后查天气").is_none());
        assert!(rt.try_instant_local_command("明天上海天气怎么样").is_none());
        assert!(rt.try_instant_local_command("帮我做一个数独小游戏放在主屏上").is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn zen_layout_docks_footer_and_modal_reply_blocks_clickthrough() {
        let dir = std::env::temp_dir().join(format!("baize-modal-zorder-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let voice_dir = dir.join("voice");
        fs::create_dir_all(dir.join("ui")).unwrap();
        fs::create_dir_all(&voice_dir).unwrap();
        // Exact Zen layout (no flex blocks) + 4 actions (2 rows in 3 cols, matching OLED phone profile)
        fs::write(
            dir.join("ui/layout.toml"),
            r#"
style = "zen"
[[block]]
type = "status_bar"
variant = "minimal"
[[block]]
type = "clock_hero"
size = "lg"
[[block]]
type = "quote"
title = "今日一言"
text = "应无所住"
[[block]]
type = "beast_orb"
size = "compact"
[[block]]
type = "action_grid"
cols = 3
size = "compact"
[[block]]
type = "voice_bar"
variant = "orb"
"#,
        )
        .unwrap();
        fs::write(
            dir.join("ui/actions.toml"),
            r#"
[[action]]
key = "brief"
label = "读晨报"
prompt = "晨报"
[[action]]
key = "status"
label = "看状态"
prompt = "状态"
[[action]]
key = "morph"
label = "变形"
prompt = "变形"
[[action]]
key = "speedgame"
label = "手速挑战"
app = "speedgame"
prompt = "游戏"
"#,
        )
        .unwrap();

        let mut rt = PhoneShellRuntime::with_paths(
            dir.clone(),
            dir.join("missing.sock"),
            dir.join("net-warn"),
            voice_dir.clone(),
        );
        let (w, h) = (1080usize, 2340usize); // D14-exempt: fixture panel geometry
        let font = [[0u8; 8]; 128];

        // 1. Positive: base render without modal — trailing action_grid + voice_bar must dock
        //    to the bottom thumb zone (below 70% of screen), never piled up at mid-screen.
        let mut pix_base = vec![0u32; w * h];
        rt.render(&mut pix_base, w, w, h, &font, "16:38", true, 8, 4, false);
        let layout = rt.last_layout.as_ref().unwrap().clone();
        assert_eq!(layout.action_rects.len(), 4);
        let game_rect = layout.action_rects[3];
        assert!(
            game_rect.y > h * 75 / 100,
            "action_grid row 2 must dock near bottom thumb zone, got y={}",
            game_rect.y
        );
        assert!(
            layout.reply_sheet.h >= 1200,
            "modal reply sheet must have generous readable height, got h={}",
            layout.reply_sheet.h
        );
        // Dismiss pill must be nowhere near the bottom action buttons!
        assert!(
            layout.dismiss_pill.y + layout.dismiss_pill.h + 400 < game_rect.y,
            "dismiss_pill (y={}) must never sit on top of game button (y={})",
            layout.dismiss_pill.y,
            game_rect.y
        );
        // When modal is closed, tapping game_rect hits `speedgame`
        assert_eq!(
            rt.hit_action(game_rect.x + 20, game_rect.y + 20)
                .map(|(_, a)| a.key),
            Some("speedgame".to_string())
        );

        // 2. Negative (click-through prevention) + modal scrim verification:
        //    Open floating Reply Sheet -> scrim dims screen outside sheet, hit_action MUST
        //    return None even at exact game button coords, and modal handler consumes + closes!
        rt.shared.lock().unwrap().reply_body = Some("测试浮窗回复内容".into());
        let mut pix_modal = vec![0u32; w * h];
        rt.render(&mut pix_modal, w, w, h, &font, "16:38", true, 8, 4, false);
        assert!(rt.is_reply_overlay_open());
        // Full-screen scrim must visually darken pixels outside the modal sheet (e.g. top status area)
        assert_ne!(pix_base[60 * w + 100], pix_modal[60 * w + 100]);

        // Even tapping directly on the underlying game button MUST NOT fire hit_action!
        assert!(
            rt.hit_action(game_rect.x + 20, game_rect.y + 20).is_none(),
            "hit_action must not click through an open modal reply sheet"
        );
        // Modal handler consumes tap on dimmed backdrop and closes cleanly
        assert!(rt.handle_reply_overlay_tap(game_rect.x + 20, game_rect.y + 20));
        assert!(!rt.is_reply_overlay_open());

        // 3. Positive: even while busy, tapping `X 收起` still closes (never traps user),
        //    while tapping outside still swallows click-through without firing underlying actions.
        {
            let mut st = rt.shared.lock().unwrap();
            st.busy = true;
            st.reply_body = Some("正在思考…".into());
        }
        assert!(rt.hit_action(game_rect.x + 20, game_rect.y + 20).is_none());
        assert!(rt.handle_reply_overlay_tap(game_rect.x + 20, game_rect.y + 20));
        assert!(rt.is_reply_overlay_open(), "busy backdrop tap swallows without dismiss");
        let dp = layout.dismiss_pill;
        assert!(rt.handle_reply_overlay_tap(dp.x + dp.w / 2, dp.y + dp.h / 2));
        assert!(!rt.is_reply_overlay_open(), "dismiss pill always closes modal");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn phone_ui_auto_discovers_apps_and_voice_launches_without_llm() {
        let dir = std::env::temp_dir().join(format!("baize-app-disc-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let voice_dir = dir.join("voice");
        fs::create_dir_all(dir.join("ui/apps/racing")).unwrap();
        fs::create_dir_all(dir.join("ui/apps/sudoku")).unwrap();
        fs::create_dir_all(&voice_dir).unwrap();
        fs::write(
            dir.join("ui/actions.toml"),
            "[[action]]\nkey = \"brief\"\nlabel = \"读晨报\"\nprompt = \"读晨报\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("ui/apps/racing/index.html"),
            "<!doctype html><html><head><title>极速飞车 · baize</title></head><body>ok</body></html>",
        )
        .unwrap();
        fs::write(
            dir.join("ui/apps/sudoku/index.html"),
            "<!doctype html><html><head><title>数独 · baize</title></head><body>ok</body></html>",
        )
        .unwrap();

        // Positive 1: PhoneUiConfig::load auto-discovers apps not manually listed in actions.toml
        let cfg = PhoneUiConfig::load(&dir);
        assert!(cfg.actions.iter().any(|a| a.app == "racing" && a.label == "极速飞车"));
        assert!(cfg.actions.iter().any(|a| a.app == "sudoku" && a.label == "数独"));

        // Positive 2: instant voice command "打开极速飞车" writes .open_app without LLM
        let mut rt = PhoneShellRuntime::with_paths(
            dir.clone(),
            dir.join("missing.sock"),
            dir.join("net-warn"),
            voice_dir.clone(),
        );
        let (msg, speak, show_sheet) = rt
            .try_instant_local_command_ex("打开极速飞车")
            .expect("instant app launch");
        assert!(speak && !show_sheet && msg.contains("极速飞车"));
        let sig = fs::read_to_string(dir.join("ui/.open_app")).unwrap();
        assert!(sig.contains("\"racing\""));

        // Positive 3: "恢复主屏" emits close signal
        let (msg, _, _) = rt
            .try_instant_local_command_ex("恢复主屏")
            .expect("instant close");
        assert!(msg.contains("主屏"));
        let sig2 = fs::read_to_string(dir.join("ui/.open_app")).unwrap();
        assert!(sig2.contains("\"close\":true"));

        // Negative: creation request "做一个极速飞车游戏" MUST NOT hijack to instant launch (must go to LLM)
        assert!(rt.try_instant_local_command_ex("做一个极速飞车游戏").is_none());

        let _ = fs::remove_dir_all(&dir);
    }
}
