//! Antialiased SDF vector icons (`⇧`, `⌫`, `🌐`, `🎤`, `∨`, `>`, `✕`, `↑`) and
//! rounded sheet/keycap primitives for the Unified System Keyboard (`ime_ui.rs`).

use crate::gfx::{blend_rgb, fill_glass_rect, fill_rect, Rect};

#[allow(clippy::too_many_arguments)]
pub(crate) fn fill_solid_rr(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    r: Rect,
    radius: usize,
    fill: u32,
    border: u32,
) {
    fill_glass_rect(pix, pitch, w, h, r, radius, fill, fill, border, border, 255, None);
}

/// Fill the unified keyboard sheet with silky iOS 26 rounded top corners (`radius` px)
/// blending into `outer_bg` (`#F6F6F6` WeChat composer bar) with a subtle 1px top highlight arc.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fill_top_rounded_sheet(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    top_y: usize,
    radius: usize,
    sheet_bg: u32,
    outer_bg: u32,
    top_edge: u32,
) {
    let rad = radius.min(w / 2).min(h.saturating_sub(top_y));
    let rf = rad as f32;
    for dy in 0..rad {
        let y = top_y + dy;
        if y >= h {
            break;
        }
        let row_off = y * pitch;
        let cy = rf - (dy as f32 + 0.5);
        for x in 0..w {
            let inside_d = if x < rad {
                let cx = rf - (x as f32 + 0.5);
                rf - (cx * cx + cy * cy).sqrt()
            } else if x >= w - rad {
                let cx = (x as f32 + 0.5) - (w as f32 - rf);
                rf - (cx * cx + cy * cy).sqrt()
            } else {
                dy as f32 + 0.5
            };
            let color = if inside_d <= -0.5 {
                outer_bg
            } else if inside_d < 0.75 {
                let cov = ((inside_d + 0.5) / 1.25).clamp(0.0, 1.0);
                blend_rgb(outer_bg, top_edge, (cov * 255.0) as u32)
            } else if inside_d < 1.8 {
                let t = ((inside_d - 0.75) / 1.05).clamp(0.0, 1.0);
                blend_rgb(top_edge, sheet_bg, (t * 255.0) as u32)
            } else {
                sheet_bg
            };
            pix[row_off + x] = color;
        }
    }
    let body_y = top_y + rad;
    if body_y < h {
        fill_rect(
            pix,
            pitch,
            w,
            h,
            0,
            body_y as i32,
            w as i32,
            (h - body_y) as i32,
            sheet_bg,
        );
    }
}

// ==================== Antialiased SDF Vector Icon Primitives ====================

#[inline]
#[allow(clippy::too_many_arguments)]
fn put_aa(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    color: u32,
    alpha: f32,
) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 || alpha <= 0.004 {
        return;
    }
    let idx = y as usize * pitch + x as usize;
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    pix[idx] = if a >= 255 {
        color
    } else {
        blend_rgb(pix[idx], color, a)
    };
}

