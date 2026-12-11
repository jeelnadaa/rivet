//! Immediate-mode painting. Every frame rebuilds `hits` so input always matches what is drawn.

use crate::app::*;
use crate::gfx::{Align, Font, Rect};
use crate::theme::Rgba;
use crate::view::{GROUP_H, HEADER_H};
use crate::worker::IconKey;
use rivet_core::commands::Cmd;
use rivet_core::format;
use rivet_core::item::{category, Category};
use rivet_core::settings::ViewMode;
use rivet_core::sort::Column;
use rivet_core::{Item, ItemKind};
use rivet_win::shell::{HOME, RECYCLE_BIN, THIS_PC};
use std::collections::HashMap;

pub mod g {
    pub const BACK: u32 = 0xE72B;
    pub const FORWARD: u32 = 0xE72A;
    pub const UP: u32 = 0xE74A;
    pub const REFRESH: u32 = 0xE72C;
    pub const CHEVRON_R: u32 = 0xE76C;
    pub const CHEVRON_D: u32 = 0xE70D;
    pub const CHEVRON_U: u32 = 0xE70E;
    pub const SEARCH: u32 = 0xE721;
    pub const ADD: u32 = 0xE710;
    pub const CLOSE: u32 = 0xE711;
    pub const MIN: u32 = 0xE921;
    pub const MAX: u32 = 0xE922;
    pub const RESTORE: u32 = 0xE923;
    pub const CUT: u32 = 0xE8C6;
    pub const COPY: u32 = 0xE8C8;
    pub const PASTE: u32 = 0xE77F;
    pub const RENAME: u32 = 0xE8AC;
    pub const DELETE: u32 = 0xE74D;
    pub const SORT: u32 = 0xE8CB;
    pub const VIEW: u32 = 0xE890;
    pub const MORE: u32 = 0xE712;
    pub const HOME: u32 = 0xE80F;
    pub const PIN: u32 = 0xE718;
    pub const PC: u32 = 0xE7F8;
    pub const DRIVE: u32 = 0xEDA2;
    pub const NETWORK: u32 = 0xE968;
    pub const BIN: u32 = 0xE74D;
    pub const FOLDER: u32 = 0xE8B7;
    pub const DOC: u32 = 0xE8A5;
    pub const DETAILS_PANE: u32 = 0xE90D;
    pub const LIST: u32 = 0xE8FD;
    pub const TILES: u32 = 0xECA5;
    pub const CHECK: u32 = 0xE73E;
    pub const JOBS: u32 = 0xE895;
    pub const INFO: u32 = 0xE946;
    pub const WARN: u32 = 0xE7BA;
    pub const PROPERTIES: u32 = 0xE90F;
    pub const UNDO: u32 = 0xE7A7;
    pub const PAUSE: u32 = 0xE769;
    pub const PLAY: u32 = 0xE768;
}

/// Text for a details cell (also used to size columns to fit).
pub fn cell_text(it: &Item, c: Column, show_ext: bool, sizes: &HashMap<String, u64>) -> String {
    match c {
        Column::Name => display_name(it, show_ext),
        Column::Modified => rivet_win::dates::short(it.modified),
        Column::Created => rivet_win::dates::short(it.created),
        Column::Accessed => rivet_win::dates::short(it.accessed),
        Column::Type => it.type_name.clone().unwrap_or_else(|| rivet_win::shell::type_name(it)),
        Column::Size => match (it.kind, it.size, it.capacity) {
            (ItemKind::Drive, _, Some((free, total))) => format!("{} free of {}", format::size_short(free), format::size_short(total)),
            (_, Some(s), _) if !it.is_container() => format::size_kb(s),
            _ => sizes.get(&it.path.to_lowercase()).map(|s| format::size_short(*s)).unwrap_or_default(),
        },
        Column::Attributes => format::attributes(it.attributes),
        Column::Path => it.origin.clone().or_else(|| rivet_core::names::parent(&it.path)).unwrap_or_default(),
    }
}

pub fn display_name(it: &Item, show_ext: bool) -> String {
    if show_ext || it.is_container() {
        it.name.clone()
    } else {
        it.stem().to_string()
    }
}

pub fn folder_tint(name: &str, pal: &crate::theme::Palette) -> (Rgba, Rgba) {
    // Pastel category colours are decorative; a stable hash keeps a folder's colour.
    const TINTS: [u32; 5] = [0xE8C872, 0xB9D98A, 0xC6B9EC, 0x9CC7E8, 0xEDA98F];
    if !pal.dark && pal.workspace.0 > 0.9 {
        return (pal.folder, pal.folder_back);
    }
    let h = name.bytes().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let front = crate::theme::hex(TINTS[(h % 5) as usize]);
    (front, front.mix(Rgba(0.0, 0.0, 0.0, 1.0), 0.22))
}

impl App {
    pub(crate) fn hit(&mut self, r: Rect, h: Hit) {
        self.hits.push((r, h));
    }

    pub(crate) fn hovering(&self, h: &Hit) -> bool {
        self.hover.as_ref() == Some(h)
    }

    pub fn icon_px(&self, dip: f32) -> u32 {
        let px = (dip * self.gfx.dpi / 96.0).round() as u32;
        match px {
            0..=16 => 16,
            17..=32 => 32,
            33..=48 => 48,
            49..=96 => 96,
            97..=128 => 128,
            _ => 256,
        }
    }

    fn icon_key(&self, it: &Item, dip: f32, thumbs: bool) -> IconKey {
        let px = self.icon_px(dip);
        if thumbs && !self.settings.icons_only && px >= 48 && !it.is_container() && matches!(category(it), Category::Image | Category::Video | Category::Document) && !it.is_online_only() {
            return IconKey::Thumb(it.path.clone(), px);
        }
        // Files and folders on a phone: the type's icon from the cache. Asking the device for
        // every item's own icon would cost a round trip each.
        if rivet_win::shell::device_levels(&it.path).map(|l| l.len() > 2).unwrap_or(false) {
            return if it.is_container() { IconKey::Ext("<dir>".into(), px) } else { IconKey::Ext(it.extension(), px) };
        }
        if it.kind == ItemKind::Drive || it.kind == ItemKind::Virtual || rivet_win::icons::needs_own_icon(&it.name) || !App::is_fs_path(&it.path) {
            return IconKey::Own(it.path.clone(), px);
        }
        if it.is_container() {
            return IconKey::Ext("<dir>".into(), px);
        }
        // An extension Rivet always opens with a chosen app shows that app's icon.
        let ext = it.extension();
        if let Some((_, id)) = self.settings.open_with.get(&ext) {
            return IconKey::App(ext, id.clone(), px);
        }
        IconKey::Ext(ext, px)
    }

    pub(crate) fn bitmap_for(&mut self, key: &IconKey) -> Option<windows::Win32::Graphics::Direct2D::ID2D1Bitmap> {
        if self.bitmap_epoch != self.gfx.epoch {
            self.bitmaps.clear();
            self.icons.clear_pending();
            self.bitmap_epoch = self.gfx.epoch;
        }
        match self.bitmaps.get(key) {
            Some(b) => b.clone(),
            None => {
                self.icons.request(key.clone());
                None
            }
        }
    }

    /// Draw an item's icon: folders are Rivet's folder objects, everything else Shell icons
    /// or thumbnails (falling back to the icon while a thumbnail loads).
    fn draw_icon(&mut self, it: &Item, r: Rect, thumbs: bool, hover: bool) {
        self.draw_icon_body(it, r, thumbs, hover);
        self.paint_badges(it, r);
    }

    /// Name colour: Folder Options can show compressed files in blue and encrypted ones in green.
    fn name_col(&self, it: &Item, alpha: f32) -> Rgba {
        let p = &self.pal;
        let c = if self.settings.color_compressed && it.attributes & 0x4000 != 0 {
            if p.dark { Rgba(0.45, 0.85, 0.5, 1.0) } else { Rgba(0.0, 0.5, 0.12, 1.0) }
        } else if self.settings.color_compressed && it.attributes & 0x800 != 0 {
            if p.dark { Rgba(0.5, 0.7, 1.0, 1.0) } else { Rgba(0.0, 0.3, 0.85, 1.0) }
        } else {
            p.text
        };
        c.alpha(alpha)
    }

    /// Rivet's overlay badges: a shortcut arrow on shortcuts and links, and the sync state of
    /// files in OneDrive.
    fn paint_badges(&mut self, it: &Item, r: Rect) {
        if it.kind == ItemKind::Drive || it.kind == ItemKind::Virtual {
            return;
        }
        let cloud = rivet_win::extra::cloud_state(&it.path, it.attributes);
        let ext = it.extension();
        let link = (!it.is_container() && (ext == "lnk" || ext == "url")) || (it.attributes & 0x400 != 0 && cloud.is_none() && App::is_fs_path(&it.path));
        let s = (r.w * 0.42).clamp(8.0, 22.0);
        let w = (s / 9.0).max(1.1);
        if link {
            let b = Rect::new(r.x, r.b() - s, s, s);
            self.gfx.round(b, s * 0.22, Rgba(1.0, 1.0, 1.0, 0.97));
            self.gfx.round_stroke(b, s * 0.22, Rgba(0.0, 0.0, 0.0, 0.25), 0.8);
            let blue = Rgba(0.1, 0.42, 0.86, 1.0);
            let (x0, y0, x1, y1) = (b.x + s * 0.28, b.y + s * 0.74, b.x + s * 0.72, b.y + s * 0.3);
            self.gfx.line(x0, y0, x1, y1, blue, w);
            self.gfx.line(x1, y1, x1 - s * 0.3, y1, blue, w);
            self.gfx.line(x1, y1, x1, y1 + s * 0.3, blue, w);
        }
        if let Some(c) = cloud {
            let cr = s * 0.5;
            let (cx, cy) = (r.r() - cr, r.b() - cr);
            let green = Rgba(0.13, 0.6, 0.27, 1.0);
            let blue = Rgba(0.1, 0.42, 0.86, 1.0);
            let check = |g: &crate::gfx::Gfx, col: Rgba| {
                g.line(cx - cr * 0.45, cy + cr * 0.02, cx - cr * 0.1, cy + cr * 0.38, col, w);
                g.line(cx - cr * 0.1, cy + cr * 0.38, cx + cr * 0.48, cy - cr * 0.32, col, w);
            };
            match c {
                rivet_win::extra::CloudState::Pinned => {
                    self.gfx.circle(cx, cy, cr, green);
                    check(&self.gfx, Rgba(1.0, 1.0, 1.0, 1.0));
                }
                rivet_win::extra::CloudState::Local => {
                    self.gfx.circle(cx, cy, cr, green);
                    self.gfx.circle(cx, cy, cr - w, Rgba(1.0, 1.0, 1.0, 1.0));
                    check(&self.gfx, green);
                }
                rivet_win::extra::CloudState::OnlineOnly => {
                    self.gfx.circle(cx, cy, cr, Rgba(1.0, 1.0, 1.0, 1.0));
                    // A small cloud: three bumps on a flat base.
                    let k = cr * 0.62;
                    self.gfx.circle(cx - k * 0.45, cy + k * 0.15, k * 0.38, blue);
                    self.gfx.circle(cx + k * 0.1, cy - k * 0.12, k * 0.5, blue);
                    self.gfx.circle(cx + k * 0.55, cy + k * 0.2, k * 0.33, blue);
                    self.gfx.fill(Rect::new(cx - k * 0.45, cy + k * 0.15, k * 1.0, k * 0.38), blue);
                }
            }
        }
    }

    fn draw_icon_body(&mut self, it: &Item, r: Rect, thumbs: bool, hover: bool) {
        let fs_folder = it.kind == ItemKind::Folder && App::is_fs_path(&it.path) && !it.path.to_lowercase().contains(".zip");
        if fs_folder {
            let (front, back) = folder_tint(&it.name, &self.pal);
            let paper = Rgba(0.98, 0.97, 0.93, 1.0);
            self.gfx.folder(r, front, back, paper, if hover && !self.settings.reduce_motion { r.h * 0.06 } else { 0.0 });
            return;
        }
        let key = self.icon_key(it, r.w, thumbs);
        let mut bmp = self.bitmap_for(&key);
        if bmp.is_none() {
            if let IconKey::Thumb(..) = key {
                let k2 = self.icon_key(it, r.w, false);
                bmp = self.bitmap_for(&k2);
            }
        }
        match bmp {
            Some(b) => {
                let size = unsafe { b.GetSize() };
                // Keep aspect ratio inside the square (thumbnails are not square).
                let s = (r.w / size.width.max(1.0)).min(r.h / size.height.max(1.0));
                let (w, h) = (size.width * s, size.height * s);
                let dst = Rect::new(r.x + (r.w - w) / 2.0, r.y + (r.h - h) / 2.0, w, h);
                self.gfx.bitmap(&b, dst, if it.is_hidden() { 0.55 } else { 1.0 });
            }
            None => {
                let glyph = if it.is_container() { g::FOLDER } else { g::DOC };
                let f = if r.w > 30.0 { Font::IconLarge } else { Font::Icon };
                self.gfx.glyph(glyph, r, f, self.pal.muted);
            }
        }
    }

