//! L3 Phone Shell v2 — OLED Aurora + Frosted Glass Bento UI & `aginx-agent` UDS runtime (SHELL.md).
//!
//! Pure Rust software framebuffer renderer (`&mut [u32]`, zero GPU dependency) crafted for
//! tall OLED displays (e.g. 1080x2340):
//! - Unified proportional anti-aliased OTF typography (`cjk::draw_prop`, Noto Sans CJK)
//! - Dual-lobe breathing OLED radial aurora + precision anti-aliased rotating orbital HUD ring
//! - Smooth bilinear + alpha-feathered SCIS baize beast avatar
//! - SDF anti-aliased frosted glass Bento telemetry & widget cards ↔ Floating Glass Reply Sheet
//! - Ergonomic bottom thumb dock (luminous quick-action pills + animated Hold-to-Talk waveform bar)
//! - Full backwards compatibility with `/home/ui/{theme.toml, actions.toml, widgets/*.toml}`

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{cjk, draw_text, fill_rect, talk, text_w};

pub const DEFAULT_AGENT_SOCKET: &str = "/run/aginx-agent.sock";
pub const WARN_NET_PATH: &str = "/run/aginx-warn/net";

/// D14/D18 hardware gate: Phone Shell only runs when `hwd` reports `ShellMode::Phone`.
pub fn should_start_phone_shell(dev: &hwd::Device) -> bool {
    dev.capabilities().shell_mode == hwd::ShellMode::Phone
}

