// vte -> cell grid. Full xterm-256color + 24-bit truecolor terminal state
// machine for modern TUIs (Grok, Claude Code, Codex, shell):
// - Proper DECAWM `wrap_pending` reset on all cursor/erase/scroll operations
// - Full SGR parser (16-color, 256-color, 24-bit RGB fg/bg, bold/dim/underline/inverse/italic,
//   semicolon and colon subparameter forms)
// - Alternate screen buffer (?47 / ?1047 / ?1049), synchronized output (?2026),
//   SGR mouse tracking (?1000/?1002/?1003/?1006), bracketed paste (?2004)
// - Safe wide-char (CJK/emoji) & zero-width (combining/VS16/ZWJ) handling

pub const DEFAULT_FG: u32 = 0x00E6_EDF3;
pub const DEFAULT_BG: u32 = 0x000D_1117;

pub const ATTR_BOLD: u8 = 1 << 0;
pub const ATTR_DIM: u8 = 1 << 1;
pub const ATTR_UNDERLINE: u8 = 1 << 2;
pub const ATTR_INVERSE: u8 = 1 << 3;
pub const ATTR_ITALIC: u8 = 1 << 4;

/// Trailing half of a wide (2-cell) glyph — the leading cell holds the real
/// char; the renderer skips this sentinel and draws across both cells.
pub const WIDE_TAIL: char = '\0';

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell {
    pub ch: char,
    pub fg: u32,
    pub bg: u32,
    pub attrs: u8,
}

impl Default for Cell {
    fn default() -> Self {
        Cell {
            ch: ' ',
            fg: DEFAULT_FG,
            bg: DEFAULT_BG,
            attrs: 0,
        }
    }
}

#[derive(Clone)]
struct SavedCursor {
    x: usize,
    y: usize,
    fg: u32,
    bg: u32,
    attrs: u8,
}

struct SavedScreen {
    grid: Vec<Cell>,
    rows: usize,
    cols: usize,
    cursor_x: usize,
    cursor_y: usize,
    saved: SavedCursor,
    fg: u32,
    bg: u32,
    attrs: u8,
    scroll_top: usize,
    scroll_bot: usize,
    wrap_pending: bool,
}

pub struct Term {
    pub cols: usize,
    pub rows: usize,
    grid: Vec<Cell>,
    back: Vec<Vec<Cell>>,
    back_top: usize, // next write slot in the ring
    back_len: usize, // lines stored
    back_cap: usize,
    pub cursor_x: usize,
    pub cursor_y: usize,
    saved: SavedCursor,
    pub cursor_visible: bool,
    /// DECCKM (?1): child wants SS3 arrows (ESC O A), not CSI (ESC [ A).
    pub app_cursor: bool,
    /// DECAWM (?7): auto-wrap at right margin (default true).
    pub auto_wrap: bool,
    /// Mouse reporting (?1000/?1002/?1003) and SGR encoding (?1006).
    pub mouse_tracking: bool,
    pub mouse_sgr: bool,
    /// Bracketed paste (?2004).
    pub bracketed_paste: bool,
    /// Synchronized output (?2026): child is mid-frame; defer present until ?2026l.
    pub sync_output: bool,
    alt_active: bool,
    saved_primary: Option<SavedScreen>,
    fg: u32,
    bg: u32,
    attrs: u8,
    last_char: Option<char>,
    scroll_top: usize,
    scroll_bot: usize, // exclusive
    pub view_offset: usize, // lines scrolled back (0 = live)
    pub dirty: bool,
    row_dirty: Vec<bool>,
    wrap_pending: bool,
}

/// Clean high-contrast dark-theme ANSI 16-color palette (OLED friendly).
const ANSI16: [u32; 16] = [
    0x0016_1B22, // 0 black
    0x00F8_5149, // 1 red
    0x003F_B950, // 2 green
    0x00E3_B341, // 3 yellow
    0x0058_A6FF, // 4 blue
    0x00BC_8CFF, // 5 magenta
    0x0039_C5CF, // 6 cyan
    0x00C9_D1D9, // 7 white
    0x006E_7681, // 8 bright black (muted gray)
    0x00FF_7B72, // 9 bright red
    0x0056_D364, // 10 bright green
    0x00F2_CC60, // 11 bright yellow
    0x0079_C0FF, // 12 bright blue
    0x00D2_A8FF, // 13 bright magenta
    0x0056_D4DD, // 14 bright cyan
    0x00F0_F6FC, // 15 bright white
];

