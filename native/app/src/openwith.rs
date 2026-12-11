//! Rivet's "Open with" dialog: every app that can open the file (the Windows default,
//! recommended and other registered apps, then every installed program), a search box, and
//! **Just once** / **Always**. Always makes Rivet open that type with the chosen app from then
//! on. Windows protects its own default-app setting so no other program can change it, so the
//! dialog also links to Windows Settings for a Windows-wide default.

use crate::app::{App, EditKind, Hit};
use crate::gfx::{Align, Font, Rect};
use crate::worker::{self, post, Msg};
use rivet_core::names;
use std::time::Instant;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

const W: f32 = 560.0;
const ROW: f32 = 46.0;

pub struct OwApp {
    pub name: String,
    pub id: String,
    pub group: u8,
    pub icon: Option<ID2D1Bitmap>,
}

pub struct Ow {
    path: String,
    name: String,
    ext: String,
    token: u64,
    apps: Vec<OwApp>,
    loading: bool,
    /// Index into `apps` (not into the filtered list).
    sel: Option<usize>,
    scroll: f32,
    opened: Instant,
    /// Height of the list area at the last paint (for keyboard scrolling).
    list_h: f32,
}

fn group_label(g: u8) -> &'static str {
    match g {
        0 => "Default app",
        1 => "Recommended",
        2 => "Other apps for this type",
        4 => "Your choice in Rivet",
        _ => "All installed apps",
    }
}

impl Ow {
    fn visible(&self, q: &str) -> Vec<usize> {
        let q = q.trim().to_lowercase();
        let mut v: Vec<usize> = (0..self.apps.len()).filter(|&i| q.is_empty() || self.apps[i].name.to_lowercase().contains(&q)).collect();
        // The remembered choice comes first, then Windows' groups in order.
        v.sort_by_key(|&i| match self.apps[i].group {
            4 => 0,
            g => g + 1,
        });
        v
    }
}

impl App {
    pub fn open_with_dialog(&mut self, path: &str) {
        self.close_popup();
        self.close_overlay();
        self.end_edit(false);
        let token = self.next_token;
        self.next_token += 1;
        let name = names::leaf(path).to_string();
        let ext = rivet_core::item::extension_of(&name);
        self.ow = Some(Ow { path: path.to_string(), name, ext, token, apps: Vec::new(), loading: true, sel: None, scroll: 0.0, opened: Instant::now(), list_h: 300.0 });
        self.editing = Some(EditKind::Overlay);
        crate::edits::set_text(self.edits.field, "");
        crate::edits::set_cue(self.edits.field, "Search apps");
        self.pending_rename_layout = true;
        let p = path.to_string();
        worker::spawn("rivet-apps", move || {
            let apps = rivet_win::extra::apps_for(&p);
            post(Msg::Apps { token, apps });
        });
        self.invalidate();
    }

    pub fn on_apps(&mut self, token: u64, apps: Vec<rivet_win::extra::AppChoice>) {
        let remembered = self.ow.as_ref().and_then(|o| self.settings.open_with.get(&o.ext).cloned());
        let bitmaps: Vec<Option<ID2D1Bitmap>> = apps.iter().map(|a| a.icon.as_ref().and_then(|px| self.gfx.upload(px))).collect();
        let Some(o) = self.ow.as_mut() else { return };
        if o.token != token {
            return;
        }
        o.loading = false;
        o.apps = apps.into_iter().zip(bitmaps).map(|(a, icon)| OwApp { name: a.name, id: a.id, group: a.group, icon }).collect();
        if let Some((_, id)) = &remembered {
            if let Some(a) = o.apps.iter_mut().find(|a| a.id.eq_ignore_ascii_case(id)) {
                a.group = 4;
            }
        }
        // Start on the remembered app, else the Windows default, else the first one.
        o.sel = o.apps.iter().position(|a| a.group == 4).or_else(|| o.apps.iter().position(|a| a.group == 0)).or((!o.apps.is_empty()).then_some(0));
        self.invalidate();
    }

    pub fn close_open_with(&mut self) {
        if self.ow.take().is_some() {
            if self.editing == Some(EditKind::Overlay) {
                self.end_edit(false);
            }
            self.invalidate();
        }
    }

    /// Open with the selected app; with `always`, remember it for this file type.
    pub fn ow_go(&mut self, always: bool) {
        let Some(o) = self.ow.as_ref() else { return };
        let Some(i) = o.sel else { return };
        let (path, ext, app_name, id) = (o.path.clone(), o.ext.clone(), o.apps[i].name.clone(), o.apps[i].id.clone());
        self.close_open_with();
        if always && !ext.is_empty() {
            self.settings.open_with.insert(ext.clone(), (app_name.clone(), id.clone()));
            self.settings_dirty = true;
            self.save_settings();
            self.toast(format!("Rivet opens .{ext} files with {app_name} from now on"), false);
        }
        self.launch_with(&path, &id);
    }

