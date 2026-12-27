//! Modern glassmorphic 26-key mobile keyboard renderer, flowing multi-word candidate strip,
//! and integrated voice dictation controller for `aginx-term`.
//!
//! Shared seamlessly by BOTH `diting` Web `<input>`/`<textarea>` surfaces (`KeyboardMode::Web`)
//! and native CLI/TUI apps (`KeyboardMode::Tui` — Claude Code, Grok, Codex, `bash`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::fill_rect;
use crate::kb::{self, Act, Kb, KeyGeom, Page};
use crate::phone_ui::{
    blend_rgb, fill_circle_aa, fill_glass_rect, ui_measure, ui_text, ui_text_centered,
    PhoneUiConfig, Rect,
};
use crate::pinyin::Ime;

pub const DICTATE_FILE: &str = "/run/aginx-voice/dictate";
pub const DICTATED_FILE: &str = "/run/aginx-voice/dictated";

/// Height of the flowing candidate & voice dictation bar above the keyboard.
pub const STRIP_H: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardMode {
    /// Clean mobile keyboard for Web `<input>`/`<textarea>` (no Termux extra-keys row).
    Web { single_line: bool },
    /// Full developer keyboard for native TUI apps (includes `ESC/TAB/CTL/Arrows` row).
    Tui,
}

impl KeyboardMode {
    pub fn show_extra_row(self) -> bool {
        matches!(self, KeyboardMode::Tui)
    }

    /// Top Y pixel of the entire keyboard assembly (including the candidate/voice bar).
    pub fn top_y(self, kg: &KeyGeom) -> usize {
        self.strip_y(kg)
    }

    /// Top Y pixel of the candidate/voice bar.
    pub fn strip_y(self, kg: &KeyGeom) -> usize {
        if self.show_extra_row() {
            kg.extra_y.saturating_sub(STRIP_H)
        } else {
            kg.panel_y.saturating_sub(STRIP_H)
        }
    }
}

/// Interactive state for the keyboard-integrated voice dictation button (`🎤`).
/// Supports BOTH hold-to-dictate (`>= 420ms` release stops) AND tap-to-toggle hands-free mode!
pub struct DictationController {
    dictate_path: PathBuf,
    dictated_path: PathBuf,
    listening_since: Option<Instant>,
    press_down_at: Option<Instant>,
    recognizing_since: Option<Instant>,
    notice: Option<(String, Instant)>,
}

impl DictationController {
    pub fn new() -> Self {
        Self::with_paths(PathBuf::from(DICTATE_FILE), PathBuf::from(DICTATED_FILE))
    }

    pub fn with_paths(dictate_path: PathBuf, dictated_path: PathBuf) -> Self {
        Self {
            dictate_path,
            dictated_path,
            listening_since: None,
            press_down_at: None,
            recognizing_since: None,
            notice: None,
        }
    }

    pub fn is_listening(&self) -> bool {
        self.listening_since.is_some()
    }

    pub fn is_recognizing(&self) -> bool {
        self.recognizing_since.is_some()
    }

    pub fn is_active(&self) -> bool {
        self.is_listening() || self.is_recognizing()
    }

    pub fn notice_text(&self) -> Option<&str> {
        self.notice
            .as_ref()
            .filter(|(_, until)| Instant::now() < *until)
            .map(|(s, _)| s.as_str())
    }

    /// Triggered when finger lands on the 🎤 button.
    pub fn on_mic_down(&mut self) {
        self.notice = None;
        if self.listening_since.is_some() {
            // Second tap stops hands-free listening and begins recognition
            self.stop_listening();
            return;
        }
        if self.recognizing_since.is_some() {
            return;
        }
        if let Some(parent) = self.dictate_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::remove_file(&self.dictated_path);
        let _ = std::fs::write(&self.dictate_path, b"1");
        let now = Instant::now();
        self.listening_since = Some(now);
        self.press_down_at = Some(now);
    }

    /// Triggered when finger lifts from the 🎤 button (Tap or Up).
    /// - Held `>= 420ms` -> stop immediately (hold-to-dictate).
    /// - Quick tap `< 420ms` -> stay listening hands-free until tapped again!
    pub fn on_mic_up(&mut self) -> bool {
        let Some(down) = self.press_down_at.take() else {
            return false;
        };
        if self.listening_since.is_some() && down.elapsed() >= Duration::from_millis(420) {
            self.stop_listening();
            return true;
        }
        false
    }

