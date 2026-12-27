//! Offline PPM framebuffer dump & host visual-verification harnesses
//! (`aginx-term --ppm` / `--ppm-phone` / `--ppm-phone-preset`).

use std::io::Write as _;

use crate::font;
use crate::gfx::fill_rect;
use crate::ime_ui::{self, DictationController, KeyboardMode};
use crate::input::InputEvent;
use crate::kb::Kb;
use crate::phone_ui;
use crate::pinyin;
use crate::pty::tui_toolbar_height;
use crate::term::Term;
use crate::tui_render::{term_cell_geom, Render};

// ---------------- host PPM dumps & power off ----------------

pub fn ppm_dump(path: &str, pix: &[u32], w: usize, h: usize, pitch: usize) -> std::io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    write!(f, "P6\n{} {}\n255\n", w, h)?;
    let mut row = Vec::with_capacity(w * 3);
    for y in 0..h {
        row.clear();
        for x in 0..w {
            let p = pix[y * pitch + x];
            row.push(((p >> 16) & 0xff) as u8);
            row.push(((p >> 8) & 0xff) as u8);
            row.push((p & 0xff) as u8);
        }
        f.write_all(&row)?;
    }
    Ok(())
}


fn host_panel() -> (usize, usize) {
    if std::env::var_os(hwd::DEVICE_TOML_ENV).is_none()
        && !std::path::Path::new(hwd::DEVICE_TOML_PATH).exists()
    {
        unsafe {
            std::env::set_var(
                hwd::DEVICE_TOML_ENV,
                concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../devices/redfin/device.toml" // D14-exempt: committed real profile
                ),
            );
        }
    }
    let p = &hwd::load_or_exit().panel;
    (p.width as usize, p.height as usize)
}

