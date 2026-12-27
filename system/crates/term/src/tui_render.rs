//! Native TUI terminal cell renderer, box-drawing/block/braille glyphs, TUI top bar,
//! and camera viewfinder frame renderer.

use crate::chrome;
use crate::cjk;
use crate::eye::VoiceView;
use crate::gfx::{self, blend_rgb, draw_centered, fill_rect, glyph, Rect};
use crate::kb;
use crate::launch;
use crate::ui_config::PhoneUiConfig;
use crate::term::{self, Term};
use crate::{BG, GREEN, ROW_GAP, WHITE};

#[derive(Clone, Copy)]
pub struct CellGeom {
    pub cell_w: usize,
    pub cell_h: usize,
    pub stride: usize,
    pub x_off: usize,
}

pub fn term_cell_geom(w: usize, scale: usize) -> CellGeom {
    let (cell_w, cell_h, gap, margin) = match scale {
        0..=3 => (16, 24, 6, 24),
        4 => (22, 32, 8, 24),
        _ => (6 * scale, 8 * scale, ROW_GAP, kb::KB_M),
    };
    let cols = (w.saturating_sub(2 * margin) / cell_w).max(20);
    let x_off = w.saturating_sub(cols * cell_w) / 2;
    CellGeom {
        cell_w,
        cell_h,
        stride: cell_h + gap,
        x_off,
    }
}

