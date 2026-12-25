//! L3 Phone Shell declarative UI renderer & `aginx-agent` UDS bridge (SHELL.md).
//!
//! Reads the same `/home/ui/{theme.toml, actions.toml, widgets/*.toml}` data
//! files as Terminal Shell, renders declarative cards, quick-action touch pills,
//! tool-status capsules, and approval modals directly into the DRM framebuffer
//! (`&mut [u32]`), and streams live turns from `/run/aginx-agent.sock` with
//! zero async/tokio overhead.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{draw_centered, draw_text, fill_rect, text_w};

pub const DEFAULT_AGENT_SOCKET: &str = "/run/aginx-agent.sock";

/// D14/D18 hardware gate: Phone Shell only runs when `hwd` reports `ShellMode::Phone`.
pub fn should_start_phone_shell(dev: &hwd::Device) -> bool {
    dev.capabilities().shell_mode == hwd::ShellMode::Phone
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
    pub widget_rects: Vec<Rect>,
    pub action_rects: Vec<Rect>,
    pub approve_rect: Rect,
    pub reject_rect: Rect,
}

impl PhoneLayout {
    pub fn compute(w: usize, h: usize, cfg: &PhoneUiConfig) -> Self {
        let pad = (w / 18).max(24);
        let usable_w = w.saturating_sub(pad * 2);

        // Widgets occupy the middle band (below header & beast/greeting)
        let mut widget_rects = Vec::new();
        let mut cur_y = (h * 24 / 100).max(160);
        let card_h = (h / 11).clamp(96, 200);
        let gap = 20;
        for _ in cfg.widgets.iter().take(4) {
            if cur_y + card_h > h * 72 / 100 {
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

        // Quick-action pills sit in a 2-column row near the bottom
        let mut action_rects = Vec::new();
        let pill_h = 84;
        let pill_y = h.saturating_sub(pill_h + pad * 2);
        let shown = cfg.actions.len().min(3);
        if shown > 0 {
            let col_gap = 16;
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
        let btn_y = (h * 62 / 100).min(h.saturating_sub(btn_h + pad));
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

/// Render the declarative Phone Shell onto an in-memory DRM framebuffer (`&mut [u32]`).
pub fn render_phone_shell(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    cfg: &PhoneUiConfig,
    tool_status: Option<&str>,
    approval: Option<&ApprovalPrompt>,
) -> PhoneLayout {
    let pal = cfg.palette();
    let layout = PhoneLayout::compute(w, h, cfg);

    // Background
    fill_rect(pix, pitch, w, h, 0, 0, w as i32, h as i32, pal.bg);

    // Header title + greeting
    draw_centered(pix, pitch, w, h, font, 64, &cfg.theme.title, 5, pal.accent);
    draw_centered(pix, pitch, w, h, font, 128, &cfg.theme.greeting, 3, pal.dim);

    // Safe-shell warning pill if any /home/ui/ file fell back
    if cfg.fell_back {
        draw_centered(pix, pitch, w, h, font, 176, "SAFE SHELL FALLBACK", 2, pal.warn);
    }

    // Declarative widget cards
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
        // Accent bar on left edge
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
            (rect.x + 24) as i32,
            (rect.y + 18) as i32,
            &widget.title,
            3,
            pal.ink,
        );
        if let Some(first_line) = widget.content.lines().next() {
            draw_text(
                pix,
                pitch,
                w,
                h,
                font,
                (rect.x + 24) as i32,
                (rect.y + 56) as i32,
                first_line,
                2,
                pal.dim,
            );
        }
    }

    // Live tool-status capsule (when aginx-agent is running a tool)
    if let Some(status) = tool_status {
        let cap_y = (h * 76 / 100) as i32;
        draw_centered(pix, pitch, w, h, font, cap_y, status, 3, pal.accent);
    }

    // Quick-action touch pills
    for (rect, act) in layout.action_rects.iter().zip(cfg.actions.iter()) {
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
        let tw = text_w(&act.label, 3);
        let tx = (rect.x + rect.w.saturating_sub(tw) / 2) as i32;
        let ty = (rect.y + rect.h.saturating_sub(24) / 2) as i32;
        draw_text(pix, pitch, w, h, font, tx, ty, &act.label, 3, pal.ink);
    }

    // Optional high-risk approval modal overlay
    if let Some(ap) = approval {
        let modal_y = h * 36 / 100;
        let modal_h = h * 36 / 100;
        let pad = (w / 18).max(24);
        fill_rect(
            pix,
            pitch,
            w,
            h,
            pad as i32,
            modal_y as i32,
            w.saturating_sub(pad * 2) as i32,
            modal_h as i32,
            pal.card_bg,
        );
        draw_centered(
            pix,
            pitch,
            w,
            h,
            font,
            (modal_y + 32) as i32,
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
            (modal_y + 96) as i32,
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
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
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
        let layout = render_phone_shell(
            &mut pix,
            w,
            w,
            h,
            &font,
            &cfg,
            Some("tool:ui_write"),
            Some(&ApprovalPrompt {
                title: "发布确认".into(),
                detail: "确认发布公众号草稿？".into(),
            }),
        );

        // Verify framebuffer actually drew accent/card pixels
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

    /// End-to-end synchronous UDS bridge test: receives streaming chunks, tool_status, and ui_reload.
    #[test]
    fn phone_uds_bridge_receives_stream_and_ui_reload() {
        let sock = std::env::temp_dir().join(format!("baize-term-uds-{}.sock", std::process::id()));
        let _ = fs::remove_file(&sock);
        let listener = UnixListener::bind(&sock).unwrap();

        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut req = String::new();
            let _ = r.read_line(&mut req).unwrap();

            let responses = [
                r#"{"jsonrpc":"2.0","method":"agent/event","params":{"event":"tool_status","name":"ui_write","status":"running"}}"#,
                r#"{"jsonrpc":"2.0","method":"agent/event","params":{"event":"ui_reload"}}"#,
                r#"{"jsonrpc":"2.0","method":"agent/event","params":{"event":"chunk","text":"主题已更新"}}"#,
                r#"{"jsonrpc":"2.0","id":1,"result":{"reply":"主题已更新","stopReason":"end_turn","steps":2,"uiReloaded":true}}"#,
            ];
            for line in responses {
                writeln!(s, "{line}").unwrap();
            }
            s.flush().unwrap();
        });

        let mut chunks = String::new();
        let mut saw_reload = false;
        let mut saw_tool = false;
        let res = send_agent_prompt(&sock, "system", "phone-1", "换主题", |ev| match ev {
            ShellStreamEvent::Chunk(t) => chunks.push_str(&t),
            ShellStreamEvent::ToolStatus { name, .. } => {
                if name == "ui_write" {
                    saw_tool = true;
                }
            }
            ShellStreamEvent::UiReload => saw_reload = true,
        })
        .unwrap();

        srv.join().unwrap();
        let _ = fs::remove_file(&sock);

        assert_eq!(chunks, "主题已更新");
        assert_eq!(res.reply, "主题已更新");
        assert!(res.ui_reloaded);
        assert!(saw_reload);
        assert!(saw_tool);
    }
}