/// Antialiased round-capped line segment via exact point-to-segment SDF.
#[allow(clippy::too_many_arguments)]
fn draw_segment_aa(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    half_w: f32,
    color: u32,
    alpha: f32,
) {
    let pad = half_w + 1.5;
    let min_x = (x0.min(x1) - pad).floor().max(0.0) as i32;
    let max_x = (x0.max(x1) + pad).ceil().min((w.saturating_sub(1)) as f32) as i32;
    let min_y = (y0.min(y1) - pad).floor().max(0.0) as i32;
    let max_y = (y0.max(y1) + pad).ceil().min((h.saturating_sub(1)) as f32) as i32;
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len2 = dx * dx + dy * dy;
    for py in min_y..=max_y {
        let fy = py as f32 + 0.5;
        for px in min_x..=max_x {
            let fx = px as f32 + 0.5;
            let t = if len2 > 1e-6 {
                (((fx - x0) * dx + (fy - y0) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let cx = x0 + dx * t;
            let cy = y0 + dy * t;
            let d = ((fx - cx) * (fx - cx) + (fy - cy) * (fy - cy)).sqrt();
            let cov = (half_w + 0.65 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                put_aa(pix, pitch, w, h, px, py, color, cov * alpha);
            }
        }
    }
}

/// Antialiased circular arc / full ring stroke (`y_clip`: optional `(y_min, y_max)`).
#[allow(clippy::too_many_arguments)]
fn draw_ring_aa(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    r: f32,
    half_w: f32,
    y_clip: Option<(f32, f32)>,
    color: u32,
    alpha: f32,
) {
    let pad = r + half_w + 1.5;
    let min_x = (cx - pad).floor().max(0.0) as i32;
    let max_x = (cx + pad).ceil().min((w.saturating_sub(1)) as f32) as i32;
    let mut min_y = (cy - pad).floor().max(0.0) as i32;
    let mut max_y = (cy + pad).ceil().min((h.saturating_sub(1)) as f32) as i32;
    if let Some((yc0, yc1)) = y_clip {
        min_y = min_y.max(yc0.floor() as i32);
        max_y = max_y.min(yc1.ceil() as i32);
    }
    for py in min_y..=max_y {
        let fy = py as f32 + 0.5;
        for px in min_x..=max_x {
            let fx = px as f32 + 0.5;
            let dist = ((fx - cx) * (fx - cx) + (fy - cy) * (fy - cy)).sqrt();
            let d = (dist - r).abs();
            let cov = (half_w + 0.65 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                put_aa(pix, pitch, w, h, px, py, color, cov * alpha);
            }
        }
    }
}

/// Antialiased ellipse stroke via gradient-normalized implicit distance (used for 🌐 meridian).
#[allow(clippy::too_many_arguments)]
fn draw_ellipse_ring_aa(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    half_w: f32,
    color: u32,
    alpha: f32,
) {
    let min_x = (cx - rx - half_w - 2.0).floor().max(0.0) as i32;
    let max_x = (cx + rx + half_w + 2.0).ceil().min((w.saturating_sub(1)) as f32) as i32;
    let min_y = (cy - ry - half_w - 2.0).floor().max(0.0) as i32;
    let max_y = (cy + ry + half_w + 2.0).ceil().min((h.saturating_sub(1)) as f32) as i32;
    let inv_rx2 = 1.0 / (rx * rx);
    let inv_ry2 = 1.0 / (ry * ry);
    for py in min_y..=max_y {
        let dy = py as f32 + 0.5 - cy;
        for px in min_x..=max_x {
            let dx = px as f32 + 0.5 - cx;
            let f = dx * dx * inv_rx2 + dy * dy * inv_ry2 - 1.0;
            let gx = 2.0 * dx * inv_rx2;
            let gy = 2.0 * dy * inv_ry2;
            let g = (gx * gx + gy * gy).sqrt().max(1e-5);
            let d = f.abs() / g;
            let cov = (half_w + 0.65 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                put_aa(pix, pitch, w, h, px, py, color, cov * alpha);
            }
        }
    }
}

/// Antialiased filled convex/simple polygon via half-plane/winding test (used for filled Shift).
#[allow(clippy::too_many_arguments)]
fn fill_poly_aa(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    pts: &[(f32, f32)],
    color: u32,
) {
    if pts.len() < 3 {
        return;
    }
    let min_x = pts.iter().map(|p| p.0).fold(f32::INFINITY, f32::min).floor().max(0.0) as i32;
    let max_x = pts.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max).ceil().min((w.saturating_sub(1)) as f32) as i32;
    let min_y = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min).floor().max(0.0) as i32;
    let max_y = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max).ceil().min((h.saturating_sub(1)) as f32) as i32;
    for py in min_y..=max_y {
        let fy = py as f32 + 0.5;
        for px in min_x..=max_x {
            let fx = px as f32 + 0.5;
            let mut inside = false;
            let mut j = pts.len() - 1;
            for i in 0..pts.len() {
                let (xi, yi) = pts[i];
                let (xj, yj) = pts[j];
                if ((yi > fy) != (yj > fy))
                    && (fx < (xj - xi) * (fy - yi) / ((yj - yi) + 1e-6) + xi)
                {
                    inside = !inside;
                }
                j = i;
            }
            if inside {
                put_aa(pix, pitch, w, h, px, py, color, 1.0);
            }
        }
    }
}

