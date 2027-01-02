//! WeChat Mini-Program System Chrome owned exclusively by `aginx-term`.
//!
//! Draws the punch-hole-safe status top bar (clock + online dot, optional centered title,
//! floating `236×82` `• ● • | ◉` capsule), the native `• ● •` mini-menu bottom sheet, and
//! floating dark toast pills. Shared by `diting_host`, `media_player`, and `pty`.

use std::sync::OnceLock;

use crate::gfx::{
    fill_circle_aa, fill_glass_rect, fill_rect, ui_measure, ui_text, ui_text_centered, Rect,
};

/// Reference display scale factor relative to a 1080p portrait phone (`1.0`).
/// - Portrait phones (`w <= h`): `w / 1080` (`720p -> 0.667`, `1080p -> 1.0`, `1440p 2K -> 1.333`).
/// - Landscape / wide displays (`w > h`, e.g. tablets/handhelds): scales by height so at least
///   `1400` reference CSS px fit vertically without clipping.
pub fn ui_scale(w: usize, h: usize) -> f32 {
    if w == 0 || h == 0 {
        return 1.0;
    }
    let raw = if w <= h {
        w as f32 / 1080.0 // D14-exempt: reference 1080p DPI baseline
    } else {
        (h as f32 / 1400.0).min(w as f32 / 1080.0) // D14-exempt: reference 1080p DPI baseline
    };
    raw.clamp(0.50, 1.50)
}

/// Device-declared display cutout safe insets in reference 1080p pixels (D14: from `device.toml`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DisplayCutout {
    pub left_ref_px: u32,
    pub top_ref_px: u32,
}

static CACHED_CUTOUT: OnceLock<DisplayCutout> = OnceLock::new();

/// Read display cutout safe insets once from `device.toml` (defaults to `0, 0` when absent).
pub fn display_cutout() -> DisplayCutout {
    *CACHED_CUTOUT.get_or_init(|| {
        hwd::from_path(&hwd::default_path())
            .map(|d| DisplayCutout {
                left_ref_px: d.panel.cutout_left.min(260),
                top_ref_px: d.panel.cutout_top.min(120),
            })
            .unwrap_or_default()
    })
}

/// Left safe inset (physical px) for top-bar elements: honors `device.toml` `panel.cutout_left`
/// on punch-hole phones (e.g. Pixel 5 `126`) and uses a symmetric `36 * sf` edge margin on
/// notchless / center-notch phones so non-Pixel screens never have a phantom left gap.
pub fn left_safe_x_with(cutout: DisplayCutout, sf: f32) -> usize {
    let ref_px = if cutout.left_ref_px > 0 {
        cutout.left_ref_px as f32
    } else {
        36.0
    };
    (ref_px * sf).round().max(16.0) as usize
}

pub fn left_safe_x(sf: f32) -> usize {
    left_safe_x_with(display_cutout(), sf)
}

/// System top bar height owned exclusively by `aginx-term` while compositing a mini-app surface.
/// Scales cleanly across 720p, 1080p, 2K, and landscape screens while honoring `panel.cutout_top`.
pub fn top_bar_height_for(w: usize, h: usize, cutout: DisplayCutout) -> usize {
    let sf = ui_scale(w, h);
    let base = (128.0 + cutout.top_ref_px as f32) * sf;
    let max_h = (h / 5).max(64);
    (base.round() as usize).clamp(64, 210).min(max_h)
}

pub fn top_bar_height(w: usize, h: usize) -> usize {
    top_bar_height_for(w, h, display_cutout())
}

/// Canonical WeChat Mini-Program top-right capsule width and right margin at full-HD reference width.
pub const MINI_CAPSULE_BASE_W: f32 = 236.0;
pub const MINI_CAPSULE_RIGHT_PAD: f32 = 22.0;

/// First-party OS apps that own their own header directly beneath the seamless system status bar
/// (no duplicate center title and no hard horizontal divider line).
pub fn is_seamless_core_session(session: &str) -> bool {
    matches!(
        session,
        "app-jianmu"
            | "app-camera"
            | "app-photos"
            | "app-video"
            | "app-music"
            | "app-files"
            | "app-mail"
            | "app-gzh"
            | "app-douyin"
            | "app-settings"
            | "app-phone"
            | "app-sms"
            | "app-store"
            | "app-shop"
            | "app-morning-report"
    )
}

/// Hit-test geometry for the WeChat Mini-Program top-right floating capsule (`• ● • | ◉`).
#[derive(Debug, Clone, Copy, Default)]
pub struct CapsuleGeom {
    #[allow(dead_code)]
    pub rect: Rect,
    pub menu_rect: Rect,
    pub close_rect: Rect,
}