    pub fn cancel(&mut self) {
        let _ = std::fs::remove_file(&self.dictate_path);
        self.listening_since = None;
        self.press_down_at = None;
        self.recognizing_since = None;
    }

    fn stop_listening(&mut self) {
        let _ = std::fs::remove_file(&self.dictate_path);
        self.listening_since = None;
        self.press_down_at = None;
        self.recognizing_since = Some(Instant::now());
    }

    /// Poll for completed ASR dictation output or safety timeouts.
    /// Returns `(needs_redraw, Option<dictated_text_to_insert>)`.
    pub fn poll(&mut self) -> (bool, Option<String>) {
        let mut changed = false;

        if let Some((_, until)) = &self.notice
            && Instant::now() >= *until
        {
            self.notice = None;
            changed = true;
        }

        if let Some(t) = self.listening_since
            && t.elapsed() >= Duration::from_secs(16)
        {
            self.stop_listening();
            changed = true;
        }

        if let Some(t) = self.recognizing_since
            && t.elapsed() >= Duration::from_secs(18)
        {
            self.recognizing_since = None;
            self.notice = Some(("语音识别超时，请重试".into(), Instant::now() + Duration::from_secs(3)));
            changed = true;
        }

        if Path::new(&self.dictated_path).exists() {
            let raw = std::fs::read_to_string(&self.dictated_path).ok();
            let _ = std::fs::remove_file(&self.dictated_path);
            self.listening_since = None;
            self.press_down_at = None;
            self.recognizing_since = None;
            changed = true;
            if let Some(s) = raw
                && let Ok(v) = serde_json::from_str::<Value>(&s)
            {
                if let Some(text) = v.get("text").and_then(|t| t.as_str()) {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        return (true, Some(trimmed.to_string()));
                    }
                }
                if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
                    self.notice = Some((
                        err.to_string(),
                        Instant::now() + Duration::from_secs(3),
                    ));
                }
            }
        }

        (changed, None)
    }
}

/// Interactive hit result for the candidate & voice toolbar strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StripHit {
    Candidate(usize),
    NextPage(usize),
    ClearIme,
    VoiceMic,
    DismissKb,
}

#[derive(Debug, Clone)]
pub struct StripLayout {
    pub cand_rects: Vec<(usize, Rect)>,
    pub visible_count: usize,
    pub next_page_rect: Option<Rect>,
    pub clear_rect: Option<Rect>,
    pub voice_rect: Option<Rect>,
    pub dismiss_rect: Option<Rect>,
}

