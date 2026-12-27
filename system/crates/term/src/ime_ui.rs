//! iOS / WeChat-style 26-key mobile keyboard renderer, predictive candidate strip,
//! antialiased SDF vector icon set (`⇧`, `⌫`, `🌐`, `🎤`, `∨`, `>`, `✕`, `↑`),
//! and integrated voice dictation controller for `aginx-term`.
//!
//! Shared seamlessly by BOTH `diting` Web `<input>`/`<textarea>` surfaces (`KeyboardMode::Web`)
//! and native CLI/TUI apps (`KeyboardMode::Tui` — Claude Code, Grok, Codex, `bash`).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::gfx::{
    blend_rgb, fill_circle_aa, fill_glass_rect, fill_rect, ui_measure, ui_text, ui_text_centered,
    Rect,
};
use crate::input::{self, InputEvent};
use crate::kb::{self, Act, Kb, KeyGeom, Page};
use crate::ui_config::PhoneUiConfig;
use crate::pinyin::{self, Ime};

pub const DICTATE_FILE: &str = "/run/aginx-voice/dictate";
pub const DICTATED_FILE: &str = "/run/aginx-voice/dictated";

/// Height of the unified predictive/candidate strip seamlessly integrated at the top of the sheet.
pub const STRIP_H: usize = 122;

/// High-frequency Chinese starter words shown in the idle strip (matches iOS/WeChat Pinyin bar).
const IDLE_QUICK_ZH: [&str; 8] = ["我", "好", "你", "是", "在", "不", "有", "这"];
/// Quick starter words when switched to English mode.
const IDLE_QUICK_EN: [&str; 5] = ["I", "the", "OK", "yes", "no"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardMode {
    /// Clean iOS/WeChat mobile keyboard for Web `<input>`/`<textarea>` (no Termux extra-keys row).
    Web { single_line: bool, has_text: bool },
    /// Full developer keyboard for native TUI apps (includes `ESC/TAB/CTL/Arrows` row).
    Tui,
}

impl KeyboardMode {
    pub fn show_extra_row(self) -> bool {
        matches!(self, KeyboardMode::Tui)
    }

    /// Top Y pixel of the entire keyboard sheet (including predictive/candidate strip).
    pub fn top_y(self, kg: &KeyGeom) -> usize {
        self.strip_y(kg)
    }

    /// Total occupied height from `top_y` to the bottom of the screen.
    pub fn total_height(self, screen_h: usize, kg: &KeyGeom) -> usize {
        screen_h.saturating_sub(self.top_y(kg))
    }

    /// Top Y pixel of the predictive/candidate strip.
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

    /// Triggered when finger lands on the 🎤 button (or inline WeChat input mic).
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
            self.notice = Some((
                "语音识别超时，请重试".into(),
                Instant::now() + Duration::from_secs(3),
            ));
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
                    self.notice = Some((err.to_string(), Instant::now() + Duration::from_secs(3)));
                }
            }
        }

        (changed, None)
    }
}

/// Format active pinyin preedit for inline display inside Web `<input>`/`<textarea>`
/// (iOS WeChat convention: space-separated syllables such as `"ni hao"` / `"shu ru"`).
pub fn inline_preedit(ime: &Ime) -> String {
    if ime.is_composing() {
        ime.preedit().replace('\'', " ")
    } else {
        String::new()
    }
}

/// Interactive hit result for the unified top predictive & candidate strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StripHit {
    Candidate(usize),
    QuickWord(String),
    NextPage(usize),
    ClearIme,
    DismissKb,
}

