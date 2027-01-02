// On-screen keyboard, the panel's lower half. Input is evdev (type-B touch
// protocol); keys fire on finger-DOWN (a tap only read as complete at
// finger-up was a big chunk of the perceived typing lag). Drag-scroll of
// scrollback is armed only by touches starting ABOVE the keyboard, so
// dragging across keys no longer scrolls.
//
// M17: the keyboard is a key table (inputd shape) — every keycap is a
// KeyDef (label + Act), and hit tests return typed input::InputEvents,
// never raw pty bytes. Text keys (letters, symbols, space) come back as
// TextInputEvent, control keys as KeyEvent; encoding to bytes happens
// once, in the terminal layer (input::encode). Voice (M18) and the IME
// (M40) inject TextInputEvent through the same path in main.rs.
//
// M40b: the letter block follows the iPhone keyboard layout (user call,
// 2026-09-03) — three letter rows (10 / 9 centered / shift+7+delete) plus
// a bottom row of [123] [拼] [ space ] [。] [换行], with the 123 and #+=
// symbol pages switching through the bottom-left key like iOS. Pages
// LATCH (typing a digit stays on the page); only shift stays one-shot.
// Letters display lowercase, shift uppercases. What iOS does not have
// and a terminal needs stays in the slim extra-keys row above (Termux
// style): ESC TAB CTL and the arrows.

use crate::input::{Dir, InputEvent, KeyEvent};
use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;

/// Whole-panel page, switched by the 123 / #+= / ABC keys (iOS behavior:
/// latching — a page persists across key presses).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Letters,
    Num,
    Sym,
}

/// What a keycap does. Grid rows (rows 0-1) are char grids because their
/// behavior is combinatorial (page x shift x ctrl); rows 2-3 spell their
/// keys out here. The vocabulary grows with the table — add a KeyDef,
/// not a match arm.
#[derive(Clone)]
pub enum Act {
    /// Fixed key: emits this event every tap (DEL, 换行, ESC, arrows).
    Ev(InputEvent),
    /// Letter key (row 2): composes with shift/ctrl at hit time.
    Letter(char),
    /// Literal char key: digits and punctuation — shift does not compose.
    Text(char),
    /// Space — a Text event, composed at hit time (" ".into() is not const).
    Space,
    /// ， while 拼 is on, , while off (iOS Chinese convention).
    Comma,
    /// 。 while 拼 is on, . while off (iOS Chinese convention).
    Period,
    /// One-shot shift (next letter uppercased).
    Shift,
    /// One-shot ctrl (letter -> KeyEvent::Ctrl).
    Ctrl,
    /// Switch the panel to this page.
    Page(Page),
}

pub struct KeyDef {
    pub label: &'static str,
    pub act: Act,
    /// Relative width within the row (letters weigh 2; shift/del/123/换行
    /// weigh 3; space weighs 8). Each row normalizes to the full span.
    pub w: usize,
}

// Extra-keys row (above the letter block), Termux style: ESC TAB CTL and
// the four arrows (拼 lives in the bottom row, the iOS globe slot). Arrows
// are font glyphs 0x10-0x13.
pub const EXTRA_KEYS: [KeyDef; 7] = [
    KeyDef { label: "ESC", act: Act::Ev(InputEvent::Key(KeyEvent::Esc)), w: 1 },
    KeyDef { label: "TAB", act: Act::Ev(InputEvent::Key(KeyEvent::Tab)), w: 1 },
    KeyDef { label: "CTL", act: Act::Ctrl, w: 1 },
    KeyDef { label: "\u{10}", act: Act::Ev(InputEvent::Key(KeyEvent::Arrow(Dir::Left))), w: 1 },
    KeyDef { label: "\u{11}", act: Act::Ev(InputEvent::Key(KeyEvent::Arrow(Dir::Down))), w: 1 },
    KeyDef { label: "\u{12}", act: Act::Ev(InputEvent::Key(KeyEvent::Arrow(Dir::Up))), w: 1 },
    KeyDef { label: "\u{13}", act: Act::Ev(InputEvent::Key(KeyEvent::Arrow(Dir::Right))), w: 1 },
];

// Grid rows (uniform cells): 10 keys, then 9 centered — iOS letter block,
// lowercase labels (shift shows caps). Same shape on every page.
const GRID: [&str; 2] = ["qwertyuiop", "asdfghjkl"];
const GRID_NUM: [&str; 2] = ["1234567890", "-/:;()$&@\""];
const GRID_SYM: [&str; 2] = ["[]{}#%^*+=", "_\\|~<>`'\""];

// Row 2: shift-slot + keys + delete (iOS). Letters page: ⇧ z x c v b n m ⌫.
const R2: [KeyDef; 9] = [
    KeyDef { label: "SHF", act: Act::Shift, w: 3 },
    KeyDef { label: "z", act: Act::Letter('z'), w: 2 },
    KeyDef { label: "x", act: Act::Letter('x'), w: 2 },
    KeyDef { label: "c", act: Act::Letter('c'), w: 2 },
    KeyDef { label: "v", act: Act::Letter('v'), w: 2 },
    KeyDef { label: "b", act: Act::Letter('b'), w: 2 },
    KeyDef { label: "n", act: Act::Letter('n'), w: 2 },
    KeyDef { label: "m", act: Act::Letter('m'), w: 2 },
    KeyDef { label: "DEL", act: Act::Ev(InputEvent::Key(KeyEvent::Backspace)), w: 3 },
];
// 123 page row 2: #+= . , ? ! ' ⌫ (the shift slot becomes the #+= switch).
const R2_NUM: [KeyDef; 7] = [
    KeyDef { label: "#+=", act: Act::Page(Page::Sym), w: 3 },
    KeyDef { label: ".", act: Act::Text('.'), w: 2 },
    KeyDef { label: ",", act: Act::Text(','), w: 2 },
    KeyDef { label: "?", act: Act::Text('?'), w: 2 },
    KeyDef { label: "!", act: Act::Text('!'), w: 2 },
    KeyDef { label: "'", act: Act::Text('\''), w: 2 },
    KeyDef { label: "DEL", act: Act::Ev(InputEvent::Key(KeyEvent::Backspace)), w: 3 },
];
// #+= page row 2: 123 . , : ; ! ? ⌫ (terminal-tuned where iOS shows
// currency the font subset cannot render).
const R2_SYM: [KeyDef; 8] = [
    KeyDef { label: "123", act: Act::Page(Page::Num), w: 3 },
    KeyDef { label: ".", act: Act::Text('.'), w: 2 },
    KeyDef { label: ",", act: Act::Text(','), w: 2 },
    KeyDef { label: ":", act: Act::Text(':'), w: 2 },
    KeyDef { label: ";", act: Act::Text(';'), w: 2 },
    KeyDef { label: "!", act: Act::Text('!'), w: 2 },
    KeyDef { label: "?", act: Act::Text('?'), w: 2 },
    KeyDef { label: "DEL", act: Act::Ev(InputEvent::Key(KeyEvent::Backspace)), w: 3 },
];

