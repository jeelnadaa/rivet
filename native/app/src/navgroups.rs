//! Your own groups in the navigation pane: any files and folders, gathered under names you
//! choose, nested up to MAX_DEPTH levels ("Work / Client A / Invoices"). A group is stored as
//! its full path with '/' between levels; pins without a group sit at the top of the pane.

use crate::app::{vk, App, Modal, NavIcon, NavNode, OverlayKind, ADD_PIN};
use rivet_core::names;
use rivet_win::menu::Entry;

/// Path prefix of a group's header row in the tree (not a location).
pub const GROUP_PREFIX: &str = "rivet:group:";
/// The empty part of the navigation pane (right-click and drop target).
pub const NAV_BLANK: &str = "rivet:nav-blank";
/// Deepest nesting allowed (a group inside a group inside ...).
pub const MAX_DEPTH: usize = 5;

const ID_ADD_HERE: u32 = 3381;
const ID_RENAME: u32 = 3382;
const ID_REMOVE: u32 = 3383;
const ID_NEW: u32 = 3384;
const ID_UP: u32 = 3385;
const ID_DOWN: u32 = 3386;
const ID_SUB: u32 = 3387;
const ID_OUT: u32 = 3388;
/// "Move to group" entries on a pinned item: MOVE_BASE + group index.
pub const MOVE_BASE: u32 = 3400;
pub const MOVE_NEW: u32 = 3399;
pub const MOVE_OUT: u32 = 3398;
/// "Add to navigation pane" entries on any file or folder: ADD_BASE + group index.
pub const ADD_BASE: u32 = 3700;
pub const ADD_TOP: u32 = 3697;
pub const ADD_NEW: u32 = 3696;
pub const ADD_REMOVE: u32 = 3695;

pub fn group_of_path(p: &str) -> Option<&str> {
    p.strip_prefix(GROUP_PREFIX)
}

pub fn group_key(g: &str) -> String {
    format!("{GROUP_PREFIX}{g}")
}

pub fn leaf(g: &str) -> &str {
    g.rsplit('/').next().unwrap_or(g)
}

pub fn parent(g: &str) -> &str {
    g.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}

pub fn depth(g: &str) -> usize {
    if g.is_empty() {
        0
    } else {
        g.matches('/').count() + 1
    }
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}/{name}")
    }
}

/// `g` is `root` or inside it.
fn within(g: &str, root: &str) -> bool {
    g == root || g.starts_with(&format!("{root}/"))
}

/// How a group shows in menus: "Work › Client A".
pub fn display(g: &str) -> String {
    g.replace('/', " › ")
}

impl App {
    // ---------- the tree ----------

    /// The groups under `parent` ("" = top level), with their contents when open.
    pub fn push_groups(&mut self, out: &mut Vec<NavNode>, parent_group: &str, depth_: u32) {
        let groups: Vec<String> = self.settings.pin_groups.iter().filter(|g| parent(g) == parent_group).cloned().collect();
        for g in groups {
            let key = group_key(&g);
            let open = self.nav_expanded.contains(&vk(&key));
            out.push(NavNode { path: key, label: leaf(&g).to_string(), depth: depth_, expandable: true, expanded: open, icon: NavIcon::Known(0xF168), section: false });
            if open {
                self.push_groups(out, &g, depth_ + 1);
                for p in self.settings.pins.clone().into_iter().filter(|p| p.group == g) {
                    let label = if p.label.is_empty() { names::leaf(&p.path).to_string() } else { p.label.clone() };
                    if rivet_win::fs::is_dir(&p.path) {
                        self.push_tree_pub(out, &p.path, label, depth_ + 1);
                    } else {
                        out.push(NavNode { path: p.path.clone(), label, depth: depth_ + 1, expandable: false, expanded: false, icon: NavIcon::File, section: false });
                    }
                }
            }
        }
    }

    /// Where something dropped on tree row `path` goes: a group, or "" for the top.
    pub fn nav_drop_group(&self, path: &str) -> Option<String> {
        if let Some(g) = group_of_path(path) {
            return Some(g.to_string());
        }
        if path == ADD_PIN || path == NAV_BLANK {
            return Some(String::new());
        }
        None
    }

    /// The group a pinned item sits in (for drops on rows inside a group).
    pub fn pinned_group_of(&self, path: &str) -> Option<String> {
        self.settings.pins.iter().find(|p| p.path.eq_ignore_ascii_case(path)).map(|p| p.group.clone())
    }