impl CapsuleGeom {
    pub fn hit_menu(&self, x: usize, y: usize) -> bool {
        let pad = 20usize;
        self.menu_rect.w > 0
            && x >= self.menu_rect.x.saturating_sub(pad)
            && x <= self.menu_rect.x + self.menu_rect.w + 4
            && y >= self.menu_rect.y.saturating_sub(pad)
            && y <= self.menu_rect.y + self.menu_rect.h + pad
    }

    pub fn hit_close(&self, x: usize, y: usize) -> bool {
        let pad = 20usize;
        self.close_rect.w > 0
            && x >= self.close_rect.x.saturating_sub(4)
            && x <= self.close_rect.x + self.close_rect.w + pad
            && y >= self.close_rect.y.saturating_sub(pad)
            && y <= self.close_rect.y + self.close_rect.h + pad
    }
}

/// Draw the WeChat Mini-Program floating top-right capsule (`• ● • | ◉`) matching the native
/// rounded-pill proportions: left 3-dot rhythm menu (`• ● •`), center hairline divider, and
/// right double-ring target close button (`◉`). Shared across mini-programs, core apps, and
/// the native fullscreen video player.
pub fn draw_mini_capsule(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    bar_h: usize,
    sf: f32,
    dark: bool,
) -> CapsuleGeom {
    let top_inset = (bar_h * 24 / 100).min(34);
    let usable_h = bar_h.saturating_sub(top_inset);
    let cap_h = (82.0 * sf).round().min(usable_h.saturating_sub(10).max(48) as f32) as usize;
    let cap_w = (MINI_CAPSULE_BASE_W * sf).round() as usize;
    let right_pad = (MINI_CAPSULE_RIGHT_PAD * sf).round() as usize;
    let cap_x = w.saturating_sub(right_pad + cap_w);
    let cap_y = top_inset + usable_h.saturating_sub(cap_h) / 2;
    let rect = Rect {
        x: cap_x,
        y: cap_y,
        w: cap_w,
        h: cap_h,
    };
    let half_w = cap_w / 2;
    let menu_rect = Rect {
        x: cap_x,
        y: cap_y,
        w: half_w,
        h: cap_h,
    };
    let close_rect = Rect {
        x: cap_x + half_w,
        y: cap_y,
        w: cap_w.saturating_sub(half_w),
        h: cap_h,
    };

    let (fill_bg, border_col, div_col, fg_ink, alpha) = if dark {
        (0x001E_2128u32, 0x004A_4F5C, 0x004A_4F5C, 0x00FF_FFFF, 224u32)
    } else {
        (0x00FF_FFFFu32, 0x00D4_D8E0, 0x00D4_D8E0, 0x0019_1919, 244u32)
    };

    fill_glass_rect(
        pix,
        pitch,
        w,
        h,
        rect,
        cap_h / 2,
        fill_bg,
        fill_bg,
        border_col,
        border_col,
        alpha,
        None,
    );

    // Center vertical hairline divider
    let div_h = ((cap_h as f32) * 0.52).round().max(22.0) as i32;
    let div_y = (cap_y + (cap_h.saturating_sub(div_h as usize)) / 2) as i32;
    let div_w = (2.2 * sf).round().max(1.0) as i32;
    fill_rect(
        pix,
        pitch,
        w,
        h,
        (cap_x + half_w) as i32,
        div_y,
        div_w,
        div_h,
        div_col,
    );

    let cy = cap_y as f32 + cap_h as f32 * 0.5;

    // Left half: WeChat 3-dot rhythm `• ● •` (1:1 scaled for 236×82 capsule)
    let left_cx = cap_x as f32 + half_w as f32 * 0.52;
    let dot_gap = 19.0 * sf;
    fill_circle_aa(pix, pitch, w, h, left_cx - dot_gap, cy, 4.5 * sf, fg_ink, 255);
    fill_circle_aa(pix, pitch, w, h, left_cx, cy, 6.6 * sf, fg_ink, 255);
    fill_circle_aa(pix, pitch, w, h, left_cx + dot_gap, cy, 4.5 * sf, fg_ink, 255);

    // Right half: WeChat concentric target close icon `◉` (crisp 41px outer diameter)
    let right_cx = (cap_x + half_w) as f32 + (cap_w - half_w) as f32 * 0.48;
    fill_circle_aa(pix, pitch, w, h, right_cx, cy, 20.5 * sf, fg_ink, 255);
    fill_circle_aa(pix, pitch, w, h, right_cx, cy, 15.4 * sf, fill_bg, 255);
    fill_circle_aa(pix, pitch, w, h, right_cx, cy, 7.2 * sf, fg_ink, 255);

    CapsuleGeom {
        rect,
        menu_rect,
        close_rect,
    }
}