    /// Ease `key` towards `target` over `secs` (scaled by `motion`) and return its value now.
    /// A key seen for the first time starts at `from` (use `target` to start settled).
    pub(crate) fn tween_from(&mut self, key: &str, from: f32, target: f32, secs: f32) -> f32 {
        if self.settings.reduce_motion {
            return target;
        }
        let frame = self.frame;
        let now = std::time::Instant::now();
        let tw = self.tweens.entry(key.to_string()).or_insert(Tween { from, to: from, start: now, secs, seen: frame });
        tw.seen = frame;
        if (tw.to - target).abs() > f32::EPSILON {
            tw.from = tw.value(now);
            tw.to = target;
            tw.start = now;
            tw.secs = motion(secs);
        }
        let v = tw.value(now);
        if (v - target).abs() > 0.0005 {
            self.animating = true;
        }
        v
    }

    pub(crate) fn tween(&mut self, key: &str, target: f32, secs: f32) -> f32 {
        self.tween_from(key, target, target, secs)
    }

    /// A resize line: invisible at rest, an accent line on hover, thicker with a grip while held.
    /// `at` is the line's x (vertical) or y (horizontal); `from`/`len` its extent.
    pub(crate) fn resize_cue(&mut self, key: &str, at: f32, from: f32, len: f32, vertical: bool, hit: Hit, held: bool) {
        let hover = self.hovering(&hit);
        let v = self.tween(&format!("resize:{key}"), if held { 2.0 } else if hover { 1.0 } else { 0.0 }, 0.12);
        if v > 0.01 {
            let p = self.pal;
            let a = v.min(1.0);
            let thick = 2.0 + (v - 1.0).max(0.0) * 1.5;
            let line = if vertical { Rect::new(at - thick / 2.0, from, thick, len) } else { Rect::new(from, at - thick / 2.0, len, thick) };
            self.gfx.round(line, thick / 2.0, p.action.alpha(0.85 * a));
            if v > 1.0 {
                // The grip: a pill in the middle while dragging.
                let g = v - 1.0;
                let (gw, gh) = if vertical { (6.0, 28.0) } else { (28.0, 6.0) };
                let c = if vertical { (at, from + len / 2.0) } else { (from + len / 2.0, at) };
                let gr = Rect::new(c.0 - gw / 2.0, c.1 - gh / 2.0, gw, gh);
                self.gfx.round(gr, 3.0, p.action.alpha(g));
            }
        }
        // A wider grab area than the line itself.
        let r = if vertical { Rect::new(at - 4.0, from, 8.0, len) } else { Rect::new(from, at - 4.0, len, 8.0) };
        self.hit(r, hit);
    }

    /// The hover background, faded in over ~120 ms after the pointer arrives.
    pub(crate) fn hover_col(&mut self) -> Rgba {
        let h = self.pal.hover;
        if self.settings.reduce_motion {
            return h;
        }
        let t = (self.hover_since.elapsed().as_secs_f32() / motion(0.12)).min(1.0);
        if t < 1.0 {
            self.animating = true;
        }
        Rgba(h.0, h.1, h.2, h.3 * (1.0 - (1.0 - t).powi(2)))
    }

    /// 0..1 ease-out progress of an animation that started at `since` and lasts `secs`.
    pub(crate) fn anim(&mut self, since: std::time::Instant, secs: f32) -> f32 {
        if self.settings.reduce_motion {
            return 1.0;
        }
        let t = (since.elapsed().as_secs_f32() / motion(secs)).min(1.0);
        if t < 1.0 {
            self.animating = true;
        }
        1.0 - (1.0 - t).powi(3)
    }

    pub(crate) fn button(&mut self, r: Rect, glyph: u32, h: Hit, enabled: bool) {
        if enabled && self.hovering(&h) {
            let c = self.hover_col();
            self.gfx.round(r, 8.0, c);
        }
        let p = self.pal;
        self.gfx.glyph(glyph, r, Font::Icon, if enabled { p.text } else { p.muted.alpha(0.5) });
        if enabled {
            self.hit(r, h);
        }
    }

    fn text_button(&mut self, r: Rect, glyph: u32, label: &str, h: Hit, enabled: bool, chevron: bool) {
        if enabled && self.hovering(&h) {
            let c = self.hover_col();
            self.gfx.round(r, 8.0, c);
        }
        let p = self.pal;
        let c = if enabled { p.text } else { p.muted.alpha(0.5) };
        self.gfx.glyph(glyph, Rect::new(r.x + 6.0, r.y, 22.0, r.h), Font::Icon, c);
        self.gfx.text(label, Rect::new(r.x + 32.0, r.y, r.w - 34.0, r.h), Font::Ui, c, Align::Left);
        if chevron {
            self.gfx.glyph(g::CHEVRON_D, Rect::new(r.r() - 18.0, r.y, 14.0, r.h), Font::IconSmall, p.muted);
        }
        if enabled {
            self.hit(r, h);
        }
    }

    pub fn paint(&mut self) {
        self.frame += 1;
        let t0 = std::time::Instant::now();
        let after_load = self.perf_paint.take();
        self.paint_inner();
        // Forget tweens nothing drew this frame (rows scrolled away, closed toasts).
        let f = self.frame;
        if self.tweens.len() > 64 || f % 64 == 0 {
            self.tweens.retain(|_, t| t.seen == f);
        }
        if let Some(t) = after_load {
            crate::app::perf("paint", t0);
            crate::app::perf("load-to-painted", t);
        }
    }

    fn paint_inner(&mut self) {
        self.hits.clear();
        self.animating = false;
        self.handler_target = None;
        crate::gfx::set_mirror(if self.is_rtl() { Some(self.w) } else { None });
        let p = self.pal;
        self.gfx.clear(p.workspace);
        let (w, h) = (self.w, self.h);
        let title = Rect::new(0.0, 0.0, w, if self.fullscreen { 0.0 } else { TITLE_H });
        if !self.fullscreen {
            self.paint_title(title);
        }
        let mut y = title.b();
        let nav = Rect::new(0.0, y, w, NAV_H);
        self.paint_nav_row(nav);
        y += NAV_H;
        if self.settings.show_command_bar {
            self.paint_command_bar(Rect::new(0.0, y, w, CMD_H));
            y += CMD_H;
        }
        if self.update_banner {
            if let crate::updater::State::Ready(m, _) = &self.update {
                let v = m.version.clone();
                self.paint_update_banner(Rect::new(0.0, y, w, 36.0), &v);
                y += 36.0;
            }
        }
        let body = Rect::new(0.0, y, w, (h - y).max(0.0));
        let mut rest = body;
        // The sidebar slides in and out when toggled.
        let want = if self.settings.show_nav_pane && w > 640.0 { 1.0 } else { 0.0 };
        let dt = self.nav_at.elapsed().as_secs_f32();
        self.nav_at = std::time::Instant::now();
        if self.settings.reduce_motion {
            self.nav_t = want;
        } else if self.nav_t != want {
            let step = (dt / motion(0.18)).min(1.0);
            self.nav_t = if want > self.nav_t { (self.nav_t + step).min(want) } else { (self.nav_t - step).max(want) };
            self.animating = true;
            for v in self.views.values_mut() {
                v.dirty = true;
            }
        }
        if self.nav_t > 0.0 {
            let full = self.settings.nav_width.clamp(150.0, 420.0).min(w * 0.4);
            let e = 1.0 - (1.0 - self.nav_t).powi(3);
            let nw = (full * e).round();
            let (l, r) = rest.split_left(nw);
            self.gfx.clip(l);
            self.paint_sidebar(Rect::new(l.r() - full, l.y, full, l.h));
            self.gfx.unclip();
            if self.nav_t >= 1.0 {
                let held = matches!(self.press, Some(crate::app::Press::NavResize { .. }));
                self.resize_cue("nav", l.r(), l.y, l.h, true, Hit::NavResize, held);
            }
            rest = r;
        }
        if (self.settings.show_inspector || self.settings.show_preview) && rest.w > 700.0 {
            let iw = self.settings.inspector_width.clamp(200.0, 520.0);
            let (l, r) = rest.split_right(iw);
            self.paint_inspector(r);
            let held = matches!(self.press, Some(crate::app::Press::InspectorResize { .. }));
            self.resize_cue("inspector", r.x, r.y, r.h, true, Hit::InspectorResize, held);
            rest = l;
        }
        let status_h = if self.settings.show_status_bar { STATUS_H } else { 0.0 };
        let (panes, status) = (Rect::new(rest.x, rest.y, rest.w, rest.h - status_h), Rect::new(rest.x, rest.b() - status_h, rest.w, status_h));
        let th = self.term_h(panes.h);
        let panes = Rect::new(panes.x, panes.y, panes.w, panes.h - th);
        self.paint_panes(panes);
        if th > 0.0 {
            self.paint_terminal(Rect::new(panes.x, panes.b(), panes.w, th));
        }
        if status_h > 0.0 {
            self.paint_status(status);
        }
        if self.jobs_open {
            self.paint_jobs();
        }
        if self.page.is_some() {
            self.paint_settings_page(Rect::new(0.0, TITLE_H, self.w, (self.h - TITLE_H).max(0.0)));
        }
        self.paint_progress();
        if self.overlay.is_some() {
            self.paint_overlay();
        }
        self.paint_properties();
        self.paint_download();
        self.paint_open_with();
        self.paint_dialog();
        self.paint_toast();
        self.paint_popup();
        self.paint_drop_label();
        self.paint_tooltip();
        self.place_edits();
    }

    // ---------- title bar with tabs ----------

    fn paint_title(&mut self, r: Rect) {
        let p = self.pal;
        self.gfx.fill(r, p.sidebar);
        let caption_w = 46.0;
        let maxed = crate::is_maximized(self.hwnd);
        let buttons = [(Hit::Min, g::MIN), (Hit::Max, if maxed { g::RESTORE } else { g::MAX }), (Hit::Close, g::CLOSE)];
        for (i, (hit, glyph)) in buttons.iter().enumerate() {
            let br = Rect::new(r.r() - caption_w * (3 - i) as f32, r.y, caption_w, r.h - 8.0);
            let hov = self.caption_hover.as_ref() == Some(hit);
            if hov {
                self.gfx.fill(br, if *hit == Hit::Close { Rgba(0.77, 0.17, 0.11, 1.0) } else { p.hover });
            }
            self.gfx.glyph(*glyph, br, Font::IconSmall, if hov && *hit == Hit::Close { Rgba(1.0, 1.0, 1.0, 1.0) } else { p.text });
            self.hit(br, hit.clone());
        }
        // Jobs button sits left of the caption buttons, with a live badge.
        let active = self.jobs.iter().filter(|j| j.finished.is_none()).count();
        let jr = Rect::new(r.r() - caption_w * 3.0 - 44.0, r.y + 8.0, 36.0, 32.0);
        self.button(jr, g::JOBS, Hit::Jobs, true);
        let sr = Rect::new(jr.x - 40.0, jr.y, 36.0, 32.0);
        self.button(sr, 0xE713, Hit::OpenSettings, true);
        if active > 0 {
            self.gfx.circle(jr.r() - 8.0, jr.y + 8.0, 7.0, p.action);
            self.gfx.text(&active.to_string(), Rect::new(jr.r() - 15.0, jr.y + 1.0, 14.0, 14.0), Font::SmallBold, p.on_action, Align::Center);
        }
        // Tabs
        let left = r.x + 10.0;
        let right = sr.x - 50.0;
        let n = self.ws.tabs.len().max(1);
        let tw = ((right - left - 40.0) / n as f32).clamp(64.0, 240.0);
        // New tabs grow from nothing; the active tab's background slides to it.
        let grow: Vec<f32> = (0..self.ws.tabs.len()).map(|i| {
            let id = self.ws.tabs[i].id;
            self.tween_from(&format!("tabw:{id:?}"), 0.0, 1.0, 0.18)
        }).collect();
        {
            let mut ax = left;
            for gw in grow.iter().take(self.ws.active) {
                ax += tw * gw;
            }
            let ax = self.tween("tab-x", ax, 0.16);
            let aw = self.tween("tab-w", tw * grow.get(self.ws.active).copied().unwrap_or(1.0), 0.16);
            let tr = Rect::new(ax, r.y + 8.0, (aw - 4.0).max(0.0), r.h - 8.0);
            self.gfx.round(Rect::new(tr.x, tr.y, tr.w, tr.h + 10.0), 10.0, p.workspace);
            self.gfx.fill(Rect::new(tr.x + 14.0, tr.y, (tr.w - 28.0).max(0.0), 2.0), p.action);
        }
        let mut x = left;
        for i in 0..self.ws.tabs.len() {
            let path = self.ws.tabs[i].path().to_string();
            let label = self.label_for(&path);
            let active = i == self.ws.active;
            let tw = tw * grow[i];
            if tw < 30.0 {
                x += tw;
                continue;
            }
            let tr = Rect::new(x, r.y + 8.0, tw - 4.0, r.h - 8.0);
            let hov = self.hovering(&Hit::Tab(i)) || self.hovering(&Hit::TabClose(i));
            if active {
            } else if hov {
                self.gfx.round(tr.inset(0.0, 3.0), 8.0, p.hover);
            }
            let icon = Rect::new(tr.x + 10.0, tr.y + (tr.h - 16.0) / 2.0, 16.0, 16.0);
            self.paint_location_icon(&path, icon);
            let close_w = if active || hov { 28.0 } else { 6.0 };
            self.gfx.text(&label, Rect::new(icon.r() + 8.0, tr.y, tr.w - 40.0 - close_w + 6.0, tr.h), if active { Font::UiBold } else { Font::Ui }, if active { p.text } else { p.text2 }, Align::Left);
            self.hit(tr, Hit::Tab(i));
            if active || hov {
                let cr = Rect::new(tr.r() - 30.0, tr.y + (tr.h - 24.0) / 2.0, 24.0, 24.0);
                if self.hovering(&Hit::TabClose(i)) {
                    self.gfx.round(cr, 6.0, p.hover);
                }
                self.gfx.glyph(g::CLOSE, cr, Font::IconSmall, p.text2);
                self.hit(cr, Hit::TabClose(i));
            }
            x += tw;
        }
        let nr = Rect::new(x + 2.0, r.y + 12.0, 30.0, 28.0);
        self.button(nr, g::ADD, Hit::NewTab, true);
        // Everything else in the strip drags the window.
        self.hits.insert(0, (Rect::new(r.x, r.y, r.w, r.h), Hit::Caption));
    }