fn xterm_256(idx: u16) -> u32 {
    if idx < 16 {
        return ANSI16[idx as usize];
    }
    if idx < 232 {
        const LEVELS: [u32; 6] = [0, 95, 135, 175, 215, 255];
        let v = (idx - 16) as usize;
        let r = LEVELS[v / 36];
        let g = LEVELS[(v / 6) % 6];
        let b = LEVELS[v % 6];
        return (r << 16) | (g << 8) | b;
    }
    let grey = (8 + (idx.min(255) - 232) * 10) as u32;
    (grey << 16) | (grey << 8) | grey
}

impl Term {
    pub fn new(cols: usize, rows: usize) -> Term {
        let cols = cols.max(1);
        let rows = rows.max(1);
        Term {
            cols,
            rows,
            grid: vec![Cell::default(); cols * rows],
            back: Vec::new(),
            back_top: 0,
            back_len: 0,
            back_cap: 500,
            cursor_x: 0,
            cursor_y: 0,
            saved: SavedCursor {
                x: 0,
                y: 0,
                fg: DEFAULT_FG,
                bg: DEFAULT_BG,
                attrs: 0,
            },
            cursor_visible: true,
            app_cursor: false,
            auto_wrap: true,
            mouse_tracking: false,
            mouse_sgr: false,
            bracketed_paste: false,
            sync_output: false,
            alt_active: false,
            saved_primary: None,
            fg: DEFAULT_FG,
            bg: DEFAULT_BG,
            attrs: 0,
            last_char: None,
            scroll_top: 0,
            scroll_bot: rows,
            view_offset: 0,
            dirty: true,
            row_dirty: vec![true; rows],
            wrap_pending: false,
        }
    }

    pub fn is_alt_screen(&self) -> bool {
        self.alt_active
    }

    /// Background color of the top-left cell (or default) so outer margins blend cleanly
    /// with full-screen TUIs like Grok (#141414) or shell (#0D1117).
    pub fn canvas_bg(&self) -> u32 {
        self.grid.first().map(|c| c.bg).unwrap_or(DEFAULT_BG)
    }

    fn blank_cell(&self) -> Cell {
        Cell {
            ch: ' ',
            fg: self.fg,
            bg: self.bg,
            attrs: 0,
        }
    }

    pub fn row_dirty(&self) -> &[bool] {
        &self.row_dirty
    }

    pub fn clear_row_dirty(&mut self) {
        for r in &mut self.row_dirty {
            *r = false;
        }
    }

    pub fn mark_all(&mut self) {
        for r in &mut self.row_dirty {
            *r = true;
        }
        self.dirty = true;
    }

    pub fn mark_row(&mut self, y: usize) {
        if y < self.rows {
            self.row_dirty[y] = true;
            self.dirty = true;
        }
    }

    /// Resize the visible grid when the keyboard shows/hides. Growing pads
    /// with blanks at the bottom; shrinking shifts the top lines into
    /// scrollback on the primary screen (capped so the cursor stays on screen).
    pub fn resize_rows(&mut self, new_rows: usize) {
        let new_rows = new_rows.max(1);
        if new_rows == self.rows {
            return;
        }
        if new_rows < self.rows {
            if self.alt_active {
                self.grid.truncate(self.cols * new_rows);
                self.cursor_y = self.cursor_y.min(new_rows - 1);
            } else {
                let shift = (self.rows - new_rows).min(self.cursor_y);
                for i in 0..shift {
                    let line: Vec<Cell> = self.line(i).to_vec();
                    self.push_scrollback(&line);
                }
                for y in 0..self.rows - shift {
                    for x in 0..self.cols {
                        self.grid[y * self.cols + x] = self.grid[(y + shift) * self.cols + x];
                    }
                }
                self.grid.truncate(self.cols * new_rows);
                self.cursor_y -= shift;
            }
        } else {
            self.grid.resize(self.cols * new_rows, Cell::default());
        }
        self.rows = new_rows;
        self.scroll_top = 0;
        self.scroll_bot = new_rows;
        self.view_offset = 0;
        self.wrap_pending = false;
        self.row_dirty = vec![true; new_rows];
        self.dirty = true;
    }

    /// New output while scrolled back: jump to the live edge.
    pub fn jump_live(&mut self) {
        if self.view_offset > 0 {
            self.view_offset = 0;
            self.mark_all();
        }
    }

    fn line(&self, y: usize) -> &[Cell] {
        &self.grid[y * self.cols..(y + 1) * self.cols]
    }

    fn push_scrollback(&mut self, line: &[Cell]) {
        if self.alt_active {
            return;
        }
        let v = line.to_vec();
        if self.back_len < self.back_cap {
            self.back.push(v);
            self.back_len += 1;
            self.back_top = self.back_len % self.back_cap;
        } else {
            self.back[self.back_top] = v;
            self.back_top = (self.back_top + 1) % self.back_cap;
        }
    }

