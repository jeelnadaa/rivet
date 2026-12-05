//! A small terminal screen: enough of VT100/xterm for shells under ConPTY (text, cursor moves,
//! erase, insert/delete, scrolling regions, SGR colours, titles) plus scrollback.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Color {
    #[default]
    Default,
    Idx(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub inverse: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Cell { ch: ' ', fg: Color::Default, bg: Color::Default, bold: false, inverse: false }
    }
}

enum St {
    Ground,
    Esc,
    Csi(String),
    Osc(String),
    /// ESC inside an OSC (maybe the ST terminator).
    OscEsc(String),
    /// ESC ( x and similar two-byte sequences: skip one byte.
    Skip,
}

pub struct Screen {
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<Vec<Cell>>,
    pub scrollback: Vec<Vec<Cell>>,
    pub cx: usize,
    pub cy: usize,
    pub title: String,
    pub cursor_visible: bool,
    pen: Cell,
    st: St,
    utf8: Vec<u8>,
    top: usize,
    bottom: usize,
    saved: (usize, usize),
    /// Set when `cx` reached the last column: the next character wraps first.
    wrap_pending: bool,
}

const SCROLLBACK: usize = 5000;

impl Screen {
    pub fn new(cols: usize, rows: usize) -> Screen {
        let (cols, rows) = (cols.max(2), rows.max(2));
        Screen {
            cols,
            rows,
            cells: vec![vec![Cell::default(); cols]; rows],
            scrollback: Vec::new(),
            cx: 0,
            cy: 0,
            title: String::new(),
            cursor_visible: true,
            pen: Cell::default(),
            st: St::Ground,
            utf8: Vec::new(),
            top: 0,
            bottom: rows - 1,
            saved: (0, 0),
            wrap_pending: false,
        }
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        let (cols, rows) = (cols.max(2), rows.max(2));
        if cols == self.cols && rows == self.rows {
            return;
        }
        for r in self.cells.iter_mut() {
            r.resize(cols, Cell::default());
        }
        while self.cells.len() > rows {
            // Keep the cursor line visible: push the top into scrollback.
            if self.cy > 0 {
                let l = self.cells.remove(0);
                self.push_scrollback(l);
                self.cy -= 1;
            } else {
                self.cells.pop();
            }
        }
        while self.cells.len() < rows {
            self.cells.push(vec![Cell::default(); cols]);
        }
        self.cols = cols;
        self.rows = rows;
        self.top = 0;
        self.bottom = rows - 1;
        self.cx = self.cx.min(cols - 1);
        self.cy = self.cy.min(rows - 1);
        self.wrap_pending = false;
    }

    fn push_scrollback(&mut self, line: Vec<Cell>) {
        self.scrollback.push(line);
        if self.scrollback.len() > SCROLLBACK {
            let extra = self.scrollback.len() - SCROLLBACK;
            self.scrollback.drain(..extra);
        }
    }

    fn blank(&self) -> Vec<Cell> {
        vec![Cell { ch: ' ', ..self.pen_bg() }; self.cols]
    }

    fn pen_bg(&self) -> Cell {
        Cell { ch: ' ', fg: Color::Default, bg: self.pen.bg, bold: false, inverse: false }
    }

    fn scroll_up(&mut self, n: usize) {
        for _ in 0..n {
            let l = self.cells.remove(self.top);
            if self.top == 0 {
                self.push_scrollback(l);
            }
            let b = self.blank();
            self.cells.insert(self.bottom, b);
        }
    }

    fn scroll_down(&mut self, n: usize) {
        for _ in 0..n {
            self.cells.remove(self.bottom);
            let b = self.blank();
            self.cells.insert(self.top, b);
        }
    }

    fn line_feed(&mut self) {
        if self.cy == self.bottom {
            self.scroll_up(1);
        } else if self.cy + 1 < self.rows {
            self.cy += 1;
        }
    }