/// Draw the unified WeChat Mini-Program System Top Bar (`clock + net` left, optional title center,
/// floating `• ● • | ◉` capsule right).
#[allow(clippy::too_many_arguments)]
pub fn paint_top_bar(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    bar_h: usize,
    font: &[[u8; 8]; 128],
    session: &str,
    title: &str,
    time: &str,
    net: bool,
    sf: f32,
) -> CapsuleGeom {
    let seamless_core = is_seamless_core_session(session);
    let is_dark_app = matches!(session, "app-camera" | "app-video" | "app-music");
    let (bar_bg, bar_div, title_ink, time_ink, net_dot) = if is_dark_app {
        let bg = if session == "app-camera" {
            0x0000_0000u32
        } else {
            0x000B_0E14u32
        };
        (
            bg,
            0x001C_1C1E,
            0x00FF_FFFF,
            0x00D1_D1D6,
            if net { 0x0034_C759 } else { 0x00FF_453A },
        )
    } else if session == "app-jianmu" {
        (
            0x00ED_EDED,
            0x00DC_DCDC,
            0x0019_1919,
            0x003A_3A3C,
            if net { 0x0007_C160 } else { 0x00FA_5151 },
        )
    } else {
        (
            0x00FF_FFFF,
            0x00E5_E5EA,
            0x0019_1919,
            0x003A_3A3C,
            if net { 0x0034_C759 } else { 0x00FF_3B30 },
        )
    };

    fill_rect(pix, pitch, w, h, 0, 0, w as i32, bar_h as i32, bar_bg);
    if !seamless_core {
        fill_rect(
            pix,
            pitch,
            w,
            h,
            0,
            bar_h.saturating_sub(1) as i32,
            w as i32,
            1,
            bar_div,
        );
    }

    let top_inset = (bar_h * 24 / 100).min(34);
    let usable_h = bar_h.saturating_sub(top_inset);
    let row_cy = top_inset + usable_h / 2;

    let left_x = left_safe_x(sf);
    ui_text(
        pix,
        pitch,
        w,
        h,
        font,
        left_x as i32,
        (row_cy as f32 - 18.0 * sf) as i32,
        time,
        36.0 * sf,
        0,
        true,
        time_ink,
    );
    let tw = ui_measure(time, 36.0 * sf, 0) as usize;
    fill_circle_aa(
        pix,
        pitch,
        w,
        h,
        (left_x + tw + (16.0 * sf) as usize) as f32,
        row_cy as f32,
        5.8 * sf,
        net_dot,
        255,
    );

    if !seamless_core {
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            w as i32 / 2,
            (row_cy as f32 - 18.0 * sf) as i32,
            title,
            36.0 * sf,
            0,
            true,
            title_ink,
        );
    }

    draw_mini_capsule(pix, pitch, w, h, bar_h, sf, is_dark_app)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MiniMenuRects {
    pub reload: Rect,
    pub close: Rect,
    #[allow(dead_code)]
    pub cancel: Rect,
}