// Bottom row (iOS 10-column grid alignment: 3 + 2 + 9 + 2 + 4 = 20 units):
// [123/ABC] [，/,] [      space      ] [。/.] [发送/换行].
// Language toggle (🌐 中/英) and voice dictation (🎤) live in the airy
// bottom utility dock directly underneath, matching iOS / WeChat Keyboard.
const R3: [KeyDef; 5] = [
    KeyDef { label: "123", act: Act::Page(Page::Num), w: 3 },
    KeyDef { label: ",", act: Act::Comma, w: 2 },
    KeyDef { label: "", act: Act::Space, w: 9 },
    KeyDef { label: ".", act: Act::Period, w: 2 },
    KeyDef { label: "换行", act: Act::Ev(InputEvent::Key(KeyEvent::Enter)), w: 4 },
];
const R3_NUM: [KeyDef; 5] = [
    KeyDef { label: "ABC", act: Act::Page(Page::Letters), w: 3 },
    KeyDef { label: ",", act: Act::Comma, w: 2 },
    KeyDef { label: "", act: Act::Space, w: 9 },
    KeyDef { label: ".", act: Act::Period, w: 2 },
    KeyDef { label: "换行", act: Act::Ev(InputEvent::Key(KeyEvent::Enter)), w: 4 },
];
const R3_SYM: [KeyDef; 5] = R3_NUM;

pub const KB_M: usize = 16; // side margin (px)
pub const KB_DOCK_H: usize = 148; // bottom utility dock height (Globe + Mic) on reference tall panel
// Rows in the letter block (grid, grid, weighted, bottom) — iOS 26 layout.
const KB_ROWS: usize = 4;
// Row pitch cap: 134px pitch -> 114px tall keycaps + 20px vertical air gap.
const KB_ROW_H: usize = 134;

pub struct Kb {
    shift: bool,
    ctrl: bool,
    pinyin: bool,
    page: Page,
    /// Key under the finger right now: (area, row, index) — the renderer
    /// lights that one keycap for touch feedback (iOS keys darken while
    /// pressed; ours go bright). Lives from finger-DOWN to any lift.
    pressed: Option<(u8, u8, u8)>,
}

/// pressed-slot areas (see Kb::pressed).
pub const AREA_EXTRA: u8 = 0;
pub const AREA_PANEL: u8 = 1;

#[derive(Clone, Copy)]
pub struct KeyGeom {
    pub panel_y: usize, // letter panel top edge (px)
    pub extra_y: usize, // extra-keys row top edge (px)
    pub extra_h: usize,
    pub dock_y: usize,  // bottom utility dock top edge (px)
    pub dock_h: usize,  // bottom utility dock height (px)
    pub strip_h: usize, // predictive/candidate strip height (px, scales with ui_scale)
    pub sf: f32,        // display UI scale factor relative to 1080p reference
    pub x_off: usize,   // side margin
    pub gap: usize,     // horizontal keycap gap (px)
    pub span: usize,
    pub cell_h: usize,
}

impl KeyGeom {
    /// Return an identical geometry translated upward by `dy` pixels (for offscreen sheet caching).
    pub fn shifted_up(&self, dy: usize) -> Self {
        Self {
            panel_y: self.panel_y.saturating_sub(dy),
            extra_y: self.extra_y.saturating_sub(dy),
            dock_y: self.dock_y.saturating_sub(dy),
            ..*self
        }
    }

    /// Uniform 10-column cell width + centering inset for grid rows 0 (10 keys) & 1 (9 keys).
    /// Matches iPhone keyboard geometry: row 1 (`a..l`) shares row 0's exact key width and is
    /// indented half a key on both left and right edges.
    pub fn grid_row_metrics(&self, n: usize) -> (usize, usize) {
        let cw = (self.span / 10).max(1);
        let pad = self.span.saturating_sub(cw * n) / 2;
        (cw, pad)
    }

    /// Inner visual gap between `⇧`/`z` and `m`/`⌫` on row 2 (scales with width).
    pub fn row2_inner_gap(&self) -> usize {
        (10.0 * self.sf).round() as usize
    }

    /// Exact horizontal hit-test span `[x0, x1)` (screen X) for key `idx` in a weighted row.
    /// Aligns the boundary between `⇧`/`z` and `m`/`⌫` to the exact visual midpoint of the
    /// widened inner gap so tapping the edge of `z` or `m` never misfires Shift or Backspace.
    pub fn weighted_hit_bounds(&self, row: &[KeyDef], idx: usize, is_row2: bool) -> (usize, usize) {
        let units: usize = row.iter().map(|k| k.w).sum();
        let mut acc = 0usize;
        for k in &row[..idx] {
            acc += k.w;
        }
        let mut x0 = self.x_off + self.span * acc / units;
        let mut x1 = self.x_off + self.span * (acc + row[idx].w) / units;
        if is_row2 && row.len() >= 3 {
            let half = self.row2_inner_gap() / 2;
            let last = row.len() - 1;
            if idx == 0 {
                x1 = x1.saturating_sub(half);
            } else if idx == 1 {
                x0 = x0.saturating_sub(half);
            } else if idx == last - 1 {
                x1 = x1.saturating_add(half);
            } else if idx == last {
                x0 = x0.saturating_add(half);
            }
        }
        if idx == 0 {
            x0 = 0; // absorb left screen bezel cleanly (no left-edge dead zone)
        }
        if idx + 1 == row.len() {
            x1 = self.x_off * 2 + self.span; // absorb right screen bezel cleanly
        }
        (x0, x1)
    }
}

impl Kb {
    pub fn new() -> Kb {
        Kb { shift: false, ctrl: false, pinyin: false, page: Page::Letters, pressed: None }
    }