    fn put(&mut self, ch: char) {
        if self.wrap_pending {
            self.wrap_pending = false;
            self.cx = 0;
            self.line_feed();
        }
        let c = Cell { ch, ..self.pen };
        self.cells[self.cy][self.cx] = c;
        if self.cx + 1 >= self.cols {
            self.wrap_pending = true;
        } else {
            self.cx += 1;
        }
    }

    /// Feed bytes from the pseudo console.
    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if !self.utf8.is_empty() || b >= 0x80 {
                self.utf8.push(b);
                match std::str::from_utf8(&self.utf8) {
                    Ok(s) => {
                        let ch = s.chars().next().unwrap_or(' ');
                        self.utf8.clear();
                        self.char(ch);
                    }
                    Err(e) if e.error_len().is_some() || self.utf8.len() >= 4 => {
                        self.utf8.clear();
                        self.char('\u{FFFD}');
                    }
                    Err(_) => {}
                }
                continue;
            }
            self.char(b as char);
        }
    }

    fn char(&mut self, ch: char) {
        let st = std::mem::replace(&mut self.st, St::Ground);
        self.st = match st {
            St::Ground => {
                match ch {
                    '\x1b' => return self.st = St::Esc,
                    '\r' => {
                        self.cx = 0;
                        self.wrap_pending = false;
                    }
                    '\n' | '\x0b' | '\x0c' => {
                        self.wrap_pending = false;
                        self.line_feed();
                    }
                    '\x08' => {
                        self.wrap_pending = false;
                        self.cx = self.cx.saturating_sub(1);
                    }
                    '\t' => {
                        self.cx = ((self.cx / 8 + 1) * 8).min(self.cols - 1);
                    }
                    '\x07' | '\0' => {}
                    c if (c as u32) < 0x20 => {}
                    c => self.put(c),
                }
                St::Ground
            }
            St::Esc => match ch {
                '[' => St::Csi(String::new()),
                ']' => St::Osc(String::new()),
                '(' | ')' | '*' | '+' | '#' => St::Skip,
                '7' => {
                    self.saved = (self.cx, self.cy);
                    St::Ground
                }
                '8' => {
                    (self.cx, self.cy) = self.saved;
                    St::Ground
                }
                'M' => {
                    if self.cy == self.top {
                        self.scroll_down(1);
                    } else {
                        self.cy = self.cy.saturating_sub(1);
                    }
                    St::Ground
                }
                'c' => {
                    *self = Screen::new(self.cols, self.rows);
                    St::Ground
                }
                _ => St::Ground,
            },
            St::Skip => St::Ground,
            St::Csi(mut p) => {
                if ('\x40'..='\x7e').contains(&ch) {
                    self.csi(&p, ch);
                    St::Ground
                } else {
                    p.push(ch);
                    if p.len() > 64 {
                        St::Ground
                    } else {
                        St::Csi(p)
                    }
                }
            }
            St::Osc(mut s) => match ch {
                '\x07' => {
                    self.osc(&s);
                    St::Ground
                }
                '\x1b' => St::OscEsc(s),
                c => {
                    if s.len() < 512 {
                        s.push(c);
                    }
                    St::Osc(s)
                }
            },
            St::OscEsc(s) => {
                self.osc(&s);
                St::Ground
            }
        };
    }

    fn osc(&mut self, s: &str) {
        if let Some(t) = s.strip_prefix("0;").or_else(|| s.strip_prefix("2;")) {
            self.title = t.to_string();
        }
    }

    fn csi(&mut self, p: &str, f: char) {
        let private = p.starts_with('?') || p.starts_with('>') || p.starts_with('=');
        let body = p.trim_start_matches(['?', '>', '=']);
        let nums: Vec<usize> = body.split(';').map(|x| x.parse().unwrap_or(0)).collect();
        let n = |i: usize, d: usize| nums.get(i).copied().filter(|v| *v > 0).unwrap_or(d);
        self.wrap_pending = false;
        match f {
            'A' => self.cy = self.cy.saturating_sub(n(0, 1)).max(if self.cy >= self.top { self.top } else { 0 }),
            'B' | 'e' => self.cy = (self.cy + n(0, 1)).min(if self.cy <= self.bottom { self.bottom } else { self.rows - 1 }),
            'C' | 'a' => self.cx = (self.cx + n(0, 1)).min(self.cols - 1),
            'D' => self.cx = self.cx.saturating_sub(n(0, 1)),
            'E' => {
                self.cy = (self.cy + n(0, 1)).min(self.rows - 1);
                self.cx = 0;
            }
            'F' => {
                self.cy = self.cy.saturating_sub(n(0, 1));
                self.cx = 0;
            }
            'G' | '`' => self.cx = (n(0, 1) - 1).min(self.cols - 1),
            'd' => self.cy = (n(0, 1) - 1).min(self.rows - 1),
            'H' | 'f' => {
                self.cy = (n(0, 1) - 1).min(self.rows - 1);
                self.cx = (n(1, 1) - 1).min(self.cols - 1);
            }
            'J' => {
                let mode = nums.first().copied().unwrap_or(0);
                let b = self.pen_bg();
                let (cx, cy) = (self.cx, self.cy);
                match mode {
                    0 => {
                        self.cells[cy][cx..].fill(b);
                        for r in cy + 1..self.rows {
                            self.cells[r].fill(b);
                        }
                    }
                    1 => {
                        self.cells[cy][..=cx].fill(b);
                        for r in 0..cy {
                            self.cells[r].fill(b);
                        }
                    }
                    _ => {
                        for r in 0..self.rows {
                            self.cells[r].fill(b);
                        }
                        if mode == 3 {
                            self.scrollback.clear();
                        }
                    }
                }
            }
            'K' => {
                let b = self.pen_bg();
                let (cx, cy) = (self.cx, self.cy);
                match nums.first().copied().unwrap_or(0) {
                    0 => self.cells[cy][cx..].fill(b),
                    1 => self.cells[cy][..=cx].fill(b),
                    _ => self.cells[cy].fill(b),
                }
            }
            'X' => {
                let b = self.pen_bg();
                let end = (self.cx + n(0, 1)).min(self.cols);
                let cy = self.cy;
                self.cells[cy][self.cx..end].fill(b);
            }
            'P' => {
                let (cy, cx, b) = (self.cy, self.cx, self.pen_bg());
                for _ in 0..n(0, 1).min(self.cols - cx) {
                    self.cells[cy].remove(cx);
                    self.cells[cy].push(b);
                }
            }
            '@' => {
                let (cy, cx, b) = (self.cy, self.cx, self.pen_bg());
                for _ in 0..n(0, 1).min(self.cols - cx) {
                    self.cells[cy].insert(cx, b);
                    self.cells[cy].pop();
                }
            }
            'L' if self.cy >= self.top && self.cy <= self.bottom => {
                for _ in 0..n(0, 1) {
                    self.cells.remove(self.bottom);
                    let b = self.blank();
                    self.cells.insert(self.cy, b);
                }
            }
            'M' if self.cy >= self.top && self.cy <= self.bottom => {
                for _ in 0..n(0, 1) {
                    self.cells.remove(self.cy);
                    let b = self.blank();
                    self.cells.insert(self.bottom, b);
                }
            }
            'S' => self.scroll_up(n(0, 1)),
            'T' if !private => self.scroll_down(n(0, 1)),
            'r' if !private => {
                let t = n(0, 1) - 1;
                let b = n(1, self.rows) - 1;
                if t < b && b < self.rows {
                    self.top = t;
                    self.bottom = b;
                    self.cx = 0;
                    self.cy = 0;
                }
            }
            's' if !private => self.saved = (self.cx, self.cy),
            'u' if !private => (self.cx, self.cy) = self.saved,
            'h' | 'l' if private => {
                if nums.contains(&25) {
                    self.cursor_visible = f == 'h';
                }
            }
            'm' => self.sgr(&nums),
            _ => {}
        }
    }

    fn sgr(&mut self, nums: &[usize]) {
        if nums.is_empty() {
            self.pen = Cell::default();
            return;
        }
        let mut i = 0;
        while i < nums.len() {
            match nums[i] {
                0 => self.pen = Cell::default(),
                1 => self.pen.bold = true,
                22 => self.pen.bold = false,
                7 => self.pen.inverse = true,
                27 => self.pen.inverse = false,
                30..=37 => self.pen.fg = Color::Idx((nums[i] - 30) as u8),
                90..=97 => self.pen.fg = Color::Idx((nums[i] - 90 + 8) as u8),
                40..=47 => self.pen.bg = Color::Idx((nums[i] - 40) as u8),
                100..=107 => self.pen.bg = Color::Idx((nums[i] - 100 + 8) as u8),
                39 => self.pen.fg = Color::Default,
                49 => self.pen.bg = Color::Default,
                38 | 48 => {
                    let c = match nums.get(i + 1) {
                        Some(5) => {
                            i += 2;
                            nums.get(i).map(|v| Color::Idx(*v as u8))
                        }
                        Some(2) => {
                            i += 4;
                            match (nums.get(i - 2), nums.get(i - 1), nums.get(i)) {
                                (Some(r), Some(g), Some(b)) => Some(Color::Rgb(*r as u8, *g as u8, *b as u8)),
                                _ => None,
                            }
                        }
                        _ => None,
                    };
                    if let Some(c) = c {
                        if nums[i.saturating_sub(if matches!(c, Color::Rgb(..)) { 4 } else { 2 })] == 38 {
                            self.pen.fg = c;
                        } else {
                            self.pen.bg = c;
                        }
                    }
                }
                _ => {}
            }
            i += 1;
        }
    }

    /// Text of a screen row (trailing spaces trimmed), for tests and copy.
    pub fn row_text(&self, r: usize) -> String {
        self.cells[r].iter().map(|c| c.ch).collect::<String>().trim_end().to_string()
    }
}