/// Seamless geometric renderer for box drawing (`U+2500..U+257F`), block elements
/// (`U+2580..U+259F`), braille (`U+2800..U+28FF`), and key TUI UI symbols (`▲▼◀▶❯•·✓✗`).
/// Draws across the full `(cell_w, stride)` cell so horizontal and vertical borders connect
/// continuously with zero dashes or row-gap breaks.
#[allow(clippy::too_many_arguments)]
fn draw_tui_special_glyph(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    cell_w: usize,
    cell_h: usize,
    stride: usize,
    ch: char,
    fg: u32,
    bg: u32,
) -> bool {
    let cw = cell_w as i32;
    let ch_i = cell_h as i32;
    let st = stride as i32;
    let cx = x + cw / 2;
    let cy = y + st / 2;
    let t = (cell_w / 8).max(2) as i32;
    let ht = (t + 1).min(cw / 3).max(2);
    let half_t = t / 2;
    let half_ht = ht / 2;

    let arm = |pix: &mut [u32], left: bool, right: bool, up: bool, down: bool, thick: i32| {
        let ht0 = thick / 2;
        if left {
            fill_rect(pix, pitch, w, h, x, cy - ht0, (cx - x) + thick - ht0, thick, fg);
        }
        if right {
            fill_rect(pix, pitch, w, h, cx - ht0, cy - ht0, (x + cw) - (cx - ht0), thick, fg);
        }
        if up {
            fill_rect(pix, pitch, w, h, cx - ht0, y, thick, (cy - y) + thick - ht0, fg);
        }
        if down {
            fill_rect(pix, pitch, w, h, cx - ht0, cy - ht0, thick, (y + st) - (cy - ht0), fg);
        }
    };

    match ch {
        // Light & heavy box drawing
        '─' | '━' => {
            let th = if ch == '━' { ht } else { t };
            fill_rect(pix, pitch, w, h, x, cy - th / 2, cw, th, fg);
            true
        }
        '╌' | '┄' | '┈' => {
            let seg = (cw / 3).max(2);
            fill_rect(pix, pitch, w, h, x, cy - half_t, seg, t, fg);
            fill_rect(pix, pitch, w, h, x + cw - seg, cy - half_t, seg, t, fg);
            true
        }
        '│' | '┃' => {
            let th = if ch == '┃' { ht } else { t };
            fill_rect(pix, pitch, w, h, cx - th / 2, y, th, st, fg);
            true
        }
        '┆' | '┊' | '╎' => {
            let seg = (st / 3).max(3);
            fill_rect(pix, pitch, w, h, cx - half_t, y + 1, t, seg, fg);
            fill_rect(pix, pitch, w, h, cx - half_t, y + st - seg - 1, t, seg, fg);
            true
        }
        '┌' => { arm(pix, false, true, false, true, t); true }
        '┐' => { arm(pix, true, false, false, true, t); true }
        '└' => { arm(pix, false, true, true, false, t); true }
        '┘' => { arm(pix, true, false, true, false, t); true }
        '├' => { arm(pix, false, true, true, true, t); true }
        '┤' => { arm(pix, true, false, true, true, t); true }
        '┬' => { arm(pix, true, true, false, true, t); true }
        '┴' => { arm(pix, true, true, true, false, t); true }
        '┼' => { arm(pix, true, true, true, true, t); true }
        '┏' => { arm(pix, false, true, false, true, ht); true }
        '┓' => { arm(pix, true, false, false, true, ht); true }
        '┗' => { arm(pix, false, true, true, false, ht); true }
        '┛' => { arm(pix, true, false, true, false, ht); true }
        '┣' => { arm(pix, false, true, true, true, ht); true }
        '┫' => { arm(pix, true, false, true, true, ht); true }
        '┳' => { arm(pix, true, true, false, true, ht); true }
        '┻' => { arm(pix, true, true, true, false, ht); true }
        '╋' => { arm(pix, true, true, true, true, ht); true }
        // Rounded corners with subtle 2px arc bevel connecting cleanly to neighbors
        '╭' => {
            fill_rect(pix, pitch, w, h, cx + 2, cy - half_t, (x + cw) - (cx + 2), t, fg);
            fill_rect(pix, pitch, w, h, cx - half_t, cy + 2, t, (y + st) - (cy + 2), fg);
            fill_rect(pix, pitch, w, h, cx, cy, t + 1, t + 1, fg);
            true
        }
        '╮' => {
            fill_rect(pix, pitch, w, h, x, cy - half_t, (cx - 1) - x, t, fg);
            fill_rect(pix, pitch, w, h, cx - half_t, cy + 2, t, (y + st) - (cy + 2), fg);
            fill_rect(pix, pitch, w, h, cx - t, cy, t + 1, t + 1, fg);
            true
        }
        '╰' => {
            fill_rect(pix, pitch, w, h, cx + 2, cy - half_t, (x + cw) - (cx + 2), t, fg);
            fill_rect(pix, pitch, w, h, cx - half_t, y, t, (cy - 1) - y, fg);
            fill_rect(pix, pitch, w, h, cx, cy - t, t + 1, t + 1, fg);
            true
        }
        '╯' => {
            fill_rect(pix, pitch, w, h, x, cy - half_t, (cx - 1) - x, t, fg);
            fill_rect(pix, pitch, w, h, cx - half_t, y, t, (cy - 1) - y, fg);
            fill_rect(pix, pitch, w, h, cx - t, cy - t, t + 1, t + 1, fg);
            true
        }
        // Double box drawing
        '═' => {
            fill_rect(pix, pitch, w, h, x, cy - t - 1, cw, t, fg);
            fill_rect(pix, pitch, w, h, x, cy + 1, cw, t, fg);
            true
        }
        '║' => {
            fill_rect(pix, pitch, w, h, cx - t - 1, y, t, st, fg);
            fill_rect(pix, pitch, w, h, cx + 1, y, t, st, fg);
            true
        }
        '╔' => { arm(pix, false, true, false, true, ht); true }
        '╗' => { arm(pix, true, false, false, true, ht); true }
        '╚' => { arm(pix, false, true, true, false, ht); true }
        '╝' => { arm(pix, true, false, true, false, ht); true }
        '╠' => { arm(pix, false, true, true, true, ht); true }
        '╣' => { arm(pix, true, false, true, true, ht); true }
        '╦' => { arm(pix, true, true, false, true, ht); true }
        '╩' => { arm(pix, true, true, true, false, ht); true }
        '╬' => { arm(pix, true, true, true, true, ht); true }
        // Non-breaking & narrow spaces (Claude Code prompt uses U+00A0 after `>`)
        '\u{00A0}' | '\u{2007}' | '\u{202F}' | '\u{FEFF}' => true,
        // Block elements (seamless across full cell_w x stride)
        '█' => { fill_rect(pix, pitch, w, h, x, y, cw, st, fg); true }
        '▀' => { fill_rect(pix, pitch, w, h, x, y, cw, st / 2, fg); true }
        '▄' => { fill_rect(pix, pitch, w, h, x, y + st / 2, cw, st - st / 2, fg); true }
        '▌' => { fill_rect(pix, pitch, w, h, x, y, cw / 2, st, fg); true }
        '▐' => { fill_rect(pix, pitch, w, h, x + cw / 2, y, cw - cw / 2, st, fg); true }
        c @ '\u{2596}'..='\u{259F}' => {
            // Unicode quadrant block elements (Claude Code pixel-art mascot)
            let mask: u8 = match c {
                '▖' => 0b0100, // BL
                '▗' => 0b1000, // BR
                '▘' => 0b0001, // TL
                '▙' => 0b1101, // TL | BL | BR
                '▚' => 0b1001, // TL | BR
                '▛' => 0b0111, // TL | TR | BL
                '▜' => 0b1011, // TL | TR | BR
                '▝' => 0b0010, // TR
                '▞' => 0b0110, // TR | BL
                '▟' => 0b1110, // TR | BL | BR
                _ => 0,
            };
            let lw = cw / 2;
            let rw = cw - lw;
            let th_q = st / 2;
            let bh_q = st - th_q;
            if mask & 0b0001 != 0 { fill_rect(pix, pitch, w, h, x, y, lw, th_q, fg); }
            if mask & 0b0010 != 0 { fill_rect(pix, pitch, w, h, x + lw, y, rw, th_q, fg); }
            if mask & 0b0100 != 0 { fill_rect(pix, pitch, w, h, x, y + th_q, lw, bh_q, fg); }
            if mask & 0b1000 != 0 { fill_rect(pix, pitch, w, h, x + lw, y + th_q, rw, bh_q, fg); }
            true
        }
        c @ '\u{2581}'..='\u{2587}' => {
            let frac = (c as u32 - 0x2580) as i32; // 1..7 eighths from bottom
            let bh = (st * frac / 8).max(1);
            fill_rect(pix, pitch, w, h, x, y + st - bh, cw, bh, fg);
            true
        }
        c @ '\u{2589}'..='\u{258F}' => {
            let frac = (0x2590 - c as u32) as i32; // 7..1 eighths from left
            let bw = (cw * frac / 8).max(1);
            fill_rect(pix, pitch, w, h, x, y, bw, st, fg);
            true
        }
        '░' => { fill_rect(pix, pitch, w, h, x, y, cw, st, blend_rgb(bg, fg, 64)); true }
        '▒' => { fill_rect(pix, pitch, w, h, x, y, cw, st, blend_rgb(bg, fg, 128)); true }
        '▓' => { fill_rect(pix, pitch, w, h, x, y, cw, st, blend_rgb(bg, fg, 192)); true }
        // Geometric triangles & bullets (Grok scroll arrows, bullets, prompt chevron)
        '▲' | '▴' => {
            let th = (ch_i * 5 / 10).max(6);
            let top = y + (ch_i - th) / 2;
            for r in 0..th {
                let half = (r * (cw - 4) / (2 * th.max(1))).max(0);
                fill_rect(pix, pitch, w, h, cx - half, top + r, half * 2 + 1, 1, fg);
            }
            true
        }
        '▼' | '▾' => {
            let th = (ch_i * 5 / 10).max(6);
            let top = y + (ch_i - th) / 2;
            for r in 0..th {
                let inv = th - 1 - r;
                let half = (inv * (cw - 4) / (2 * th.max(1))).max(0);
                fill_rect(pix, pitch, w, h, cx - half, top + r, half * 2 + 1, 1, fg);
            }
            true
        }
        '▶' | '▸' | '⏵' | '▹' | '►' | '▷' => {
            let tw = (cw * 6 / 10).max(5);
            let left = x + (cw - tw) / 2;
            let mid_y = y + ch_i / 2;
            for c_i in 0..tw {
                let half = ((tw - 1 - c_i) * (ch_i * 4 / 10) / tw.max(1)).max(0);
                fill_rect(pix, pitch, w, h, left + c_i, mid_y - half, 1, half * 2 + 1, fg);
            }
            true
        }
        '✓' | '✔' => {
            let mid_y = y + ch_i / 2;
            let s = (cw / 4).max(2);
            for i in 0..=s {
                fill_rect(pix, pitch, w, h, cx - s + i, mid_y + i, t, t, fg);
            }
            for i in 0..=(s * 2) {
                fill_rect(pix, pitch, w, h, cx + i, mid_y + s - i, t, t, fg);
            }
            true
        }
        '◀' | '◂' => {
            let tw = (cw * 6 / 10).max(5);
            let left = x + (cw - tw) / 2;
            let mid_y = y + ch_i / 2;
            for c_i in 0..tw {
                let half = (c_i * (ch_i * 4 / 10) / tw.max(1)).max(0);
                fill_rect(pix, pitch, w, h, left + c_i, mid_y - half, 1, half * 2 + 1, fg);
            }
            true
        }
        '❯' | '›' => {
            let sz = (ch_i * 5 / 10).max(6);
            let mid_y = y + ch_i / 2;
            let half = sz / 2;
            for i in 0..=half {
                let px = cx - half / 2 + i * (cw / 3) / half.max(1);
                fill_rect(pix, pitch, w, h, px, mid_y - half + i, t, t, fg);
                fill_rect(pix, pitch, w, h, px, mid_y + half - i - half_t, t, t, fg);
            }
            true
        }
        '●' | '•' => {
            let r = if ch == '●' { (cw / 3).max(3) } else { (cw / 4).max(2) };
            let mid_y = y + ch_i / 2;
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx * dx + dy * dy <= r * r {
                        fill_rect(pix, pitch, w, h, cx + dx, mid_y + dy, 1, 1, fg);
                    }
                }
            }
            true
        }
        '○' | '◐' | '◑' | '◒' | '◓' => {
            let r = (cw / 3).max(3);
            let mid_y = y + ch_i / 2;
            let inner = (r - 2).max(1) * (r - 2).max(1);
            for dy in -r..=r {
                for dx in -r..=r {
                    let d2 = dx * dx + dy * dy;
                    if d2 <= r * r {
                        let ring = d2 >= inner;
                        let fill = match ch {
                            '◐' => dx <= 0,
                            '◑' => dx >= 0,
                            '◒' => dy >= 0,
                            '◓' => dy <= 0,
                            _ => false,
                        };
                        if ring || fill {
                            fill_rect(pix, pitch, w, h, cx + dx, mid_y + dy, 1, 1, fg);
                        }
                    }
                }
            }
            true
        }
        '·' => {
            let d = (cw / 5).max(2);
            fill_rect(pix, pitch, w, h, cx - d / 2, y + ch_i / 2 - d / 2, d, d, fg);
            true
        }
        '▪' | '▫' => {
            let d = (cw * 4 / 10).max(4);
            let bx = cx - d / 2;
            let by = y + ch_i / 2 - d / 2;
            if ch == '▪' {
                fill_rect(pix, pitch, w, h, bx, by, d, d, fg);
            } else {
                fill_rect(pix, pitch, w, h, bx, by, d, 1, fg);
                fill_rect(pix, pitch, w, h, bx, by + d - 1, d, 1, fg);
                fill_rect(pix, pitch, w, h, bx, by, 1, d, fg);
                fill_rect(pix, pitch, w, h, bx + d - 1, by, 1, d, fg);
            }
            true
        }
        // Braille patterns U+2800..U+28FF (spinners & ASCII-art logos)
        c @ '\u{2800}'..='\u{28FF}' => {
            let b = c as u32 - 0x2800;
            if b == 0 {
                return true;
            }
            let dot = (cw / 5).max(2);
            let col0 = x + cw / 4 - dot / 2;
            let col1 = x + (cw * 3) / 4 - dot / 2;
            let ys = [
                y + ch_i / 8,
                y + (ch_i * 3) / 8,
                y + (ch_i * 5) / 8,
                y + (ch_i * 7) / 8,
            ];
            let bits = [
                (0x01, col0, ys[0]),
                (0x02, col0, ys[1]),
                (0x04, col0, ys[2]),
                (0x40, col0, ys[3]),
                (0x08, col1, ys[0]),
                (0x10, col1, ys[1]),
                (0x20, col1, ys[2]),
                (0x80, col1, ys[3]),
            ];
            for (mask, dx, dy) in bits {
                if b & mask != 0 {
                    fill_rect(pix, pitch, w, h, dx, dy - dot / 2, dot, dot, fg);
                }
            }
            true
        }
        _ => {
            let _ = half_ht;
            false
        }
    }
}


