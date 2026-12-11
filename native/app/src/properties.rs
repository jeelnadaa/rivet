//! Rivet's own Properties panel: what an item is, where it lives, how big it is, its dates
//! and attributes. Windows' property sheet stays one click away for security and versions.

use crate::app::{App, Hit, Modal};
use crate::gfx::{Align, Font, Rect};
use crate::theme::Rgba;
use crate::worker::{self, post, Msg};
use rivet_core::format;
use rivet_core::item::Item;
use rivet_core::names;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

const W: f32 = 520.0;
const RO: u32 = 0x1;
const HIDDEN: u32 = 0x2;

pub struct Props {
    pub paths: Vec<String>,
    items: Vec<Item>,
    token: u64,
    /// (bytes, files, folders) over everything selected; `sizing` while folders are counted.
    size: (u64, u64, u64),
    sizing: bool,
    drive: Option<rivet_win::fs::Drive>,
    opened: Instant,
    cancel: Arc<AtomicBool>,
    /// Space taken on the drive (whole clusters, compression counted), once worked out.
    on_disk: Option<u64>,
    /// A shortcut's target.
    target: Option<String>,
    /// Downloaded from the internet (Mark of the Web), so Windows may block it.
    blocked: bool,
}

impl Drop for Props {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl App {
    pub fn open_properties(&mut self, paths: Vec<String>) {
        let fs_only = paths.iter().all(|p| Self::is_fs_path(p));
        let items: Vec<Item> = paths.iter().filter_map(|p| rivet_win::fs::stat(p)).collect();
        if !fs_only || items.len() != paths.len() || items.is_empty() {
            // Virtual places (This PC, Recycle Bin items, ...) keep the system sheet.
            let hwnd = self.hwnd;
            self.modals.push(Modal::Run(Box::new(move |_| {
                let _ = rivet_win::shell::properties(hwnd, &paths);
            })));
            return;
        }
        self.close_popup();
        self.end_edit(false);
        let token = self.next_token;
        self.next_token += 1;
        let cancel = Arc::new(AtomicBool::new(false));
        let mut size = (0u64, 0u64, 0u64);
        let folders: Vec<String> = items.iter().filter(|i| i.is_container()).map(|i| i.path.clone()).collect();
        for i in items.iter().filter(|i| !i.is_container()) {
            size.0 += i.size.unwrap_or(0);
            size.1 += 1;
        }
        let drive = (paths.len() == 1 && names::parent(&paths[0]).is_none()).then(|| rivet_win::fs::drive_info(&paths[0]));
        let sizing = !folders.is_empty() && drive.is_none();
        if sizing {
            let c = cancel.clone();
            worker::spawn("rivet-props-size", move || {
                let mut t = (0u64, 0u64, 0u64);
                for f in folders {
                    let (b, fi, d) = rivet_win::fs::folder_size(&f, &c);
                    t.0 += b;
                    t.1 += fi;
                    t.2 += d;
                    if c.load(Ordering::Relaxed) {
                        return;
                    }
                    post(Msg::PropsSize { token, size: t, done: false });
                }
                post(Msg::PropsSize { token, size: t, done: true });
            });
        }
        if drive.is_none() {
            let (c, ps) = (cancel.clone(), paths.clone());
            worker::spawn("rivet-props-disk", move || {
                let n = rivet_win::extra::size_on_disk(&ps, &c);
                if !c.load(Ordering::Relaxed) {
                    post(Msg::PropsDisk { token, bytes: n });
                }
            });
        }
        let one_file = paths.len() == 1 && !items[0].is_container();
        let target = (one_file && items[0].extension() == "lnk").then(|| rivet_win::shell::resolve_shortcut(&paths[0])).flatten();
        let blocked = one_file && rivet_win::extra::is_blocked(&paths[0]);
        self.props = Some(Props { paths, items, token, size, sizing, drive, opened: Instant::now(), cancel, on_disk: None, target, blocked });
        self.invalidate();
    }

    pub fn on_props_size(&mut self, token: u64, size: (u64, u64, u64), done: bool) {
        if let Some(p) = self.props.as_mut() {
            if p.token == token {
                let files_only = p.items.iter().filter(|i| !i.is_container()).fold((0u64, 0u64), |a, i| (a.0 + i.size.unwrap_or(0), a.1 + 1));
                // Selected folders count as contents when several items are selected.
                let picked = if p.items.len() > 1 { p.items.iter().filter(|i| i.is_container()).count() as u64 } else { 0 };
                p.size = (size.0 + files_only.0, size.1 + files_only.1, size.2 + picked);
                p.sizing = !done;
                self.invalidate();
            }
        }
    }