/// Draw the dimmed scrim + WeChat Mini-Program `• ● •` action sheet overlay.
#[allow(clippy::too_many_arguments)]
pub fn paint_mini_menu(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    bar_h: usize,
    font: &[[u8; 8]; 128],
    title: &str,
    sf: f32,
) -> MiniMenuRects {
    for row in bar_h..h {
        let off = row * pitch;
        let end = (off + w).min(pix.len());
        for p in &mut pix[off..end] {
            let v = *p;
            let r = ((v >> 16) & 0xFF) * 55 / 100;
            let g = ((v >> 8) & 0xFF) * 55 / 100;
            let b = (v & 0xFF) * 55 / 100;
            *p = (r << 16) | (g << 8) | b;
        }
    }
    let pad_x = (36.0 * sf) as usize;
    let btn_w = w.saturating_sub(pad_x * 2);
    let btn_h = (92.0 * sf) as usize;
    let gap = (16.0 * sf) as usize;
    let sheet_h = btn_h * 3 + gap * 4 + (76.0 * sf) as usize;
    let sheet_r = Rect {
        x: (16.0 * sf) as usize,
        y: h.saturating_sub(sheet_h + (24.0 * sf) as usize),
        w: w.saturating_sub((32.0 * sf) as usize),
        h: sheet_h,
    };
    fill_glass_rect(
        pix,
        pitch,
        w,
        h,
        sheet_r,
        (38.0 * sf) as usize,
        0x00F6_F7FA,
        0x00EE_F0F5,
        0x00DF_E2EA,
        0x00DF_E2EA,
        250,
        None,
    );
    let hdr_title = if title.is_empty() {
        "小程序选项".to_string()
    } else {
        format!("{title} · 小程序")
    };
    ui_text_centered(
        pix,
        pitch,
        w,
        h,
        font,
        w as i32 / 2,
        (sheet_r.y + (26.0 * sf) as usize) as i32,
        &hdr_title,
        25.0 * sf,
        0,
        true,
        0x006E_6E73,
    );

    let y1 = sheet_r.y + (76.0 * sf) as usize;
    let rects = MiniMenuRects {
        reload: Rect {
            x: pad_x,
            y: y1,
            w: btn_w,
            h: btn_h,
        },
        close: Rect {
            x: pad_x,
            y: y1 + btn_h + gap,
            w: btn_w,
            h: btn_h,
        },
        cancel: Rect {
            x: pad_x,
            y: y1 + (btn_h + gap) * 2 + gap / 2,
            w: btn_w,
            h: btn_h,
        },
    };
    for (r, lbl, fg) in [
        (rects.reload, "重新进入小程序", 0x0019_1919u32),
        (rects.close, "关闭并返回桌面", 0x00FA_5151u32),
        (rects.cancel, "取消", 0x0057_5757u32),
    ] {
        fill_glass_rect(
            pix,
            pitch,
            w,
            h,
            r,
            (24.0 * sf) as usize,
            0x00FF_FFFF,
            0x00FF_FFFF,
            0x00E5_E7EB,
            0x00E5_E7EB,
            255,
            None,
        );
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            (r.x + r.w / 2) as i32,
            (r.y as f32 + (r.h as f32 - 28.0 * sf) * 0.44) as i32,
            lbl,
            28.0 * sf,
            0,
            true,
            fg,
        );
    }
    rects
}

/// Draw floating iOS frosted dark toast pill near the bottom of the display.
#[allow(clippy::too_many_arguments)]
pub fn paint_toast(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    msg: &str,
    sf: f32,
) {
    let tw = ui_measure(msg, 23.0 * sf, 0) as usize;
    let pw = (tw + (52.0 * sf) as usize).min(w.saturating_sub(48));
    let ph = (58.0 * sf).round() as usize;
    let prect = Rect {
        x: (w.saturating_sub(pw)) / 2,
        y: h.saturating_sub(ph + (60.0 * sf) as usize),
        w: pw,
        h: ph,
    };
    fill_glass_rect(
        pix,
        pitch,
        w,
        h,
        prect,
        ph / 2,
        0x001C_1C1E,
        0x001C_1C1E,
        0x0038_383A,
        0x0038_383A,
        238,
        None,
    );
    ui_text_centered(
        pix,
        pitch,
        w,
        h,
        font,
        w as i32 / 2,
        (prect.y as f32 + (ph as f32 - 23.0 * sf) * 0.44) as i32,
        msg,
        23.0 * sf,
        0,
        false,
        0x00FF_FFFF,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_scale_adapts_720p_1080p_2k_and_landscape_without_1080p_lock() {
        assert!((ui_scale(1080, 2340) - 1.0).abs() < 0.001);
        assert!((ui_scale(1080, 1920) - 1.0).abs() < 0.001);
        assert!((ui_scale(720, 1280) - (720.0 / 1080.0)).abs() < 0.001);
        // 2K portrait phones MUST scale above the old 1.25 clamp!
        assert!(ui_scale(1440, 3120) > 1.32);
        // Landscape tablet (2560x1600) must scale by height, not blow up by width.
        let tab = ui_scale(2560, 1600);
        assert!((tab - (1600.0 / 1400.0)).abs() < 0.01);
        assert_eq!(ui_scale(0, 0), 1.0);
    }

    #[test]
    fn display_cutout_only_offsets_left_when_declared_in_device_toml() {
        let notchless = DisplayCutout { left_ref_px: 0, top_ref_px: 0 };
        let pixel5 = DisplayCutout { left_ref_px: 126, top_ref_px: 0 };
        assert_eq!(left_safe_x_with(notchless, 1.0), 36);
        assert_eq!(left_safe_x_with(pixel5, 1.0), 126);
        assert!(top_bar_height_for(720, 1280, notchless) < 92);
        assert!(top_bar_height_for(1440, 3120, notchless) > 160);
        assert!(is_seamless_core_session("app-phone"));
        assert!(is_seamless_core_session("app-sms"));
        assert!(is_seamless_core_session("app-store"));
        assert!(is_seamless_core_session("app-shop"));
        assert!(!is_seamless_core_session("app-third-party-custom"));
    }
}