// ---------------- render ----------------

pub struct Render<'a> {
    pub font: &'a [[u8; 8]; 128],
    pub w: usize,
    pub h: usize,
    pub pitch: usize,
}

impl<'a> Render<'a> {
    pub fn eye(&self, pix: &mut [u32], v: &VoiceView, g: &launch::Geom) {
        fill_rect(pix, self.pitch, self.w, self.h, 0, 0, self.w as i32, self.h as i32, BG);
        if let Some(b) = &v.eye_img {
            let (_, _, bw, bh) = g.eye_box();
            if bh > 0 && b.w > 0 && b.h > 0 {
                let (dw, dh) = (bw, bh);
                let (sw, sh) = (b.w as usize, b.h as usize);
                let mut sx = vec![0usize; dw];
                for (i, s) in sx.iter_mut().enumerate() {
                    *s = i * sw / dw;
                }
                for j in 0..dh {
                    let row = (j * sh / dh) * sw;
                    let dst = j * self.pitch;
                    for i in 0..dw {
                        pix[dst + i] = b.pix[row + sx[i]];
                    }
                }
            }
        } else {
            draw_centered(
                pix,
                self.pitch,
                self.w,
                self.h,
                self.font,
                (self.h as i32 - 8 * 4) / 2,
                "取景中…",
                4,
                GREEN,
            );
        }
    }