    pub fn geom(w: usize, h: usize) -> KeyGeom {
        let sf = crate::chrome::ui_scale(w, h);
        let x_off = (KB_M as f32 * sf).round().clamp(8.0, 26.0) as usize;
        let span = w.saturating_sub(2 * x_off);
        let row_min = (76.0 * sf).round().max(52.0) as usize;
        let row_max = (KB_ROW_H as f32 * sf).round().max(row_min as f32) as usize;
        let dock_min = (88.0 * sf).round().max(60.0) as usize;
        let dock_max = (KB_DOCK_H as f32 * sf).round().max(dock_min as f32) as usize;
        let cell_h = (h * 58 / 1000).clamp(row_min, row_max);
        let dock_h = (h * 64 / 1000).clamp(dock_min, dock_max);
        let gap_min = (8.0 * sf).round().max(5.0) as usize;
        let gap_max = (16.0 * sf).round().max(gap_min as f32) as usize;
        let gap = (span / 76).clamp(gap_min, gap_max);
        let strip_h = (122.0 * sf).round().clamp(68.0, 184.0) as usize;
        let panel_y = h.saturating_sub(dock_h + cell_h * KB_ROWS);
        let dock_y = panel_y + cell_h * KB_ROWS;
        let extra_h = (cell_h * 64 / 100).max((56.0 * sf).round().max(38.0) as usize);
        KeyGeom {
            panel_y,
            extra_y: panel_y.saturating_sub(extra_h + (8.0 * sf).round().max(4.0) as usize),
            extra_h,
            dock_y,
            dock_h: h.saturating_sub(dock_y),
            strip_h,
            sf,
            x_off,
            gap,
            span,
            cell_h,
        }
    }

    /// Extra-keys row hit test. y in [extra_y, panel_y).
    #[cfg(test)]
    pub fn extra_key_at(&mut self, g: &KeyGeom, x: usize, y: usize) -> Option<InputEvent> {
        if y < g.extra_y || y >= g.panel_y {
            return None;
        }
        let kw = (g.span / EXTRA_KEYS.len()).max(1);
        let k = (x.saturating_sub(g.x_off) / kw).min(EXTRA_KEYS.len() - 1);
        self.activate_extra(k)
    }

    fn activate_extra(&mut self, k: usize) -> Option<InputEvent> {
        match &EXTRA_KEYS.get(k)?.act {
            Act::Ctrl => {
                self.ctrl = !self.ctrl;
                Some(InputEvent::Text(String::new())) // consumed, no output
            }
            Act::Ev(ev) => Some(ev.clone()),
            _ => None,
        }
    }

    pub fn page(&self) -> Page {
        self.page
    }

    /// Grid rows 0-1 for the current page (uniform cells, 10 then 9 keys).
    pub fn grids(&self) -> [&'static str; 2] {
        match self.page {
            Page::Letters => GRID,
            Page::Num => GRID_NUM,
            Page::Sym => GRID_SYM,
        }
    }