#[derive(Debug, Clone)]
pub struct StripLayout {
    pub cand_rects: Vec<(usize, Rect)>,
    pub quick_rects: Vec<(&'static str, Rect)>,
    pub visible_count: usize,
    pub next_page_rect: Option<Rect>,
    pub clear_rect: Option<Rect>,
    pub dismiss_rect: Option<Rect>,
    pub divider_x: usize,
}

impl StripLayout {
    /// Compute top strip hit-rects.
    /// - `inline_preedit = true` (Web mode): pinyin preedit lives inside the `<input>` box
    ///   (iOS WeChat style), so the entire strip height is ONE clean single row of big candidates!
    /// - `inline_preedit = false` (TUI mode): terminal PTY has no inline composition buffer, so a
    ///   compact preedit + `✕` row sits above the candidates.
    pub fn compute(w: usize, strip_y: usize, kb: &Kb, ime: &Ime, inline_preedit: bool) -> Self {
        let sf = (w as f32 / 1080.0).clamp(0.62, 1.25); // D14-exempt: reference scale basis
        let pad = (22.0 * sf) as usize;
        let gap = (12.0 * sf) as usize;
        let right_w = (112.0 * sf).round() as usize;
        let divider_x = w.saturating_sub(right_w);

        if ime.is_composing() {
            let (clear_rect, row_y, row_h, text_px) = if inline_preedit {
                (
                    None,
                    strip_y + 12,
                    STRIP_H.saturating_sub(20),
                    50.0 * sf,
                )
            } else {
                let top_h = 36usize;
                (
                    Some(Rect {
                        x: divider_x,
                        y: strip_y + 4,
                        w: right_w,
                        h: top_h.saturating_sub(2),
                    }),
                    strip_y + top_h + 4,
                    STRIP_H.saturating_sub(top_h + 10),
                    42.0 * sf,
                )
            };

            let cands = ime.candidates();
            let start = ime.page_start().min(cands.len());
            let max_x = divider_x.saturating_sub(gap);

            let mut x = pad;
            let mut cand_rects = Vec::new();
            for (offset, cand) in cands[start..].iter().enumerate() {
                let abs_idx = start + offset;
                let tw = ui_measure(&cand.text, text_px, 0).max(40) as usize;
                let pill_w = (tw + (48.0 * sf) as usize)
                    .max((96.0 * sf) as usize)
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
            let right_rect = Rect {
                x: divider_x,
                y: row_y,
                w: right_w,
                h: row_h,
            };
            Self {
                cand_rects,
                quick_rects: Vec::new(),
                visible_count,
                next_page_rect: if has_paging { Some(right_rect) } else { None },
                clear_rect,
                dismiss_rect: if has_paging { None } else { Some(right_rect) },
                divider_x,
            }
        } else {
            // Idle predictive bar matching iOS/WeChat (`我 好 你 是 在 不 有 这 | ∨`)
            let words: &[&'static str] = if kb.pinyin_on() {
                &IDLE_QUICK_ZH
            } else {
                &IDLE_QUICK_EN
            };
            let usable_w = divider_x.saturating_sub(pad * 2);
            let n = words.len().max(1);
            let cell_w = usable_w / n;
            let row_y = strip_y + 16;
            let row_h = STRIP_H.saturating_sub(28);
            let mut quick_rects = Vec::with_capacity(words.len());
            for (i, &word) in words.iter().enumerate() {
                quick_rects.push((
                    word,
                    Rect {
                        x: pad + i * cell_w,
                        y: row_y,
                        w: cell_w,
                        h: row_h,
                    },
                ));
            }
            let dismiss_rect = Some(Rect {
                x: divider_x,
                y: strip_y + 8,
                w: right_w,
                h: STRIP_H.saturating_sub(14),
            });
            Self {
                cand_rects: Vec::new(),
                quick_rects,
                visible_count: 0,
                next_page_rect: None,
                clear_rect: None,
                dismiss_rect,
                divider_x,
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
        if let Some(r) = self.dismiss_rect
            && r.contains(x, y)
        {
            return Some(StripHit::DismissKb);
        }
        for &(abs_idx, r) in &self.cand_rects {
            if r.contains(x, y) {
                return Some(StripHit::Candidate(abs_idx));
            }
        }
        // Forgiving nearest-candidate fallback so thumb taps landing on the 10px gap
        // between two candidate pills never feel like dead touches.
        if let Some(&(abs_idx, _)) = self
            .cand_rects
            .iter()
            .filter(|&&(_, r)| y >= r.y.saturating_sub(6) && y <= r.y + r.h + 8)
            .min_by_key(|&&(_, r)| {
                let cx = r.x + r.w / 2;
                x.abs_diff(cx)
            })
            && x < self.divider_x
        {
            return Some(StripHit::Candidate(abs_idx));
        }
        for &(word, r) in &self.quick_rects {
            if r.contains(x, y) {
                return Some(StripHit::QuickWord(word.to_string()));
            }
        }
        None
    }
}

/// Outcome of a single touch-down inside the Unified System Keyboard (shared by BOTH Web & TUI).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KbTouchAction {
    /// Only internal keyboard/IME/dictation state changed (shift, page, mic, candidate paging).
    None,
    /// Commit composed/quick text and sync remaining inline preedit (for Web `<input>`).
    Commit { text: String, preedit: String },
    /// Update inline pinyin preedit without committing text (for Web `<input>`).
    Preedit(String),
    /// Pass raw key/text event directly (not consumed by Pinyin IME).
    Pass { ev: InputEvent, repeatable: bool },
    /// User tapped `∨` collapse button to dismiss the keyboard.
    Dismiss,
}

/// Unified touch-down dispatcher shared by `Mode::Desktop` (Web IME) and `Mode::TuiApp` (TUI).
/// Eliminates Web/TUI logic drift across candidate strip, bottom dock, extra-keys row,
/// Pinyin page-switch commit, and key highlight tracking.
#[allow(clippy::too_many_arguments)]
pub fn handle_keyboard_touch(
    w: usize,
    kg: &KeyGeom,
    kb: &mut Kb,
    ime: &mut Ime,
    dictation: &mut DictationController,
    mode: KeyboardMode,
    x: usize,
    y: usize,
) -> KbTouchAction {
    let is_inline = matches!(mode, KeyboardMode::Web { .. });
    let strip_y = mode.strip_y(kg);
    let keys_top = if mode.show_extra_row() {
        kg.extra_y
    } else {
        kg.panel_y
    };

    // 1. Top predictive / candidate strip (`strip_y .. keys_top`)
    if y >= strip_y && y < keys_top {
        let strip = StripLayout::compute(w, strip_y, kb, ime, is_inline);
        return match strip.hit(x, y) {
            Some(StripHit::Candidate(idx)) => {
                if let Some(text) = ime.take_candidate_at(idx) {
                    KbTouchAction::Commit {
                        text,
                        preedit: inline_preedit(ime),
                    }
                } else {
                    KbTouchAction::None
                }
            }
            Some(StripHit::QuickWord(text)) => KbTouchAction::Commit {
                text,
                preedit: String::new(),
            },
            Some(StripHit::NextPage(vis)) => {
                ime.next_page_by(vis);
                KbTouchAction::None
            }
            Some(StripHit::ClearIme) => {
                if ime.is_composing() {
                    ime.clear();
                    KbTouchAction::Preedit(String::new())
                } else {
                    KbTouchAction::None
                }
            }
            Some(StripHit::DismissKb) => {
                ime.clear();
                dictation.cancel();
                KbTouchAction::Dismiss
            }
            None => KbTouchAction::None,
        };
    }

    // 2. Bottom utility dock (`🌐` left, `🎤` right)
    if y >= kg.dock_y {
        let dock = DockLayout::compute(w, kg, dictation.is_active());
        return match dock.hit(x, y) {
            Some(DockHit::ToggleLang) => {
                kb.toggle_pinyin();
                if ime.is_composing() {
                    ime.clear();
                    KbTouchAction::Preedit(String::new())
                } else {
                    KbTouchAction::None
                }
            }
            Some(DockHit::VoiceMic) => {
                dictation.on_mic_down();
                KbTouchAction::None
            }
            None => KbTouchAction::None,
        };
    }

    // 3. Keycap area (`keys_top .. kg.dock_y`, including optional TUI extra-keys row)
    if y < keys_top {
        return KbTouchAction::None;
    }
    let py_was = kb.pinyin_on();
    let page_was = kb.page();
    let key_ev = if y >= kg.panel_y {
        kb.key_at(kg, x, y)
    } else if mode.show_extra_row() {
        kb.extra_key_at(kg, x, y)
    } else {
        None
    };

    let mut action = KbTouchAction::None;
    if let Some(ev) = key_ev {
        // Switching to 123/Sym page while composing commits top candidate first (iOS convention)
        if ime.is_composing() && kb.page() != page_was {
            let text = ime.take_candidate_at(0).unwrap_or_default();
            ime.clear();
            action = if text.is_empty() {
                KbTouchAction::Preedit(String::new())
            } else {
                KbTouchAction::Commit {
                    text,
                    preedit: String::new(),
                }
            };
        } else {
            let outcome = if py_was {
                ime.feed(&ev)
            } else {
                pinyin::Outcome::Pass
            };
            action = match outcome {
                pinyin::Outcome::Commit(text) => KbTouchAction::Commit {
                    text,
                    preedit: inline_preedit(ime),
                },
                pinyin::Outcome::Consumed => KbTouchAction::Preedit(inline_preedit(ime)),
                pinyin::Outcome::Pass => {
                    let repeatable = input::repeatable(&ev);
                    KbTouchAction::Pass { ev, repeatable }
                }
            };
        }
        if py_was != kb.pinyin_on() && ime.is_composing() {
            ime.clear();
            if matches!(action, KbTouchAction::None) {
                action = KbTouchAction::Preedit(String::new());
            }
        }
    }
    kb.press_locate(kg, x, y);
    action
}

/// Interactive hit result for the airy iOS bottom utility dock (`🌐` left, `🎤` right).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockHit {
    ToggleLang,
    VoiceMic,
}

#[derive(Debug, Clone, Copy)]
pub struct DockLayout {
    pub globe_rect: Rect,
    pub mic_rect: Rect,
    pub status_rect: Option<Rect>,
}

impl DockLayout {
    pub fn compute(w: usize, kg: &KeyGeom, dictation_active: bool) -> Self {
        let sf = (w as f32 / 1080.0).clamp(0.62, 1.25); // D14-exempt: reference scale basis
        let side_w = (220.0 * sf).round() as usize;
        let globe_rect = Rect {
            x: 0,
            y: kg.dock_y,
            w: side_w,
            h: kg.dock_h,
        };
        let mic_rect = Rect {
            x: w.saturating_sub(side_w),
            y: kg.dock_y,
            w: side_w,
            h: kg.dock_h,
        };
        let status_rect = if dictation_active {
            let sw = w.saturating_sub(side_w * 2).min((440.0 * sf) as usize);
            let sh = (64.0 * sf).round().min((kg.dock_h.saturating_sub(24)) as f32) as usize;
            Some(Rect {
                x: (w.saturating_sub(sw)) / 2,
                y: kg.dock_y + (kg.dock_h.saturating_sub(sh)) / 2,
                w: sw,
                h: sh,
            })
        } else {
            None
        };
        Self {
            globe_rect,
            mic_rect,
            status_rect,
        }
    }