    fn paint_location_icon(&mut self, path: &str, r: Rect) {
        let p = self.pal;
        let glyph = match path {
            HOME => Some(g::HOME),
            THIS_PC => Some(g::PC),
            RECYCLE_BIN => Some(g::BIN),
            x if x == rivet_win::shell::NETWORK => Some(g::NETWORK),
            x if x.len() <= 3 && x.ends_with(":\\") => Some(g::DRIVE),
            _ => None,
        };
        match glyph {
            Some(gl) => self.gfx.glyph(gl, r, Font::Icon, p.text2),
            None => {
                let (f, b) = folder_tint(rivet_core::names::leaf(path), &p);
                self.gfx.folder(r, f, b, Rgba(0.98, 0.97, 0.93, 1.0), 0.0);
            }
        }
    }

    // ---------- navigation row ----------

    fn paint_nav_row(&mut self, r: Rect) {
        let p = self.pal;
        self.gfx.fill(r, p.workspace);
        let (can_back, can_fwd) = {
            let h = &self.ws.tab().pane().history;
            (h.can_back(), h.can_forward())
        };
        let cur = self.cur_path();
        let can_up = cur != HOME;
        let mut x = r.x + 10.0;
        let by = r.y + (r.h - 34.0) / 2.0;
        // Show or hide the sidebar.
        self.button(Rect::new(x, by, 34.0, 34.0), if self.settings.show_nav_pane { 0xE89F } else { 0xE8A0 }, Hit::SidebarToggle, true);
        x += 42.0;
        for (glyph, hit, en) in [(g::BACK, Hit::Back, can_back), (g::FORWARD, Hit::Forward, can_fwd), (g::UP, Hit::Up, can_up), (g::REFRESH, Hit::Refresh, true)] {
            self.button(Rect::new(x, by, 34.0, 34.0), glyph, hit, en);
            x += 36.0;
        }
        let search_w = (r.w * 0.26).clamp(160.0, 320.0);
        let addr = Rect::new(x + 6.0, by, r.r() - x - 6.0 - search_w - 22.0, 34.0);
        let search = Rect::new(addr.r() + 10.0, by, search_w, 34.0);
        // Address bar: breadcrumbs, or the native edit while editing.
        self.gfx.round(addr, 10.0, p.raised);
        if self.editing == Some(EditKind::Address) {
            self.gfx.round_stroke(addr, 10.0, p.focus_ring, 1.5);
            self.address_rect = Some(addr);
        } else {
            self.address_rect = None;
            self.hit(addr, Hit::Address);
            let icon = Rect::new(addr.x + 10.0, addr.y + 9.0, 16.0, 16.0);
            self.paint_location_icon(&cur, icon);
            let mut segs: Vec<(String, String)> = if let Some(levels) = rivet_win::shell::device_levels(&cur) {
                // A phone or camera: This PC > Pixel 8 > Internal shared storage > DCIM.
                let mut s = vec![(THIS_PC.to_string(), "This PC".to_string())];
                s.extend(levels.into_iter().map(|p| {
                    let l = self.label_for(&p);
                    (p, l)
                }));
                s
            } else if rivet_win::shell::is_virtual(&cur) {
                vec![(cur.clone(), self.label_for(&cur))]
            } else {
                let mut s = vec![(THIS_PC.to_string(), "This PC".to_string())];
                for (path, label) in rivet_core::names::segments(&cur) {
                    let l = if path.len() <= 3 && path.ends_with(":\\") { self.label_for(&path) } else { label };
                    s.push((path, l));
                }
                s
            };
            // Collapse leading crumbs that don't fit (Explorer shows a « menu; we drop them).
            // Room between the location icon and the history button.
            let avail = addr.w - 32.0 - 40.0;
            loop {
                let n = segs.len();
                let total: f32 = segs.iter().enumerate().map(|(i, (_, l))| self.gfx.measure(l, if i + 1 == n { Font::UiBold } else { Font::Ui }) + 30.0).sum();
                if total <= avail || segs.len() <= 1 {
                    break;
                }
                segs.remove(0);
            }
            let mut cx = icon.r() + 6.0;
            let last = segs.len().saturating_sub(1);
            for (i, (path, label)) in segs.iter().enumerate() {
                let tw = self.gfx.measure(label, if i == last { Font::UiBold } else { Font::Ui }) + 12.0;
                let cr = Rect::new(cx, addr.y + 4.0, tw, addr.h - 8.0);
                let hit = Hit::Crumb(path.clone());
                if self.hovering(&hit) {
                    self.gfx.round(cr, 6.0, p.hover);
                }
                self.gfx.text(label, cr, if i == last { Font::UiBold } else { Font::Ui }, p.text, Align::Center);
                self.hit(cr, hit);
                cx += tw;
                if i != last || rivet_win::fs::is_dir(path) {
                    let ch = Rect::new(cx, addr.y + 4.0, 18.0, addr.h - 8.0);
                    let hh = Hit::CrumbMenu(path.clone());
                    if self.hovering(&hh) {
                        self.gfx.round(ch, 6.0, p.hover);
                    }
                    self.gfx.glyph(g::CHEVRON_R, ch, Font::IconSmall, p.muted);
                    self.hit(ch, hh);
                    cx += 18.0;
                }
            }
            let hr = Rect::new(addr.r() - 32.0, addr.y + 3.0, 28.0, addr.h - 6.0);
            self.button(hr, g::CHEVRON_D, Hit::History, true);
        }
        // Search box (native edit inside).
        self.gfx.round(search, 10.0, p.raised);
        let focused = crate::edits::has_focus(self.edits.search);
        if focused {
            self.gfx.round_stroke(search, 10.0, p.focus_ring, 1.5);
        }
        self.gfx.glyph(g::SEARCH, Rect::new(search.x + 8.0, search.y, 20.0, search.h), Font::IconSmall, p.muted);
        self.search_rect = Some(Rect::new(search.x + 30.0, search.y + 8.0, search.w - 40.0, search.h - 16.0));
        self.hit(search, Hit::Search);
    }

    // ---------- command bar ----------

    fn paint_command_bar(&mut self, r: Rect) {
        let p = self.pal;
        self.gfx.fill(r, p.workspace);
        self.gfx.fill(Rect::new(r.x, r.b() - 1.0, r.w, 1.0), p.border.alpha(0.6));
        let has_sel = self.view().map(|v| v.sel.count() > 0).unwrap_or(false);
        let writable = self.can_write_here();
        let in_bin = self.cur_path() == RECYCLE_BIN;
        let mut x = r.x + 10.0;
        let y = r.y + 4.0;
        let hh = r.h - 8.0;
        if in_bin {
            let (n, _) = rivet_win::shell::recycle_bin_info();
            self.text_button(Rect::new(x, y, 170.0, hh), g::DELETE, "Empty Recycle Bin", Hit::RecycleEmpty, n > 0 || self.view().map(|v| !v.items.is_empty()).unwrap_or(false), false);
            x += 176.0;
            self.text_button(Rect::new(x, y, 160.0, hh), g::UNDO, if has_sel { "Restore selected" } else { "Restore all" }, Hit::RecycleRestore, self.view().map(|v| !v.items.is_empty()).unwrap_or(false), false);
            x += 166.0;
        } else {
            self.text_button(Rect::new(x, y, 82.0, hh), g::ADD, "New", Hit::NewMenu, writable, true);
            x += 90.0;
            self.gfx.fill(Rect::new(x, y + 8.0, 1.0, hh - 16.0), p.border);
            x += 8.0;
            let can_paste = writable && rivet_win::clip::has_files();
            for (glyph, cmd, en) in [(g::CUT, Cmd::Cut, has_sel), (g::COPY, Cmd::Copy, has_sel), (g::PASTE, Cmd::Paste, can_paste), (g::RENAME, Cmd::Rename, has_sel && writable), (g::DELETE, Cmd::Delete, has_sel && !self.view().map(|v| v.virtual_page).unwrap_or(true))] {
                self.button(Rect::new(x, y, 36.0, hh), glyph, Hit::Cmd(cmd), en);
                x += 38.0;
            }
            self.button(Rect::new(x, y, 36.0, hh), g::PROPERTIES, Hit::Cmd(Cmd::Properties), true);
            x += 44.0;
        }
        self.gfx.fill(Rect::new(x, y + 8.0, 1.0, hh - 16.0), p.border);
        x += 8.0;
        self.text_button(Rect::new(x, y, 84.0, hh), g::SORT, "Sort", Hit::SortMenu, true, true);
        x += 88.0;
        let mode = self.view().map(|v| v.fv.mode.label()).unwrap_or("View");
        let vw = self.gfx.measure(mode, Font::Ui) + 56.0;
        self.text_button(Rect::new(x, y, vw.max(84.0), hh), g::VIEW, mode, Hit::ViewMenu, true, true);
        x += vw.max(84.0) + 4.0;
        self.button(Rect::new(x, y, 36.0, hh), g::MORE, Hit::MoreMenu, true);
        // Right side: Details pane toggle.
        let dr = Rect::new(r.r() - 120.0, y, 110.0, hh);
        let on = self.settings.show_inspector;
        if on {
            self.gfx.round(dr, 8.0, p.selection);
        }
        self.text_button(dr, g::DETAILS_PANE, "Details", Hit::Cmd(Cmd::ToggleInspector), true, false);
    }

    fn paint_update_banner(&mut self, r: Rect, version: &str) {
        let p = self.pal;
        self.gfx.fill(r, p.selection);
        self.gfx.text(&format!("Rivet {version} is downloaded and verified. Restart to update."), Rect::new(r.x + 16.0, r.y, r.w - 300.0, r.h), Font::Ui, p.text, Align::Left);
        let b1 = Rect::new(r.r() - 250.0, r.y + 4.0, 130.0, r.h - 8.0);
        self.gfx.round(b1, 8.0, p.action);
        self.gfx.text("Restart now", b1, Font::UiBold, p.on_action, Align::Center);
        self.hit(b1, Hit::UpdateNow);
        let b2 = Rect::new(r.r() - 112.0, r.y + 4.0, 100.0, r.h - 8.0);
        if self.hovering(&Hit::UpdateLater) {
            self.gfx.round(b2, 8.0, p.hover);
        }
        self.gfx.text("Later", b2, Font::Ui, p.text, Align::Center);
        self.hit(b2, Hit::UpdateLater);
    }

    // ---------- navigation pane ----------