    /// Weighted row 2 (shift-slot + keys + delete) for the current page.
    pub fn row2(&self) -> &'static [KeyDef] {
        match self.page {
            Page::Letters => &R2,
            Page::Num => &R2_NUM,
            Page::Sym => &R2_SYM,
        }
    }

    /// Bottom row for the current page.
    pub fn row3(&self) -> &'static [KeyDef] {
        match self.page {
            Page::Letters => &R3,
            Page::Num => &R3_NUM,
            Page::Sym => &R3_SYM,
        }
    }

    /// Key at panel coords -> input event. Text keys (page/shift/ctrl
    /// compositing) come back as TextInputEvent; DEL/换行 as KeyEvent.
    /// Modifier toggles and page switches return empty Text (consumed).
    #[cfg(test)]
    pub fn key_at(&mut self, g: &KeyGeom, x: usize, y: usize) -> Option<InputEvent> {
        let key = self.locate_in(g, x, y, false)?;
        self.activate_key(key)
    }

    /// Execute the action for a previously located key `(area, row, index)`.
    pub fn activate_key(&mut self, key: (u8, u8, u8)) -> Option<InputEvent> {
        let (area, row, idx) = key;
        if area == AREA_EXTRA {
            return self.activate_extra(idx as usize);
        }
        match row {
            0 | 1 => {
                let s = self.grids()[row as usize];
                let ch = *s.as_bytes().get(idx as usize)? as char;
                self.compose_letter(ch)
            }
            2 => self.act_from_def(self.row2().get(idx as usize)?),
            3 => self.act_from_def(self.row3().get(idx as usize)?),
            _ => None,
        }
    }

    /// Keys that should fire immediately on finger-down and support hold-to-repeat
    /// (Backspace `⌫` and TUI directional arrows). All letter/symbol/punctuation/modifier
    /// keys commit on finger-up (or rollover) so users get iOS slide-to-correct precision.
    pub fn is_immediate_repeatable(&self, key: (u8, u8, u8)) -> bool {
        let (area, row, idx) = key;
        if area == AREA_EXTRA {
            return matches!(
                EXTRA_KEYS.get(idx as usize).map(|k| &k.act),
                Some(Act::Ev(InputEvent::Key(KeyEvent::Arrow(_))))
            );
        }
        if area == AREA_PANEL && row == 2 {
            return matches!(
                self.row2().get(idx as usize).map(|k| &k.act),
                Some(Act::Ev(InputEvent::Key(KeyEvent::Backspace)))
            );
        }
        false
    }

    /// A letter under one-shot shift/ctrl (grid rows and row-2 letters).
    fn compose_letter(&mut self, ch: char) -> Option<InputEvent> {
        let ctrl = self.ctrl;
        self.ctrl = false;
        if ctrl && ch.is_ascii_alphabetic() {
            return Some(InputEvent::Key(KeyEvent::Ctrl(ch)));
        }
        let mut c = ch;
        if self.shift && self.page == Page::Letters {
            c = c.to_ascii_uppercase();
        }
        self.shift = false;
        Some(InputEvent::Text(c.to_string()))
    }

    fn act_from_def(&mut self, kd: &KeyDef) -> Option<InputEvent> {
        match kd.act.clone() {
            Act::Letter(ch) => self.compose_letter(ch),
            Act::Text(ch) => Some(InputEvent::Text(ch.to_string())),
            Act::Comma => Some(InputEvent::Text(if self.pinyin { "，" } else { "," }.into())),
            Act::Period => Some(InputEvent::Text(if self.pinyin { "。" } else { "." }.into())),
            Act::Space => Some(InputEvent::Text(" ".into())),
            Act::Shift => {
                self.shift = !self.shift;
                Some(InputEvent::Text(String::new()))
            }
            Act::Ctrl => {
                self.ctrl = !self.ctrl;
                Some(InputEvent::Text(String::new()))
            }
            Act::Page(p) => {
                self.page = p;
                Some(InputEvent::Text(String::new()))
            }
            Act::Ev(ev) => Some(ev),
        }
    }

    pub fn shift_on(&self) -> bool {
        self.shift
    }

    /// Explicitly set or clear the visually highlighted pressed keycap.
    pub fn set_pressed(&mut self, key: Option<(u8, u8, u8)>) -> bool {
        if self.pressed != key {
            self.pressed = key;
            true
        } else {
            false
        }
    }

    /// Drop the highlight on finger lift; true if a repaint is needed.
    pub fn clear_pressed_if_any(&mut self) -> bool {
        self.pressed.take().is_some()
    }

    pub fn pressed(&self) -> Option<(u8, u8, u8)> {
        self.pressed
    }

    /// Return the screen hit-box `(x0, y0, x1, y1)` of a key slot (used for slide hysteresis).
    pub fn key_bounds(&self, g: &KeyGeom, key: (u8, u8, u8)) -> Option<(usize, usize, usize, usize)> {
        let (area, row, idx) = key;
        if area == AREA_EXTRA {
            let kw = (g.span / EXTRA_KEYS.len()).max(1);
            let i = idx as usize;
            if i >= EXTRA_KEYS.len() {
                return None;
            }
            let x0 = if i == 0 { 0 } else { g.x_off + i * kw };
            let x1 = if i + 1 == EXTRA_KEYS.len() {
                g.x_off * 2 + g.span
            } else {
                g.x_off + (i + 1) * kw
            };
            return Some((x0, g.extra_y, x1, g.panel_y));
        }
        let r = row as usize;
        let y0 = g.panel_y + r * g.cell_h;
        let y1 = y0 + g.cell_h;
        match r {
            0 | 1 => {
                let n = self.grids()[r].len();
                let c = idx as usize;
                if c >= n {
                    return None;
                }
                let (cw, pad) = g.grid_row_metrics(n);
                let x0 = if c == 0 { 0 } else { g.x_off + pad + c * cw };
                let x1 = if c + 1 == n {
                    g.x_off * 2 + g.span
                } else {
                    g.x_off + pad + (c + 1) * cw
                };
                Some((x0, y0, x1, y1))
            }
            2 | 3 => {
                let defs = if r == 2 { self.row2() } else { self.row3() };
                if (idx as usize) >= defs.len() {
                    return None;
                }
                let (x0, x1) = g.weighted_hit_bounds(defs, idx as usize, r == 2);
                Some((x0, y0, x1, y1))
            }
            _ => None,
        }
    }

    /// Locate key `(area, row, index)` at screen coords `(x, y)`.
    pub fn locate_in(&self, g: &KeyGeom, x: usize, y: usize, show_extra: bool) -> Option<(u8, u8, u8)> {
        if show_extra && y >= g.extra_y && y < g.panel_y {
            let kw = (g.span / EXTRA_KEYS.len()).max(1);
            let k = (x.saturating_sub(g.x_off) / kw).min(EXTRA_KEYS.len() - 1);
            return Some((AREA_EXTRA, 0, k as u8));
        }
        if y < g.panel_y || y >= g.dock_y {
            return None;
        }
        let row = (y - g.panel_y) / g.cell_h;
        let xr = x.saturating_sub(g.x_off);
        match row {
            0 | 1 => {
                let s = self.grids()[row];
                let n = s.len();
                let (cw, pad) = g.grid_row_metrics(n);
                let col = (xr.saturating_sub(pad) / cw).min(n - 1);
                Some((AREA_PANEL, row as u8, col as u8))
            }
            2 | 3 => {
                let defs = if row == 2 { self.row2() } else { self.row3() };
                for i in 0..defs.len() {
                    let (x0, x1) = g.weighted_hit_bounds(defs, i, row == 2);
                    if x >= x0 && x < x1 {
                        return Some((AREA_PANEL, row as u8, i as u8));
                    }
                }
                Some((AREA_PANEL, row as u8, defs.len() as u8 - 1))
            }
            _ => None,
        }
    }

    pub fn ctrl_on(&self) -> bool {
        self.ctrl
    }

    pub fn pinyin_on(&self) -> bool {
        self.pinyin
    }

    /// Host --ppm demo path (AGINX_TERM_IME_DEMO): latch 拼 without a touch.
    pub fn set_pinyin(&mut self, on: bool) {
        self.pinyin = on;
    }

    pub fn set_page(&mut self, page: Page) {
        self.page = page;
        self.shift = false;
        self.ctrl = false;
    }

    /// Toggle Chinese Pinyin / English mode (triggered by bottom-left 🌐 Globe key).
    pub fn toggle_pinyin(&mut self) -> bool {
        self.pinyin = !self.pinyin;
        self.pinyin
    }
}

// ---------------- evdev reader (full Linux MT Protocol B) ----------------

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct input_event {
    sec: i64,
    usec: i64,
    type_: u16,
    code: u16,
    value: i32,
}

const EV_SYN: u16 = 0;
const SYN_REPORT: u16 = 0;
const EV_ABS: u16 = 3;
const ABS_MT_SLOT: u16 = 0x2f;
const ABS_MT_TRACKING_ID: u16 = 0x39;
const ABS_MT_POSITION_X: u16 = 0x35;
const ABS_MT_POSITION_Y: u16 = 0x36;
const MAX_MT_SLOTS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    /// Finger landed in evdev MT slot `slot` at screen pixel `(x, y)`.
    Down { slot: u8, x: usize, y: usize },
    /// Active finger in `slot` moved to settled screen pixel `(x, y)`.
    Move { slot: u8, x: usize, y: usize },
    /// Finger lifted in `slot` without dragging, at final settled `(x, y)`.
    Tap { slot: u8, x: usize, y: usize },
    /// Finger lifted in `slot` after dragging, at final settled `(x, y)`.
    Up { slot: u8, x: usize, y: usize },
    /// Slot-0 drag delta `(dy, dx)` for scrolling/swiping outside the keyboard.
    Drag(isize, isize),
}

#[derive(Default, Clone, Copy)]
struct MtSlot {
    down: bool,
    pending_down: bool,
    pending_up: bool,
    moved: bool,
    raw_x: i32,
    raw_y: i32,
    x_in_frame: bool,
    y_in_frame: bool,
    fresh_x: bool,
    fresh_y: bool,
    start_x: i32,
    start_y: i32,
    last_x: i32,
    last_y: i32,
    frame_dx: isize,
    frame_dy: isize,
    dragged: bool,
}

/// Pure Linux evdev MT Protocol B state machine tracking up to 10 simultaneous finger slots.
/// Prevents two-thumb rollover from cross-contaminating slot coordinates or silently dropping taps.
pub struct TouchParser {
    sx: f32,
    sy: f32,
    screen_w: i32,
    screen_h: i32,
    cur_slot: usize,
    slots: [MtSlot; MAX_MT_SLOTS],
}