/// Draw crisp iOS Shift upward arrow `⇧` (hollow when off, solid filled when active).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_icon_shift(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    sf: f32,
    active: bool,
    color: u32,
) {
    let s = sf;
    let pts = [
        (cx, cy - 19.0 * s),
        (cx + 21.0 * s, cy + 2.0 * s),
        (cx + 10.5 * s, cy + 2.0 * s),
        (cx + 10.5 * s, cy + 17.5 * s),
        (cx - 10.5 * s, cy + 17.5 * s),
        (cx - 10.5 * s, cy + 2.0 * s),
        (cx - 21.0 * s, cy + 2.0 * s),
    ];
    if active {
        fill_poly_aa(pix, pitch, w, h, &pts, color);
    }
    let sw = 2.0 * s;
    for i in 0..pts.len() {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % pts.len()];
        draw_segment_aa(pix, pitch, w, h, x0, y0, x1, y1, sw, color, 1.0);
    }
}

/// Draw crisp iOS Backspace `⌫` (pointed left pentagon + centered `×`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_icon_backspace(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    sf: f32,
    color: u32,
) {
    let s = sf;
    let sw = 1.9 * s;
    let pts = [
        (cx - 23.0 * s, cy),
        (cx - 9.5 * s, cy - 15.5 * s),
        (cx + 21.0 * s, cy - 15.5 * s),
        (cx + 21.0 * s, cy + 15.5 * s),
        (cx - 9.5 * s, cy + 15.5 * s),
    ];
    for i in 0..pts.len() {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % pts.len()];
        draw_segment_aa(pix, pitch, w, h, x0, y0, x1, y1, sw, color, 1.0);
    }
    // Inner `×` slightly shifted right into the rectangular body
    let xc = cx + 5.5 * s;
    let xr = 6.5 * s;
    draw_segment_aa(pix, pitch, w, h, xc - xr, cy - xr, xc + xr, cy + xr, sw, color, 1.0);
    draw_segment_aa(pix, pitch, w, h, xc + xr, cy - xr, xc - xr, cy + xr, sw, color, 1.0);
}

/// Draw crisp downward chevron `∨` (top-right collapse button).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_icon_chevron_down(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    sf: f32,
    color: u32,
) {
    let s = sf;
    let sw = 2.0 * s;
    draw_segment_aa(
        pix, pitch, w, h,
        cx - 15.0 * s, cy - 7.0 * s,
        cx, cy + 8.0 * s,
        sw, color, 1.0,
    );
    draw_segment_aa(
        pix, pitch, w, h,
        cx, cy + 8.0 * s,
        cx + 15.0 * s, cy - 7.0 * s,
        sw, color, 1.0,
    );
}

/// Draw crisp right chevron `>` (next candidate page).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_icon_chevron_right(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    sf: f32,
    color: u32,
) {
    let s = sf;
    let sw = 2.0 * s;
    draw_segment_aa(
        pix, pitch, w, h,
        cx - 6.0 * s, cy - 13.0 * s,
        cx + 7.5 * s, cy,
        sw, color, 1.0,
    );
    draw_segment_aa(
        pix, pitch, w, h,
        cx + 7.5 * s, cy,
        cx - 6.0 * s, cy + 13.0 * s,
        sw, color, 1.0,
    );
}

/// Draw compact `✕` clear icon (composing bar top-right).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_icon_clear_x(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    sf: f32,
    color: u32,
) {
    let r = 7.5 * sf;
    let sw = 1.8 * sf;
    draw_segment_aa(pix, pitch, w, h, cx - r, cy - r, cx + r, cy + r, sw, color, 1.0);
    draw_segment_aa(pix, pitch, w, h, cx + r, cy - r, cx - r, cy + r, sw, color, 1.0);
}