    /// Historical line `i` where 0 = oldest stored.
    fn back_line(&self, i: usize) -> &[Cell] {
        let idx = (self.back_top + self.back_cap + i - self.back_len) % self.back_cap;
        &self.back[idx]
    }

    pub fn scroll_view(&mut self, delta: isize) {
        if self.alt_active {
            return;
        }
        let max = self.back_len as isize;
        let v = (self.view_offset as isize + delta).clamp(0, max);
        self.view_offset = v as usize;
        self.mark_all();
    }

    /// Rendered row: scrollback when view_offset > 0, else live grid.
    pub fn render_line(&self, y: usize) -> Vec<Cell> {
        if self.view_offset == 0 || self.alt_active {
            return self.line(y).to_vec();
        }
        let shift = self.view_offset as isize - y as isize;
        if shift > 0 && (shift as usize) <= self.back_len {
            let mut row = self.back_line(self.back_len - shift as usize).to_vec();
            row.resize(self.cols, Cell::default());
            row
        } else {
            let gy = (y as isize - self.view_offset as isize).max(0) as usize;
            self.line(gy.min(self.rows - 1)).to_vec()
        }
    }

    fn blank_line(&mut self, y: usize) {
        let blank = self.blank_cell();
        for x in 0..self.cols {
            self.grid[y * self.cols + x] = blank;
        }
        self.row_dirty[y] = true;
        self.dirty = true;
    }

    fn clear_cell_safe(&mut self, y: usize, x: usize) {
        if y >= self.rows || x >= self.cols {
            return;
        }
        let blank = self.blank_cell();
        let ch = self.grid[y * self.cols + x].ch;
        if ch == WIDE_TAIL && x > 0 {
            self.grid[y * self.cols + x - 1] = blank;
        } else if crate::cjk::char_width(ch) == 2 && x + 1 < self.cols {
            self.grid[y * self.cols + x + 1] = blank;
        }
        self.grid[y * self.cols + x] = blank;
    }

    fn clear_range_safe(&mut self, y: usize, x_start: usize, x_end: usize) {
        if y >= self.rows || x_start >= x_end {
            return;
        }
        let x_end = x_end.min(self.cols);
        let blank = self.blank_cell();
        if self.grid[y * self.cols + x_start].ch == WIDE_TAIL && x_start > 0 {
            self.grid[y * self.cols + x_start - 1] = blank;
        }
        if x_end < self.cols && self.grid[y * self.cols + x_end].ch == WIDE_TAIL {
            self.grid[y * self.cols + x_end] = blank;
        }
        for x in x_start..x_end {
            self.grid[y * self.cols + x] = blank;
        }
        self.row_dirty[y] = true;
        self.dirty = true;
    }

    fn enter_alt_screen(&mut self, save_cursor: bool) {
        if self.alt_active {
            return;
        }
        if save_cursor {
            self.save_cursor();
        }
        self.saved_primary = Some(SavedScreen {
            grid: std::mem::replace(&mut self.grid, vec![Cell::default(); self.cols * self.rows]),
            rows: self.rows,
            cols: self.cols,
            cursor_x: self.cursor_x,
            cursor_y: self.cursor_y,
            saved: self.saved.clone(),
            fg: self.fg,
            bg: self.bg,
            attrs: self.attrs,
            scroll_top: self.scroll_top,
            scroll_bot: self.scroll_bot,
            wrap_pending: self.wrap_pending,
        });
        self.alt_active = true;
        self.cursor_x = 0;
        self.cursor_y = 0;
        self.scroll_top = 0;
        self.scroll_bot = self.rows;
        self.view_offset = 0;
        self.wrap_pending = false;
        self.mark_all();
    }

    fn leave_alt_screen(&mut self, restore_cursor: bool) {
        if !self.alt_active {
            return;
        }
        self.alt_active = false;
        if let Some(prev) = self.saved_primary.take() {
            if prev.cols == self.cols && prev.rows == self.rows {
                self.grid = prev.grid;
            } else {
                self.grid = vec![Cell::default(); self.cols * self.rows];
                let copy_r = prev.rows.min(self.rows);
                let copy_c = prev.cols.min(self.cols);
                for y in 0..copy_r {
                    for x in 0..copy_c {
                        self.grid[y * self.cols + x] = prev.grid[y * prev.cols + x];
                    }
                }
            }
            self.cursor_x = prev.cursor_x.min(self.cols - 1);
            self.cursor_y = prev.cursor_y.min(self.rows - 1);
            self.saved = prev.saved;
            self.fg = prev.fg;
            self.bg = prev.bg;
            self.attrs = prev.attrs;
            self.scroll_top = prev.scroll_top.min(self.rows - 1);
            self.scroll_bot = prev.scroll_bot.min(self.rows).max(self.scroll_top + 1);
            self.wrap_pending = prev.wrap_pending;
        }
        if restore_cursor {
            self.restore_cursor();
        }
        self.view_offset = 0;
        self.mark_all();
    }