impl TouchParser {
    pub fn new(screen_w: i32, screen_h: i32, touch_max_x: i32, touch_max_y: i32) -> Self {
        Self {
            sx: screen_w as f32 / touch_max_x.max(1) as f32,
            sy: screen_h as f32 / touch_max_y.max(1) as f32,
            screen_w: screen_w.max(1),
            screen_h: screen_h.max(1),
            cur_slot: 0,
            slots: [MtSlot::default(); MAX_MT_SLOTS],
        }
    }

    /// Seed current MT slot and cached per-slot X/Y coordinates (from `EVIOCGABS`/`EVIOCGMTSLOTS`)
    /// so Linux MT Protocol B's suppression of unchanged X/Y on the first touch after open never
    /// falls back to `(0, 0)`.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn seed_slot_state(&mut self, cur_slot: usize, xs: &[i32], ys: &[i32]) {
        self.cur_slot = cur_slot.min(MAX_MT_SLOTS - 1);
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if let Some(&x) = xs.get(i) {
                slot.raw_x = x;
                slot.start_x = x;
                slot.last_x = x;
            }
            if let Some(&y) = ys.get(i) {
                slot.raw_y = y;
                slot.start_y = y;
                slot.last_y = y;
            }
        }
    }

    fn scale_xy(&self, raw_x: i32, raw_y: i32) -> (usize, usize) {
        let x = (raw_x.max(0) as f32 * self.sx).round() as usize;
        let y = (raw_y.max(0) as f32 * self.sy).round() as usize;
        (
            x.min((self.screen_w - 1) as usize),
            y.min((self.screen_h - 1) as usize),
        )
    }

    pub fn feed(&mut self, type_: u16, code: u16, value: i32, out: &mut Vec<Touch>) {
        match (type_, code) {
            (EV_ABS, ABS_MT_SLOT) => {
                self.cur_slot = if value < 0 {
                    0
                } else {
                    (value as usize).min(MAX_MT_SLOTS - 1)
                };
            }
            (EV_ABS, ABS_MT_TRACKING_ID) => {
                let s = &mut self.slots[self.cur_slot];
                if value == -1 {
                    if s.down {
                        s.pending_up = true;
                    }
                } else {
                    s.down = true;
                    s.dragged = false;
                    s.pending_down = true;
                    s.pending_up = false;
                    s.moved = false;
                    s.frame_dx = 0;
                    s.frame_dy = 0;
                    if s.y_in_frame {
                        s.start_y = s.raw_y;
                        s.last_y = s.raw_y;
                        s.fresh_y = false;
                    } else {
                        s.fresh_y = true;
                    }
                    if s.x_in_frame {
                        s.start_x = s.raw_x;
                        s.last_x = s.raw_x;
                        s.fresh_x = false;
                    } else {
                        s.fresh_x = true;
                    }
                }
            }
            (EV_ABS, ABS_MT_POSITION_X) => {
                let s = &mut self.slots[self.cur_slot];
                s.raw_x = value;
                s.x_in_frame = true;
                if s.fresh_x {
                    s.fresh_x = false;
                    s.start_x = value;
                    s.last_x = value;
                } else if s.down {
                    s.moved = true;
                    if (s.raw_x - s.start_x).abs() > 30 {
                        s.dragged = true;
                    }
                    if s.dragged {
                        let dx = s.raw_x - s.last_x;
                        if dx != 0 {
                            s.frame_dx = s.frame_dx.saturating_add((dx as f32 * self.sx) as isize);
                            s.last_x = s.raw_x;
                        }
                    }
                }
            }
            (EV_ABS, ABS_MT_POSITION_Y) => {
                let s = &mut self.slots[self.cur_slot];
                s.raw_y = value;
                s.y_in_frame = true;
                if s.fresh_y {
                    s.fresh_y = false;
                    s.start_y = value;
                    s.last_y = value;
                } else if s.down {
                    s.moved = true;
                    if (s.raw_y - s.start_y).abs() > 30 {
                        s.dragged = true;
                    }
                    if s.dragged {
                        let dy = s.raw_y - s.last_y;
                        if dy != 0 {
                            s.frame_dy = s.frame_dy.saturating_add((dy as f32 * self.sy) as isize);
                            s.last_y = s.raw_y;
                        }
                    }
                }
            }
            (EV_SYN, SYN_REPORT) => {
                for si in 0..MAX_MT_SLOTS {
                    let s = self.slots[si];
                    if !s.pending_down && !s.pending_up && !s.down {
                        continue;
                    }
                    let (x, y) = self.scale_xy(s.raw_x, s.raw_y);
                    let slot_id = si as u8;
                    if s.pending_down && s.down {
                        self.slots[si].pending_down = false;
                        out.push(Touch::Down { slot: slot_id, x, y });
                    } else if s.down && !s.pending_up && s.moved {
                        out.push(Touch::Move { slot: slot_id, x, y });
                    }
                    if si == 0 && s.dragged && (s.frame_dy != 0 || s.frame_dx != 0) {
                        let (dy, dx) = (s.frame_dy, s.frame_dx);
                        self.slots[si].frame_dy = 0;
                        self.slots[si].frame_dx = 0;
                        if let Some(Touch::Drag(pdy, pdx)) = out.last_mut() {
                            *pdy = pdy.saturating_add(dy);
                            *pdx = pdx.saturating_add(dx);
                        } else {
                            out.push(Touch::Drag(dy, dx));
                        }
                    }
                    if s.pending_up {
                        self.slots[si].pending_up = false;
                        if s.down {
                            if !s.dragged {
                                out.push(Touch::Tap { slot: slot_id, x, y });
                            } else {
                                out.push(Touch::Up { slot: slot_id, x, y });
                            }
                        }
                        self.slots[si].down = false;
                        self.slots[si].dragged = false;
                    }
                    self.slots[si].moved = false;
                    self.slots[si].x_in_frame = false;
                    self.slots[si].y_in_frame = false;
                }
            }
            _ => {}
        }
    }
}

pub struct TouchReader {
    fd: std::fs::File,
    parser: TouchParser,
}