/// Resolve `/home` root for Phone Shell (`BAIZE_HOME` > `AGINX_HOME` > `/home`).
pub fn resolve_home_dir() -> PathBuf {
    for k in ["BAIZE_HOME", "AGINX_HOME"] {
        if let Ok(v) = std::env::var(k) {
            if !v.trim().is_empty() {
                return PathBuf::from(v);
            }
        }
    }
    PathBuf::from("/home")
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemeConfig {
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default = "default_accent")]
    pub accent: String,
    /// Optional secondary aurora nebula color (auto-harmonized from `accent` if omitted).
    #[serde(default)]
    pub accent2: String,
    /// Visual preset: "aurora" (default) | "cyber" | "zen".
    #[serde(default = "default_style")]
    pub style: String,
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default = "default_greeting")]
    pub greeting: String,
    #[serde(default = "default_persona")]
    pub persona_label: String,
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
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuickAction {
    pub key: String,
    pub label: String,
    pub prompt: String,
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

#[derive(Debug, Clone)]
pub struct PhoneUiConfig {
    pub theme: ThemeConfig,
    pub actions: Vec<QuickAction>,
    pub widgets: Vec<WidgetCard>,
    pub fell_back: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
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
    pub is_light: bool,
}

/// Companion secondary aurora hue derived smoothly from primary `accent`.
fn companion_accent(primary: u32) -> u32 {
    let r = ((primary >> 16) & 0xFF) as i32;
    let g = ((primary >> 8) & 0xFF) as i32;
    let b = (primary & 0xFF) as i32;
    // Emerald / green primary -> electric cyan-indigo companion
    if g > r + 40 && g >= b {
        0x000E_A5E9
    // Cyan / blue primary -> vivid indigo-violet companion
    } else if b > r + 40 {
        0x0081_8CF8
    // Warm amber / orange -> coral-rose companion
    } else if r > b + 40 && g > 100 {
        0x00F4_3F5E
    // Violet / magenta -> electric cyan companion
    } else {
        0x0022_D3EE
    }
}

impl PhoneUiConfig {
    pub fn load(home_dir: &Path) -> Self {
        let ui_dir = home_dir.join("ui");
        let mut cfg = Self {
            theme: ThemeConfig::default(),
            actions: vec![
                QuickAction {
                    key: "brief".into(),
                    label: "读晨报".into(),
                    prompt: "给我一份极简晨报摘要".into(),
                },
                QuickAction {
                    key: "status".into(),
                    label: "看状态".into(),
                    prompt: "简短汇报一下当前白泽状态和今天记忆库里最近的要点".into(),
                },
                QuickAction {
                    key: "theme".into(),
                    label: "换极光".into(),
                    prompt: "请用 ui_write 把 /home/ui/theme.toml 的 accent 切换为另一套极光配色，然后简短回复".into(),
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

    pub fn palette(&self) -> Palette {
        let accent = parse_hex_rgb(&self.theme.accent).unwrap_or(0x0022_D3EE);
        let accent2 = parse_hex_rgb(&self.theme.accent2).unwrap_or_else(|| companion_accent(accent));
        if self.theme.mode.eq_ignore_ascii_case("light") {
            Palette {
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
                is_light: true,
            }
        } else {
            Palette {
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
                is_light: false,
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

/// Live telemetry shown in Top HUD & Bento cards (cached, zero per-frame I/O).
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
        // Battery capacity + charging status (machine-blind standard Linux psy)
        if let Ok(cap) = fs::read_to_string("/sys/class/power_supply/battery/capacity") {
            if let Ok(v) = cap.trim().parse::<u8>() {
                t.battery_pct = Some(v.min(100));
            }
        }
        if let Ok(st) = fs::read_to_string("/sys/class/power_supply/battery/status") {
            let s = st.trim();
            t.charging = s.eq_ignore_ascii_case("charging") || s.eq_ignore_ascii_case("full");
        }
        // Uptime label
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
        // Knowledge canon count under `<home>/knowledge/*.md`
        let kdir = home_dir.join("knowledge");
        if let Ok(rd) = fs::read_dir(&kdir) {
            t.knowledge_count = rd
                .flatten()
                .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("md"))
                .count();
        }
        // Recent dialogue count from `<home>/sessions/quality.jsonl`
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

/// Resolution-independent layout computed from `(w, h)` and `/home/ui/` config.
#[derive(Debug, Clone)]
pub struct PhoneLayout {
    pub pad: usize,
    pub beast_cy: i32,
    pub beast_r: i32,
    pub orbit_r: i32,
    pub bento_left: Rect,
    pub bento_right: Rect,
    pub widget_rects: Vec<Rect>,
    pub reply_sheet: Rect,
    pub dismiss_pill: Rect,
    pub action_rects: Vec<Rect>,
    pub voice_dock: Rect,
    pub approve_rect: Rect,
    pub reject_rect: Rect,
}

impl PhoneLayout {
    pub fn compute(w: usize, h: usize, cfg: &PhoneUiConfig) -> Self {
        let pad = (w * 44 / 1000).max(24);
        let usable_w = w.saturating_sub(pad * 2);
        let gap = (w * 20 / 1000).max(14);

        // Hero Living Presence Stage (generous, commanding OLED centerpiece)
        let beast_r = ((w.min(h) as i32) * 182 / 1000).clamp(84, 202);
        let orbit_r = beast_r + (beast_r * 38 / 100).clamp(36, 76);
        let top_hud_h = (h * 56 / 1000).max(76);
        let beast_cy = ((h as i32) * 252 / 1000).max(top_hud_h as i32 + orbit_r + 22);

        // Bottom Ergonomic Thumb Dock
        let home_bar_pad = (h * 22 / 1000).max(26);
        let voice_h = (h * 55 / 1000).clamp(78, 128);
        let voice_y = h.saturating_sub(voice_h + home_bar_pad);
        let voice_dock = Rect {
            x: pad,
            y: voice_y,
            w: usable_w,
            h: voice_h,
        };

        let pill_h = (h * 44 / 1000).clamp(64, 104);
        let pill_y = voice_y.saturating_sub(pill_h + gap);
        let mut action_rects = Vec::new();
        let shown = cfg.actions.len().min(3);
        if shown > 0 {
            let pill_w = (usable_w.saturating_sub(gap * (shown - 1))) / shown;
            for i in 0..shown {
                action_rects.push(Rect {
                    x: pad + i * (pill_w + gap),
                    y: pill_y,
                    w: pill_w,
                    h: pill_h,
                });
            }
        }

        // Middle Context Deck anchored cleanly above Thumb Dock (no giant empty card voids!)
        let hero_floor = ((beast_cy + orbit_r + (h as i32 * 56 / 1000).max(82)) as usize)
            .max(h * 455 / 1000);
        let deck_bottom = pill_y.saturating_sub(gap + 10);
        let deck_avail = deck_bottom.saturating_sub(hero_floor).max(260);

        // Row 1: 2-column Bento Telemetry Cards
        let bento_h = (deck_avail * 32 / 100).clamp(142, 236);
        let col_w = usable_w.saturating_sub(gap) / 2;

        // Row 2: Compact, balanced Featured Glass Widget Cards (capped height so cards feel tight & purposeful)
        let wcount = cfg.widgets.len().min(2);
        let max_widget_h = if wcount == 1 {
            (h * 145 / 1000).clamp(150, 320)
        } else {
            (h * 96 / 1000).clamp(112, 224)
        };
        let widgets_total_h = if wcount == 0 {
            0
        } else if wcount == 1 {
            deck_avail.saturating_sub(bento_h + gap).min(max_widget_h)
        } else {
            let each = (deck_avail.saturating_sub(bento_h + gap * 2) / 2).min(max_widget_h);
            each * 2 + gap
        };
        let total_bento_block = bento_h + if widgets_total_h > 0 { gap + widgets_total_h } else { 0 };
        // Center/bottom-weight the Bento block nicely inside [hero_floor..deck_bottom]
        let deck_top = deck_bottom.saturating_sub(total_bento_block).max(hero_floor);

        let bento_left = Rect {
            x: pad,
            y: deck_top,
            w: col_w,
            h: bento_h,
        };
        let bento_right = Rect {
            x: pad + col_w + gap,
            y: deck_top,
            w: usable_w.saturating_sub(col_w + gap),
            h: bento_h,
        };

        let widgets_top = deck_top + bento_h + gap;
        let mut widget_rects = Vec::new();
        if wcount == 1 && widgets_total_h >= 100 {
            widget_rects.push(Rect {
                x: pad,
                y: widgets_top,
                w: usable_w,
                h: widgets_total_h,
            });
        } else if wcount >= 2 && widgets_total_h >= 200 {
            let each_h = widgets_total_h.saturating_sub(gap) / 2;
            for i in 0..2 {
                widget_rects.push(Rect {
                    x: pad,
                    y: widgets_top + i * (each_h + gap),
                    w: usable_w,
                    h: each_h,
                });
            }
        }

        // Floating Glass Reply Sheet uses full available height between Hero and Thumb Dock
        let reply_sheet = Rect {
            x: pad,
            y: hero_floor.saturating_sub(14),
            w: usable_w,
            h: deck_bottom.saturating_sub(hero_floor.saturating_sub(14)).max(260),
        };
        let dp_w = (w * 105 / 1000).clamp(84, 118);
        let dp_h = (h * 20 / 1000).clamp(36, 48);
        let dismiss_pill = Rect {
            x: reply_sheet.x + reply_sheet.w.saturating_sub(dp_w + 24),
            y: reply_sheet.y + 22,
            w: dp_w,
            h: dp_h,
        };

        // Approval modal buttons
        let btn_w = usable_w.saturating_sub(gap) / 2;
        let btn_h = (h * 42 / 1000).clamp(72, 98);
        let btn_y = (h * 64 / 100).min(h.saturating_sub(btn_h + pad));
        let reject_rect = Rect {
            x: pad,
            y: btn_y,
            w: btn_w,
            h: btn_h,
        };
        let approve_rect = Rect {
            x: pad + btn_w + gap,
            y: btn_y,
            w: btn_w,
            h: btn_h,
        };

        Self {
            pad,
            beast_cy,
            beast_r,
            orbit_r,
            bento_left,
            bento_right,
            widget_rects,
            reply_sheet,
            dismiss_pill,
            action_rects,
            voice_dock,
            approve_rect,
            reject_rect,
        }
    }

    pub fn hit_action<'a>(&self, cfg: &'a PhoneUiConfig, x: usize, y: usize) -> Option<&'a QuickAction> {
        for (i, r) in self.action_rects.iter().enumerate() {
            if r.contains(x, y) {
                return cfg.actions.get(i);
            }
        }
        None
    }

    /// Returns `Some(true)` for approve, `Some(false)` for reject, `None` outside buttons.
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
    pub telemetry: &'a DeviceTelemetry,
    pub approval: Option<&'a ApprovalPrompt>,
}

// ============================================================================
// Pure-Rust OLED Aurora & SDF Frosted Glass 2D Primitives
// ============================================================================

#[inline(always)]
fn blend_rgb(dst: u32, src: u32, alpha: u32) -> u32 {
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

#[inline(always)]
fn add_glow_rgb(dst: u32, src: u32, alpha: u32) -> u32 {
    if alpha == 0 {
        return dst;
    }
    let a = alpha as u32;
    let nr = (((dst >> 16) & 0xFF) + ((((src >> 16) & 0xFF) * a) >> 8)).min(255);
    let ng = (((dst >> 8) & 0xFF) + ((((src >> 8) & 0xFF) * a) >> 8)).min(255);
    let nb = ((dst & 0xFF) + (((src & 0xFF) * a) >> 8)).min(255);
    (nr << 16) | (ng << 8) | nb
}

#[inline(always)]
fn lerp_rgb(c0: u32, c1: u32, t_256: u32) -> u32 {
    blend_rgb(c0, c1, t_256.min(255))
}

/// Fast radial additive OLED glow bounded strictly to `[cx-r..cx+r, cy-r..cy+r]`.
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
            // Smooth cubic-like falloff: (1 - d2/r2)^2 using pure integer math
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

/// Anti-aliased filled circle (glowing dots, bullets, nodes).
fn fill_circle_aa(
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

/// Precision anti-aliased orbital HUD rings + rotating luminous energy comet arc.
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

    // Continuous clockwise comet head angle in [0, 2*PI)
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

            // 1. Inner soft halo ring
            let di = (d - ri).abs();
            if di < 2.2 {
                let cov = (1.0 - di / 2.2).clamp(0.0, 1.0);
                let base_a = if holding { 130.0 } else if thinking { 95.0 } else { 52.0 };
                let a = (cov * base_a) as u32;
                let idx = row + px;
                pix[idx] = if is_light {
                    blend_rgb(pix[idx], c1, a)
                } else {
                    add_glow_rgb(pix[idx], c1, a)
                };
            }

            // 2. Outer precision ring + glowing rotating comet tail
            let do_ = (d - ro).abs();
            if do_ < 3.6 {
                let mut angle = dy.atan2(dx);
                if angle < 0.0 {
                    angle += std::f32::consts::TAU;
                }
                let trail = (head - angle).rem_euclid(std::f32::consts::TAU);

                // Base faint hair-line orbit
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

                // Glowing comet arc sweeping around outer ring
                if trail <= arc_span {
                    let t = 1.0 - (trail / arc_span); // 1.0 at hot tip -> 0.0 at tail
                    let width = 1.6 + t * 1.9;
                    if do_ < width {
                        let rcov = (1.0 - do_ / width).clamp(0.0, 1.0);
                        let intensity = t * t * rcov;
                        let peak = if thinking { 245.0 } else if holding { 235.0 } else { 140.0 };
                        let a = (intensity * peak) as u32;
                        // Blend from c2 at tail -> c1 -> near-white hot tip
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

    // 4 tiny cardinal precision ticks on the outer orbit
    for &(tx, ty) in &[
        (fcx, fcy - ro),
        (fcx + ro, fcy),
        (fcx, fcy + ro),
        (fcx - ro, fcy),
    ] {
        fill_circle_aa(pix, pitch, w, h, tx, ty, 3.0, c1, if thinking { 200 } else { 115 });
    }
}

/// Fast SDF anti-aliased frosted glass rounded rectangle with vertical gradient,
/// luminous top-bevel border, and optional subtle top-left corner aurora sheen.
#[allow(clippy::too_many_arguments)]
fn fill_glass_rect(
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

        // Fast path: middle vertical interior band (no rounded corners on this row!)
        if !in_top_corner && !in_bot_corner && !is_edge_row {
            // Left border (1-2px)
            pix[row + x0] = blend_rgb(pix[row + x0], row_border, 220);
            if x0 + 1 < x1 {
                pix[row + x0 + 1] = blend_rgb(pix[row + x0 + 1], row_border, 95);
            }
            // Fast solid/blended interior span
            let ix0 = (x0 + 2).min(x1);
            let ix1 = x1.saturating_sub(2).max(ix0);
            if fill_alpha >= 255 {
                pix[row + ix0..row + ix1].fill(row_fill);
            } else {
                for px in ix0..ix1 {
                    pix[row + px] = blend_rgb(pix[row + px], row_fill, fill_alpha);
                }
            }
            // Right border (1-2px)
            if x1 >= 2 && x1 - 2 >= x0 {
                pix[row + x1 - 2] = blend_rgb(pix[row + x1 - 2], row_border, 95);
            }
            if x1 >= 1 && x1 - 1 >= x0 {
                pix[row + x1 - 1] = blend_rgb(pix[row + x1 - 1], row_border, 220);
            }
            continue;
        }

        // Corner & top/bottom specular edge band: exact SDF anti-aliasing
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

            // Smooth full-width top specular glass sheen (no hard horizontal cutoff!)
            let mut fill_c = row_fill;
            if let Some(sc) = sheen_col {
                if ly < 36 {
                    let s_amt = ((36 - ly) * 20) / 36;
                    fill_c = blend_rgb(fill_c, sc, s_amt as u32);
                }
            }

            let fa = ((fill_alpha as f32) * outer_cov) as u32;
            let mut out = blend_rgb(pix[idx], fill_c, fa);

            // Crisp specular glass border
            if sd > -border_w - 0.5 {
                let inner_cov = (sd + border_w + 0.5).clamp(0.0, 1.0);
                let b_alpha = (outer_cov * inner_cov * 235.0) as u32;
                out = blend_rgb(out, row_border, b_alpha);
            }
            pix[idx] = out;
        }
    }
}

/// Animated multi-bar breathing waveform inside the bottom Voice Orb Bar.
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
            Rect {
                x: bx,
                y: by,
                w: bar_w,
                h: bh,
            },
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
// Unified Proportional Anti-Aliased Typography Wrappers
// ============================================================================

fn ui_measure(s: &str, px: f32, tracking: i32) -> i32 {
    if cjk::has_font() {
        cjk::measure_prop(s, px, tracking)
    } else {
        let sc = (px / 10.0).round().max(1.0) as usize;
        text_w(s, sc) as i32
    }
}

#[allow(clippy::too_many_arguments)]
fn ui_text(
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
fn ui_text_centered(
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

/// Strip markdown noise and wrap text into pixel-bounded styled lines for glass cards & reply sheet.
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

/// Backwards-compatible helper preserved for existing callers/tests.
pub fn wrap_reply_lines(raw: &str, max_px: usize, scale: usize, max_lines: usize) -> Vec<String> {
    let px = (scale as f32 * 9.0).max(16.0);
    wrap_styled_lines(raw, max_px as i32, px, max_lines)
        .into_iter()
        .map(|l| l.text)
        .collect()
}

// ============================================================================
// Main Phone Shell v2 Renderer
// ============================================================================

/// Render the full OLED Aurora + Frosted Glass Bento Phone Shell onto `&mut [u32]`.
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

    // Proportional font scale factor calibrated to 1080px reference width
    let sf = (w as f32 / 1080.0).clamp(0.62, 1.25);
    let px_time = 36.0 * sf;
    let px_pill = 22.0 * sf;
    let px_hero_title = 30.0 * sf;
    let px_chip = 21.0 * sf;
    let px_card_kicker = 21.0 * sf;
    let px_card_metric = 44.0 * sf;
    let px_card_title = 27.0 * sf;
    let px_card_body = 23.0 * sf;
    let px_reply_body = 26.0 * sf;
    let px_action = 25.0 * sf;
    let px_voice = 26.0 * sf;

    // 1. Pitch-black OLED background canvas
    fill_rect(pix, pitch, w, h, 0, 0, w as i32, h as i32, pal.bg);

    // 2. Living OLED Dual-Lobe Aurora Glow behind the Baize Beast
    let primary_glow = if meta.holding {
        pal.listen
    } else if !meta.net {
        pal.warn
    } else {
        pal.accent
    };
    let secondary_glow = if meta.holding {
        0x00EB_3300 // echoes SCIS red horns when listening
    } else {
        pal.accent2
    };
    let breath_boost = (meta.breath as u32).min(16) * 2;
    let main_peak = if meta.thinking {
        118 + breath_boost
    } else if meta.holding {
        138 + breath_boost
    } else {
        76 + breath_boost
    };
    let aura_r = (layout.orbit_r as f32 * 1.78) as i32;
    // Secondary nebula lobe (slightly upper-right)
    paint_radial_glow(
        pix,
        pitch,
        w,
        h,
        cx + layout.orbit_r / 2,
        layout.beast_cy - layout.orbit_r / 3,
        (aura_r * 85) / 100,
        secondary_glow,
        (main_peak * 62) / 100,
        pal.is_light,
    );
    // Primary aurora core lobe
    paint_radial_glow(
        pix,
        pitch,
        w,
        h,
        cx - layout.orbit_r / 8,
        layout.beast_cy + layout.orbit_r / 10,
        aura_r,
        primary_glow,
        main_peak,
        pal.is_light,
    );
    // Subtle bottom dock ambient reflection
    paint_radial_glow(
        pix,
        pitch,
        w,
        h,
        cx,
        (layout.voice_dock.y + layout.voice_dock.h / 2) as i32,
        (w as i32) * 42 / 100,
        if meta.holding { pal.listen } else { pal.accent },
        if meta.holding { 85 } else { 32 },
        pal.is_light,
    );

    // 3. Top Ambient HUD Bar (Clock left | Dynamic Status Pill center | Battery right)
    let hud_y = (h * 22 / 1000).max(28);
    let hud_h = (54.0 * sf).round() as usize;
    let hud_mid_y = hud_y + hud_h / 2;

    // 3a. Left crisp proportional clock
    ui_text(
        pix,
        pitch,
        w,
        h,
        font,
        pad as i32 + 4,
        (hud_mid_y as f32 - px_time * 0.52) as i32,
        meta.time,
        px_time,
        1,
        true,
        pal.ink,
    );

    // 3b. Centered Dynamic Status Pill (`● 白泽 · OPUS` or amber offline warning)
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
    let pill_tw = ui_measure(&pill_label, px_pill, 0) as usize;
    let dyn_w = (pill_tw + (62.0 * sf) as usize).min(w * 56 / 100);
    let dyn_rect = Rect {
        x: (w.saturating_sub(dyn_w)) / 2,
        y: hud_y,
        w: dyn_w,
        h: hud_h,
    };
    let (dyn_border, dot_col, dyn_ink) = if !meta.net || meta.net_warn.is_some() {
        (pal.warn, pal.warn, pal.warn)
    } else if meta.holding {
        (pal.listen, pal.listen, pal.ink)
    } else {
        (pal.border_hi, pal.accent, pal.ink)
    };
    fill_glass_rect(
        pix,
        pitch,
        w,
        h,
        dyn_rect,
        hud_h / 2,
        pal.pill_top,
        pal.pill_bot,
        dyn_border,
        pal.border_lo,
        225,
        Some(dot_col),
    );
    let dot_x = (dyn_rect.x + (24.0 * sf) as usize) as f32;
    fill_circle_aa(pix, pitch, w, h, dot_x, hud_mid_y as f32, 9.0 * sf, dot_col, 60);
    fill_circle_aa(pix, pitch, w, h, dot_x, hud_mid_y as f32, 5.2 * sf, dot_col, 255);
    ui_text(
        pix,
        pitch,
        w,
        h,
        font,
        (dyn_rect.x + (40.0 * sf) as usize) as i32,
        (hud_mid_y as f32 - px_pill * 0.56) as i32,
        &pill_label,
        px_pill,
        0,
        true,
        dyn_ink,
    );

    // 3c. Right real-time battery percentage + sleek micro battery bar (no missing emoji glyphs!)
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
    let bw_icon = (44.0 * sf).round() as usize;
    let bh_icon = (22.0 * sf).round() as usize;
    let bat_tw = ui_measure(&bat_txt, px_pill, 0) as usize;
    let bat_right = w.saturating_sub(pad + 6);
    let icon_x = bat_right.saturating_sub(bw_icon);
    let icon_y = hud_mid_y.saturating_sub(bh_icon / 2);
    // Tiny battery terminal nub on right edge
    fill_rect(
        pix,
        pitch,
        w,
        h,
        (icon_x + bw_icon + 1) as i32,
        (hud_mid_y.saturating_sub(4)) as i32,
        3,
        8,
        bat_col,
    );
    // Battery outline + proportional inner fill
    fill_glass_rect(
        pix,
        pitch,
        w,
        h,
        Rect {
            x: icon_x,
            y: icon_y,
            w: bw_icon,
            h: bh_icon,
        },
        6,
        pal.card_bot,
        pal.card_bot,
        bat_col,
        bat_col,
        180,
        None,
    );
    let fill_pct = bat_pct.unwrap_or(100) as usize;
    let inner_max = bw_icon.saturating_sub(8);
    let inner_w = (inner_max * fill_pct / 100).max(4);
    fill_rect(
        pix,
        pitch,
        w,
        h,
        (icon_x + 4) as i32,
        (icon_y + 4) as i32,
        inner_w as i32,
        bh_icon.saturating_sub(8) as i32,
        bat_col,
    );
    if meta.telemetry.charging {
        // Subtle glowing emerald pulse dot beside percentage when charging
        fill_circle_aa(
            pix,
            pitch,
            w,
            h,
            icon_x.saturating_sub(bat_tw + 22) as f32,
            hud_mid_y as f32,
            4.5 * sf,
            0x0022_C55E,
            255,
        );
    }
    ui_text(
        pix,
        pitch,
        w,
        h,
        font,
        icon_x.saturating_sub(bat_tw + 10) as i32,
        (hud_mid_y as f32 - px_pill * 0.56) as i32,
        &bat_txt,
        px_pill,
        0,
        true,
        bat_col,
    );

    // 4. Precision Anti-Aliased Orbital HUD + Smooth Feathered SCIS Baize Beast
    let inner_ring_r = layout.beast_r + (layout.beast_r * 16 / 100).max(16);
    paint_orbital_hud(
        pix,
        pitch,
        w,
        h,
        cx,
        layout.beast_cy,
        inner_ring_r,
        layout.orbit_r,
        primary_glow,
        secondary_glow,
        meta.phase,
        meta.thinking,
        meta.holding,
        pal.is_light,
    );
    talk::paint_beast_smooth(
        pix,
        pitch,
        w,
        h,
        talk::Disc {
            cx,
            cy: layout.beast_cy,
            r: layout.beast_r,
        },
        meta.holding,
        meta.breath,
        meta.thinking,
    );

    // 5. Hero Status Line & Activity Capsule directly below the orbital ring
    let hero_text_y = layout.beast_cy + layout.orbit_r + (20.0 * sf) as i32;
    let headline = if meta.holding {
        "正在聆听，松开即可发送…"
    } else if let Some(ll) = meta.live_line {
        ll
    } else {
        &cfg.theme.greeting
    };
    ui_text_centered(
        pix,
        pitch,
        w,
        h,
        font,
        cx,
        hero_text_y,
        headline,
        px_hero_title,
        0,
        true,
        if meta.holding {
            pal.listen
        } else if meta.live_line.is_some() {
            pal.ink
        } else {
            pal.ink_sub
        },
    );

    // Subtle status pill beneath headline (shows vector dot + tool activity, safe-shell fallback, or ready chip)
    let chip_text = if cfg.fell_back {
        Some(("SAFE SHELL · 配置已安全回落".to_string(), pal.warn))
    } else if let Some(st) = meta.tool_status {
        Some((st.to_string(), primary_glow))
    } else if meta.reply_body.is_none() {
        Some((
            format!(
                "{} · {} 条记忆在线",
                meta.telemetry.uptime_label, meta.telemetry.knowledge_count
            ),
            pal.dim,
        ))
    } else {
        None
    };
    if let Some((ct, col)) = chip_text {
        let chip_y = hero_text_y + (44.0 * sf) as i32;
        if meta.tool_status.is_some() || cfg.fell_back {
            let dot_pad = (22.0 * sf) as usize;
            let cw = (ui_measure(&ct, px_chip, 0) as usize + dot_pad + (38.0 * sf) as usize)
                .min(w - pad * 2);
            let ch = (38.0 * sf).round() as usize;
            let crect = Rect {
                x: (w.saturating_sub(cw)) / 2,
                y: chip_y as usize,
                w: cw,
                h: ch,
            };
            fill_glass_rect(
                pix,
                pitch,
                w,
                h,
                crect,
                ch / 2,
                pal.pill_top,
                pal.pill_bot,
                col,
                pal.border_lo,
                220,
                Some(col),
            );
            fill_circle_aa(
                pix,
                pitch,
                w,
                h,
                (crect.x + (20.0 * sf) as usize) as f32,
                (crect.y + ch / 2) as f32,
                4.5 * sf,
                col,
                255,
            );
            ui_text(
                pix,
                pitch,
                w,
                h,
                font,
                (crect.x + (34.0 * sf) as usize) as i32,
                crect.y as i32 + ((ch as f32 - px_chip) * 0.44) as i32,
                &ct,
                px_chip,
                0,
                false,
                col,
            );
        } else {
            ui_text_centered(pix, pitch, w, h, font, cx, chip_y + 4, &ct, px_chip, 0, false, col);
        }
    }

    // 6. Middle Context Deck: EITHER Floating Glass Reply Sheet OR 2-Row Bento Glass Grid
    let card_r = (30.0 * sf).round() as usize;
    if let Some(reply) = meta.reply_body {
        let sheet = layout.reply_sheet;
        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            sheet,
            (34.0 * sf).round() as usize,
            pal.card_top,
            pal.card_bot,
            primary_glow,
            pal.border_lo,
            242,
            Some(primary_glow),
        );

        // Header: glowing dot + persona/model badge + `收起` glass pill
        let hdr_y = sheet.y + (26.0 * sf) as usize;
        let dp = layout.dismiss_pill;
        let hdr_mid = dp.y + dp.h / 2;
        fill_circle_aa(
            pix,
            pitch,
            w,
            h,
            (sheet.x + (32.0 * sf) as usize) as f32,
            hdr_mid as f32,
            6.0 * sf,
            primary_glow,
            255,
        );
        let hdr_title = format!("{} · {}", cfg.theme.persona_label, meta.telemetry.model_tag);
        ui_text(
            pix,
            pitch,
            w,
            h,
            font,
            (sheet.x + (50.0 * sf) as usize) as i32,
            (hdr_mid as f32 - px_card_title * 0.56) as i32,
            &hdr_title,
            px_card_title,
            0,
            true,
            primary_glow,
        );

        // Dismiss pill button
        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            dp,
            dp.h / 2,
            pal.pill_top,
            pal.pill_bot,
            pal.border_hi,
            pal.border_lo,
            220,
            None,
        );
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            (dp.x + dp.w / 2) as i32,
            (dp.y as f32 + (dp.h as f32 - px_chip) * 0.44) as i32,
            "收起",
            px_chip,
            1,
            true,
            pal.ink_sub,
        );

        // Subtle divider line
        let div_y = dp.y + dp.h + (16.0 * sf) as usize;
        fill_rect(
            pix,
            pitch,
            w,
            h,
            (sheet.x + (28.0 * sf) as usize) as i32,
            div_y as i32,
            sheet.w.saturating_sub((56.0 * sf) as usize) as i32,
            1,
            pal.border_lo,
        );

        // Optional prompt echo line
        let mut body_y = div_y + (18.0 * sf) as usize;
        if let Some(pe) = meta.prompt_echo {
            let echo_txt = format!("问：{pe}");
            let clipped: String = echo_txt.chars().take(34).collect();
            ui_text(
                pix,
                pitch,
                w,
                h,
                font,
                (sheet.x + (30.0 * sf) as usize) as i32,
                body_y as i32,
                &clipped,
                px_chip,
                0,
                false,
                pal.dim,
            );
            body_y += (36.0 * sf) as usize;
        }

        // Rich styled anti-aliased reply body
        let line_h = (42.0 * sf).round() as usize;
        let avail_h = (sheet.y + sheet.h).saturating_sub(body_y + (24.0 * sf) as usize);
        let max_lines = (avail_h / line_h).max(2);
        let max_text_px = sheet.w.saturating_sub((64.0 * sf) as usize) as i32;
        let styled = wrap_styled_lines(reply, max_text_px, px_reply_body, max_lines);
        for (i, line) in styled.iter().enumerate() {
            let ly = body_y + i * line_h;
            let mut tx = (sheet.x + (30.0 * sf) as usize) as i32;
            if line.is_bullet {
                fill_circle_aa(
                    pix,
                    pitch,
                    w,
                    h,
                    tx as f32 + 6.0 * sf,
                    ly as f32 + px_reply_body * 0.56,
                    4.2 * sf,
                    primary_glow,
                    240,
                );
                tx += (22.0 * sf) as i32;
            }
            let col = if line.is_heading { pal.ink } else { pal.ink_sub };
            ui_text(
                pix,
                pitch,
                w,
                h,
                font,
                tx,
                ly as i32,
                &line.text,
                px_reply_body,
                0,
                line.is_heading,
                col,
            );
        }
        let _ = hdr_y;
    } else {
        // ---- Row 1: 2-Column Live Bento Telemetry Cards ----
        let bl = layout.bento_left;
        let br = layout.bento_right;

        // Left Bento Card: 系统脉搏 (Battery + WLAN + Uptime)
        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            bl,
            card_r,
            pal.card_top,
            pal.card_bot,
            pal.border_hi,
            pal.border_lo,
            235,
            Some(pal.accent),
        );
        let lx = (bl.x + (28.0 * sf) as usize) as i32;
        fill_circle_aa(
            pix,
            pitch,
            w,
            h,
            lx as f32 + 5.0 * sf,
            (bl.y + (36.0 * sf) as usize) as f32,
            4.8 * sf,
            pal.accent,
            255,
        );
        ui_text(
            pix,
            pitch,
            w,
            h,
            font,
            lx + (18.0 * sf) as i32,
            (bl.y + (24.0 * sf) as usize) as i32,
            "系统脉搏",
            px_card_kicker,
            0,
            true,
            pal.accent,
        );
        let pulse_hero = match meta.telemetry.battery_pct {
            Some(v) => format!("{v}%"),
            None => if meta.net { "在线".into() } else { "离线".into() },
        };
        ui_text(
            pix,
            pitch,
            w,
            h,
            font,
            lx,
            (bl.y + (72.0 * sf) as usize) as i32,
            &pulse_hero,
            px_card_metric,
            0,
            true,
            pal.ink,
        );
        // Slim glowing progress bar inside left card
        let bar_y = bl.y + bl.h.saturating_sub((68.0 * sf) as usize);
        let bar_w = bl.w.saturating_sub((56.0 * sf) as usize);
        let bar_h = (8.0 * sf).round() as usize;
        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            Rect {
                x: lx as usize,
                y: bar_y,
                w: bar_w,
                h: bar_h,
            },
            bar_h / 2,
            pal.border_lo,
            pal.border_lo,
            pal.border_lo,
            pal.border_lo,
            220,
            None,
        );
        let p_fill = (bar_w * (meta.telemetry.battery_pct.unwrap_or(82) as usize) / 100).max(bar_h);
        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            Rect {
                x: lx as usize,
                y: bar_y,
                w: p_fill,
                h: bar_h,
            },
            bar_h / 2,
            pal.accent,
            pal.accent2,
            pal.accent,
            pal.accent2,
            255,
            None,
        );
        let pulse_sub = if !meta.net {
            "网络重连中".to_string()
        } else if meta.telemetry.charging {
            "充电中 · WLAN 绿".to_string()
        } else {
            format!("WLAN 绿 · {}", meta.telemetry.uptime_label)
        };
        ui_text(
            pix,
            pitch,
            w,
            h,
            font,
            lx,
            (bl.y + bl.h.saturating_sub((44.0 * sf) as usize)) as i32,
            &pulse_sub,
            px_chip,
            0,
            false,
            pal.dim,
        );

        // Right Bento Card: 白泽记忆 (Knowledge canon + Model + Dialogue turns)
        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            br,
            card_r,
            pal.card_top,
            pal.card_bot,
            blend_rgb(pal.border_hi, pal.accent2, 70),
            pal.border_lo,
            235,
            Some(pal.accent2),
        );
        let rx = (br.x + (28.0 * sf) as usize) as i32;
        fill_circle_aa(
            pix,
            pitch,
            w,
            h,
            rx as f32 + 5.0 * sf,
            (br.y + (36.0 * sf) as usize) as f32,
            4.8 * sf,
            pal.accent2,
            255,
        );
        ui_text(
            pix,
            pitch,
            w,
            h,
            font,
            rx + (18.0 * sf) as i32,
            (br.y + (24.0 * sf) as usize) as i32,
            "白泽记忆",
            px_card_kicker,
            0,
            true,
            pal.accent2,
        );
        let mem_hero = format!("{} 件", meta.telemetry.knowledge_count);
        ui_text(
            pix,
            pitch,
            w,
            h,
            font,
            rx,
            (br.y + (72.0 * sf) as usize) as i32,
            &mem_hero,
            px_card_metric,
            0,
            true,
            pal.ink,
        );
        let rbar_w = br.w.saturating_sub((56.0 * sf) as usize);
        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            Rect {
                x: rx as usize,
                y: bar_y,
                w: rbar_w,
                h: bar_h,
            },
            bar_h / 2,
            pal.border_lo,
            pal.border_lo,
            pal.border_lo,
            pal.border_lo,
            220,
            None,
        );
        let mem_pct = (meta.telemetry.knowledge_count.min(160) * 100 / 160).max(18);
        let m_fill = (rbar_w * mem_pct / 100).max(bar_h);
        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            Rect {
                x: rx as usize,
                y: bar_y,
                w: m_fill,
                h: bar_h,
            },
            bar_h / 2,
            pal.accent2,
            pal.accent,
            pal.accent2,
            pal.accent,
            255,
            None,
        );
        let mem_sub = format!(
            "{} · 累计 {} 轮",
            meta.telemetry.model_tag, meta.telemetry.today_turns
        );
        ui_text(
            pix,
            pitch,
            w,
            h,
            font,
            rx,
            (br.y + br.h.saturating_sub((44.0 * sf) as usize)) as i32,
            &mem_sub,
            px_chip,
            0,
            false,
            pal.dim,
        );

        // ---- Row 2: Featured Frosted Glass Widget Cards (`/home/ui/widgets/*.toml`) ----
        for (idx, (rect, widget)) in layout.widget_rects.iter().zip(cfg.widgets.iter()).enumerate() {
            let tint = if idx % 2 == 0 { pal.accent } else { pal.accent2 };
            fill_glass_rect(
                pix,
                pitch,
                w,
                h,
                *rect,
                card_r,
                pal.card_top,
                pal.card_bot,
                blend_rgb(pal.border_hi, tint, 45),
                pal.border_lo,
                235,
                Some(tint),
            );
            // Sleek luminous vertical accent capsule inside card left margin
            let cap_h = (28.0 * sf).round() as usize;
            let wx = rect.x + (28.0 * sf) as usize;
            let wy = rect.y + (28.0 * sf) as usize;
            fill_glass_rect(
                pix,
                pitch,
                w,
                h,
                Rect {
                    x: wx,
                    y: wy + 2,
                    w: (6.0 * sf).round().max(4.0) as usize,
                    h: cap_h,
                },
                3,
                tint,
                tint,
                tint,
                tint,
                255,
                None,
            );
            ui_text(
                pix,
                pitch,
                w,
                h,
                font,
                (wx + (20.0 * sf) as usize) as i32,
                wy as i32,
                &widget.title,
                px_card_title,
                0,
                true,
                pal.ink,
            );
            // Right micro-badge pill
            let badge_txt = if !widget.badge.is_empty() {
                widget.badge.as_str()
            } else if idx == 0 {
                "LIVE"
            } else {
                "AUTO"
            };
            let btw = ui_measure(badge_txt, 17.0 * sf, 1) as usize;
            let bp_w = btw + (24.0 * sf) as usize;
            let bp_h = (30.0 * sf).round() as usize;
            let bp = Rect {
                x: rect.x + rect.w.saturating_sub(bp_w + (24.0 * sf) as usize),
                y: wy,
                w: bp_w,
                h: bp_h,
            };
            fill_glass_rect(
                pix,
                pitch,
                w,
                h,
                bp,
                bp_h / 2,
                pal.pill_top,
                pal.pill_bot,
                blend_rgb(pal.border_lo, tint, 110),
                pal.border_lo,
                210,
                None,
            );
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                (bp.x + bp.w / 2) as i32,
                (bp.y as f32 + (bp.h as f32 - 17.0 * sf) * 0.42) as i32,
                badge_txt,
                17.0 * sf,
                1,
                true,
                tint,
            );

            // Multi-line wrapped widget body + subtle interactive tap footer
            let btop = wy + (46.0 * sf) as usize;
            let footer_h = (34.0 * sf) as usize;
            let bavail = (rect.y + rect.h).saturating_sub(btop + footer_h + (10.0 * sf) as usize);
            let bline_h = (35.0 * sf).round() as usize;
            let bmax = (bavail / bline_h).max(1);
            let bmax_px = rect.w.saturating_sub((60.0 * sf) as usize) as i32;
            let wlines = wrap_styled_lines(&widget.content, bmax_px, px_card_body, bmax);
            for (li, l) in wlines.iter().enumerate() {
                ui_text(
                    pix,
                    pitch,
                    w,
                    h,
                    font,
                    wx as i32,
                    (btop + li * bline_h) as i32,
                    &l.text,
                    px_card_body,
                    0,
                    false,
                    pal.ink_sub,
                );
            }
            // Subtle bottom hint anchored cleanly to card footer
            ui_text(
                pix,
                pitch,
                w,
                h,
                font,
                wx as i32,
                (rect.y + rect.h).saturating_sub((36.0 * sf) as usize) as i32,
                "轻点卡片 · 展开详情",
                18.0 * sf,
                0,
                false,
                pal.dim,
            );
        }
    }

    // 7. Bottom Ergonomic Thumb Dock
    // 7a. Row 1: Rounded Luminous Quick-Action Pills
    let pill_r = (34.0 * sf).round() as usize;
    for (idx, (rect, act)) in layout.action_rects.iter().zip(cfg.actions.iter()).enumerate() {
        let is_active = meta.active_action == Some(idx);
        let dot_col = match idx {
            0 => pal.accent,
            1 => pal.accent2,
            _ => 0x00A8_55F7,
        };
        if is_active {
            // Soft outer neon glow around active pressed pill + 0ms gradient fill
            paint_radial_glow(
                pix,
                pitch,
                w,
                h,
                (rect.x + rect.w / 2) as i32,
                (rect.y + rect.h / 2) as i32,
                (rect.w as i32 * 55 / 100).max(90),
                pal.accent,
                85,
                pal.is_light,
            );
            fill_glass_rect(
                pix,
                pitch,
                w,
                h,
                *rect,
                pill_r,
                pal.accent,
                pal.accent2,
                0x00FF_FFFF,
                pal.accent,
                255,
                Some(0x00FF_FFFF),
            );
        } else {
            fill_glass_rect(
                pix,
                pitch,
                w,
                h,
                *rect,
                pill_r,
                pal.pill_top,
                pal.pill_bot,
                blend_rgb(pal.border_hi, dot_col, 65),
                pal.border_lo,
                235,
                Some(dot_col),
            );
        }
        let fg = if is_active { 0x0002_060A } else { pal.ink };
        let lw = ui_measure(&act.label, px_action, 0);
        let total_w = lw + (22.0 * sf) as i32;
        let sx = (rect.x + rect.w / 2) as i32 - total_w / 2;
        let mid_y = (rect.y + rect.h / 2) as f32;
        fill_circle_aa(
            pix,
            pitch,
            w,
            h,
            sx as f32 + 5.0 * sf,
            mid_y,
            4.6 * sf,
            if is_active { 0x0002_060A } else { dot_col },
            255,
        );
        ui_text(
            pix,
            pitch,
            w,
            h,
            font,
            sx + (18.0 * sf) as i32,
            (mid_y - px_action * 0.56) as i32,
            &act.label,
            px_action,
            0,
            true,
            fg,
        );
    }

    // 7b. Row 2: Iconic Hold-to-Talk Voice Orb Bar with animated breathing waveform
    let vd = layout.voice_dock;
    let vd_r = vd.h / 2;
    let (vd_top, vd_bot, vd_border, vd_sheen) = if meta.holding {
        (0x003B_1709, 0x001E_0A05, pal.listen, pal.listen)
    } else {
        (
            blend_rgb(pal.pill_top, pal.accent, 22),
            pal.pill_bot,
            blend_rgb(pal.accent, pal.accent2, 110),
            pal.accent,
        )
    };
    fill_glass_rect(
        pix,
        pitch,
        w,
        h,
        vd,
        vd_r,
        vd_top,
        vd_bot,
        vd_border,
        blend_rgb(pal.border_lo, vd_border, 90),
        242,
        Some(vd_sheen),
    );
    let voice_label = if meta.holding {
        "正在聆听 · 松开发送语音"
    } else {
        "按住说话 · 随时唤醒白泽"
    };
    let wave_w = (7 * 6 + 6 * 8) as usize;
    let vtw = ui_measure(voice_label, px_voice, 0) as usize;
    let group_w = wave_w + (24.0 * sf) as usize + vtw;
    let group_x = vd.x + vd.w.saturating_sub(group_w) / 2;
    let vd_mid_y = vd.y + vd.h / 2;
    paint_waveform(
        pix,
        pitch,
        w,
        h,
        group_x,
        vd_mid_y,
        (46.0 * sf).round() as usize,
        if meta.holding { pal.listen } else { pal.accent },
        if meta.holding { 0x00EB_3300 } else { pal.accent2 },
        meta.phase,
        meta.holding,
    );
    ui_text(
        pix,
        pitch,
        w,
        h,
        font,
        (group_x + wave_w + (24.0 * sf) as usize) as i32,
        (vd_mid_y as f32 - px_voice * 0.56) as i32,
        voice_label,
        px_voice,
        0,
        true,
        if meta.holding { pal.listen } else { pal.ink },
    );

    // 7c. Subtle flagship home indicator bar
    let ind_w = (w * 20 / 100).clamp(120, 220);
    let ind_h = 6usize;
    let ind_y = h.saturating_sub((16.0 * sf).round().max(12.0) as usize);
    fill_glass_rect(
        pix,
        pitch,
        w,
        h,
        Rect {
            x: (w.saturating_sub(ind_w)) / 2,
            y: ind_y,
            w: ind_w,
            h: ind_h,
        },
        3,
        pal.dim,
        pal.dim,
        pal.dim,
        pal.dim,
        95,
        None,
    );

    // 8. Optional High-Risk Approval Modal Overlay
    if let Some(ap) = meta.approval {
        let modal_y = h * 34 / 100;
        let modal_h = h * 40 / 100;
        let modal = Rect {
            x: pad,
            y: modal_y,
            w: w.saturating_sub(pad * 2),
            h: modal_h,
        };
        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            modal,
            card_r,
            0x001B_1412,
            0x000E_0A0A,
            pal.warn,
            pal.border_lo,
            248,
            Some(pal.warn),
        );
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            cx,
            (modal_y + (44.0 * sf) as usize) as i32,
            &ap.title,
            34.0 * sf,
            0,
            true,
            pal.warn,
        );
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            cx,
            (modal_y + (110.0 * sf) as usize) as i32,
            &ap.detail,
            26.0 * sf,
            0,
            false,
            pal.ink,
        );
        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            layout.reject_rect,
            layout.reject_rect.h / 2,
            0x007F_1D1D,
            0x0045_0A0A,
            0x00EF_4444,
            0x007F_1D1D,
            245,
            None,
        );
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            (layout.reject_rect.x + layout.reject_rect.w / 2) as i32,
            (layout.reject_rect.y as f32 + (layout.reject_rect.h as f32 - px_action) * 0.44) as i32,
            "拒绝",
            px_action,
            0,
            true,
            0x00FE_E2E2,
        );
        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            layout.approve_rect,
            layout.approve_rect.h / 2,
            pal.accent,
            pal.accent2,
            0x00FF_FFFF,
            pal.accent,
            255,
            None,
        );
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            (layout.approve_rect.x + layout.approve_rect.w / 2) as i32,
            (layout.approve_rect.y as f32 + (layout.approve_rect.h as f32 - px_action) * 0.44) as i32,
            "确认执行",
            px_action,
            0,
            true,
            0x0002_060A,
        );
    }

    layout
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
    ui_reload_pending: bool,
    dirty: bool,
}

