//! Shared 2D framebuffer primitives & anti-aliased typography for `aginx-term`.
//!
//! Single canonical source of `Rect`, `blend_rgb(dst, src, alpha)`, `fill_rect`,
//! `fill_circle_aa`, `fill_glass_rect`, bitmap fallback `draw_text`, and proportional
//! OTF typography (`ui_measure` / `ui_text` / `ui_text_centered`) shared by `chrome`,
//! `diting_host`, `ime_ui`, `media_player`, `tui_render`, and `phone_ui`.

use crate::cjk;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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

/// Alpha-blend `src` over `dst` (`alpha = 0` returns `dst`, `alpha >= 255` returns `src`).
#[inline(always)]
pub fn blend_rgb(dst: u32, src: u32, alpha: u32) -> u32 {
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
pub fn lerp_rgb(c0: u32, c1: u32, t_256: u32) -> u32 {
    blend_rgb(c0, c1, t_256.min(255))
}

#[allow(clippy::too_many_arguments)]
pub fn fill_rect(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    rw: i32,
    rh: i32,
    c: u32,
) {
    let (mut x, mut y, mut rw, mut rh) = (x, y, rw, rh);
    if rw <= 0 || rh <= 0 {
        return;
    }
    if x < 0 {
        rw += x;
        x = 0;
    }
    if y < 0 {
        rh += y;
        y = 0;
    }
    if x + rw > w as i32 {
        rw = w as i32 - x;
    }
    if y + rh > h as i32 {
        rh = h as i32 - y;
    }
    if rw <= 0 || rh <= 0 {
        return;
    }
    let ux = x as usize;
    let uw = rw as usize;
    for j in 0..rh as usize {
        let row = (y as usize + j) * pitch + ux;
        if row + uw <= pix.len() {
            pix[row..row + uw].fill(c);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn fill_circle_aa(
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
pub fn fill_glass_rect(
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
            if x1 > x0 {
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
            if let Some(sc) = sheen_col
                && ly < 36
            {
                let s_amt = ((36 - ly) * 20) / 36;
                fill_c = blend_rgb(fill_c, sc, s_amt as u32);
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

pub fn glyph(font: &[[u8; 8]; 128], ch: char) -> [u8; 8] {
    const V: u8 = 0x04;
    const H: u8 = 0x1F;
    const L: u8 = 0x1C;
    const R: u8 = 0x07;
    match ch {
        c if (c as u32) < 128 => font[c as usize],
        '─' | '╌' | '┄' => [0, 0, 0, H, 0, 0, 0, 0],
        '━' => [0, 0, 0, H, H, 0, 0, 0],
        '│' | '┆' | '┊' => [V; 8],
        '┃' => [0x0C; 8],
        '┌' | '╭' => [0, 0, 0, R, V, V, V, V],
        '┐' | '╮' => [0, 0, 0, L, V, V, V, V],
        '└' | '╰' => [V, V, V, R, 0, 0, 0, 0],
        '┘' | '╯' => [V, V, V, L, 0, 0, 0, 0],
        '├' => [V, V, V, R, V, V, V, V],
        '┤' => [V, V, V, L, V, V, V, V],
        '┬' => [0, 0, 0, H, V, V, V, V],
        '┴' => [V, V, V, H, 0, 0, 0, 0],
        '┼' => [V, V, V, H, V, V, V, V],
        '═' => [0, 0, H, 0, H, 0, 0, 0],
        '║' => [0x0A; 8],
        '╔' => [0, 0, 0x0E, 0x0A, 0x0A, 0x0A, 0x0A, 0x0A],
        '╗' => [0, 0, 0x1A, 0x0A, 0x0A, 0x0A, 0x0A, 0x0A],
        '╚' => [0x0A, 0x0A, 0x0A, 0x0A, 0x0E, 0, 0, 0],
        '╝' => [0x0A, 0x0A, 0x0A, 0x0A, 0x1A, 0, 0, 0],
        '█' => [H; 8],
        '▀' => [H, H, H, H, 0, 0, 0, 0],
        '▄' => [0, 0, 0, 0, H, H, H, H],
        '▌' => [L; 8],
        '▐' => [R; 8],
        '░' => [0x11, 0, 0x04, 0, 0x11, 0, 0x04, 0],
        '▒' => [0x15, 0x0A, 0x15, 0x0A, 0x15, 0x0A, 0x15, 0x0A],
        '▪' | '▫' | '•' | '·' => [0, 0, 0, 0x06, 0x06, 0, 0, 0],
        '❯' | '›' => [0x10, 0x08, 0x04, 0x02, 0x04, 0x08, 0x10, 0],
        '✓' => [0, 0x01, 0x01, 0x0A, 0x0A, 0x04, 0, 0],
        '✗' | '×' => [0x11, 0x0A, 0x04, 0x04, 0x0A, 0x11, 0, 0],
        '…' => [0, 0, 0, 0, 0, 0, 0x15, 0],
        '→' => [0, 0, 0x04, 0x02, H, 0x02, 0x04, 0],
        '←' => [0, 0, 0x04, 0x08, H, 0x08, 0x04, 0],
        '↑' => [0x04, 0x0E, 0x15, 0x04, 0x04, 0x04, 0x04, 0],
        '↓' => [0x04, 0x04, 0x04, 0x04, 0x15, 0x0E, 0x04, 0],
        c @ '\u{2800}'..='\u{28FF}' => {
            let b = c as u32 - 0x2800;
            let mut g = [0u8; 8];
            if b & 0x01 != 0 { g[1] |= 0x08; }
            if b & 0x02 != 0 { g[3] |= 0x08; }
            if b & 0x04 != 0 { g[5] |= 0x08; }
            if b & 0x40 != 0 { g[7] |= 0x08; }
            if b & 0x08 != 0 { g[1] |= 0x02; }
            if b & 0x10 != 0 { g[3] |= 0x02; }
            if b & 0x20 != 0 { g[5] |= 0x02; }
            if b & 0x80 != 0 { g[7] |= 0x02; }
            g
        }
        _ => font['?' as usize],
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw_text(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    x: i32,
    y: i32,
    s: &str,
    scale: usize,
    c: u32,
) -> i32 {
    let mut cx = x;
    for ch in s.chars() {
        if cjk::char_width(ch) == 2 {
            let box_w = 12 * scale;
            let box_h = 8 * scale;
            if !cjk::draw(pix, pitch, w, h, cx, y, box_w, box_h, box_h as f32, ch, c) {
                let g = font['?' as usize];
                for (r, &bits) in g.iter().enumerate() {
                    for col in 0..5 {
                        if bits & (0x10 >> col) != 0 {
                            fill_rect(
                                pix,
                                pitch,
                                w,
                                h,
                                cx + (col * scale) as i32,
                                y + (r * scale) as i32,
                                scale as i32,
                                scale as i32,
                                c,
                            );
                        }
                    }
                }
            }
            cx += (12 * scale) as i32;
            continue;
        }
        if (ch as u32) >= 0x80
            && cjk::draw(
                pix,
                pitch,
                w,
                h,
                cx,
                y,
                6 * scale,
                8 * scale,
                (8 * scale) as f32 * 0.8,
                ch,
                c,
            )
        {
            cx += (6 * scale) as i32;
            continue;
        }
        let g = glyph(font, ch);
        for (r, &bits) in g.iter().enumerate() {
            for col in 0..5 {
                if bits & (0x10 >> col) != 0 {
                    fill_rect(
                        pix,
                        pitch,
                        w,
                        h,
                        cx + (col * scale) as i32,
                        y + (r * scale) as i32,
                        scale as i32,
                        scale as i32,
                        c,
                    );
                }
            }
        }
        cx += (6 * scale) as i32;
    }
    cx
}

pub fn text_w(s: &str, scale: usize) -> usize {
    s.chars()
        .map(|ch| if cjk::char_width(ch) == 2 { 12 } else { 6 })
        .sum::<usize>()
        * scale
}

#[allow(clippy::too_many_arguments)]
pub fn draw_centered(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    y: i32,
    s: &str,
    scale: usize,
    c: u32,
) {
    let tw = text_w(s, scale) as i32;
    draw_text(pix, pitch, w, h, font, (w as i32 - tw) / 2, y, s, scale, c);
}

pub fn ui_measure(s: &str, px: f32, tracking: i32) -> i32 {
    if cjk::has_font() {
        cjk::measure_prop(s, px, tracking)
    } else {
        let sc = (px / 10.0).round().max(1.0) as usize;
        text_w(s, sc) as i32
    }
}

#[allow(clippy::too_many_arguments)]
pub fn ui_text(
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
pub fn ui_text_centered(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blend_rgb_follows_dst_over_src_and_fill_rect_clips() {
        // Positive: canonical (dst, src, alpha) semantics
        assert_eq!(blend_rgb(0x0010_2030, 0x00FF_FFFF, 0), 0x0010_2030);
        assert_eq!(blend_rgb(0x0010_2030, 0x00AA_BBCC, 255), 0x00AA_BBCC);
        // 64/256 (~25%) of white over black must stay closer to black (dst), not white (src)
        let q = blend_rgb(0x0000_0000, 0x00FF_FFFF, 64);
        assert_eq!(q & 0xFF, 64);

        // Positive + Negative: fill_rect clips negative/OOB coordinates cleanly without panic
        let mut pix = vec![0u32; 10 * 10];
        fill_rect(&mut pix, 10, 10, 10, -2, -2, 5, 5, 0x0012_3456);
        assert_eq!(pix[0], 0x0012_3456);
        assert_eq!(pix[2 * 10 + 2], 0x0012_3456);
        assert_eq!(pix[3 * 10 + 3], 0);
        fill_rect(&mut pix, 10, 10, 10, 20, 20, 5, 5, 0x00FF_FFFF);
        assert_eq!(pix[99], 0);
    }
}