    fn save_cursor(&mut self) {
        self.saved = SavedCursor {
            x: self.cursor_x,
            y: self.cursor_y,
            fg: self.fg,
            bg: self.bg,
            attrs: self.attrs,
        };
    }

    fn restore_cursor(&mut self) {
        self.cursor_x = self.saved.x.min(self.cols - 1);
        self.cursor_y = self.saved.y.min(self.rows - 1);
        self.fg = self.saved.fg;
        self.bg = self.saved.bg;
        self.attrs = self.saved.attrs;
        self.wrap_pending = false;
    }

    fn scroll_up_region(&mut self) {
        if self.scroll_top == 0 && self.scroll_bot == self.rows && !self.alt_active {
            let first: Vec<Cell> = self.line(0).to_vec();
            self.push_scrollback(&first);
        }
        for y in self.scroll_top..self.scroll_bot.saturating_sub(1) {
            for x in 0..self.cols {
                self.grid[y * self.cols + x] = self.grid[(y + 1) * self.cols + x];
            }
        }
        self.blank_line(self.scroll_bot - 1);
        self.mark_all();
    }

    fn scroll_down_region(&mut self) {
        for y in (self.scroll_top + 1..self.scroll_bot).rev() {
            for x in 0..self.cols {
                self.grid[y * self.cols + x] = self.grid[(y - 1) * self.cols + x];
            }
        }
        self.blank_line(self.scroll_top);
        self.mark_all();
    }

    fn newline(&mut self) {
        self.row_dirty[self.cursor_y] = true;
        if self.cursor_y + 1 == self.scroll_bot {
            self.scroll_up_region();
        } else if self.cursor_y + 1 < self.rows {
            self.cursor_y += 1;
            self.row_dirty[self.cursor_y] = true;
        }
        self.dirty = true;
    }

    fn put(&mut self, ch: char) {
        let cw = crate::cjk::char_width(ch);
        // Zero-width characters (combining marks, VS16 U+FE0F, ZWJ U+200D, soft hyphen):
        // do NOT overwrite the next cell or advance the cursor.
        if cw == 0 {
            return;
        }
        self.last_char = Some(ch);

        if self.wrap_pending {
            self.wrap_pending = false;
            if self.auto_wrap {
                self.cursor_x = 0;
                self.newline();
            }
        }

        let wide = cw == 2;
        if wide && self.cursor_x + 2 > self.cols {
            if self.auto_wrap {
                self.clear_cell_safe(self.cursor_y, self.cursor_x);
                self.row_dirty[self.cursor_y] = true;
                self.cursor_x = 0;
                self.newline();
            } else {
                return;
            }
        }

        let y = self.cursor_y;
        let x = self.cursor_x;
        let cell = Cell {
            ch,
            fg: self.fg,
            bg: self.bg,
            attrs: self.attrs,
        };

        // Clean up any wide-character halves orphaned by overwriting `x` (or `x+1` for wide).
        if self.grid[y * self.cols + x].ch == WIDE_TAIL && x > 0 {
            self.grid[y * self.cols + x - 1] = self.blank_cell();
        }
        if crate::cjk::char_width(self.grid[y * self.cols + x].ch) == 2 && x + 1 < self.cols {
            self.grid[y * self.cols + x + 1] = self.blank_cell();
        }
        if wide && x + 1 < self.cols {
            if crate::cjk::char_width(self.grid[y * self.cols + x + 1].ch) == 2
                && x + 2 < self.cols
            {
                self.grid[y * self.cols + x + 2] = self.blank_cell();
            }
        }

        self.grid[y * self.cols + x] = cell;
        self.row_dirty[y] = true;
        if wide {
            if x + 1 < self.cols {
                self.grid[y * self.cols + x + 1] = Cell {
                    ch: WIDE_TAIL,
                    fg: self.fg,
                    bg: self.bg,
                    attrs: self.attrs,
                };
            }
            if x + 2 >= self.cols {
                self.cursor_x = self.cols - 1;
                self.wrap_pending = true;
            } else {
                self.cursor_x = x + 2;
            }
        } else if x + 1 >= self.cols {
            self.wrap_pending = true;
        } else {
            self.cursor_x = x + 1;
        }
    }

