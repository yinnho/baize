//! L3 Phone Shell declarative UI renderer, runtime state & `aginx-agent` UDS bridge (SHELL.md).
//!
//! Reads `/home/ui/{theme.toml, actions.toml, widgets/*.toml}` (same schema as
//! Terminal Shell), paints the baize beast avatar + declarative widget cards +
//! touchable quick-action pills + live tool-status/streaming reply + approval
//! modal directly into the DRM framebuffer (`&mut [u32]`), and streams live
//! turns from `/run/aginx-agent.sock` on a non-blocking worker thread.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{draw_centered, draw_text, fill_disk, fill_rect, talk, text_w};

pub const DEFAULT_AGENT_SOCKET: &str = "/run/aginx-agent.sock";
pub const WARN_NET_PATH: &str = "/run/aginx-warn/net";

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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ThemeConfig {
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default = "default_accent")]
    pub accent: String,
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default = "default_greeting")]
    pub greeting: String,
    #[serde(default = "default_persona_label")]
    pub persona_label: String,
}

fn default_mode() -> String {
    "dark".to_string()
}
fn default_accent() -> String {
    "#38bdf8".to_string()
}
fn default_title() -> String {
    "baize · 白泽".to_string()
}
fn default_greeting() -> String {
    "按住屏幕或侧键说话".to_string()
}
fn default_persona_label() -> String {
    "白泽".to_string()
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            accent: default_accent(),
            title: default_title(),
            greeting: default_greeting(),
            persona_label: default_persona_label(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: u32,
    pub card_bg: u32,
    pub ink: u32,
    pub dim: u32,
    pub accent: u32,
    pub warn: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuickAction {
    pub key: String,
    pub label: String,
    pub prompt: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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
    pub subtitle: Option<String>,
    #[serde(default)]
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct PhoneUiConfig {
    pub theme: ThemeConfig,
    pub actions: Vec<QuickAction>,
    pub widgets: Vec<WidgetCard>,
    /// True if any `/home/ui/` file was malformed and fell back to Built-in Safe Shell.
    pub fell_back: bool,
    pub warnings: Vec<String>,
}

impl Default for PhoneUiConfig {
    fn default() -> Self {
        Self {
            theme: ThemeConfig::default(),
            actions: Vec::new(),
            widgets: Vec::new(),
            fell_back: false,
            warnings: Vec::new(),
        }
    }
}

impl PhoneUiConfig {
    /// Load `/home/ui/` with Built-in Safe Shell fallback: malformed files never brick the phone.
    pub fn load(home_dir: &Path) -> Self {
        let ui_dir = home_dir.join("ui");
        if !ui_dir.is_dir() {
            return Self::default();
        }
        let mut cfg = Self::default();

        let theme_path = ui_dir.join("theme.toml");
        if theme_path.is_file() {
            match fs::read_to_string(&theme_path)
                .ok()
                .and_then(|s| toml::from_str::<ThemeConfig>(&s).ok())
            {
                Some(t) => cfg.theme = t,
                None => {
                    cfg.fell_back = true;
                    cfg.warnings.push("theme.toml 异常，已回退安全默认主题".into());
                }
            }
        }

        let actions_path = ui_dir.join("actions.toml");
        if actions_path.is_file() {
            match fs::read_to_string(&actions_path)
                .ok()
                .and_then(|s| toml::from_str::<ActionsFile>(&s).ok())
            {
                Some(af) => cfg.actions = af.action,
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
        let accent = parse_hex_rgb(&self.theme.accent).unwrap_or(0x0038_BDF8);
        if self.theme.mode.eq_ignore_ascii_case("light") {
            Palette {
                bg: 0x00F4_F6F5,
                card_bg: 0x00E4_E9E7,
                ink: 0x0011_1614,
                dim: 0x0056_625D,
                accent,
                warn: 0x00D9_7706,
            }
        } else {
            Palette {
                bg: 0x000A_0D0C,
                card_bg: 0x0016_1D1A,
                ink: 0x00F3_F6F4,
                dim: 0x009A_A09C,
                accent,
                warn: 0x00F5_9E0B,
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
    pub beast_cy: i32,
    pub beast_r: i32,
    pub widget_rects: Vec<Rect>,
    pub action_rects: Vec<Rect>,
    pub approve_rect: Rect,
    pub reject_rect: Rect,
}

impl PhoneLayout {
    pub fn compute(w: usize, h: usize, cfg: &PhoneUiConfig) -> Self {
        let pad = (w / 18).max(24);
        let usable_w = w.saturating_sub(pad * 2);

        // Beast avatar sits cleanly in the upper-middle hero band
        let beast_r = ((w.min(h) as i32) * 14 / 100).clamp(72, 180);
        let beast_cy = (h as i32 * 24 / 100).max(beast_r + 140);

        // Declarative widgets sit below the hero + greeting/status line
        let mut widget_rects = Vec::new();
        let mut cur_y = (h * 45 / 100).max((beast_cy + beast_r + 130) as usize);
        let card_h = (h / 15).clamp(112, 162);
        let gap = 24;
        let max_widgets_bottom = h * 80 / 100;
        for _ in cfg.widgets.iter().take(3) {
            if cur_y + card_h > max_widgets_bottom {
                break;
            }
            widget_rects.push(Rect {
                x: pad,
                y: cur_y,
                w: usable_w,
                h: card_h,
            });
            cur_y += card_h + gap;
        }

        // Quick-action touch pills sit in a clean row near the bottom safe zone
        let mut action_rects = Vec::new();
        let pill_h = (h / 22).clamp(76, 112);
        let pill_y = h.saturating_sub(pill_h + pad * 2);
        let shown = cfg.actions.len().min(3);
        if shown > 0 {
            let col_gap = 18;
            let pill_w = (usable_w.saturating_sub(col_gap * (shown - 1))) / shown;
            for i in 0..shown {
                action_rects.push(Rect {
                    x: pad + i * (pill_w + col_gap),
                    y: pill_y,
                    w: pill_w,
                    h: pill_h,
                });
            }
        }

        // Approval modal buttons (centered lower half)
        let btn_w = (usable_w.saturating_sub(24)) / 2;
        let btn_h = 96;
        let btn_y = (h * 64 / 100).min(h.saturating_sub(btn_h + pad));
        let reject_rect = Rect {
            x: pad,
            y: btn_y,
            w: btn_w,
            h: btn_h,
        };
        let approve_rect = Rect {
            x: pad + btn_w + 24,
            y: btn_y,
            w: btn_w,
            h: btn_h,
        };

        Self {
            beast_cy,
            beast_r,
            widget_rects,
            action_rects,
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
    pub holding: bool,
    pub thinking: bool,
    pub active_action: Option<usize>,
    pub live_line: Option<&'a str>,
    pub reply_body: Option<&'a str>,
    pub tool_status: Option<&'a str>,
    pub approval: Option<&'a ApprovalPrompt>,
}

/// Strip simple markdown punctuation and wrap text into pixel-bounded lines for the reply card.
pub fn wrap_reply_lines(raw: &str, max_px: usize, scale: usize, max_lines: usize) -> Vec<String> {
    let cleaned = raw.replace("**", "").replace('`', "");
    let mut lines: Vec<String> = Vec::new();
    for para in cleaned.lines() {
        let p = para.trim().trim_start_matches('#').trim();
        if p.is_empty() {
            continue;
        }
        let mut cur = String::new();
        for ch in p.chars() {
            let next_w = text_w(&cur, scale) + text_w(&ch.to_string(), scale);
            if next_w > max_px && !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
                if lines.len() >= max_lines {
                    return lines;
                }
            }
            cur.push(ch);
        }
        if !cur.is_empty() {
            lines.push(cur);
            if lines.len() >= max_lines {
                return lines;
            }
        }
    }
    lines
}

/// Render the full Doubao-style Phone Shell onto an in-memory DRM framebuffer (`&mut [u32]`).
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
    let pad = (w / 18).max(24) as i32;

    // 1. Background
    fill_rect(pix, pitch, w, h, 0, 0, w as i32, h as i32, pal.bg);

    // 2. Top status bar (time left, title center, net dot right)
    let status_y = 28;
    draw_text(pix, pitch, w, h, font, pad, status_y, meta.time, 3, pal.dim);
    draw_centered(pix, pitch, w, h, font, status_y, &cfg.theme.title, 4, pal.accent);
    let dot_col = if meta.net { pal.accent } else { pal.warn };
    fill_disk(pix, pitch, w, h, w as i32 - pad - 12, status_y + 14, 10, dot_col);

    // 3. Safe-shell fallback pill or live network warning banner
    if let Some(nw) = meta.net_warn {
        draw_centered(pix, pitch, w, h, font, 84, nw, 2, pal.warn);
    } else if cfg.fell_back {
        draw_centered(pix, pitch, w, h, font, 84, "SAFE SHELL FALLBACK", 2, pal.warn);
    }

    // 4. Real animated baize beast avatar (SCIS frames)
    talk::paint_beast(
        pix,
        pitch,
        w,
        h,
        talk::Disc {
            cx: w as i32 / 2,
            cy: layout.beast_cy,
            r: layout.beast_r,
        },
        meta.holding,
        meta.breath,
        meta.thinking,
    );

    // 5. Greeting or live streaming reply line below the beast
    let line_y = layout.beast_cy + layout.beast_r + 36;
    let subtitle = meta.live_line.unwrap_or(&cfg.theme.greeting);
    let clipped: String = subtitle.chars().take(28).collect();
    draw_centered(
        pix,
        pitch,
        w,
        h,
        font,
        line_y,
        &clipped,
        3,
        if meta.live_line.is_some() { pal.ink } else { pal.dim },
    );

    // 6. Live tool-status capsule (e.g. `[tool:ui_write] running`)
    if let Some(st) = meta.tool_status {
        draw_centered(pix, pitch, w, h, font, line_y + 44, st, 2, pal.accent);
    }

    // 7. Either expanded multi-line Reply Card OR declarative `/home/ui/widgets/*.toml` cards
    if let Some(reply) = meta.reply_body {
        let mpad = (w / 18).max(24);
        let card_x = mpad;
        let card_y = (h * 43 / 100).max((line_y + 84) as usize);
        let card_w = w.saturating_sub(mpad * 2);
        let bottom_limit = layout
            .action_rects
            .first()
            .map(|r| r.y.saturating_sub(28))
            .unwrap_or(h * 82 / 100);
        let card_h = bottom_limit.saturating_sub(card_y).max(160);

        fill_rect(
            pix,
            pitch,
            w,
            h,
            card_x as i32,
            card_y as i32,
            card_w as i32,
            card_h as i32,
            pal.card_bg,
        );
        fill_rect(
            pix,
            pitch,
            w,
            h,
            card_x as i32,
            card_y as i32,
            8,
            card_h as i32,
            pal.accent,
        );
        draw_text(
            pix,
            pitch,
            w,
            h,
            font,
            (card_x + 28) as i32,
            (card_y + 20) as i32,
            &format!("{} 回复", cfg.theme.persona_label),
            3,
            pal.accent,
        );
        let dismiss_txt = "点此处收起";
        let dw = text_w(dismiss_txt, 2);
        draw_text(
            pix,
            pitch,
            w,
            h,
            font,
            (card_x + card_w).saturating_sub(dw + 24) as i32,
            (card_y + 24) as i32,
            dismiss_txt,
            2,
            pal.dim,
        );

        let line_h = 40usize;
        let max_lines = card_h.saturating_sub(84) / line_h;
        let wrapped = wrap_reply_lines(reply, card_w.saturating_sub(56), 3, max_lines.max(2));
        for (i, line) in wrapped.iter().enumerate() {
            draw_text(
                pix,
                pitch,
                w,
                h,
                font,
                (card_x + 28) as i32,
                (card_y + 68 + i * line_h) as i32,
                line,
                3,
                pal.ink,
            );
        }
    } else {
        for (rect, widget) in layout.widget_rects.iter().zip(cfg.widgets.iter()) {
            fill_rect(
                pix,
                pitch,
                w,
                h,
                rect.x as i32,
                rect.y as i32,
                rect.w as i32,
                rect.h as i32,
                pal.card_bg,
            );
            fill_rect(
                pix,
                pitch,
                w,
                h,
                rect.x as i32,
                rect.y as i32,
                8,
                rect.h as i32,
                pal.accent,
            );
            draw_text(
                pix,
                pitch,
                w,
                h,
                font,
                (rect.x + 32) as i32,
                (rect.y + 28) as i32,
                &widget.title,
                4,
                pal.ink,
            );
            if let Some(sub) = &widget.subtitle {
                let sw = text_w(sub, 2);
                let sx = (rect.x + rect.w).saturating_sub(sw + 28) as i32;
                draw_text(pix, pitch, w, h, font, sx, (rect.y + 36) as i32, sub, 2, pal.accent);
            }
            if let Some(first_line) = widget.content.lines().next() {
                let body: String = first_line.chars().take(24).collect();
                draw_text(
                    pix,
                    pitch,
                    w,
                    h,
                    font,
                    (rect.x + 32) as i32,
                    (rect.y + 88) as i32,
                    &body,
                    3,
                    pal.dim,
                );
            }
        }
    }

    // 8. Touchable `/home/ui/actions.toml` quick-action pills (instant inverted highlight when active)
    for (idx, (rect, act)) in layout.action_rects.iter().zip(cfg.actions.iter()).enumerate() {
        let is_active = meta.active_action == Some(idx);
        let bg_col = if is_active { pal.accent } else { pal.card_bg };
        let fg_col = if is_active { pal.bg } else { pal.ink };
        fill_rect(
            pix,
            pitch,
            w,
            h,
            rect.x as i32,
            rect.y as i32,
            rect.w as i32,
            rect.h as i32,
            bg_col,
        );
        fill_rect(
            pix,
            pitch,
            w,
            h,
            rect.x as i32,
            rect.y as i32,
            rect.w as i32,
            4,
            pal.accent,
        );
        let tw = text_w(&act.label, 3);
        let tx = (rect.x + rect.w.saturating_sub(tw) / 2) as i32;
        let ty = (rect.y + rect.h.saturating_sub(24) / 2) as i32;
        draw_text(pix, pitch, w, h, font, tx, ty, &act.label, 3, fg_col);
    }

    // 9. Optional high-risk approval modal overlay
    if let Some(ap) = meta.approval {
        let modal_y = h * 36 / 100;
        let modal_h = h * 38 / 100;
        let mpad = (w / 18).max(24);
        fill_rect(
            pix,
            pitch,
            w,
            h,
            mpad as i32,
            modal_y as i32,
            w.saturating_sub(mpad * 2) as i32,
            modal_h as i32,
            pal.card_bg,
        );
        draw_centered(
            pix,
            pitch,
            w,
            h,
            font,
            (modal_y + 36) as i32,
            &ap.title,
            4,
            pal.warn,
        );
        draw_centered(
            pix,
            pitch,
            w,
            h,
            font,
            (modal_y + 104) as i32,
            &ap.detail,
            3,
            pal.ink,
        );
        fill_rect(
            pix,
            pitch,
            w,
            h,
            layout.reject_rect.x as i32,
            layout.reject_rect.y as i32,
            layout.reject_rect.w as i32,
            layout.reject_rect.h as i32,
            0x007F_1D1D,
        );
        fill_rect(
            pix,
            pitch,
            w,
            h,
            layout.approve_rect.x as i32,
            layout.approve_rect.y as i32,
            layout.approve_rect.w as i32,
            layout.approve_rect.h as i32,
            pal.accent,
        );
    }

    layout
}

/// Shared non-blocking state between the DRM main loop and the UDS worker thread.
#[derive(Debug, Default)]
struct LiveAgentState {
    busy: bool,
    active_action: Option<usize>,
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
    pub last_layout: Option<PhoneLayout>,
    shared: Arc<Mutex<LiveAgentState>>,
    last_fs_check: Instant,
    last_net_check: Instant,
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
        let last_net_warn = read_net_warning(&net_warn_path);
        Self {
            home_dir,
            socket_path,
            net_warn_path,
            cfg,
            last_layout: None,
            shared: Arc::new(Mutex::new(LiveAgentState::default())),
            last_fs_check: Instant::now(),
            last_net_check: Instant::now(),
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

    /// Poll worker updates, real-time `/run/aginx-warn/net`, and `/home/ui/` reloads.
    /// Returns `true` if redraw needed.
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

    /// Dismiss expanded reply card when owner taps the middle card band.
    pub fn dismiss_reply_if_tapped(&mut self, y: usize, h: usize) -> bool {
        if let Ok(mut st) = self.shared.lock() {
            if !st.busy && st.reply_body.is_some() && y >= h * 42 / 100 && y <= h * 84 / 100 {
                st.reply_body = None;
                st.live_line = None;
                st.dirty = true;
                return true;
            }
        }
        false
    }

    /// Fire a quick action on a background thread so touch/DRM stays non-blocking.
    pub fn trigger_action(&mut self, idx: usize, act: &QuickAction) {
        if let Ok(mut st) = self.shared.lock() {
            if st.busy {
                return;
            }
            st.busy = true;
            st.active_action = Some(idx);
            st.live_line = Some(format!("正在执行：{}…", act.label));
            st.reply_body = Some(format!("已发送「{}」，白泽正在思考与调工具…", act.label));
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
        holding: bool,
    ) {
        let (busy, active_action, live_line, reply_body, tool_status) = self
            .shared
            .lock()
            .map(|s| {
                (
                    s.busy,
                    s.active_action,
                    s.live_line.clone(),
                    s.reply_body.clone(),
                    s.tool_status.clone(),
                )
            })
            .unwrap_or((false, None, None, None, None));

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
                holding,
                thinking: busy,
                active_action,
                live_line: live_line.as_deref(),
                reply_body: reply_body.as_deref(),
                tool_status: tool_status.as_deref(),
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
                holding: false,
                thinking: false,
                active_action: Some(0),
                live_line: None,
                reply_body: Some("这是多行自动换行的白泽回复内容测试。"),
                tool_status: Some("[ui_write] running"),
                approval: Some(&approval),
            },
        );

        // Verify framebuffer actually drew accent pixels
        assert!(pix.iter().any(|&c| c == 0x0022_C55E));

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
        assert_eq!(cfg.palette().accent, 0x0038_BDF8);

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
        rt.trigger_action(0, &act);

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