    /// Files dropped on a group, on "Add a file or folder" or on the empty pane: pin them there.
    pub fn drop_on_nav(&mut self, target: &str, paths: Vec<String>) {
        let Some(g) = self.nav_drop_group(target) else { return };
        let n = paths.len();
        for p in &paths {
            self.pin_quiet(p, &g);
        }
        self.settings_dirty = true;
        self.rebuild_nav();
        let what = if n == 1 { names::leaf(&paths[0]).to_string() } else { format!("{n} items") };
        let place = if g.is_empty() { "the navigation pane".to_string() } else { display(&g) };
        self.toast(format!("Added {what} to {place}"), false);
    }

    // ---------- menus ----------

    /// Right-click on a group header.
    pub fn group_menu(&mut self, pt: windows::Win32::Foundation::POINT, group: String) {
        let sibs: Vec<String> = self.settings.pin_groups.iter().filter(|g| parent(g) == parent(&group)).cloned().collect();
        let i = sibs.iter().position(|g| *g == group).unwrap_or(0);
        let mut entries = vec![Entry::item(ID_ADD_HERE, "Add a file or folder here…")];
        if depth(&group) < MAX_DEPTH {
            entries.push(Entry::item(ID_SUB, "New group inside…"));
        }
        entries.push(Entry::Separator);
        entries.push(Entry::item(ID_RENAME, "Rename group…"));
        if i > 0 {
            entries.push(Entry::item(ID_UP, "Move up"));
        }
        if i + 1 < sibs.len() {
            entries.push(Entry::item(ID_DOWN, "Move down"));
        }
        if !parent(&group).is_empty() {
            entries.push(Entry::item(ID_OUT, format!("Move out of {}", leaf(parent(&group)))));
        }
        entries.push(Entry::item(ID_REMOVE, "Remove group (keeps its items)"));
        entries.push(Entry::Separator);
        entries.push(Entry::item(ID_NEW, "New group…"));
        self.modals.push(Modal::Menu {
            pt,
            entries,
            then: Box::new(move |app, id| match id {
                ID_ADD_HERE => app.ask_add_pin(Some(group.clone())),
                ID_SUB => app.ask_group_name(None, Vec::new(), group.clone()),
                ID_RENAME => app.ask_group_name(Some(group.clone()), Vec::new(), String::new()),
                ID_REMOVE => app.remove_group(&group),
                ID_NEW => app.ask_group_name(None, Vec::new(), String::new()),
                ID_OUT => {
                    let gp = parent(parent(&group)).to_string();
                    app.move_group(&group, &gp);
                }
                ID_UP | ID_DOWN => app.swap_sibling(&group, id == ID_UP),
                _ => {}
            }),
        });
        self.invalidate();
    }

    /// Right-click on "Add a file or folder" or on the empty part of the pane.
    pub fn add_row_menu(&mut self, pt: windows::Win32::Foundation::POINT) {
        let mut entries = vec![Entry::item(3391, "Add a file or folder…"), Entry::item(3392, "New group…")];
        let cur = self.cur_path();
        if Self::is_fs_path(&cur) && !self.settings.is_pinned(&cur) {
            entries.push(Entry::Separator);
            entries.push(Entry::item(3393, format!("Add the open folder ({})", names::leaf(&cur))));
        }
        self.modals.push(Modal::Menu {
            pt,
            entries,
            then: Box::new(move |app, id| match id {
                3391 => app.ask_add_pin(None),
                3392 => app.ask_group_name(None, Vec::new(), String::new()),
                3393 => app.pin_path(&cur, ""),
                _ => {}
            }),
        });
        self.invalidate();
    }

    /// "Add to navigation pane ▸" for any files and folders: the top, every group, a new group.
    pub fn add_to_entries(&self, paths: &[String]) -> Vec<Entry> {
        let paths: Vec<&String> = paths.iter().filter(|p| Self::is_fs_path(p)).collect();
        if paths.is_empty() {
            return Vec::new();
        }
        let mut items = vec![Entry::item(ADD_TOP, "Top of the pane")];
        for (i, g) in self.settings.pin_groups.iter().enumerate() {
            let indent = "    ".repeat(depth(g).saturating_sub(1));
            items.push(Entry::item(ADD_BASE + i as u32, format!("{indent}{}", leaf(g))));
        }
        items.push(Entry::Separator);
        items.push(Entry::item(ADD_NEW, "New group…"));
        let mut out = vec![Entry::Sub { text: "Add to navigation pane".into(), items }];
        if paths.iter().all(|p| self.settings.is_pinned(p)) {
            out.push(Entry::item(ADD_REMOVE, "Remove from navigation pane"));
        }
        out
    }

