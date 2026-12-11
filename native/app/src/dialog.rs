//! Rivet's own dialogs: confirmations, file conflicts and errors, drawn in the window with a
//! dimmed backdrop and a short scale-in, never the Windows task dialog.

use crate::app::{App, Hit};
use crate::gfx::{Align, Font, Rect};
use crate::paint::g;
use crate::theme::Rgba;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    Primary,
    Danger,
    Plain,
}

pub struct Dialog {
    pub title: String,
    pub body: String,
    /// Short list under the body (file names), already trimmed.
    pub list: Vec<String>,
    pub buttons: Vec<(String, Style)>,
    /// Focused button (Enter presses it).
    pub focus: usize,
    /// Button pressed by Esc / clicking outside.
    pub cancel: usize,
    pub danger: bool,
    pub opened: Instant,
    pub then: Option<Box<dyn FnOnce(&mut App, usize)>>,
}

const W: f32 = 440.0;
const ANIM_MS: f32 = 160.0;

impl App {
    /// Show a dialog; `then` gets the pressed button's index.
    pub fn dialog(&mut self, title: impl Into<String>, body: impl Into<String>, list: Vec<String>, buttons: Vec<(&str, Style)>, cancel: usize, then: impl FnOnce(&mut App, usize) + 'static) {
        self.close_popup();
        let danger = buttons.iter().any(|b| b.1 == Style::Danger);
        let focus = buttons.iter().position(|b| b.1 != Style::Plain).unwrap_or(0);
        self.dialogs.push(Dialog {
            title: title.into(),
            body: body.into(),
            list,
            buttons: buttons.into_iter().map(|(l, s)| (l.to_string(), s)).collect(),
            focus,
            cancel,
            danger,
            opened: Instant::now(),
            then: Some(Box::new(then)),
        });
        self.end_edit(false);
        self.invalidate();
    }

    /// Yes / No confirmation.
    pub fn confirm(&mut self, title: impl Into<String>, body: impl Into<String>, yes: &str, danger: bool, then: impl FnOnce(&mut App, bool) + 'static) {
        let style = if danger { Style::Danger } else { Style::Primary };
        self.dialog(title, body, Vec::new(), vec![(yes, style), ("Cancel", Style::Plain)], 1, move |a, i| then(a, i == 0));
    }

    fn press_dialog(&mut self, i: usize) {
        let Some(mut d) = self.dialogs.pop() else { return };
        if let Some(f) = d.then.take() {
            f(self, i.min(d.buttons.len().saturating_sub(1)));
        }
        self.invalidate();
    }

    pub fn dialog_open(&self) -> bool {
        !self.dialogs.is_empty()
    }

    pub fn dialog_mouse_down(&mut self, x: f32, y: f32) -> bool {
        if self.dialogs.is_empty() {
            return false;
        }
        match self.hit_at(x, y).map(|h| h.1) {
            Some(Hit::DialogButton(i)) => self.press_dialog(i),
            Some(Hit::DialogPanel) => {}
            _ => {}
        }
        true
    }

    pub fn dialog_key(&mut self, key: u16, shift: bool) -> bool {
        use rivet_core::commands::vk;
        let Some(d) = self.dialogs.last_mut() else { return false };
        let n = d.buttons.len();
        match key {
            vk::ESCAPE => {
                let c = d.cancel;
                self.press_dialog(c);
            }
            vk::RETURN | vk::SPACE => {
                let f = d.focus;
                self.press_dialog(f);
            }
            vk::TAB => d.focus = if shift { (d.focus + n - 1) % n } else { (d.focus + 1) % n },
            vk::LEFT => d.focus = (d.focus + n - 1) % n,
            vk::RIGHT => d.focus = (d.focus + 1) % n,
            k if (0x41..=0x5A).contains(&k) => {
                // First letter presses a button ("R" Replace, "S" Skip, "K" Keep both).
                let ch = (k as u8 as char).to_ascii_lowercase();
                if let Some(i) = d.buttons.iter().position(|b| b.0.to_lowercase().starts_with(ch)) {
                    self.press_dialog(i);
                }
            }
            _ => {}
        }
        self.invalidate();
        true
    }