/// Live Phone Shell runtime wired into `aginx-term`'s DRM event loop.
pub struct PhoneShellRuntime {
    pub home_dir: PathBuf,
    pub socket_path: PathBuf,
    pub net_warn_path: PathBuf,
    pub cfg: PhoneUiConfig,
    pub telemetry: DeviceTelemetry,
    pub last_layout: Option<PhoneLayout>,
    shared: Arc<Mutex<LiveAgentState>>,
    last_fs_check: Instant,
    last_net_check: Instant,
    last_tel_check: Instant,
    last_net_warn: Option<String>,
}

impl PhoneShellRuntime {
    pub fn new(home_dir: PathBuf, socket_path: PathBuf) -> Self {
        Self::with_warn_path(home_dir, socket_path, PathBuf::from(WARN_NET_PATH))
    }

    pub fn with_warn_path(
        home_dir: PathBuf,
        socket_path: PathBuf,
        net_warn_path: PathBuf,
    ) -> Self {
        let cfg = PhoneUiConfig::load(&home_dir);
        let telemetry = DeviceTelemetry::sample(&home_dir);
        let last_net_warn = read_net_warning(&net_warn_path);
        Self {
            home_dir,
            socket_path,
            net_warn_path,
            cfg,
            telemetry,
            last_layout: None,
            shared: Arc::new(Mutex::new(LiveAgentState::default())),
            last_fs_check: Instant::now(),
            last_net_check: Instant::now(),
            last_tel_check: Instant::now(),
            last_net_warn,
        }
    }

