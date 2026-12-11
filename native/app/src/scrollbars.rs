//! One scroll bar for every scrolling area that has none of its own: the navigation pane, the
//! Settings page, the Open with list, the terminal's history and the file list's horizontal
//! scroll. Thin at rest, wider on hover, draggable, and a click on the track jumps a page.

use crate::app::{App, Hit, Press};
use crate::gfx::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Area {
    Nav,
    Page,
    OpenWith,
    Term,
    /// A file list's horizontal scroll.
    PaneX(usize),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Geo {
    pub track: Rect,
    pub view: f32,
    pub content: f32,
    pub vertical: bool,
}

impl Geo {
    fn track_len(&self) -> f32 {
        if self.vertical {
            self.track.h
        } else {
            self.track.w
        }
    }
    fn thumb_len(&self) -> f32 {
        (self.track_len() * self.view / self.content.max(1.0)).max(28.0).min(self.track_len())
    }
    fn range(&self) -> f32 {
        (self.content - self.view).max(0.0)
    }
}

impl App {
    /// The area's scroll offset (top or left, in its own units).
    fn area_scroll(&self, a: Area) -> f32 {
        match a {
            Area::Nav => self.nav_scroll,
            Area::Page => self.page.as_ref().map(|p| p.scroll).unwrap_or(0.0),
            Area::OpenWith => self.ow.as_ref().map(|o| o.scroll_pos()).unwrap_or(0.0),
            Area::Term => self.term.as_ref().map(|t| (t.screen.scrollback.len() - t.scroll.min(t.screen.scrollback.len())) as f32).unwrap_or(0.0),
            Area::PaneX(p) => self.views.get(&self.key_for_pane(p)).map(|v| v.scroll_x).unwrap_or(0.0),
        }
    }

    fn set_area_scroll(&mut self, a: Area, v: f32) {
        let range = self.scroll_geo.get(&a).map(|g| g.range()).unwrap_or(0.0);
        let v = v.clamp(0.0, range);
        match a {
            Area::Nav => self.nav_scroll = v,
            Area::Page => {
                if let Some(p) = self.page.as_mut() {
                    p.scroll = v;
                }
            }
            Area::OpenWith => {
                if let Some(o) = self.ow.as_mut() {
                    o.set_scroll(v);
                }
            }
            Area::Term => {
                if let Some(t) = self.term.as_mut() {
                    let sb = t.screen.scrollback.len();
                    t.scroll = sb.saturating_sub(v.round() as usize);
                }
            }
            Area::PaneX(p) => {
                let key = self.key_for_pane(p);
                if let Some(view) = self.views.get_mut(&key) {
                    view.scroll_x = v;
                }
            }
        }
        self.invalidate();
    }

    /// Draw the bar for `a` (nothing when everything fits) and register it for the mouse.
    pub fn scrollbar(&mut self, a: Area, track: Rect, view: f32, content: f32, vertical: bool) {
        let g = Geo { track, view, content, vertical };
        self.scroll_geo.insert(a, g);
        if content <= view + 1.0 {
            return;
        }
        let hit = Hit::ScrollBar(a);
        let held = matches!(self.press, Some(Press::Bar { area, .. }) if area == a);
        let v = self.tween(&format!("bar:{a:?}"), if held || self.hovering(&hit) { 1.0 } else { 0.0 }, 0.12);
        let s = self.area_scroll(a).min(g.range());
        let tl = g.thumb_len();
        let pos = (s / g.range().max(1.0)) * (g.track_len() - tl);
        let thick = 4.0 + 4.0 * v;
        let p = self.pal;
        let thumb = if vertical { Rect::new(track.r() - thick - 1.0, track.y + pos, thick, tl) } else { Rect::new(track.x + pos, track.b() - thick - 1.0, tl, thick) };
        if v > 0.01 {
            let full = if vertical { Rect::new(track.r() - 9.0, track.y, 8.0, track.h) } else { Rect::new(track.x, track.b() - 9.0, track.w, 8.0) };
            self.gfx.round(full, 4.0, p.muted.alpha(0.12 * v));
        }
        self.gfx.round(thumb, thick / 2.0, p.muted.alpha(0.45 + 0.4 * v));
        let grab = if vertical { Rect::new(track.r() - 12.0, track.y, 12.0, track.h) } else { Rect::new(track.x, track.b() - 12.0, track.w, 12.0) };
        self.hit(grab, hit);
    }

    /// Mouse down on a bar: grab the thumb, or jump a page towards the click and grab it there.
    pub fn scrollbar_down(&mut self, a: Area, x: f32, y: f32) {
        let Some(g) = self.scroll_geo.get(&a).copied() else { return };
        let at = if g.vertical { y } else { x };
        let start = if g.vertical { g.track.y } else { g.track.x };
        let s = self.area_scroll(a).min(g.range());
        let tl = g.thumb_len();
        let pos = start + (s / g.range().max(1.0)) * (g.track_len() - tl);
        let mut s0 = s;
        if at < pos || at > pos + tl {
            s0 = if at < pos { s - g.view * 0.9 } else { s + g.view * 0.9 };
            self.set_area_scroll(a, s0);
            s0 = self.area_scroll(a);
        }
        let per_px = g.range() / (g.track_len() - tl).max(1.0);
        self.press = Some(Press::Bar { area: a, at0: at, s0, per_px });
    }

    pub fn scrollbar_drag(&mut self, a: Area, x: f32, y: f32, at0: f32, s0: f32, per_px: f32) {
        let vertical = self.scroll_geo.get(&a).map(|g| g.vertical).unwrap_or(true);
        let at = if vertical { y } else { x };
        self.set_area_scroll(a, s0 + (at - at0) * per_px);
    }
}