    fn paint_sidebar(&mut self, r: Rect) {
        let p = self.pal;
        self.gfx.fill(r, p.sidebar);
        let row_h = 30.0;
        let content_h = self.nav_nodes.len() as f32 * row_h + 16.0;
        self.nav_scroll = self.nav_scroll.min((content_h - r.h).max(0.0)).max(0.0);
        // The whole pane answers right-clicks and drops; rows drawn after it take precedence.
        self.hit(r, Hit::Nav(crate::navgroups::NAV_BLANK.to_string()));
        if self.drop_hover.as_deref() == Some(crate::navgroups::NAV_BLANK) {
            self.gfx.stroke(r.inset(3.0, 3.0), p.action.alpha(0.6), 1.5);
        }
        self.gfx.clip(r);
        let mut y = r.y + 8.0 - self.nav_scroll;
        let n = self.nav_nodes.len();
        let cur_i = self.nav_current_index();
        if let Some(ci) = cur_i {
            let target = ci as f32 * row_h;
            let cy = self.tween("nav-cur", target, 0.16);
            let rr = Rect::new(r.x + 6.0, r.y + 8.0 - self.nav_scroll + cy, r.w - 12.0, row_h - 2.0);
            self.gfx.round(rr, 8.0, p.selection);
            self.gfx.round(Rect::new(rr.x, rr.y + 7.0, 3.0, rr.h - 14.0), 2.0, p.action);
        }
        let expand = self.expand_anim.clone().filter(|(_, t)| t.elapsed().as_secs_f32() < motion(0.2));
        for i in 0..n {
            let (path, label, depth, expandable, expanded, icon, section) = {
                let nd = &self.nav_nodes[i];
                (nd.path.clone(), nd.label.clone(), nd.depth, nd.expandable, nd.expanded, nd.icon, nd.section)
            };
            if section {
                self.gfx.fill(Rect::new(r.x + 16.0, y + row_h / 2.0, r.w - 32.0, 1.0), p.border);
                y += row_h;
                continue;
            }
            if y + row_h < r.y || y > r.b() {
                y += row_h;
                continue;
            }
            // Children of a node just expanded fade and slide in.
            let fade = match &expand {
                Some((parent, t)) if path.len() > parent.len() && path[..parent.len()].eq_ignore_ascii_case(parent) => {
                    self.animating = true;
                    1.0 - (1.0 - (t.elapsed().as_secs_f32() / motion(0.2)).min(1.0)).powi(3)
                }
                _ => 1.0,
            };
            self.gfx.push_opacity(fade);
            let row_y = y - (1.0 - fade) * 6.0;
            let rr = Rect::new(r.x + 6.0, row_y, r.w - 12.0, row_h - 2.0);
            let is_cur = cur_i == Some(i);
            let hit = Hit::Nav(path.clone());
            let drop = self.drop_hover.as_ref().map(|d| d.eq_ignore_ascii_case(&path)).unwrap_or(false);
            if drop && !is_cur {
                self.gfx.round(rr, 8.0, p.selection);
            } else if is_cur {
            } else if self.hovering(&hit) || (self.focus_nav && self.nav_focus == i) {
                let c = if self.hovering(&hit) { self.hover_col() } else { p.hover };
                self.gfx.round(rr, 8.0, c);
            }
            if self.focus_nav && self.nav_focus == i {
                self.gfx.round_stroke(rr, 8.0, p.focus_ring, 1.0);
            }
            // The row first, so the chevron (registered after it) wins its own clicks.
            self.hit(rr, hit.clone());
            // Deep trees compress their indent so names keep at least ~110 px.
            let max_indent = (rr.w - 150.0).max(40.0);
            let lin = depth as f32 * 14.0;
            // Linear up to a knee, then easing towards the cap so every level still steps in.
            let knee = max_indent * 0.6;
            let step = if lin <= knee { lin } else { knee + (max_indent - knee) * (1.0 - (-(lin - knee) / (max_indent - knee)).exp()) };
            let indent = rr.x + 4.0 + step;
            if expandable {
                let er = Rect::new(indent, rr.y, 18.0, rr.h);
                let v = self.tween(&format!("chev:{path}"), if expanded { 1.0 } else { 0.0 }, 0.14);
                if v < 0.999 {
                    self.gfx.glyph(g::CHEVRON_R, Rect::new(er.x + v * 2.0, er.y + v * 2.0, er.w, er.h), Font::IconSmall, p.muted.alpha(1.0 - v));
                }
                if v > 0.001 {
                    self.gfx.glyph(g::CHEVRON_D, Rect::new(er.x + (1.0 - v) * -2.0, er.y + (1.0 - v) * -2.0, er.w, er.h), Font::IconSmall, p.muted.alpha(v));
                }
                self.hit(er, Hit::NavToggle(path.clone()));
            }
            let ir = Rect::new(indent + 20.0, rr.y + (rr.h - 18.0) / 2.0, 18.0, 18.0);
            match icon {
                NavIcon::Shell => {
                    let key = IconKey::Own(path.clone(), self.icon_px(18.0));
                    match self.bitmap_for(&key) {
                        Some(b) => self.gfx.bitmap(&b, ir, 1.0),
                        None => {
                            let (f, b) = folder_tint(&label, &p);
                            self.gfx.folder(ir, f, b, Rgba(0.98, 0.97, 0.93, 1.0), 0.0);
                        }
                    }
                }
                NavIcon::File => {
                    // The file type's own icon, from the same cache as the file list.
                    let ext = path.rsplit_once('.').map(|(_, e)| e.to_lowercase()).filter(|e| !e.contains('\\')).unwrap_or_default();
                    let key = if rivet_win::icons::needs_own_icon(&label) { IconKey::Own(path.clone(), self.icon_px(18.0)) } else { IconKey::Ext(ext, self.icon_px(18.0)) };
                    match self.bitmap_for(&key) {
                        Some(b) => self.gfx.bitmap(&b, ir, 1.0),
                        None => self.gfx.glyph(g::DOC, ir, Font::Icon, p.text2),
                    }
                }
                NavIcon::Folder => {
                    let (f, b) = folder_tint(&label, &p);
                    self.gfx.folder(ir, f, b, Rgba(0.98, 0.97, 0.93, 1.0), 0.0);
                }
                other => {
                    let gl = match other {
                        NavIcon::Home => g::HOME,
                        NavIcon::Drive => g::DRIVE,
                        NavIcon::Pc => g::PC,
                        NavIcon::Network => g::NETWORK,
                        NavIcon::Bin => g::BIN,
                        NavIcon::Known(c) => c,
                        NavIcon::Folder => g::FOLDER,
                        NavIcon::File => g::DOC,
                        NavIcon::Shell => g::FOLDER,
                    };
                    self.gfx.glyph(gl, ir, Font::Icon, if is_cur { p.action } else { p.text2 });
                }
            }
            // Pinned rows at the top carry a pin, as in Explorer: click it to unpin.
            let pinned_top = depth == 0 && self.settings.pins.iter().any(|pn| pn.group.is_empty() && pn.path.eq_ignore_ascii_case(&path));
            let text_r = if pinned_top { rr.r() - 34.0 } else { rr.r() - 12.0 };
            self.gfx.text(&label, Rect::new(ir.r() + 8.0, rr.y, text_r - ir.r(), rr.h), if is_cur { Font::UiBold } else { Font::Ui }, p.text, Align::Left);
            if pinned_top {
                let pr = Rect::new(rr.r() - 30.0, rr.y + 2.0, 26.0, rr.h - 4.0);
                let uh = Hit::NavUnpin(path.clone());
                let on = self.hovering(&uh);
                if on {
                    let c = self.hover_col();
                    self.gfx.round(pr, 6.0, c);
                }
                self.gfx.glyph(g::PIN, pr, Font::IconSmall, if on { p.text } else { p.muted.alpha(0.8) });
                self.hit(pr, uh);
            }
            self.gfx.pop_opacity();
            y += row_h;
        }
        self.gfx.unclip();
        self.scrollbar(crate::scrollbars::Area::Nav, Rect::new(r.x, r.y + 2.0, r.w - 2.0, r.h - 4.0), r.h, content_h, true);
        self.sidebar_rect = r;
    }

    // ---------- panes ----------

    fn paint_panes(&mut self, r: Rect) {
        let tab = self.ws.tab().clone();
        let n = tab.panes.len();
        self.pane_rects.clear();
        let pw = r.w / n as f32;
        for i in 0..n {
            let mut pr = Rect::new(r.x + i as f32 * pw, r.y, pw, r.h);
            if n > 1 {
                let hr = Rect::new(pr.x + 6.0, pr.y + 4.0, pr.w - 12.0, 26.0);
                let active = i == tab.active_pane;
                self.gfx.round(hr, 8.0, if active { self.pal.selection } else { self.pal.raised });
                let label = self.label_for(tab.panes[i].path());
                self.gfx.text(&label, hr.inset(10.0, 0.0), if active { Font::UiBold } else { Font::Ui }, self.pal.text, Align::Left);
                self.hit(hr, Hit::PaneHeader(i));
                pr = Rect::new(pr.x, pr.y + 32.0, pr.w, pr.h - 32.0);
                if i > 0 {
                    self.gfx.fill(Rect::new(pr.x - 0.5, r.y, 1.0, r.h), self.pal.border);
                }
            }
            self.pane_rects.push(pr);
            // A newly opened folder fades in.
            let e = self.anim(self.loc_since, 0.16);
            if e < 1.0 {
                self.gfx.push_opacity(0.35 + 0.65 * e);
            }
            self.paint_view(i, pr);
            if e < 1.0 {
                self.gfx.pop_opacity();
            }
        }
    }

    fn paint_view(&mut self, pane: usize, r: Rect) {
        let key = self.key_for_pane(pane);
        let p = self.pal;
        let compact = self.density();
        let Some(v) = self.views.get_mut(&key) else { return };
        if v.dirty || (v.layout_w - r.w).abs() > 0.5 || (v.layout_h - r.h).abs() > 0.5 {
            let (vp, gb) = (v.virtual_page, v.fv.group);
            v.relayout(r.w, r.h, compact, &|i| group_label_for(vp, gb, i));
            v.clamp_scroll(r.w, r.h);
        }
        if self.scroll_to_focus_later == Some(key) {
            self.scroll_to_focus_later = None;
            let v = self.views.get_mut(&key).unwrap();
            if let Some(f) = v.sel.focus {
                v.ensure_visible(f, r.w, r.h);
            }
            if self.pending_rename_now {
                self.pending_rename_now = false;
                self.begin_rename();
            }
        }
        self.hit(r, Hit::Pane(pane));
        let v = self.views.get(&key).unwrap();
        let (loading, error, empty, searching) = (v.loading, v.error.clone(), v.order.is_empty(), v.search.as_ref().map(|s| (s.running, s.folders, s.current.clone())));
        if let Some(e) = error {
            self.paint_message(r, g::WARN, "This location can't be opened", &e, true);
            return;
        }
        if loading && empty {
            self.gfx.text("Working on it…", Rect::new(r.x, r.y + 40.0, r.w, 30.0), Font::Ui, p.muted, Align::Center);
            return;
        }
        let mode = v.fv.mode;
        let (scroll, scroll_x) = (v.scroll, v.scroll_x);
        self.gfx.clip(r);
        if mode == ViewMode::Details {
            self.paint_details(pane, r);
        } else {
            self.paint_grid(pane, r);
        }
        // Group headers
        let headers: Vec<(Rect, String, usize, bool)> = self.views[&key].headers.iter().map(|h| (h.rect, h.label.clone(), h.count, h.collapsed)).collect();
        for (i, (hr, label, count, collapsed)) in headers.iter().enumerate() {
            let rr = Rect::new(r.x + hr.x - scroll_x, r.y + hr.y - scroll, hr.w, GROUP_H);
            if rr.b() < r.y || rr.y > r.b() {
                continue;
            }
            self.gfx.glyph(if *collapsed { g::CHEVRON_R } else { g::CHEVRON_D }, Rect::new(rr.x + 2.0, rr.y, 18.0, rr.h), Font::IconSmall, p.muted);
            let t = format!("{label}  ({count})");
            let tw = self.gfx.measure(&t, Font::UiBold);
            self.gfx.text(&t, Rect::new(rr.x + 24.0, rr.y, tw + 8.0, rr.h), Font::UiBold, p.text, Align::Left);
            self.gfx.fill(Rect::new(rr.x + 36.0 + tw, rr.y + rr.h / 2.0, (rr.w - tw - 44.0).max(0.0), 1.0), p.border);
            self.hit(rr, Hit::Group(pane, i));
        }
        // Marquee
        if let Some(Press::Marquee { pane: mp, x0, y0, moved: true, .. }) = &self.press {
            if *mp == pane {
                let (x1, y1) = self.mouse;
                let sx = r.x + x0 - scroll_x;
                let sy = r.y + y0 - scroll;
                let mr = Rect::new(sx.min(x1), sy.min(y1), (x1 - sx).abs(), (y1 - sy).abs());
                self.gfx.fill(mr, p.action.alpha(0.14));
                self.gfx.stroke(mr, p.action.alpha(0.8), 1.0);
            }
        }
        // Scrollbar
        let v = &self.views[&key];
        let (ch, cw, horizontal) = (v.content_h, v.content_w, v.horizontal);
        if !horizontal && ch > r.h + 1.0 {
            let track = Rect::new(r.r() - 10.0, r.y + 2.0, 8.0, r.h - 4.0);
            let th = (r.h / ch * track.h).max(28.0);
            let ty = track.y + (scroll / (ch - r.h)) * (track.h - th);
            let hov = self.hovering(&Hit::VScroll(pane)) || matches!(self.press, Some(Press::Scroll { .. }));
            self.gfx.round(Rect::new(track.x + if hov { 0.0 } else { 3.0 }, ty, if hov { 8.0 } else { 4.0 }, th), 4.0, p.muted.alpha(if hov { 0.8 } else { 0.5 }));
            self.hit(track, Hit::VScroll(pane));
        }
        self.gfx.unclip();
        if cw > r.w + 1.0 {
            // Wide Details columns or a horizontal layout: a draggable bar along the bottom.
            let _ = scroll_x;
            self.scrollbar(crate::scrollbars::Area::PaneX(pane), Rect::new(r.x + 2.0, r.y, r.w - 14.0, r.h - 1.0), r.w, cw, false);
        }
        if empty && !loading {
            let msg = match &searching {
                Some((true, f, _)) => format!("Searching… {f} folders"),
                Some((false, _, _)) => "No items match your search.".into(),
                None => "This folder is empty.".into(),
            };
            self.gfx.text(&msg, Rect::new(r.x, r.y + if mode == ViewMode::Details { HEADER_H + 30.0 } else { 40.0 }, r.w, 30.0), Font::Ui, p.muted, Align::Center);
        }
    }