    /// True when Phone Shell should take ownership of the Talk/Home face:
    /// `/home/ui/` exists OR `/run/aginx-agent.sock` is live OR `BAIZE_PHONE_UI=1`.
    pub fn is_active(&self) -> bool {
        if std::env::var("BAIZE_PHONE_UI").as_deref() == Ok("1") {
            return true;
        }
        self.home_dir.join("ui").is_dir() || self.socket_path.exists()
    }

    /// Poll worker updates, real-time `/run/aginx-warn/net`, telemetry, and `/home/ui/` reloads.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        let mut need_reload = false;
        if let Ok(mut st) = self.shared.lock() {
            if st.dirty {
                st.dirty = false;
                changed = true;
            }
            if st.ui_reload_pending {
                st.ui_reload_pending = false;
                need_reload = true;
            }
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
        if need_reload || self.last_fs_check.elapsed() >= Duration::from_secs(5) {
            self.last_fs_check = Instant::now();
            let fresh = PhoneUiConfig::load(&self.home_dir);
            if fresh.theme != self.cfg.theme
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

    pub fn hit_action(&self, x: usize, y: usize) -> Option<(usize, QuickAction)> {
        let layout = self.last_layout.as_ref()?;
        for (i, r) in layout.action_rects.iter().enumerate() {
            if r.contains(x, y) {
                return self.cfg.actions.get(i).cloned().map(|a| (i, a));
            }
        }
        None
    }

    /// Tapping a Bento widget card while idle asks baize to expand or refresh that card's topic.
    pub fn hit_widget_action(&self, x: usize, y: usize) -> Option<QuickAction> {
        if let Ok(st) = self.shared.lock() {
            if st.busy || st.reply_body.is_some() {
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
                    });
                }
            }
        }
        None
    }

    /// Dismiss expanded reply card when owner taps the reply sheet or its dismiss pill.
    pub fn dismiss_reply_if_tapped(&mut self, y: usize, h: usize) -> bool {
        let in_sheet = self
            .last_layout
            .as_ref()
            .map(|l| y >= l.reply_sheet.y && y <= l.reply_sheet.y + l.reply_sheet.h)
            .unwrap_or(y >= h * 38 / 100 && y <= h * 80 / 100);
        if let Ok(mut st) = self.shared.lock() {
            if !st.busy && st.reply_body.is_some() && in_sheet {
                st.reply_body = None;
                st.prompt_echo = None;
                st.live_line = None;
                st.dirty = true;
                return true;
            }
        }
        false
    }

    /// Fire a quick action on a background thread so touch/DRM stays non-blocking.
    pub fn trigger_action(&mut self, idx: Option<usize>, act: &QuickAction) {
        if let Ok(mut st) = self.shared.lock() {
            if st.busy {
                return;
            }
            st.busy = true;
            st.active_action = idx;
            st.prompt_echo = Some(act.prompt.clone());
            st.live_line = Some(format!("正在执行：{}…", act.label));
            st.reply_body = Some(format!("已发送「{}」，白泽正在思考与调用工具…", act.label));
            st.tool_status = Some("connecting aginx-agent".into());
            st.dirty = true;
        }
        let sock = self.socket_path.clone();
        let prompt = act.prompt.clone();
        let shared = Arc::clone(&self.shared);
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
            if let Ok(mut st) = shared.lock() {
                st.busy = false;
                st.active_action = None;
                match res {
                    Ok(done) => {
                        if !done.reply.is_empty() {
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
                telemetry: &self.telemetry,
                approval: None,
            },
        );
        self.last_layout = Some(layout);
    }
}

/// Synchronous UDS bridge from `aginx-term` to `aginx-agent serve` (zero tokio dependency).
#[derive(Debug, Clone)]
pub struct AgentTurnReply {
    pub reply: String,
    pub ui_reloaded: bool,
}

#[derive(Debug, Clone)]
pub enum ShellStreamEvent {
    Chunk(String),
    ToolStatus { name: String, status: String },
    UiReload,
}

pub fn send_agent_prompt<F>(
    socket_path: &Path,
    agent: &str,
    conv: &str,
    message: &str,
    mut on_event: F,
) -> Result<AgentTurnReply, String>
where
    F: FnMut(ShellStreamEvent),
{
    let mut stream = UnixStream::connect(socket_path)
        .map_err(|e| format!("无法连接 aginx-agent ({}): {e}", socket_path.display()))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "prompt",
        "params": {
            "agent": agent,
            "conversation": conv,
            "message": message,
        }
    });
    let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .map_err(|e| format!("发送请求失败: {e}"))?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);
    let mut buf = String::new();
    let mut ui_reloaded = false;

    loop {
        buf.clear();
        let n = reader
            .read_line(&mut buf)
            .map_err(|e| format!("读取响应失败: {e}"))?;
        if n == 0 {
            return Err("aginx-agent 连接意外关闭".into());
        }
        let v: Value = serde_json::from_str(&buf).map_err(|e| format!("响应 JSON 无效: {e}"))?;
        if v.get("method").and_then(|m| m.as_str()) == Some("agent/event") {
            if let Some(p) = v.get("params") {
                match p.get("event").and_then(|e| e.as_str()) {
                    Some("chunk") => {
                        if let Some(t) = p.get("text").and_then(|x| x.as_str()) {
                            on_event(ShellStreamEvent::Chunk(t.to_string()));
                        }
                    }
                    Some("tool_status") => {
                        on_event(ShellStreamEvent::ToolStatus {
                            name: p.get("name").and_then(|x| x.as_str()).unwrap_or("").into(),
                            status: p.get("status").and_then(|x| x.as_str()).unwrap_or("").into(),
                        });
                    }
                    Some("ui_reload") => {
                        ui_reloaded = true;
                        on_event(ShellStreamEvent::UiReload);
                    }
                    _ => {}
                }
            }
            continue;
        }
        if let Some(err) = v.get("error") {
            return Err(err
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("agent error")
                .to_string());
        }
        if let Some(res) = v.get("result") {
            return Ok(AgentTurnReply {
                reply: res["reply"].as_str().unwrap_or("").to_string(),
                ui_reloaded: ui_reloaded || res["uiReloaded"].as_bool().unwrap_or(false),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

        // Render onto an offscreen 720x1280 framebuffer (host-safe, zero DRM required)
        let (w, h) = (720usize, 1280usize);
        let mut pix = vec![0u32; w * h];
        let font = [[0u8; 8]; 128];
        let approval = ApprovalPrompt {
            title: "发布确认".into(),
            detail: "确认发布公众号草稿？".into(),
        };
        let layout = render_phone_shell(
            &mut pix,
            w,
            w,
            h,
            &font,
            &cfg,
            &FrameMeta {
                time: "08:15",
                net: true,
                net_warn: None,
                breath: 8,
                phase: 6,
                holding: false,
                thinking: false,
                active_action: Some(0),
                prompt_echo: Some("读早报"),
                live_line: None,
                reply_body: Some("**晨报摘要**\n- 机身全绿\n- 太史公等发令"),
                tool_status: Some("[ui_write] running"),
                telemetry: &tel,
                approval: Some(&approval),
            },
        );

        // Verify framebuffer actually painted aurora/glass non-background pixels
        assert!(pix.iter().any(|&c| c != cfg.palette().bg));

        // Verify touch hit-testing on action pill & approval buttons
        let r = layout.action_rects[0];
        let hit = layout.hit_action(&cfg, r.x + 10, r.y + 10).unwrap();
        assert_eq!(hit.key, "brief");
        assert_eq!(
            layout.hit_approval(layout.approve_rect.x + 10, layout.approve_rect.y + 10),
            Some(true)
        );
        assert_eq!(
            layout.hit_approval(layout.reject_rect.x + 10, layout.reject_rect.y + 10),
            Some(false)
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// Negative: malformed `/home/ui/theme.toml` must fall back safely without panicking.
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

    /// End-to-end runtime test: PhoneShellRuntime triggers a quick action over real UDS,
    /// streams reply, receives ui_reload, and hot-reloads the new `/home/ui/theme.toml`!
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

            // Simulate agent editing /home/ui/theme.toml and emitting ui_reload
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

        // Poll until worker completes & hot-reloads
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

    /// Positive + Negative: live network status must turn false (no fake green dot)
    /// when `net-watch` writes `/run/aginx-warn/net`, and recover when cleared.
    #[test]
    fn live_net_status_tracks_net_watch_warn_file() {
        let dir = std::env::temp_dir().join(format!("baize-phone-netwarn-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let warn = dir.join("net");

        // Positive: boot internet ok + no warn file => online
        assert!(live_net_ok(true, &warn));
        assert_eq!(read_net_warning(&warn), None);

        // Negative: net-watch writes disconnect warning => offline + banner text
        fs::write(&warn, "无网络 · 自动重连中\n").unwrap();
        assert!(!live_net_ok(true, &warn));
        assert_eq!(
            read_net_warning(&warn).as_deref(),
            Some("无网络 · 自动重连中")
        );

        // Negative: boot internet false even with no warn file => offline
        let _ = fs::remove_file(&warn);
        assert!(!live_net_ok(false, &warn));

        let _ = fs::remove_dir_all(&dir);
    }
}
