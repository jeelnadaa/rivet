//! Your own groups in the navigation pane: any files and folders, gathered under a name you
//! choose ("Client work", "Taxes 2026", ...). Pins without a group sit at the top as before.

use crate::app::{App, Modal, OverlayKind};
use rivet_core::names;
use rivet_win::menu::Entry;

/// Path prefix of a group's header row in the tree (not a location).
pub const GROUP_PREFIX: &str = "rivet:group:";

const ID_ADD_HERE: u32 = 1;
const ID_RENAME: u32 = 2;
const ID_REMOVE: u32 = 3;
const ID_NEW: u32 = 4;
const ID_UP: u32 = 5;
const ID_DOWN: u32 = 6;
/// "Move to <group>" entries: MOVE_BASE + group index.
pub const MOVE_BASE: u32 = 3400;
pub const MOVE_NEW: u32 = 3399;
pub const MOVE_OUT: u32 = 3398;

pub fn group_of_path(p: &str) -> Option<&str> {
    p.strip_prefix(GROUP_PREFIX)
}

impl App {
    /// Right-click on a group header.
    pub fn group_menu(&mut self, pt: windows::Win32::Foundation::POINT, group: String) {
        let i = self.settings.pin_groups.iter().position(|g| *g == group).unwrap_or(0);
        let n = self.settings.pin_groups.len();
        let mut entries = vec![Entry::item(ID_ADD_HERE, "Add a file or folder here…"), Entry::Separator, Entry::item(ID_RENAME, "Rename group…")];
        if i > 0 {
            entries.push(Entry::item(ID_UP, "Move up"));
        }
        if i + 1 < n {
            entries.push(Entry::item(ID_DOWN, "Move down"));
        }
        entries.push(Entry::item(ID_REMOVE, "Remove group (keeps the files)"));
        entries.push(Entry::Separator);
        entries.push(Entry::item(ID_NEW, "New group…"));
        self.modals.push(Modal::Menu {
            pt,
            entries,
            then: Box::new(move |app, id| match id {
                ID_ADD_HERE => app.ask_add_pin(Some(group.clone())),
                ID_RENAME => app.ask_group_name(Some(group.clone()), None),
                ID_REMOVE => app.remove_group(&group),
                ID_NEW => app.ask_group_name(None, None),
                ID_UP | ID_DOWN => {
                    let g = &mut app.settings.pin_groups;
                    if let Some(i) = g.iter().position(|x| *x == group) {
                        let j = if id == ID_UP { i.saturating_sub(1) } else { (i + 1).min(g.len() - 1) };
                        g.swap(i, j);
                    }
                    app.settings_dirty = true;
                    app.rebuild_nav();
                }
                _ => {}
            }),
        });
        self.invalidate();
    }

    /// Right-click on the "Add a file or folder" row.
    pub fn add_row_menu(&mut self, pt: windows::Win32::Foundation::POINT) {
        let entries = vec![Entry::item(1, "Add a file or folder…"), Entry::item(2, "New group…")];
        self.modals.push(Modal::Menu {
            pt,
            entries,
            then: Box::new(|app, id| match id {
                1 => app.ask_add_pin(None),
                2 => app.ask_group_name(None, None),
                _ => {}
            }),
        });
        self.invalidate();
    }

    /// "Move to group" entries for a pinned item's menu.
    pub fn group_entries(&self, path: &str) -> Vec<Entry> {
        let Some(pin) = self.settings.pins.iter().find(|p| p.path.eq_ignore_ascii_case(path)) else { return Vec::new() };
        let mut items: Vec<Entry> = self
            .settings
            .pin_groups
            .iter()
            .enumerate()
            .filter(|(_, g)| **g != pin.group)
            .map(|(i, g)| Entry::item(MOVE_BASE + i as u32, g.clone()))
            .collect();
        if !items.is_empty() {
            items.push(Entry::Separator);
        }
        items.push(Entry::item(MOVE_NEW, "New group…"));
        let mut out = vec![Entry::Sub { text: "Move to group".into(), items }];
        if !pin.group.is_empty() {
            out.push(Entry::item(MOVE_OUT, "Take out of the group"));
        }
        out
    }

