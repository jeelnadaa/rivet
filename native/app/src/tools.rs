//! Storage analyzer (treemap) and duplicate finder (SPEC §10). Both scan on a worker, stream
//! progress back, and show as full-window overlays over the current folder.

use crate::app::{App, Hit, OverlayKind};
use crate::gfx::{Align, Font, Rect};
use crate::paint::g;
use crate::theme::Rgba;
use crate::worker::{self, post, Msg};
use rivet_core::format;
use rivet_core::treemap::squarify;
use rivet_win::analyze::{DupSet, Node};
use rivet_win::fileop::{Kind as OpKind, Request};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct Storage {
    pub token: u64,
    pub root: Option<Node>,
    /// Child indices from the root down to the node being shown.
    pub stack: Vec<usize>,
    pub scanning: bool,
    pub progress: (u64, u64, String),
    pub cancel: Arc<AtomicBool>,
    pub path: String,
}

pub struct Dups {
    pub token: u64,
    pub sets: Vec<DupSet>,
    pub scanning: bool,
    pub current: String,
    pub cancel: Arc<AtomicBool>,
    /// Lower-cased paths marked to go to the Recycle Bin.
    pub marked: HashSet<String>,
    pub scroll: f32,
    pub path: String,
}

impl Storage {
    pub fn node(&self) -> Option<&Node> {
        let mut n = self.root.as_ref()?;
        for &i in &self.stack {
            n = n.children.get(i)?;
        }
        Some(n)
    }
}

fn kind_color(n: &Node, pal: &crate::theme::Palette) -> Rgba {
    if n.is_dir {
        return crate::paint::folder_tint(&n.name, pal).0;
    }
    if n.rest {
        return pal.muted;
    }
    let it = rivet_core::Item::new(n.name.clone(), n.path.clone(), rivet_core::ItemKind::File);
    use rivet_core::item::Category::*;
    match rivet_core::item::category(&it) {
        Image => Rgba(0.55, 0.74, 0.93, 1.0),
        Video => Rgba(0.80, 0.55, 0.88, 1.0),
        Audio => Rgba(0.94, 0.70, 0.45, 1.0),
        Archive => Rgba(0.92, 0.82, 0.45, 1.0),
        Document => Rgba(0.62, 0.86, 0.62, 1.0),
        Code => Rgba(0.50, 0.85, 0.80, 1.0),
        Executable => Rgba(0.93, 0.55, 0.55, 1.0),
        _ => pal.lavender,
    }
}

impl App {
    pub fn open_storage(&mut self) {
        let path = self.cur_path();
        if !App::is_fs_path(&path) {
            self.toast("Open a folder or drive to analyze its storage.", true);
            return;
        }
        if let Some(s) = &self.storage {
            s.cancel.store(true, Ordering::Relaxed);
        }
        let token = self.next_token;
        self.next_token += 1;
        let cancel = Arc::new(AtomicBool::new(false));
        self.storage = Some(Storage { token, root: None, stack: Vec::new(), scanning: true, progress: (0, 0, path.clone()), cancel: cancel.clone(), path: path.clone() });
        self.open_overlay(OverlayKind::Storage);
        worker::spawn("rivet-storage", move || {
            let root = rivet_win::analyze::scan(&path, &cancel, &mut |files, bytes, current| post(Msg::StorageProgress { token, files, bytes, current: current.to_string() }));
            if !cancel.load(Ordering::Relaxed) {
                post(Msg::StorageDone { token, root: Box::new(root) });
            }
        });
    }

    pub fn open_duplicates(&mut self) {
        let path = self.cur_path();
        if !App::is_fs_path(&path) {
            self.toast("Open a folder or drive to look for duplicates.", true);
            return;
        }
        if let Some(d) = &self.dups {
            d.cancel.store(true, Ordering::Relaxed);
        }
        let token = self.next_token;
        self.next_token += 1;
        let cancel = Arc::new(AtomicBool::new(false));
        self.dups = Some(Dups { token, sets: Vec::new(), scanning: true, current: path.clone(), cancel: cancel.clone(), marked: HashSet::new(), scroll: 0.0, path: path.clone() });
        self.open_overlay(OverlayKind::Duplicates);
        worker::spawn("rivet-dups", move || {
            let sets = rivet_win::analyze::duplicates(&path, 1024, &cancel, &mut |c| post(Msg::DupProgress { token, current: c.to_string() }));
            if !cancel.load(Ordering::Relaxed) {
                post(Msg::DupDone { token, sets });
            }
        });
    }