impl StripLayout {
    pub fn compute(w: usize, strip_y: usize, ime: &Ime) -> Self {
        let sf = (w as f32 / 1080.0).clamp(0.62, 1.25); // D14-exempt: reference scale basis
        let pad = (18.0 * sf) as usize;
        let gap = (12.0 * sf) as usize;

        if ime.is_composing() {
            // Composing mode:
            // Top sub-row (38px): segmented pinyin preview + `✕` clear pill on right
            // Bottom sub-row (90px): flowing variable-width multi-word candidate pills + `›` next page
            let top_h = 38usize;
            let clear_w = (96.0 * sf).round() as usize;
            let clear_rect = Some(Rect {
                x: w.saturating_sub(pad + clear_w),
                y: strip_y + 4,
                w: clear_w,
                h: top_h.saturating_sub(6),
            });

            let cands = ime.candidates();
            let start = ime.page_start().min(cands.len());
            let row_y = strip_y + top_h + 6;
            let row_h = STRIP_H.saturating_sub(top_h + 14);
            let next_w = (92.0 * sf).round() as usize;
            let max_x = w.saturating_sub(pad + next_w + gap);

            let mut x = pad;
            let mut cand_rects = Vec::new();
            let text_px = 31.0 * sf;
            for (offset, cand) in cands[start..].iter().enumerate() {
                let abs_idx = start + offset;
                let tw = ui_measure(&cand.text, text_px, 0).max(28) as usize;
                let pill_w = (tw + (44.0 * sf) as usize)
                    .max((88.0 * sf) as usize)
                    .min(max_x.saturating_sub(pad));
                if !cand_rects.is_empty() && x + pill_w > max_x {
                    break;
                }
                cand_rects.push((
                    abs_idx,
                    Rect {
                        x,
                        y: row_y,
                        w: pill_w,
                        h: row_h,
                    },
                ));
                x += pill_w + gap;
                if x >= max_x {
                    break;
                }
            }
            let visible_count = cand_rects.len().max(1);
            let has_paging = start > 0 || start + visible_count < cands.len();
            let next_page_rect = if has_paging {
                Some(Rect {
                    x: w.saturating_sub(pad + next_w),
                    y: row_y,
                    w: next_w,
                    h: row_h,
                })
            } else {
                None
            };
            Self {
                cand_rects,
                visible_count,
                next_page_rect,
                clear_rect,
                voice_rect: None,
                dismiss_rect: None,
            }
        } else {
            // Idle toolbar: [ 🎤 语音听写 ] (left wide pill) | status | [ 收起 ] (right pill)
            let pill_h = (82.0 * sf).round().min((STRIP_H - 20) as f32) as usize;
            let pill_y = strip_y + (STRIP_H.saturating_sub(pill_h)) / 2;
            let voice_w = (w * 46 / 100).clamp(280, 500);
            let dismiss_w = (164.0 * sf).round() as usize;
            Self {
                cand_rects: Vec::new(),
                visible_count: 0,
                next_page_rect: None,
                clear_rect: None,
                voice_rect: Some(Rect {
                    x: pad,
                    y: pill_y,
                    w: voice_w,
                    h: pill_h,
                }),
                dismiss_rect: Some(Rect {
                    x: w.saturating_sub(pad + dismiss_w),
                    y: pill_y,
                    w: dismiss_w,
                    h: pill_h,
                }),
            }
        }
    }

    pub fn hit(&self, x: usize, y: usize) -> Option<StripHit> {
        if let Some(r) = self.clear_rect
            && r.contains(x, y)
        {
            return Some(StripHit::ClearIme);
        }
        if let Some(r) = self.next_page_rect
            && r.contains(x, y)
        {
            return Some(StripHit::NextPage(self.visible_count));
        }
        for &(abs_idx, r) in &self.cand_rects {
            if r.contains(x, y) {
                return Some(StripHit::Candidate(abs_idx));
            }
        }
        if let Some(r) = self.voice_rect
            && r.contains(x, y)
        {
            return Some(StripHit::VoiceMic);
        }
        if let Some(r) = self.dismiss_rect
            && r.contains(x, y)
        {
            return Some(StripHit::DismissKb);
        }
        None
    }
}

/// Clean WeChat Keyboard (微信输入法) palette:
/// - Light mode for Web surfaces (建木/相册/文件/网页输入框): soft cool-gray tray `#E6E8EC`,
///   crisp pure-white elevated keycaps `#FFFFFF`, subtle `#B6BCC6` bottom lip, WeChat green `#07C160`
///   send key, first candidate, and voice pulse.
/// - Dark mode for native TUI apps (Claude Code / Grok / Codex / 终端): sleek iOS dark slate
///   `#1C1C1E` tray + `#3A3A3C` keys + same WeChat green `#07C160` accents.
#[derive(Clone, Copy)]
struct ImePalette {
    deck_bg: u32,
    strip_bg: u32,
    divider: u32,
    key_bg: u32,
    key_pressed: u32,
    key_shadow: u32,
    func_bg: u32,
    func_pressed: u32,
    func_active_bg: u32,
    pill_bg: u32,
    pill_border: u32,
    green: u32,
    green_pressed: u32,
    ink: u32,
    ink_sub: u32,
    ink_dim: u32,
    warn: u32,
    pop_bg: u32,
    pop_border: u32,
}

