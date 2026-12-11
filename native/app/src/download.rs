//! Rivet's download dialog: what is being downloaded (name, type, size, where it comes from),
//! where it goes, whether there is room, and what happens when it is done. Opened from
//! "Download from URL", from `rivet.exe --download=<url>` (browser hand-off) and from a URL
//! on the clipboard.

use crate::app::{App, EditKind, Hit};
use crate::gfx::{Align, Font, Rect};
use crate::theme::Rgba;
use crate::worker::{self, post, Msg};
use rivet_core::format;
use rivet_core::names;
use std::time::Instant;

const W: f32 = 580.0;

pub struct Dl {
    pub url: String,
    token: u64,
    name: String,
    size: Option<u64>,
    mime: Option<String>,
    probing: bool,
    error: Option<String>,
    dests: Vec<(String, String)>,
    dest: usize,
    extract: bool,
    opened: Instant,
}

fn host_of(url: &str) -> String {
    url.split("://").nth(1).unwrap_or(url).split(['/', '?', '#']).next().unwrap_or("").to_string()
}

fn is_archive_name(n: &str) -> bool {
    rivet_archive::is_archive(std::path::Path::new(n))
}

fn is_program_name(n: &str) -> bool {
    matches!(rivet_core::item::extension_of(n).as_str(), "exe" | "msi" | "msix" | "appx" | "bat" | "cmd" | "ps1" | "vbs" | "js" | "scr" | "com")
}