    fn paint_message(&mut self, r: Rect, glyph: u32, title: &str, body: &str, actions: bool) {
        let p = self.pal;
        let cy = r.y + r.h * 0.3;
        self.gfx.glyph(glyph, Rect::new(r.x, cy, r.w, 40.0), Font::IconLarge, p.warn);
        self.gfx.text(title, Rect::new(r.x + 20.0, cy + 46.0, r.w - 40.0, 28.0), Font::Title, p.text, Align::Center);
        self.gfx.text(body, Rect::new(r.x + 20.0, cy + 76.0, r.w - 40.0, 24.0), Font::Ui, p.text2, Align::Center);
        if actions {
            let b1 = Rect::new(r.x + r.w / 2.0 - 190.0, cy + 116.0, 120.0, 34.0);
            self.gfx.round(b1, 8.0, p.action);
            self.gfx.text("Try again", b1, Font::UiBold, p.on_action, Align::Center);
            self.hit(b1, Hit::Retry);
            let b2 = Rect::new(b1.r() + 10.0, b1.y, 250.0, 34.0);
            self.gfx.round(b2, 8.0, p.raised);
            self.gfx.text("Open in File Explorer", b2, Font::Ui, p.text, Align::Center);
            self.hit(b2, Hit::OpenInExplorer);
        }
    }

    fn row_state(&self, key: (u64, usize), pos: usize, path: &str) -> (bool, bool, bool, bool) {
        let v = &self.views[&key];
        let selected = v.sel.is_selected(pos);
        let focused = v.sel.focus == Some(pos) && key == self.key() && !self.focus_nav;
        let cut = !self.cut.is_empty() && self.cut.contains(&path.to_lowercase());
        let drop = self.drop_hover.as_ref().map(|d| d.eq_ignore_ascii_case(path)).unwrap_or(false);
        (selected, focused, cut, drop)
    }

    fn paint_details(&mut self, pane: usize, r: Rect) {
        let key = self.key_for_pane(pane);
        let p = self.pal;
        let show_ext = self.settings.show_extensions;
        let checkboxes = self.settings.show_checkboxes;
        let (cols, sort, scroll, scroll_x, range, renaming) = {
            let v = &self.views[&key];
            let vp = Rect::new(v.scroll_x, v.scroll, r.w, r.h);
            (v.visible_columns(), v.fv.sort, v.scroll, v.scroll_x, v.visible_range(vp), self.rename_target.clone())
        };
        let x0 = r.x + crate::view::PAD - scroll_x;
        let recycled = self.views[&key].items.first().map(|i| i.origin.is_some()).unwrap_or(false);
        // Rows
        for pos in range {
            let (it, rr0) = {
                let v = &self.views[&key];
                (v.items[v.order[pos]].clone(), v.positions[pos])
            };
            if rr0.h <= 0.0 {
                continue;
            }
            let rr = Rect::new(r.x + rr0.x - scroll_x, r.y + rr0.y - scroll, rr0.w, rr0.h);
            if rr.b() < r.y + HEADER_H {
                continue;
            }
            let (sel, foc, cut, drop) = self.row_state(key, pos, &it.path);
            let hov = matches!(self.hover, Some(Hit::Pane(pp)) if pp == pane) && rr.contains(self.mouse.0, self.mouse.1);
            let bg = Rect::new(rr.x, rr.y + 1.0, rr.w, rr.h - 2.0);
            let sv = self.tween(&format!("sel:{}", it.path), if sel { 1.0 } else { 0.0 }, 0.12);
            if drop {
                self.gfx.round(bg, 6.0, p.action.alpha(0.25));
            } else if sv > 0.001 {
                if hov && sv < 1.0 {
                    self.gfx.round(bg, 6.0, p.hover);
                }
                self.gfx.round(bg, 6.0, p.selection.alpha(p.selection.3 * sv));
            } else if hov {
                self.gfx.round(bg, 6.0, p.hover);
            }
            if foc {
                self.gfx.round_stroke(bg, 6.0, p.focus_ring.alpha(0.7), 1.0);
            }
            let alpha = if cut || it.is_hidden() { 0.5 } else { 1.0 };
            let mut cx = x0;
            for (ci, (c, w)) in cols.iter().enumerate() {
                let cell = Rect::new(cx, rr.y, *w, rr.h);
                if *c == Column::Name {
                    let mut ix = cell.x + 8.0;
                    if checkboxes || (sel && self.settings.show_checkboxes) {
                        let cb = Rect::new(ix, rr.y + (rr.h - 16.0) / 2.0, 16.0, 16.0);
                        self.paint_checkbox(cb, sel);
                        self.hit(cb, Hit::Checkbox(pane, pos));
                        ix += 24.0;
                    }
                    let icon = Rect::new(ix, rr.y + (rr.h - 18.0) / 2.0, 18.0, 18.0);
                    self.draw_icon(&it, icon, false, hov);
                    if renaming.as_deref() != Some(it.path.as_str()) {
                        let name = display_name(&it, show_ext);
                        self.gfx.text(&name, Rect::new(icon.r() + 10.0, rr.y, cell.r() - icon.r() - 18.0, rr.h), Font::Ui, self.name_col(&it, alpha), Align::Left);
                        let nw = self.gfx.measure(&name, Font::Ui);
                        let gm = self.git_mark(&it.path);
                        let lim = if gm.is_some() { cell.r() - 26.0 } else { cell.r() - 8.0 };
                        self.paint_label_marks(&it.path, icon.r() + 18.0 + nw, rr.y + rr.h / 2.0, lim);
                        if let Some(c) = gm {
                            self.paint_git_mark(c, Rect::new(cell.r() - 22.0, rr.y, 16.0, rr.h));
                        }
                    } else {
                        self.rename_rect = Some(Rect::new(icon.r() + 6.0, rr.y + 4.0, (cell.r() - icon.r() - 12.0).max(120.0), rr.h - 8.0));
                    }
                } else {
                    let t = cell_text(&it, *c, show_ext, &self.sizes);
                    let align = if *c == Column::Size { Align::Right } else { Align::Left };
                    self.gfx.text(&t, Rect::new(cell.x + 10.0, rr.y, cell.w - 20.0, rr.h), Font::Ui, p.text2.alpha(alpha), align);
                }
                cx += w;
                let _ = ci;
            }
        }
        // Header (sticky)
        let hr = Rect::new(r.x, r.y, r.w, HEADER_H);
        self.gfx.fill(hr, p.workspace);
        let mut cx = x0;
        for (c, w) in cols.iter() {
            let cell = Rect::new(cx, r.y, *w, HEADER_H);
            let hit = Hit::ColHeader(pane, *c);
            if self.hovering(&hit) {
                self.gfx.round(cell.inset(1.0, 3.0), 6.0, p.hover);
            }
            let active = sort.column == *c;
            let label = match (*c, recycled) {
                (Column::Path, true) => "Original location",
                (Column::Modified, true) => "Date deleted",
                _ => c.label(),
            };
            self.gfx.text(label, Rect::new(cell.x + 10.0, cell.y, cell.w - 30.0, cell.h), if active { Font::SmallBold } else { Font::Small }, if active { p.text } else { p.text2 }, if *c == Column::Size { Align::Right } else { Align::Left });
            if active {
                let gl = if sort.ascending { 0xE70E } else { 0xE70D };
                let ax = if *c == Column::Size { cell.x + 2.0 } else { cell.r() - 22.0 };
                self.gfx.glyph(gl, Rect::new(ax, cell.y, 18.0, cell.h), Font::IconSmall, p.action);
            }
            self.hit(cell, hit);
            self.gfx.fill(Rect::new(cell.r() - 1.0, cell.y + 9.0, 1.0, cell.h - 18.0), p.border);
            let held = matches!(self.press, Some(crate::app::Press::ColResize { pane: pp, col, .. }) if pp == pane && col == *c);
            self.resize_cue(&format!("col:{pane}:{c:?}"), cell.r(), cell.y + 4.0, cell.h - 8.0, true, Hit::ColResize(pane, *c), held);
            cx += w;
        }
        self.gfx.fill(Rect::new(r.x, r.y + HEADER_H - 1.0, r.w, 1.0), p.border.alpha(0.7));
    }

    fn paint_checkbox(&mut self, r: Rect, on: bool) {
        let p = self.pal;
        if on {
            self.gfx.round(r, 4.0, p.action);
            self.gfx.glyph(g::CHECK, r, Font::IconSmall, p.on_action);
        } else {
            self.gfx.round_stroke(r, 4.0, p.muted, 1.2);
        }
    }

    fn paint_grid(&mut self, pane: usize, r: Rect) {
        let key = self.key_for_pane(pane);
        let p = self.pal;
        let show_ext = self.settings.show_extensions;
        let (mode, scroll, scroll_x, range) = {
            let v = &self.views[&key];
            let vp = Rect::new(v.scroll_x, v.scroll, r.w, r.h);
            (v.fv.mode, v.scroll, v.scroll_x, v.visible_range(vp))
        };
        let renaming = self.rename_target.clone();
        for pos in range {
            let (it, rr0) = {
                let v = &self.views[&key];
                (v.items[v.order[pos]].clone(), v.positions[pos])
            };
            if rr0.h <= 0.0 {
                continue;
            }
            let rr = Rect::new(r.x + rr0.x - scroll_x, r.y + rr0.y - scroll, rr0.w, rr0.h);
            let (sel, foc, cut, drop) = self.row_state(key, pos, &it.path);
            let hov = matches!(self.hover, Some(Hit::Pane(pp)) if pp == pane) && rr.contains(self.mouse.0, self.mouse.1);
            let cell = rr.inset(3.0, 3.0);
            let sv = self.tween(&format!("sel:{}", it.path), if sel { 1.0 } else { 0.0 }, 0.12);
            if drop {
                self.gfx.round(cell, 10.0, p.action.alpha(0.25));
            } else if sv > 0.001 {
                if hov && sv < 1.0 {
                    self.gfx.round(cell, 10.0, p.hover);
                }
                self.gfx.round(cell, 10.0, p.selection.alpha(p.selection.3 * sv));
            } else if hov {
                self.gfx.round(cell, 10.0, p.hover);
            }
            if foc {
                self.gfx.round_stroke(cell, 10.0, p.focus_ring.alpha(0.7), 1.0);
            }
            if self.settings.show_checkboxes && (sel || hov) {
                let cb = Rect::new(cell.x + 6.0, cell.y + 6.0, 16.0, 16.0);
                self.paint_checkbox(cb, sel);
                self.hit(cb, Hit::Checkbox(pane, pos));
            }
            let alpha = if cut || it.is_hidden() { 0.5 } else { 1.0 };
            let name = display_name(&it, show_ext);
            let is_renaming = renaming.as_deref() == Some(it.path.as_str());
            match mode {
                ViewMode::List | ViewMode::SmallIcons => {
                    let icon = Rect::new(cell.x + 6.0, cell.y + (cell.h - 18.0) / 2.0, 18.0, 18.0);
                    self.draw_icon(&it, icon, false, hov);
                    let tr = Rect::new(icon.r() + 8.0, cell.y, cell.r() - icon.r() - 12.0, cell.h);
                    if is_renaming {
                        self.rename_rect = Some(Rect::new(tr.x, tr.y + 2.0, tr.w.max(140.0), tr.h - 4.0));
                    } else {
                        self.gfx.text(&name, tr, Font::Ui, self.name_col(&it, alpha), Align::Left);
                    }
                }
                ViewMode::Tiles | ViewMode::Content => {
                    let icon = Rect::new(cell.x + 10.0, cell.y + (cell.h - 48.0) / 2.0, 48.0, 48.0);
                    self.draw_icon(&it, icon, true, hov);
                    let tx = icon.r() + 12.0;
                    let tw = cell.r() - tx - 10.0;
                    if is_renaming {
                        self.rename_rect = Some(Rect::new(tx, cell.y + 8.0, tw.max(140.0), 26.0));
                    } else {
                        self.gfx.text(&name, Rect::new(tx, cell.y + 8.0, tw, 22.0), Font::UiBold, self.name_col(&it, alpha), Align::Left);
                    }
                    if let (ItemKind::Drive, Some((free, total))) = (it.kind, it.capacity) {
                        let bar = Rect::new(tx, cell.y + 34.0, tw.min(220.0), 7.0);
                        self.gfx.round(bar, 3.5, p.raised.mix(p.border, 0.5));
                        let used = if total > 0 { 1.0 - free as f32 / total as f32 } else { 0.0 };
                        self.gfx.round(Rect::new(bar.x, bar.y, (bar.w * used).max(4.0), bar.h), 3.5, if used > 0.9 { p.danger } else { p.action });
                        self.gfx.text(&format!("{} free of {}", format::size_short(free), format::size_short(total)), Rect::new(tx, cell.y + 44.0, tw, 20.0), Font::Small, p.muted, Align::Left);
                    } else {
                        let line2 = it.origin.clone().or_else(|| it.type_name.clone()).unwrap_or_default();
                        let line3 = match it.size {
                            Some(s) if !it.is_container() => format::size_short(s),
                            _ => rivet_win::dates::short(it.modified),
                        };
                        if mode == ViewMode::Content {
                            self.gfx.text(&line2, Rect::new(tx, cell.y + 32.0, tw * 0.6, 20.0), Font::Small, p.muted, Align::Left);
                            self.gfx.text(&format!("{}   {}", rivet_win::dates::short(it.modified), line3), Rect::new(tx, cell.y + 8.0, tw, 22.0), Font::Small, p.muted, Align::Right);
                        } else {
                            self.gfx.text(&line2, Rect::new(tx, cell.y + 30.0, tw, 18.0), Font::Small, p.muted, Align::Left);
                            self.gfx.text(&line3, Rect::new(tx, cell.y + 48.0, tw, 18.0), Font::Small, p.muted, Align::Left);
                        }
                    }
                }
                _ => {
                    let is = mode.icon_size().min(cell.w - 16.0);
                    let icon = Rect::new(cell.x + (cell.w - is) / 2.0, cell.y + 8.0, is, is);
                    self.draw_icon(&it, icon, true, hov);
                    let tr = Rect::new(cell.x + 4.0, icon.b() + 6.0, cell.w - 8.0, (cell.b() - icon.b() - 8.0).max(18.0));
                    if is_renaming {
                        self.rename_rect = Some(Rect::new(tr.x, tr.y, tr.w, 26.0));
                    } else {
                        self.gfx.text(&name, tr, Font::UiWrap, self.name_col(&it, alpha), Align::Center);
                    }
                }
            }
        }
    }