    pub fn on_props_disk(&mut self, token: u64, bytes: u64) {
        if let Some(p) = self.props.as_mut() {
            if p.token == token {
                p.on_disk = Some(bytes);
                self.invalidate();
            }
        }
    }

    pub fn close_properties(&mut self) {
        if self.props.take().is_some() {
            self.invalidate();
        }
    }

    fn toggle_attr(&mut self, bit: u32) {
        let Some(p) = self.props.as_mut() else { return };
        let all_on = p.items.iter().all(|i| i.attributes & bit != 0);
        let mut failed = 0;
        for it in p.items.iter_mut() {
            let new = if all_on { it.attributes & !bit } else { it.attributes | bit };
            if rivet_win::fs::set_attributes(&it.path, new) {
                it.attributes = new;
            } else {
                failed += 1;
            }
        }
        if failed > 0 {
            self.toast(format!("Couldn't change {}. You may need permission.", rivet_core::format::items(failed)), true);
        }
        self.refresh();
        self.invalidate();
    }

    pub fn props_click(&mut self, h: &Hit) -> bool {
        if self.props.is_none() {
            return false;
        }
        match h {
            Hit::PropsToggle(0) => self.toggle_attr(RO),
            Hit::PropsToggle(_) => self.toggle_attr(HIDDEN),
            Hit::PropsButton(0) => {
                let paths = self.props.as_ref().map(|p| p.paths.clone()).unwrap_or_default();
                self.close_properties();
                let hwnd = self.hwnd;
                self.modals.push(Modal::Run(Box::new(move |_| {
                    let _ = rivet_win::shell::properties(hwnd, &paths);
                })));
            }
            Hit::PropsButton(1) => {
                let path = self.props.as_ref().map(|p| p.paths[0].clone()).unwrap_or_default();
                crate::explorer::forget_blocked();
                if rivet_win::extra::unblock(&path) {
                    if let Some(p) = self.props.as_mut() {
                        p.blocked = false;
                    }
                    self.toast("Unblocked", false);
                } else {
                    self.toast("Couldn't unblock this file. You may need permission.", true);
                }
            }
            Hit::PropsButton(2) => {
                if let Some(t) = self.props.as_ref().and_then(|p| p.target.clone()) {
                    self.close_properties();
                    match names::parent(&t) {
                        Some(dir) => self.navigate_select(&dir, Some(t)),
                        None => self.navigate(&t),
                    }
                }
            }
            Hit::PropsCopy(s) => {
                rivet_win::clip::set_text(self.hwnd, s);
                self.toast("Copied", false);
            }
            Hit::PropsPanel => {}
            _ => self.close_properties(),
        }
        self.invalidate();
        true
    }

    pub fn props_key(&mut self, key: u16) -> bool {
        use rivet_core::commands::vk;
        if self.props.is_none() {
            return false;
        }
        if key == vk::ESCAPE || key == vk::RETURN {
            self.close_properties();
        }
        true
    }

