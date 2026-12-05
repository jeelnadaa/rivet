//! Organising: colour labels, tags and notes; comparing and syncing two folders; and automation
//! rules that act on files as they arrive.

use crate::app::{App, Hit, Overlay, OverlayKind};
use crate::gfx::{Align, Font, Rect};
use crate::paint::g;
use crate::theme::{hex, Rgba};
use crate::worker::{post, Msg};
use rivet_core::compare::{self, Diff, Direction, State};
use rivet_core::meta::{parse_tags, Meta, COLORS};
use rivet_core::names;
use rivet_core::rules::{Action, Rule};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

pub fn meta_path() -> PathBuf {
    crate::app::settings_path().with_file_name("meta.json")
}

pub fn load_meta() -> Meta {
    std::fs::read_to_string(meta_path()).map(|t| Meta::from_json(&t)).unwrap_or_default()
}

pub struct CompareRun {
    pub token: u64,
    pub left: String,
    pub right: String,
    pub diffs: Vec<Diff>,
    pub running: bool,
    pub scroll: f32,
    pub hide_same: bool,
}

/// Rules engine generation: bumping it stops the old watcher thread.
pub static RULES_GEN: AtomicU64 = AtomicU64::new(0);

/// Menu ids for colour labels (base + colour index).
pub const MENU_COLOR: u32 = 760;
pub const MENU_TAGS: u32 = 770;
pub const MENU_NOTE: u32 = 771;

fn walk(root: &str, cancel: &AtomicBool) -> Vec<compare::Entry> {
    let mut out = Vec::new();
    let mut stack = vec![String::new()];
    while let Some(rel) = stack.pop() {
        if cancel.load(Ordering::Relaxed) || out.len() > 200_000 {
            break;
        }
        let dir = if rel.is_empty() { root.to_string() } else { names::join(root, &rel) };
        rivet_win::fs::for_each(&dir, |fd| {
            let n = rivet_win::from_wide(&fd.cFileName);
            let r = if rel.is_empty() { n.clone() } else { format!("{rel}\\{n}") };
            if fd.dwFileAttributes & 0x10 != 0 {
                if fd.dwFileAttributes & 0x400 == 0 {
                    stack.push(r);
                }
            } else {
                let size = ((fd.nFileSizeHigh as u64) << 32) | fd.nFileSizeLow as u64;
                let m = ((fd.ftLastWriteTime.dwHighDateTime as u64) << 32) | fd.ftLastWriteTime.dwLowDateTime as u64;
                out.push(compare::Entry { rel: r, size, modified: m });
            }
            true
        });
    }
    out
}

/// "Downloads", "Desktop", ... or a full path.
pub fn resolve_folder(name: &str) -> Option<String> {
    let n = name.trim();
    if n.contains(':') || n.starts_with("\\\\") {
        return Some(rivet_win::fs::normalize(n.trim_matches('"')));
    }
    rivet_win::fs::user_folders().into_iter().find(|k| k.label.eq_ignore_ascii_case(n)).map(|k| k.path)
}