impl App {
    pub fn open_download_dialog(&mut self, url: &str) {
        let url = url.trim().trim_matches('"').to_string();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            self.toast("Enter an address starting with http:// or https://", true);
            return;
        }
        self.close_overlay();
        self.end_edit(false);
        let token = self.next_token;
        self.next_token += 1;
        // Where it can go: Downloads first, then the open folder, Desktop, Documents and pins.
        let mut dests: Vec<(String, String)> = vec![("Downloads".into(), rivet_win::fs::downloads())];
        let here = self.cur_path();
        let add = |label: String, p: String, dests: &mut Vec<(String, String)>| {
            if !p.is_empty() && Self::is_fs_path(&p) && !dests.iter().any(|d| d.1.eq_ignore_ascii_case(&p)) && dests.len() < 7 {
                dests.push((label, p));
            }
        };
        if Self::is_fs_path(&here) && self.can_write_here() {
            add(format!("This folder ({})", self.label_for(&here)), here.clone(), &mut dests);
        }
        let known: Vec<(String, String)> = self.user_folders.iter().filter(|k| k.label == "Desktop" || k.label == "Documents").map(|k| (k.label.to_string(), k.path.clone())).collect();
        for (l, p) in known {
            add(l, p, &mut dests);
        }
        for p in self.settings.pins.clone() {
            let l = if p.label.is_empty() { names::leaf(&p.path).to_string() } else { p.label.clone() };
            add(l, p.path.clone(), &mut dests);
        }
        let name = rivet_update::fetch::name_from_url(&url);
        self.dl = Some(Dl { url: url.clone(), token, name: name.clone(), size: None, mime: None, probing: true, error: None, dests, dest: 0, extract: false, opened: Instant::now() });
        self.editing = Some(EditKind::Overlay);
        crate::edits::set_text(self.edits.field, &name);
        crate::edits::set_cue(self.edits.field, "File name");
        self.pending_rename_layout = true;
        worker::spawn("rivet-probe", move || {
            let r = rivet_update::fetch::probe(&url);
            post(Msg::Probed { token, result: r });
        });
        self.invalidate();
    }

    pub fn on_probed(&mut self, token: u64, r: Result<(String, Option<u64>, Option<String>), String>) {
        let field = self.edits.field;
        let Some(d) = self.dl.as_mut() else { return };
        if d.token != token {
            return;
        }
        d.probing = false;
        match r {
            Ok((name, size, mime)) => {
                // Keep a name the user already changed.
                if crate::edits::get_text(field) == d.name && name != d.name {
                    crate::edits::set_text(field, &name);
                    crate::edits::focus_select_all(field);
                }
                d.name = name;
                d.size = size;
                d.mime = mime;
            }
            Err(e) => d.error = Some(e),
        }
        self.invalidate();
    }

    pub fn close_download_dialog(&mut self) {
        if self.dl.take().is_some() {
            if self.editing == Some(EditKind::Overlay) {
                self.end_edit(false);
            }
            self.invalidate();
        }
    }

    pub fn dl_start(&mut self) {
        let Some(d) = self.dl.as_ref() else { return };
        let typed = crate::edits::get_text(self.edits.field).trim().to_string();
        let name = if typed.is_empty() { d.name.clone() } else { typed };
        let (url, dir, extract) = (d.url.clone(), d.dests[d.dest].1.clone(), d.extract && is_archive_name(&name));
        self.close_download_dialog();
        self.start_download_to(&url, &dir, Some(name), extract);
    }

    pub fn dl_click(&mut self, h: &Hit) -> bool {
        if self.dl.is_none() {
            return false;
        }
        match h {
            Hit::DlDest(i) => {
                if let Some(d) = self.dl.as_mut() {
                    d.dest = (*i).min(d.dests.len() - 1);
                }
            }
            Hit::DlExtract => {
                if let Some(d) = self.dl.as_mut() {
                    d.extract ^= true;
                }
            }
            Hit::DlStart => self.dl_start(),
            Hit::DlCancel => self.close_download_dialog(),
            Hit::DlPanel => {}
            _ => self.close_download_dialog(),
        }
        self.invalidate();
        true
    }

    pub fn dl_key(&mut self, key: u16) -> bool {
        use rivet_core::commands::vk;
        match key {
            vk::ESCAPE => self.close_download_dialog(),
            vk::RETURN => self.dl_start(),
            _ => {}
        }
        true
    }

    pub fn paint_download(&mut self) {
        let Some(d) = self.dl.as_ref() else { return };
        let p = self.pal;
        let t = (d.opened.elapsed().as_secs_f32() / crate::paint::motion(0.16)).min(1.0);
        let e = if self.settings.reduce_motion { 1.0 } else { 1.0 - (1.0 - t).powi(3) };
        if e < 1.0 || d.probing {
            self.animating = true;
        }
        let typed = crate::edits::get_text(self.edits.field);
        let name = if typed.trim().is_empty() { d.name.clone() } else { typed.trim().to_string() };
        let (url, size, mime, probing, error) = (d.url.clone(), d.size, d.mime.clone(), d.probing, d.error.clone());
        let dests = d.dests.clone();
        let sel = d.dest;
        let extract = d.extract;
        let dir = dests[sel].1.clone();
        let fake = rivet_core::item::Item::new(name.clone(), format!("x\\{name}"), rivet_core::item::ItemKind::File);
        let ty = rivet_win::shell::type_name(&fake);
        let archive = is_archive_name(&name);
        let program = is_program_name(&name);
        let exists = rivet_win::fs::exists(&names::join(&dir, &name));
        let root: String = dir.chars().take(3).collect();
        let free = (root.len() == 3 && root.ends_with(":\\")).then(|| rivet_win::fs::drive_info(&root)).map(|di| di.free);

        let w = W.min(self.w - 40.0);
        let mut h: f32 = 470.0;
        if archive {
            h += 40.0;
        }
        if program || exists || error.is_some() {
            h += 34.0;
        }
        let h = h.min(self.h - 40.0);
        self.gfx.fill(Rect::new(0.0, 0.0, self.w, self.h), Rgba(0.0, 0.0, 0.0, 0.45 * e));
        self.hit(Rect::new(0.0, 0.0, self.w, self.h), Hit::DlBackdrop);
        let lift = (1.0 - e) * 14.0;
        let r = Rect::new((self.w - w) / 2.0, ((self.h - h) / 2.0 - 10.0).max(20.0) + lift, w, h);
        self.gfx.push_opacity(e);
        self.gfx.round(Rect::new(r.x + 2.0, r.y + 8.0, r.w, r.h), 16.0, Rgba(0.0, 0.0, 0.0, 0.35));
        self.gfx.round(r, 16.0, p.panel);
        self.gfx.round_stroke(r, 16.0, p.border, 1.0);
        self.hit(r, Hit::DlPanel);
        self.gfx.clip(r);
        // Header: an arrow into a tray, the title and the source.
        let ic = Rect::new(r.x + 24.0, r.y + 22.0, 48.0, 48.0);
        self.gfx.round(ic, 14.0, p.action);
        self.gfx.glyph(0xE896, ic, Font::IconLarge, p.on_action);
        self.gfx.text("Download file", Rect::new(r.x + 88.0, r.y + 20.0, r.w - 140.0, 30.0), Font::Title, p.text, Align::Left);
        self.gfx.text(&format!("from {}", host_of(&url)), Rect::new(r.x + 88.0, r.y + 48.0, r.w - 140.0, 22.0), Font::Small, p.muted, Align::Left);
        let close = Rect::new(r.r() - 46.0, r.y + 18.0, 30.0, 30.0);
        if self.hovering(&Hit::DlCancel) {
            self.gfx.round(close, 8.0, p.hover);
        }
        self.gfx.glyph(crate::paint::g::CLOSE, close, Font::IconSmall, p.text);
        self.hit(close, Hit::DlCancel);
        let mut y = r.y + 92.0;
        // File name (an edit field over this box).
        self.gfx.text("File name", Rect::new(r.x + 24.0, y, 200.0, 20.0), Font::Small, p.muted, Align::Left);
        y += 22.0;
        let fr = Rect::new(r.x + 20.0, y, r.w - 40.0, 38.0);
        self.gfx.round(fr, 10.0, p.raised);
        self.gfx.round_stroke(fr, 10.0, p.focus_ring, 1.5);
        self.field_rect = Some(Rect::new(fr.x + 10.0, fr.y + 9.0, fr.w - 20.0, fr.h - 18.0));
        y += 48.0;
        // Facts.
        let size_s = if probing {
            "Checking\u{2026}".to_string()
        } else {
            size.map(format::size_long).unwrap_or_else(|| "Unknown (the server didn't say)".into())
        };
        let ty_s = match (&mime, ty.is_empty()) {
            (Some(m), false) => format!("{ty}  \u{00B7}  {m}"),
            (Some(m), true) => m.clone(),
            (None, _) => ty,
        };
        for (label, value) in [("Type", ty_s), ("Size", size_s), ("Address", url.clone())] {
            self.gfx.text(label, Rect::new(r.x + 24.0, y, 90.0, 26.0), Font::Small, p.muted, Align::Left);
            self.gfx.text(&value, Rect::new(r.x + 120.0, y, r.w - 144.0, 26.0), Font::Ui, p.text, Align::Left);
            y += 28.0;
        }
        y += 8.0;
        // Destination chips.
        self.gfx.text("Save to", Rect::new(r.x + 24.0, y, 200.0, 20.0), Font::Small, p.muted, Align::Left);
        y += 24.0;
        let mut x = r.x + 20.0;
        for (i, (label, _)) in dests.iter().enumerate() {
            let cw = self.gfx.measure(label, Font::Ui) + 28.0;
            if x + cw > r.r() - 20.0 {
                x = r.x + 20.0;
                y += 38.0;
            }
            let c = Rect::new(x, y, cw, 32.0);
            let hit = Hit::DlDest(i);
            let on = i == sel;
            self.gfx.round(c, 16.0, if on { p.selection } else if self.hovering(&hit) { p.hover } else { p.raised });
            if on {
                self.gfx.round_stroke(c, 16.0, p.action, 1.2);
            }
            self.gfx.text(label, c, Font::Ui, if on { p.text } else { p.text2 }, Align::Center);
            self.hit(c, hit);
            x = c.r() + 8.0;
        }
        y += 40.0;
        self.gfx.text(&dir, Rect::new(r.x + 24.0, y, r.w - 48.0, 20.0), Font::Small, p.muted, Align::Left);
        y += 22.0;
        if let Some(f) = free {
            let short = size.map(|s| s > f).unwrap_or(false);
            let msg = if short { format!("Not enough space: {} free on {}", format::size_short(f), root.trim_end_matches('\\')) } else { format!("{} free on {}", format::size_short(f), root.trim_end_matches('\\')) };
            self.gfx.text(&msg, Rect::new(r.x + 24.0, y, r.w - 48.0, 20.0), Font::Small, if short { p.danger } else { p.muted }, Align::Left);
        }
        y += 28.0;
        if archive {
            let tr = Rect::new(r.x + 16.0, y, r.w - 32.0, 34.0);
            if self.hovering(&Hit::DlExtract) {
                self.gfx.round(tr, 8.0, p.hover);
            }
            let sw = Rect::new(tr.x + 8.0, tr.y + 8.0, 36.0, 18.0);
            self.gfx.round(sw, 9.0, if extract { p.action } else { p.raised });
            if !extract {
                self.gfx.round_stroke(sw, 9.0, p.muted, 1.0);
            }
            let kx = if extract { sw.r() - 16.0 } else { sw.x + 2.0 };
            self.gfx.circle(kx + 7.0, sw.y + 9.0, 6.0, if extract { p.on_action } else { p.muted });
            self.gfx.text("Extract when done", Rect::new(sw.r() + 10.0, tr.y, tr.w - 60.0, tr.h), Font::Ui, p.text, Align::Left);
            self.hit(tr, Hit::DlExtract);
            y += 40.0;
        }
        let note = if let Some(e) = &error {
            Some((e.clone(), p.danger))
        } else if exists {
            Some((format!("{name} is already there; the download gets a new name."), p.warn))
        } else if program {
            Some(("Programs are never run automatically. Windows checks them when you open them.".to_string(), p.muted))
        } else {
            None
        };
        if let Some((n, c)) = note {
            self.gfx.text(&n, Rect::new(r.x + 24.0, y, r.w - 48.0, 24.0), Font::Small, c, Align::Left);
        }
        // Footer.
        let by = r.b() - 58.0;
        let go = Rect::new(r.r() - 24.0 - 130.0, by, 130.0, 38.0);
        let hov = self.hovering(&Hit::DlStart);
        self.gfx.round(go, 10.0, if hov { p.action.alpha(0.88) } else { p.action });
        self.gfx.text("Download", go, Font::UiBold, p.on_action, Align::Center);
        self.hit(go, Hit::DlStart);
        let cancel = Rect::new(go.x - 112.0, by, 100.0, 38.0);
        let ch = Hit::DlCancel;
        self.gfx.round(cancel, 10.0, if self.hovering(&ch) { p.hover } else { p.raised });
        self.gfx.text("Cancel", cancel, Font::Ui, p.text, Align::Center);
        self.hit(cancel, ch);
        self.gfx.unclip();
        self.gfx.pop_opacity();
    }
}