    pub fn hit(&self, x: usize, y: usize) -> Option<DockHit> {
        if self.globe_rect.contains(x, y) {
            return Some(DockHit::ToggleLang);
        }
        if self.mic_rect.contains(x, y) {
            return Some(DockHit::VoiceMic);
        }
        if let Some(r) = self.status_rect
            && r.contains(x, y)
        {
            return Some(DockHit::VoiceMic);
        }
        None
    }
}

/// iOS 26 / WeChat Keyboard palette:
/// - Light mode for Web surfaces (建木/相册/文件): seamless `#E3E4E8` top-rounded sheet tucked
///   flush beneath WeChat's `#F6F6F6` composer bar, crisp pure-white `#FFFFFF` squircle keycaps,
///   whisper-subtle `#C7C9CF` drop lip, calm `#CFD1D7` Send pill turning WeChat Green `#07C160`.
/// - Dark mode for native TUI apps (Claude Code / Grok / Codex / 终端): iOS 26 dark slate `#1C1C1E`
///   sheet + `#3A3A3E` squircle keys + `#07C160` active accents.
#[derive(Clone, Copy)]
struct ImePalette {
    composer_bg: u32,
    tray_bg: u32,
    tray_top_edge: u32,
    hairline: u32,
    key_bg: u32,
    key_pressed: u32,
    key_shadow: u32,
    func_bg: u32,
    func_pressed: u32,
    func_active_bg: u32,
    send_idle_bg: u32,
    send_idle_ink: u32,
    green: u32,
    green_pressed: u32,
    ink: u32,
    ink_sub: u32,
    ink_dim: u32,
    warn: u32,
    pop_bg: u32,
    pop_border: u32,
    cand_hi_bg: u32,
}

impl ImePalette {
    fn wechat_light() -> Self {
        Self {
            composer_bg: 0x00F6_F6F6,
            tray_bg: 0x00E3_E4E8,
            tray_top_edge: 0x00EE_EFF3,
            hairline: 0x00C4_C6CC,
            key_bg: 0x00FF_FFFF,
            key_pressed: 0x00D4_D7DE,
            key_shadow: 0x00C5_C8CE,
            func_bg: 0x00FF_FFFF,
            func_pressed: 0x00D4_D7DE,
            func_active_bg: 0x00FF_FFFF,
            send_idle_bg: 0x00CE_D0D6,
            send_idle_ink: 0x008A_8D96,
            green: 0x0007_C160,
            green_pressed: 0x0006_AD56,
            ink: 0x0018_181A,
            ink_sub: 0x0026_272B,
            ink_dim: 0x0096_9AA4,
            warn: 0x00FA_5151,
            pop_bg: 0x00FF_FFFF,
            pop_border: 0x00C7_CAD1,
            cand_hi_bg: 0x00F3_F4F7,
        }
    }