    // ---------- status bar ----------

    fn paint_status(&mut self, r: Rect) {
        let p = self.pal;
        self.gfx.fill(r, p.workspace);
        let Some(v) = self.view() else { return };
        let n = v.order.len();
        let sel = v.sel.count();
        // Separate segments, laid out one after another, so each keeps its own reading order.
        let mut parts = vec![format::items(n)];
        if sel > 0 {
            let items = v.selected_items();
            let files: Vec<&&Item> = items.iter().filter(|i| !i.is_container()).collect();
            let bytes: u64 = files.iter().filter_map(|i| i.size).sum();
            parts.push(format!("{} selected", format::items(sel)));
            if !files.is_empty() {
                parts.push(format::size_short(bytes));
            }
        }
        if let Some(s) = &v.search {
            if s.running {
                parts.push(format!("Searching {} folders…", s.folders));
            }
        }
        let busy = self.jobs.iter().filter(|j| j.finished.is_none()).count();
        if busy > 0 {
            parts.push(format!("{} running", if busy == 1 { "1 job".to_string() } else { format!("{busy} jobs") }));
        }
        if let Some((_, g)) = &self.git {
            let mut t = format!("Git: {}", g.branch);
            if g.ahead > 0 {
                t.push_str(&format!(" \u{2191}{}", g.ahead));
            }
            if g.behind > 0 {
                t.push_str(&format!(" \u{2193}{}", g.behind));
            }
            if g.changed() > 0 {
                t.push_str(&format!(" \u{00B7} {} changed", g.changed()));
            }
            parts.push(t);
        }
        let mode = v.fv.mode;
        let mut x = r.x + 14.0;
        for t in parts {
            let w = self.gfx.measure(&t, Font::Small) + 2.0;
            if x + w > r.r() - 146.0 {
                break;
            }
            self.gfx.text(&t, Rect::new(x, r.y, w, r.h), Font::Small, p.text2, Align::Left);
            x += w + 22.0;
        }
        {
            let br = Rect::new(r.r() - 106.0, r.y + 2.0, 28.0, r.h - 4.0);
            if self.term_open {
                self.gfx.round(br, 6.0, p.selection);
            } else if self.hovering(&Hit::TermToggle) {
                self.gfx.round(br, 6.0, p.hover);
            }
            self.gfx.glyph(0xE756, br, Font::IconSmall, p.text);
            self.hit(br, Hit::TermToggle);
        }
        for (i, (m, gl)) in [(ViewMode::Details, g::LIST), (ViewMode::LargeIcons, g::TILES)].iter().enumerate() {
            let br = Rect::new(r.r() - 70.0 + i as f32 * 32.0, r.y + 2.0, 28.0, r.h - 4.0);
            if mode == *m {
                self.gfx.round(br, 6.0, p.selection);
            } else if self.hovering(&Hit::StatusView(*m)) {
                self.gfx.round(br, 6.0, p.hover);
            }
            self.gfx.glyph(*gl, br, Font::IconSmall, p.text);
            self.hit(br, Hit::StatusView(*m));
        }
    }

    // ---------- inspector ----------

    fn paint_inspector(&mut self, r: Rect) {
        let p = self.pal;
        self.gfx.fill(r, p.sidebar);
        let inner = r.inset(16.0, 14.0);
        let Some(v) = self.view() else { return };
        let sel: Vec<Item> = v.selected_items().into_iter().cloned().collect();
        let folder_label = self.label_for(&v.path);
        let count = v.order.len();
        let preview_mode = self.settings.show_preview;
        let mut y = inner.y;
        if sel.len() == 1 {
            let it = sel[0].clone();
            let big = Rect::new(inner.x + (inner.w - 160.0).max(0.0) / 2.0, y, inner.w.min(160.0), 160.0);
            let big = if preview_mode && category(&it) == Category::Image { Rect::new(inner.x, y, inner.w, inner.w.min(320.0)) } else { big };
            self.gfx.round(Rect::new(inner.x, y, inner.w, big.h), 14.0, p.panel);
            self.draw_icon(&it, big.inset(14.0, 14.0), true, false);
            y += big.h + 14.0;
            self.gfx.text(&it.name, Rect::new(inner.x, y, inner.w, 26.0), Font::Title, p.text, Align::Left);
            y += 26.0;
            self.gfx.text(&it.type_name.clone().unwrap_or_default(), Rect::new(inner.x, y, inner.w, 20.0), Font::Small, p.muted, Align::Left);
            y += 30.0;
            let used = self.paint_label_details(&it.path, Rect::new(inner.x, y, inner.w, 200.0));
            y += used;
            let handled = preview_mode && !it.is_container() && self.overlay.is_none() && self.inspector.preview.is_none() && category(&it) != Category::Image && crate::preview::has_handler(&it.path);
            if handled {
                let box_r = Rect::new(inner.x, y, inner.w, (inner.b() - y).max(0.0));
                self.gfx.round(box_r, 10.0, p.panel);
                match &self.handler_error {
                    _ if crate::explorer::blocked_cached(&it.path) => {
                        self.gfx.text(crate::explorer::BLOCKED_PREVIEW, box_r.inset(12.0, 12.0), Font::UiWrap, p.muted, Align::Left);
                    }
                    Some((ep, msg)) if *ep == it.path => {
                        let msg = msg.clone();
                        self.gfx.text(&msg, box_r.inset(12.0, 12.0), Font::UiWrap, p.muted, Align::Left);
                    }
                    _ => self.handler_target = Some((it.path.clone(), box_r.inset(4.0, 4.0))),
                }
                return;
            }
            if preview_mode && self.inspector.preview_path == it.path {
                if let Some(text) = self.inspector.preview.clone() {
                    let box_r = Rect::new(inner.x, y, inner.w, (inner.b() - y).max(0.0));
                    self.gfx.round(box_r, 10.0, p.panel);
                    let mut ly = box_r.y + 8.0;
                    for line in text.lines().take(((box_r.h - 16.0) / 17.0).max(0.0) as usize) {
                        self.gfx.text(&line.replace('\t', "    "), Rect::new(box_r.x + 10.0, ly, box_r.w - 20.0, 17.0), Font::Mono, p.text2, Align::Left);
                        ly += 17.0;
                    }
                    return;
                }
            }
            let mut rows: Vec<(&str, String)> = Vec::new();
            if let (ItemKind::Drive, Some((free, total))) = (it.kind, it.capacity) {
                rows.push(("Used space", format::size_long(total - free)));
                rows.push(("Free space", format::size_long(free)));
                rows.push(("Capacity", format::size_long(total)));
            } else if it.is_container() {
                match self.inspector.size {
                    Some((b, f, d)) if self.inspector.path == it.path => {
                        rows.push(("Size", format::size_long(b)));
                        rows.push(("Contains", format!("{} files, {} folders", format::group_digits(f), format::group_digits(d))));
                    }
                    _ => rows.push(("Size", "Calculating…".into())),
                }
            } else if let Some(s) = it.size {
                rows.push(("Size", format::size_long(s)));
            }
            if it.modified != 0 {
                rows.push(("Modified", rivet_win::dates::long(it.modified)));
            }
            if it.created != 0 {
                rows.push(("Created", rivet_win::dates::long(it.created)));
            }
            if it.accessed != 0 {
                rows.push(("Accessed", rivet_win::dates::long(it.accessed)));
            }
            let attrs = format::attributes(it.attributes);
            if !attrs.is_empty() {
                rows.push(("Attributes", attrs));
            }
            if it.is_online_only() {
                rows.push(("Availability", "Available when online".into()));
            }
            rows.push(("Location", rivet_core::names::parent(&it.path).unwrap_or_default()));
            for (k, val) in rows {
                if y + 40.0 > inner.b() {
                    break;
                }
                self.gfx.text(k, Rect::new(inner.x, y, inner.w, 16.0), Font::Small, p.muted, Align::Left);
                self.gfx.text(&val, Rect::new(inner.x, y + 16.0, inner.w, 20.0), Font::Ui, p.text, Align::Left);
                y += 44.0;
            }
        } else if sel.len() > 1 {
            self.gfx.text(&format!("{} items selected", sel.len()), Rect::new(inner.x, y, inner.w, 30.0), Font::Title, p.text, Align::Left);
            y += 34.0;
            let bytes: u64 = sel.iter().filter(|i| !i.is_container()).filter_map(|i| i.size).sum();
            let folders = sel.iter().filter(|i| i.is_container()).count();
            self.gfx.text(&format!("{} in files", format::size_long(bytes)), Rect::new(inner.x, y, inner.w, 20.0), Font::Ui, p.text2, Align::Left);
            y += 22.0;
            if folders > 0 {
                self.gfx.text(&format!("{folders} folder(s) not counted"), Rect::new(inner.x, y, inner.w, 20.0), Font::Small, p.muted, Align::Left);
            }
        } else {
            self.gfx.text(&folder_label, Rect::new(inner.x, y, inner.w, 30.0), Font::Title, p.text, Align::Left);
            y += 30.0;
            self.gfx.text(&format::items(count), Rect::new(inner.x, y, inner.w, 20.0), Font::Ui, p.text2, Align::Left);
            y += 34.0;
            self.gfx.text("Select a file to see its details.", Rect::new(inner.x, y, inner.w, 20.0), Font::Small, p.muted, Align::Left);
        }
    }

    // ---------- jobs, toast, overlay ----------

    fn paint_jobs(&mut self) {
        let p = self.pal;
        let w = 380.0;
        let n = self.jobs.len().max(1);
        let h = (60.0 + n as f32 * 64.0).min(self.h - 120.0);
        let r = Rect::new(self.w - w - 150.0, TITLE_H + 2.0, w, h);
        self.gfx.round(Rect::new(r.x + 2.0, r.y + 4.0, r.w, r.h), 14.0, Rgba(0.0, 0.0, 0.0, 0.25));
        self.gfx.round(r, 14.0, p.panel);
        self.gfx.round_stroke(r, 14.0, p.border, 1.0);
        self.hit(r, Hit::Overlay);
        self.gfx.text("Transfers and jobs", Rect::new(r.x + 16.0, r.y + 10.0, 200.0, 26.0), Font::Title, p.text, Align::Left);
        let cr = Rect::new(r.r() - 90.0, r.y + 10.0, 76.0, 26.0);
        if self.jobs.iter().any(|j| j.finished.is_some()) {
            if self.hovering(&Hit::JobsClear) {
                self.gfx.round(cr, 6.0, p.hover);
            }
            self.gfx.text("Clear", cr, Font::Small, p.text2, Align::Center);
            self.hit(cr, Hit::JobsClear);
        }
        if self.jobs.is_empty() {
            self.gfx.text("No transfers yet. Copies, moves, deletes and archives appear here.", Rect::new(r.x + 16.0, r.y + 44.0, r.w - 32.0, 20.0), Font::Small, p.muted, Align::Left);
            return;
        }
        let mut y = r.y + 46.0;
        let jobs: Vec<(u64, String, f32, Option<Result<String, String>>, bool, String)> = self
            .jobs
            .iter()
            .rev()
            .map(|j| {
                let t = j.progress.total.load(std::sync::atomic::Ordering::Relaxed);
                let d = j.progress.done.load(std::sync::atomic::Ordering::Relaxed);
                let frac = if t > 0 { d as f32 / t as f32 } else { 0.0 };
                let cur = j.progress.current.lock().map(|c| c.clone()).unwrap_or_default();
                (j.id, j.label.clone(), frac, j.finished.clone(), j.progress.paused.load(std::sync::atomic::Ordering::Relaxed), cur)
            })
            .collect();
        for (id, label, frac, fin, paused, cur) in jobs {
            if y + 60.0 > r.b() {
                break;
            }
            self.gfx.text(&label, Rect::new(r.x + 16.0, y, r.w - 100.0, 20.0), Font::Ui, p.text, Align::Left);
            let status = match &fin {
                None if paused => "Paused".to_string(),
                None => format!("{}%  {}", (frac * 100.0) as u32, rivet_core::names::leaf(&cur)),
                Some(Ok(m)) => m.clone(),
                Some(Err(e)) => e.clone(),
            };
            let col = match &fin {
                Some(Err(_)) => p.danger,
                _ => p.muted,
            };
            self.gfx.text(&status, Rect::new(r.x + 16.0, y + 38.0, r.w - 32.0, 18.0), Font::Small, col, Align::Left);
            let bar = Rect::new(r.x + 16.0, y + 26.0, r.w - 100.0, 6.0);
            self.gfx.round(bar, 3.0, p.raised);
            let f = if fin.is_some() { 1.0 } else { frac };
            self.gfx.round(Rect::new(bar.x, bar.y, (bar.w * f).max(6.0), bar.h), 3.0, if matches!(fin, Some(Err(_))) { p.danger } else { p.action });
            if fin.is_none() {
                self.button(Rect::new(r.r() - 78.0, y + 10.0, 30.0, 30.0), if paused { g::PLAY } else { g::PAUSE }, Hit::JobPause(id), true);
                self.button(Rect::new(r.r() - 44.0, y + 10.0, 30.0, 30.0), g::CLOSE, Hit::JobCancel(id), true);
            }
            y += 64.0;
        }
    }

