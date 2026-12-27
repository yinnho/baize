//! `aginx-term` — L3 Phone Shell DRM host for `baize`.
//!
//! Three explicit modes (zero legacy Gen-2 `Home`/`Cam`/`Photos`/`Settings`/`Install` bloat):
//! - `Mode::Desktop`: Fullscreen `diting` Web Desktop (`/home/ui/home/index.html` + sandboxed
//!   mini-apps + Unified System Keyboard on `<input>` focus) with `phone_ui` Safe Shell fallback.
//! - `Mode::TuiApp(TuiSession)`: Native ARM64-musl CLI/TUI apps (`Claude Code`, `Grok`, `Codex`,
//!   `终端`) with punch-hole-safe top bar (`< 返回` | title | `收起键盘`/`弹出键盘`), Unified
//!   System Keyboard + Pinyin IME, and auto-SOCKS5 proxy (`127.0.0.1:8800`).
//! - `Mode::Eye`: Fullscreen camera viewfinder for `aginx-voice` eye mode and Web Desktop
//!   `"扫码安装"` (`BAIZEAPP1:` / `baize://install` / `AGINXPAIR1` / `WIFI:`).
//!
//! Host visual verification:
//! - `aginx-term --ppm <out>` (renders terminal + IME + Phone Shell faces without DRM)
//! - `aginx-term --ppm-phone <out>` / `--ppm-phone-preset <zen|chat|cyber> <out>`

mod apps_host;
mod camera_host;
mod cjk;
mod diting_host;
mod drm;
mod font;
mod ime_ui;
mod input;
mod jianmu_host;
mod kb;
mod launch;
mod media_host;
mod media_player;
mod phone_ui;
mod pinyin;
mod pty;
mod recorder;
mod term;

use drm::Drm;
use ime_ui::{
    inline_preedit, DictationController, DockHit, DockLayout, KeyboardMode, StripHit, StripLayout,
};
use input::InputEvent;
use kb::{Kb, KeyReader, Touch, TouchReader, KEY_POWER};
use pty::{
    child_exited, dispatch_diting_ime_event, inject_child, spawn_shell, spawn_shell_in,
    terminate_child_async, tui_toolbar_height, tui_toolbar_hit, TuiToolbarBtn,
};
use recorder::ScreenRecorder;
use std::io::Write as _;
use std::os::unix::io::AsRawFd;
use std::time::{Duration, Instant};
use term::Term;

const BG: u32 = 0x0000_0000;
const GREEN: u32 = 0x0034_D399;
const WHITE: u32 = 0x00F5_F7FA;
const ROW_GAP: usize = 8;

#[derive(Clone, Copy)]
struct CellGeom {
    cell_w: usize,
    cell_h: usize,
    stride: usize,
    x_off: usize,
}