impl TouchReader {
    pub fn open(path: &str, screen_w: i32, screen_h: i32) -> Option<TouchReader> {
        let fd = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)
            .ok()?;
        let p = &hwd::load_or_exit().panel;
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut parser =
            TouchParser::new(screen_w, screen_h, p.touch_max_x as i32, p.touch_max_y as i32);
        #[cfg(target_os = "linux")]
        seed_parser_from_evdev(fd.as_raw_fd(), &mut parser);
        Some(TouchReader { fd, parser })
    }

    pub fn raw_fd(&self) -> i32 {
        self.fd.as_raw_fd()
    }

    /// Non-blocking drain of ALL queued evdev frames in exact chronological order.
    pub fn poll_all(&mut self) -> Vec<Touch> {
        let mut out = Vec::new();
        let mut buf = [0u8; 24 * 32];
        for _ in 0..8 {
            match self.fd.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    for chunk in buf[..n].as_chunks::<24>().0 {
                        let ev =
                            unsafe { std::ptr::read_unaligned(chunk.as_ptr() as *const input_event) };
                        self.parser.feed(ev.type_, ev.code, ev.value, &mut out);
                    }
                    if n < buf.len() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        out
    }
}

#[cfg(target_os = "linux")]
fn seed_parser_from_evdev(raw_fd: i32, parser: &mut TouchParser) {
    // EVIOCGABS(ABS_MT_SLOT = 0x2f): _IOR('E', 0x40 + 0x2f, [i32; 6]) -> len = 24
    const EVIOCGABS_MT_SLOT: u32 = (2u32 << 30) | (24u32 << 16) | (0x45u32 << 8) | 0x6f;
    // EVIOCGMTSLOTS(len): _IOR('E', 0x0a, [i32; 1 + MAX_MT_SLOTS])
    const MTSLOTS_LEN: u32 = ((1 + MAX_MT_SLOTS) * 4) as u32;
    const EVIOCGMTSLOTS: u32 = (2u32 << 30) | (MTSLOTS_LEN << 16) | (0x45u32 << 8) | 0x0a;

    let mut absinfo = [0i32; 6];
    let cur_slot = if unsafe { libc::ioctl(raw_fd, EVIOCGABS_MT_SLOT as _, absinfo.as_mut_ptr()) }
        == 0
    {
        absinfo[0].clamp(0, (MAX_MT_SLOTS - 1) as i32) as usize
    } else {
        0
    };
    let mut xs_buf = [0i32; 1 + MAX_MT_SLOTS];
    xs_buf[0] = ABS_MT_POSITION_X as i32;
    let xs_ok =
        unsafe { libc::ioctl(raw_fd, EVIOCGMTSLOTS as _, xs_buf.as_mut_ptr()) } == 0;
    let mut ys_buf = [0i32; 1 + MAX_MT_SLOTS];
    ys_buf[0] = ABS_MT_POSITION_Y as i32;
    let ys_ok =
        unsafe { libc::ioctl(raw_fd, EVIOCGMTSLOTS as _, ys_buf.as_mut_ptr()) } == 0;
    let xs = if xs_ok { &xs_buf[1..] } else { &[] };
    let ys = if ys_ok { &ys_buf[1..] } else { &[] };
    parser.seed_slot_state(cur_slot, xs, ys);
}

// ---------------- key events (power / volume) ----------------

const EV_KEY: u16 = 1;
pub const KEY_VOLUMEDOWN: u16 = 114;
pub const KEY_VOLUMEUP: u16 = 115;
pub const KEY_POWER: u16 = 116;

/// Non-touch key events from one evdev node ([input.term] power_device,
/// D14). On some SoCs pon carries power + volume-down; we expose all clean
/// press/release/repeat events so caller handles `KEY_POWER` and volume keys.
pub struct KeyReader {
    fd: std::fs::File,
    path: String,
}

impl KeyReader {
    pub fn open(path: &str) -> Option<KeyReader> {
        Some(KeyReader {
            fd: OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
                .open(path)
                .ok()?,
            path: path.to_string(),
        })
    }