    /// Handle an id from `group_entries`. Returns true when it was one.
    pub fn group_entry_chosen(&mut self, id: u32, path: &str) -> bool {
        match id {
            MOVE_NEW => self.ask_group_name(None, Some(path.to_string())),
            MOVE_OUT => self.move_pin(path, ""),
            id if id >= MOVE_BASE && id < MOVE_BASE + 200 => {
                if let Some(g) = self.settings.pin_groups.get((id - MOVE_BASE) as usize).cloned() {
                    self.move_pin(path, &g);
                }
            }
            _ => return false,
        }
        true
    }

    pub fn move_pin(&mut self, path: &str, group: &str) {
        if let Some(p) = self.settings.pins.iter_mut().find(|p| p.path.eq_ignore_ascii_case(path)) {
            p.group = group.to_string();
        }
        if !group.is_empty() {
            self.nav_expanded.insert(crate::app::vk(&format!("{GROUP_PREFIX}{group}")));
        }
        self.settings_dirty = true;
        self.rebuild_nav();
        self.invalidate();
    }

    fn remove_group(&mut self, group: &str) {
        self.settings.pin_groups.retain(|g| g != group);
        for p in self.settings.pins.iter_mut().filter(|p| p.group == group) {
            p.group.clear();
        }
        self.settings_dirty = true;
        self.rebuild_nav();
        self.toast(format!("Removed the group {group}. Its items moved to the top of the pane."), false);
    }

    pub fn ask_add_pin(&mut self, group: Option<String>) {
        self.pin_group_target = group.unwrap_or_default();
        self.open_overlay(OverlayKind::AddPin);
    }

    /// New group (`old` None) or rename; `then_move` puts that pinned item in the new group.
    pub fn ask_group_name(&mut self, old: Option<String>, then_move: Option<String>) {
        self.pin_group_target = old.clone().unwrap_or_default();
        self.pin_move_pending = then_move;
        self.open_overlay(OverlayKind::GroupName);
        if let Some(o) = old {
            crate::edits::set_text(self.edits.field, &o);
            crate::edits::focus_select_all(self.edits.field);
        }
    }

    /// Enter in the group name box.
    pub fn group_name_entered(&mut self, text: &str) {
        let name = text.trim().to_string();
        if name.is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.pin_group_target);
        if self.settings.pin_groups.iter().any(|g| g.eq_ignore_ascii_case(&name) && !g.eq_ignore_ascii_case(&old)) {
            self.toast(format!("There is already a group called {name}."), true);
            return;
        }
        if old.is_empty() {
            self.settings.pin_groups.push(name.clone());
            self.nav_expanded.insert(crate::app::vk(&format!("{GROUP_PREFIX}{name}")));
            self.toast(format!("Made the group {name}. Right-click it to add files and folders."), false);
        } else {
            for g in self.settings.pin_groups.iter_mut().filter(|g| **g == old) {
                *g = name.clone();
            }
            for p in self.settings.pins.iter_mut().filter(|p| p.group == old) {
                p.group = name.clone();
            }
            if self.nav_expanded.remove(&crate::app::vk(&format!("{GROUP_PREFIX}{old}"))) {
                self.nav_expanded.insert(crate::app::vk(&format!("{GROUP_PREFIX}{name}")));
            }
        }
        if let Some(p) = self.pin_move_pending.take() {
            self.move_pin(&p, &name);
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

    /// Add a file or folder to the pane (or move it into `group` if it is there already).
    pub fn pin_path(&mut self, path: &str, group: &str) {
        let label = names::leaf(path).to_string();
        if self.settings.is_pinned(path) {
            self.move_pin(path, group);
        } else {
            self.settings.pins.push(rivet_core::settings::Pin { path: path.to_string(), label: label.clone(), group: group.to_string() });
            if !group.is_empty() {
                self.nav_expanded.insert(crate::app::vk(&format!("{GROUP_PREFIX}{group}")));
            }
        }
        self.settings_dirty = true;
        self.rebuild_nav();
        let where_ = if group.is_empty() { "the navigation pane".to_string() } else { group.to_string() };
        self.toast(format!("Added {label} to {where_}"), false);
    }
}