    fn paint_toast(&mut self) {
        let Some(t) = &self.toast else { return };
        if std::time::Instant::now() > t.until {
            self.toast = None;
            return;
        }
        let (text, action, error) = (t.text.clone(), t.action.clone(), t.error);
        let left = t.until.saturating_duration_since(std::time::Instant::now()).as_secs_f32();
        let p = self.pal;
        let tw = (self.gfx.measure(&text, Font::Ui) + 60.0 + if action.is_some() { 90.0 } else { 0.0 }).min(self.w - 40.0);
        let shown = self.tween_from(&format!("toast:{text}"), 0.0, 1.0, 0.22);
        let out = if self.settings.reduce_motion { 1.0 } else { (left / motion(0.25)).min(1.0) };
        if out < 1.0 {
            self.animating = true;
        }
        let e = shown * out;
        let r = Rect::new((self.w - tw) / 2.0, self.h - 80.0 + (1.0 - shown) * 24.0, tw, 44.0);
        self.gfx.push_opacity(e);
        self.gfx.round(Rect::new(r.x + 1.0, r.y + 3.0, r.w, r.h), 12.0, Rgba(0.0, 0.0, 0.0, 0.3));
        self.gfx.round(r, 12.0, if p.dark { p.raised } else { crate::theme::hex(0x252B21) });
        let fg = if p.dark { p.text } else { crate::theme::hex(0xF2F3ED) };
        self.gfx.glyph(if error { g::WARN } else { g::INFO }, Rect::new(r.x + 10.0, r.y, 24.0, r.h), Font::Icon, if error { p.danger } else { p.action });
        self.gfx.text(&text, Rect::new(r.x + 40.0, r.y, r.w - 50.0 - if action.is_some() { 90.0 } else { 0.0 }, r.h), Font::Ui, fg, Align::Left);
        if let Some((label, _)) = action {
            let ar = Rect::new(r.r() - 90.0, r.y + 7.0, 80.0, 30.0);
            self.gfx.round(ar, 8.0, p.action);
            self.gfx.text(&label, ar, Font::UiBold, p.on_action, Align::Center);
            self.hit(ar, Hit::ToastAction);
        }
        self.hit(r, Hit::ToastClose);
        self.gfx.pop_opacity();
    }

    /// Quick Look: a large preview of the focused item over the window. Images draw from a big
    /// thumbnail, text files as text, everything else through its Windows preview handler.
    fn paint_quicklook(&mut self) {
        let p = self.pal;
        self.gfx.fill(Rect::new(0.0, 0.0, self.w, self.h), Rgba(0.0, 0.0, 0.0, 0.55));
        self.hit(Rect::new(0.0, 0.0, self.w, self.h), Hit::OverlayClose);
        let Some(it) = self.view().and_then(|v| v.focused().cloned()) else { return };
        let r = Rect::new(self.w * 0.06, self.h * 0.06, self.w * 0.88, self.h * 0.88);
        self.gfx.round(r, 18.0, p.panel);
        self.gfx.round_stroke(r, 18.0, p.border, 1.0);
        self.hit(r, Hit::Overlay);
        let head = Rect::new(r.x + 22.0, r.y + 12.0, r.w - 90.0, 28.0);
        self.gfx.text(&it.name, head, Font::Title, p.text, Align::Left);
        let mut meta = it.type_name.clone().unwrap_or_default();
        if let Some(s) = it.size.filter(|_| !it.is_container()) {
            meta.push_str(&format!("  ·  {}", format::size_short(s)));
        }
        if it.modified != 0 {
            meta.push_str(&format!("  ·  {}", rivet_win::dates::long(it.modified)));
        }
        self.gfx.text(&meta, Rect::new(r.x + 22.0, r.y + 40.0, r.w - 44.0, 18.0), Font::Small, p.muted, Align::Left);
        self.button(Rect::new(r.r() - 48.0, r.y + 12.0, 32.0, 32.0), g::CLOSE, Hit::OverlayClose, true);
        self.gfx.text("Space or Esc to close  ·  arrow keys for the next item  ·  Enter to open", Rect::new(r.x + 22.0, r.b() - 30.0, r.w - 44.0, 20.0), Font::Small, p.muted, Align::Left);
        let body = Rect::new(r.x + 16.0, r.y + 68.0, r.w - 32.0, r.h - 104.0);
        self.gfx.round(body, 12.0, p.workspace);
        if it.is_container() || category(&it) == Category::Image {
            let key = if it.is_container() { self.icon_key(&it, 256.0, true) } else { IconKey::Thumb(it.path.clone(), 1024) };
            let bmp = self.bitmap_for(&key).or_else(|| {
                let k2 = self.icon_key(&it, 256.0, true);
                self.bitmap_for(&k2)
            });
            match bmp {
                Some(b) => {
                    let sz = unsafe { b.GetSize() };
                    let k = (body.w / sz.width.max(1.0)).min(body.h / sz.height.max(1.0)).min(if it.is_container() { 1.0 } else { 4.0 });
                    let (w, h) = (sz.width * k, sz.height * k);
                    self.gfx.bitmap(&b, Rect::new(body.x + (body.w - w) / 2.0, body.y + (body.h - h) / 2.0, w, h), 1.0);
                }
                None => self.gfx.text("Loading…", body, Font::Ui, p.muted, Align::Center),
            }
            return;
        }
        match self.quick_text.clone() {
            Some((path, Some(text))) if path == it.path => {
                let mut ly = body.y + 12.0;
                for line in text.lines().take(((body.h - 24.0) / 18.0).max(0.0) as usize) {
                    self.gfx.text(&line.replace('\t', "    "), Rect::new(body.x + 14.0, ly, body.w - 28.0, 18.0), Font::Mono, p.text2, Align::Left);
                    ly += 18.0;
                }
                return;
            }
            Some((path, None)) if path == it.path => {}
            _ => {
                if self.quick_text.as_ref().map(|q| q.0 != it.path).unwrap_or(true) {
                    self.quick_text = Some((it.path.clone(), None));
                    if it.size.unwrap_or(0) < 64 << 20 {
                        let path = it.path.clone();
                        crate::worker::spawn("rivet-quicklook", move || {
                            let text = crate::worker::read_preview(&path);
                            crate::worker::post(crate::worker::Msg::Preview { path, text });
                        });
                    }
                }
            }
        }
        if crate::preview::has_handler(&it.path) {
            match &self.handler_error {
                _ if crate::explorer::blocked_cached(&it.path) => {
                    self.gfx.text(crate::explorer::BLOCKED_PREVIEW, body.inset(40.0, 0.0), Font::UiWrap, p.muted, Align::Center);
                }
                Some((ep, msg)) if *ep == it.path => {
                    let msg = msg.clone();
                    self.gfx.text(&msg, body, Font::Ui, p.muted, Align::Center);
                }
                _ => self.handler_target = Some((it.path.clone(), body.inset(6.0, 6.0))),
            }
        } else {
            let big = Rect::new(body.x + (body.w - 160.0) / 2.0, body.y + body.h / 2.0 - 110.0, 160.0, 160.0);
            self.draw_icon(&it, big, true, false);
            self.gfx.text("No preview for this type of file", Rect::new(body.x, big.b() + 16.0, body.w, 24.0), Font::Ui, p.muted, Align::Center);
        }
    }

    fn paint_overlay(&mut self) {
        match self.overlay.as_ref().map(|o| &o.kind) {
            Some(OverlayKind::QuickLook) => return self.paint_quicklook(),
            Some(OverlayKind::Storage) => return self.paint_storage(),
            Some(OverlayKind::Duplicates) => return self.paint_duplicates(),
            Some(OverlayKind::Compare) => return self.paint_compare(),
            _ => {}
        }
        let e = self.anim(self.overlay_since, 0.16);
        self.gfx.fill(Rect::new(0.0, 0.0, self.w, self.h), Rgba(0.0, 0.0, 0.0, 0.45 * e));
        self.hit(Rect::new(0.0, 0.0, self.w, self.h), Hit::OverlayClose);
        self.gfx.push_opacity(e);
        self.paint_overlay_body();
        self.gfx.pop_opacity();
    }

    fn paint_overlay_body(&mut self) {
        let p = self.pal;
        let o = self.overlay.as_ref().unwrap();
        let (title, hint) = match &o.kind {
            OverlayKind::Palette => ("Command palette", "Type a command, a setting or a path"),
            OverlayKind::Help => ("Keyboard shortcuts", "Explorer's shortcuts work in Rivet"),
            OverlayKind::SelectPattern => ("Select by pattern", "Wildcards: *.jpg; IMG_??.png  (separate with ;)"),
            OverlayKind::BatchRename => ("Batch rename", "Template: Holiday ### or * edited, or find => replace"),
            OverlayKind::About => ("About Rivet", ""),
            OverlayKind::EditTags => ("Edit tags", "Separate tags with commas, then press Enter"),
            OverlayKind::EditNote => ("Edit note", "A short note kept with the item; Enter saves"),
            OverlayKind::Download => ("Download from URL", "Saves into this folder (or Downloads); progress shows in Transfers"),
            OverlayKind::MapDrive => ("Map network drive", "A folder on another computer gets a drive letter. Windows asks for a password if the share needs one."),
            OverlayKind::DriveLabel => ("Rename drive", "Enter saves the new name"),
            OverlayKind::AddPin => ("Add to the navigation pane", "Type or paste the path of a file or folder, then press Enter. Right-click an item > Pin / Add to navigation pane also adds it."),
            OverlayKind::GroupName => ("Navigation pane group", "A name for the group; Enter saves. Right-click the group to add files and folders."),
            OverlayKind::Connect => ("Add a network location", "\\\\server\\share, smb://server/share or a WebDAV https:// address"),
            OverlayKind::AddRule => ("Add an automation rule", "For example: *.pdf in Downloads -> move to D:\\Docs\\PDF   (also: copy to, tag, color)"),
            OverlayKind::Compare => ("Compare", ""),
            OverlayKind::QuickLook | OverlayKind::Storage | OverlayKind::Duplicates => ("", ""),
        };
        let has_field = matches!(o.kind, OverlayKind::Palette | OverlayKind::SelectPattern | OverlayKind::BatchRename | OverlayKind::EditTags | OverlayKind::EditNote | OverlayKind::AddRule | OverlayKind::Download | OverlayKind::Connect | OverlayKind::MapDrive | OverlayKind::DriveLabel | OverlayKind::AddPin | OverlayKind::GroupName);
        // Field-only prompts are short cards, not full lists.
        let prompt = matches!(o.kind, OverlayKind::EditTags | OverlayKind::EditNote | OverlayKind::AddRule | OverlayKind::Download | OverlayKind::Connect | OverlayKind::MapDrive | OverlayKind::DriveLabel | OverlayKind::AddPin | OverlayKind::GroupName);
        let w = 640.0f32.min(self.w - 40.0);
        let h = if prompt { (148.0 + o.items.len().min(6) as f32 * 34.0).min(self.h - 140.0) } else { (self.h - 140.0).min(560.0) };
        let r = Rect::new((self.w - w) / 2.0, 90.0, w, h);
        self.gfx.round(Rect::new(r.x + 2.0, r.y + 6.0, r.w, r.h), 18.0, Rgba(0.0, 0.0, 0.0, 0.35));
        self.gfx.round(r, 18.0, p.panel);
        self.gfx.round_stroke(r, 18.0, p.border, 1.0);
        self.hit(r, Hit::Overlay);
        self.gfx.text(title, Rect::new(r.x + 22.0, r.y + 14.0, r.w - 80.0, 28.0), Font::Title, p.text, Align::Left);
        self.gfx.text(hint, Rect::new(r.x + 22.0, r.y + 40.0, r.w - 44.0, 20.0), Font::Small, p.muted, Align::Left);
        let close = Rect::new(r.r() - 46.0, r.y + 14.0, 30.0, 30.0);
        self.button(close, g::CLOSE, Hit::OverlayClose, true);
        let mut y = r.y + 70.0;
        if has_field {
            let fr = Rect::new(r.x + 18.0, y, r.w - 36.0, 38.0);
            self.gfx.round(fr, 10.0, p.raised);
            self.gfx.round_stroke(fr, 10.0, p.focus_ring, 1.5);
            self.field_rect = Some(Rect::new(fr.x + 10.0, fr.y + 9.0, fr.w - 20.0, fr.h - 18.0));
            y += 50.0;
        } else {
            self.field_rect = None;
        }
        let o = self.overlay.as_ref().unwrap();
        let list = Rect::new(r.x + 10.0, y, r.w - 20.0, r.b() - y - 12.0);
        match &o.kind {
            OverlayKind::BatchRename => {
                let q = o.query.clone();
                let rows = self.batch_preview(&q);
                let mut yy = list.y;
                self.gfx.text(&format!("{}. Press Enter to rename.", rivet_core::format::items(rows.len())), Rect::new(list.x + 10.0, yy, list.w, 20.0), Font::Small, p.muted, Align::Left);
                yy += 26.0;
                for (path, new) in rows {
                    if yy + 26.0 > list.b() {
                        break;
                    }
                    let old = rivet_core::names::leaf(&path).to_string();
                    let ok = rivet_core::names::validate(&new).is_ok();
                    self.gfx.text(&old, Rect::new(list.x + 10.0, yy, list.w / 2.0 - 20.0, 24.0), Font::Ui, p.text2, Align::Left);
                    self.gfx.glyph(g::CHEVRON_R, Rect::new(list.x + list.w / 2.0 - 10.0, yy, 20.0, 24.0), Font::IconSmall, p.muted);
                    self.gfx.text(&new, Rect::new(list.x + list.w / 2.0 + 14.0, yy, list.w / 2.0 - 24.0, 24.0), Font::Ui, if ok { p.text } else { p.danger }, Align::Left);
                    yy += 26.0;
                }
            }
            OverlayKind::About => {
                let lines = [
                    format!("Rivet {}", crate::updater::VERSION),
                    "A fast, native file manager for Windows.".into(),
                    "Win32 + Direct2D. Offline. No telemetry. No AI.".into(),
                    format!("Updates: {}", self.update.label()),
                    "Source and releases: github.com/jeelnadaa/rivet".into(),
                ];
                for (i, l) in lines.iter().enumerate() {
                    self.gfx.text(l, Rect::new(list.x + 12.0, list.y + i as f32 * 28.0, list.w - 24.0, 26.0), if i == 0 { Font::UiBold } else { Font::Ui }, p.text, Align::Left);
                }
            }
            OverlayKind::SelectPattern => {
                let q = o.query.clone();
                let n = self.view().map(|v| v.order.iter().filter(|&&i| q.split(';').any(|w| !w.trim().is_empty() && rivet_core::names::wildcard(w.trim(), &v.items[i].name))).count()).unwrap_or(0);
                self.gfx.text(&format!("Matches: {}. Enter selects them.", rivet_core::format::items(n)), Rect::new(list.x + 10.0, list.y, list.w, 22.0), Font::Small, p.muted, Align::Left);
            }
            _ => {
                let row_h = 34.0;
                let pill = false;
                let items: Vec<(String, String)> = o.items.iter().map(|i| (i.0.clone(), i.1.clone())).collect();
                let sel = o.sel;
                let visible = (list.h / row_h).floor().max(1.0) as usize;
                let first = sel.saturating_sub(visible - 1).min(items.len().saturating_sub(visible));
                self.gfx.clip(list);
                for (k, (label, right)) in items.iter().enumerate().skip(first).take(visible + 1) {
                    let rr = Rect::new(list.x, list.y + (k - first) as f32 * row_h, list.w, row_h - 2.0);
                    let hit = Hit::OverlayItem(k);
                    if k == sel {
                        self.gfx.round(rr, 8.0, p.selection);
                    } else if self.hovering(&hit) {
                        self.gfx.round(rr, 8.0, p.hover);
                    }
                    self.gfx.text(label, Rect::new(rr.x + 12.0, rr.y, rr.w * 0.62, rr.h), Font::Ui, p.text, Align::Left);
                    if pill && !right.is_empty() {
                        let tw = (self.gfx.measure(right, Font::Small) + 22.0).min(rr.w * 0.36);
                        let pr = Rect::new(rr.r() - tw - 10.0, rr.y + 6.0, tw, rr.h - 12.0);
                        let on = right == "On";
                        self.gfx.round(pr, 10.0, if on { p.action } else { p.raised });
                        self.gfx.text(right, pr, Font::SmallBold, if on { p.on_action } else { p.text2 }, Align::Center);
                    } else {
                        self.gfx.text(right, Rect::new(rr.x + rr.w * 0.62, rr.y, rr.w * 0.38 - 12.0, rr.h), Font::Small, p.muted, Align::Right);
                    }
                    self.hit(rr, hit);
                }
                self.gfx.unclip();
                if items.is_empty() && !prompt {
                    self.gfx.text("No matches", Rect::new(list.x, list.y + 10.0, list.w, 24.0), Font::Ui, p.muted, Align::Center);
                }
            }
        }
    }