    pub fn eye_badge(&self, pix: &mut [u32], cfg: &PhoneUiConfig, label: &str) {
        let (w, h) = (self.w, self.h);
        let pal = cfg.palette();
        let sf = (w as f32 / 1080.0).clamp(0.62, 1.25); // D14-exempt: reference scale basis
        let pill_w = (w * 64 / 100).clamp(360, 720);
        let pill_h = (84.0 * sf).round() as usize;
        let rect = Rect {
            x: (w.saturating_sub(pill_w)) / 2,
            y: h.saturating_sub(pill_h + (120.0 * sf) as usize),
            w: pill_w,
            h: pill_h,
        };
        gfx::fill_glass_rect(
            pix,
            self.pitch,
            w,
            h,
            rect,
            pill_h / 2,
            pal.pill_top,
            pal.pill_bot,
            pal.accent,
            pal.border_lo,
            232,
            Some(pal.accent),
        );
        gfx::ui_text_centered(
            pix,
            self.pitch,
            w,
            h,
            self.font,
            (rect.x + rect.w / 2) as i32,
            (rect.y as f32 + (pill_h as f32 - 26.0 * sf) * 0.44) as i32,
            label,
            26.0 * sf,
            0,
            true,
            pal.ink,
        );
    }

    pub fn tui_toolbar(
        &self,
        pix: &mut [u32],
        strip_h: usize,
        title: &str,
        kb_visible: bool,
        _cfg: &PhoneUiConfig,
    ) {
        let (w, h) = (self.w, self.h);
        let sf = (w as f32 / 1080.0).clamp(0.62, 1.25); // D14-exempt: reference scale basis

        // Unified dark mini-program header: punch-hole-safe `键盘` toggle on left,
        // centered title, and WeChat mini-program `• ● • | ◉` capsule on top-right.
        let bar_bg = 0x001C_1C1Eu32;
        let bar_div = 0x002C_2C2E;
        let pill_bg = 0x002C_2C2E;
        let pill_border = 0x003A_3A3C;
        let green = 0x0007_C160;
        let ink = 0x00F2_F2F7;

        fill_rect(pix, self.pitch, w, h, 0, 0, w as i32, strip_h as i32, bar_bg);
        fill_rect(
            pix,
            self.pitch,
            w,
            h,
            0,
            strip_h.saturating_sub(1) as i32,
            w as i32,
            1,
            bar_div,
        );

        let top_inset = (strip_h * 24 / 100).min(34);
        let usable_h = strip_h.saturating_sub(top_inset);
        let pill_h = (76.0 * sf).round().min(usable_h.saturating_sub(10).max(48) as f32) as usize;
        let pill_y = top_inset + usable_h.saturating_sub(pill_h) / 2;
        let left_x = if w >= 900 {
            (124.0 * sf).round() as usize
        } else {
            (24.0 * sf).round() as usize
        };
        let kb_w = (188.0 * sf).round() as usize;

        let kb_rect = Rect {
            x: left_x,
            y: pill_y,
            w: kb_w,
            h: pill_h,
        };
        let (kb_bg, kb_border, kb_ink) = if kb_visible {
            (pill_bg, green, green)
        } else {
            (pill_bg, pill_border, ink)
        };
        gfx::fill_glass_rect(
            pix,
            self.pitch,
            w,
            h,
            kb_rect,
            pill_h / 2,
            kb_bg,
            kb_bg,
            kb_border,
            kb_border,
            255,
            None,
        );
        gfx::ui_text_centered(
            pix,
            self.pitch,
            w,
            h,
            self.font,
            (kb_rect.x + kb_rect.w / 2) as i32,
            (kb_rect.y as f32 + (pill_h as f32 - 28.0 * sf) * 0.44) as i32,
            if kb_visible { "收起键盘" } else { "弹出键盘" },
            28.0 * sf,
            0,
            true,
            kb_ink,
        );

        let row_cy = top_inset + usable_h / 2;
        gfx::ui_text_centered(
            pix,
            self.pitch,
            w,
            h,
            self.font,
            w as i32 / 2,
            (row_cy as f32 - 17.0 * sf) as i32,
            title,
            34.0 * sf,
            0,
            true,
            ink,
        );

        let _ = chrome::draw_mini_capsule(pix, self.pitch, w, h, strip_h, sf, true);
    }