pub fn host_ppm(out: &str) {
    let font = font::font_init();
    let (w, h) = host_panel();
    let pitch = w;
    let kg = Kb::geom(w, h);
    let tui_bar_h = tui_toolbar_height(h);
    let r = Render { font: &font, w, h, pitch };
    let cfg = phone_ui::PhoneUiConfig::load(&phone_ui::resolve_home_dir());

    let area_top0 = tui_bar_h + 16;
    let area_h0 = KeyboardMode::Tui.top_y(&kg).saturating_sub(area_top0);
    let sc0: usize = std::env::var("AGINX_TERM_PPM_SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4);
    let cg0 = term_cell_geom(w, sc0);
    let cols0: usize = std::env::var("AGINX_TERM_PPM_COLS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| (w.saturating_sub(2 * cg0.x_off) / cg0.cell_w).max(20));
    let rows0: usize = std::env::var("AGINX_TERM_PPM_ROWS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| (area_h0 / cg0.stride).max(4));
    let mut t = Term::new(cols0, rows0);
    let mut parser = vte::Parser::new();
    let demo_bytes: Vec<u8> = if let Ok(path) = std::env::var("AGINX_TERM_PPM_FILE") {
        std::fs::read(&path).unwrap_or_default()
    } else {
        std::env::var("AGINX_TERM_PPM_DEMO")
            .unwrap_or_else(|_| {
                "root@baize:~# uname -a\r\nLinux baize 5.4.61-android13 aarch64\r\nroot@baize:~# \x1b[1mecho '你好，白泽'\x1b[0m\r\n你好，白泽 — 原生终端在线\r\nroot@baize:~# ".to_string()
            })
            .into_bytes()
    };
    for &b in &demo_bytes {
        parser.advance(&mut t, b);
    }
    let title0 = std::env::var("AGINX_TERM_PPM_TITLE").unwrap_or_else(|_| "终端".into());
    let dictation = DictationController::new();
    let mut pix = vec![0u32; pitch * h];
    fill_rect(&mut pix, pitch, w, h, 0, 0, w as i32, h as i32, t.canvas_bg());
    r.tui_toolbar(&mut pix, tui_bar_h, &title0, true, &cfg);
    r.terminal(&mut pix, &t, area_top0, sc0, true, cg0);
    ime_ui::paint_keyboard(
        &mut pix,
        pitch,
        w,
        h,
        &font,
        &kg,
        &Kb::new(),
        &pinyin::Ime::new(),
        &dictation,
        &cfg,
        KeyboardMode::Tui,
    );
    if let Err(e) = ppm_dump(out, &pix, w, h, pitch) {
        eprintln!("ppm: {e}");
    } else {
        println!("wrote {out}");
    }

    if let Ok(syl) = std::env::var("AGINX_TERM_IME_DEMO") {
        let mut k_idle = Kb::new();
        k_idle.set_pinyin(true);
        let mut pix_web = vec![0x00F6_F6F6u32; pitch * h];
        ime_ui::paint_keyboard(
            &mut pix_web,
            pitch,
            w,
            h,
            &font,
            &kg,
            &k_idle,
            &pinyin::Ime::new(),
            &dictation,
            &cfg,
            KeyboardMode::Web {
                single_line: true,
                has_text: false,
            },
        );
        let web_path = format!("{out}-web");
        if let Err(e) = ppm_dump(&web_path, &pix_web, w, h, pitch) {
            eprintln!("ppm: {e}");
        } else {
            println!("wrote {web_path}");
        }

        let mut k = Kb::new();
        k.set_pinyin(true);
        let mut ime = pinyin::Ime::new();
        for c in syl.chars().filter(|c| c.is_ascii_lowercase() || *c == '\'') {
            ime.feed(&InputEvent::Text(c.to_string()));
        }
        let mut pix_ime = vec![0x00F6_F6F6u32; pitch * h];
        ime_ui::paint_keyboard(
            &mut pix_ime,
            pitch,
            w,
            h,
            &font,
            &kg,
            &k,
            &ime,
            &dictation,
            &cfg,
            KeyboardMode::Web {
                single_line: true,
                has_text: true,
            },
        );
        let ime_path = format!("{out}-ime");
        if let Err(e) = ppm_dump(&ime_path, &pix_ime, w, h, pitch) {
            eprintln!("ppm: {e}");
        } else {
            println!("wrote {ime_path}");
        }
    }
}

pub fn host_ppm_phone(out: &str, mode_arg: &str) {
    let font = font::font_init();
    let (w, h) = host_panel();
    let pitch = w;
    let mut pix = vec![0u32; pitch * h];
    let home = phone_ui::resolve_home_dir();
    let mut cfg = phone_ui::PhoneUiConfig::load(&home);
    let reply_demo = mode_arg == "reply";
    if cfg.widgets.is_empty() {
        cfg.widgets = vec![
            phone_ui::WidgetCard {
                id: "morning".into(),
                title: "今日晨报 · 摘要".into(),
                content: "机身全绿 · Wi-Fi 稳态运行 · 记忆库在线".into(),
                badge: "LIVE".into(),
                action_prompt: "给我一份极简晨报摘要".into(),
            },
            phone_ui::WidgetCard {
                id: "research".into(),
                title: "白泽后台探索".into(),
                content: "原生内核在线 · 支持随时语音或一句话热改本机界面".into(),
                badge: "OPUS".into(),
                action_prompt: "简短汇报一下当前白泽状态".into(),
            },
        ];
    }
    match mode_arg {
        "zen" => {
            cfg.theme.accent = "#f59e0b".into();
            cfg.theme.accent2 = "#ea580c".into();
            cfg.layout = toml::from_str(
                r#"
style = "zen"
[[block]]
type = "status_bar"
variant = "minimal"
[[block]]
type = "spacer"
flex = 1
[[block]]
type = "clock_hero"
size = "lg"
subtext = "专注当下"
[[block]]
type = "quote"
title = "今日一念"
text = "一台设备生一只白泽，各长各的记忆与面孔。"
[[block]]
type = "spacer"
flex = 1
[[block]]
type = "beast_orb"
size = "compact"
[[block]]
type = "voice_bar"
variant = "orb"
"#,
            )
            .unwrap();
        }
        "chat" => {
            cfg.theme.accent = "#38bdf8".into();
            cfg.theme.accent2 = "#818cf8".into();
            cfg.layout = toml::from_str(
                r#"
style = "aurora"
[[block]]
type = "status_bar"
variant = "pill"
[[block]]
type = "beast_orb"
size = "compact"
[[block]]
type = "chat_feed"
title = "白泽 · 常驻对话"
flex = 1
[[block]]
type = "action_grid"
cols = 3
size = "compact"
[[block]]
type = "voice_bar"
variant = "bar"
"#,
            )
            .unwrap();
        }
        "cyber" => {
            cfg.theme.accent = "#00f5d4".into();
            cfg.theme.accent2 = "#3b82f6".into();
            cfg.layout = toml::from_str(
                r#"
style = "cyber"
[[block]]
type = "status_bar"
variant = "minimal"
[[block]]
type = "metric_row"
cols = 3
items = [
  { source = "battery", label = "PWR", bar = true },
  { source = "memory",  label = "MEM", bar = true },
  { source = "uptime",  label = "UP",  bar = false },
]
[[block]]
type = "chat_feed"
title = "AGENT STREAM"
flex = 1
[[block]]
type = "action_grid"
cols = 2
size = "compact"
[[block]]
type = "voice_bar"
variant = "compact"
"#,
            )
            .unwrap();
        }
        _ => {}
    }
    let tel = phone_ui::DeviceTelemetry {
        battery_pct: Some(78),
        charging: true,
        knowledge_count: 132,
        today_turns: 8,
        model_tag: "OPUS".into(),
        uptime_label: "在线 2h18m".into(),
    };
    let chat_sample = vec![
        phone_ui::ChatMessage { is_user: true, text: "今天系统都稳吗？".into() },
        phone_ui::ChatMessage { is_user: false, text: "Wi-Fi 稳态在线，原生内核与微应用正常。".into() },
    ];
    let reply_sample = "**晨报摘要**\n\n- **机身**：全绿，Wi-Fi 稳态 0 断链。\n- **原生内核**：就绪。";
    phone_ui::render_phone_shell(
        &mut pix,
        pitch,
        w,
        h,
        &font,
        &cfg,
        &phone_ui::FrameMeta {
            time: "10:35",
            net: true,
            net_warn: None,
            breath: 12,
            phase: if reply_demo { 10 } else { 5 },
            holding: false,
            thinking: reply_demo,
            active_action: if reply_demo { Some(0) } else { None },
            prompt_echo: if reply_demo { Some("给我一份极简晨报摘要") } else { None },
            live_line: if reply_demo { Some("已完成") } else { None },
            reply_body: if reply_demo { Some(reply_sample) } else { None },
            tool_status: if reply_demo { Some("[knowledge_list] done") } else { None },
            chat_history: &chat_sample,
            telemetry: &tel,
            approval: None,
            voice_status: None,
        },
    );
    if let Err(e) = ppm_dump(out, &pix, w, h, pitch) {
        eprintln!("ppm-phone: {e}");
    } else {
        println!("wrote {out}");
    }
}