    pub fn paint_properties(&mut self) {
        let Some(pr) = self.props.as_ref() else { return };
        let p = self.pal;
        let t = (pr.opened.elapsed().as_secs_f32() / crate::paint::motion(0.16)).min(1.0);
        let e = if self.settings.reduce_motion { 1.0 } else { 1.0 - (1.0 - t).powi(3) };
        if e < 1.0 {
            self.animating = true;
        }
        let one = pr.items.len() == 1;
        let first = pr.items[0].clone();
        let n = pr.items.len();
        let (size, sizing, drive) = (pr.size, pr.sizing, pr.drive.clone());
        let (on_disk, target, blocked) = (pr.on_disk, pr.target.clone(), pr.blocked);
        let attrs: Vec<u32> = pr.items.iter().map(|i| i.attributes).collect();
        let any_folder = pr.items.iter().any(|i| i.is_container());

        // Rows: (label, value, copyable).
        let mut rows: Vec<(&str, String, bool)> = Vec::new();
        let title = if one { if first.name.is_empty() { first.path.clone() } else { first.name.clone() } } else { format!("{n} items") };
        if one {
            let ty = if drive.is_some() { "Drive".to_string() } else { rivet_win::shell::type_name(&first) };
            rows.push(("Type", ty, false));
        } else {
            let folders = pr.items.iter().filter(|i| i.is_container()).count();
            rows.push(("Selection", format!("{} file(s), {} folder(s)", n - folders, folders), false));
        }
        let parent = names::parent(&first.path).unwrap_or_default();
        if one {
            rows.push(("Path", first.path.clone(), true));
        } else if !parent.is_empty() {
            rows.push(("Location", parent, true));
        }
        if let Some(d) = &drive {
            rows.push(("File system", d.filesystem.clone(), false));
            rows.push(("Used", format::size_long(d.total.saturating_sub(d.free)), false));
            rows.push(("Free", format::size_long(d.free), false));
            rows.push(("Capacity", format::size_short(d.total), false));
        } else {
            let s = if sizing { format!("{}\u{2026} counting", format::size_short(size.0)) } else { format::size_long(size.0) };
            rows.push(("Size", s, false));
            rows.push(("Size on disk", on_disk.map(format::size_long).unwrap_or_else(|| "…".into()), false));
            if any_folder || !one {
                rows.push(("Contains", format!("{} file(s), {} folder(s)", format::group_digits(size.1), format::group_digits(size.2)), false));
            }
        }
        if let Some(t) = &target {
            rows.push(("Target", t.clone(), true));
        }
        if blocked {
            rows.push(("Security", "Downloaded from the internet; Windows may block it".into(), false));
        }
        if one && drive.is_none() {
            rows.push(("Created", rivet_win::dates::long(first.created), false));
            rows.push(("Modified", rivet_win::dates::long(first.modified), false));
            rows.push(("Accessed", rivet_win::dates::long(first.accessed), false));
        }

        // Layout.
        let w = W.min(self.w - 40.0);
        let row_h = 30.0;
        let bar_h = if drive.is_some() { 30.0 } else { 0.0 };
        let toggles_h = if drive.is_some() { 0.0 } else { 52.0 };
        let h = (96.0 + rows.len() as f32 * row_h + bar_h + toggles_h + 76.0).min(self.h - 40.0);
        self.gfx.fill(Rect::new(0.0, 0.0, self.w, self.h), Rgba(0.0, 0.0, 0.0, 0.45 * e));
        self.hit(Rect::new(0.0, 0.0, self.w, self.h), Hit::PropsBackdrop);
        let lift = (1.0 - e) * 14.0;
        let r = Rect::new((self.w - w) / 2.0, ((self.h - h) / 2.0 - 10.0).max(20.0) + lift, w, h);
        self.gfx.push_opacity(e);
        self.gfx.round(Rect::new(r.x + 2.0, r.y + 8.0, r.w, r.h), 16.0, Rgba(0.0, 0.0, 0.0, 0.35));
        self.gfx.round(r, 16.0, p.panel);
        self.gfx.round_stroke(r, 16.0, p.border, 1.0);
        self.hit(r, Hit::PropsPanel);
        self.gfx.clip(r);
        // Header: a picture of the item and its name.
        let ic = Rect::new(r.x + 24.0, r.y + 22.0, 52.0, 52.0);
        if drive.is_some() {
            self.gfx.glyph(0xEDA2, ic, Font::IconLarge, p.text2);
        } else if first.is_container() && one {
            self.gfx.folder(ic.inset(2.0, 6.0), p.folder, p.folder_back, p.panel, 0.0);
        } else {
            self.gfx.glyph(if one { 0xE7C3 } else { 0xF0E3 }, ic, Font::IconLarge, p.text2);
        }
        self.gfx.text(&title, Rect::new(r.x + 92.0, r.y + 24.0, r.w - 140.0, 28.0), Font::Title, p.text, Align::Left);
        let sub = if drive.is_some() {
            "Drive".to_string()
        } else if sizing {
            "Counting\u{2026}".to_string()
        } else {
            format::size_short(size.0)
        };
        self.gfx.text(&sub, Rect::new(r.x + 92.0, r.y + 50.0, r.w - 140.0, 20.0), Font::Small, p.muted, Align::Left);
        let close = Rect::new(r.r() - 46.0, r.y + 18.0, 30.0, 30.0);
        if self.hovering(&Hit::PropsClose) {
            self.gfx.round(close, 8.0, p.hover);
        }
        self.gfx.glyph(crate::paint::g::CLOSE, close, Font::IconSmall, p.text);
        self.hit(close, Hit::PropsClose);
        let mut y = r.y + 92.0;
        self.gfx.fill(Rect::new(r.x + 20.0, y - 6.0, r.w - 40.0, 1.0), p.border);
        for (label, value, copy) in &rows {
            let rr = Rect::new(r.x + 12.0, y, r.w - 24.0, row_h);
            let hit = Hit::PropsCopy(value.clone());
            if *copy && self.hovering(&hit) {
                self.gfx.round(rr, 8.0, p.hover);
            }
            self.gfx.text(label, Rect::new(rr.x + 12.0, y, 110.0, row_h), Font::Small, p.muted, Align::Left);
            self.gfx.text(value, Rect::new(rr.x + 126.0, y, rr.w - 160.0, row_h), Font::Ui, p.text, Align::Left);
            if *copy {
                self.gfx.glyph(0xE8C8, Rect::new(rr.r() - 30.0, y, 24.0, row_h), Font::IconSmall, p.muted);
                self.hit(rr, hit);
            }
            y += row_h;
        }
        if let Some(d) = &drive {
            let br = Rect::new(r.x + 24.0, y + 8.0, r.w - 48.0, 12.0);
            self.gfx.round(br, 6.0, p.raised);
            let f = if d.total > 0 { (d.total - d.free) as f32 / d.total as f32 } else { 0.0 };
            let col = if f > 0.9 { p.danger } else { p.action };
            self.gfx.round(Rect::new(br.x, br.y, (br.w * f).max(12.0), br.h), 6.0, col);
            y += bar_h;
        } else {
            y += 10.0;
            let mut x = r.x + 24.0;
            for (i, (label, bit)) in [("Read-only", RO), ("Hidden", HIDDEN)].iter().enumerate() {
                let on = attrs.iter().all(|a| a & bit != 0);
                let mixed = !on && attrs.iter().any(|a| a & bit != 0);
                let tr = Rect::new(x, y, self.gfx.measure(label, Font::Ui) + 70.0, 32.0);
                let hit = Hit::PropsToggle(i as u8);
                if self.hovering(&hit) {
                    self.gfx.round(tr, 8.0, p.hover);
                }
                let sw = Rect::new(tr.x + 8.0, tr.y + 7.0, 36.0, 18.0);
                self.gfx.round(sw, 9.0, if on { p.action } else if mixed { p.action.alpha(0.45) } else { p.raised });
                if !on {
                    self.gfx.round_stroke(sw, 9.0, p.muted, 1.0);
                }
                let kx = if on { sw.r() - 16.0 } else { sw.x + 2.0 };
                self.gfx.circle(kx + 7.0, sw.y + 9.0, 6.0, if on { p.on_action } else { p.muted });
                self.gfx.text(label, Rect::new(sw.r() + 10.0, tr.y, tr.w - 54.0, tr.h), Font::Ui, p.text, Align::Left);
                self.hit(tr, hit);
                x = tr.r() + 12.0;
            }
        }
        // Footer.
        let by = r.b() - 56.0;
        let done = Rect::new(r.r() - 24.0 - 100.0, by, 100.0, 36.0);
        let hov = self.hovering(&Hit::PropsDone);
        self.gfx.round(done, 9.0, if hov { p.action.alpha(0.88) } else { p.action });
        self.gfx.text("Done", done, Font::UiBold, p.on_action, Align::Center);
        self.hit(done, Hit::PropsDone);
        let more_label = "Security and more\u{2026}";
        let mw = self.gfx.measure(more_label, Font::Ui) + 28.0;
        let more = Rect::new(r.x + 16.0, by, mw, 36.0);
        if self.hovering(&Hit::PropsButton(0)) {
            self.gfx.round(more, 9.0, p.hover);
        }
        self.gfx.text(more_label, more, Font::Ui, p.text2, Align::Center);
        self.hit(more, Hit::PropsButton(0));
        let mut bx = more.r() + 6.0;
        for (i, label, show) in [(1u8, "Unblock", blocked), (2u8, "Open file location", target.is_some())] {
            if !show {
                continue;
            }
            let bw = self.gfx.measure(label, Font::Ui) + 28.0;
            let b = Rect::new(bx, by, bw, 36.0);
            if b.r() > done.x - 6.0 {
                break;
            }
            let hit = Hit::PropsButton(i);
            self.gfx.round(b, 9.0, if self.hovering(&hit) { p.hover } else { p.raised });
            self.gfx.text(label, b, Font::Ui, p.text, Align::Center);
            self.hit(b, hit);
            bx = b.r() + 6.0;
        }
        let _ = y;
        self.gfx.unclip();
        self.gfx.pop_opacity();
    }
}