    fn apply_sgr(&mut self, params: &vte::Params) {
        let mut it = params.iter();
        let mut any = false;
        while let Some(sub) = it.next() {
            any = true;
            let code = sub[0];
            match code {
                0 => {
                    self.fg = DEFAULT_FG;
                    self.bg = DEFAULT_BG;
                    self.attrs = 0;
                }
                1 => self.attrs |= ATTR_BOLD,
                2 => self.attrs |= ATTR_DIM,
                3 => self.attrs |= ATTR_ITALIC,
                4 => self.attrs |= ATTR_UNDERLINE,
                7 => self.attrs |= ATTR_INVERSE,
                22 => self.attrs &= !(ATTR_BOLD | ATTR_DIM),
                23 => self.attrs &= !ATTR_ITALIC,
                24 => self.attrs &= !ATTR_UNDERLINE,
                27 => self.attrs &= !ATTR_INVERSE,
                30..=37 => self.fg = ANSI16[(code - 30) as usize],
                39 => self.fg = DEFAULT_FG,
                40..=47 => self.bg = ANSI16[(code - 40) as usize],
                49 => self.bg = DEFAULT_BG,
                90..=97 => self.fg = ANSI16[(code - 90 + 8) as usize],
                100..=107 => self.bg = ANSI16[(code - 100 + 8) as usize],
                38 | 48 | 58 => {
                    // Extended color: 38 = fg, 48 = bg, 58 = underline color (consume & ignore).
                    // Supports both colon subparams (`38:2::R:G:B` / `38:5:N`) and standard
                    // semicolon params (`38;2;R;G;B` / `38;5;N`).
                    let parsed = if sub.len() >= 2 {
                        match sub[1] {
                            5 if sub.len() >= 3 => Some(xterm_256(sub[2])),
                            2 if sub.len() >= 6 => Some(rgb_u32(sub[3], sub[4], sub[5])),
                            2 if sub.len() >= 5 => Some(rgb_u32(sub[2], sub[3], sub[4])),
                            _ => None,
                        }
                    } else {
                        match it.next().and_then(|s| s.first().copied()) {
                            Some(5) => {
                                let idx = it.next().and_then(|s| s.first().copied()).unwrap_or(0);
                                Some(xterm_256(idx))
                            }
                            Some(2) => {
                                let r = it.next().and_then(|s| s.first().copied()).unwrap_or(0);
                                let g = it.next().and_then(|s| s.first().copied()).unwrap_or(0);
                                let b = it.next().and_then(|s| s.first().copied()).unwrap_or(0);
                                Some(rgb_u32(r, g, b))
                            }
                            _ => None,
                        }
                    };
                    if let Some(color) = parsed {
                        if code == 38 {
                            self.fg = color;
                        } else if code == 48 {
                            self.bg = color;
                        }
                    }
                }
                59 => {} // default underline color
                _ => {}
            }
        }
        if !any {
            self.fg = DEFAULT_FG;
            self.bg = DEFAULT_BG;
            self.attrs = 0;
        }
    }