/// Draw crisp upward send arrow `↑` (empty Send pill, matching `wx_1798328213_10.jpg`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_icon_arrow_up(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    sf: f32,
    color: u32,
) {
    let s = sf;
    let sw = 2.2 * s;
    draw_segment_aa(pix, pitch, w, h, cx, cy - 16.0 * s, cx, cy + 16.0 * s, sw, color, 1.0);
    draw_segment_aa(
        pix, pitch, w, h,
        cx - 12.5 * s, cy - 4.0 * s,
        cx, cy - 16.5 * s,
        sw, color, 1.0,
    );
    draw_segment_aa(
        pix, pitch, w, h,
        cx, cy - 16.5 * s,
        cx + 12.5 * s, cy - 4.0 * s,
        sw, color, 1.0,
    );
}

/// Draw crisp iOS Globe `🌐` icon in the bottom-left utility dock.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_icon_globe(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    sf: f32,
    color: u32,
) {
    let r = 27.0 * sf;
    let sw = 1.65 * sf;
    // Outer ring
    draw_ring_aa(pix, pitch, w, h, cx, cy, r, sw, None, color, 1.0);
    // Inner vertical meridian ellipse
    draw_ellipse_ring_aa(pix, pitch, w, h, cx, cy, r * 0.52, r, sw * 0.92, color, 1.0);
    // Vertical prime meridian + horizontal equator
    draw_segment_aa(pix, pitch, w, h, cx, cy - r, cx, cy + r, sw * 0.88, color, 1.0);
    draw_segment_aa(pix, pitch, w, h, cx - r, cy, cx + r, cy, sw * 0.88, color, 1.0);
    // Upper & lower latitude chords inside the circle
    let lat_y = r * 0.48;
    let lat_x = (r * r - lat_y * lat_y).sqrt() - 1.0 * sf;
    draw_segment_aa(pix, pitch, w, h, cx - lat_x, cy - lat_y, cx + lat_x, cy - lat_y, sw * 0.85, color, 1.0);
    draw_segment_aa(pix, pitch, w, h, cx - lat_x, cy + lat_y, cx + lat_x, cy + lat_y, sw * 0.85, color, 1.0);
}

/// Draw crisp iOS Dictation Microphone `🎤` icon in the bottom-right utility dock.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_icon_mic(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    sf: f32,
    filled_head: bool,
    color: u32,
) {
    let s = sf;
    let sw = 1.85 * s;
    let head_r = 8.5 * s;
    let head_top = cy - 17.5 * s;
    let head_bot = cy + 0.5 * s;
    if filled_head {
        draw_segment_aa(pix, pitch, w, h, cx, head_top, cx, head_bot, head_r, color, 1.0);
    } else {
        // Capsule outline: left/right straight walls + top/bottom semicircles
        draw_segment_aa(pix, pitch, w, h, cx - head_r, head_top, cx - head_r, head_bot, sw, color, 1.0);
        draw_segment_aa(pix, pitch, w, h, cx + head_r, head_top, cx + head_r, head_bot, sw, color, 1.0);
        draw_ring_aa(
            pix, pitch, w, h,
            cx, head_top, head_r, sw,
            Some((head_top - head_r - 2.0, head_top)),
            color, 1.0,
        );
        draw_ring_aa(
            pix, pitch, w, h,
            cx, head_bot, head_r, sw,
            Some((head_bot, head_bot + head_r + 2.0)),
            color, 1.0,
        );
    }
    // U-shaped cradle arc around lower half of mic head
    let u_r = 16.5 * s;
    let u_cy = cy + 1.0 * s;
    draw_ring_aa(
        pix, pitch, w, h,
        cx, u_cy, u_r, sw,
        Some((u_cy, u_cy + u_r + 3.0)),
        color, 1.0,
    );
    draw_segment_aa(pix, pitch, w, h, cx - u_r, u_cy - 3.5 * s, cx - u_r, u_cy, sw, color, 1.0);
    draw_segment_aa(pix, pitch, w, h, cx + u_r, u_cy - 3.5 * s, cx + u_r, u_cy, sw, color, 1.0);
    // Stand stem + flat base
    let base_y = cy + 27.5 * s;
    draw_segment_aa(pix, pitch, w, h, cx, u_cy + u_r, cx, base_y, sw, color, 1.0);
    draw_segment_aa(pix, pitch, w, h, cx - 10.5 * s, base_y, cx + 10.5 * s, base_y, sw, color, 1.0);
}