    pub fn on_tool_msg(&mut self, m: Msg) {
        match m {
            Msg::StorageProgress { token, files, bytes, current } => {
                if let Some(s) = self.storage.as_mut().filter(|s| s.token == token) {
                    s.progress = (files, bytes, current);
                }
            }
            Msg::StorageDone { token, root } => {
                if let Some(s) = self.storage.as_mut().filter(|s| s.token == token) {
                    s.root = Some(*root);
                    s.scanning = false;
                }
            }
            Msg::DupProgress { token, current } => {
                if let Some(d) = self.dups.as_mut().filter(|d| d.token == token) {
                    d.current = current;
                }
            }
            Msg::DupDone { token, sets } => {
                if let Some(d) = self.dups.as_mut().filter(|d| d.token == token) {
                    // Keep the newest copy of each set; mark the others.
                    for s in &sets {
                        for f in s.files.iter().skip(1) {
                            d.marked.insert(f.0.to_lowercase());
                        }
                    }
                    d.sets = sets;
                    d.scanning = false;
                }
            }
            _ => {}
        }
        self.invalidate();
    }

    /// Stop scans when their overlay closes.
    pub fn close_tools(&mut self) {
        if let Some(s) = self.storage.take() {
            s.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(d) = self.dups.take() {
            d.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Show a file or folder found by a tool in the main view.
    fn reveal(&mut self, path: &str) {
        self.close_overlay();
        if let Some(parent) = rivet_core::names::parent(path) {
            self.navigate_select(&parent, Some(path.to_string()));
        }
    }

    pub fn tool_click(&mut self, h: &Hit, dbl: bool) -> bool {
        match (self.overlay.as_ref().map(|o| &o.kind), h) {
            (Some(OverlayKind::Storage), Hit::ToolCell(i)) => {
                let Some(s) = self.storage.as_mut() else { return true };
                let Some(n) = s.node().and_then(|n| n.children.get(*i)) else { return true };
                let (is_dir, path, has_kids) = (n.is_dir, n.path.clone(), !n.children.is_empty());
                if dbl || !is_dir {
                    if dbl {
                        self.reveal(&path);
                    }
                } else if has_kids {
                    s.stack.push(*i);
                }
            }
            (Some(OverlayKind::Storage), Hit::ToolBack) => {
                if let Some(s) = self.storage.as_mut() {
                    s.stack.pop();
                }
            }
            (Some(OverlayKind::Storage), Hit::ToolButton(0)) => {
                if let Some(p) = self.storage.as_ref().and_then(|s| s.node()).map(|n| n.path.clone()) {
                    self.close_overlay();
                    self.navigate(&p);
                }
            }
            (Some(OverlayKind::Duplicates), Hit::ToolRow(si, fi)) => {
                let Some(d) = self.dups.as_mut() else { return true };
                let Some(path) = d.sets.get(*si).and_then(|s| s.files.get(*fi)).map(|f| f.0.clone()) else { return true };
                if dbl {
                    self.reveal(&path);
                } else {
                    let k = path.to_lowercase();
                    if !d.marked.remove(&k) {
                        d.marked.insert(k);
                    }
                }
            }
            (Some(OverlayKind::Duplicates), Hit::ToolButton(1)) => self.recycle_marked(),
            _ => return false,
        }
        self.invalidate();
        true
    }

    fn recycle_marked(&mut self) {
        let Some(d) = self.dups.as_ref() else { return };
        let paths: Vec<String> = d.sets.iter().flat_map(|s| s.files.iter()).filter(|f| d.marked.contains(&f.0.to_lowercase())).map(|f| f.0.clone()).collect();
        // Never remove every copy of a set.
        let safe = d.sets.iter().all(|s| s.files.iter().any(|f| !d.marked.contains(&f.0.to_lowercase())));
        if paths.is_empty() {
            return;
        }
        if !safe {
            self.toast("Keep at least one copy in every set.", true);
            return;
        }
        let n = paths.len();
        let hwnd = self.hwnd.0 as isize;
        self.start_job(format!("Recycling {} duplicates", n), Request { kind: OpKind::Recycle, sources: paths, dest: None, hwnd, rename_on_collision: false }, true, false);
        self.close_overlay();
    }

    pub fn tool_key(&mut self, key: u16) -> bool {
        use rivet_core::commands::vk;
        match (self.overlay.as_ref().map(|o| &o.kind), key) {
            (Some(OverlayKind::Storage), vk::BACK) => {
                if let Some(s) = self.storage.as_mut() {
                    s.stack.pop();
                }
            }
            (Some(OverlayKind::Duplicates), vk::DOWN | vk::NEXT) => {
                if let Some(d) = self.dups.as_mut() {
                    d.scroll += if key == vk::NEXT { 400.0 } else { 40.0 };
                }
            }
            (Some(OverlayKind::Duplicates), vk::UP | vk::PRIOR) => {
                if let Some(d) = self.dups.as_mut() {
                    d.scroll = (d.scroll - if key == vk::PRIOR { 400.0 } else { 40.0 }).max(0.0);
                }
            }
            (Some(OverlayKind::Duplicates), vk::DELETE) => self.recycle_marked(),
            _ => return false,
        }
        self.invalidate();
        true
    }

    pub fn tool_wheel(&mut self, delta: f32) {
        if let Some(d) = self.dups.as_mut() {
            d.scroll = (d.scroll - delta * 0.6).max(0.0);
        }
    }

    // ---------- painting ----------

    fn tool_frame(&mut self, title: &str, sub: &str) -> Rect {
        let p = self.pal;
        self.gfx.fill(Rect::new(0.0, 0.0, self.w, self.h), Rgba(0.0, 0.0, 0.0, 0.55));
        self.hit(Rect::new(0.0, 0.0, self.w, self.h), Hit::OverlayClose);
        let r = Rect::new(self.w * 0.04, self.h * 0.05, self.w * 0.92, self.h * 0.90);
        self.gfx.round(r, 18.0, p.panel);
        self.gfx.round_stroke(r, 18.0, p.border, 1.0);
        self.hit(r, Hit::Overlay);
        self.gfx.text(title, Rect::new(r.x + 22.0, r.y + 12.0, r.w - 300.0, 28.0), Font::Title, p.text, Align::Left);
        self.gfx.text(sub, Rect::new(r.x + 22.0, r.y + 40.0, r.w - 44.0, 18.0), Font::Small, p.muted, Align::Left);
        self.button(Rect::new(r.r() - 48.0, r.y + 12.0, 32.0, 32.0), g::CLOSE, Hit::OverlayClose, true);
        r
    }

    fn action_button(&mut self, r: Rect, label: &str, h: Hit, primary: bool) {
        let p = self.pal;
        let hov = self.hovering(&h);
        self.gfx.round(r, 8.0, if primary { p.action } else if hov { p.hover } else { p.raised });
        self.gfx.text(label, r, Font::UiBold, if primary { p.on_action } else { p.text }, Align::Center);
        self.hit(r, h);
    }

    pub fn paint_storage(&mut self) {
        let p = self.pal;
        let Some(s) = self.storage.as_ref() else { return };
        let (scanning, prog) = (s.scanning, s.progress.clone());
        let title = format!("Storage in {}", self.label_for(&s.path));
        let node = s.node().cloned();
        let depth = s.stack.len();
        let sub = match (&node, scanning) {
            (_, true) => format!("Scanning… {} files, {}  ·  {}", format::group_digits(prog.0), format::size_short(prog.1), prog.2),
            (Some(n), false) => format!("{}  ·  {} in {} files  ·  click a folder to go in, double-click to show it, Backspace to go back", n.path, format::size_long(n.size), format::group_digits(n.files)),
            _ => String::new(),
        };
        let r = self.tool_frame(&title, &sub);
        let Some(node) = node else {
            self.gfx.text("Scanning…", Rect::new(r.x, r.y + r.h / 2.0 - 15.0, r.w, 30.0), Font::Title, p.muted, Align::Center);
            return;
        };
        if depth > 0 {
            self.action_button(Rect::new(r.r() - 290.0, r.y + 14.0, 90.0, 30.0), "Up a level", Hit::ToolBack, false);
        }
        self.action_button(Rect::new(r.r() - 190.0, r.y + 14.0, 130.0, 30.0), "Open this folder", Hit::ToolButton(0), false);
        // Treemap on the left, the largest items listed on the right.
        let list_w = (r.w * 0.28).clamp(220.0, 360.0);
        let map = Rect::new(r.x + 16.0, r.y + 68.0, r.w - list_w - 40.0, r.h - 84.0);
        let sizes: Vec<u64> = node.children.iter().map(|c| c.size).collect();
        let cells = squarify(&sizes, map.x, map.y, map.w, map.h);
        for (i, (c, n)) in cells.iter().zip(&node.children).enumerate() {
            if c.w < 1.0 || c.h < 1.0 {
                continue;
            }
            let cr = Rect::new(c.x + 1.0, c.y + 1.0, c.w - 2.0, c.h - 2.0);
            let hov = self.hovering(&Hit::ToolCell(i));
            let col = kind_color(n, &p);
            self.gfx.round(cr, 4.0, if hov { col } else { col.alpha(0.78) });
            // Nested children give big folders texture.
            if n.is_dir && cr.w > 60.0 && cr.h > 50.0 && !n.children.is_empty() {
                let inner = Rect::new(cr.x + 3.0, cr.y + 22.0, cr.w - 6.0, cr.h - 25.0);
                let ks: Vec<u64> = n.children.iter().map(|k| k.size).collect();
                for (kc, kn) in squarify(&ks, inner.x, inner.y, inner.w, inner.h).iter().zip(&n.children) {
                    if kc.w >= 3.0 && kc.h >= 3.0 {
                        self.gfx.round(Rect::new(kc.x + 0.5, kc.y + 0.5, kc.w - 1.0, kc.h - 1.0), 2.0, kind_color(kn, &p).alpha(0.55));
                    }
                }
            }
            if cr.w > 50.0 && cr.h > 18.0 {
                let ink = Rgba(0.08, 0.09, 0.08, 1.0);
                self.gfx.text(&n.name, Rect::new(cr.x + 6.0, cr.y + 2.0, cr.w - 12.0, 18.0), Font::SmallBold, ink, Align::Left);
                if cr.h > 36.0 && !(n.is_dir && cr.h > 50.0 && !n.children.is_empty()) {
                    self.gfx.text(&format::size_short(n.size), Rect::new(cr.x + 6.0, cr.y + 18.0, cr.w - 12.0, 16.0), Font::Small, ink, Align::Left);
                }
            }
            self.hit(cr, Hit::ToolCell(i));
        }
        // Largest items list
        let lr = Rect::new(map.r() + 16.0, map.y, list_w, map.h);
        self.gfx.text("Largest here", Rect::new(lr.x, lr.y, lr.w, 22.0), Font::UiBold, p.text, Align::Left);
        let mut y = lr.y + 30.0;
        let total = node.size.max(1) as f32;
        for (i, n) in node.children.iter().enumerate() {
            if y + 40.0 > lr.b() {
                break;
            }
            let row = Rect::new(lr.x, y, lr.w, 38.0);
            if self.hovering(&Hit::ToolCell(i)) {
                self.gfx.round(row, 6.0, p.hover);
            }
            self.gfx.text(&n.name, Rect::new(row.x + 6.0, y + 2.0, row.w - 90.0, 18.0), Font::Ui, p.text, Align::Left);
            self.gfx.text(&format::size_short(n.size), Rect::new(row.r() - 84.0, y + 2.0, 78.0, 18.0), Font::Small, p.text2, Align::Right);
            let bar = Rect::new(row.x + 6.0, y + 25.0, row.w - 12.0, 5.0);
            self.gfx.round(bar, 2.5, p.raised);
            self.gfx.round(Rect::new(bar.x, bar.y, (bar.w * n.size as f32 / total).max(2.0), bar.h), 2.5, kind_color(n, &p));
            self.hit(row, Hit::ToolCell(i));
            y += 42.0;
        }
    }

    pub fn paint_duplicates(&mut self) {
        let p = self.pal;
        let Some(d) = self.dups.as_ref() else { return };
        let title = format!("Duplicate files in {}", self.label_for(&d.path));
        let (scanning, current) = (d.scanning, d.current.clone());
        let sets = d.sets.clone();
        let marked = d.marked.clone();
        let mut scroll = d.scroll;
        // Paths are shown below the scanned folder, so the part that differs stays in view.
        let root = format!("{}\\", d.path.trim_end_matches('\\'));
        let wasted: u64 = sets.iter().map(|s| s.wasted()).sum();
        let marked_bytes: u64 = sets.iter().flat_map(|s| s.files.iter().map(move |f| (s.size, f))).filter(|(_, f)| marked.contains(&f.0.to_lowercase())).map(|(sz, _)| sz).sum();
        let sub = if scanning {
            format!("Comparing contents…  {current}")
        } else if sets.is_empty() {
            "No duplicate files of 1 KB or more.".to_string()
        } else {
            let n = if sets.len() == 1 { "1 set".to_string() } else { format!("{} sets", sets.len()) };
            format!("{n}, {} could be freed  ·  the newest copy is kept; click a row to change what goes, double-click to show it", format::size_short(wasted))
        };
        let r = self.tool_frame(&title, &sub);
        if scanning {
            self.gfx.text("Scanning…", Rect::new(r.x, r.y + r.h / 2.0 - 15.0, r.w, 30.0), Font::Title, p.muted, Align::Center);
            return;
        }
        if !marked.is_empty() {
            let label = format!("Recycle {} marked ({})", marked.len(), format::size_short(marked_bytes));
            self.action_button(Rect::new(r.r() - 320.0, r.y + 14.0, 260.0, 30.0), &label, Hit::ToolButton(1), true);
        }
        let body = Rect::new(r.x + 16.0, r.y + 68.0, r.w - 32.0, r.h - 84.0);
        let content_h: f32 = sets.iter().map(|s| 34.0 + s.files.len() as f32 * 30.0 + 10.0).sum();
        scroll = scroll.min((content_h - body.h).max(0.0));
        if let Some(d) = self.dups.as_mut() {
            d.scroll = scroll;
        }
        self.gfx.clip(body);
        let mut y = body.y - scroll;
        for (si, s) in sets.iter().enumerate() {
            let block_h = 34.0 + s.files.len() as f32 * 30.0;
            if y + block_h < body.y {
                y += block_h + 10.0;
                continue;
            }
            if y > body.b() {
                break;
            }
            self.gfx.round(Rect::new(body.x, y, body.w, block_h), 10.0, p.raised);
            let head = format!("{} copies  ·  {} each  ·  {} wasted", s.files.len(), format::size_short(s.size), format::size_short(s.wasted()));
            self.gfx.text(&head, Rect::new(body.x + 14.0, y + 6.0, body.w - 28.0, 22.0), Font::UiBold, p.text, Align::Left);
            let mut ry = y + 34.0;
            for (fi, f) in s.files.iter().enumerate() {
                let row = Rect::new(body.x + 6.0, ry, body.w - 12.0, 28.0);
                let h = Hit::ToolRow(si, fi);
                if self.hovering(&h) {
                    self.gfx.round(row, 6.0, p.hover);
                }
                let on = marked.contains(&f.0.to_lowercase());
                let bx = Rect::new(row.x + 8.0, ry + 6.0, 16.0, 16.0);
                if on {
                    self.gfx.round(bx, 4.0, p.danger);
                    self.gfx.glyph(0xE73E, bx, Font::IconSmall, p.on_action);
                } else {
                    self.gfx.round_stroke(bx, 4.0, p.muted, 1.2);
                }
                let shown = match f.0.get(..root.len()) {
                    Some(head) if head.eq_ignore_ascii_case(&root) => &f.0[root.len()..],
                    _ => f.0.as_str(),
                };
                self.gfx.text(shown, Rect::new(row.x + 34.0, ry, row.w - 240.0, 28.0), Font::Ui, if on { p.text2 } else { p.text }, Align::Left);
                let note = if fi == 0 { format!("newest  ·  {}", rivet_win::dates::short(f.1)) } else { rivet_win::dates::short(f.1) };
                self.gfx.text(&note, Rect::new(row.r() - 200.0, ry, 192.0, 28.0), Font::Small, p.muted, Align::Right);
                self.hit(row, h);
                ry += 30.0;
            }
            y += block_h + 10.0;
        }
        self.gfx.unclip();
    }
}
