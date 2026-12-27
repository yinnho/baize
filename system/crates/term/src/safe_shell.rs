//! L3 Phone Shell v3 — Declarative Safe Shell Renderer & Layout Composer (`SHELL.md`).
//!
//! Pure pixel-buffer renderer for the built-in Safe Shell fallback (`aurora` / `cyber` / `zen`),
//! declarative `[[block]]` layout hit-testing (`PhoneLayout`), and beast avatar blitting.
//! Zero filesystem or IPC dependencies — driven by `PhoneShellRuntime` in `phone_ui.rs`.

use crate::gfx::{
    blend_rgb, fill_circle_aa, fill_glass_rect, fill_rect, lerp_rgb, ui_measure, ui_text,
    ui_text_centered, Rect,
};
use crate::ui_config::*;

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
                    let rows = if count == 0 { 0 } else { count.div_ceil(cols) };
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
                    let rows = if count == 0 { 0 } else { count.div_ceil(cols) };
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
                    let rows = if count == 0 { 0 } else { count.div_ceil(cols) };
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
                    let rows = if count == 0 { 0 } else { count.div_ceil(cols) };
                    if let Some(each_h) = bh.saturating_sub(gap * rows.saturating_sub(1)).checked_div(rows) {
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
// Pure-Rust OLED Aurora / Cyber / Zen Atmosphere Helpers
// ============================================================================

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

#[allow(clippy::too_many_arguments)]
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
// Markdown Wrapping
// ============================================================================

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
                for (wi, widget) in cfg.widgets.iter().enumerate().take(count) {
                    if let Some(&wrect) = layout.widget_rects.get(widget_cursor) {
                        widget_cursor += 1;
                        render_widget_card(
                            pix, pitch, w, h, font, &pal, wrect, widget, wi, card_r, text_sf,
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
                for (ai, action) in cfg.actions.iter().enumerate().take(count) {
                    if let Some(&arect) = layout.action_rects.get(action_cursor) {
                        action_cursor += 1;
                        render_action_pill(
                            pix, pitch, w, h, font, meta, &pal, arect, action,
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
            _ => {}
        }
    }

    // 3. Full Modal Floating Reply Sheet (when layout does NOT have an inline `chat_feed`)
    if show_reply_overlay
        && let Some(reply) = meta.reply_body {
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

    for (i, item) in items.iter().enumerate().take(cols) {
        let cr = Rect {
            x: rect.x + i * (col_w + gap),
            y: rect.y,
            w: if i + 1 == cols { rect.w.saturating_sub(i * (col_w + gap)) } else { col_w },
            h: rect.h,
        };
        let tint = if i % 2 == 0 { pal.accent } else { pal.accent2 };
        let (label, val, sub, pct) = resolve_metric(item, meta);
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

        if item.bar && cr.h >= 130 {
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
    if let Some(pe) = meta.prompt_echo
        && msgs.last().map(|m| !m.is_user || m.text != pe).unwrap_or(true) {
            msgs.push(ChatMessage { is_user: true, text: pe.to_string() });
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

#[allow(clippy::too_many_arguments)]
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

#[allow(clippy::too_many_arguments)]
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