impl App {
    pub fn save_meta(&mut self) {
        let p = meta_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, self.meta.to_json()).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }

    /// Context menu entries for labels (colour submenu, tags, note).
    pub fn label_entries(&self, paths: &[String]) -> Vec<rivet_win::menu::Entry> {
        use rivet_win::menu::Entry;
        let cur = paths.first().map(|p| self.meta.color(p)).unwrap_or(0);
        let colors = COLORS.iter().enumerate().map(|(i, (n, _))| Entry::with(MENU_COLOR + i as u32, *n, true, i as u8 == cur && paths.len() == 1)).collect();
        vec![Entry::Sub { text: "Colour label".into(), items: colors }, Entry::item(MENU_TAGS, "Edit tags…"), Entry::item(MENU_NOTE, "Edit note…")]
    }

    /// Handle a label menu id; false when the id is not one of ours.
    pub fn label_menu(&mut self, id: u32) -> bool {
        let paths = self.selected_paths();
        if (MENU_COLOR..MENU_COLOR + COLORS.len() as u32).contains(&id) {
            for p in &paths {
                self.meta.set_color(p, (id - MENU_COLOR) as u8);
            }
            self.save_meta();
            self.invalidate();
            return true;
        }
        match id {
            MENU_TAGS => self.edit_labels(OverlayKind::EditTags),
            MENU_NOTE => self.edit_labels(OverlayKind::EditNote),
            _ => return false,
        }
        true
    }

    pub fn edit_labels(&mut self, kind: OverlayKind) {
        let paths = self.selection_or_current();
        if paths.is_empty() {
            return;
        }
        let first = self.meta.get(&paths[0]).cloned().unwrap_or_default();
        let text = match kind {
            OverlayKind::EditTags => first.tags.join(", "),
            _ => first.note.clone(),
        };
        self.label_targets = paths;
        self.open_overlay(kind);
        crate::edits::set_text(self.edits.field, &text);
        if let Some(o) = self.overlay.as_mut() {
            o.query = text;
        }
    }

    pub fn accept_labels(&mut self, o: &Overlay) {
        let targets = std::mem::take(&mut self.label_targets);
        match o.kind {
            OverlayKind::EditTags => {
                let tags = parse_tags(&o.query);
                for p in &targets {
                    self.meta.set_tags(p, tags.clone());
                }
            }
            OverlayKind::EditNote => {
                for p in &targets {
                    self.meta.set_note(p, &o.query);
                }
            }
            _ => return,
        }
        self.save_meta();
        self.inspector_changed();
        self.invalidate();
    }

    /// A colour dot and tag chips after a name (list rows).
    pub fn paint_label_marks(&mut self, path: &str, x: f32, cy: f32, max_r: f32) {
        let Some(l) = self.meta.get(path).cloned() else { return };
        let p = self.pal;
        let mut x = x;
        if l.color > 0 && x + 10.0 < max_r {
            let c = hex(COLORS[l.color as usize].1);
            self.gfx.circle(x + 5.0, cy, 4.5, c);
            x += 16.0;
        }
        for t in l.tags.iter().take(3) {
            let w = self.gfx.measure(t, Font::Small) + 14.0;
            if x + w > max_r {
                break;
            }
            let r = Rect::new(x, cy - 10.0, w, 20.0);
            self.gfx.round(r, 10.0, p.raised);
            self.gfx.text(t, r, Font::Small, p.text2, Align::Center);
            x += w + 4.0;
        }
        if !l.note.is_empty() && x + 16.0 < max_r {
            self.gfx.glyph(0xE70B, Rect::new(x, cy - 8.0, 16.0, 16.0), Font::IconSmall, p.muted);
        }
    }

    /// Labels block in the details pane. Returns the height used.
    pub fn paint_label_details(&mut self, path: &str, r: Rect) -> f32 {
        let Some(l) = self.meta.get(path).cloned() else { return 0.0 };
        let p = self.pal;
        let mut y = r.y;
        if l.color > 0 {
            self.gfx.circle(r.x + 6.0, y + 10.0, 5.0, hex(COLORS[l.color as usize].1));
            self.gfx.text(COLORS[l.color as usize].0, Rect::new(r.x + 18.0, y, r.w - 18.0, 20.0), Font::Small, p.text2, Align::Left);
            y += 24.0;
        }
        if !l.tags.is_empty() {
            let mut x = r.x;
            for t in &l.tags {
                let w = self.gfx.measure(t, Font::Small) + 16.0;
                if x + w > r.r() {
                    x = r.x;
                    y += 26.0;
                }
                let tr = Rect::new(x, y, w, 22.0);
                self.gfx.round(tr, 11.0, p.raised);
                self.gfx.text(t, tr, Font::Small, p.text, Align::Center);
                x += w + 6.0;
            }
            y += 30.0;
        }
        if !l.note.is_empty() {
            let h = self.gfx.measure_wrapped(&l.note, Font::UiWrap, r.w - 20.0) + 16.0;
            let nr = Rect::new(r.x, y, r.w, h);
            self.gfx.round(nr, 8.0, p.raised);
            self.gfx.text(&l.note, nr.inset(10.0, 8.0), Font::UiWrap, p.text2, Align::Left);
            y += h + 10.0;
        }
        y - r.y
    }

    /// Keep labels with items that were renamed, moved or copied.
    pub fn labels_follow(&mut self, kind: &rivet_win::fileop::Kind, completed: &[(String, String)]) {
        use rivet_win::fileop::Kind;
        let mut changed = false;
        for (from, to) in completed {
            if from.is_empty() || to.is_empty() || self.meta.get(from).is_none() {
                continue;
            }
            match kind {
                Kind::Move | Kind::Rename(_) | Kind::RenameEach(_) => self.meta.moved(from, to),
                Kind::Copy => self.meta.copied(from, to),
                _ => continue,
            }
            changed = true;
        }
        if changed {
            self.save_meta();
        }
    }

    // ---------- compare and sync ----------

    pub fn start_compare(&mut self) {
        let tab = self.ws.tab();
        let paths: Vec<String> = tab.panes.iter().map(|p| p.path().to_string()).collect();
        if paths.len() < 2 || !paths.iter().all(|p| Self::is_fs_path(p)) {
            self.toast("Open two folders side by side first (Split view), then compare them.", false);
            return;
        }
        let (left, right) = (paths[0].clone(), paths[1].clone());
        let token = self.next_token;
        self.next_token += 1;
        self.compare = Some(CompareRun { token, left: left.clone(), right: right.clone(), diffs: Vec::new(), running: true, scroll: 0.0, hide_same: true });
        self.open_overlay(OverlayKind::Compare);
        crate::worker::spawn("rivet-compare", move || {
            let cancel = AtomicBool::new(false);
            let (l, r) = (walk(&left, &cancel), walk(&right, &cancel));
            post(Msg::CompareDone { token, diffs: compare::compare(&l, &r) });
        });
    }

    pub fn on_compare_done(&mut self, token: u64, diffs: Vec<Diff>) {
        if let Some(c) = self.compare.as_mut().filter(|c| c.token == token) {
            c.diffs = diffs;
            c.running = false;
            self.invalidate();
        }
    }

    pub fn compare_action(&mut self, a: u8) {
        let Some(c) = self.compare.as_mut() else { return };
        if a == 9 {
            c.hide_same ^= true;
            self.invalidate();
            return;
        }
        let dir = match a {
            0 => Direction::LeftToRight,
            1 => Direction::RightToLeft,
            _ => Direction::TwoWay,
        };
        let (to_r, to_l) = compare::plan(&c.diffs, dir);
        let (left, right) = (c.left.clone(), c.right.clone());
        let n = to_r.len() + to_l.len();
        if n == 0 {
            self.toast("Nothing to copy: the folders already match.", false);
            return;
        }
        self.close_overlay();
        for (files, from, to) in [(to_r, left.clone(), right.clone()), (to_l, right, left)] {
            // One job per destination folder; subfolders are created first.
            let mut groups: HashMap<String, Vec<String>> = HashMap::new();
            for rel in files {
                let dest = names::parent(&names::join(&to, &rel)).unwrap_or_else(|| to.clone());
                groups.entry(dest).or_default().push(names::join(&from, &rel));
            }
            for (dest, sources) in groups {
                let _ = std::fs::create_dir_all(&dest);
                let label = format!("Syncing {} to {}", rivet_core::format::items(sources.len()), names::leaf(&dest));
                let hwnd = self.hwnd.0 as isize;
                self.start_job(label, rivet_win::fileop::Request { kind: rivet_win::fileop::Kind::Copy, sources, dest: Some(dest), hwnd, rename_on_collision: false }, true, false);
            }
        }
        self.toast(format!("Syncing {}", rivet_core::format::items(n)), false);
    }

    pub fn compare_wheel(&mut self, delta: f32) {
        if let Some(c) = self.compare.as_mut() {
            c.scroll = (c.scroll - delta * 0.6).max(0.0);
            self.invalidate();
        }
    }

    pub fn paint_compare(&mut self) {
        if self.compare.is_none() {
            return;
        }
        let p = self.pal;
        let e = self.anim(self.overlay_since, 0.16);
        self.gfx.fill(Rect::new(0.0, 0.0, self.w, self.h), Rgba(0.0, 0.0, 0.0, 0.45 * e));
        self.hit(Rect::new(0.0, 0.0, self.w, self.h), Hit::OverlayClose);
        let c = self.compare.as_ref().unwrap();
        let (left, right, running, hide_same, scroll) = (c.left.clone(), c.right.clone(), c.running, c.hide_same, c.scroll);
        let rows: Vec<Diff> = c.diffs.iter().filter(|d| !hide_same || d.state != State::Same).cloned().collect();
        let mut counts: HashMap<State, usize> = HashMap::new();
        for d in &c.diffs {
            *counts.entry(d.state).or_default() += 1;
        }
        self.gfx.push_opacity(e);
        let w = (self.w - 80.0).min(980.0);
        let r = Rect::new((self.w - w) / 2.0, 60.0, w, self.h - 110.0);
        self.gfx.round(r, 16.0, p.panel);
        self.gfx.round_stroke(r, 16.0, p.border, 1.0);
        self.hit(r, Hit::Overlay);
        self.gfx.text("Compare and sync", Rect::new(r.x + 22.0, r.y + 14.0, 300.0, 30.0), Font::Title, p.text, Align::Left);
        self.button(Rect::new(r.r() - 48.0, r.y + 12.0, 34.0, 34.0), g::CLOSE, Hit::OverlayClose, true);
        // Folder names, not full paths: two long paths share most of their start and would be
        // cut off before the part that differs.
        let sides = format!("Left: {}   \u{2194}   Right: {}", self.label_for(&left), self.label_for(&right));
        self.gfx.text(&sides, Rect::new(r.x + 22.0, r.y + 46.0, r.w - 44.0, 20.0), Font::Small, p.muted, Align::Left);
        self.gfx.text("Nothing is deleted. Newer files replace older ones.", Rect::new(r.x + 22.0, r.y + 70.0, r.w - 44.0, 20.0), Font::Small, p.muted, Align::Right);
        let summary = if running {
            "Comparing…".to_string()
        } else {
            [State::OnlyLeft, State::OnlyRight, State::NewerLeft, State::NewerRight, State::Different, State::Same]
                .iter()
                .filter_map(|s| counts.get(s).map(|n| format!("{n} {}", s.label().to_lowercase())))
                .collect::<Vec<_>>()
                .join("  ·  ")
        };
        self.gfx.text(if summary.is_empty() { "Both folders are empty." } else { &summary }, Rect::new(r.x + 22.0, r.y + 70.0, (r.w - 44.0) * 0.6, 20.0), Font::Small, p.text2, Align::Left);
        // Actions.
        let mut bx = r.x + 22.0;
        let by = r.b() - 56.0;
        for (i, label) in [(0u8, "Copy left \u{2192} right"), (1, "Copy right \u{2192} left"), (2, "Sync both ways"), (9, if hide_same { "Show identical" } else { "Hide identical" })] {
            let bw = self.gfx.measure(label, Font::UiBold) + 32.0;
            let br = Rect::new(bx, by, bw, 36.0);
            let primary = i == 2;
            let hov = self.hovering(&Hit::CompareAction(i));
            self.gfx.round(br, 9.0, if primary { p.action } else if hov { p.hover.alpha(0.14) } else { p.raised });
            self.gfx.text(label, br, Font::UiBold, if primary { p.on_action } else { p.text }, Align::Center);
            if !running {
                self.hit(br, Hit::CompareAction(i));
            }
            bx += bw + 10.0;
        }
        // Rows.
        let list = Rect::new(r.x + 12.0, r.y + 100.0, r.w - 24.0, by - r.y - 112.0);
        self.gfx.clip(list);
        let mut y = list.y - scroll;
        for d in &rows {
            if y + 30.0 >= list.y && y <= list.b() {
                let (glyph, col) = match d.state {
                    State::OnlyLeft => (0xE76B, p.action),
                    State::OnlyRight => (0xE76C, p.action),
                    State::NewerLeft => (0xE76B, p.warn),
                    State::NewerRight => (0xE76C, p.warn),
                    State::Different => (0xE7BA, p.danger),
                    State::Same => (0xE73E, p.muted),
                };
                self.gfx.glyph(glyph, Rect::new(list.x + 6.0, y, 24.0, 30.0), Font::IconSmall, col);
                self.gfx.text(&d.rel, Rect::new(list.x + 36.0, y, list.w * 0.55, 30.0), Font::Ui, p.text, Align::Left);
                self.gfx.text(d.state.label(), Rect::new(list.x + list.w * 0.6, y, list.w * 0.2, 30.0), Font::Small, col, Align::Left);
                let sizes = format!(
                    "{} | {}",
                    d.left.as_ref().map(|e| rivet_core::format::size_short(e.size)).unwrap_or_else(|| "—".into()),
                    d.right.as_ref().map(|e| rivet_core::format::size_short(e.size)).unwrap_or_else(|| "—".into())
                );
                self.gfx.text(&sizes, Rect::new(list.x + list.w * 0.8, y, list.w * 0.2 - 8.0, 30.0), Font::Small, p.muted, Align::Right);
            }
            y += 30.0;
        }
        self.gfx.unclip();
        let total = rows.len() as f32 * 30.0;
        if let Some(c) = self.compare.as_mut() {
            c.scroll = c.scroll.min((total - list.h).max(0.0));
        }
        self.gfx.pop_opacity();
    }

    // ---------- automation rules ----------

    /// (Re)start the watcher for the saved rules. Each rule acts only on files that arrive
    /// after it is switched on, once their size has stopped changing.
    pub fn start_rules(&mut self) {
        let gen = RULES_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let rules: Vec<(usize, Rule, String)> = self.settings.rules.iter().enumerate().filter(|(_, r)| r.enabled).filter_map(|(i, r)| resolve_folder(&r.folder).map(|f| (i, r.clone(), f))).collect();
        if rules.is_empty() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let _ = stop;
        crate::worker::spawn("rivet-rules", move || {
            let list = |dir: &str| -> HashMap<String, u64> {
                let mut m = HashMap::new();
                rivet_win::fs::for_each(dir, |fd| {
                    if fd.dwFileAttributes & 0x10 == 0 {
                        let size = ((fd.nFileSizeHigh as u64) << 32) | fd.nFileSizeLow as u64;
                        m.insert(rivet_win::from_wide(&fd.cFileName), size);
                    }
                    true
                });
                m
            };
            let folders: HashSet<String> = rules.iter().map(|r| r.2.clone()).collect();
            let mut seen: HashMap<String, HashMap<String, u64>> = folders.iter().map(|f| (f.clone(), list(f))).collect();
            let mut pending: HashMap<(String, String), u64> = HashMap::new();
            while RULES_GEN.load(Ordering::SeqCst) == gen {
                std::thread::sleep(std::time::Duration::from_secs(3));
                for f in &folders {
                    let now = list(f);
                    let old = seen.get(f).cloned().unwrap_or_default();
                    for (name, size) in &now {
                        if old.contains_key(name) && !pending.contains_key(&(f.clone(), name.clone())) {
                            continue;
                        }
                        // Wait until the size holds still between two looks (downloads finish).
                        let k = (f.clone(), name.clone());
                        match pending.get(&k) {
                            Some(s) if s == size => {
                                pending.remove(&k);
                                let lower = name.to_lowercase();
                                if lower.ends_with(".crdownload") || lower.ends_with(".part") || lower.ends_with(".tmp") && !rules.iter().any(|r| r.1.patterns.iter().any(|p| p.contains("tmp"))) {
                                    continue;
                                }
                                if let Some((i, _, _)) = rules.iter().find(|(_, r, rf)| rf.eq_ignore_ascii_case(f) && r.matches(name)) {
                                    post(Msg::RuleHit { rule: *i, path: names::join(f, name) });
                                }
                            }
                            _ => {
                                pending.insert(k, *size);
                            }
                        }
                    }
                    pending.retain(|(pf, n), _| pf != f || now.contains_key(n));
                    seen.insert(f.clone(), now);
                }
            }
        });
    }

    pub fn on_rule_hit(&mut self, rule: usize, path: String) {
        let Some(r) = self.settings.rules.get(rule).cloned() else { return };
        if !rivet_win::fs::exists(&path) {
            return;
        }
        let name = names::leaf(&path).to_string();
        match &r.action {
            Action::Move(d) | Action::Copy(d) => {
                let Some(dest) = resolve_folder(d) else {
                    self.toast(format!("Rule skipped: can't find {d}"), true);
                    return;
                };
                let _ = std::fs::create_dir_all(&dest);
                let mv = matches!(r.action, Action::Move(_));
                let hwnd = self.hwnd.0 as isize;
                let req = rivet_win::fileop::Request { kind: if mv { rivet_win::fileop::Kind::Move } else { rivet_win::fileop::Kind::Copy }, sources: vec![path], dest: Some(dest.clone()), hwnd, rename_on_collision: true };
                self.start_job(format!("Rule: {} {name}", if mv { "moving" } else { "copying" }), req, true, false);
                self.toast(format!("Rule {} \u{201C}{name}\u{201D} to {}", if mv { "moved" } else { "copied" }, names::leaf(&dest)), false);
            }
            Action::Tag(t) => {
                let mut tags = self.meta.get(&path).map(|l| l.tags.clone()).unwrap_or_default();
                if !tags.iter().any(|x| x.eq_ignore_ascii_case(t)) {
                    tags.push(t.clone());
                }
                self.meta.set_tags(&path, tags);
                self.save_meta();
                self.invalidate();
            }
            Action::Color(c) => {
                self.meta.set_color(&path, *c);
                self.save_meta();
                self.invalidate();
            }
        }
    }

    pub fn add_rule(&mut self, text: &str) {
        match rivet_core::rules::parse(text) {
            Ok(r) => {
                if resolve_folder(&r.folder).is_none() {
                    self.toast(format!("Can't find the folder \u{201C}{}\u{201D}", r.folder), true);
                    return;
                }
                self.settings.rules.push(r);
                self.settings_dirty = true;
                self.save_settings();
                self.start_rules();
                self.toast("Rule added", false);
            }
            Err(e) => self.toast(e, true),
        }
        self.invalidate();
    }

    pub fn remove_rule(&mut self, i: usize) {
        if i < self.settings.rules.len() {
            self.settings.rules.remove(i);
            self.settings_dirty = true;
            self.save_settings();
            self.start_rules();
            self.invalidate();
        }
    }
}
