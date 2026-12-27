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
pub const KB_DOCK_H: usize = 148; // bottom utility dock height (Globe + Mic) on 2340px panel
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
}

impl Kb {
    pub fn new() -> Kb {
        Kb { shift: false, ctrl: false, pinyin: false, page: Page::Letters, pressed: None }
    }

    pub fn geom(w: usize, h: usize) -> KeyGeom {
        let span = w.saturating_sub(2 * KB_M);
        let cell_h = (h * 58 / 1000).clamp(76, KB_ROW_H);
        let dock_h = (h * 64 / 1000).clamp(88, KB_DOCK_H);
        let gap = (span / 76).clamp(8, 16);
        let panel_y = h.saturating_sub(dock_h + cell_h * KB_ROWS);
        let dock_y = panel_y + cell_h * KB_ROWS;
        let extra_h = (cell_h * 64 / 100).max(56);
        KeyGeom {
            panel_y,
            extra_y: panel_y.saturating_sub(extra_h + 8),
            extra_h,
            dock_y,
            dock_h: h.saturating_sub(dock_y),
            x_off: KB_M,
            gap,
            span,
            cell_h,
        }
    }

    /// Extra-keys row hit test. y in [extra_y, panel_y).
    pub fn extra_key_at(&mut self, g: &KeyGeom, x: usize, y: usize) -> Option<InputEvent> {
        if y < g.extra_y || y >= g.panel_y || x < g.x_off {
            return None;
        }
        let kw = g.span / EXTRA_KEYS.len();
        let k = ((x - g.x_off) / kw).min(EXTRA_KEYS.len() - 1);
        match &EXTRA_KEYS[k].act {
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
    pub fn key_at(&mut self, g: &KeyGeom, x: usize, y: usize) -> Option<InputEvent> {
        if y < g.panel_y || y >= g.dock_y || x < g.x_off {
            return None;
        }
        let xr = x - g.x_off;
        let row = (y - g.panel_y) / g.cell_h;
        match row {
            0 | 1 => {
                let s = self.grids()[row];
                let n = s.len();
                let (cw, pad) = g.grid_row_metrics(n);
                let col = (xr.saturating_sub(pad) / cw).min(n - 1);
                let ch = s.as_bytes()[col] as char;
                self.compose_letter(ch)
            }
            2 => self.row_act(self.row2(), g, xr),
            3 => self.row_act(self.row3(), g, xr),
            _ => None,
        }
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

    fn row_act(&mut self, row: &'static [KeyDef], g: &KeyGeom, xr: usize) -> Option<InputEvent> {
        let kd = weighted_at(row, g, xr);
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

    /// Remember which key the finger just landed on (touch feedback).
    /// Call from the Down path; any lift clears it.
    pub fn press_locate(&mut self, g: &KeyGeom, x: usize, y: usize) {
        self.pressed = self.locate(g, x, y);
    }

    /// Drop the highlight on finger lift; true if a repaint is needed.
    pub fn clear_pressed_if_any(&mut self) -> bool {
        self.pressed.take().is_some()
    }

    pub fn pressed(&self) -> Option<(u8, u8, u8)> {
        self.pressed
    }

    /// (area, row, index) of the key at panel coords — the same walks
    /// key_at uses, index instead of event.
    fn locate(&self, g: &KeyGeom, x: usize, y: usize) -> Option<(u8, u8, u8)> {
        if x < g.x_off {
            return None;
        }
        if y >= g.extra_y && y < g.panel_y {
            let kw = g.span / EXTRA_KEYS.len();
            let k = ((x - g.x_off) / kw).min(EXTRA_KEYS.len() - 1);
            return Some((AREA_EXTRA, 0, k as u8));
        }
        if y < g.panel_y || y >= g.dock_y {
            return None;
        }
        let row = (y - g.panel_y) / g.cell_h;
        let xr = x - g.x_off;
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
                let units: usize = defs.iter().map(|k| k.w).sum();
                let mut acc = 0usize;
                for (i, k) in defs.iter().enumerate() {
                    acc += k.w;
                    if xr < g.span * acc / units {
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

    /// Toggle Chinese Pinyin / English mode (triggered by bottom-left 🌐 Globe key).
    pub fn toggle_pinyin(&mut self) -> bool {
        self.pinyin = !self.pinyin;
        self.pinyin
    }
}

/// The KeyDef covering x-offset `xr` inside a weighted row (each row
/// normalizes its weights to the full span).
pub fn weighted_at(row: &'static [KeyDef], g: &KeyGeom, xr: usize) -> &'static KeyDef {
    let units: usize = row.iter().map(|k| k.w).sum();
    let mut acc = 0usize;
    for k in row {
        acc += k.w;
        if xr < g.span * acc / units {
            return k;
        }
    }
    row.last().unwrap()
}

// ---------------- evdev reader ----------------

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
const EV_ABS: u16 = 3;
const ABS_MT_SLOT: u16 = 0x2f;
const ABS_MT_TRACKING_ID: u16 = 0x39;
const ABS_MT_POSITION_X: u16 = 0x35;
const ABS_MT_POSITION_Y: u16 = 0x36;

pub enum Touch {
    Down(usize, usize), // finger landed (keys fire here, not at lift)
    Tap(usize, usize),  // finger lifted without a drag
    Up,                 // finger lifted after a drag (still ends any hold)
    Drag(isize, isize), // (dy, dx) signed pixel deltas (positive = down / right)
    None,
}

pub struct TouchReader {
    fd: std::fs::File,
    sx: f32,
    sy: f32,
    raw_x: i32,
    raw_y: i32,
    down: bool,
    pending_down: bool,
    /// The y of THIS touch hasn't been seen yet (tracking-id came first):
    /// the first ABS_MT_POSITION_Y anchors start_y, instead of inheriting
    /// the previous touch's position and instantly reading as a 30 px
    /// "drag". Keeps both event orders working — firmware that reports
    /// positions before tracking-id and synthetic frames after it.
    fresh: bool,
    /// A POSITION_Y was already read in the current frame (before its
    /// tracking-id — real firmware order). Lets the tracking-id handler
    /// tell "position seen" (anchor now) from "position pending" (anchor
    /// at the next y, i.e. synthetic-frame order).
    y_in_frame: bool,
    start_y: i32,
    last_y: i32,
    /// X-axis mirror of `fresh`/`y_in_frame` (刀1): the x of THIS touch
    /// anchors at its first POSITION_X, never inheriting the previous
    /// touch's position — both event orders stay safe.
    fresh_x: bool,
    x_in_frame: bool,
    start_x: i32,
    last_x: i32,
    /// Per-frame drag deltas (screen-scaled), flushed into one Drag event
    /// at EV_SYN — a horizontal swipe with zero vertical movement must
    /// still report (the old y-only emission dropped it).
    frame_dy: isize,
    frame_dx: isize,
    dragged: bool,
    screen_w: i32,
    screen_h: i32,
}

impl TouchReader {
    pub fn open(path: &str, screen_w: i32, screen_h: i32) -> Option<TouchReader> {
        let fd = OpenOptions::new().read(true).open(path).ok()?;
        // The touch controller reports its native per-axis range; scale to
        // actual fb size. Divisors are panel data ([panel] touch_max_*,
        // D14 — no default; only this device-path fn touches hwd, host
        // tests never construct a TouchReader).
        let p = &hwd::load_or_exit().panel;
        Some(TouchReader {
            fd,
            sx: screen_w as f32 / p.touch_max_x as f32,
            sy: screen_h as f32 / p.touch_max_y as f32,
            raw_x: 0,
            raw_y: 0,
            down: false,
            pending_down: false,
            fresh: false,
            y_in_frame: false,
            start_y: 0,
            last_y: 0,
            fresh_x: false,
            x_in_frame: false,
            start_x: 0,
            last_x: 0,
            frame_dy: 0,
            frame_dx: 0,
            dragged: false,
            screen_w,
            screen_h,
        })
    }

    pub fn raw_fd(&self) -> i32 {
        self.fd.as_raw_fd()
    }

    pub fn poll(&mut self) -> Touch {
        let mut buf = [0u8; 24 * 8];
        let n = match self.fd.read(&mut buf) {
            Ok(n) => n,
            Err(_) => return Touch::None,
        };
        let mut out = Touch::None;
        for chunk in buf[..n].as_chunks::<24>().0 {
            let ev = unsafe { std::ptr::read_unaligned(chunk.as_ptr() as *const input_event) };
            match (ev.type_, ev.code) {
                (EV_ABS, ABS_MT_SLOT) => {
                    if ev.value != 0 {
                        return Touch::None; // multi-touch: bail on this frame
                    }
                }
                (EV_ABS, ABS_MT_TRACKING_ID) => {
                    if ev.value == -1 {
                        if std::env::var("AGINX_TERM_DEBUG").is_ok() {
                            eprintln!("aginx-term: lift: down={} dragged={}", self.down, self.dragged);
                        }
                        // finger up — ALWAYS reported (hold-repeat cleanup
                        // depends on it, even when the gesture was a drag)
                        self.pending_down = false;
                        if self.down && !self.dragged {
                            let x = (self.raw_x as f32 * self.sx) as usize;
                            let y = (self.raw_y as f32 * self.sy) as usize;
                            out = Touch::Tap(
                                x.min(self.screen_w as usize - 1),
                                y.min(self.screen_h as usize - 1),
                            );
                        } else if self.down {
                            out = Touch::Up;
                        }
                        self.down = false;
                        self.dragged = false;
                    } else {
                        self.down = true;
                        self.dragged = false;
                        self.pending_down = true;
                        // Anchor start_y for the drag threshold. Real
                        // firmware reports position before tracking-id, so
                        // raw_y is this touch's; synthetic frames put
                        // tracking-id first and raw_y is the PREVIOUS
                        // touch's position — anchoring from it would read
                        // as an instant 30 px drag and kill the tap.
                        if self.y_in_frame {
                            self.start_y = self.raw_y;
                            self.last_y = self.raw_y;
                            self.fresh = false;
                        } else {
                            self.fresh = true; // first y anchors
                        }
                        // X anchor mirrors the y_in_frame/fresh pair above.
                        if self.x_in_frame {
                            self.start_x = self.raw_x;
                            self.last_x = self.raw_x;
                            self.fresh_x = false;
                        } else {
                            self.fresh_x = true; // first x anchors
                        }
                    }
                }
                (EV_ABS, ABS_MT_POSITION_X) => {
                    self.raw_x = ev.value;
                    self.x_in_frame = true;
                    if self.fresh_x {
                        // first x of this touch: anchor, no drag judgment
                        self.fresh_x = false;
                        self.start_x = ev.value;
                        self.last_x = ev.value;
                    } else if self.down {
                        if (self.raw_x - self.start_x).abs() > 30 {
                            self.dragged = true;
                        }
                        if self.dragged {
                            let dx = self.raw_x - self.last_x;
                            if dx != 0 {
                                self.frame_dx = self
                                    .frame_dx
                                    .saturating_add((dx as f32 * self.sx) as isize);
                                self.last_x = self.raw_x;
                            }
                        }
                    }
                }
                (EV_ABS, ABS_MT_POSITION_Y) => {
                    self.raw_y = ev.value;
                    self.y_in_frame = true;
                    if self.fresh {
                        // first y of this touch: anchor, no drag judgment
                        self.fresh = false;
                        self.start_y = ev.value;
                        self.last_y = ev.value;
                    } else if self.down {
                        if (self.raw_y - self.start_y).abs() > 30 {
                            self.dragged = true;
                        }
                        if self.dragged {
                            let dy = self.raw_y - self.last_y;
                            if dy != 0 {
                                self.frame_dy = self
                                    .frame_dy
                                    .saturating_add((dy as f32 * self.sy) as isize);
                                self.last_y = self.raw_y;
                            }
                        }
                    }
                }
                (EV_SYN, _) => {
                    // coords for this frame are settled: report the press
                    if self.pending_down && self.down {
                        self.pending_down = false;
                        let x = (self.raw_x as f32 * self.sx) as usize;
                        let y = (self.raw_y as f32 * self.sy) as usize;
                        out = Touch::Down(
                            x.min(self.screen_w as usize - 1),
                            y.min(self.screen_h as usize - 1),
                        );
                    }
                    // 刀1: both axes flush at the frame boundary. Batches
                    // that pile up during a decode merge via the Drag(prev)
                    // arm — same accumulate rule as the old y-only path, so
                    // scroll totals are unchanged.
                    if self.dragged && (self.frame_dy != 0 || self.frame_dx != 0) {
                        let (dy, dx) = (self.frame_dy, self.frame_dx);
                        self.frame_dy = 0;
                        self.frame_dx = 0;
                        out = match out {
                            Touch::Drag(pdy, pdx) => Touch::Drag(
                                pdy.saturating_add(dy),
                                pdx.saturating_add(dx),
                            ),
                            _ => Touch::Drag(dy, dx),
                        };
                    }
                    self.y_in_frame = false; // frame boundary
                    self.x_in_frame = false;
                }
                _ => {}
            }
        }
        out
    }
}

// ---------------- key events (power / volume) ----------------

const EV_KEY: u16 = 1;
pub const KEY_POWER: u16 = 116;

/// Non-touch key events from one evdev node ([input.term] power_device,
/// D14). On the first target it is the SoC's pon block carrying power +
/// volume-down; we only act on KEY_POWER, whose presence in the node's KEY
/// bitmap was confirmed via /proc/bus/input (2026-08-31). pon has no EV_REP,
/// so every event is a clean press (1) or release (0) — value 2 autorepeat
/// never appears.
pub struct KeyReader {
    fd: std::fs::File,
}

impl KeyReader {
    pub fn open(path: &str) -> Option<KeyReader> {
        Some(KeyReader {
            fd: OpenOptions::new().read(true).open(path).ok()?,
        })
    }

    pub fn raw_fd(&self) -> i32 {
        self.fd.as_raw_fd()
    }

    pub fn poll(&mut self) -> Vec<(u16, bool)> {
        let mut buf = [0u8; 24 * 8];
        let n = match self.fd.read(&mut buf) {
            Ok(n) => n,
            Err(_) => return Vec::new(),
        };
        let mut out = Vec::new();
        for chunk in buf[..n].as_chunks::<24>().0 {
            let ev = unsafe { std::ptr::read_unaligned(chunk.as_ptr() as *const input_event) };
            if ev.type_ == EV_KEY && (ev.value == 0 || ev.value == 1) {
                out.push((ev.code, ev.value == 1));
            }
        }
        out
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
}