    fn csi(&mut self, params: &vte::Params, intermediates: &[u8], action: char) {
        let old_y = self.cursor_y;
        let p = |i: usize, d: usize| -> usize {
            params
                .iter()
                .nth(i)
                .and_then(|s| s.first().copied())
                .filter(|&v| v != 0)
                .map(|v| v as usize)
                .unwrap_or(d)
        };
        let p_raw = |i: usize, d: usize| -> usize {
            params
                .iter()
                .nth(i)
                .and_then(|s| s.first().copied())
                .map(|v| v as usize)
                .unwrap_or(d)
        };

        // Private / non-standard CSI sequences (`?`, `>`, `<`, `!`, `=`)
        if !intermediates.is_empty() {
            if intermediates == [b'?'] && (action == 'h' || action == 'l') {
                let on = action == 'h';
                for sub in params.iter() {
                    for &v in sub {
                        match v {
                            1 => self.app_cursor = on,
                            7 => self.auto_wrap = on,
                            25 => {
                                self.cursor_visible = on;
                                self.mark_row(self.cursor_y);
                            }
                            47 | 1047 => {
                                if on {
                                    self.enter_alt_screen(false);
                                } else {
                                    self.leave_alt_screen(false);
                                }
                            }
                            1049 => {
                                if on {
                                    self.enter_alt_screen(true);
                                } else {
                                    self.leave_alt_screen(true);
                                }
                            }
                            1000 | 1002 | 1003 => self.mouse_tracking = on,
                            1006 => self.mouse_sgr = on,
                            2004 => self.bracketed_paste = on,
                            2026 => self.sync_output = on,
                            _ => {}
                        }
                    }
                }
            }
            return;
        }

        // In VT100/xterm, every cursor-moving, editing, erasing, or scrolling CSI clears
        // DECAWM `wrap_pending`. Failing to clear it shifts the first char after a full-width
        // row + CSI H down onto the wrong line!
        match action {
            'A' => {
                self.cursor_y = self.cursor_y.saturating_sub(p(0, 1));
                self.wrap_pending = false;
            }
            'B' | 'e' => {
                self.cursor_y = (self.cursor_y + p(0, 1)).min(self.rows - 1);
                self.wrap_pending = false;
            }
            'C' | 'a' => {
                self.cursor_x = (self.cursor_x + p(0, 1)).min(self.cols - 1);
                self.wrap_pending = false;
            }
            'D' => {
                self.cursor_x = self.cursor_x.saturating_sub(p(0, 1));
                self.wrap_pending = false;
            }
            'E' => {
                self.cursor_y = (self.cursor_y + p(0, 1)).min(self.rows - 1);
                self.cursor_x = 0;
                self.wrap_pending = false;
            }
            'F' => {
                self.cursor_y = self.cursor_y.saturating_sub(p(0, 1));
                self.cursor_x = 0;
                self.wrap_pending = false;
            }
            'G' | '`' => {
                self.cursor_x = p(0, 1).saturating_sub(1).min(self.cols - 1);
                self.wrap_pending = false;
            }
            'H' | 'f' => {
                self.cursor_y = p(0, 1).saturating_sub(1).min(self.rows - 1);
                self.cursor_x = p(1, 1).saturating_sub(1).min(self.cols - 1);
                self.wrap_pending = false;
            }
            'd' => {
                self.cursor_y = p(0, 1).saturating_sub(1).min(self.rows - 1);
                self.wrap_pending = false;
            }
            'Z' => {
                let n = p(0, 1);
                for _ in 0..n {
                    if self.cursor_x == 0 {
                        break;
                    }
                    self.cursor_x = ((self.cursor_x - 1) / 8) * 8;
                }
                self.wrap_pending = false;
            }
            'J' => {
                self.wrap_pending = false;
                match p_raw(0, 0) {
                    0 => {
                        self.clear_range_safe(self.cursor_y, self.cursor_x, self.cols);
                        for y in self.cursor_y + 1..self.rows {
                            self.blank_line(y);
                        }
                    }
                    1 => {
                        for y in 0..self.cursor_y {
                            self.blank_line(y);
                        }
                        self.clear_range_safe(self.cursor_y, 0, self.cursor_x + 1);
                    }
                    2 => {
                        for y in 0..self.rows {
                            self.blank_line(y);
                        }
                    }
                    3 => {
                        for y in 0..self.rows {
                            self.blank_line(y);
                        }
                        self.back.clear();
                        self.back_top = 0;
                        self.back_len = 0;
                        self.view_offset = 0;
                    }
                    _ => {}
                }
            }
            'K' => {
                self.wrap_pending = false;
                match p_raw(0, 0) {
                    0 => self.clear_range_safe(self.cursor_y, self.cursor_x, self.cols),
                    1 => self.clear_range_safe(self.cursor_y, 0, self.cursor_x + 1),
                    2 => self.blank_line(self.cursor_y),
                    _ => {}
                }
            }
            'L' => {
                self.wrap_pending = false;
                if self.cursor_y >= self.scroll_top && self.cursor_y < self.scroll_bot {
                    let n = p(0, 1).min(self.scroll_bot - self.cursor_y);
                    for _ in 0..n {
                        for y in (self.cursor_y + 1..self.scroll_bot).rev() {
                            for x in 0..self.cols {
                                self.grid[y * self.cols + x] = self.grid[(y - 1) * self.cols + x];
                            }
                        }
                        self.blank_line(self.cursor_y);
                    }
                }
            }
            'M' => {
                self.wrap_pending = false;
                if self.cursor_y >= self.scroll_top && self.cursor_y < self.scroll_bot {
                    let n = p(0, 1).min(self.scroll_bot - self.cursor_y);
                    for _ in 0..n {
                        for y in self.cursor_y..self.scroll_bot - 1 {
                            for x in 0..self.cols {
                                self.grid[y * self.cols + x] = self.grid[(y + 1) * self.cols + x];
                            }
                        }
                        self.blank_line(self.scroll_bot - 1);
                    }
                }
            }
            '@' => {
                // ICH: Insert Blank Characters at cursor, shifting right.
                self.wrap_pending = false;
                let y = self.cursor_y;
                let n = p(0, 1).min(self.cols - self.cursor_x);
                let blank = self.blank_cell();
                if self.grid[y * self.cols + self.cursor_x].ch == WIDE_TAIL && self.cursor_x > 0 {
                    self.grid[y * self.cols + self.cursor_x - 1] = blank;
                }
                for x in (self.cursor_x + n..self.cols).rev() {
                    self.grid[y * self.cols + x] = self.grid[y * self.cols + x - n];
                }
                for x in self.cursor_x..self.cursor_x + n {
                    self.grid[y * self.cols + x] = blank;
                }
                if self.cols > 0
                    && crate::cjk::char_width(self.grid[y * self.cols + self.cols - 1].ch) == 2
                {
                    self.grid[y * self.cols + self.cols - 1] = blank;
                }
            }
            'P' => {
                // DCH: Delete Characters at cursor, shifting left.
                self.wrap_pending = false;
                let y = self.cursor_y;
                let n = p(0, 1).min(self.cols - self.cursor_x);
                let blank = self.blank_cell();
                if self.grid[y * self.cols + self.cursor_x].ch == WIDE_TAIL && self.cursor_x > 0 {
                    self.grid[y * self.cols + self.cursor_x - 1] = blank;
                }
                for x in self.cursor_x..self.cols {
                    self.grid[y * self.cols + x] = if x + n < self.cols {
                        self.grid[y * self.cols + x + n]
                    } else {
                        blank
                    };
                }
                if self.grid[y * self.cols + self.cursor_x].ch == WIDE_TAIL {
                    self.grid[y * self.cols + self.cursor_x] = blank;
                }
            }
            'b' => {
                // REP: Repeat preceding graphic character `n` times.
                if let Some(ch) = self.last_char {
                    let n = p(0, 1).min(self.cols * self.rows);
                    for _ in 0..n {
                        self.put(ch);
                    }
                }
            }
            'S' => {
                self.wrap_pending = false;
                for _ in 0..p(0, 1) {
                    self.scroll_up_region();
                }
            }
            'T' => {
                self.wrap_pending = false;
                for _ in 0..p(0, 1) {
                    self.scroll_down_region();
                }
            }
            'X' => {
                self.wrap_pending = false;
                let n = p(0, 1).min(self.cols - self.cursor_x);
                self.clear_range_safe(self.cursor_y, self.cursor_x, self.cursor_x + n);
            }
            'r' => {
                let top = p(0, 1).saturating_sub(1);
                let bot = p(1, self.rows).min(self.rows);
                if top < bot {
                    self.scroll_top = top;
                    self.scroll_bot = bot;
                }
                self.cursor_x = 0;
                self.cursor_y = 0;
                self.wrap_pending = false;
            }
            's' => self.save_cursor(),
            'u' => self.restore_cursor(),
            'm' => self.apply_sgr(params),
            _ => {}
        }

        match action {
            'J' | 'L' | 'M' | 'S' | 'T' | 'r' => self.mark_all(),
            'K' | 'P' | '@' | 'X' => self.mark_row(self.cursor_y),
            _ => {
                self.mark_row(old_y);
                self.mark_row(self.cursor_y);
            }
        }
        self.dirty = true;
    }
}