    pub fn terminal(
        &self,
        pix: &mut [u32],
        t: &Term,
        area_top: usize,
        scale: usize,
        blink_on: bool,
        cg: CellGeom,
    ) {
        let (w, h) = (self.w, self.h);
        let cell_w = cg.cell_w;
        let cell_h = cg.cell_h;
        let stride = cg.stride;
        let x_off = cg.x_off;
        let outer_bg = t.canvas_bg();
        let grid_w = t.cols * cell_w;
        let narrow_px = (cell_h as f32 * 0.84).max(12.0);
        let wide_px = (cell_h as f32 * 0.90).max(14.0);

        for row in 0..t.rows {
            if !t.row_dirty()[row] {
                continue;
            }
            let y = area_top + row * stride;
            // Paint side margins smoothly with the active TUI canvas background
            if x_off > 0 {
                fill_rect(pix, self.pitch, w, h, 0, y as i32, x_off as i32, stride as i32, outer_bg);
            }
            let right_x = x_off + grid_w;
            if right_x < w {
                fill_rect(
                    pix,
                    self.pitch,
                    w,
                    h,
                    right_x as i32,
                    y as i32,
                    (w - right_x) as i32,
                    stride as i32,
                    outer_bg,
                );
            }
            let line = t.render_line(row);
            let mut x = x_off;
            for cell in &line {
                if cell.ch == term::WIDE_TAIL {
                    x += cell_w;
                    continue;
                }
                let is_wide = cjk::char_width(cell.ch) == 2;
                let wcells = if is_wide { 2 * cell_w } else { cell_w };
                let (mut fg, mut bg) = (cell.fg, cell.bg);
                if cell.attrs & term::ATTR_INVERSE != 0 {
                    std::mem::swap(&mut fg, &mut bg);
                }
                let bold = cell.attrs & term::ATTR_BOLD != 0;
                if cell.attrs & term::ATTR_DIM != 0 {
                    fg = blend_rgb(bg, fg, 145);
                } else if bold && fg == term::DEFAULT_FG {
                    fg = WHITE;
                }

                // Full-stride cell background fill so dark TUI cards & selections have zero gaps.
                fill_rect(pix, self.pitch, w, h, x as i32, y as i32, wcells as i32, stride as i32, bg);

                if cell.ch != ' ' {
                    let drawn = (!is_wide
                        && draw_tui_special_glyph(
                            pix, self.pitch, w, h, x as i32, y as i32, cell_w, cell_h, stride,
                            cell.ch, fg, bg,
                        ))
                        || cjk::draw_mono_cell(
                            pix,
                            self.pitch,
                            w,
                            h,
                            x as i32,
                            y as i32,
                            wcells,
                            stride,
                            if is_wide { wide_px } else { narrow_px },
                            cell.ch,
                            bold,
                            fg,
                        );
                    if !drawn {
                        let g = glyph(self.font, cell.ch);
                        let bmp_sc = (cell_w / 6).max(1).min(scale.max(1));
                        let bx = x + cell_w.saturating_sub(5 * bmp_sc) / 2;
                        let by = y + stride.saturating_sub(8 * bmp_sc) / 2;
                        for (r, &row_bits) in g.iter().enumerate() {
                            for col in 0..5 {
                                if row_bits & (0x10 >> col) != 0 {
                                    fill_rect(
                                        pix,
                                        self.pitch,
                                        w,
                                        h,
                                        (bx + col * bmp_sc) as i32,
                                        (by + r * bmp_sc) as i32,
                                        bmp_sc as i32,
                                        bmp_sc as i32,
                                        fg,
                                    );
                                }
                            }
                        }
                    }
                }

                if cell.attrs & term::ATTR_UNDERLINE != 0 {
                    fill_rect(
                        pix,
                        self.pitch,
                        w,
                        h,
                        x as i32,
                        (y + stride.saturating_sub(3)) as i32,
                        wcells as i32,
                        2,
                        fg,
                    );
                }
                x += cell_w;
            }
            if row == t.cursor_y && t.cursor_visible && t.view_offset == 0 && blink_on {
                fill_rect(
                    pix,
                    self.pitch,
                    w,
                    h,
                    (x_off + t.cursor_x * cell_w) as i32,
                    (y + 2) as i32,
                    3,
                    stride.saturating_sub(4) as i32,
                    WHITE,
                );
            }
        }
    }
}