impl ImePalette {
    fn wechat_light() -> Self {
        Self {
            deck_bg: 0x00E6_E8EC,
            strip_bg: 0x00F7_F8FA,
            divider: 0x00D8_DCE3,
            key_bg: 0x00FF_FFFF,
            key_pressed: 0x00DC_E0E7,
            key_shadow: 0x00B6_BCC6,
            func_bg: 0x00CD_D2DB,
            func_pressed: 0x00B4_BBC6,
            func_active_bg: 0x00FF_FFFF,
            pill_bg: 0x00ED_EFF2,
            pill_border: 0x00E0_E3E8,
            green: 0x0007_C160,
            green_pressed: 0x0006_AD56,
            ink: 0x0019_1919,
            ink_sub: 0x004B_505A,
            ink_dim: 0x008A_8F99,
            warn: 0x00FA_5151,
            pop_bg: 0x00FF_FFFF,
            pop_border: 0x00C5_CBD6,
        }
    }

    fn wechat_dark() -> Self {
        Self {
            deck_bg: 0x001C_1C1E,
            strip_bg: 0x0024_2426,
            divider: 0x0034_3438,
            key_bg: 0x003A_3A3C,
            key_pressed: 0x0054_5458,
            key_shadow: 0x000F_0F11,
            func_bg: 0x002C_2C2E,
            func_pressed: 0x0044_4448,
            func_active_bg: 0x0048_484A,
            pill_bg: 0x0030_3034,
            pill_border: 0x003E_3E42,
            green: 0x0007_C160,
            green_pressed: 0x0006_AD56,
            ink: 0x00F2_F2F7,
            ink_sub: 0x00C7_C7CC,
            ink_dim: 0x008E_8E93,
            warn: 0x00FF_453A,
            pop_bg: 0x0048_484A,
            pop_border: 0x0063_6366,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_solid_rr(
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

/// Paint the WeChat-Keyboard-style 26-key mobile keyboard (clean top candidate/voice toolbar +
/// optional TUI extra-keys row + elevated rounded keycaps + floating pressed key bubble).
#[allow(clippy::too_many_arguments)]
pub fn paint_keyboard(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    kg: &KeyGeom,
    kb: &Kb,
    ime: &Ime,
    dictation: &DictationController,
    _cfg: &PhoneUiConfig,
    mode: KeyboardMode,
) {
    let pal = match mode {
        KeyboardMode::Web { .. } => ImePalette::wechat_light(),
        KeyboardMode::Tui => ImePalette::wechat_dark(),
    };
    let sf = (w as f32 / 1080.0).clamp(0.62, 1.25); // D14-exempt: reference scale basis
    let strip_y = mode.strip_y(kg);

    // 1. Top tool/candidate strip backdrop + main keyboard deck backdrop
    fill_rect(
        pix,
        pitch,
        w,
        h,
        0,
        strip_y as i32,
        w as i32,
        STRIP_H as i32,
        pal.strip_bg,
    );
    fill_rect(
        pix,
        pitch,
        w,
        h,
        0,
        (strip_y + STRIP_H) as i32,
        w as i32,
        h.saturating_sub(strip_y + STRIP_H) as i32,
        pal.deck_bg,
    );
    fill_rect(pix, pitch, w, h, 0, strip_y as i32, w as i32, 1, pal.divider);
    fill_rect(
        pix,
        pitch,
        w,
        h,
        0,
        (strip_y + STRIP_H).saturating_sub(1) as i32,
        w as i32,
        1,
        pal.divider,
    );

    // 2. Top Candidate & Voice Dictation Bar (WeChat Keyboard clean horizontal style)
    let strip = StripLayout::compute(w, strip_y, ime);
    let pad = (18.0 * sf) as usize;
    if ime.is_composing() {
        // Segmented pinyin preview in WeChat green (e.g. `ni'hao'bai'ze`)
        ui_text(
            pix,
            pitch,
            w,
            h,
            font,
            (pad + 6) as i32,
            (strip_y + 8) as i32,
            ime.preedit(),
            23.0 * sf,
            0,
            true,
            pal.green,
        );
        if let Some(cr) = strip.clear_rect {
            fill_solid_rr(pix, pitch, w, h, cr, cr.h / 2, pal.pill_bg, pal.pill_border);
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                (cr.x + cr.w / 2) as i32,
                (cr.y as f32 + (cr.h as f32 - 20.0 * sf) * 0.42) as i32,
                "清空",
                20.0 * sf,
                0,
                false,
                pal.ink_sub,
            );
        }

        // Borderless flowing WeChat candidate strip (first candidate WeChat green bold)
        for (slot_i, &(abs_idx, r)) in strip.cand_rects.iter().enumerate() {
            let Some(cand) = ime.candidates().get(abs_idx) else {
                continue;
            };
            let is_top = abs_idx == 0;
            if slot_i > 0 {
                let div_h = r.h.saturating_sub(28).max(20);
                let div_y = r.y + (r.h.saturating_sub(div_h)) / 2;
                fill_rect(
                    pix,
                    pitch,
                    w,
                    h,
                    r.x.saturating_sub(6) as i32,
                    div_y as i32,
                    1,
                    div_h as i32,
                    pal.divider,
                );
            }
            if is_top {
                let hi_bg = blend_rgb(pal.strip_bg, pal.green, 28);
                fill_solid_rr(
                    pix,
                    pitch,
                    w,
                    h,
                    r,
                    (14.0 * sf).round() as usize,
                    hi_bg,
                    hi_bg,
                );
            }
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                (r.x + r.w / 2) as i32,
                (r.y as f32 + (r.h as f32 - 32.0 * sf) * 0.44) as i32,
                &cand.text,
                32.0 * sf,
                0,
                is_top,
                if is_top { pal.green } else { pal.ink },
            );
        }

        if let Some(nr) = strip.next_page_rect {
            fill_solid_rr(
                pix,
                pitch,
                w,
                h,
                nr,
                (14.0 * sf).round() as usize,
                pal.pill_bg,
                pal.pill_border,
            );
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                (nr.x + nr.w / 2) as i32,
                (nr.y as f32 + (nr.h as f32 - 32.0 * sf) * 0.44) as i32,
                ">",
                32.0 * sf,
                0,
                true,
                pal.ink_sub,
            );
        }
    } else {
        // Idle toolbar: WeChat-style clean Voice Input pill + subtle mode label + 收起 pill
        if let Some(vr) = strip.voice_rect {
            let (bg_c, border_c, dot_c, label, text_c) = if dictation.is_listening() {
                (
                    pal.green,
                    pal.green,
                    0x00FF_FFFF,
                    "正在听写 · 点此完成",
                    0x00FF_FFFF,
                )
            } else if dictation.is_recognizing() {
                (
                    blend_rgb(pal.strip_bg, pal.green, 42),
                    pal.green,
                    pal.green,
                    "语音转文字中…",
                    pal.green,
                )
            } else {
                (
                    pal.pill_bg,
                    pal.pill_border,
                    pal.green,
                    "语音输入 · 点按说话",
                    pal.ink,
                )
            };
            fill_solid_rr(pix, pitch, w, h, vr, vr.h / 2, bg_c, border_c);
            let dot_r = (11.0 * sf).round() as i32;
            let dot_cx = (vr.x + (34.0 * sf) as usize) as i32;
            let dot_cy = (vr.y + vr.h / 2) as i32;
            fill_circle_aa(
                pix,
                pitch,
                w,
                h,
                dot_cx as f32,
                dot_cy as f32,
                dot_r as f32,
                dot_c,
                255,
            );
            ui_text(
                pix,
                pitch,
                w,
                h,
                font,
                dot_cx + dot_r + (16.0 * sf) as i32,
                (vr.y as f32 + (vr.h as f32 - 26.0 * sf) * 0.44) as i32,
                label,
                26.0 * sf,
                0,
                true,
                text_c,
            );
        }

        let mid_text = dictation.notice_text().unwrap_or(if kb.pinyin_on() {
            "微信拼音"
        } else {
            "英文 26键"
        });
        let mid_c = if dictation.notice_text().is_some() {
            pal.warn
        } else {
            pal.ink_dim
        };
        if let (Some(vr), Some(dr)) = (strip.voice_rect, strip.dismiss_rect) {
            let mid_cx = ((vr.x + vr.w + dr.x) / 2) as i32;
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                mid_cx,
                (strip_y as f32 + (STRIP_H as f32 - 23.0 * sf) * 0.44) as i32,
                mid_text,
                23.0 * sf,
                0,
                false,
                mid_c,
            );
        }

        if let Some(dr) = strip.dismiss_rect {
            fill_solid_rr(pix, pitch, w, h, dr, dr.h / 2, pal.pill_bg, pal.pill_border);
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                (dr.x + dr.w / 2) as i32,
                (dr.y as f32 + (dr.h as f32 - 24.0 * sf) * 0.44) as i32,
                "收起",
                24.0 * sf,
                0,
                true,
                pal.ink_sub,
            );
        }
    }

    let m = kg.x_off;
    let gi = (kg.gap / 2).max(5);
    let key_r = (13.0 * sf).round() as usize;

    // 3. Optional Termux extra-keys row (TUI mode only!)
    if mode.show_extra_row() {
        let ekw = (w - 2 * m) / kb::EXTRA_KEYS.len();
        for (i, kd) in kb::EXTRA_KEYS.iter().enumerate() {
            let r = Rect {
                x: m + i * ekw + gi,
                y: kg.extra_y + gi,
                w: ekw.saturating_sub(gi * 2),
                h: kg.extra_h.saturating_sub(gi * 2),
            };
            let active = matches!(kd.act, Act::Ctrl) && kb.ctrl_on();
            let pressed = kb.is_pressed(kb::AREA_EXTRA, 0, i as u8);
            let lbl = match i {
                3 => "←",
                4 => "↓",
                5 => "↑",
                6 => "→",
                _ => kd.label,
            };
            paint_keycap(
                pix,
                pitch,
                w,
                h,
                font,
                r,
                key_r,
                lbl,
                if i >= 3 { 28.0 * sf } else { 22.0 * sf },
                KeyTone::Func { active, pressed },
                &pal,
            );
        }
    }

    // Track pressed letter key for floating iOS/WeChat preview bubble drawn last on top
    let mut pop_bubble: Option<(Rect, String)> = None;

    // 4. Rows 0-1: 26-key letter / number / symbol grid
    let grids = kb.grids();
    for row in 0..2 {
        let s = grids[row];
        let n = s.len();
        let cw = (w - 2 * m) / n;
        let row_pad = (w - 2 * m).saturating_sub(cw * n) / 2;
        for (col, ch) in s.chars().enumerate() {
            let lbl = if kb.shift_on() && kb.page() == Page::Letters {
                ch.to_ascii_uppercase().to_string()
            } else {
                ch.to_string()
            };
            let r = Rect {
                x: m + row_pad + col * cw + gi,
                y: kg.panel_y + row * kg.cell_h + gi,
                w: cw.saturating_sub(gi * 2),
                h: kg.cell_h.saturating_sub(gi * 2),
            };
            let pressed = kb.is_pressed(kb::AREA_PANEL, row as u8, col as u8);
            paint_keycap(
                pix,
                pitch,
                w,
                h,
                font,
                r,
                key_r,
                &lbl,
                36.0 * sf,
                KeyTone::Letter { pressed },
                &pal,
            );
            if pressed {
                pop_bubble = Some((r, lbl));
            }
        }
    }

    // 5. Rows 2-3: weighted keys (Shift/z..m/Del + 123/中/Space/。/发送|换行)
    for (r_idx, row_defs) in [kb.row2(), kb.row3()].iter().enumerate() {
        let units: usize = row_defs.iter().map(|k| k.w).sum();
        let mut acc = 0usize;
        for (idx, kd) in row_defs.iter().enumerate() {
            let x0 = m + kg.span * acc / units + gi;
            let kw = (kg.span * kd.w / units).saturating_sub(gi * 2);
            acc += kd.w;
            let r = Rect {
                x: x0,
                y: kg.panel_y + (r_idx + 2) * kg.cell_h + gi,
                w: kw,
                h: kg.cell_h.saturating_sub(gi * 2),
            };
            let pressed = kb.is_pressed(kb::AREA_PANEL, (r_idx + 2) as u8, idx as u8);
            let (lbl_owned, px, tone) = match &kd.act {
                Act::Letter(c) => {
                    let s = if kb.shift_on() && kb.page() == Page::Letters {
                        c.to_ascii_uppercase().to_string()
                    } else {
                        c.to_string()
                    };
                    if pressed {
                        pop_bubble = Some((r, s.clone()));
                    }
                    (s, 36.0 * sf, KeyTone::Letter { pressed })
                }
                Act::Shift => (
                    if kb.shift_on() { "大写" } else { "Aa" }.to_string(),
                    26.0 * sf,
                    KeyTone::Func {
                        active: kb.shift_on(),
                        pressed,
                    },
                ),
                Act::Pinyin => (
                    if kb.pinyin_on() { "中" } else { "英" }.to_string(),
                    28.0 * sf,
                    KeyTone::Func {
                        active: kb.pinyin_on(),
                        pressed,
                    },
                ),
                Act::Space => {
                    let label = if ime.is_composing() {
                        "空格 · 选首词"
                    } else if kb.pinyin_on() {
                        "中文"
                    } else {
                        "space"
                    };
                    (
                        label.to_string(),
                        24.0 * sf,
                        KeyTone::Space { pressed },
                    )
                }
                Act::Period => (
                    if kb.pinyin_on() { "。" } else { "." }.to_string(),
                    32.0 * sf,
                    KeyTone::Func {
                        active: false,
                        pressed,
                    },
                ),
                Act::Ev(crate::input::InputEvent::Key(crate::input::KeyEvent::Backspace)) => (
                    "退格".to_string(),
                    26.0 * sf,
                    KeyTone::Func {
                        active: false,
                        pressed,
                    },
                ),
                Act::Ev(crate::input::InputEvent::Key(crate::input::KeyEvent::Enter)) => {
                    let label = match mode {
                        KeyboardMode::Web { single_line: true } if !ime.is_composing() => "发送",
                        _ if ime.is_composing() => "英文",
                        _ => "换行",
                    };
                    (label.to_string(), 27.0 * sf, KeyTone::Primary { pressed })
                }
                Act::Text(_) => (kd.label.to_string(), 32.0 * sf, KeyTone::Letter { pressed }),
                _ => (
                    kd.label.to_string(),
                    25.0 * sf,
                    KeyTone::Func {
                        active: false,
                        pressed,
                    },
                ),
            };
            paint_keycap(pix, pitch, w, h, font, r, key_r, &lbl_owned, px, tone, &pal);
        }
    }

    // 6. Floating WeChat/iOS elevated pressed key preview bubble above thumb
    if let Some((kr, label)) = pop_bubble {
        let bw = (kr.w + (26.0 * sf) as usize).min(w.saturating_sub(16));
        let bh = (kr.h + (16.0 * sf) as usize).max(98);
        let bx = (kr.x + kr.w / 2)
            .saturating_sub(bw / 2)
            .min(w.saturating_sub(bw + 8));
        let by = kr.y.saturating_sub(bh + 8);
        let pop_r = Rect {
            x: bx,
            y: by,
            w: bw,
            h: bh,
        };
        let sh_r = Rect {
            x: bx,
            y: by + 3,
            w: bw,
            h: bh,
        };
        let pr = (18.0 * sf).round() as usize;
        fill_solid_rr(pix, pitch, w, h, sh_r, pr, pal.key_shadow, pal.key_shadow);
        fill_solid_rr(pix, pitch, w, h, pop_r, pr, pal.pop_bg, pal.pop_border);
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            (pop_r.x + pop_r.w / 2) as i32,
            (pop_r.y as f32 + (pop_r.h as f32 - 48.0 * sf) * 0.42) as i32,
            &label,
            48.0 * sf,
            0,
            true,
            pal.ink,
        );
    }
}