    pub fn paint_dialog(&mut self) {
        let Some(d) = self.dialogs.last() else { return };
        let p = self.pal;
        let t = (d.opened.elapsed().as_secs_f32() * 1000.0 / crate::paint::motion(ANIM_MS)).min(1.0);
        let e = if self.settings.reduce_motion { 1.0 } else { 1.0 - (1.0 - t).powi(3) };
        if e < 1.0 {
            self.animating = true;
        }
        let (title, body, list, buttons, focus, danger) = (d.title.clone(), d.body.clone(), d.list.clone(), d.buttons.clone(), d.focus, d.danger);
        // Backdrop.
        self.gfx.fill(Rect::new(0.0, 0.0, self.w, self.h), Rgba(0.0, 0.0, 0.0, 0.45 * e));
        self.hit(Rect::new(0.0, 0.0, self.w, self.h), Hit::DialogBackdrop);
        let w = W.min(self.w - 40.0);
        let body_h = self.gfx.measure_wrapped(&body, Font::UiWrap, w - 48.0).max(20.0);
        let list_h = if list.is_empty() { 0.0 } else { list.len() as f32 * 24.0 + 16.0 };
        let h = 64.0 + body_h + list_h + 84.0;
        let lift = (1.0 - e) * 14.0;
        let r = Rect::new((self.w - w) / 2.0, (self.h - h) / 2.0 - 20.0 + lift, w, h);
        self.gfx.push_opacity(e);
        self.gfx.round(Rect::new(r.x + 2.0, r.y + 8.0, r.w, r.h), 16.0, Rgba(0.0, 0.0, 0.0, 0.35));
        self.gfx.round(r, 16.0, p.panel);
        self.gfx.round_stroke(r, 16.0, p.border, 1.0);
        self.hit(r, Hit::DialogPanel);
        let icon = if danger { g::WARN } else { g::INFO };
        self.gfx.glyph(icon, Rect::new(r.x + 22.0, r.y + 22.0, 24.0, 28.0), Font::Icon, if danger { p.warn } else { p.action });
        self.gfx.text(&title, Rect::new(r.x + 54.0, r.y + 20.0, r.w - 76.0, 32.0), Font::Title, p.text, Align::Left);
        self.gfx.text_wrapped(&body, Rect::new(r.x + 24.0, r.y + 62.0, r.w - 48.0, body_h), Font::UiWrap, p.text2);
        let mut y = r.y + 62.0 + body_h + 10.0;
        if !list.is_empty() {
            let lr = Rect::new(r.x + 24.0, y, r.w - 48.0, list_h - 8.0);
            self.gfx.round(lr, 8.0, p.raised);
            let mut ly = lr.y + 4.0;
            for s in &list {
                self.gfx.text(s, Rect::new(lr.x + 12.0, ly, lr.w - 24.0, 24.0), Font::Small, p.text2, Align::Left);
                ly += 24.0;
            }
            y += list_h;
        }
        let _ = y;
        // Buttons, right-aligned.
        let by = r.b() - 56.0;
        let mut x = r.r() - 24.0;
        for (i, (label, style)) in buttons.iter().enumerate().rev() {
            let bw = (self.gfx.measure(label, Font::UiBold) + 36.0).max(92.0);
            x -= bw;
            let br = Rect::new(x, by, bw, 36.0);
            let hov = self.hovering(&Hit::DialogButton(i));
            let (bg, fg) = match style {
                Style::Primary => (p.action, p.on_action),
                Style::Danger => (p.danger, Rgba(0.12, 0.05, 0.05, 1.0)),
                Style::Plain => (if hov { p.hover.alpha(0.14) } else { p.raised }, p.text),
            };
            self.gfx.round(br, 9.0, if hov && *style != Style::Plain { bg.alpha(0.88) } else { bg });
            if i == focus {
                self.gfx.round_stroke(Rect::new(br.x - 3.0, br.y - 3.0, br.w + 6.0, br.h + 6.0), 11.0, p.focus_ring, 2.0);
            }
            self.gfx.text(label, br, Font::UiBold, fg, Align::Center);
            self.hit(br, Hit::DialogButton(i));
            x -= 10.0;
        }
        self.gfx.pop_opacity();
    }
}

