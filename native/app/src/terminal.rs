//! The built-in terminal: a shell under ConPTY, drawn by Rivet in a panel above the status bar.

use crate::app::{App, Hit};
use crate::gfx::{Align, Font, Rect};
use crate::theme::{hex, Rgba};
use crate::worker::{self, Msg};
use rivet_core::commands::vk;
use rivet_core::vt::{self, Color, Screen};
use rivet_win::pty::{self, Pty};

pub const HEADER_H: f32 = 32.0;
const ROW_H: f32 = 17.0;

pub struct Term {
    pty: Option<Pty>,
    pub screen: Screen,
    pub focus: bool,
    /// Lines scrolled back into history (0 = following the live screen).
    pub scroll: usize,
    shell: String,
    pub exited: bool,
    pub height: f32,
    cell_w: f32,
}

impl Term {
    fn spawn(&mut self, cwd: &str) {
        let (c, r) = (self.screen.cols as u16, self.screen.rows as u16);
        self.pty = Pty::spawn(&self.shell, cwd, c, r, |o| worker::post(Msg::TermOutput(o))).ok();
        self.exited = self.pty.is_none();
        if self.exited {
            self.screen.feed(b"\r\nCould not start the shell.\r\n");
        }
    }

    fn send(&mut self, b: &[u8]) {
        self.scroll = 0;
        if let Some(p) = self.pty.as_mut() {
            p.write(b);
        }
    }

    fn is_cmd(&self) -> bool {
        self.shell.to_lowercase().starts_with("cmd")
    }
}

fn color(c: Color, default: Rgba) -> Rgba {
    match c {
        Color::Default => default,
        Color::Idx(i) => hex(vt::palette(i)),
        Color::Rgb(r, g, b) => hex(((r as u32) << 16) | ((g as u32) << 8) | b as u32),
    }
}