    /// Handle an id from `add_to_entries` or `group_entries`. Returns true when it was one.
    pub fn add_to_chosen(&mut self, id: u32, paths: &[String]) -> bool {
        let paths: Vec<String> = paths.iter().filter(|p| Self::is_fs_path(p)).cloned().collect();
        match id {
            ADD_TOP | MOVE_OUT => self.drop_on_nav(ADD_PIN, paths),
            ADD_NEW | MOVE_NEW => self.ask_group_name(None, paths, String::new()),
            ADD_REMOVE => {
                self.settings.pins.retain(|p| !paths.iter().any(|x| x.eq_ignore_ascii_case(&p.path)));
                self.settings_dirty = true;
                self.rebuild_nav();
            }
            id if (ADD_BASE..ADD_BASE + 500).contains(&id) || (MOVE_BASE..MOVE_BASE + 250).contains(&id) => {
                let i = if id >= ADD_BASE { id - ADD_BASE } else { id - MOVE_BASE } as usize;
                if let Some(g) = self.settings.pin_groups.get(i).cloned() {
                    self.drop_on_nav(&group_key(&g), paths);
                }
            }
            _ => return false,
        }
        true
    }

    /// "Move to group" for an item already in the pane.
    pub fn group_entries(&self, path: &str) -> Vec<Entry> {
        let Some(pin) = self.settings.pins.iter().find(|p| p.path.eq_ignore_ascii_case(path)) else { return Vec::new() };
        let mut items: Vec<Entry> = Vec::new();
        for (i, g) in self.settings.pin_groups.iter().enumerate() {
            if *g != pin.group {
                let indent = "    ".repeat(depth(g).saturating_sub(1));
                items.push(Entry::item(MOVE_BASE + i as u32, format!("{indent}{}", leaf(g))));
            }
        }
        if !items.is_empty() {
            items.push(Entry::Separator);
        }
        items.push(Entry::item(MOVE_NEW, "New group…"));
        let mut out = vec![Entry::Sub { text: "Move to group".into(), items }];
        if !pin.group.is_empty() {
            out.push(Entry::item(MOVE_OUT, "Move to the top of the pane"));
        }
        out
    }

    // ---------- changes ----------

    fn swap_sibling(&mut self, group: &str, up: bool) {
        let gs = &mut self.settings.pin_groups;
        let Some(i) = gs.iter().position(|g| g == group) else { return };
        let p = parent(group).to_string();
        let j = if up { (0..i).rev().find(|&j| parent(&gs[j]) == p) } else { (i + 1..gs.len()).find(|&j| parent(&gs[j]) == p) };
        if let Some(j) = j {
            gs.swap(i, j);
        }
        self.settings_dirty = true;
        self.rebuild_nav();
    }

    /// Give a group (and everything inside it) a new full path.
    fn rename_tree(&mut self, old: &str, new: &str) {
        let re = |g: &str| -> String { format!("{new}{}", &g[old.len()..]) };
        for g in self.settings.pin_groups.iter_mut().filter(|g| within(g, old)) {
            let was = g.clone();
            *g = re(&was);
            if self.nav_expanded.remove(&vk(&group_key(&was))) {
                self.nav_expanded.insert(vk(&group_key(g)));
            }
        }
        for p in self.settings.pins.iter_mut().filter(|p| within(&p.group, old)) {
            p.group = re(&p.group);
        }
    }

    /// Put `group` inside `into` ("" = top level). Refused into itself, past MAX_DEPTH, or
    /// where a group of that name already is.
    pub fn move_group(&mut self, group: &str, into: &str) -> bool {
        if within(into, group) || parent(group) == into {
            return false;
        }
        let new = join(into, leaf(group));
        let deepest = self.settings.pin_groups.iter().filter(|g| within(g, group)).map(|g| depth(g)).max().unwrap_or(1);
        if depth(into) + deepest - depth(group) + 1 > MAX_DEPTH {
            self.toast(format!("Groups can be nested {MAX_DEPTH} levels deep."), true);
            return false;
        }
        if self.settings.pin_groups.iter().any(|g| g.eq_ignore_ascii_case(&new)) {
            self.toast(format!("{} already has a group called {}.", if into.is_empty() { "The pane" } else { leaf(into) }, leaf(group)), true);
            return false;
        }
        // Keep the moved group's place in the list after its new parent's other groups.
        self.rename_tree(group, &new);
        if !into.is_empty() {
            self.nav_expanded.insert(vk(&group_key(into)));
        }
        self.settings_dirty = true;
        self.rebuild_nav();
        self.invalidate();
        true
    }

    fn open_group_chain(&mut self, group: &str) {
        let mut g = group.to_string();
        while !g.is_empty() {
            self.nav_expanded.insert(vk(&group_key(&g)));
            g = parent(&g).to_string();
        }
    }