    /// Position the native edit controls over the rects painted this frame.
    fn place_edits(&mut self) {
        let s = self.gfx.dpi / 96.0;
        // Native fields sit above the drawing, so they hide while an overlay covers them.
        match self.search_rect {
            Some(r) if self.overlay.is_none() && self.page.is_none() && !self.jobs_open && self.props.is_none() && self.dialogs.is_empty() && !self.popup.as_ref().map(|p| p.rects.iter().any(|m| m.intersects(&r))).unwrap_or(false) => crate::edits::place(self.edits.search, r.x, r.y, r.w, r.h, s),
            _ => crate::edits::hide(self.edits.search),
        }
        match (self.editing, self.address_rect) {
            (Some(EditKind::Address), Some(a)) => {
                crate::edits::place(self.edits.address, a.x + 10.0, a.y + 8.0, a.w - 20.0, a.h - 16.0, s);
                if self.pending_rename_layout {
                    self.pending_rename_layout = false;
                    crate::edits::show_focus(self.edits.address);
                }
            }
            _ => {}
        }
        if let Some(EditKind::Rename { .. }) = self.editing {
            match self.rename_rect.take() {
                Some(r) => {
                    crate::edits::place(self.edits.rename, r.x, r.y, r.w, r.h, s);
                    if self.pending_rename_layout {
                        self.pending_rename_layout = false;
                        crate::edits::show_focus(self.edits.rename);
                    }
                }
                None => crate::edits::hide(self.edits.rename),
            }
        }
        if let (Some(EditKind::Overlay), Some(r)) = (self.editing, self.field_rect) {
            crate::edits::place(self.edits.field, r.x, r.y, r.w, r.h, s);
            if self.pending_rename_layout {
                self.pending_rename_layout = false;
                crate::edits::show_focus(self.edits.field);
            }
        }
    }
}

impl App {
    /// Rivet's own tooltips: the name (and shortcut) of an icon button after a short hover.
    /// While something is dragged over Rivet: where it will land, beside the pointer.
    fn paint_drop_label(&mut self) {
        let Some(f) = self.drop_hover.clone() else { return };
        let p = self.pal;
        let name = if f == RECYCLE_BIN { "Recycle Bin".to_string() } else { self.label_for(&f) };
        let verb = if f == RECYCLE_BIN {
            "Move to"
        } else if matches!(rivet_core::item::extension_of(&f).as_str(), "exe" | "lnk") {
            "Open with"
        } else {
            "Drop in"
        };
        let text = format!("{verb} {name}");
        let w = (self.gfx.measure(&text, Font::Small) + 34.0).min(320.0);
        let (mx, my) = self.mouse;
        let r = Rect::new((mx + 18.0).min(self.w - w - 6.0).round(), (my + 26.0).min(self.h - 32.0).round(), w, 26.0);
        self.gfx.round(Rect::new(r.x + 1.0, r.y + 3.0, r.w, r.h), 8.0, Rgba(0.0, 0.0, 0.0, 0.25));
        self.gfx.round(r, 8.0, p.action);
        self.gfx.glyph(0xE8DE, Rect::new(r.x + 6.0, r.y, 18.0, r.h), Font::IconSmall, p.on_action);
        self.gfx.text(&text, Rect::new(r.x + 26.0, r.y, r.w - 32.0, r.h), Font::Small, p.on_action, Align::Left);
    }

    fn paint_tooltip(&mut self) {
        use rivet_core::commands::{shortcut_text, Cmd};
        let Some(h) = self.hover.clone() else { return };
        if self.press.is_some() || self.popup.is_some() {
            return;
        }
        let cmd: Option<Cmd> = match &h {
            Hit::Cmd(c) => Some(*c),
            Hit::Back => Some(Cmd::Back),
            Hit::Forward => Some(Cmd::Forward),
            Hit::Up => Some(Cmd::Up),
            Hit::Refresh => Some(Cmd::Refresh),
            Hit::NewTab => Some(Cmd::NewTab),
            Hit::OpenSettings => Some(Cmd::Settings),
            Hit::Jobs => Some(Cmd::Jobs),
            Hit::TermToggle => Some(Cmd::ToggleTerminal),
            _ => None,
        };
        // Tabs show their full path; items show Explorer's pop-up description after a pause.
        let mut special: Option<(String, f32)> = None;
        match &h {
            Hit::Tab(i) => {
                if let Some(t) = self.ws.tabs.get(*i) {
                    let p = t.path().to_string();
                    if Self::is_fs_path(&p) {
                        special = Some((p, self.hover_since.elapsed().as_secs_f32()));
                    }
                }
            }
            Hit::Pane(pn) => {
                let (mx, my) = self.mouse;
                let it = self.pane_local(*pn, mx, my).and_then(|(lx, ly)| self.views.get(&self.key_for_pane(*pn)).and_then(|v| v.hit(lx, ly).and_then(|i| v.item_at(i)).cloned()));
                let el = crate::explorer::hover_item(it.as_ref().map(|i| i.path.as_str()).unwrap_or(""));
                if let Some(it) = it.filter(|_| self.rename_target.is_none() && self.editing.is_none()) {
                    const ITEM_DELAY: f32 = 0.9;
                    if el < ITEM_DELAY + 0.12 {
                        self.animating = true;
                    }
                    if el >= ITEM_DELAY {
                        if let Some(t) = self.infotip_for(&it) {
                            special = Some((t, el - ITEM_DELAY + 0.55));
                        }
                    }
                }
                if special.is_none() {
                    return;
                }
            }
            _ => {}
        }
        let wanted = special.is_some()
            || cmd.is_some()
            || matches!(
                h,
                Hit::Min | Hit::Max | Hit::Close | Hit::History | Hit::NewMenu | Hit::SortMenu | Hit::ViewMenu | Hit::MoreMenu | Hit::StatusView(_) | Hit::SidebarToggle | Hit::TermClose | Hit::TermHide | Hit::TermCd | Hit::TabClose(_) | Hit::JobCancel(_) | Hit::JobPause(_) | Hit::OverlayClose | Hit::PropsClose | Hit::ToastClose
            );
        if !wanted {
            return;
        }
        let since = special.as_ref().map(|s| s.1).unwrap_or_else(|| self.hover_since.elapsed().as_secs_f32());
        const DELAY: f32 = 0.55;
        if since < DELAY + 0.12 {
            self.animating = true;
        }
        if since < DELAY {
            return;
        }
        let mut text = match &special {
            Some((t, _)) => t.clone(),
            None => crate::uia::hit_name(self, &h, self.hwnd),
        };
        if let Some(sc) = cmd.and_then(shortcut_text) {
            if !sc.is_empty() {
                text = format!("{text}  \u{00B7}  {sc}");
            }
        }
        if text.is_empty() {
            return;
        }
        let p = self.pal;
        let a = if self.settings.reduce_motion { 1.0 } else { ((since - DELAY) / motion(0.12)).min(1.0) };
        let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
        let w = lines.iter().map(|l| self.gfx.measure(l, Font::Small)).fold(0.0f32, f32::max).min(460.0) + 20.0;
        let hgt = if lines.len() > 1 { lines.len() as f32 * 18.0 + 12.0 } else { 26.0 };
        let (mx, my) = self.mouse;
        let mut x = (mx - w / 2.0).clamp(6.0, (self.w - w - 6.0).max(6.0));
        let mut y = my + 22.0;
        if y + hgt + 2.0 > self.h - 4.0 {
            y = my - hgt - 8.0;
        }
        x = x.round();
        y = y.round();
        let r = Rect::new(x, y, w, hgt);
        self.gfx.push_opacity(a);
        self.gfx.round(Rect::new(r.x + 1.0, r.y + 3.0, r.w, r.h), 7.0, Rgba(0.0, 0.0, 0.0, 0.25));
        self.gfx.round(r, 7.0, p.raised);
        self.gfx.round_stroke(r, 7.0, p.border, 1.0);
        if lines.len() > 1 {
            for (i, l) in lines.iter().enumerate() {
                self.gfx.text(l, Rect::new(r.x + 10.0, r.y + 6.0 + i as f32 * 18.0, r.w - 20.0, 18.0), Font::Small, if i == 0 { p.text } else { p.text2 }, Align::Left);
            }
        } else {
            self.gfx.text(&text, r, Font::Small, p.text, Align::Center);
        }
        self.gfx.pop_opacity();
    }
}

/// Rivet's motion speed: every animation's base duration is scaled by this, so the whole
/// interface moves at one pace (calm, not sluggish).
pub const MOTION: f32 = 1.5;

pub fn motion(secs: f32) -> f32 {
    secs * MOTION
}

/// A value easing (cubic out) from `from` to `to`.
pub struct Tween {
    pub from: f32,
    pub to: f32,
    pub start: std::time::Instant,
    pub secs: f32,
    pub seen: u64,
}

impl Tween {
    pub fn value(&self, now: std::time::Instant) -> f32 {
        let t = (now.saturating_duration_since(self.start).as_secs_f32() / self.secs.max(0.001)).min(1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        self.from + (self.to - self.from) * e
    }
}