/// The xterm 256-colour palette entry `i` as 0xRRGGBB (first 16 are a muted, readable set).
pub fn palette(i: u8) -> u32 {
    const BASE: [u32; 16] = [0x1D1F1D, 0xE06C6C, 0x9CCB78, 0xE5C07B, 0x6FA8DC, 0xC6A0E8, 0x6CC7C2, 0xD8DBD2, 0x6B7065, 0xFF8A80, 0xB9E08F, 0xF2D48A, 0x8EC1F0, 0xD7B8F2, 0x8FDCD6, 0xF2F3ED];
    match i {
        0..=15 => BASE[i as usize],
        16..=231 => {
            let v = i - 16;
            let s = |x: u8| if x == 0 { 0 } else { 55 + x as u32 * 40 };
            (s(v / 36) << 16) | (s((v / 6) % 6) << 8) | s(v % 6)
        }
        _ => {
            let g = 8 + (i as u32 - 232) * 10;
            (g << 16) | (g << 8) | g
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_moves_and_colors() {
        let mut s = Screen::new(10, 3);
        s.feed(b"hello\r\nw\xc3\xb6rld");
        assert_eq!(s.row_text(0), "hello");
        assert_eq!(s.row_text(1), "w\u{f6}rld");
        s.feed(b"\x1b[1;1H\x1b[2KHI\x1b[31mX\x1b[0m");
        assert_eq!(s.row_text(0), "HIX");
        assert_eq!(s.cells[0][2].fg, Color::Idx(1));
        assert_eq!(s.cells[0][3].fg, Color::Default);
        s.feed(b"\x1b]0;my title\x07");
        assert_eq!(s.title, "my title");
        // Scrolling pushes into scrollback.
        s.feed(b"\x1b[3;1Ha\nb\nc");
        assert_eq!(s.row_text(2), "  c", "line feed keeps the column");
        assert!(!s.scrollback.is_empty());
        // Wrap at the last column.
        let mut w = Screen::new(4, 2);
        w.feed(b"abcdef");
        assert_eq!(w.row_text(0), "abcd");
        assert_eq!(w.row_text(1), "ef");
        // 24-bit colour.
        w.feed(b"\x1b[38;2;1;2;3mZ");
        assert_eq!(w.cells[1][2].fg, Color::Rgb(1, 2, 3));
        assert_eq!(palette(196), 0xFF0000);
    }
}