    fn remove_group(&mut self, group: &str) {
        let up = parent(group).to_string();
        // Its items and groups move up one level.
        for p in self.settings.pins.iter_mut().filter(|p| p.group == group) {
            p.group = up.clone();
        }
        let kids: Vec<String> = self.settings.pin_groups.iter().filter(|g| parent(g) == group).cloned().collect();
        self.settings.pin_groups.retain(|g| g != group);
        for k in kids {
            let target = join(&up, leaf(&k));
            if self.settings.pin_groups.iter().any(|g| *g == target) {
                // A group of that name is already there: merge into it.
                self.rename_tree(&k, &target);
                let mut seen = std::collections::HashSet::new();
                self.settings.pin_groups.retain(|g| seen.insert(g.clone()));
            } else {
                self.rename_tree(&k, &target);
            }
        }
        self.settings_dirty = true;
        self.rebuild_nav();
        let place = if up.is_empty() { "the top of the pane".to_string() } else { leaf(&up).to_string() };
        self.toast(format!("Removed the group {}. Its items moved to {place}.", leaf(group)), false);
    }

    pub fn ask_add_pin(&mut self, group: Option<String>) {
        self.pin_group_target = group.unwrap_or_default();
        self.open_overlay(OverlayKind::AddPin);
    }

    /// New group inside `parent_group` (`old` None) or rename `old`; `then_add` go in the new group.
    pub fn ask_group_name(&mut self, old: Option<String>, then_add: Vec<String>, parent_group: String) {
        self.pin_group_target = old.clone().unwrap_or_default();
        self.pin_group_parent = parent_group;
        self.pin_move_pending = then_add;
        self.open_overlay(OverlayKind::GroupName);
        if let Some(o) = old {
            crate::edits::set_text(self.edits.field, leaf(&o));
            crate::edits::focus_select_all(self.edits.field);
        }
    }

    /// Enter in the group name box.
    pub fn group_name_entered(&mut self, text: &str) {
        let name = text.trim().replace('/', "-");
        if name.is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.pin_group_target);
        let parent_group = std::mem::take(&mut self.pin_group_parent);
        let full = if old.is_empty() { join(&parent_group, &name) } else { join(parent(&old), &name) };
        if self.settings.pin_groups.iter().any(|g| g.eq_ignore_ascii_case(&full) && !g.eq_ignore_ascii_case(&old)) {
            self.toast(format!("There is already a group called {name} there."), true);
            return;
        }
        if old.is_empty() {
            // After its parent's other groups.
            let at = self.settings.pin_groups.iter().rposition(|g| within(g, &parent_group) && !parent_group.is_empty()).map(|i| i + 1).unwrap_or(self.settings.pin_groups.len());
            self.settings.pin_groups.insert(at, full.clone());
            self.open_group_chain(&full);
            if self.pin_move_pending.is_empty() {
                self.toast(format!("Made the group {name}. Right-click it, or drop files on it, to add items."), false);
            }
        } else {
            self.rename_tree(&old, &full);
        }
        let pending = std::mem::take(&mut self.pin_move_pending);
        if !pending.is_empty() {
            self.drop_on_nav(&group_key(&full), pending);
        }
        self.settings_dirty = true;
        self.rebuild_nav();
    }

    /// Pin the file or folder typed in the Add box (into `pin_group_target`).
    pub fn add_pin_from(&mut self, text: &str) {
        let group = std::mem::take(&mut self.pin_group_target);
        let t = text.trim().trim_matches('"');
        if t.is_empty() {
            return;
        }
        let path = self.resolve_input(t).unwrap_or_else(|| t.to_string());
        if !rivet_win::fs::exists(&path) {
            self.toast(format!("Windows can't find '{t}'."), true);
            return;
        }
        self.pin_path(&path, &group);
    }

    fn pin_quiet(&mut self, path: &str, group: &str) {
        if self.settings.is_pinned(path) {
            if let Some(p) = self.settings.pins.iter_mut().find(|p| p.path.eq_ignore_ascii_case(path)) {
                p.group = group.to_string();
            }
        } else {
            let label = names::leaf(path).to_string();
            self.settings.pins.push(rivet_core::settings::Pin { path: path.to_string(), label, group: group.to_string() });
        }
        self.open_group_chain(group);
    }

    /// Add a file or folder to the pane (or move it into `group` if it is there already).
    pub fn pin_path(&mut self, path: &str, group: &str) {
        self.drop_on_nav(&if group.is_empty() { ADD_PIN.to_string() } else { group_key(group) }, vec![path.to_string()]);
    }
}