impl App {
    fn term_cwd(&self) -> String {
        let p = self.cur_path();
        if Self::is_fs_path(&p) && std::path::Path::new(&p).is_dir() {
            p
        } else {
            std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into())
        }
    }

    pub fn toggle_terminal(&mut self) {
        if self.term_open {
            self.term_open = false;
            if let Some(t) = self.term.as_mut() {
                t.focus = false;
            }
        } else {
            self.term_open = true;
            if self.term.is_none() {
                let cell_w = self.gfx.measure("MMMMMMMMMM", Font::Mono) / 10.0;
                let cols = ((self.w - 40.0) / cell_w).max(20.0) as usize;
                let mut t = Term { pty: None, screen: Screen::new(cols, 12), focus: true, scroll: 0, shell: pty::default_shell(), exited: false, height: 260.0, cell_w };
                let cwd = self.term_cwd();
                t.spawn(&cwd);
                self.term = Some(t);
            }
            if let Some(t) = self.term.as_mut() {
                t.focus = true;
            }
        }
        self.mark_all_dirty();
        self.invalidate();
    }

    /// Change the shell's directory to the open folder.
    pub fn term_cd_here(&mut self) {
        let cwd = self.term_cwd();
        if let Some(t) = self.term.as_mut() {
            let line = if t.is_cmd() { format!("cd /d \"{cwd}\"\r") } else { format!("Set-Location -LiteralPath '{}'\r", cwd.replace('\'', "''")) };
            t.send(line.as_bytes());
            t.focus = true;
        }
        self.invalidate();
    }

    pub fn on_term_output(&mut self, o: Option<Vec<u8>>) {
        if let Some(t) = self.term.as_mut() {
            match o {
                Some(b) => {
                    if let Some(p) = std::env::var_os("RIVET_TERM_LOG") {
                        use std::io::Write;
                        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                            let _ = f.write_all(&b);
                        }
                    }
                    t.screen.feed(&b)
                }
                None => {
                    t.exited = true;
                    t.pty = None;
                    t.screen.feed(b"\r\n\x1b[90m[Shell exited. Press Enter to start a new one.]\x1b[0m\r\n");
                }
            }
            if self.term_open {
                self.invalidate();
            }
        }
    }

    /// The panel's height (0 when closed).
    pub fn term_h(&self, avail: f32) -> f32 {
        match (&self.term, self.term_open) {
            (Some(t), true) => t.height.clamp(120.0, (avail - 120.0).max(120.0)),
            _ => 0.0,
        }
    }

    pub fn term_focused(&self) -> bool {
        self.term_open && self.term.as_ref().map(|t| t.focus).unwrap_or(false)
    }

    pub fn term_blur(&mut self) {
        if let Some(t) = self.term.as_mut() {
            t.focus = false;
        }
    }

    pub fn term_click(&mut self, h: &Hit) -> bool {
        match h {
            Hit::TermPanel => {
                if let Some(t) = self.term.as_mut() {
                    t.focus = true;
                }
                unsafe {
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(self.hwnd));
                }
            }
            Hit::TermClose => {
                self.term_open = false;
                self.term = None; // ends the shell
                self.mark_all_dirty();
            }
            Hit::TermHide => {
                self.term_open = false;
                self.term_blur();
                self.mark_all_dirty();
            }
            Hit::TermCd => self.term_cd_here(),
            Hit::TermToggle => self.toggle_terminal(),
            _ => return false,
        }
        self.invalidate();
        true
    }

    pub fn term_resize_to(&mut self, h0: f32, y0: f32, y: f32) {
        if let Some(t) = self.term.as_mut() {
            t.height = (h0 - (y - y0)).clamp(120.0, (self.h - 260.0).max(120.0));
            self.mark_all_dirty();
            self.invalidate();
        }
    }

    pub fn term_wheel(&mut self, delta: f32) {
        if let Some(t) = self.term.as_mut() {
            let lines = (delta / 40.0).round() as i64;
            let max = t.screen.scrollback.len() as i64;
            t.scroll = (t.scroll as i64 + lines).clamp(0, max) as usize;
            self.invalidate();
        }
    }

    /// Keys while the terminal has focus. Printable characters arrive through `term_char`.
    pub fn term_key(&mut self, key: u16, ctrl: bool, shift: bool, alt: bool) -> bool {
        if ctrl && key == 0xC0 {
            return false; // Ctrl+` hides the panel
        }
        if ctrl && key == b'V' as u16 || shift && key == vk::INSERT {
            if let Some(s) = rivet_win::clip::get_text(self.hwnd) {
                let s = s.replace("\r\n", "\r").replace('\n', "\r");
                if let Some(t) = self.term.as_mut() {
                    t.send(s.as_bytes());
                }
            }
            self.invalidate();
            return true;
        }
        if ctrl && shift && key == b'C' as u16 {
            // Copy the visible screen.
            if let Some(t) = &self.term {
                let text: Vec<String> = (0..t.screen.rows).map(|r| t.screen.row_text(r)).collect();
                rivet_win::clip::set_text(self.hwnd, text.join("\r\n").trim_end());
            }
            return true;
        }
        let Some(t) = self.term.as_mut() else { return false };
        if t.exited {
            if key == vk::RETURN {
                let cwd = std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\".into());
                let cwd = {
                    let p = self.cur_path();
                    if Self::is_fs_path(&p) { p } else { cwd }
                };
                if let Some(t) = self.term.as_mut() {
                    t.screen = Screen::new(t.screen.cols, t.screen.rows);
                    t.spawn(&cwd);
                }
                self.invalidate();
            }
            return true;
        }
        let seq: Option<Vec<u8>> = match key {
            vk::RETURN => Some(b"\r".to_vec()),
            vk::BACK => Some(if ctrl { b"\x17".to_vec() } else { b"\x7f".to_vec() }),
            vk::TAB => Some(if shift { b"\x1b[Z".to_vec() } else { b"\t".to_vec() }),
            vk::ESCAPE => Some(b"\x1b".to_vec()),
            vk::UP => Some(b"\x1b[A".to_vec()),
            vk::DOWN => Some(b"\x1b[B".to_vec()),
            vk::RIGHT => Some(if ctrl { b"\x1b[1;5C".to_vec() } else { b"\x1b[C".to_vec() }),
            vk::LEFT => Some(if ctrl { b"\x1b[1;5D".to_vec() } else { b"\x1b[D".to_vec() }),
            vk::HOME => Some(b"\x1b[H".to_vec()),
            vk::END => Some(b"\x1b[F".to_vec()),
            vk::DELETE => Some(b"\x1b[3~".to_vec()),
            vk::INSERT => Some(b"\x1b[2~".to_vec()),
            vk::PRIOR if shift => {
                let n = t.screen.rows;
                let max = t.screen.scrollback.len();
                t.scroll = (t.scroll + n).min(max);
                self.invalidate();
                return true;
            }
            vk::NEXT if shift => {
                let n = t.screen.rows;
                t.scroll = t.scroll.saturating_sub(n);
                self.invalidate();
                return true;
            }
            vk::PRIOR => Some(b"\x1b[5~".to_vec()),
            vk::NEXT => Some(b"\x1b[6~".to_vec()),
            0x70..=0x7B => {
                const F: [&[u8]; 12] = [b"\x1bOP", b"\x1bOQ", b"\x1bOR", b"\x1bOS", b"\x1b[15~", b"\x1b[17~", b"\x1b[18~", b"\x1b[19~", b"\x1b[20~", b"\x1b[21~", b"\x1b[23~", b"\x1b[24~"];
                Some(F[(key - 0x70) as usize].to_vec())
            }
            k if ctrl && !alt && (b'A' as u16..=b'Z' as u16).contains(&k) => Some(vec![(k - b'A' as u16 + 1) as u8]),
            _ => None,
        };
        if let Some(s) = seq {
            t.send(&s);
            self.invalidate();
            return true;
        }
        // Let Alt shortcuts and unmapped Ctrl chords reach the app; swallow everything else
        // (the character arrives as WM_CHAR).
        !(alt || ctrl)
    }

    pub fn term_char(&mut self, ch: char) -> bool {
        if !self.term_focused() || ch.is_control() {
            return false;
        }
        if let Some(t) = self.term.as_mut() {
            if !t.exited {
                let mut b = [0u8; 4];
                t.send(ch.encode_utf8(&mut b).as_bytes());
            }
        }
        true
    }

    pub fn paint_terminal(&mut self, r: Rect) {
        if r.h <= 0.0 || self.term.is_none() {
            return;
        }
        let p = self.pal;
        let dark = p.dark;
        let bg = if dark { p.workspace.mix(hex(0x000000), 0.35) } else { hex(0x1B1D1B) };
        let fg = hex(0xD8DBD2);
        // Header and its resize grip.
        let head = Rect::new(r.x, r.y, r.w, HEADER_H);
        self.gfx.fill(head, p.sidebar);
        self.gfx.line(r.x, r.y, r.r(), r.y, p.border, 1.0);
        let held = matches!(self.press, Some(crate::app::Press::TermResize { .. }));
        self.resize_cue("term", r.y, r.x, r.w, false, Hit::TermResize, held);
        let (title, focus, exited) = {
            let t = self.term.as_ref().unwrap();
            (term_title(&t.screen.title), t.focus, t.exited)
        };
        self.gfx.glyph(0xE756, Rect::new(r.x + 10.0, r.y, 22.0, HEADER_H), Font::IconSmall, if focus { p.action } else { p.text2 });
        let tw = (r.w - 200.0).max(40.0);
        self.gfx.text(&title, Rect::new(r.x + 36.0, r.y, tw, HEADER_H), Font::SmallBold, if exited { p.text2 } else { p.text }, Align::Left);
        let mut bx = r.r() - 34.0;
        for (gl, hit, tip) in [(0xE711u32, Hit::TermClose, "End"), (0xE70D, Hit::TermHide, "Hide"), (0xE8DA, Hit::TermCd, "cd")] {
            let br = Rect::new(bx, r.y + 4.0, 28.0, HEADER_H - 8.0);
            let _ = tip;
            if self.hovering(&hit) {
                self.gfx.round(br, 6.0, p.hover);
            }
            self.gfx.glyph(gl, br, Font::IconSmall, p.text);
            self.hit(br, hit);
            bx -= 32.0;
        }
        // Screen.
        let body = Rect::new(r.x, r.y + HEADER_H, r.w, r.h - HEADER_H);
        self.gfx.fill(body, bg);
        self.hit(body, Hit::TermPanel);
        let inner = body.inset(10.0, 6.0);
        let cw = self.term.as_ref().unwrap().cell_w;
        let cols = ((inner.w / cw).floor() as usize).max(10);
        let rows = ((inner.h / ROW_H).floor() as usize).max(2);
        {
            let t = self.term.as_mut().unwrap();
            if t.screen.cols != cols || t.screen.rows != rows {
                t.screen.resize(cols, rows);
                if let Some(pt) = t.pty.as_ref() {
                    pt.resize(cols as u16, rows as u16);
                }
            }
        }
        self.gfx.clip(body);
        let t = self.term.as_ref().unwrap();
        let sb = t.screen.scrollback.len();
        let scroll = t.scroll.min(sb);
        let mut lines: Vec<Vec<vt::Cell>> = Vec::with_capacity(rows);
        for i in 0..rows {
            // Line index in (scrollback ++ screen), counted from the top of the view.
            let idx = sb + i - scroll;
            let line = if idx < sb { t.screen.scrollback[idx].clone() } else { t.screen.cells.get(idx - sb).cloned().unwrap_or_default() };
            lines.push(line);
        }
        let (cx, cy, show_cursor) = (t.screen.cx, t.screen.cy, t.screen.cursor_visible && scroll == 0 && !t.exited);
        for (ri, line) in lines.iter().enumerate() {
            let y = inner.y + ri as f32 * ROW_H;
            let mut c = 0;
            while c < line.len().min(cols) {
                let a = line[c];
                let mut e = c + 1;
                while e < line.len().min(cols) {
                    let b = line[e];
                    if b.fg != a.fg || b.bg != a.bg || b.bold != a.bold || b.inverse != a.inverse {
                        break;
                    }
                    e += 1;
                }
                let (mut f, mut b) = (color(a.fg, fg), color(a.bg, bg));
                if a.bold {
                    if let Color::Idx(i @ 0..=7) = a.fg {
                        f = hex(vt::palette(i + 8));
                    }
                }
                if a.inverse {
                    std::mem::swap(&mut f, &mut b);
                }
                let x = inner.x + c as f32 * cw;
                let w = (e - c) as f32 * cw;
                if a.bg != Color::Default || a.inverse {
                    self.gfx.fill(Rect::new(x, y, w, ROW_H), b);
                }
                let s: String = line[c..e].iter().map(|c| c.ch).collect();
                if !s.trim().is_empty() {
                    self.gfx.text(&s, Rect::new(x, y, w + cw * 2.0, ROW_H), Font::Mono, f, Align::Left);
                }
                c = e;
            }
        }
        if show_cursor && cy < rows {
            let x = inner.x + cx.min(cols - 1) as f32 * cw;
            let y = inner.y + cy as f32 * ROW_H;
            if focus {
                self.gfx.fill(Rect::new(x, y + 1.0, cw, ROW_H - 2.0), p.action.alpha(0.85));
                if let Some(ch) = lines.get(cy).and_then(|l| l.get(cx)).map(|c| c.ch).filter(|c| *c != ' ') {
                    self.gfx.text(&ch.to_string(), Rect::new(x, y, cw * 2.0, ROW_H), Font::Mono, bg, Align::Left);
                }
            } else {
                self.gfx.round_stroke(Rect::new(x + 0.5, y + 1.5, cw - 1.0, ROW_H - 3.0), 1.0, p.action, 1.0);
            }
        }
        if scroll > 0 {
            let s = format!("{scroll} lines up \u{2014} Shift+PgDn or type to return");
            let w = self.gfx.measure(&s, Font::Small) + 20.0;
            let br = Rect::new(body.r() - w - 12.0, body.y + 8.0, w, 24.0);
            self.gfx.round(br, 12.0, p.sidebar);
            self.gfx.text(&s, br, Font::Small, p.text2, Align::Center);
        }
        self.gfx.unclip();
        // History: the bar's position counts lines from the top of the scrollback.
        let sb = self.term.as_ref().map(|t| t.screen.scrollback.len()).unwrap_or(0);
        self.scrollbar(crate::scrollbars::Area::Term, Rect::new(body.x, body.y + 2.0, body.w - 2.0, body.h - 4.0), rows as f32, (sb + rows) as f32, true);
    }
}