#[derive(Clone, Copy)]
enum KeyTone {
    Letter { pressed: bool },
    Space { pressed: bool },
    Func { active: bool, pressed: bool },
    Primary { pressed: bool },
}

#[allow(clippy::too_many_arguments)]
fn paint_keycap(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    r: Rect,
    radius: usize,
    label: &str,
    px: f32,
    tone: KeyTone,
    pal: &ImePalette,
) {
    let (fill_c, ink_c, shadow_c) = match tone {
        KeyTone::Letter { pressed } => (
            if pressed { pal.key_pressed } else { pal.key_bg },
            pal.ink,
            pal.key_shadow,
        ),
        KeyTone::Space { pressed } => (
            if pressed { pal.key_pressed } else { pal.key_bg },
            pal.ink_dim,
            pal.key_shadow,
        ),
        KeyTone::Func { active, pressed } => {
            if pressed {
                (pal.func_pressed, pal.ink, pal.key_shadow)
            } else if active {
                (pal.func_active_bg, pal.green, pal.key_shadow)
            } else {
                (pal.func_bg, pal.ink_sub, pal.key_shadow)
            }
        }
        KeyTone::Primary { pressed } => (
            if pressed { pal.green_pressed } else { pal.green },
            0x00FF_FFFF,
            pal.green_pressed,
        ),
    };

    // Subtle 2px bottom keycap elevation shadow (signature iOS / WeChat Keyboard tactile feel)
    if r.h > 8 {
        let sh = Rect {
            x: r.x,
            y: r.y + 2,
            w: r.w,
            h: r.h,
        };
        fill_solid_rr(pix, pitch, w, h, sh, radius, shadow_c, shadow_c);
    }
    fill_solid_rr(pix, pitch, w, h, r, radius, fill_c, fill_c);

    if !label.is_empty() {
        let bold = matches!(tone, KeyTone::Primary { .. } | KeyTone::Func { active: true, .. });
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            (r.x + r.w / 2) as i32,
            (r.y as f32 + (r.h as f32 - px) * 0.44) as i32,
            label,
            px,
            0,
            bold,
            ink_c,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::InputEvent;

    #[test]
    fn strip_layout_renders_flowing_candidates_and_idle_voice_toolbar() {
        let (w, h) = (1080usize, 2340usize); // D14-exempt: fixture panel geometry
        let kg = Kb::geom(w, h);
        let strip_y = KeyboardMode::Web { single_line: true }.strip_y(&kg);
        let mut ime = Ime::new();

        // Idle strip exposes voice mic (left) + dismiss button (right)
        let idle = StripLayout::compute(w, strip_y, &ime);
        let vr = idle.voice_rect.expect("voice mic pill present");
        let dr = idle.dismiss_rect.expect("dismiss pill present");
        assert_eq!(idle.hit(vr.x + 20, vr.y + 20), Some(StripHit::VoiceMic));
        assert_eq!(idle.hit(dr.x + 20, dr.y + 20), Some(StripHit::DismissKb));

        // Composing multi-word sentence exposes flowing candidate pills + clear + next page
        for ch in "jintiantianqi".chars() {
            ime.feed(&InputEvent::Text(ch.to_string()));
        }
        let comp = StripLayout::compute(w, strip_y, &ime);
        assert!(comp.cand_rects.len() >= 2);
        let (idx0, r0) = comp.cand_rects[0];
        assert_eq!(idx0, 0);
        assert_eq!(comp.hit(r0.x + 16, r0.y + 16), Some(StripHit::Candidate(0)));
        let cr = comp.clear_rect.expect("clear pill present");
        assert_eq!(comp.hit(cr.x + 10, cr.y + 10), Some(StripHit::ClearIme));
    }

    #[test]
    fn dictation_controller_supports_toggle_and_delivers_text_and_errors() {
        let dir = std::env::temp_dir().join(format!("baize-dict-ctrl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let req = dir.join("dictate");
        let res = dir.join("dictated");
        let mut dc = DictationController::with_paths(req.clone(), res.clone());

        // Tap mic -> starts listening and creates dictate trigger file
        dc.on_mic_down();
        assert!(dc.is_listening());
        assert!(req.exists());
        // Quick tap release (<420ms) keeps hands-free listening active
        assert!(!dc.on_mic_up());
        assert!(dc.is_listening());

        // Second tap stops listening, removes dictate trigger, enters recognizing
        dc.on_mic_down();
        assert!(!dc.is_listening());
        assert!(dc.is_recognizing());
        assert!(!req.exists());

        // Voice daemon publishes dictated text -> poll returns text and cleans up
        std::fs::write(&res, r#"{"seq":1,"text":"你好白泽"}"#).unwrap();
        let (changed, text) = dc.poll();
        assert!(changed);
        assert_eq!(text.as_deref(), Some("你好白泽"));
        assert!(!dc.is_active());
        assert!(!res.exists());

        // Negative: voice daemon publishes error -> notice surfaces, no text committed
        std::fs::write(&res, r#"{"seq":2,"error":"没听清，请重试"}"#).unwrap();
        let (changed2, text2) = dc.poll();
        assert!(changed2);
        assert!(text2.is_none());
        assert_eq!(dc.notice_text(), Some("没听清，请重试"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