impl App {
    /// Running transfers as cards in the bottom corner: what is being copied, how far it is,
    /// time left, pause and cancel. Clicking a card opens the full jobs list.
    pub fn paint_progress(&mut self) {
        self.ops_sync();
        if self.jobs_open || self.ops.is_some() {
            return;
        }
        let running: Vec<(u64, String, f32, String, bool, std::time::Duration)> = self
            .jobs
            .iter()
            .filter(|j| j.finished.is_none() && j.started.elapsed().as_millis() > 350 && j.sources.len() + j.dest.iter().count() > 0)
            .map(|j| {
                let t = j.progress.total.load(std::sync::atomic::Ordering::Relaxed);
                let d = j.progress.done.load(std::sync::atomic::Ordering::Relaxed);
                let f = if t > 0 { (d as f32 / t as f32).min(1.0) } else { 0.0 };
                let cur = j.progress.current.lock().map(|c| c.clone()).unwrap_or_default();
                (j.id, j.label.clone(), f, cur, j.progress.paused.load(std::sync::atomic::Ordering::Relaxed), j.started.elapsed())
            })
            .collect();
        if running.is_empty() {
            return;
        }
        let p = self.pal;
        let w = 360.0f32.min(self.w - 32.0);
        let mut y = self.h - 52.0;
        for (id, label, f, cur, paused, el) in running.into_iter().take(3) {
            let h = 92.0;
            y -= h;
            // Slide in during the first 200 ms.
            let t = ((el.as_millis() as f32 - 350.0) / crate::paint::motion(200.0)).clamp(0.0, 1.0);
            let e = if self.settings.reduce_motion { 1.0 } else { 1.0 - (1.0 - t).powi(3) };
            if e < 1.0 {
                self.animating = true;
            }
            let r = Rect::new(self.w - w - 16.0 + (1.0 - e) * 40.0, y, w, h);
            self.gfx.push_opacity(e);
            self.gfx.round(Rect::new(r.x + 1.0, r.y + 5.0, r.w, r.h), 14.0, Rgba(0.0, 0.0, 0.0, 0.3));
            self.gfx.round(r, 14.0, p.panel);
            self.gfx.round_stroke(r, 14.0, p.border, 1.0);
            self.hit(r, Hit::ProgressCard(id));
            self.gfx.text(&label, Rect::new(r.x + 16.0, r.y + 10.0, r.w - 100.0, 24.0), Font::UiBold, p.text, Align::Left);
            let left = if paused {
                "Paused".to_string()
            } else if f > 0.03 {
                let secs = el.as_secs_f32() * (1.0 - f) / f;
                if secs < 5.0 {
                    "A few seconds left".into()
                } else if secs < 90.0 {
                    format!("About {} seconds left", (secs / 5.0).round() as u32 * 5)
                } else {
                    format!("About {} minutes left", (secs / 60.0).round() as u32)
                }
            } else {
                "Calculating…".into()
            };
            let bar = Rect::new(r.x + 16.0, r.y + 42.0, r.w - 32.0, 6.0);
            self.gfx.round(bar, 3.0, p.raised);
            self.gfx.round(Rect::new(bar.x, bar.y, (bar.w * f).max(6.0), bar.h), 3.0, if paused { p.warn } else { p.action });
            let name = rivet_core::names::leaf(&cur).to_string();
            self.gfx.text(&format!("{}%  ·  {}", (f * 100.0) as u32, left), Rect::new(r.x + 16.0, r.y + 54.0, r.w * 0.5, 24.0), Font::Small, p.text2, Align::Left);
            self.gfx.text(&name, Rect::new(r.x + r.w * 0.5, r.y + 54.0, r.w * 0.5 - 16.0, 24.0), Font::Small, p.muted, Align::Right);
            self.button(Rect::new(r.r() - 76.0, r.y + 6.0, 30.0, 30.0), if paused { g::PLAY } else { g::PAUSE }, Hit::JobPause(id), true);
            self.button(Rect::new(r.r() - 42.0, r.y + 6.0, 30.0, 30.0), g::CLOSE, Hit::JobCancel(id), true);
            self.gfx.pop_opacity();
            y -= 10.0;
        }
    }
}