// ---------- Git status of the open folder ----------

impl App {
    /// Look up the Git state of the open folder in the background.
    pub fn request_git(&mut self) {
        let path = self.cur_path();
        if !Self::is_fs_path(&path) {
            self.git = None;
            return;
        }
        std::thread::spawn(move || {
            let root = rivet_win::system::git_root(&path);
            let status = root.as_deref().and_then(rivet_win::system::git_status);
            worker::post(Msg::Git { path, root, status });
        });
    }

    pub fn on_git(&mut self, path: String, root: Option<String>, status: Option<rivet_core::git::Status>) {
        if !path.eq_ignore_ascii_case(&self.cur_path()) {
            return;
        }
        let new = match (root, status) {
            (Some(r), Some(s)) => Some((r, s)),
            _ => None,
        };
        if new != self.git {
            self.git = new;
            self.invalidate();
        }
    }

    pub fn git_mark(&self, path: &str) -> Option<char> {
        let (root, st) = self.git.as_ref()?;
        let rel = path.get(root.len()..)?;
        if !path[..root.len()].eq_ignore_ascii_case(root) || !rel.starts_with('\\') {
            return None;
        }
        st.state(&rel[1..])
    }

    pub fn paint_git_mark(&mut self, c: char, r: Rect) {
        let p = self.pal;
        let col = match c {
            'M' => p.warn,
            'A' | '?' => hex(0x5FB760),
            'D' | 'U' => p.danger,
            _ => p.text2,
        };
        let s = if c == '?' { "U".to_string() } else if c == 'U' { "!".to_string() } else { c.to_string() };
        self.gfx.text(&s, r, Font::SmallBold, col, Align::Center);
    }
}

/// A readable panel title: shells set the title to their full executable path.
fn term_title(t: &str) -> String {
    let t = t.trim();
    if t.is_empty() {
        return "Terminal".into();
    }
    let p = std::path::Path::new(t);
    if t.to_lowercase().ends_with(".exe") {
        if let Some(stem) = p.file_stem() {
            return match stem.to_string_lossy().to_lowercase().as_str() {
                "pwsh" => "PowerShell 7".into(),
                "powershell" => "Windows PowerShell".into(),
                "cmd" => "Command Prompt".into(),
                s => s.to_string(),
            };
        }
    }
    t.to_string()
}