#[inline]
fn rgb_u32(r: u16, g: u16, b: u16) -> u32 {
    (((r & 0xFF) as u32) << 16) | (((g & 0xFF) as u32) << 8) | ((b & 0xFF) as u32)
}

impl vte::Perform for Term {
    fn print(&mut self, ch: char) {
        self.put(ch);
        self.dirty = true;
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            b'\n' | 0x0b | 0x0c => {
                self.newline();
                self.wrap_pending = false;
            }
            b'\r' => {
                self.cursor_x = 0;
                self.wrap_pending = false;
            }
            0x08 => {
                if self.wrap_pending {
                    self.wrap_pending = false;
                } else {
                    self.cursor_x = self.cursor_x.saturating_sub(1);
                }
            }
            b'\t' => {
                let next = (self.cursor_x / 8 + 1) * 8;
                self.cursor_x = next.min(self.cols - 1);
                self.wrap_pending = false;
            }
            _ => {}
        }
        let y = self.cursor_y;
        self.mark_row(y);
    }

    fn hook(&mut self, _p: &vte::Params, _i: &[u8], _ignore: bool, _a: char) {}
    fn unhook(&mut self) {}
    fn osc_dispatch(&mut self, _p: &[&[u8]], _bell: bool) {}

    fn csi_dispatch(
        &mut self,
        params: &vte::Params,
        intermediates: &[u8],
        _ignore: bool,
        action: char,
    ) {
        self.csi(params, intermediates, action);
    }

    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, byte: u8) {
        match byte {
            b'7' => self.save_cursor(),
            b'8' => self.restore_cursor(),
            b'D' => {
                self.newline();
                self.wrap_pending = false;
            }
            b'E' => {
                self.cursor_x = 0;
                self.newline();
                self.wrap_pending = false;
            }
            b'M' => {
                if self.cursor_y == self.scroll_top {
                    self.scroll_down_region();
                } else {
                    self.cursor_y = self.cursor_y.saturating_sub(1);
                }
                self.wrap_pending = false;
            }
            b'c' => {
                self.alt_active = false;
                self.saved_primary = None;
                self.fg = DEFAULT_FG;
                self.bg = DEFAULT_BG;
                self.attrs = 0;
                for y in 0..self.rows {
                    self.blank_line(y);
                }
                self.cursor_x = 0;
                self.cursor_y = 0;
                self.scroll_top = 0;
                self.scroll_bot = self.rows;
                self.app_cursor = false;
                self.auto_wrap = true;
                self.mouse_tracking = false;
                self.mouse_sgr = false;
                self.bracketed_paste = false;
                self.sync_output = false;
                self.wrap_pending = false;
                self.mark_all();
            }
            _ => {}
        }
        let y = self.cursor_y;
        self.mark_row(y);
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(t: &mut Term, s: &str) {
        let mut p = vte::Parser::new();
        for &b in s.as_bytes() {
            p.advance(t, b);
        }
    }

    fn row_str(t: &Term, y: usize) -> String {
        t.render_line(y)
            .into_iter()
            .filter(|c| c.ch != WIDE_TAIL)
            .map(|c| c.ch)
            .collect()
    }

    #[test]
    fn csi_cup_clears_wrap_pending_after_full_width_row() {
        // Exact Ratatui/Grok pattern: write all `cols` cells on row 1, then CSI 2;1H.
        let mut t = Term::new(10, 5);
        feed(&mut t, "\x1b[1;1H0123456789\x1b[2;1HABCDEFGHIJ\x1b[3;1Hklmnopqrst");
        assert_eq!(row_str(&t, 0), "0123456789");
        assert_eq!(row_str(&t, 1), "ABCDEFGHIJ");
        assert_eq!(row_str(&t, 2), "klmnopqrst");
        assert_eq!(row_str(&t, 3), "          ");
    }

    #[test]
    fn sgr_truecolor_consumes_rgb_without_corrupting_attrs() {
        let mut t = Term::new(20, 3);
        // RGB values intentionally include 0, 1, 7, 27, 39, 49 which broke the old naive SGR loop!
        feed(&mut t, "\x1b[38;2;7;1;27;48;2;0;7;49mA\x1b[0mB");
        let line = t.render_line(0);
        assert_eq!(line[0].ch, 'A');
        assert_eq!(line[0].fg, 0x0007_011B);
        assert_eq!(line[0].bg, 0x0000_0731);
        assert_eq!(line[0].attrs, 0, "RGB channels must not trigger bold/inverse");
        assert_eq!(line[1].ch, 'B');
        assert_eq!(line[1].fg, DEFAULT_FG);
        assert_eq!(line[1].bg, DEFAULT_BG);
    }

    #[test]
    fn zero_width_combining_and_variation_selectors_do_not_shift_columns() {
        let mut t = Term::new(16, 2);
        feed(&mut t, "A\u{FE0F}B\u{200B}C\u{0301}|");
        assert_eq!(row_str(&t, 0).trim_end(), "ABC|");
        assert_eq!(t.cursor_x, 4);
    }

    #[test]
    fn alt_screen_preserves_primary_and_tracks_modes() {
        let mut t = Term::new(12, 4);
        feed(&mut t, "PRIMARY");
        feed(&mut t, "\x1b[?1049h\x1b[?1000h\x1b[?1006h\x1b[?2026hALT");
        assert!(t.is_alt_screen());
        assert!(t.mouse_tracking);
        assert!(t.mouse_sgr);
        assert!(t.sync_output);
        assert_eq!(row_str(&t, 0).trim_end(), "ALT");
        feed(&mut t, "\x1b[?2026l\x1b[?1049l");
        assert!(!t.is_alt_screen());
        assert!(!t.sync_output);
        assert_eq!(row_str(&t, 0).trim_end(), "PRIMARY");
    }

    #[test]
    fn wide_cjk_overwrite_cleans_orphaned_halves() {
        let mut t = Term::new(10, 2);
        feed(&mut t, "你好世界");
        // Overwrite col 1 (WIDE_TAIL of '你') with wide '中' (occupies cols 1..2, tearing '好' at col 2..3)
        feed(&mut t, "\x1b[1;2H中");
        let line = t.render_line(0);
        assert_eq!(line[0].ch, ' ');
        assert_eq!(line[1].ch, '中');
        assert_eq!(line[2].ch, WIDE_TAIL);
        assert_eq!(line[3].ch, ' ');
        assert_eq!(line[4].ch, '世');
        assert_eq!(line[5].ch, WIDE_TAIL);
    }

    #[test]
    fn rep_and_ich_work_cleanly() {
        let mut t = Term::new(10, 2);
        feed(&mut t, "─\x1b[4b\x1b[1;2H\x1b[2@X");
        assert_eq!(row_str(&t, 0).trim_end(), "─X ────");
    }
}