fn term_cell_geom(w: usize, scale: usize) -> CellGeom {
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

#[inline]
fn blend_rgb(fg: u32, bg: u32, alpha: u32) -> u32 {
    let a = alpha.min(255) as i32;
    let mix = |shift: u32| -> u32 {
        let f = ((fg >> shift) & 0xFF) as i32;
        let b = ((bg >> shift) & 0xFF) as i32;
        (b + (((f - b) * a + 128) >> 8)).clamp(0, 255) as u32
    };
    (mix(16) << 16) | (mix(8) << 8) | mix(0)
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
        '░' => { fill_rect(pix, pitch, w, h, x, y, cw, st, blend_rgb(fg, bg, 64)); true }
        '▒' => { fill_rect(pix, pitch, w, h, x, y, cw, st, blend_rgb(fg, bg, 128)); true }
        '▓' => { fill_rect(pix, pitch, w, h, x, y, cw, st, blend_rgb(fg, bg, 192)); true }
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

// Power management: short press toggles blank; hold >= 1.2s shuts down; 60s idle blanks non-Desktop modes.
const POWER_HOLD: Duration = Duration::from_millis(1200);
const IDLE_BLANK: Duration = Duration::from_secs(60);

// Voice & viewfinder runtime paths
const VOICE_FACE: &str = "/run/aginx-voice/face";
const VOICE_EYE: &str = "/run/aginx-voice/eye.jpg";
const VOICE_EYE_RAW: &str = "/run/aginx-voice/eye.raw";
const VOICE_EYE_CLOSE: &str = "/run/aginx-voice/eye_close";
const VOICE_HOLD: &str = "/run/aginx-voice/hold";
const BOOT_STATE_PATH: &str = "/run/boot.state";
const SLIDE_CANCEL_PX: isize = 24;

// QR scan-to-install / pair-code viewfinder constants
const TEYE_VIEW_SECS: u64 = 30;
const TEYE_RETRIES: u8 = 3;
const TEYE_STUCK_SECS: u64 = 5;
const TEYE_QR_EVERY: Duration = Duration::from_millis(400);
const PAIR_JOB_BUDGET: Duration = Duration::from_secs(300);

// ---------------- 2D primitives ----------------

fn fill_rect(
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
    for j in 0..rh as usize {
        let row = (y as usize + j) * pitch + x as usize;
        for i in 0..rw as usize {
            pix[row + i] = c;
        }
    }
}

fn glyph(font: &[[u8; 8]; 128], ch: char) -> [u8; 8] {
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

fn draw_text(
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
                for r in 0..8 {
                    for col in 0..5 {
                        if g[r] & (0x10 >> col) != 0 {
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
        for r in 0..8 {
            for col in 0..5 {
                if g[r] & (0x10 >> col) != 0 {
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

fn text_w(s: &str, scale: usize) -> usize {
    s.chars()
        .map(|ch| if cjk::char_width(ch) == 2 { 12 } else { 6 })
        .sum::<usize>()
        * scale
}

fn draw_centered(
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

// ---------------- clock & status helpers ----------------

pub(crate) struct Clock {
    pub(crate) time: String,
    pub(crate) date: String,
}

fn clock_from_parts(hour: u32, minute: u32, month: u32, day: u32, wday: u32) -> Clock {
    const WD: [&str; 7] = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
    Clock {
        time: format!("{hour}:{minute:02}"),
        date: format!("{month}月{day}日 {}", WD[(wday as usize) % 7]),
    }
}

pub(crate) fn read_clock(tz: &str) -> Clock {
    let out = std::process::Command::new("date")
        .args(["+%H %M %m %d %w"])
        .env("TZ", tz)
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok());
    if let Some(s) = out {
        let mut it = s.split_whitespace();
        if let (Some(h), Some(mi), Some(mo), Some(d), Some(w)) =
            (it.next(), it.next(), it.next(), it.next(), it.next())
        {
            if let (Ok(h), Ok(mi), Ok(mo), Ok(d), Ok(w)) =
                (h.parse(), mi.parse(), mo.parse(), d.parse(), w.parse())
            {
                return clock_from_parts(h, mi, mo, d, w);
            }
        }
    }
    Clock {
        time: "--:--".into(),
        date: String::new(),
    }
}

fn boot_state_has_internet() -> bool {
    std::fs::read_to_string(BOOT_STATE_PATH)
        .map(|s| s.lines().any(|l| l.trim_start().starts_with("internet ok")))
        .unwrap_or(false)
}

fn talk_hold_set() {
    let _ = std::fs::create_dir_all("/run/aginx-voice");
    let _ = std::fs::write(VOICE_HOLD, "");
}

fn talk_hold_clear() {
    let _ = std::fs::remove_file(VOICE_HOLD);
}

// ---------------- explicit 3-mode state machine ----------------

struct TuiSession {
    child: pty::Child,
    title: String,
    return_to_home: bool,
    toolbar_touch: bool,
}

enum Mode {
    Desktop,
    TuiApp(TuiSession),
    Eye,
    VideoPlayer(Box<media_player::VideoSession>),
}

// ---------------- voice face & raw 565 viewfinder ----------------

#[derive(serde::Deserialize, Default)]
struct FaceDoc {
    #[serde(default)]
    eye: bool,
}

#[derive(Default)]
struct VoiceView {
    doc: FaceDoc,
    mtime: Option<std::time::SystemTime>,
    alive: bool,
    eye_mtime: Option<std::time::SystemTime>,
    raw_mtime: Option<std::time::SystemTime>,
    eye_open: Option<std::time::SystemTime>,
    eye_img: Option<aginx_img::Bitmap>,
    raw_dirty: bool,
    raw_buf: Vec<u8>,
}

impl VoiceView {
    fn poll(&mut self) -> bool {
        let mtime = std::fs::metadata(VOICE_FACE)
            .and_then(|m| m.modified())
            .ok();
        if mtime == self.mtime {
            return false;
        }
        self.mtime = mtime;
        match mtime {
            Some(_) => {
                if let Ok(s) = std::fs::read_to_string(VOICE_FACE) {
                    if let Ok(d) = serde_json::from_str::<FaceDoc>(&s) {
                        self.doc = d;
                        self.alive = true;
                        return true;
                    }
                }
                false
            }
            None => {
                self.alive = false;
                true
            }
        }
    }

    fn poll_eye(&mut self, max_w: u32, max_h: u32, term_owns: bool) -> bool {
        if !self.doc.eye && !term_owns {
            self.eye_mtime = None;
            self.raw_mtime = None;
            self.raw_dirty = false;
            if self.eye_open.take().is_some() {
                return true;
            }
            return self.eye_img.take().is_some();
        }
        if self.eye_open.is_none() {
            self.eye_open = Some(std::time::SystemTime::now());
        }
        let opened = self.eye_open;
        let mtime = std::fs::metadata(VOICE_EYE_RAW)
            .and_then(|m| m.modified())
            .ok();
        if let Some(t) = mtime {
            if Some(t) != self.raw_mtime && t > opened.unwrap_or(t) {
                self.raw_mtime = Some(t);
                self.raw_dirty = true;
                return true;
            }
            return false;
        }
        let mtime = std::fs::metadata(VOICE_EYE)
            .and_then(|m| m.modified())
            .ok();
        if mtime.is_none() || mtime == self.eye_mtime || mtime <= opened {
            return false;
        }
        self.eye_mtime = mtime;
        if let Ok(bytes) = std::fs::read(VOICE_EYE) {
            if let Some(b) = aginx_img::decode_scaled(&bytes, max_w, max_h) {
                self.eye_img = Some(b);
                return true;
            }
        }
        false
    }

    fn blit_eye_raw(&mut self, pix: &mut [u32], pitch: usize, dw: usize, dh: usize) -> bool {
        if !self.raw_dirty {
            return false;
        }
        self.raw_dirty = false;
        self.raw_buf.clear();
        let ok = std::fs::File::open(VOICE_EYE_RAW)
            .and_then(|mut f| std::io::Read::read_to_end(&mut f, &mut self.raw_buf));
        if ok.is_err() {
            return false;
        }
        let bytes = &self.raw_buf;
        if bytes.len() < 12 {
            return false;
        }
        let rd = |r: std::ops::Range<usize>| -> [u8; 4] { bytes[r].try_into().unwrap() };
        if u32::from_le_bytes(rd(0..4)) != 0x3157_4752 {
            return false;
        }
        let sw = u32::from_le_bytes(rd(4..8)) as usize;
        let sh = u32::from_le_bytes(rd(8..12)) as usize;
        if sw == 0 || sh == 0 || bytes.len() < 12 + sw * sh * 2 || dw == 0 || dh == 0 {
            return false;
        }
        upscale565(pix, pitch, 0, 0, dw, dh, bytes, sw, sh);
        true
    }
}

fn lut565() -> &'static [u32; 65536] {
    static LUT: std::sync::OnceLock<Box<[u32; 65536]>> = std::sync::OnceLock::new();
    LUT.get_or_init(|| {
        let v: Vec<u32> = (0..=u16::MAX)
            .map(|p5| {
                let r = ((p5 >> 11) & 0x1f) as u32;
                let g = ((p5 >> 5) & 0x3f) as u32;
                let b = (p5 & 0x1f) as u32;
                (((r << 3) | (r >> 2)) << 16)
                    | (((g << 2) | (g >> 4)) << 8)
                    | ((b << 3) | (b >> 2))
            })
            .collect();
        match v.into_boxed_slice().try_into() {
            Ok(b) => b,
            Err(_) => unreachable!("65536 entries"),
        }
    })
}

fn upscale565(
    pix: &mut [u32],
    pitch: usize,
    ox: usize,
    oy: usize,
    dw: usize,
    dh: usize,
    src: &[u8],
    sw: usize,
    sh: usize,
) {
    let lut = lut565();
    let mut x0 = vec![0usize; dw];
    let mut x1 = vec![0usize; dw];
    let mut wx = vec![0u32; dw];
    for i in 0..dw {
        let fx = (i as f64 + 0.5) * sw as f64 / dw as f64 - 0.5;
        if fx <= 0.0 {
            continue;
        }
        let f = fx.floor();
        let c = (f as usize).min(sw - 1);
        x0[i] = c;
        x1[i] = (c + 1).min(sw - 1);
        wx[i] = (((fx - f) * 256.0) as u32).min(256);
    }
    for j in 0..dh {
        let fy = (j as f64 + 0.5) * sh as f64 / dh as f64 - 0.5;
        let (y0, y1, wy) = if fy <= 0.0 {
            (0usize, 0usize, 0u32)
        } else {
            let f = fy.floor();
            let r = (f as usize).min(sh - 1);
            (r, (r + 1).min(sh - 1), (((fy - f) * 256.0) as u32).min(256))
        };
        let r0 = 12 + y0 * sw * 2;
        let r1 = 12 + y1 * sw * 2;
        let dst = (j + oy) * pitch + ox;
        let mut i = 0;
        #[cfg(target_arch = "aarch64")]
        unsafe {
            use core::arch::aarch64::{
                uint32x4_t, vaddq_u32, vandq_u32, vdupq_n_u32, vld1q_u32, vmulq_u32, vorrq_u32,
                vshlq_n_u32, vshrq_n_u32, vst1q_u32,
            };
            let mask_rb = vdupq_n_u32(0x00FF_00FF);
            let mask_g = vdupq_n_u32(0x00FF_0000);
            let bias = vdupq_n_u32(0x0020_0020);
            while i + 4 <= dw {
                let mut q00 = [0u32; 4];
                let mut q01 = [0u32; 4];
                let mut q10 = [0u32; 4];
                let mut q11 = [0u32; 4];
                let mut wa = [0u32; 4];
                let mut wb = [0u32; 4];
                let mut wc = [0u32; 4];
                let mut wd = [0u32; 4];
                for k in 0..4 {
                    let c = i + k;
                    let t0 = x0[c] * 2;
                    let t1 = x1[c] * 2;
                    let s = |o: usize| lut[u16::from_le_bytes([src[o], src[o + 1]]) as usize];
                    q00[k] = s(r0 + t0);
                    q01[k] = s(r0 + t1);
                    q10[k] = s(r1 + t0);
                    q11[k] = s(r1 + t1);
                    let w = wx[c];
                    let iw = 256 - w;
                    wa[k] = (iw * (256 - wy)) >> 10;
                    wb[k] = (w * (256 - wy)) >> 10;
                    wc[k] = (iw * wy) >> 10;
                    wd[k] = (w * wy) >> 10;
                }
                let v00 = vld1q_u32(q00.as_ptr());
                let v01 = vld1q_u32(q01.as_ptr());
                let v10 = vld1q_u32(q10.as_ptr());
                let v11 = vld1q_u32(q11.as_ptr());
                let vwa = vld1q_u32(wa.as_ptr());
                let vwb = vld1q_u32(wb.as_ptr());
                let vwc = vld1q_u32(wc.as_ptr());
                let vwd = vld1q_u32(wd.as_ptr());
                let mix = |a: uint32x4_t, b: uint32x4_t, c: uint32x4_t, d: uint32x4_t| {
                    vshrq_n_u32(
                        vaddq_u32(
                            vaddq_u32(vmulq_u32(a, vwa), vmulq_u32(b, vwb)),
                            vaddq_u32(vaddq_u32(vmulq_u32(c, vwc), vmulq_u32(d, vwd)), bias),
                        ),
                        6,
                    )
                };
                let lo = |v: uint32x4_t| vandq_u32(v, mask_rb);
                let hi = |v: uint32x4_t| vandq_u32(vshlq_n_u32(v, 8), mask_g);
                let rb = mix(lo(v00), lo(v01), lo(v10), lo(v11));
                let gb = mix(hi(v00), hi(v01), hi(v10), hi(v11));
                let quad = vorrq_u32(
                    vandq_u32(rb, mask_rb),
                    vandq_u32(vshrq_n_u32(gb, 8), vdupq_n_u32(0x0000_FF00)),
                );
                vst1q_u32(pix[dst + i..].as_mut_ptr(), quad);
                i += 4;
            }
        }
        while i < dw {
            let s = |o: usize| lut[u16::from_le_bytes([src[o], src[o + 1]]) as usize];
            pix[dst + i] = bilerp888(
                s(r0 + x0[i] * 2),
                s(r0 + x1[i] * 2),
                s(r1 + x0[i] * 2),
                s(r1 + x1[i] * 2),
                wx[i],
                wy,
            );
            i += 1;
        }
    }
}

#[inline]
fn bilerp888(p00: u32, p01: u32, p10: u32, p11: u32, wx: u32, wy: u32) -> u32 {
    let iw = 256 - wx;
    let jw = 256 - wy;
    let wa = (iw * jw) >> 10;
    let wb = (wx * jw) >> 10;
    let wc = (iw * wy) >> 10;
    let wd = (wx * wy) >> 10;
    let mix = |a: u32, b: u32, c: u32, d: u32| {
        ((a & 0x00FF_00FF) * wa
            + (b & 0x00FF_00FF) * wb
            + (c & 0x00FF_00FF) * wc
            + (d & 0x00FF_00FF) * wd
            + 0x0020_0020)
            >> 6
    };
    let mixh = |a: u32, b: u32, c: u32, d: u32| {
        (((a << 8) & 0x00FF_0000) * wa
            + ((b << 8) & 0x00FF_0000) * wb
            + ((c << 8) & 0x00FF_0000) * wc
            + ((d << 8) & 0x00FF_0000) * wd
            + 0x0020_0020)
            >> 6
    };
    let rb = mix(p00, p01, p10, p11);
    let gb = mixh(p00, p01, p10, p11);
    (rb & 0x00FF_00FF) | ((gb >> 8) & 0x0000_FF00)
}

// ---------------- QR scan-to-install / pair viewfinder ----------------

fn pick_pair_payload(payloads: &[String]) -> Option<String> {
    payloads.iter().find_map(|p| {
        let t = p.trim();
        (aginx_qr::parse_pair_payload(t).is_some() || aginx_qr::parse_wifi_payload(t).is_some())
            .then(|| t.to_string())
    })
}

struct TermEye {
    child: std::process::Child,
    since: Instant,
    mtime: Option<std::time::SystemTime>,
    mtime_seen: Instant,
    last_qr: Instant,
    retries: u8,
    dec: Option<std::process::Child>,
}

enum TermEyeExit {
    Hit(Vec<String>),
    GiveUp(&'static str),
}

fn term_cam_spawn() -> Result<std::process::Child, String> {
    let _ = std::fs::create_dir_all("/run/aginx-voice");
    let p = hwd::load_or_exit();
    let aspect = format!("{}:{}", p.panel.width, p.panel.height);
    let mut cmd = std::process::Command::new("/usr/bin/aginx-cam-shot");
    cmd.args(["--stream", "--rear", "--forever", "--aec", "--jpeg"])
        .arg("--jpeg-every-ms")
        .arg("500")
        .args(&p.quirks.eye_stream_args)
        .arg("--aspect")
        .arg(&aspect)
        .arg("--jpeg-out")
        .arg(VOICE_EYE)
        .arg("--raw-out")
        .arg(VOICE_EYE_RAW);
    let log = std::fs::File::create("/run/aginx-voice/cam.log").ok();
    cmd.stdout(
        log.as_ref()
            .and_then(|f| f.try_clone().ok())
            .map_or_else(std::process::Stdio::null, std::process::Stdio::from),
    );
    cmd.stderr(log.map_or_else(std::process::Stdio::null, std::process::Stdio::from));
    cmd.spawn().map_err(|e| format!("cam-shot spawn: {e}"))
}

fn term_eye_spawn() -> Result<TermEye, String> {
    Ok(TermEye {
        child: term_cam_spawn()?,
        since: Instant::now(),
        mtime: None,
        mtime_seen: Instant::now(),
        last_qr: Instant::now(),
        retries: 0,
        dec: None,
    })
}

fn term_eye_halt(child: &mut std::process::Child) {
    let pid = child.id() as i32;
    if unsafe { libc::kill(pid, libc::SIGTERM) } == 0 {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                Err(_) => break,
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn term_eye_stop(te: &mut Option<TermEye>) {
    if let Some(mut ev) = te.take() {
        if let Some(mut d) = ev.dec.take() {
            let _ = d.kill();
            let _ = d.wait();
        }
        term_eye_halt(&mut ev.child);
    }
}

fn term_eye_respawn(te: &mut TermEye) -> Result<(), String> {
    term_eye_halt(&mut te.child);
    te.retries += 1;
    te.mtime = None;
    te.mtime_seen = Instant::now();
    te.last_qr = Instant::now();
    te.child = term_cam_spawn()?;
    Ok(())
}

struct PairJob {
    child: std::process::Child,
    since: Instant,
}

fn spawn_pair_apply(payload: &str) -> Option<PairJob> {
    let mut child = match std::process::Command::new("/var/bin/aginx-pair")
        .arg("apply")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("aginx-term: aginx-pair spawn: {e}");
            return None;
        }
    };
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(format!("{payload}\n").as_bytes());
    }
    Some(PairJob {
        child,
        since: Instant::now(),
    })
}

// ---------------- render ----------------

struct Render<'a> {
    font: &'a [[u8; 8]; 128],
    w: usize,
    h: usize,
    pitch: usize,
}

impl<'a> Render<'a> {
    fn eye(&self, pix: &mut [u32], v: &VoiceView, g: &launch::Geom) {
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

    fn eye_badge(&self, pix: &mut [u32], cfg: &phone_ui::PhoneUiConfig, label: &str) {
        let (w, h) = (self.w, self.h);
        let pal = cfg.palette();
        let sf = (w as f32 / 1080.0).clamp(0.62, 1.25); // D14-exempt: reference scale basis
        let pill_w = (w * 64 / 100).clamp(360, 720);
        let pill_h = (84.0 * sf).round() as usize;
        let rect = phone_ui::Rect {
            x: (w.saturating_sub(pill_w)) / 2,
            y: h.saturating_sub(pill_h + (120.0 * sf) as usize),
            w: pill_w,
            h: pill_h,
        };
        phone_ui::fill_glass_rect(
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
        phone_ui::ui_text_centered(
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

    fn tui_toolbar(
        &self,
        pix: &mut [u32],
        strip_h: usize,
        title: &str,
        kb_visible: bool,
        _cfg: &phone_ui::PhoneUiConfig,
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

        let kb_rect = phone_ui::Rect {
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
        phone_ui::fill_glass_rect(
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
        phone_ui::ui_text_centered(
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
        phone_ui::ui_text_centered(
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

        let _ = diting_host::draw_mini_capsule(pix, self.pitch, w, h, strip_h, sf, true);
    }

    fn terminal(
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
                    fg = blend_rgb(fg, bg, 145);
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

// ---------------- CPU affinity & inotify watch ----------------

#[cfg(target_os = "linux")]
fn set_eye_affinity(on: bool) {
    let a = &hwd::load_or_exit().affinity;
    let cores: Vec<u32> = if on {
        a.ui_cores.clone()
    } else {
        let mut all = a.ui_cores.clone();
        all.extend_from_slice(&a.big_cores);
        all.extend_from_slice(&a.cam_cores);
        all.sort_unstable();
        all.dedup();
        all
    };
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        for &c in &cores {
            libc::CPU_SET(c as usize, &mut set);
        }
        libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &set);
    }
}
#[cfg(not(target_os = "linux"))]
fn set_eye_affinity(_on: bool) {}

#[cfg(target_os = "linux")]
fn ino_init() -> (libc::c_int, libc::c_int) {
    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if fd < 0 {
        return (-1, -1);
    }
    (fd, ino_rearm(fd))
}

#[cfg(target_os = "linux")]
fn ino_rearm(fd: libc::c_int) -> libc::c_int {
    if fd < 0 {
        return -1;
    }
    unsafe {
        libc::inotify_add_watch(
            fd,
            b"/run/aginx-voice\0".as_ptr() as *const _,
            libc::IN_MOVED_TO,
        )
    }
}

#[cfg(target_os = "linux")]
fn ino_drain(fd: libc::c_int) {
    let mut buf = [0u8; 1024];
    loop {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut _, buf.len()) };
        if n <= 0 {
            break;
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn ino_init() -> (libc::c_int, libc::c_int) {
    (-1, -1)
}
#[cfg(not(target_os = "linux"))]
fn ino_rearm(_fd: libc::c_int) -> libc::c_int {
    -1
}
#[cfg(not(target_os = "linux"))]
fn ino_drain(_fd: libc::c_int) {}

// ---------------- host PPM dumps & power off ----------------

fn ppm_dump(path: &str, pix: &[u32], w: usize, h: usize, pitch: usize) -> std::io::Result<()> {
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

fn power_off(d: &mut Drm, font: &[[u8; 8]; 128], canvas: &mut [u32], blanked: bool) {
    let (w, h, pitch) = (d.width as usize, d.height as usize, d.pitch_px());
    fill_rect(canvas, pitch, w, h, 0, 0, w as i32, h as i32, BG);
    draw_centered(canvas, pitch, w, h, font, (h as i32 - 8 * 5) / 2, "POWERING OFF", 5, GREEN);
    d.back_buf().copy_from_slice(canvas);
    if blanked {
        d.dpms(true);
    } else {
        d.present();
    }
    let _ = std::process::Command::new(launch::BIN_AGINX_REBOOT)
        .arg("poweroff")
        .spawn();
    std::process::exit(0);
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

fn host_ppm(out: &str) {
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

fn host_ppm_phone(out: &str, mode_arg: &str) {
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

/// Release headless `aginx-panel-off --hold` or any stray DRM holder before `Drm::wait_up()`.
fn release_panel_off_holder() {
    for stale in ["/run/diting/show.html", "/run/aginxbrowser/show.html"] {
        if std::path::Path::new(stale).exists() {
            let _ = std::fs::remove_file(stale);
        }
    }

    let my_pid = std::process::id();
    let mut victims: Vec<(i32, String)> = Vec::new();
    let mut diting_pids: Vec<i32> = Vec::new();
    if let Ok(rd) = std::fs::read_dir("/proc") {
        for entry in rd.flatten() {
            let name = entry.file_name();
            let Some(pid) = name.to_str().and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            if pid == my_pid {
                continue;
            }
            let p = entry.path();
            let comm = std::fs::read_to_string(p.join("comm")).unwrap_or_default();
            let cmdline = std::fs::read(p.join("cmdline")).unwrap_or_default();
            let cmd_str = String::from_utf8_lossy(&cmdline);
            if comm.trim() == "aginx-panel-off" || cmd_str.contains("aginx-panel-off") {
                victims.push((pid as i32, "aginx-panel-off".into()));
            } else if comm.trim() == "diting" && proc_holds_drm_card(&p) {
                diting_pids.push(pid as i32);
            }
        }
    }

    if !diting_pids.is_empty() {
        for _ in 0..8 {
            if !diting_pids
                .iter()
                .any(|&pid| proc_holds_drm_card(std::path::Path::new(&format!("/proc/{pid}"))))
            {
                diting_pids.clear();
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        for pid in diting_pids {
            victims.push((pid, "diting(drm-hijack)".into()));
        }
    }

    if victims.is_empty() {
        return;
    }
    for (pid, label) in &victims {
        eprintln!("aginx-term: releasing DRM holder {label} (pid {pid})");
        unsafe {
            libc::kill(*pid, libc::SIGTERM);
        }
    }
    for _ in 0..16 {
        let still_holding = victims.iter().any(|(pid, _)| {
            let p = std::path::PathBuf::from(format!("/proc/{pid}"));
            p.exists() && proc_holds_drm_card(&p)
        });
        if !still_holding {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn proc_holds_drm_card(proc_dir: &std::path::Path) -> bool {
    let Ok(rd) = std::fs::read_dir(proc_dir.join("fd")) else {
        return false;
    };
    for entry in rd.flatten() {
        if let Ok(target) = std::fs::read_link(entry.path()) {
            if target.to_string_lossy().contains("/dev/dri/card") {
                return true;
            }
        }
    }
    false
}

// ---------------- main ----------------

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "--ppm" {
        host_ppm(args.get(2).map(String::as_str).unwrap_or("/tmp/aginx-term.ppm"));
        return;
    }
    if args.len() > 1 && (args[1] == "--ppm-phone" || args[1] == "--ppm-phone-reply") {
        let mode_arg = if args[1] == "--ppm-phone-reply" { "reply" } else { "idle" };
        host_ppm_phone(
            args.get(2)
                .map(String::as_str)
                .unwrap_or("/tmp/baize-phone-shell.ppm"),
            mode_arg,
        );
        return;
    }
    if args.len() > 2 && args[1] == "--ppm-phone-preset" {
        host_ppm_phone(
            args.get(3)
                .map(String::as_str)
                .unwrap_or("/tmp/baize-phone-preset.ppm"),
            args[2].as_str(),
        );
        return;
    }

    if !phone_ui::should_start_phone_shell(hwd::load_or_exit()) {
        eprintln!("aginx-term: headless device (shell=terminal) — exiting cleanly");
        return;
    }

    let font = font::font_init();
    release_panel_off_holder();
    let mut d = match Drm::wait_up() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("aginx-term: {e}");
            std::process::exit(1);
        }
    };
    let (w, h) = (d.width as usize, d.height as usize);
    let pitch = d.pitch_px();
    {
        let p = hwd::load_or_exit();
        if p.panel.width != d.width || p.panel.height != d.height {
            eprintln!(
                "aginx-term: panel mismatch — drm {}x{}, profile {}x{} ({})",
                d.width, d.height, p.panel.width, p.panel.height, p.device.name
            );
        }
    }

    pinyin::prewarm();
    let mut phone_shell = phone_ui::PhoneShellRuntime::new(
        phone_ui::resolve_home_dir(),
        std::path::PathBuf::from(phone_ui::DEFAULT_AGENT_SOCKET),
    );
    let mut kb = Kb::new();
    let mut ime = pinyin::Ime::with_home(&phone_shell.home_dir);
    let mut dictation = DictationController::new();
    let kg = Kb::geom(w, h);
    let lg = launch::Geom::new(w, h);

    let mut scale = 5usize;
    let tui_bar_h = tui_toolbar_height(h);
    let area_top = tui_bar_h + 12;
    let area_bottom = |vis: bool| if vis { KeyboardMode::Tui.top_y(&kg) } else { h - 24 };
    let rows_for = |vis: bool, sc: usize| {
        let cg = term_cell_geom(w, sc);
        ((area_bottom(vis).saturating_sub(area_top)) / cg.stride).max(4)
    };
    let cols_for = |sc: usize| {
        let cg = term_cell_geom(w, sc);
        (w.saturating_sub(2 * cg.x_off) / cg.cell_w).max(20)
    };
    let mut term_cols = cols_for(scale);
    let mut kb_visible = false;
    let mut tui_scroll_accum: isize = 0;
    let mut sync_wait_since: Option<Instant> = None;

    let mut term = Term::new(term_cols, rows_for(kb_visible, scale));
    let mut parser = vte::Parser::new();

    let mut voice = VoiceView::default();
    let mut mode = {
        voice.poll();
        if voice.alive && voice.doc.eye {
            Mode::Eye
        } else {
            Mode::Desktop
        }
    };
    let tz = hwd::load_or_exit().tz.clone();
    let mut clock = read_clock(&tz);
    let mut clock_at = Instant::now();
    let mut diting = diting_host::DitingHost::new(diting_host::resolve_diting_socket());
    let mut diting_last_xy: (usize, usize) = (0, 0);
    let mut diting_kb_touch = false;
    let mut web_ime_was_active = false;

    let mut eye_on_prev = voice.alive && voice.doc.eye;
    let mut eye_for_app_install = false;
    let mut eye_scan_return: Option<(String, String)> = None;
    let mut term_eye: Option<TermEye> = None;
    let mut pair_job: Option<PairJob> = None;
    let mut mode_before_eye: Option<Box<Mode>> = None;
    let mut eye_parked = false;

    let mut talk_holding = false;
    let mut voice_bar_hold = false;
    let mut eye_dismiss_swallow = false;
    let mut slide_dx: isize = 0;
    let mut slide_dy: isize = 0;

    if let Ok(prog) = std::env::var("AGINX_TERM_START") {
        let prog_str = prog.trim().to_string();
        if !prog_str.is_empty() {
            scale = launch::scale_for(&prog_str);
            term_cols = cols_for(scale);
            let nr = rows_for(kb_visible, scale);
            term = Term::new(term_cols, nr);
            match spawn_shell(term_cols as u16, nr as u16, &[prog_str.as_str()]) {
                Ok(child) => {
                    mode = Mode::TuiApp(TuiSession {
                        child,
                        title: prog_str,
                        return_to_home: false,
                        toolbar_touch: false,
                    });
                }
                Err(e) => eprintln!("aginx-term: AGINX_TERM_START spawn: {e}"),
            }
        }
    }

    let ipt = hwd::load_or_exit().input.term.clone();
    let mut touch = TouchReader::open(&ipt.touch_device, w as i32, h as i32);
    let mut pwr = KeyReader::open(&ipt.power_device);
    let mut blanked = false;
    let mut last_input = Instant::now();
    let mut power_down: Option<Instant> = None;

    let mut canvas = vec![0u32; pitch * h];
    {
        let r = Render { font: &font, w, h, pitch };
        let buf = &mut canvas[..];
        match &mode {
            Mode::Desktop => {
                // Deep ocean-midnight boot backdrop matching Home wallpaper so the legacy
                // Safe Shell never flashes before `diting` attaches its first frame (~50ms later).
                fill_rect(buf, pitch, w, h, 0, 0, w as i32, h as i32, 0x000A_2138);
            }
            Mode::Eye => r.eye(buf, &voice, &lg),
            Mode::VideoPlayer(_) => {
                fill_rect(buf, pitch, w, h, 0, 0, w as i32, h as i32, 0x0000_0000);
            }
            Mode::TuiApp(sess) => {
                let cg = term_cell_geom(w, scale);
                fill_rect(buf, pitch, w, h, 0, 0, w as i32, h as i32, term.canvas_bg());
                r.tui_toolbar(buf, tui_bar_h, &sess.title, kb_visible, &phone_shell.cfg);
                r.terminal(buf, &term, area_top, scale, true, cg);
            }
        }
        if kb_visible {
            ime_ui::paint_keyboard(
                buf,
                pitch,
                w,
                h,
                &font,
                &kg,
                &kb,
                &ime,
                &dictation,
                &phone_shell.cfg,
                KeyboardMode::Tui,
            );
        }
        d.back_buf().copy_from_slice(&canvas);
        if let Err(e) = d.initial_modeset() {
            eprintln!("aginx-term: modeset: {e}");
            std::process::exit(1);
        }
    }

    let mut last_blink = Instant::now();
    let mut blink_on = false;
    let mut last_breath = Instant::now();
    let mut breath_tick: u8 = 16;
    let mut kb_dirty = true;
    let mut held: Option<(InputEvent, Instant)> = None;
    let mut down_y = 0usize;
    let (ino_fd, mut ino_wd) = ino_init();
    let mut recorder = ScreenRecorder::new();

    loop {
        let mut redraw = false;

        // 1. Drain active TUI PTY output
        if let Mode::TuiApp(sess) = &mut mode {
            let mut buf = [0u8; 8192];
            loop {
                match std::io::Read::read(&mut sess.child.master, &mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        for &b in &buf[..n] {
                            parser.advance(&mut term, b);
                        }
                        term.jump_live();
                        redraw = true;
                        last_input = Instant::now();
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => break,
                }
            }
            if child_exited(sess.child.pid) {
                let return_home = sess.return_to_home;
                mode = Mode::Desktop;
                kb_visible = false;
                ime.clear();
                scale = 5;
                term_cols = cols_for(scale);
                term = Term::new(term_cols, rows_for(false, scale));
                parser = vte::Parser::new();
                if return_home {
                    diting.resume_home();
                }
                redraw = true;
            }
        }

        // 2. Poll input + PTY + camera inotify + diting wakeup pipe
        let mut fds = [libc::pollfd {
            fd: -1,
            events: libc::POLLIN,
            revents: 0,
        }; 6];
        let mut nfds = 0usize;
        if ino_fd >= 0 && ino_wd < 0 {
            ino_wd = ino_rearm(ino_fd);
        }
        let touch_idx = if let Some(t) = touch.as_ref() {
            let idx = nfds;
            fds[nfds].fd = t.raw_fd();
            nfds += 1;
            Some(idx)
        } else {
            None
        };
        let pwr_idx = if let Some(p) = pwr.as_ref() {
            let idx = nfds;
            fds[nfds].fd = p.raw_fd();
            nfds += 1;
            Some(idx)
        } else {
            None
        };
        let tui_idx = if let Mode::TuiApp(sess) = &mode {
            let idx = nfds;
            fds[nfds].fd = sess.child.master.as_raw_fd();
            nfds += 1;
            Some(idx)
        } else {
            None
        };
        let ino_idx = if ino_wd >= 0 && matches!(mode, Mode::Eye) {
            let idx = nfds;
            fds[nfds].fd = ino_fd;
            nfds += 1;
            Some(idx)
        } else {
            None
        };
        let wake_idx = if matches!(mode, Mode::Desktop)
            && let Some(wfd) = diting.wake_fd()
        {
            let idx = nfds;
            fds[nfds].fd = wfd;
            nfds += 1;
            Some(idx)
        } else {
            None
        };

        let mut timeout: libc::c_int = if matches!(mode, Mode::TuiApp(_)) && term.sync_output {
            10
        } else if matches!(mode, Mode::VideoPlayer(_)) {
            16
        } else if redraw {
            0
        } else if held.is_some() || power_down.is_some() {
            30
        } else if dictation.is_active() {
            50
        } else if matches!(mode, Mode::Eye) {
            if ino_wd >= 0 {
                200
            } else if voice.doc.eye || term_eye.is_some() {
                12
            } else {
                30
            }
        } else if talk_holding {
            125
        } else if matches!(mode, Mode::Desktop) {
            // `diting` surfaces wake poll() instantly via `wake_fd`; only Safe Shell needs 125ms breath ticks.
            if diting.is_active() { 500 } else { 125 }
        } else {
            400
        };
        if recorder.is_active() && timeout > 40 {
            timeout = 40;
        }

        let nready = unsafe { libc::poll(fds.as_mut_ptr(), nfds as libc::nfds_t, timeout) };
        if nready > 0 {
            if let (Some(idx), Some(t_dev)) = (touch_idx, touch.as_mut())
                && fds[idx].revents & libc::POLLIN != 0
            {
                let ev = t_dev.poll();
                    last_input = Instant::now();
                    if blanked {
                        blanked = false;
                        d.dpms(true);
                        redraw = true;
                    } else {
                        match ev {
                            Touch::Down(x, y) => {
                                down_y = y;
                                slide_dx = 0;
                                slide_dy = 0;
                                tui_scroll_accum = 0;
                                voice_bar_hold = false;
                                eye_dismiss_swallow = false;
                                match &mut mode {
                                    Mode::Desktop => {
                                        if diting.is_active() {
                                            let web_ime_on = diting.ime_active();
                                            let kb_mode = KeyboardMode::Web {
                                                single_line: diting.ime_input_type() != "textarea",
                                                has_text: diting.ime_has_text(),
                                            };
                                            let kb_top = kb_mode.top_y(&kg);
                                            if web_ime_on && y >= kb_top {
                                                diting_kb_touch = true;
                                                if y < kg.panel_y {
                                                    let strip = StripLayout::compute(
                                                        w,
                                                        kb_mode.strip_y(&kg),
                                                        &kb,
                                                        &ime,
                                                        true,
                                                    );
                                                    match strip.hit(x, y) {
                                                        Some(StripHit::Candidate(idx)) => {
                                                            if let Some(txt) =
                                                                ime.take_candidate_at(idx)
                                                            {
                                                                let rem = inline_preedit(&ime);
                                                                diting.send_ime_composition(&txt, &rem);
                                                            }
                                                        }
                                                        Some(StripHit::QuickWord(txt)) => {
                                                            diting.send_ime_composition(&txt, "");
                                                        }
                                                        Some(StripHit::NextPage(vis)) => {
                                                            ime.next_page_by(vis);
                                                        }
                                                        Some(StripHit::ClearIme) => {
                                                            if ime.is_composing() {
                                                                ime.clear();
                                                                diting.send_ime_composition("", "");
                                                            }
                                                        }
                                                        Some(StripHit::DismissKb) => {
                                                            ime.clear();
                                                            dictation.cancel();
                                                            diting.clear_ime();
                                                        }
                                                        None => {}
                                                    }
                                                } else if y >= kg.dock_y {
                                                    let dock = DockLayout::compute(
                                                        w,
                                                        &kg,
                                                        dictation.is_active(),
                                                    );
                                                    match dock.hit(x, y) {
                                                        Some(DockHit::ToggleLang) => {
                                                            kb.toggle_pinyin();
                                                            if ime.is_composing() {
                                                                ime.clear();
                                                                diting.send_ime_composition("", "");
                                                            }
                                                        }
                                                        Some(DockHit::VoiceMic) => {
                                                            dictation.on_mic_down();
                                                        }
                                                        None => {}
                                                    }
                                                } else {
                                                    let py_was = kb.pinyin_on();
                                                    let page_was = kb.page();
                                                    if let Some(key_ev) = kb.key_at(&kg, x, y) {
                                                        // Switching to 123/Sym page while composing commits top candidate first (iOS behavior)
                                                        if ime.is_composing() && kb.page() != page_was {
                                                            if let Some(txt) = ime.take_candidate_at(0) {
                                                                ime.clear();
                                                                diting.send_ime_composition(&txt, "");
                                                            } else {
                                                                ime.clear();
                                                                diting.send_ime_composition("", "");
                                                            }
                                                        } else {
                                                            match if py_was {
                                                                ime.feed(&key_ev)
                                                            } else {
                                                                pinyin::Outcome::Pass
                                                            } {
                                                                pinyin::Outcome::Commit(s) => {
                                                                    let rem = inline_preedit(&ime);
                                                                    diting.send_ime_composition(&s, &rem);
                                                                }
                                                                pinyin::Outcome::Consumed => {
                                                                    let pre = inline_preedit(&ime);
                                                                    diting.send_ime_composition("", &pre);
                                                                }
                                                                pinyin::Outcome::Pass => {
                                                                    dispatch_diting_ime_event(
                                                                        &mut diting,
                                                                        &mut ime,
                                                                        &key_ev,
                                                                    );
                                                                    if input::repeatable(&key_ev) {
                                                                        held = Some((
                                                                            key_ev,
                                                                            Instant::now()
                                                                                + Duration::from_millis(
                                                                                    400,
                                                                                ),
                                                                        ));
                                                                    }
                                                                }
                                                            }
                                                        }
                                                        if py_was != kb.pinyin_on() && ime.is_composing() {
                                                            ime.clear();
                                                            diting.send_ime_composition("", "");
                                                        }
                                                    }
                                                    kb.press_locate(&kg, x, y);
                                                }
                                                redraw = true;
                                            } else {
                                                diting_kb_touch = false;
                                                diting_last_xy = (x, y);
                                                diting.handle_touch("down", x, y, h);
                                                redraw = true;
                                            }
                                        } else if phone_shell.handle_reply_overlay_tap(x, y) {
                                            redraw = true;
                                        } else if let Some((idx, act)) = phone_shell.hit_action(x, y) {
                                            if !act.app.is_empty() {
                                                if let Err(e) = diting.open_app(
                                                    &act.app,
                                                    &act.label,
                                                    &phone_shell.home_dir,
                                                    w,
                                                    h,
                                                    &phone_shell.cfg,
                                                ) {
                                                    eprintln!("aginx-term: diting open_app failed: {e}");
                                                    phone_shell.show_notice(
                                                        "微应用合成器未就绪 (/run/diting-ui.sock)",
                                                    );
                                                }
                                            } else {
                                                phone_shell.trigger_action(Some(idx), &act);
                                            }
                                            redraw = true;
                                        } else if let Some(wact) = phone_shell.hit_widget_action(x, y) {
                                            phone_shell.trigger_action(None, &wact);
                                            redraw = true;
                                        } else if phone_shell.hit_voice_bar(x, y) {
                                            talk_holding = true;
                                            voice_bar_hold = true;
                                            talk_hold_set();
                                            phone_shell.on_voice_hold_start();
                                            redraw = true;
                                        }
                                    }
                                    Mode::TuiApp(sess) => {
                                        if y < tui_bar_h + 24 {
                                            sess.toolbar_touch = true;
                                            match tui_toolbar_hit(x, y, w, tui_bar_h) {
                                                Some(TuiToolbarBtn::Back) => {
                                                    let prev = std::mem::replace(&mut mode, Mode::Desktop);
                                                    if let Mode::TuiApp(s) = prev {
                                                        terminate_child_async(s.child);
                                                        if s.return_to_home {
                                                            diting.resume_home();
                                                        }
                                                    }
                                                    kb_visible = false;
                                                    ime.clear();
                                                    scale = 5;
                                                    term_cols = cols_for(scale);
                                                    term = Term::new(term_cols, rows_for(false, scale));
                                                    parser = vte::Parser::new();
                                                    redraw = true;
                                                }
                                                Some(TuiToolbarBtn::ToggleKb) => {
                                                    kb_visible = !kb_visible;
                                                    let nr = rows_for(kb_visible, scale);
                                                    term.resize_rows(nr);
                                                    let ws = libc::winsize {
                                                        ws_row: nr as u16,
                                                        ws_col: term_cols as u16,
                                                        ws_xpixel: 0,
                                                        ws_ypixel: 0,
                                                    };
                                                    unsafe {
                                                        libc::ioctl(
                                                            sess.child.master.as_raw_fd(),
                                                            libc::TIOCSWINSZ as _,
                                                            &ws,
                                                        );
                                                    }
                                                    fill_rect(
                                                        &mut canvas,
                                                        pitch,
                                                        w,
                                                        h,
                                                        0,
                                                        tui_bar_h as i32,
                                                        w as i32,
                                                        (h - tui_bar_h) as i32,
                                                        BG,
                                                    );
                                                    kb_dirty = true;
                                                    redraw = true;
                                                }
                                                None => {}
                                            }
                                        } else {
                                            sess.toolbar_touch = false;
                                            let kb_mode = KeyboardMode::Tui;
                                            let strip_top = kb_mode.top_y(&kg);
                                            if kb_visible && y >= strip_top && y < kg.extra_y {
                                                let strip = StripLayout::compute(w, strip_top, &kb, &ime, false);
                                                match strip.hit(x, y) {
                                                    Some(StripHit::Candidate(idx)) => {
                                                        if let Some(txt) = ime.take_candidate_at(idx)
                                                        {
                                                            inject_child(
                                                                &mut sess.child,
                                                                &mut term,
                                                                &mut parser,
                                                                &InputEvent::Text(txt),
                                                            );
                                                        }
                                                    }
                                                    Some(StripHit::QuickWord(txt)) => {
                                                        inject_child(
                                                            &mut sess.child,
                                                            &mut term,
                                                            &mut parser,
                                                            &InputEvent::Text(txt),
                                                        );
                                                    }
                                                    Some(StripHit::NextPage(vis)) => {
                                                        ime.next_page_by(vis);
                                                    }
                                                    Some(StripHit::ClearIme) => {
                                                        ime.clear();
                                                    }
                                                    Some(StripHit::DismissKb) => {
                                                        kb_visible = false;
                                                        ime.clear();
                                                        dictation.cancel();
                                                        let nr = rows_for(false, scale);
                                                        term.resize_rows(nr);
                                                        let ws = libc::winsize {
                                                            ws_row: nr as u16,
                                                            ws_col: term_cols as u16,
                                                            ws_xpixel: 0,
                                                            ws_ypixel: 0,
                                                        };
                                                        unsafe {
                                                            libc::ioctl(
                                                                sess.child.master.as_raw_fd(),
                                                                libc::TIOCSWINSZ as _,
                                                                &ws,
                                                            );
                                                        }
                                                        fill_rect(
                                                            &mut canvas,
                                                            pitch,
                                                            w,
                                                            h,
                                                            0,
                                                            tui_bar_h as i32,
                                                            w as i32,
                                                            (h - tui_bar_h) as i32,
                                                            BG,
                                                        );
                                                    }
                                                    None => {}
                                                }
                                                kb_dirty = true;
                                                redraw = true;
                                            } else if kb_visible && y >= kg.dock_y {
                                                let dock = DockLayout::compute(
                                                    w,
                                                    &kg,
                                                    dictation.is_active(),
                                                );
                                                match dock.hit(x, y) {
                                                    Some(DockHit::ToggleLang) => {
                                                        kb.toggle_pinyin();
                                                        ime.clear();
                                                    }
                                                    Some(DockHit::VoiceMic) => {
                                                        dictation.on_mic_down();
                                                    }
                                                    None => {}
                                                }
                                                kb_dirty = true;
                                                redraw = true;
                                            } else if kb_visible && y >= kg.extra_y {
                                                let py_was = kb.pinyin_on();
                                                let key_ev = if y >= kg.panel_y {
                                                    kb.key_at(&kg, x, y)
                                                } else {
                                                    kb.extra_key_at(&kg, x, y)
                                                };
                                                if let Some(key_ev) = key_ev {
                                                    match if py_was {
                                                        ime.feed(&key_ev)
                                                    } else {
                                                        pinyin::Outcome::Pass
                                                    } {
                                                        pinyin::Outcome::Commit(s) => {
                                                            inject_child(
                                                                &mut sess.child,
                                                                &mut term,
                                                                &mut parser,
                                                                &InputEvent::Text(s),
                                                            );
                                                        }
                                                        pinyin::Outcome::Consumed => {}
                                                        pinyin::Outcome::Pass => {
                                                            inject_child(
                                                                &mut sess.child,
                                                                &mut term,
                                                                &mut parser,
                                                                &key_ev,
                                                            );
                                                            if input::repeatable(&key_ev) {
                                                                held = Some((
                                                                    key_ev,
                                                                    Instant::now()
                                                                        + Duration::from_millis(400),
                                                                ));
                                                            }
                                                        }
                                                    }
                                                    if py_was != kb.pinyin_on() {
                                                        ime.clear();
                                                    }
                                                }
                                                kb.press_locate(&kg, x, y);
                                                kb_dirty = true;
                                                redraw = true;
                                            }
                                        }
                                    }
                                    Mode::Eye => {
                                        eye_dismiss_swallow = true;
                                        if term_eye.is_some() {
                                            term_eye_stop(&mut term_eye);
                                            if eye_for_app_install {
                                                eye_for_app_install = false;
                                                if let Some((aid, atitle)) = eye_scan_return.take() {
                                                    let _ = diting.open_app(
                                                        &aid,
                                                        &atitle,
                                                        &phone_shell.home_dir,
                                                        w,
                                                        h,
                                                        &phone_shell.cfg,
                                                    );
                                                } else {
                                                    diting.resume_home();
                                                }
                                            }
                                            mode = mode_before_eye
                                                .take()
                                                .map(|m| *m)
                                                .unwrap_or(Mode::Desktop);
                                            fill_rect(&mut canvas, pitch, w, h, 0, 0, w as i32, h as i32, BG);
                                            kb_dirty = true;
                                            term.mark_all();
                                            redraw = true;
                                        } else {
                                            // Voice-owned camera (e.g. accidental Volume+ press):
                                            // request immediate close so aginx-voice kills cam-shot
                                            // and flips face.eye=false cleanly (~50ms).
                                            let _ = std::fs::create_dir_all("/run/aginx-voice");
                                            let _ = std::fs::write(VOICE_EYE_CLOSE, "");
                                        }
                                    }
                                    Mode::VideoPlayer(_) => {}
                                }
                            }
                            Touch::Tap(x, y) => {
                                held = None;
                                if eye_dismiss_swallow {
                                    eye_dismiss_swallow = false;
                                } else {
                                match &mut mode {
                                    Mode::Desktop => {
                                        if diting.is_active() {
                                            if kb.clear_pressed_if_any() {
                                                kb_dirty = true;
                                            }
                                            if diting_kb_touch {
                                                diting_kb_touch = false;
                                                let _ = dictation.on_mic_up();
                                            } else {
                                                diting.handle_touch("up", x, y, h);
                                            }
                                            redraw = true;
                                        } else if talk_holding {
                                            talk_holding = false;
                                            voice_bar_hold = false;
                                            talk_hold_clear();
                                            phone_shell.on_voice_released();
                                            redraw = true;
                                        }
                                    }
                                    Mode::TuiApp(sess) => {
                                        if kb.clear_pressed_if_any() {
                                            kb_dirty = true;
                                            redraw = true;
                                        }
                                        if dictation.on_mic_up() {
                                            kb_dirty = true;
                                            redraw = true;
                                        }
                                        let kb_bot = if kb_visible {
                                            KeyboardMode::Tui.top_y(&kg)
                                        } else {
                                            h
                                        };
                                        let was_toolbar_touch = sess.toolbar_touch;
                                        sess.toolbar_touch = false;
                                        if !was_toolbar_touch
                                            && down_y >= tui_bar_h + 24
                                            && y >= tui_bar_h + 24
                                            && y < kb_bot
                                            && down_y < kb_bot
                                        {
                                            kb_visible = !kb_visible;
                                            let nr = rows_for(kb_visible, scale);
                                            term.resize_rows(nr);
                                            let ws = libc::winsize {
                                                ws_row: nr as u16,
                                                ws_col: term_cols as u16,
                                                ws_xpixel: 0,
                                                ws_ypixel: 0,
                                            };
                                            unsafe {
                                                libc::ioctl(
                                                    sess.child.master.as_raw_fd(),
                                                    libc::TIOCSWINSZ as _,
                                                    &ws,
                                                );
                                            }
                                            fill_rect(
                                                &mut canvas,
                                                pitch,
                                                w,
                                                h,
                                                0,
                                                tui_bar_h as i32,
                                                w as i32,
                                                (h - tui_bar_h) as i32,
                                                BG,
                                            );
                                            kb_dirty = true;
                                            redraw = true;
                                        }
                                    }
                                    Mode::Eye => {
                                        // Fast tap coalesced during camera frame blit
                                        if term_eye.is_some() {
                                            term_eye_stop(&mut term_eye);
                                            if eye_for_app_install {
                                                eye_for_app_install = false;
                                                if let Some((aid, atitle)) = eye_scan_return.take() {
                                                    let _ = diting.open_app(
                                                        &aid,
                                                        &atitle,
                                                        &phone_shell.home_dir,
                                                        w,
                                                        h,
                                                        &phone_shell.cfg,
                                                    );
                                                } else {
                                                    diting.resume_home();
                                                }
                                            }
                                            mode = mode_before_eye
                                                .take()
                                                .map(|m| *m)
                                                .unwrap_or(Mode::Desktop);
                                            fill_rect(&mut canvas, pitch, w, h, 0, 0, w as i32, h as i32, BG);
                                            kb_dirty = true;
                                            term.mark_all();
                                            redraw = true;
                                        } else {
                                            let _ = std::fs::create_dir_all("/run/aginx-voice");
                                            let _ = std::fs::write(VOICE_EYE_CLOSE, "");
                                        }
                                    }
                                    Mode::VideoPlayer(vid) => {
                                        match vid.handle_tap(x, y) {
                                            media_player::VideoTouchOutcome::Close => {
                                                let ret = vid.return_app.take();
                                                let prev = std::mem::replace(&mut mode, Mode::Desktop);
                                                drop(prev);
                                                if let Some((aid, atitle)) = ret {
                                                    let _ = diting.open_app(
                                                        &aid,
                                                        &atitle,
                                                        &phone_shell.home_dir,
                                                        w,
                                                        h,
                                                        &phone_shell.cfg,
                                                    );
                                                } else {
                                                    diting.resume_home();
                                                }
                                                redraw = true;
                                            }
                                            media_player::VideoTouchOutcome::Redraw => {
                                                redraw = true;
                                            }
                                        }
                                    }
                                }
                                }
                            }
                            Touch::Up => {
                                held = None;
                                if eye_dismiss_swallow {
                                    eye_dismiss_swallow = false;
                                } else {
                                match &mut mode {
                                    Mode::Desktop => {
                                        if diting.is_active() {
                                            if kb.clear_pressed_if_any() {
                                                kb_dirty = true;
                                            }
                                            if diting_kb_touch {
                                                diting_kb_touch = false;
                                                let _ = dictation.on_mic_up();
                                            } else {
                                                let (lx, ly) = diting_last_xy;
                                                diting.handle_touch("up", lx, ly, h);
                                            }
                                            redraw = true;
                                        } else if talk_holding {
                                            talk_holding = false;
                                            voice_bar_hold = false;
                                            talk_hold_clear();
                                            phone_shell.on_voice_released();
                                            redraw = true;
                                        }
                                    }
                                    Mode::TuiApp(sess) => {
                                        sess.toolbar_touch = false;
                                        if dictation.on_mic_up() {
                                            kb_dirty = true;
                                            redraw = true;
                                        }
                                        if kb.clear_pressed_if_any() {
                                            kb_dirty = true;
                                            redraw = true;
                                        }
                                    }
                                    Mode::Eye => {}
                                    Mode::VideoPlayer(_) => {}
                                }
                                }
                            }
                            Touch::Drag(dy, dx) => {
                                held = None;
                                match &mut mode {
                                    Mode::Desktop => {
                                        if diting.is_active() {
                                            if !diting_kb_touch {
                                                let nx = (diting_last_xy.0 as isize + dx)
                                                    .clamp(0, w.saturating_sub(1) as isize)
                                                    as usize;
                                                let ny = (diting_last_xy.1 as isize + dy)
                                                    .clamp(0, h.saturating_sub(1) as isize)
                                                    as usize;
                                                diting_last_xy = (nx, ny);
                                                diting.handle_touch("move", nx, ny, h);
                                            }
                                        } else if talk_holding {
                                            slide_dx = slide_dx.saturating_add(dx);
                                            slide_dy = slide_dy.saturating_add(dy);
                                            let cancel_px = if voice_bar_hold {
                                                220
                                            } else {
                                                SLIDE_CANCEL_PX
                                            };
                                            if slide_dx.abs() > cancel_px
                                                || slide_dy.abs() > cancel_px
                                            {
                                                talk_holding = false;
                                                voice_bar_hold = false;
                                                talk_hold_clear();
                                                redraw = true;
                                            }
                                        }
                                    }
                                    Mode::TuiApp(sess) => {
                                        let kb_bot = if kb_visible {
                                            KeyboardMode::Tui.top_y(&kg)
                                        } else {
                                            h
                                        };
                                        if down_y < kb_bot {
                                            let cg = term_cell_geom(w, scale);
                                            tui_scroll_accum = tui_scroll_accum.saturating_add(dy);
                                            let step = cg.stride as isize;
                                            let lines = tui_scroll_accum / step;
                                            if lines != 0 {
                                                tui_scroll_accum -= lines * step;
                                                if term.is_alt_screen() {
                                                    let wheel_up = lines > 0;
                                                    let count = lines.unsigned_abs().min(6);
                                                    let col = (term.cols / 2).max(1);
                                                    let row = (term.rows / 2).max(1);
                                                    for _ in 0..count {
                                                        if term.mouse_tracking {
                                                            let btn = if wheel_up { 64 } else { 65 };
                                                            if term.mouse_sgr {
                                                                let seq = format!("\x1b[<{btn};{col};{row}M");
                                                                let _ = sess.child.master.write_all(seq.as_bytes());
                                                            } else {
                                                                let raw = [
                                                                    0x1b,
                                                                    b'[',
                                                                    b'M',
                                                                    (btn + 32) as u8,
                                                                    (col.min(223) + 32) as u8,
                                                                    (row.min(223) + 32) as u8,
                                                                ];
                                                                let _ = sess.child.master.write_all(&raw);
                                                            }
                                                        } else {
                                                            let ev = InputEvent::Key(input::KeyEvent::Arrow(
                                                                if wheel_up { input::Dir::Up } else { input::Dir::Down },
                                                            ));
                                                            inject_child(&mut sess.child, &mut term, &mut parser, &ev);
                                                        }
                                                    }
                                                } else {
                                                    term.scroll_view(lines);
                                                }
                                                redraw = true;
                                            }
                                        }
                                    }
                                    Mode::Eye => {}
                                    Mode::VideoPlayer(_) => {}
                                }
                            }
                            Touch::None => {}
                        }
                    }
            }
            if let (Some(idx), Some(p_dev)) = (pwr_idx, pwr.as_mut())
                && fds[idx].revents & libc::POLLIN != 0
            {
                for (code, down) in p_dev.poll() {
                    last_input = Instant::now();
                    if code != KEY_POWER {
                        continue;
                    }
                    if down {
                        power_down = Some(Instant::now());
                    } else if let Some(t) = power_down.take()
                        && t.elapsed() < POWER_HOLD
                    {
                        blanked = !blanked;
                        d.dpms(!blanked);
                        if !blanked {
                            redraw = true;
                        }
                    }
                }
            }
            if let Some(idx) = tui_idx
                && fds[idx].revents & (libc::POLLIN | libc::POLLHUP) != 0
            {
                redraw = true;
            }
            if let Some(idx) = ino_idx
                && fds[idx].revents & libc::POLLIN != 0
            {
                ino_drain(ino_fd);
            }
            if let Some(idx) = wake_idx
                && fds[idx].revents & libc::POLLIN != 0
            {
                diting.drain_wake();
            }
        }

        // 3. Power hold shutdown & non-Desktop idle blank
        if let Some(t) = power_down {
            if t.elapsed() >= POWER_HOLD {
                power_off(&mut d, &font, &mut canvas, blanked);
            }
        }
        if !blanked
            && last_input.elapsed() >= IDLE_BLANK
            && !matches!(mode, Mode::Desktop | Mode::VideoPlayer(_))
        {
            blanked = true;
            d.dpms(false);
        }

        // 4. Key hold-to-repeat (both TUI PTY & Web IME)
        if let Some((ev, next)) = &mut held {
            if Instant::now() >= *next {
                match &mut mode {
                    Mode::Desktop if diting.is_active() && diting.ime_active() => {
                        dispatch_diting_ime_event(&mut diting, &mut ime, ev);
                    }
                    Mode::TuiApp(sess) => {
                        inject_child(&mut sess.child, &mut term, &mut parser, ev);
                    }
                    _ => {}
                }
                *next = Instant::now() + Duration::from_millis(60);
                redraw = true;
            }
        }

        // 4b. Poll keyboard-integrated voice dictation result
        let (dict_changed, dict_text) = dictation.poll();
        if dict_changed {
            kb_dirty = true;
            redraw = true;
        }
        if let Some(text) = dict_text {
            match &mut mode {
                Mode::Desktop if diting.is_active() && diting.ime_active() => {
                    if ime.is_composing() {
                        ime.clear();
                    }
                    diting.send_ime_composition(&text, "");
                }
                Mode::TuiApp(sess) => {
                    inject_child(
                        &mut sess.child,
                        &mut term,
                        &mut parser,
                        &InputEvent::Text(text),
                    );
                }
                _ => {}
            }
            kb_dirty = true;
            redraw = true;
        }

        // 5. Voice face & eye flag transitions
        let face = voice.poll();
        if face {
            last_input = Instant::now();
            if blanked {
                blanked = false;
                d.dpms(true);
            }
            redraw = true;
        }
        if voice.alive && term_eye.is_some() && !eye_for_app_install {
            term_eye_stop(&mut term_eye);
            if matches!(mode, Mode::Eye) {
                mode = mode_before_eye
                    .take()
                    .map(|m| *m)
                    .unwrap_or(Mode::Desktop);
                fill_rect(&mut canvas, pitch, w, h, 0, 0, w as i32, h as i32, BG);
                kb_dirty = true;
                term.mark_all();
            }
            redraw = true;
        }
        let eye_on = voice.alive && voice.doc.eye;
        if eye_on != eye_on_prev {
            eye_on_prev = eye_on;
            if eye_on {
                mode_before_eye = Some(Box::new(std::mem::replace(&mut mode, Mode::Eye)));
            } else {
                mode = mode_before_eye
                    .take()
                    .map(|m| *m)
                    .unwrap_or(Mode::Desktop);
                // Mode::Eye draws viewfinder frames and the bottom badge directly onto `canvas`,
                // clobbering the TUI top toolbar and bottom rows. Force a complete repaint.
                fill_rect(&mut canvas, pitch, w, h, 0, 0, w as i32, h as i32, BG);
                kb_dirty = true;
                term.mark_all();
            }
            redraw = true;
        }
        if matches!(mode, Mode::Eye) {
            let (_, _, eye_w, eye_h) = lg.eye_box();
            let eye = voice.poll_eye(eye_w as u32, eye_h as u32, term_eye.is_some());
            if face || eye {
                last_input = Instant::now();
                if blanked {
                    blanked = false;
                    d.dpms(true);
                }
                redraw = true;
            }
        }

        // 6. TermEye QR scanner lifecycle (Web Desktop "扫码安装" & pair code)
        let mut te_exit: Option<TermEyeExit> = None;
        if let Some(te) = term_eye.as_mut() {
            if te.since.elapsed() >= Duration::from_secs(TEYE_VIEW_SECS) {
                te_exit = Some(TermEyeExit::GiveUp("未扫描到二维码"));
            } else {
                match te.child.try_wait() {
                    Ok(Some(_)) => {
                        if te.retries >= TEYE_RETRIES || term_eye_respawn(te).is_err() {
                            te_exit = Some(TermEyeExit::GiveUp("相机掉线，取景关闭"));
                        }
                    }
                    Err(_) => {
                        te_exit = Some(TermEyeExit::GiveUp("相机异常，取景关闭"));
                    }
                    Ok(None) => {
                        if let Some(mut dec) = te.dec.take() {
                            match dec.try_wait() {
                                Ok(Some(st)) => {
                                    if st.success() {
                                        let mut out = String::new();
                                        if let Some(mut r) = dec.stdout.take() {
                                            let _ = std::io::Read::read_to_string(&mut r, &mut out);
                                        }
                                        let payloads: Vec<String> = out
                                            .lines()
                                            .map(|l| l.trim().to_string())
                                            .filter(|l| !l.is_empty())
                                            .collect();
                                        if !payloads.is_empty() {
                                            te_exit = Some(TermEyeExit::Hit(payloads));
                                        }
                                    }
                                }
                                Ok(None) => te.dec = Some(dec),
                                Err(_) => {}
                            }
                        }
                        let mtime = std::fs::metadata(VOICE_EYE).and_then(|m| m.modified()).ok();
                        match mtime {
                            Some(t) if Some(t) != te.mtime => {
                                te.mtime = Some(t);
                                te.mtime_seen = Instant::now();
                                if te.last_qr.elapsed() >= TEYE_QR_EVERY && te.dec.is_none() {
                                    te.last_qr = Instant::now();
                                    if let Ok(c) = std::process::Command::new("/var/bin/aginx-qr")
                                        .arg(VOICE_EYE)
                                        .stdout(std::process::Stdio::piped())
                                        .stderr(std::process::Stdio::null())
                                        .spawn()
                                    {
                                        te.dec = Some(c);
                                    }
                                }
                            }
                            _ => {
                                let stuck = if te.mtime.is_none() {
                                    2 * TEYE_STUCK_SECS
                                } else {
                                    TEYE_STUCK_SECS
                                };
                                if te.mtime_seen.elapsed() >= Duration::from_secs(stuck) {
                                    if te.retries >= TEYE_RETRIES {
                                        te_exit = Some(TermEyeExit::GiveUp("取景卡住，已关闭"));
                                    } else {
                                        let _ = term_eye_respawn(te);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(exit) = te_exit {
            let was_app_scan = eye_for_app_install;
            let ret_app = eye_scan_return.take();
            eye_for_app_install = false;
            term_eye_stop(&mut term_eye);
            if matches!(mode, Mode::Eye) {
                mode = mode_before_eye
                    .take()
                    .map(|m| *m)
                    .unwrap_or(Mode::Desktop);
                fill_rect(&mut canvas, pitch, w, h, 0, 0, w as i32, h as i32, BG);
                kb_dirty = true;
                term.mark_all();
            }
            let mut opened_override = false;
            match exit {
                TermEyeExit::Hit(payloads) => {
                    if let Some(agent_qr) = payloads
                        .iter()
                        .find(|p| jianmu_host::is_agent_peer_qr(p))
                        .cloned()
                    {
                        match jianmu_host::add_peer_from_qr(&phone_shell.home_dir, &agent_qr) {
                            Ok(peer) => {
                                let _ = diting.open_app(
                                    "jianmu",
                                    "建木",
                                    &phone_shell.home_dir,
                                    w,
                                    h,
                                    &phone_shell.cfg,
                                );
                                diting.show_toast(format!("已扫码添加好友「{}」", peer.name));
                                opened_override = true;
                            }
                            Err(e) => {
                                diting.show_toast(format!("添加好友失败: {e}"));
                            }
                        }
                    } else if let Some(qr_payload) = payloads
                        .iter()
                        .find(|p| apps_host::is_app_install_qr(p))
                        .cloned()
                    {
                        diting.show_toast("正在安全验检并安装微应用…");
                        let home_clone = phone_shell.home_dir.clone();
                        std::thread::spawn(move || {
                            if let Err(err) =
                                apps_host::install_app_from_qr(&home_clone, &qr_payload)
                            {
                                eprintln!("aginx-term: qr app install failed: {err}");
                                let _ = std::fs::write(
                                    home_clone.join("ui/.open_app"),
                                    serde_json::json!({ "toast": format!("扫码安装失败: {err}") })
                                        .to_string(),
                                );
                            }
                        });
                    } else if let Some(pair_payload) = pick_pair_payload(&payloads) {
                        diting.show_toast("正在配网…");
                        pair_job = spawn_pair_apply(&pair_payload);
                    } else {
                        diting.show_toast("未识别为白泽好友、微应用或配网二维码");
                    }
                }
                TermEyeExit::GiveUp(msg) => {
                    diting.show_toast(msg);
                }
            }
            if was_app_scan && !opened_override {
                if let Some((aid, atitle)) = ret_app {
                    let _ = diting.open_app(
                        &aid,
                        &atitle,
                        &phone_shell.home_dir,
                        w,
                        h,
                        &phone_shell.cfg,
                    );
                } else {
                    diting.resume_home();
                }
            }
            redraw = true;
        }
        if let Some(mut job) = pair_job.take() {
            match job.child.try_wait() {
                Ok(Some(st)) => {
                    if st.success() {
                        diting.show_toast("配网完成");
                    } else {
                        diting.show_toast("配网失败，请重试");
                    }
                    redraw = true;
                }
                Ok(None) if job.since.elapsed() >= PAIR_JOB_BUDGET => {
                    let _ = job.child.kill();
                    let _ = job.child.wait();
                    diting.show_toast("配网超时");
                    redraw = true;
                }
                Ok(None) => pair_job = Some(job),
                Err(_) => {}
            }
        }

        // 7. CPU affinity parking while eye streams
        let eye_streaming = voice.doc.eye || term_eye.is_some();
        if eye_streaming != eye_parked {
            eye_parked = eye_streaming;
            set_eye_affinity(eye_parked);
        }

        // 8. Cursor blink, breath, clock, Phone Shell & diting poll
        if last_blink.elapsed() > Duration::from_millis(500) {
            blink_on = !blink_on;
            last_blink = Instant::now();
            if matches!(mode, Mode::TuiApp(_)) && term.view_offset == 0 {
                term.mark_row(term.cursor_y);
            }
        }
        if matches!(mode, Mode::Desktop)
            && !diting.is_active()
            && last_breath.elapsed() >= Duration::from_millis(125)
        {
            last_breath = Instant::now();
            breath_tick = (breath_tick + 1) % 32;
            redraw = true;
        }
        if matches!(mode, Mode::Desktop) && clock_at.elapsed() >= Duration::from_secs(15) {
            let next = read_clock(&tz);
            if next.time != clock.time || next.date != clock.date {
                clock = next;
                redraw = true;
            }
            clock_at = Instant::now();
        }
        if phone_shell.poll() {
            redraw = true;
        }
        if phone_shell.take_screen_wake() {
            last_input = Instant::now();
            if blanked {
                blanked = false;
                d.dpms(true);
            }
            redraw = true;
        }
        if matches!(mode, Mode::Desktop) {
            let (d_changed, host_actions) = diting.poll_with_host(
                &mut phone_shell,
                &clock.time,
                &clock.date,
                boot_state_has_internet(),
                w,
                h,
            );
            if d_changed {
                redraw = true;
            }
            for act in host_actions {
                match act {
                    diting_host::HostAction::VoiceHold(active) => {
                        if active {
                            talk_holding = true;
                            voice_bar_hold = true;
                            talk_hold_set();
                            phone_shell.on_voice_hold_start();
                        } else if talk_holding {
                            talk_holding = false;
                            voice_bar_hold = false;
                            talk_hold_clear();
                            phone_shell.on_voice_released();
                        }
                        redraw = true;
                    }
                    diting_host::HostAction::ToggleDictation => {
                        dictation.on_mic_down();
                        kb_dirty = true;
                        redraw = true;
                    }
                    diting_host::HostAction::OpenTuiApp {
                        id: _,
                        title,
                        exec,
                        cwd,
                        env,
                    } => {
                        diting.close();
                        let bin0 = exec.first().map(String::as_str).unwrap_or("");
                        scale = if bin0.ends_with("/sh") || bin0.ends_with("/bash") {
                            4
                        } else {
                            3
                        };
                        kb_visible = true;
                        kb.set_pinyin(false);
                        term_cols = cols_for(scale);
                        let nr = rows_for(true, scale);
                        term = Term::new(term_cols, nr);
                        parser = vte::Parser::new();
                        ime.clear();
                        dictation.cancel();
                        let argv_refs: Vec<&str> = exec.iter().map(String::as_str).collect();
                        match spawn_shell_in(
                            term_cols as u16,
                            nr as u16,
                            &argv_refs,
                            Some(cwd.as_str()),
                            &env,
                        ) {
                            Ok(child) => {
                                mode = Mode::TuiApp(TuiSession {
                                    child,
                                    title,
                                    return_to_home: true,
                                    toolbar_touch: false,
                                });
                                fill_rect(
                                    &mut canvas,
                                    pitch,
                                    w,
                                    h,
                                    0,
                                    0,
                                    w as i32,
                                    h as i32,
                                    BG,
                                );
                                kb_dirty = true;
                                redraw = true;
                            }
                            Err(e) => {
                                eprintln!("aginx-term: open TUI app spawn failed: {e}");
                                kb_visible = false;
                                diting.resume_home();
                                diting.show_toast(format!("启动失败: {e}"));
                                redraw = true;
                            }
                        }
                    }
                    diting_host::HostAction::OpenVideo {
                        path,
                        title,
                        return_app,
                    } => {
                        diting.close();
                        match media_player::VideoSession::open(path, title, return_app.clone()) {
                            Ok(vid) => {
                                mode = Mode::VideoPlayer(Box::new(vid));
                                redraw = true;
                            }
                            Err(e) => {
                                eprintln!("aginx-term: open video failed: {e}");
                                if let Some((aid, atitle)) = return_app {
                                    let _ = diting.open_app(
                                        &aid,
                                        &atitle,
                                        &phone_shell.home_dir,
                                        w,
                                        h,
                                        &phone_shell.cfg,
                                    );
                                } else {
                                    diting.resume_home();
                                }
                                diting.show_toast(format!("无法播放视频: {e}"));
                                redraw = true;
                            }
                        }
                    }
                    diting_host::HostAction::ScanInstall { return_app } => {
                        if term_eye.is_none() {
                            diting.close();
                            let r = Render { font: &font, w, h, pitch };
                            r.eye(&mut canvas[..], &voice, &lg);
                            d.back_buf().copy_from_slice(&canvas);
                            d.present();
                            match term_eye_spawn() {
                                Ok(te) => {
                                    term_eye = Some(te);
                                    eye_for_app_install = true;
                                    eye_scan_return = return_app;
                                    mode = Mode::Eye;
                                    redraw = true;
                                }
                                Err(e) => {
                                    eprintln!("aginx-term: scan_install eye spawn {e}");
                                    if let Some((aid, atitle)) = return_app {
                                        let _ = diting.open_app(
                                            &aid,
                                            &atitle,
                                            &phone_shell.home_dir,
                                            w,
                                            h,
                                            &phone_shell.cfg,
                                        );
                                    } else {
                                        diting.resume_home();
                                    }
                                    diting.show_toast("相机未能启动，请重试");
                                    redraw = true;
                                }
                            }
                        }
                    }
                }
            }
            if let Some(alert) = diting.take_inbound_alert() {
                if blanked {
                    blanked = false;
                    d.dpms(true);
                    last_input = Instant::now();
                }
                if alert.play_sound {
                    jianmu_host::play_notify_chime();
                }
                if alert.show_toast {
                    diting.show_toast(format!("建木 · {}：{}", alert.sender, alert.preview));
                }
                redraw = true;
            }
        }

        if let Mode::VideoPlayer(ref vid) = mode {
            if vid.take_dirty() {
                redraw = true;
            }
        }
        let web_ime_now = matches!(mode, Mode::Desktop) && diting.is_active() && diting.ime_active();
        if web_ime_now && !web_ime_was_active {
            // Default Web inputs to full-sentence Chinese Pinyin (user can tap 🌐 anytime)
            kb.set_pinyin(true);
            ime.clear();
            let kb_h = KeyboardMode::Web {
                single_line: true,
                has_text: false,
            }
            .total_height(h, &kg);
            diting.notify_ime_shown(kb_h);
            redraw = true;
        } else if !web_ime_now && web_ime_was_active {
            ime.clear();
            dictation.cancel();
            redraw = true;
        }
        web_ime_was_active = web_ime_now;

        // 9. Present frame (honor synchronized output ?2026h for up to 40ms to prevent TUI tearing)
        let sync_hold = if matches!(mode, Mode::TuiApp(_)) && term.sync_output {
            let started = *sync_wait_since.get_or_insert_with(Instant::now);
            started.elapsed() < Duration::from_millis(40)
        } else {
            sync_wait_since = None;
            false
        };
        if !blanked && !sync_hold && (redraw || term.dirty) {
            term.dirty = false;
            let r = Render { font: &font, w, h, pitch };
            let buf = &mut canvas[..];
            let mut direct = false;
            match &mut mode {
                Mode::Desktop => {
                    let level = if breath_tick <= 16 {
                        breath_tick
                    } else {
                        32 - breath_tick
                    };
                    if diting.is_active() {
                        let ime_on = diting.ime_active();
                        let kb_mode = KeyboardMode::Web {
                            single_line: diting.ime_input_type() != "textarea",
                            has_text: diting.ime_has_text(),
                        };
                        let clip_bottom = if ime_on
                            && !diting.is_mini_menu_open()
                            && !diting.has_toast()
                        {
                            Some(kb_mode.top_y(&kg))
                        } else {
                            None
                        };
                        diting.composite_clipped(
                            buf,
                            pitch,
                            w,
                            h,
                            &font,
                            &phone_shell.cfg,
                            &clock.time,
                            phone_ui::live_net_ok(
                                boot_state_has_internet(),
                                &phone_shell.net_warn_path,
                            ),
                            clip_bottom,
                        );
                        if ime_on {
                            ime_ui::paint_keyboard(
                                buf,
                                pitch,
                                w,
                                h,
                                &font,
                                &kg,
                                &kb,
                                &ime,
                                &dictation,
                                &phone_shell.cfg,
                                kb_mode,
                            );
                        }
                    } else if diting.is_fallback_shell() {
                        phone_shell.render(
                            buf,
                            pitch,
                            w,
                            h,
                            &font,
                            &clock.time,
                            boot_state_has_internet(),
                            level,
                            breath_tick,
                            talk_holding,
                        );
                    } else {
                        fill_rect(buf, pitch, w, h, 0, 0, w as i32, h as i32, 0x000A_2138);
                    }
                }
                Mode::VideoPlayer(vid) => {
                    vid.render(buf, pitch, w, h, &font);
                }
                Mode::Eye => {
                    direct = voice.blit_eye_raw(d.back_buf(), pitch, w, h);
                    if !direct {
                        r.eye(buf, &voice, &lg);
                    }
                    let label = if term_eye.is_some() {
                        "对准二维码 · 轻触退出"
                    } else {
                        "镜头开着 · 轻触关闭"
                    };
                    if direct {
                        r.eye_badge(d.back_buf(), &phone_shell.cfg, label);
                    } else {
                        r.eye_badge(buf, &phone_shell.cfg, label);
                    }
                }
                Mode::TuiApp(sess) => {
                    let cg = term_cell_geom(w, scale);
                    let outer_bg = term.canvas_bg();
                    if kb_dirty {
                        let clear_bot = if kb_visible { area_bottom(true) } else { h };
                        fill_rect(
                            buf,
                            pitch,
                            w,
                            h,
                            0,
                            tui_bar_h as i32,
                            w as i32,
                            clear_bot.saturating_sub(tui_bar_h) as i32,
                            outer_bg,
                        );
                        term.mark_all();
                    } else {
                        // Keep top & bottom micro-padding strips matched to TUI background
                        if area_top > tui_bar_h {
                            fill_rect(
                                buf,
                                pitch,
                                w,
                                h,
                                0,
                                tui_bar_h as i32,
                                w as i32,
                                (area_top - tui_bar_h) as i32,
                                outer_bg,
                            );
                        }
                        let grid_bot = area_top + term.rows * cg.stride;
                        let term_bot = area_bottom(kb_visible);
                        if term_bot > grid_bot {
                            fill_rect(
                                buf,
                                pitch,
                                w,
                                h,
                                0,
                                grid_bot as i32,
                                w as i32,
                                (term_bot - grid_bot) as i32,
                                outer_bg,
                            );
                        }
                    }
                    r.terminal(buf, &term, area_top, scale, blink_on, cg);
                    if kb_dirty {
                        r.tui_toolbar(buf, tui_bar_h, &sess.title, kb_visible, &phone_shell.cfg);
                        if kb_visible {
                            ime_ui::paint_keyboard(
                                buf,
                                pitch,
                                w,
                                h,
                                &font,
                                &kg,
                                &kb,
                                &ime,
                                &dictation,
                                &phone_shell.cfg,
                                KeyboardMode::Tui,
                            );
                        }
                    }
                }
            }
            term.clear_row_dirty();
            kb_dirty = false;
            if !direct {
                d.back_buf().copy_from_slice(&canvas);
            }
            if recorder.is_active() {
                let src: &[u32] = if direct { d.back_buf() } else { &canvas };
                recorder.push_frame(src, 38);
            }
            let t0 = Instant::now();
            d.present();
            let el = t0.elapsed();
            if el > Duration::from_millis(25) {
                eprintln!("aginx-term: slow present {}ms", el.as_millis());
            }
        }

        // 10. On-demand live framebuffer screenshot dump & async screen recorder
        if std::path::Path::new("/run/aginx-term.dump").exists() {
            let _ = std::fs::remove_file("/run/aginx-term.dump");
            match ppm_dump("/run/aginx-term.ppm", &canvas, w, h, pitch) {
                Ok(()) => eprintln!("aginx-term: dumped /run/aginx-term.ppm"),
                Err(e) => eprintln!("aginx-term: dump: {e}"),
            }
        }
        recorder.poll_control(w, h, pitch);
        if recorder.is_active() && !blanked {
            recorder.push_frame(&canvas, 180);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upscale565_primaries() {
        let px = |r: u16, g: u16, b: u16| ((r << 11) | (g << 5) | b).to_le_bytes();
        let mut src = Vec::new();
        src.extend_from_slice(&0x3157_4752u32.to_le_bytes());
        src.extend_from_slice(&2u32.to_le_bytes());
        src.extend_from_slice(&2u32.to_le_bytes());
        for p in [px(31, 0, 0), px(0, 63, 0), px(0, 0, 31), px(31, 63, 31)] {
            src.extend_from_slice(&p);
        }
        let mut pix = [0xDEAD_BEEFu32; 5 * 4];
        upscale565(&mut pix, 5, 0, 0, 4, 4, &src, 2, 2);
        let at = |x: usize, y: usize| pix[y * 5 + x];
        assert_eq!(at(0, 0), 0xFF0000);
        assert_eq!(at(0, 3), 0x0000FF);
        assert_eq!(at(3, 3), 0xFFFFFF);
        assert_eq!(at(1, 1), 0x009F_4040);
        assert_eq!(at(3, 1), 0x0040_FF40);
        let lut = lut565();
        assert_eq!(lut[0xF800], 0xFF0000);
        assert_eq!(lut[0x07E0], 0x00FF00);
        assert_eq!(lut[0x001F], 0x0000FF);
    }

    #[test]
    fn pick_pair_payload_tries_each_and_keeps_first() {
        let full = "AGINXPAIR1|Legrand AP|p4ss w0rd!|sk-1234567890abcdef1234567890abcdef|cf49973e|relay-secret-9f8e7d6c";
        assert_eq!(pick_pair_payload(&[full.to_string()]).as_deref(), Some(full));
        assert_eq!(
            pick_pair_payload(&["WIFI:T:WPA;S:home;P:secret;;".to_string()]).as_deref(),
            Some("WIFI:T:WPA;S:home;P:secret;;")
        );
        assert_eq!(
            pick_pair_payload(&["hello world".to_string(), "https://aginx.net".into()]),
            None
        );
        assert_eq!(
            pick_pair_payload(&["AGINXPAIR1|ssid||key|gw|sec".to_string()]),
            None
        );
        let mixed = vec!["hello world".to_string(), full.to_string()];
        assert_eq!(pick_pair_payload(&mixed).as_deref(), Some(full));
    }

    #[test]
    fn clock_from_parts_formats_time_and_weekday() {
        let c = clock_from_parts(9, 5, 12, 27, 0);
        assert_eq!(c.time, "9:05");
        assert_eq!(c.date, "12月27日 周日");
    }
}