    pub fn raw_fd(&self) -> i32 {
        self.fd.as_raw_fd()
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn poll(&mut self) -> Vec<(u16, i32)> {
        let mut buf = [0u8; 24 * 8];
        let n = match self.fd.read(&mut buf) {
            Ok(n) => n,
            Err(_) => return Vec::new(),
        };
        let mut out = Vec::new();
        for chunk in buf[..n].as_chunks::<24>().0 {
            let ev = unsafe { std::ptr::read_unaligned(chunk.as_ptr() as *const input_event) };
            if ev.type_ == EV_KEY && (ev.value == 0 || ev.value == 1 || ev.value == 2) {
                out.push((ev.code, ev.value));
            }
        }
        out
    }
}

/// Device-blind auto-discovered hardware Volume+/Volume- key reader (`EVIOCGBIT(EV_KEY)`).
/// Mainline Qualcomm phones commonly split Volume- (`pm8941_resin`) and Volume+ (`gpio-keys`)
/// across separate `/dev/input/event*` nodes; scanning all nodes advertising `KEY_VOLUMEUP (115)`
/// or `KEY_VOLUMEDOWN (114)` works across Xiaomi Mi 8, OnePlus 6, Pixel 5, and any Linux phone
/// without hardcoded device paths (D14).
pub struct VolumeKeyReader {
    fds: Vec<std::fs::File>,
}

#[cfg(target_os = "linux")]
fn evdev_has_volume_keys(fd: i32) -> bool {
    // EVIOCGBIT(EV_KEY=1, len=96) = _IOC(_IOC_READ=2, 'E'=0x45, 0x20+1=0x21, 96)
    const EVIOCGBIT_KEY_96: libc::c_ulong = (2 << 30) | (96 << 16) | (0x45 << 8) | 0x21;
    let mut bits = [0u8; 96];
    let rc = unsafe { libc::ioctl(fd, EVIOCGBIT_KEY_96 as _, bits.as_mut_ptr()) };
    if rc < 0 {
        return false;
    }
    let has_bit = |code: u16| -> bool {
        let idx = (code as usize) / 8;
        let bit = 1u8 << ((code as usize) % 8);
        idx < bits.len() && (bits[idx] & bit) != 0
    };
    has_bit(KEY_VOLUMEUP) || has_bit(KEY_VOLUMEDOWN)
}

impl VolumeKeyReader {
    /// Auto-discover all `/dev/input/event0..31` carrying `KEY_VOLUMEUP` or `KEY_VOLUMEDOWN`,
    /// skipping `exclude_path` (e.g. `power_device` already opened by `KeyReader`).
    pub fn discover(exclude_path: Option<&str>) -> Self {
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut fds = Vec::new();
        #[cfg(target_os = "linux")]
        {
            for idx in 0..32u32 {
                let p = format!("/dev/input/event{idx}");
                if exclude_path == Some(p.as_str()) {
                    continue;
                }
                let Ok(f) = OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
                    .open(&p)
                else {
                    continue;
                };
                if evdev_has_volume_keys(f.as_raw_fd()) {
                    eprintln!("aginx-term: volume key node ready: {p}");
                    fds.push(f);
                    if fds.len() >= 4 {
                        break;
                    }
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = exclude_path;
        Self { fds }
    }

    pub fn raw_fds(&self) -> Vec<i32> {
        self.fds.iter().map(|f| f.as_raw_fd()).collect()
    }

    /// Read pending volume key presses/autorepeats across all discovered nodes.
    /// Returns `+1` for each `KEY_VOLUMEUP` press/repeat and `-1` for `KEY_VOLUMEDOWN`.
    pub fn poll_steps(&mut self) -> Vec<i8> {
        let mut steps = Vec::new();
        let mut buf = [0u8; 24 * 8];
        for f in &mut self.fds {
            while let Ok(n) = f.read(&mut buf) {
                if n < 24 {
                    break;
                }
                for chunk in buf[..n].as_chunks::<24>().0 {
                    let ev = unsafe { std::ptr::read_unaligned(chunk.as_ptr() as *const input_event) };
                    if ev.type_ == EV_KEY && (ev.value == 1 || ev.value == 2) {
                        if ev.code == KEY_VOLUMEUP {
                            steps.push(1);
                        } else if ev.code == KEY_VOLUMEDOWN {
                            steps.push(-1);
                        }
                    }
                }
            }
        }
        steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g() -> KeyGeom {
        Kb::geom(1080, 2340) // D14-exempt: fixture panel geometry
    }

    fn text_of(ev: Option<InputEvent>) -> String {
        match ev {
            Some(InputEvent::Text(s)) => s,
            other => panic!("expected Text, got {other:?}"),
        }
    }

    #[test]
    fn letter_block_is_ios() {
        let g = g();
        let mut kb = Kb::new();
        // row 0: 10 uniform keys, q at the left edge
        assert_eq!(text_of(kb.key_at(&g, g.x_off + 10, g.panel_y + 10)), "q");
        assert_eq!(text_of(kb.key_at(&g, g.x_off + g.span - 10, g.panel_y + 10)), "p");
        // row 1: 9 keys centered using uniform 10-col width — 'a' is half-key inset
        let (cw1, pad1) = g.grid_row_metrics(9);
        assert!(pad1 >= cw1 / 3, "row 1 must be half-key inset like iOS");
        assert_eq!(text_of(kb.key_at(&g, g.x_off + pad1 + cw1 / 2, g.panel_y + g.cell_h + 10)), "a");
        assert_eq!(text_of(kb.key_at(&g, g.x_off + 2, g.panel_y + g.cell_h + 10)), "a"); // left edge slop
        // row 2: shift (3/20) then z x c v b n m then DEL
        let z_x = g.x_off + g.span * 3 / 20 + g.span / 10 / 2;
        assert_eq!(text_of(kb.key_at(&g, z_x, g.panel_y + 2 * g.cell_h + 10)), "z");
        // DEL at the far right emits the Backspace key event
        assert!(matches!(
            kb.key_at(&g, g.x_off + g.span - 10, g.panel_y + 2 * g.cell_h + 10),
            Some(InputEvent::Key(KeyEvent::Backspace))
        ));
        // bottom row center is space
        assert_eq!(text_of(kb.key_at(&g, 540, g.panel_y + 3 * g.cell_h + 10)), " ");
        // 4 rows sit cleanly above the bottom utility dock (Globe + Mic)
        assert_eq!(g.panel_y + 4 * g.cell_h, g.dock_y);
        assert_eq!(g.dock_y + g.dock_h, 2340); // D14-exempt: fixture panel bottom edge
        // Negative: touches inside bottom utility dock do not emit letter keys
        assert!(kb.key_at(&g, 540, g.dock_y + 20).is_none());
    }

    #[test]
    fn shift_uppercases_one_shot() {
        let g = g();
        let mut kb = Kb::new();
        // SHF toggles (consumed, empty Text), next letter is caps, then back
        assert!(matches!(
            kb.key_at(&g, g.x_off + g.span / 20, g.panel_y + 2 * g.cell_h + 10),
            Some(InputEvent::Text(ref s)) if s.is_empty()
        ));
        assert!(kb.shift_on());
        assert_eq!(text_of(kb.key_at(&g, g.x_off + 10, g.panel_y + 10)), "Q");
        assert!(!kb.shift_on());
        assert_eq!(text_of(kb.key_at(&g, g.x_off + 10, g.panel_y + 10)), "q");
    }

    #[test]
    fn pages_latch_and_switch() {
        let g = g();
        let mut kb = Kb::new();
        let bottom_left = (g.x_off + g.span / 12, g.panel_y + 3 * g.cell_h + 10);
        // 123 -> digits, and typing a digit STAYS on the page (iOS latch)
        assert!(matches!(
            kb.key_at(&g, bottom_left.0, bottom_left.1),
            Some(InputEvent::Text(ref s)) if s.is_empty()
        ));
        assert_eq!(kb.page(), Page::Num);
        assert_eq!(text_of(kb.key_at(&g, g.x_off + 10, g.panel_y + 10)), "1");
        assert_eq!(text_of(kb.key_at(&g, g.x_off + 10, g.panel_y + 10)), "1");
        // #+= from the 123 page's shift slot, then ABC back to letters
        let eq_key = (g.x_off + g.span * 3 / 32, g.panel_y + 2 * g.cell_h + 10);
        kb.key_at(&g, eq_key.0, eq_key.1);
        assert_eq!(kb.page(), Page::Sym);
        assert_eq!(text_of(kb.key_at(&g, g.x_off + 10, g.panel_y + 10)), "[");
        kb.key_at(&g, bottom_left.0, bottom_left.1); // ABC
        assert_eq!(kb.page(), Page::Letters);
        assert_eq!(text_of(kb.key_at(&g, g.x_off + 10, g.panel_y + 10)), "q");
    }

    #[test]
    fn comma_and_period_follow_ime_state() {
        let g = g();
        let mut kb = Kb::new();
        let comma_x = g.x_off + g.span * 4 / 20;  // slot 1 (3..5 of 20)
        let period_x = g.x_off + g.span * 15 / 20; // slot 3 (14..16 of 20)
        let y = g.panel_y + 3 * g.cell_h + 10;
        assert_eq!(text_of(kb.key_at(&g, comma_x, y)), ",");
        assert_eq!(text_of(kb.key_at(&g, period_x, y)), ".");
        assert!(kb.toggle_pinyin());
        assert_eq!(text_of(kb.key_at(&g, comma_x, y)), "，");
        assert_eq!(text_of(kb.key_at(&g, period_x, y)), "。");
    }

    #[test]
    fn ctrl_chords_and_arrows() {
        let g = g();
        let mut kb = Kb::new();
        // CTL from the extra row, then 'c' (row 2, center of the c key) -> Ctrl('c')
        let c_x = g.x_off + g.span * 8 / 20;
        kb.extra_key_at(&g, g.x_off + g.span * 2 / 7 + 5, g.extra_y + 5); // CTL
        assert!(matches!(
            kb.key_at(&g, c_x, g.panel_y + 2 * g.cell_h + 10),
            Some(InputEvent::Key(KeyEvent::Ctrl(c))) if c == 'c'
        ));
        // arrows in the extra row are plain key events
        assert!(matches!(
            kb.extra_key_at(&g, g.x_off + g.span - 5, g.extra_y + 5),
            Some(InputEvent::Key(KeyEvent::Arrow(Dir::Right)))
        ));
    }

    #[test]
    fn mt_protocol_b_isolates_slots_and_preserves_coalesced_fast_taps() {
        let mut p = TouchParser::new(1080, 2340, 1080, 2340); // D14-exempt: fixture panel
        let mut out = Vec::new();

        // 1. Positive: two-thumb rollover (slot 0 down -> slot 1 down -> slot 1 lifts -> slot 0 lifts)
        //    must NEVER cross-contaminate slot 0's coordinates with slot 1!
        p.feed(EV_ABS, ABS_MT_SLOT, 0, &mut out);
        p.feed(EV_ABS, ABS_MT_TRACKING_ID, 10, &mut out);
        p.feed(EV_ABS, ABS_MT_POSITION_X, 200, &mut out);
        p.feed(EV_ABS, ABS_MT_POSITION_Y, 1800, &mut out);
        p.feed(EV_SYN, SYN_REPORT, 0, &mut out);

        // Second thumb lands in slot 1 while slot 0 is still down
        p.feed(EV_ABS, ABS_MT_SLOT, 1, &mut out);
        p.feed(EV_ABS, ABS_MT_TRACKING_ID, 11, &mut out);
        p.feed(EV_ABS, ABS_MT_POSITION_X, 820, &mut out);
        p.feed(EV_ABS, ABS_MT_POSITION_Y, 1720, &mut out);
        p.feed(EV_SYN, SYN_REPORT, 0, &mut out);

        // Slot 1 moves slightly and lifts (WITHOUT resending ABS_MT_SLOT=1 — stateful Protocol B!)
        p.feed(EV_ABS, ABS_MT_POSITION_X, 824, &mut out);
        p.feed(EV_ABS, ABS_MT_TRACKING_ID, -1, &mut out);
        p.feed(EV_SYN, SYN_REPORT, 0, &mut out);

        // Slot 0 lifts cleanly at its OWN original (200, 1800) coordinates!
        p.feed(EV_ABS, ABS_MT_SLOT, 0, &mut out);
        p.feed(EV_ABS, ABS_MT_TRACKING_ID, -1, &mut out);
        p.feed(EV_SYN, SYN_REPORT, 0, &mut out);

        assert_eq!(
            out,
            vec![
                Touch::Down { slot: 0, x: 200, y: 1800 },
                Touch::Down { slot: 1, x: 820, y: 1720 },
                Touch::Tap { slot: 1, x: 824, y: 1720 },
                Touch::Tap { slot: 0, x: 200, y: 1800 },
            ]
        );

        // 2. Positive: left bezel x=2 hits 'q' (no dead zone), and Row 2 gap between 'm' & DEL
        //    biases toward 'm' so tapping the right edge of 'm' doesn't misfire Backspace.
        let g = g();
        let mut kb = Kb::new();
        assert_eq!(text_of(kb.key_at(&g, 2, g.panel_y + 20)), "q");
        let (_, m_end) = g.weighted_hit_bounds(kb.row2(), 7, true);
        let (del_start, _) = g.weighted_hit_bounds(kb.row2(), 8, true);
        assert_eq!(m_end, del_start);
        assert_eq!(text_of(kb.key_at(&g, m_end - 1, g.panel_y + 2 * g.cell_h + 20)), "m");

        // 3. Positive: Kernel MT Protocol B dedup — if a slot lands WITHOUT re-sending unchanged
        //    ABS_MT_POSITION_X/Y right after open(), seeded coordinates prevent a `(0, 0)` jump.
        let mut p2 = TouchParser::new(1080, 2340, 1080, 2340); // D14-exempt: fixture panel
        p2.seed_slot_state(0, &[0, 800], &[0, 1723]);
        let mut out2 = Vec::new();
        p2.feed(EV_ABS, ABS_MT_SLOT, 1, &mut out2);
        p2.feed(EV_ABS, ABS_MT_TRACKING_ID, 77, &mut out2);
        p2.feed(EV_SYN, SYN_REPORT, 0, &mut out2);
        p2.feed(EV_ABS, ABS_MT_TRACKING_ID, -1, &mut out2);
        p2.feed(EV_SYN, SYN_REPORT, 0, &mut out2);
        assert_eq!(
            out2,
            vec![
                Touch::Down { slot: 1, x: 800, y: 1723 },
                Touch::Tap { slot: 1, x: 800, y: 1723 },
            ]
        );
    }

    #[test]
    fn key_geom_scales_proportionally_across_720p_1080p_and_2k() {
        let g720 = Kb::geom(720, 1280);
        let g1080 = Kb::geom(1080, 2340); // D14-exempt: reference geometry
        let g2k = Kb::geom(1440, 3120);

        // Reference 1080p matches exact baseline proportions
        assert_eq!(g1080.strip_h, 122);
        assert_eq!(g1080.cell_h, 134);
        assert_eq!(g1080.dock_h, 148);

        // 720p scales down cleanly (no bloated 122px strip!)
        assert!(g720.strip_h < 90, "720p strip_h={}", g720.strip_h);
        assert!(g720.cell_h < 85, "720p cell_h={}", g720.cell_h);
        assert!(g720.x_off < g1080.x_off);

        // 2K scales above the old 1080p caps
        assert!(g2k.strip_h > 155, "2k strip_h={}", g2k.strip_h);
        assert!(g2k.cell_h > 170, "2k cell_h={}", g2k.cell_h);
        assert!(g2k.dock_h > 185, "2k dock_h={}", g2k.dock_h);
    }
}
