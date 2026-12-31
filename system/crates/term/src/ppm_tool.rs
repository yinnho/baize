//! Offline PPM framebuffer dump & host visual-verification harness (`aginx-term --ppm`).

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
    let tui_bar_h = tui_toolbar_height(w, h);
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