    pub fn launch_with(&mut self, path: &str, id: &str) {
        let hwnd = self.hwnd;
        let (p, id) = (path.to_string(), id.to_string());
        self.modals.push(crate::app::Modal::Run(Box::new(move |_| {
            if let Err(e) = rivet_win::extra::open_with_choice(hwnd, &p, &id) {
                worker::post(Msg::Alert { title: format!("Couldn't open {}", names::leaf(&p)), body: e });
            }
        })));
    }

    /// The app Rivet remembers for this file's type ("Always"), if any.
    pub fn remembered_app(&self, path: &str) -> Option<String> {
        let ext = rivet_core::item::extension_of(names::leaf(path));
        if ext.is_empty() {
            return None;
        }
        self.settings.open_with.get(&ext).map(|(_, id)| id.clone())
    }

    pub fn ow_click(&mut self, h: &Hit) {
        match h {
            Hit::OwApp(i) => {
                let again = self.ow.as_ref().map(|o| o.sel == Some(*i)).unwrap_or(false);
                if let Some(o) = self.ow.as_mut() {
                    o.sel = Some(*i);
                }
                // A second click on the selected app opens it, as in Windows.
                if again {
                    self.ow_go(false);
                }
            }
            Hit::OwOnce => self.ow_go(false),
            Hit::OwAlways => self.ow_go(true),
            Hit::OwWinDefaults => {
                let hwnd = self.hwnd;
                self.modals.push(crate::app::Modal::Run(Box::new(move |_| {
                    let _ = rivet_win::shell::open(hwnd, "ms-settings:defaultapps");
                })));
            }
            Hit::OwPanel => {}
            _ => self.close_open_with(),
        }
        self.invalidate();
    }

    pub fn ow_key(&mut self, key: u16) -> bool {
        use rivet_core::commands::vk;
        let q = crate::edits::get_text(self.edits.field);
        let Some(o) = self.ow.as_mut() else { return false };
        let vis = o.visible(&q);
        let pos = o.sel.and_then(|s| vis.iter().position(|&i| i == s));
        match key {
            vk::ESCAPE => self.close_open_with(),
            vk::RETURN => self.ow_go(false),
            vk::UP | vk::DOWN | vk::PRIOR | vk::NEXT | vk::HOME | vk::END if !vis.is_empty() => {
                let page = (o.list_h / ROW).max(1.0) as usize;
                let cur = pos.unwrap_or(0);
                let n = match key {
                    vk::UP => cur.saturating_sub(1),
                    vk::DOWN => (cur + 1).min(vis.len() - 1),
                    vk::PRIOR => cur.saturating_sub(page),
                    vk::NEXT => (cur + page).min(vis.len() - 1),
                    vk::HOME => 0,
                    _ => vis.len() - 1,
                };
                o.sel = Some(vis[n]);
                o.scroll = f32::NAN; // scroll the selection into view at the next paint
            }
            _ => return false,
        }
        self.invalidate();
        true
    }

    pub fn ow_wheel(&mut self, delta: f32) {
        if let Some(o) = self.ow.as_mut() {
            o.scroll = (o.scroll - delta * 0.6).max(0.0);
            self.invalidate();
        }
    }

    /// The search text changed: keep the selection on a visible app.
    pub fn ow_filter_changed(&mut self) {
        let q = crate::edits::get_text(self.edits.field);
        if let Some(o) = self.ow.as_mut() {
            let vis = o.visible(&q);
            if !o.sel.map(|s| vis.contains(&s)).unwrap_or(false) {
                o.sel = vis.first().copied();
            }
            o.scroll = 0.0;
        }
        self.invalidate();
    }