    fn wechat_dark() -> Self {
        Self {
            composer_bg: 0x000A_0D12,
            tray_bg: 0x001C_1C1E,
            tray_top_edge: 0x002E_2E32,
            hairline: 0x003A_3A3E,
            key_bg: 0x003A_3A3E,
            key_pressed: 0x0056_565C,
            key_shadow: 0x000E_0E10,
            func_bg: 0x002C_2C30,
            func_pressed: 0x0046_464C,
            func_active_bg: 0x0048_484E,
            send_idle_bg: 0x002C_2C30,
            send_idle_ink: 0x0098_989E,
            green: 0x0007_C160,
            green_pressed: 0x0006_AD56,
            ink: 0x00F4_F4F8,
            ink_sub: 0x00D8_D8DE,
            ink_dim: 0x008E_8E94,
            warn: 0x00FF_453A,
            pop_bg: 0x004C_4C52,
            pop_border: 0x0066_666C,
            cand_hi_bg: 0x002B_2B2F,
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

/// Fill the unified keyboard sheet with silky iOS 26 rounded top corners (`radius` px)
/// blending into `outer_bg` (`#F6F6F6` WeChat composer bar) with a subtle 1px top highlight arc.
#[allow(clippy::too_many_arguments)]
fn fill_top_rounded_sheet(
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
fn draw_icon_shift(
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
fn draw_icon_backspace(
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
fn draw_icon_chevron_down(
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
fn draw_icon_chevron_right(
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
fn draw_icon_clear_x(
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
fn draw_icon_arrow_up(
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
fn draw_icon_globe(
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
fn draw_icon_mic(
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

#[derive(Clone, Copy, PartialEq, Eq)]
struct KbBaseKey {
    w: usize,
    h: usize,
    mode: KeyboardMode,
    page: Page,
    shift: bool,
    ctrl: bool,
    pinyin: bool,
    composing: bool,
    dict_state: u8,
}

struct KbBaseCache {
    key: KbBaseKey,
    top_y: usize,
    sheet_h: usize,
    pixels: Vec<u32>,
}

static KB_BASE_CACHE: OnceLock<Mutex<Option<KbBaseCache>>> = OnceLock::new();

#[allow(clippy::too_many_arguments)]
fn paint_strip(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    strip_y: usize,
    kb: &Kb,
    ime: &Ime,
    mode: KeyboardMode,
    pal: &ImePalette,
) {
    let sf = (w as f32 / 1080.0).clamp(0.62, 1.25); // D14-exempt: reference scale basis
    let is_inline = matches!(mode, KeyboardMode::Web { .. });
    let icon_sf = sf * 1.12;
    let strip = StripLayout::compute(w, strip_y, kb, ime, is_inline);
    let pad = (32.0 * sf) as usize;
    if ime.is_composing() {
        let cand_px = if is_inline { 50.0 * sf } else { 42.0 * sf };
        // Only show preedit micro-row inside the keyboard for TUI (Web shows preedit inline in <input>!)
        if !is_inline {
            ui_text(
                pix,
                pitch,
                w,
                h,
                font,
                pad as i32,
                (strip_y + 10) as i32,
                ime.preedit(),
                24.0 * sf,
                0,
                true,
                pal.green,
            );
            if let Some(cr) = strip.clear_rect {
                draw_icon_clear_x(
                    pix,
                    pitch,
                    w,
                    h,
                    (cr.x + cr.w / 2) as f32,
                    (cr.y + cr.h / 2) as f32,
                    sf,
                    pal.ink_dim,
                );
            }
        }

        // Borderless flowing candidates directly on the unified tray
        for &(abs_idx, r) in &strip.cand_rects {
            let Some(cand) = ime.candidates().get(abs_idx) else {
                continue;
            };
            let is_top = abs_idx == 0;
            if is_top {
                let py_pad = if is_inline { 10 } else { 4 };
                fill_solid_rr(
                    pix,
                    pitch,
                    w,
                    h,
                    Rect {
                        x: r.x,
                        y: r.y + py_pad,
                        w: r.w,
                        h: r.h.saturating_sub(py_pad * 2),
                    },
                    (18.0 * sf).round() as usize,
                    pal.cand_hi_bg,
                    pal.cand_hi_bg,
                );
            }
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                (r.x + r.w / 2) as i32,
                (r.y as f32 + (r.h as f32 - cand_px) * 0.43) as i32,
                &cand.text,
                cand_px,
                0,
                is_top,
                if is_top { pal.green } else { pal.ink },
            );
        }

        // Subtle vertical hairline + right chevron (`>` paging or `∨` collapse)
        let div_h = (54.0 * sf).round() as usize;
        let div_y = if is_inline {
            strip_y + (STRIP_H.saturating_sub(div_h)) / 2
        } else {
            strip_y + 40 + (STRIP_H.saturating_sub(40 + div_h)) / 2
        };
        fill_rect(
            pix,
            pitch,
            w,
            h,
            strip.divider_x as i32,
            div_y as i32,
            2,
            div_h as i32,
            pal.hairline,
        );
        if let Some(nr) = strip.next_page_rect {
            draw_icon_chevron_right(
                pix,
                pitch,
                w,
                h,
                (nr.x + nr.w / 2) as f32,
                (nr.y + nr.h / 2) as f32,
                icon_sf,
                pal.ink_sub,
            );
        } else if let Some(dr) = strip.dismiss_rect {
            draw_icon_chevron_down(
                pix,
                pitch,
                w,
                h,
                (dr.x + dr.w / 2) as f32,
                (dr.y + dr.h / 2) as f32 + 2.0 * sf,
                icon_sf,
                pal.ink_sub,
            );
        }
    } else {
        // Idle predictive bar: `我  好  你  是  在  不  有  这  |  ∨` (matches iOS 47px CJK height)
        let idle_px = 50.0 * sf;
        for &(word, r) in &strip.quick_rects {
            ui_text_centered(
                pix,
                pitch,
                w,
                h,
                font,
                (r.x + r.w / 2) as i32,
                (r.y as f32 + (r.h as f32 - idle_px) * 0.42) as i32,
                word,
                idle_px,
                0,
                false,
                pal.ink,
            );
        }

        // Subtle vertical hairline before `∨` collapse chevron
        let div_h = (54.0 * sf).round() as usize;
        let div_y = strip_y + (STRIP_H.saturating_sub(div_h)) / 2;
        fill_rect(
            pix,
            pitch,
            w,
            h,
            strip.divider_x as i32,
            div_y as i32,
            2,
            div_h as i32,
            pal.hairline,
        );
        if let Some(dr) = strip.dismiss_rect {
            draw_icon_chevron_down(
                pix,
                pitch,
                w,
                h,
                (dr.x + dr.w / 2) as f32,
                (dr.y + dr.h / 2) as f32 + 2.0 * sf,
                icon_sf,
                pal.ink_sub,
            );
        }
    }
}

/// Paint either ALL unpressed key rows (`only_pressed == None`, for static base caching)
/// OR ONLY the single currently pressed key (`only_pressed == Some((area, row, idx))`),
/// returning the letter key rect & label for the floating preview bubble when applicable.
#[allow(clippy::too_many_arguments)]
fn paint_key_rows(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    kg: &KeyGeom,
    kb: &Kb,
    composing: bool,
    mode: KeyboardMode,
    pal: &ImePalette,
    only_pressed: Option<(u8, u8, u8)>,
) -> Option<(Rect, String)> {
    let sf = (w as f32 / 1080.0).clamp(0.62, 1.25); // D14-exempt: reference scale basis
    let icon_sf = sf * 1.12;
    let m = kg.x_off;
    let hpad = (kg.gap / 2).clamp(4, 8);
    let vpad = (kg.cell_h * 75 / 1000).clamp(5, 10);
    let key_r = (22.0 * sf).round() as usize;
    let want = |area: u8, row: u8, idx: u8| -> Option<bool> {
        match only_pressed {
            None => Some(false),
            Some(p) if p == (area, row, idx) => Some(true),
            Some(_) => None,
        }
    };

    // 3. Optional Termux extra-keys row (TUI mode only!)
    if mode.show_extra_row() {
        let ekw = (w - 2 * m) / kb::EXTRA_KEYS.len();
        let ex_r = (16.0 * sf).round() as usize;
        for (i, kd) in kb::EXTRA_KEYS.iter().enumerate() {
            let Some(pressed) = want(kb::AREA_EXTRA, 0, i as u8) else {
                continue;
            };
            let r = Rect {
                x: m + i * ekw + hpad,
                y: kg.extra_y + 5,
                w: ekw.saturating_sub(hpad * 2),
                h: kg.extra_h.saturating_sub(10),
            };
            let active = matches!(kd.act, Act::Ctrl) && kb.ctrl_on();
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
                ex_r,
                lbl,
                if i >= 3 { 34.0 * sf } else { 26.0 * sf },
                KeyTone::Func { active, pressed },
                pal,
            );
        }
    }

    let mut pop_bubble: Option<(Rect, String)> = None;

    // 4. Rows 0-1: uniform 10-column iOS letter/number/symbol grid (Row 1 half-key indented!)
    let grids = kb.grids();
    for (row, &s) in grids.iter().enumerate() {
        let n = s.len();
        let (cw, row_pad) = kg.grid_row_metrics(n);
        for (col, ch) in s.chars().enumerate() {
            let Some(pressed) = want(kb::AREA_PANEL, row as u8, col as u8) else {
                continue;
            };
            let lbl = if kb.shift_on() && kb.page() == Page::Letters {
                ch.to_ascii_uppercase().to_string()
            } else {
                ch.to_string()
            };
            let r = Rect {
                x: m + row_pad + col * cw + hpad,
                y: kg.panel_y + row * kg.cell_h + vpad,
                w: cw.saturating_sub(hpad * 2),
                h: kg.cell_h.saturating_sub(vpad * 2),
            };
            let grid_px = if kb.page() == Page::Letters {
                62.0 * sf
            } else {
                54.0 * sf
            };
            paint_keycap(
                pix,
                pitch,
                w,
                h,
                font,
                r,
                key_r,
                &lbl,
                grid_px,
                KeyTone::Letter { pressed },
                pal,
            );
            if pressed {
                pop_bubble = Some((r, lbl));
            }
        }
    }

    // 5. Rows 2-3: weighted keys (`⇧ z..m ⌫` + `123 ， [Space 拼] 。 发送/↑`)
    let extra_inner_gap = (10.0 * sf).round() as usize;
    for (r_idx, row_defs) in [kb.row2(), kb.row3()].iter().enumerate() {
        let units: usize = row_defs.iter().map(|k| k.w).sum();
        let mut acc = 0usize;
        let last_idx = row_defs.len().saturating_sub(1);
        for (idx, kd) in row_defs.iter().enumerate() {
            let mut x0 = m + kg.span * acc / units + hpad;
            let mut kw = (kg.span * kd.w / units).saturating_sub(hpad * 2);
            acc += kd.w;
            let Some(pressed) = want(kb::AREA_PANEL, (r_idx + 2) as u8, idx as u8) else {
                continue;
            };
            if r_idx == 0 {
                if idx == 0 {
                    kw = kw.saturating_sub(extra_inner_gap);
                } else if idx == last_idx {
                    x0 += extra_inner_gap;
                    kw = kw.saturating_sub(extra_inner_gap);
                }
            }
            let r = Rect {
                x: x0,
                y: kg.panel_y + (r_idx + 2) * kg.cell_h + vpad,
                w: kw,
                h: kg.cell_h.saturating_sub(vpad * 2),
            };

            match &kd.act {
                Act::Letter(c) => {
                    let s = if kb.shift_on() && kb.page() == Page::Letters {
                        c.to_ascii_uppercase().to_string()
                    } else {
                        c.to_string()
                    };
                    if pressed {
                        pop_bubble = Some((r, s.clone()));
                    }
                    paint_keycap(
                        pix, pitch, w, h, font, r, key_r, &s, 62.0 * sf,
                        KeyTone::Letter { pressed }, pal,
                    );
                }
                Act::Shift => {
                    paint_keycap(
                        pix, pitch, w, h, font, r, key_r, "", 0.0,
                        KeyTone::Func { active: kb.shift_on(), pressed }, pal,
                    );
                    draw_icon_shift(
                        pix,
                        pitch,
                        w,
                        h,
                        (r.x + r.w / 2) as f32,
                        (r.y + r.h / 2) as f32,
                        icon_sf,
                        kb.shift_on(),
                        if kb.shift_on() { pal.green } else { pal.ink },
                    );
                }
                Act::Ev(crate::input::InputEvent::Key(crate::input::KeyEvent::Backspace)) => {
                    paint_keycap(
                        pix, pitch, w, h, font, r, key_r, "", 0.0,
                        KeyTone::Func { active: false, pressed }, pal,
                    );
                    draw_icon_backspace(
                        pix,
                        pitch,
                        w,
                        h,
                        (r.x + r.w / 2) as f32,
                        (r.y + r.h / 2) as f32,
                        icon_sf,
                        pal.ink,
                    );
                }
                Act::Space => {
                    paint_keycap(
                        pix, pitch, w, h, font, r, key_r, "", 0.0,
                        KeyTone::Space { pressed }, pal,
                    );
                    if composing {
                        let sp_px = 32.0 * sf;
                        ui_text_centered(
                            pix,
                            pitch,
                            w,
                            h,
                            font,
                            (r.x + r.w / 2) as i32,
                            (r.y as f32 + (r.h as f32 - sp_px) * 0.44) as i32,
                            "选首词",
                            sp_px,
                            0,
                            false,
                            pal.ink_dim,
                        );
                    } else if kb.pinyin_on() {
                        let tag = "拼";
                        let tag_px = 28.0 * sf;
                        let tw = ui_measure(tag, tag_px, 0).max(24) as usize;
                        ui_text(
                            pix,
                            pitch,
                            w,
                            h,
                            font,
                            r.x.saturating_add(r.w).saturating_sub(tw + (18.0 * sf) as usize) as i32,
                            r.y.saturating_add(r.h).saturating_sub((38.0 * sf) as usize) as i32,
                            tag,
                            tag_px,
                            0,
                            false,
                            pal.ink_dim,
                        );
                    } else {
                        let sp_px = 32.0 * sf;
                        ui_text_centered(
                            pix,
                            pitch,
                            w,
                            h,
                            font,
                            (r.x + r.w / 2) as i32,
                            (r.y as f32 + (r.h as f32 - sp_px) * 0.42) as i32,
                            "space",
                            sp_px,
                            0,
                            false,
                            pal.ink_dim,
                        );
                    }
                }
                Act::Comma => {
                    paint_keycap(
                        pix, pitch, w, h, font, r, key_r, "", 0.0,
                        KeyTone::Func { active: false, pressed }, pal,
                    );
                    let (lbl, ox, oy) = if kb.pinyin_on() {
                        ("，", 12.0 * sf, -8.0 * sf)
                    } else {
                        (",", 0.0, -5.0 * sf)
                    };
                    let px = 54.0 * sf;
                    ui_text_centered(
                        pix, pitch, w, h, font,
                        ((r.x + r.w / 2) as f32 + ox) as i32,
                        (r.y as f32 + (r.h as f32 - px) * 0.42 + oy) as i32,
                        lbl, px, 0, false, pal.ink,
                    );
                }
                Act::Period => {
                    paint_keycap(
                        pix, pitch, w, h, font, r, key_r, "", 0.0,
                        KeyTone::Func { active: false, pressed }, pal,
                    );
                    let (lbl, ox, oy) = if kb.pinyin_on() {
                        ("。", 12.0 * sf, -8.0 * sf)
                    } else {
                        (".", 0.0, -5.0 * sf)
                    };
                    let px = 54.0 * sf;
                    ui_text_centered(
                        pix, pitch, w, h, font,
                        ((r.x + r.w / 2) as f32 + ox) as i32,
                        (r.y as f32 + (r.h as f32 - px) * 0.42 + oy) as i32,
                        lbl, px, 0, false, pal.ink,
                    );
                }
                Act::Ev(crate::input::InputEvent::Key(crate::input::KeyEvent::Enter)) => {
                    match mode {
                        KeyboardMode::Web { single_line: true, has_text } => {
                            if composing {
                                paint_keycap(
                                    pix, pitch, w, h, font, r, key_r, "英文", 40.0 * sf,
                                    KeyTone::Primary { pressed }, pal,
                                );
                            } else if has_text {
                                paint_keycap(
                                    pix, pitch, w, h, font, r, key_r, "发送", 42.0 * sf,
                                    KeyTone::Primary { pressed }, pal,
                                );
                            } else {
                                paint_keycap(
                                    pix, pitch, w, h, font, r, key_r, "", 0.0,
                                    KeyTone::SendIdle { pressed }, pal,
                                );
                                draw_icon_arrow_up(
                                    pix,
                                    pitch,
                                    w,
                                    h,
                                    (r.x + r.w / 2) as f32,
                                    (r.y + r.h / 2) as f32,
                                    icon_sf,
                                    pal.send_idle_ink,
                                );
                            }
                        }
                        _ => {
                            let label = if composing { "英文" } else { "换行" };
                            paint_keycap(
                                pix, pitch, w, h, font, r, key_r, label, 40.0 * sf,
                                KeyTone::Primary { pressed }, pal,
                            );
                        }
                    }
                }
                Act::Text(_) => {
                    paint_keycap(
                        pix, pitch, w, h, font, r, key_r, kd.label, 52.0 * sf,
                        KeyTone::Letter { pressed }, pal,
                    );
                }
                _ => {
                    paint_keycap(
                        pix, pitch, w, h, font, r, key_r, kd.label, 46.0 * sf,
                        KeyTone::Func { active: false, pressed }, pal,
                    );
                }
            }
        }
    }

    pop_bubble
}

#[allow(clippy::too_many_arguments)]
fn paint_dock_icons(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    kg: &KeyGeom,
    pinyin_on: bool,
    dict_state: u8,
    pal: &ImePalette,
) {
    let sf = (w as f32 / 1080.0).clamp(0.62, 1.25); // D14-exempt: reference scale basis
    let icon_sf = sf * 1.12;
    let m = kg.x_off;
    let dock_cy = (kg.dock_y + kg.dock_h * 46 / 100) as f32;

    // Bottom-left: crisp vector 🌐 Globe + subtle micro language tag (`中` / `EN`)
    let globe_cx = (m + (76.0 * sf) as usize) as f32;
    draw_icon_globe(pix, pitch, w, h, globe_cx, dock_cy, icon_sf, pal.ink_sub);
    ui_text(
        pix,
        pitch,
        w,
        h,
        font,
        (globe_cx + 39.0 * sf) as i32,
        (dock_cy - 14.0 * sf) as i32,
        if pinyin_on { "中" } else { "EN" },
        26.0 * sf,
        0,
        false,
        pal.ink_dim,
    );

    // Bottom-right: crisp vector 🎤 Microphone (glows WeChat green circle when listening!)
    let mic_cx = (w.saturating_sub(m + (76.0 * sf) as usize)) as f32;
    if dict_state == 1 {
        fill_circle_aa(pix, pitch, w, h, mic_cx, dock_cy, 44.0 * sf, pal.green, 255);
        draw_icon_mic(pix, pitch, w, h, mic_cx, dock_cy, icon_sf, true, 0x00FF_FFFF);
    } else if dict_state == 2 {
        fill_circle_aa(
            pix,
            pitch,
            w,
            h,
            mic_cx,
            dock_cy,
            44.0 * sf,
            blend_rgb(pal.tray_bg, pal.green, 56),
            255,
        );
        draw_icon_mic(pix, pitch, w, h, mic_cx, dock_cy, icon_sf, true, pal.green);
    } else {
        draw_icon_mic(pix, pitch, w, h, mic_cx, dock_cy, icon_sf, false, pal.ink_sub);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_dictation_pill(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    kg: &KeyGeom,
    dictation: &DictationController,
    pal: &ImePalette,
) {
    if !dictation.is_active() && dictation.notice_text().is_none() {
        return;
    }
    let sf = (w as f32 / 1080.0).clamp(0.62, 1.25);
    let dock_cy = (kg.dock_y + kg.dock_h * 46 / 100) as f32;
    let (pill_bg, pill_border, pill_ink, label) = if dictation.is_listening() {
        (pal.green, pal.green, 0x00FF_FFFF, "正在听写 · 点此结束")
    } else if dictation.is_recognizing() {
        (pal.key_bg, pal.green, pal.green, "语音转文字中…")
    } else {
        (
            pal.key_bg,
            pal.warn,
            pal.warn,
            dictation.notice_text().unwrap_or(""),
        )
    };
    let pw = (ui_measure(label, 24.0 * sf, 0).max(160) as usize + (48.0 * sf) as usize)
        .min(w.saturating_sub((360.0 * sf) as usize));
    let ph = (58.0 * sf).round() as usize;
    let pr = Rect {
        x: (w.saturating_sub(pw)) / 2,
        y: (dock_cy as usize).saturating_sub(ph / 2),
        w: pw,
        h: ph,
    };
    fill_solid_rr(pix, pitch, w, h, pr, ph / 2, pill_bg, pill_border);
    ui_text_centered(
        pix,
        pitch,
        w,
        h,
        font,
        (pr.x + pr.w / 2) as i32,
        (pr.y as f32 + (pr.h as f32 - 24.0 * sf) * 0.44) as i32,
        label,
        24.0 * sf,
        0,
        true,
        pill_ink,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_pop_bubble(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    kr: Rect,
    label: &str,
    pal: &ImePalette,
) {
    let sf = (w as f32 / 1080.0).clamp(0.62, 1.25);
    let bw = (kr.w + (28.0 * sf) as usize).min(w.saturating_sub(16));
    let bh = (kr.h + (18.0 * sf) as usize).max(108);
    let bx = (kr.x + kr.w / 2)
        .saturating_sub(bw / 2)
        .min(w.saturating_sub(bw + 8));
    let by = kr.y.saturating_sub(bh + 10);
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
    let pr = (22.0 * sf).round() as usize;
    fill_solid_rr(pix, pitch, w, h, sh_r, pr, pal.key_shadow, pal.key_shadow);
    fill_solid_rr(pix, pitch, w, h, pop_r, pr, pal.pop_bg, pal.pop_border);
    let pop_px = 68.0 * sf;
    ui_text_centered(
        pix,
        pitch,
        w,
        h,
        font,
        (pop_r.x + pop_r.w / 2) as i32,
        (pop_r.y as f32 + (pop_r.h as f32 - pop_px) * 0.36) as i32,
        label,
        pop_px,
        0,
        true,
        pal.ink,
    );
}

/// Paint the iOS 26 / WeChat-style 26-key mobile keyboard using an offscreen static raster cache:
/// - Static base (top-rounded sheet, all unpressed keycaps, and SDF vector icons `⇧ ⌫ 🌐 🎤 ↑`)
///   is rasterized ONCE per layout state and blitted via single contiguous `copy_from_slice`.
/// - Dynamic per-keystroke work only paints the 122px candidate strip, optional dictation pill,
///   and the single currently pressed keycap + floating preview bubble (~15x faster typing frames!).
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
    let strip_y = mode.strip_y(kg);
    let sheet_h = h.saturating_sub(strip_y);
    if sheet_h == 0 || w == 0 {
        return;
    }
    let dict_state = if dictation.is_listening() {
        1
    } else if dictation.is_recognizing() {
        2
    } else {
        0
    };
    let composing = ime.is_composing();
    let key = KbBaseKey {
        w,
        h,
        mode,
        page: kb.page(),
        shift: kb.shift_on(),
        ctrl: kb.ctrl_on(),
        pinyin: kb.pinyin_on(),
        composing,
        dict_state,
    };

    // 1. Blit cached static base sheet + unpressed keycaps + SDF dock icons
    let cache_cell = KB_BASE_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = cache_cell.lock().unwrap_or_else(|e| e.into_inner());
    let need_rebuild = guard
        .as_ref()
        .is_none_or(|c| c.key != key || c.top_y != strip_y || c.sheet_h != sheet_h);
    if need_rebuild {
        let sf = (w as f32 / 1080.0).clamp(0.62, 1.25);
        let sheet_r = (36.0 * sf).round() as usize;
        let local_kg = kg.shifted_up(strip_y);
        let mut base_pix = vec![pal.tray_bg; w * sheet_h];
        fill_top_rounded_sheet(
            &mut base_pix,
            w,
            w,
            sheet_h,
            0,
            sheet_r,
            pal.tray_bg,
            pal.composer_bg,
            pal.tray_top_edge,
        );
        paint_key_rows(
            &mut base_pix,
            w,
            w,
            sheet_h,
            font,
            &local_kg,
            kb,
            composing,
            mode,
            &pal,
            None,
        );
        paint_dock_icons(
            &mut base_pix,
            w,
            w,
            sheet_h,
            font,
            &local_kg,
            kb.pinyin_on(),
            dict_state,
            &pal,
        );
        *guard = Some(KbBaseCache {
            key,
            top_y: strip_y,
            sheet_h,
            pixels: base_pix,
        });
    }
    if let Some(ref cache) = *guard {
        if pitch == w {
            let dst_off = strip_y * pitch;
            let len = cache.pixels.len().min(pix.len().saturating_sub(dst_off));
            pix[dst_off..dst_off + len].copy_from_slice(&cache.pixels[..len]);
        } else {
            for row in 0..cache.sheet_h {
                let dst_off = (strip_y + row) * pitch;
                let src_off = row * w;
                if dst_off + w <= pix.len() && src_off + w <= cache.pixels.len() {
                    pix[dst_off..dst_off + w].copy_from_slice(&cache.pixels[src_off..src_off + w]);
                }
            }
        }
    }
    drop(guard);

    // 2. Dynamic overlay: predictive/candidate strip + optional dictation pill
    paint_strip(pix, pitch, w, h, font, strip_y, kb, ime, mode, &pal);
    paint_dictation_pill(pix, pitch, w, h, font, kg, dictation, &pal);

    // 3. Dynamic overlay: ONLY the single pressed keycap + floating preview bubble (if letter)
    if let Some(pressed) = kb.pressed()
        && let Some((kr, label)) = paint_key_rows(
            pix,
            pitch,
            w,
            h,
            font,
            kg,
            kb,
            composing,
            mode,
            &pal,
            Some(pressed),
        )
    {
        paint_pop_bubble(pix, pitch, w, h, font, kr, &label, &pal);
    }
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn paint_keyboard_uncached_ref(
    pix: &mut [u32],
    pitch: usize,
    w: usize,
    h: usize,
    font: &[[u8; 8]; 128],
    kg: &KeyGeom,
    kb: &Kb,
    ime: &Ime,
    dictation: &DictationController,
    mode: KeyboardMode,
) {
    let pal = match mode {
        KeyboardMode::Web { .. } => ImePalette::wechat_light(),
        KeyboardMode::Tui => ImePalette::wechat_dark(),
    };
    let sf = (w as f32 / 1080.0).clamp(0.62, 1.25);
    let strip_y = mode.strip_y(kg);
    let sheet_r = (36.0 * sf).round() as usize;
    let dict_state = if dictation.is_listening() {
        1
    } else if dictation.is_recognizing() {
        2
    } else {
        0
    };
    let composing = ime.is_composing();
    fill_top_rounded_sheet(
        pix, pitch, w, h, strip_y, sheet_r, pal.tray_bg, pal.composer_bg, pal.tray_top_edge,
    );
    paint_key_rows(pix, pitch, w, h, font, kg, kb, composing, mode, &pal, None);
    paint_dock_icons(pix, pitch, w, h, font, kg, kb.pinyin_on(), dict_state, &pal);
    paint_strip(pix, pitch, w, h, font, strip_y, kb, ime, mode, &pal);
    paint_dictation_pill(pix, pitch, w, h, font, kg, dictation, &pal);
    if let Some(pressed) = kb.pressed()
        && let Some((kr, label)) =
            paint_key_rows(pix, pitch, w, h, font, kg, kb, composing, mode, &pal, Some(pressed))
    {
        paint_pop_bubble(pix, pitch, w, h, font, kr, &label, &pal);
    }
}

#[derive(Clone, Copy)]
enum KeyTone {
    Letter { pressed: bool },
    Space { pressed: bool },
    Func { active: bool, pressed: bool },
    SendIdle { pressed: bool },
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
                (pal.func_bg, pal.ink, pal.key_shadow)
            }
        }
        KeyTone::SendIdle { pressed } => (
            if pressed { pal.key_pressed } else { pal.send_idle_bg },
            pal.send_idle_ink,
            pal.key_shadow,
        ),
        KeyTone::Primary { pressed } => (
            if pressed { pal.green_pressed } else { pal.green },
            0x00FF_FFFF,
            pal.green_pressed,
        ),
    };

    // Subtle 2px bottom keycap elevation lip (signature iOS / WeChat Keyboard tactile feel)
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
        let is_lower = label.len() == 1 && label.as_bytes()[0].is_ascii_lowercase();
        let y_bias = if is_lower { 0.35 } else { 0.43 };
        ui_text_centered(
            pix,
            pitch,
            w,
            h,
            font,
            (r.x + r.w / 2) as i32,
            (r.y as f32 + (r.h as f32 - px) * y_bias) as i32,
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
    fn strip_and_dock_layouts_expose_wechat_predictive_bar_and_utility_dock() {
        let (w, h) = (1080usize, 2340usize); // D14-exempt: fixture panel geometry
        let kg = Kb::geom(w, h);
        let mode = KeyboardMode::Web {
            single_line: true,
            has_text: false,
        };
        let strip_y = mode.strip_y(&kg);
        let mut kb = Kb::new();
        kb.set_pinyin(true);
        let mut ime = Ime::new();

        // Idle strip exposes quick Chinese predictive words + right collapse chevron `∨`
        let idle = StripLayout::compute(w, strip_y, &kb, &ime, true);
        assert_eq!(idle.quick_rects.len(), IDLE_QUICK_ZH.len());
        let (w0, r0) = idle.quick_rects[0];
        assert_eq!(w0, "我");
        assert_eq!(
            idle.hit(r0.x + 12, r0.y + 12),
            Some(StripHit::QuickWord("我".into()))
        );
        let dr = idle.dismiss_rect.expect("collapse chevron present");
        assert_eq!(idle.hit(dr.x + 20, dr.y + 20), Some(StripHit::DismissKb));

        // Bottom utility dock exposes 🌐 Globe (left) and 🎤 Mic (right), dead center idle
        let dock_idle = DockLayout::compute(w, &kg, false);
        assert_eq!(
            dock_idle.hit(dock_idle.globe_rect.x + 60, dock_idle.globe_rect.y + 40),
            Some(DockHit::ToggleLang)
        );
        assert_eq!(
            dock_idle.hit(dock_idle.mic_rect.x + 60, dock_idle.mic_rect.y + 40),
            Some(DockHit::VoiceMic)
        );
        // Negative: center of idle dock does not trigger voice or language switch
        assert_eq!(dock_idle.hit(w / 2, kg.dock_y + 40), None);
        // Positive: center status pill during active dictation stops dictation on tap
        let dock_active = DockLayout::compute(w, &kg, true);
        assert_eq!(dock_active.hit(w / 2, kg.dock_y + kg.dock_h / 2), Some(DockHit::VoiceMic));

        // Composing in Web mode (`inline_preedit = true`): single-row candidates, NO in-strip preedit/clear
        for ch in "jintiantianqi".chars() {
            ime.feed(&InputEvent::Text(ch.to_string()));
        }
        assert_eq!(inline_preedit(&ime), "jin tian tian qi");
        let comp_web = StripLayout::compute(w, strip_y, &kb, &ime, true);
        assert!(comp_web.clear_rect.is_none(), "Web inline mode omits duplicate preedit/clear bar");
        assert!(comp_web.cand_rects.len() >= 2);
        let (idx0, cr0) = comp_web.cand_rects[0];
        assert_eq!(idx0, 0);
        assert_eq!(comp_web.hit(cr0.x + 16, cr0.y + 16), Some(StripHit::Candidate(0)));
        // Positive: tapping the small gap right after candidate 0 falls back cleanly (no dead gap)
        assert!(matches!(comp_web.hit(cr0.x + cr0.w + 4, cr0.y + 16), Some(StripHit::Candidate(_))));
        // Negative: tapping right of divider_x hits paging/dismiss, never a candidate
        assert_ne!(
            comp_web.hit(comp_web.divider_x + 20, cr0.y + 16),
            Some(StripHit::Candidate(0))
        );

        // Composing in TUI mode (`inline_preedit = false`): keeps clear button above candidates
        let comp_tui = StripLayout::compute(w, strip_y, &kb, &ime, false);
        let cr = comp_tui.clear_rect.expect("TUI mode retains clear button");
        assert_eq!(comp_tui.hit(cr.x + 10, cr.y + 10), Some(StripHit::ClearIme));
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

    #[test]
    fn cached_keyboard_matches_uncached_pixel_for_pixel_and_unified_touch_works() {
        let (w, h) = (720usize, 1400usize);
        let kg = Kb::geom(w, h);
        let font = [[0u8; 8]; 128];
        let cfg = PhoneUiConfig::load(Path::new("/nonexistent-baize-kb-test"));
        let mut kb = Kb::new();
        kb.set_pinyin(true);
        let mut ime = Ime::new();
        let mut dc = DictationController::with_paths(
            PathBuf::from("/tmp/baize-nonexistent-dictate"),
            PathBuf::from("/tmp/baize-nonexistent-dictated"),
        );

        // Positive 1: Unified touch handler composes pinyin, commits candidate, toggles lang, dismisses
        let mode = KeyboardMode::Web {
            single_line: true,
            has_text: false,
        };
        // Tap 'n' (row 2) or 'q' (row 0 col 0) -> Preedit("q")
        let qx = kg.x_off + 20;
        let qy = kg.panel_y + 20;
        assert_eq!(
            handle_keyboard_touch(w, &kg, &mut kb, &mut ime, &mut dc, mode, qx, qy),
            KbTouchAction::Preedit("q".into())
        );
        // Positive 2: Offscreen cache hit renders pixel-identical output while a letter key is pressed
        let mut pix_cached = vec![0x00F6_F6F6u32; w * h];
        let mut pix_ref = vec![0x00F6_F6F6u32; w * h];
        paint_keyboard(&mut pix_cached, w, w, h, &font, &kg, &kb, &ime, &dc, &cfg, mode);
        // Second call exercises hot cache hit path
        pix_cached.fill(0x00F6_F6F6);
        paint_keyboard(&mut pix_cached, w, w, h, &font, &kg, &kb, &ime, &dc, &cfg, mode);
        paint_keyboard_uncached_ref(&mut pix_ref, w, w, h, &font, &kg, &kb, &ime, &dc, mode);
        let max_channel_diff = |a: &[u32], b: &[u32]| -> (u32, usize) {
            let mut max_d = 0u32;
            let mut max_i = 0usize;
            for (i, (&pa, &pb)) in a.iter().zip(b.iter()).enumerate() {
                if pa == pb {
                    continue;
                }
                let dr = ((pa >> 16) & 0xFF).abs_diff((pb >> 16) & 0xFF);
                let dg = ((pa >> 8) & 0xFF).abs_diff((pb >> 8) & 0xFF);
                let db = (pa & 0xFF).abs_diff(pb & 0xFF);
                let d = dr.max(dg).max(db);
                if d > max_d {
                    max_d = d;
                    max_i = i;
                }
            }
            (max_d, max_i)
        };
        // Allow at most 1 LSB (f32 translation rounding on SDF anti-aliasing edges)
        let (md_web, mi_web) = max_channel_diff(&pix_cached, &pix_ref);
        assert!(
            md_web <= 1,
            "Web cached mismatch at x={}, y={}: cached={:#010x} ref={:#010x} (diff={})",
            mi_web % w,
            mi_web / w,
            pix_cached[mi_web],
            pix_ref[mi_web],
            md_web
        );

        // Positive 3: TUI mode also matches reference within 1 LSB
        let mut pix_tui_c = vec![0u32; w * h];
        let mut pix_tui_r = vec![0u32; w * h];
        paint_keyboard(&mut pix_tui_c, w, w, h, &font, &kg, &kb, &ime, &dc, &cfg, KeyboardMode::Tui);
        paint_keyboard_uncached_ref(&mut pix_tui_r, w, w, h, &font, &kg, &kb, &ime, &dc, KeyboardMode::Tui);
        let (md_tui, mi_tui) = max_channel_diff(&pix_tui_c, &pix_tui_r);
        assert!(
            md_tui <= 1,
            "TUI cached mismatch at x={}, y={}: cached={:#010x} ref={:#010x} (diff={})",
            mi_tui % w,
            mi_tui / w,
            pix_tui_c[mi_tui],
            pix_tui_r[mi_tui],
            md_tui
        );

        // Positive 4: Dismiss chevron clears IME and returns KbTouchAction::Dismiss
        let strip = StripLayout::compute(w, mode.strip_y(&kg), &kb, &ime, true);
        if let Some(dr) = strip.dismiss_rect {
            assert_eq!(
                handle_keyboard_touch(w, &kg, &mut kb, &mut ime, &mut dc, mode, dr.x + 10, dr.y + 10),
                KbTouchAction::Dismiss
            );
            assert!(!ime.is_composing());
        }
        // Negative: touch above keyboard sheet returns None without mutating state
        assert_eq!(
            handle_keyboard_touch(w, &kg, &mut kb, &mut ime, &mut dc, mode, 100, 10),
            KbTouchAction::None
        );
    }
}