    pub fn paint_open_with(&mut self) {
        let Some(o) = self.ow.as_ref() else { return };
        let p = self.pal;
        let t = (o.opened.elapsed().as_secs_f32() / crate::paint::motion(0.22)).min(1.0);
        let e = if self.settings.reduce_motion { 1.0 } else { 1.0 - (1.0 - t).powi(3) };
        if e < 1.0 || o.loading {
            self.animating = true;
        }
        let q = crate::edits::get_text(self.edits.field);
        let vis = o.visible(&q);
        let (name, ext, loading, sel) = (o.name.clone(), o.ext.clone(), o.loading, o.sel);
        let remembered = self.settings.open_with.get(&ext).map(|r| r.0.clone());

        let w = W.min(self.w - 40.0);
        let h = 640f32.min(self.h - 60.0);
        self.gfx.fill(Rect::new(0.0, 0.0, self.w, self.h), crate::theme::Rgba(0.0, 0.0, 0.0, 0.45 * e));
        self.hit(Rect::new(0.0, 0.0, self.w, self.h), Hit::OwBackdrop);
        let lift = (1.0 - e) * 16.0;
        let r = Rect::new((self.w - w) / 2.0, (self.h - h) / 2.0 + lift, w, h);
        self.gfx.push_opacity(e);
        self.gfx.round(Rect::new(r.x + 2.0, r.y + 8.0, r.w, r.h), 16.0, crate::theme::Rgba(0.0, 0.0, 0.0, 0.35));
        self.gfx.round(r, 16.0, p.panel);
        self.gfx.round_stroke(r, 16.0, p.border, 1.0);
        self.hit(r, Hit::OwPanel);
        self.gfx.clip(r);
        // Header.
        self.gfx.text("Open with", Rect::new(r.x + 24.0, r.y + 18.0, r.w - 80.0, 30.0), Font::Title, p.text, Align::Left);
        self.gfx.text(&name, Rect::new(r.x + 24.0, r.y + 48.0, r.w - 80.0, 22.0), Font::Small, p.muted, Align::Left);
        let close = Rect::new(r.r() - 46.0, r.y + 18.0, 30.0, 30.0);
        if self.hovering(&Hit::OwCancel) {
            self.gfx.round(close, 8.0, p.hover);
        }
        self.gfx.glyph(crate::paint::g::CLOSE, close, Font::IconSmall, p.text);
        self.hit(close, Hit::OwCancel);
        // Search.
        let fr = Rect::new(r.x + 20.0, r.y + 80.0, r.w - 40.0, 38.0);
        self.gfx.round(fr, 10.0, p.raised);
        self.gfx.round_stroke(fr, 10.0, p.focus_ring, 1.2);
        self.gfx.glyph(0xE721, Rect::new(fr.x + 6.0, fr.y, 28.0, fr.h), Font::IconSmall, p.muted);
        self.field_rect = Some(Rect::new(fr.x + 36.0, fr.y + 9.0, fr.w - 46.0, fr.h - 18.0));
        // List.
        let footer = 112.0;
        let list = Rect::new(r.x + 10.0, fr.b() + 10.0, r.w - 20.0, r.b() - footer - fr.b() - 14.0);
        // Rows with group headers between them.
        let mut rows: Vec<(f32, Option<usize>, u8)> = Vec::new(); // (y offset, app or header, group)
        let mut yy = 0.0;
        let mut last_group = u8::MAX;
        for &i in &vis {
            let g = self.ow.as_ref().unwrap().apps[i].group;
            if g != last_group {
                rows.push((yy, None, g));
                yy += 30.0;
                last_group = g;
            }
            rows.push((yy, Some(i), g));
            yy += ROW;
        }
        let content_h = yy;
        {
            let o = self.ow.as_mut().unwrap();
            o.list_h = list.h;
            if o.scroll.is_nan() {
                // Keep the selected row in view after a key press.
                let sy = rows.iter().find(|r| r.1 == sel).map(|r| r.0).unwrap_or(0.0);
                o.scroll = 0f32.max(if sy < 0.0 { 0.0 } else { sy - (list.h - ROW).max(0.0) / 2.0 });
            }
            o.scroll = o.scroll.min((content_h - list.h).max(0.0));
        }
        let scroll = self.ow.as_ref().unwrap().scroll;
        self.gfx.clip(list);
        if loading {
            // Placeholder rows while the apps load.
            let pulse = 0.5 + 0.5 * (o_time() * 4.0).sin();
            for k in 0..6 {
                let y = list.y + 34.0 + k as f32 * ROW;
                self.gfx.round(Rect::new(list.x + 14.0, y + 8.0, 28.0, 28.0), 6.0, p.raised.alpha(0.5 + 0.3 * pulse));
                self.gfx.round(Rect::new(list.x + 54.0, y + 16.0, 120.0 + (k * 37 % 90) as f32, 12.0), 6.0, p.raised.alpha(0.5 + 0.3 * pulse));
            }
        } else if vis.is_empty() {
            self.gfx.text("No app matches that name.", Rect::new(list.x, list.y + 30.0, list.w, 24.0), Font::Ui, p.muted, Align::Center);
        }
        for (oy, app, g) in rows {
            let y = list.y + oy - scroll;
            if y > list.b() || y + ROW < list.y {
                continue;
            }
            match app {
                None => {
                    self.gfx.text(group_label(g), Rect::new(list.x + 14.0, y + 6.0, list.w - 28.0, 22.0), Font::Small, p.muted, Align::Left);
                }
                Some(i) => {
                    let rr = Rect::new(list.x, y, list.w, ROW - 4.0);
                    let hit = Hit::OwApp(i);
                    let on = sel == Some(i);
                    if on {
                        self.gfx.round(rr, 8.0, p.selection);
                        self.gfx.round(Rect::new(rr.x + 2.0, rr.y + 12.0, 3.0, rr.h - 24.0), 1.5, p.action);
                    } else if self.hovering(&hit) {
                        self.gfx.round(rr, 8.0, p.hover);
                    }
                    let ic = Rect::new(rr.x + 14.0, rr.y + (rr.h - 28.0) / 2.0, 28.0, 28.0);
                    let a = &self.ow.as_ref().unwrap().apps[i];
                    let (aname, icon) = (a.name.clone(), a.icon.clone());
                    match icon {
                        Some(b) => self.gfx.bitmap(&b, ic, 1.0),
                        None => {
                            self.gfx.round(ic, 7.0, p.raised);
                            self.gfx.glyph(0xE737, ic, Font::IconSmall, p.text2);
                        }
                    }
                    self.gfx.text(&aname, Rect::new(ic.r() + 12.0, rr.y, rr.w - 200.0, rr.h), Font::Ui, p.text, Align::Left);
                    let tag = match g {
                        0 => Some("Windows default"),
                        4 => Some("Always in Rivet"),
                        _ => None,
                    };
                    if let Some(tag) = tag {
                        let tw = self.gfx.measure(tag, Font::Small) + 16.0;
                        let tr = Rect::new(rr.r() - tw - 12.0, rr.y + (rr.h - 22.0) / 2.0, tw, 22.0);
                        self.gfx.round(tr, 11.0, p.raised);
                        self.gfx.text(tag, tr, Font::Small, p.text2, Align::Center);
                    }
                    self.hit(rr, hit);
                }
            }
        }
        self.gfx.unclip();
        self.scrollbar(crate::scrollbars::Area::OpenWith, list, list.h, content_h, true);
        // Footer: what Always does, then the buttons.
        let fy = r.b() - footer + 8.0;
        self.gfx.fill(Rect::new(r.x, fy - 8.0, r.w, 1.0), p.border);
        let note = match (&remembered, ext.is_empty()) {
            (_, true) => "Files without an extension can only be opened just once.".to_string(),
            (Some(app), false) => format!("Rivet opens .{ext} files with {app}. Always changes that."),
            (None, false) => format!("Always: Rivet opens every .{ext} file with this app."),
        };
        self.gfx.text(&note, Rect::new(r.x + 24.0, fy, r.w - 48.0, 20.0), Font::Small, p.muted, Align::Left);
        let link = "Windows-wide default: Windows Settings";
        let lw = self.gfx.measure(link, Font::Small);
        let lr = Rect::new(r.x + 24.0, fy + 20.0, lw, 20.0);
        self.gfx.text(link, lr, Font::Small, if self.hovering(&Hit::OwWinDefaults) { p.text } else { p.action }, Align::Left);
        self.hit(lr, Hit::OwWinDefaults);
        let by = r.b() - 56.0;
        let can = sel.is_some();
        let always = Rect::new(r.r() - 24.0 - 120.0, by, 120.0, 38.0);
        let once = Rect::new(always.x - 132.0, by, 120.0, 38.0);
        let can_always = can && !ext.is_empty();
        self.gfx.round(always, 10.0, if !can_always { p.raised } else if self.hovering(&Hit::OwAlways) { p.action.alpha(0.88) } else { p.action });
        self.gfx.text("Always", always, Font::UiBold, if can_always { p.on_action } else { p.muted }, Align::Center);
        if can_always {
            self.hit(always, Hit::OwAlways);
        }
        self.gfx.round(once, 10.0, if self.hovering(&Hit::OwOnce) && can { p.hover } else { p.raised });
        self.gfx.text("Just once", once, Font::Ui, if can { p.text } else { p.muted }, Align::Center);
        if can {
            self.hit(once, Hit::OwOnce);
        }
        self.gfx.unclip();
        self.gfx.pop_opacity();
    }
}

fn o_time() -> f32 {
    use std::sync::OnceLock;
    static T0: OnceLock<Instant> = OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_secs_f32()
}

impl Ow {
    pub fn scroll_pos(&self) -> f32 {
        if self.scroll.is_nan() {
            0.0
        } else {
            self.scroll
        }
    }
    pub fn set_scroll(&mut self, v: f32) {
        self.scroll = v;
    }
}
