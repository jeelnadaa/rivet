//! Context menus, command-bar menus, overlays (palette, settings, help, batch rename),
//! storage sizing, Recycle Bin actions and undo/redo execution.

use crate::app::*;
use crate::worker::{self, post, Msg};
use rivet_core::commands::Cmd;
use rivet_core::journal::Op;
use rivet_core::names;
use rivet_core::settings::{StartLocation, ViewMode};
use rivet_core::sort::{Column, GroupBy};
use rivet_core::{Item, ItemKind};
use rivet_win::fileop::{Kind as OpKind, Request};
use rivet_win::menu::{Choice, Entry};
use rivet_win::shell::{self, RECYCLE_BIN, THIS_PC};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use windows::Win32::Foundation::{HWND, POINT};

// Menu id ranges. Commands use 1..=255 (index into COMMANDS + 1).
pub const MENU_VIEW: u32 = 300;
pub const MENU_SORT: u32 = 320;
pub const MENU_GROUP: u32 = 340;
pub const MENU_ASC: u32 = 360;
pub const MENU_DESC: u32 = 361;
pub const MENU_COLS: u32 = 380;
pub const MENU_RESTORE: u32 = 400;
pub const MENU_NEW_TXT: u32 = 401;
pub const MENU_NEW_ZIP: u32 = 402;
pub const MENU_STATUS: u32 = 403;
pub const MENU_COMPACT: u32 = 404;
pub const MENU_TAB_DUP: u32 = 410;
pub const MENU_TAB_WINDOW: u32 = 411;
pub const MENU_TAB_CLOSE: u32 = 412;
pub const MENU_TAB_OTHERS: u32 = 413;
pub const MENU_TAB_RIGHT: u32 = 414;
pub const MENU_HISTORY: u32 = 500;
pub const MENU_OPENWITH: u32 = 700;
pub const MENU_GO: u32 = 1000;
pub const MENU_GO_MAX: u32 = 3000;

pub fn cmd_id(c: Cmd) -> u32 {
    rivet_core::commands::COMMANDS.iter().position(|e| e.cmd == c).map(|i| i as u32 + 1).unwrap_or(0)
}

pub fn cmd_from_id(id: u32) -> Option<Cmd> {
    if id == 0 || id > 255 {
        return None;
    }
    rivet_core::commands::COMMANDS.get(id as usize - 1).map(|e| e.cmd)
}

fn sub(entries: Vec<Entry>, name: &str) -> Vec<Entry> {
    entries.into_iter().find_map(|e| if let Entry::Sub { text, items } = e { (text == name).then_some(items) } else { None }).unwrap_or_default()
}

impl App {
    pub fn fit_columns(&mut self) {
        let key = self.key();
        let Some(v) = self.views.get(&key) else { return };
        let sample: Vec<Item> = v.order.iter().take(3000).map(|&i| v.items[i].clone()).collect();
        let cols: Vec<Column> = v.fv.columns.iter().filter(|c| c.visible).map(|c| c.column).collect();
        let show_ext = self.settings.show_extensions;
        let mut widths = Vec::new();
        for c in cols {
            let mut w = self.gfx.measure(c.label(), crate::gfx::Font::UiBold) + 36.0;
            for it in &sample {
                let t = crate::paint::cell_text(it, c, show_ext, &self.sizes);
                let extra = if c == Column::Name { 48.0 } else { 22.0 };
                w = w.max(self.gfx.measure(&t, crate::gfx::Font::Ui) + extra);
            }
            widths.push((c, w.min(900.0)));
        }
        if let Some(v) = self.views.get_mut(&key) {
            for (c, w) in widths {
                if let Some(s) = v.fv.columns.iter_mut().find(|s| s.column == c) {
                    s.width = w;
                }
            }
            v.dirty = true;
        }
        self.remember_view();
    }

    /// Storage view: compute every subfolder's size so Size sorts by real usage.
    pub fn size_children(&mut self) {
        let folders: Vec<String> = self.view().map(|v| v.items.iter().filter(|i| i.kind == ItemKind::Folder).map(|i| i.path.clone()).collect()).unwrap_or_default();
        for f in folders {
            let cancel = Arc::new(AtomicBool::new(false));
            worker::spawn("rivet-size", move || {
                let (b, fl, d) = rivet_win::fs::folder_size(&f, &cancel);
                post(Msg::FolderSize { path: f, bytes: b, files: fl, folders: d });
            });
        }
    }

    pub fn on_folder_size(&mut self, path: String, bytes: u64, files: u64, folders: u64) {
        if path == self.inspector.path {
            self.inspector.size = Some((bytes, files, folders));
        }
        self.sizes.insert(path.to_lowercase(), bytes);
        self.invalidate();
    }

    // ---------- context menus ----------

    /// The item menu, built for what was clicked: a drive, a folder, a file of a given type,
    /// several items, an entry on Home or This PC, an item inside a ZIP or in the Recycle Bin.
    pub fn own_item_entries(&self, paths: &[String]) -> Vec<Entry> {
        use crate::explorer::*;
        let mut e = Vec::new();
        let cur = self.cur_path();
        if cur == RECYCLE_BIN {
            e.push(Entry::item(MENU_RESTORE, "Restore"));
            e.push(Entry::item(cmd_id(Cmd::Cut), "Cut\tCtrl+X"));
            e.push(Entry::item(cmd_id(Cmd::DeletePermanently), "Delete permanently\tShift+Del"));
            e.push(Entry::Separator);
            e.push(Entry::item(cmd_id(Cmd::Properties), "Properties\tAlt+Enter"));
            return e;
        }
        let items: Vec<Item> = self.view().map(|v| v.selected_items().into_iter().cloned().collect()).unwrap_or_default();
        let items: Vec<Item> = if items.len() == paths.len() { items } else { paths.iter().filter_map(|p| rivet_win::fs::stat(p)).collect() };
        let n = paths.len();
        let one = n == 1;
        let first = items.first().cloned();
        let is_dir = |i: &Item| i.is_container() && i.kind != ItemKind::Drive;
        let all_drives = !items.is_empty() && items.iter().all(|i| i.kind == ItemKind::Drive || (i.path.len() <= 3 && i.path.ends_with(":\\")));
        let all_dirs = !items.is_empty() && items.iter().all(|i| is_dir(i));
        let all_files = !items.is_empty() && items.iter().all(|i| !i.is_container());
        let virtual_items = paths.iter().any(|p| !Self::is_fs_path(p)) || items.iter().any(|i| i.kind == ItemKind::Virtual);
        let in_zip = cur.to_lowercase().contains(".zip");
        let writable = self.can_write_here();
        let home = cur == rivet_win::shell::HOME;
        let section = first.as_ref().and_then(|i| i.type_name.clone()).unwrap_or_default();

        // Network computers, libraries and other Shell items: Windows' own entries follow.
        if virtual_items {
            e.push(Entry::item(cmd_id(Cmd::Open), "Open\tEnter"));
            if one && first.as_ref().map(|i| i.is_container()).unwrap_or(false) {
                e.push(Entry::item(cmd_id(Cmd::OpenInNewTab), "Open in new tab"));
            }
            return e;
        }

        // Drives (This PC, the tree): drive commands, never Cut/Delete/Rename.
        if all_drives {
            e.push(Entry::item(cmd_id(Cmd::Open), "Open\tEnter"));
            if one {
                e.push(Entry::item(cmd_id(Cmd::OpenInNewTab), "Open in new tab"));
                e.push(Entry::item(cmd_id(Cmd::OpenInNewWindow), "Open in new window"));
                let pinned = self.settings.is_pinned(&paths[0]);
                e.push(Entry::item(cmd_id(Cmd::PinToQuickAccess), if pinned { "Unpin from Quick access" } else { "Pin to Quick access" }));
                if self.drives.iter().any(|d| d.root.eq_ignore_ascii_case(&paths[0]) && d.ready) {
                    e.push(Entry::item(cmd_id(Cmd::OpenTerminal), "Open in Terminal"));
                }
                e.push(Entry::Separator);
                e.extend(self.extra_item_entries(paths));
                e.push(Entry::item(cmd_id(Cmd::CopyPath), "Copy as path\tCtrl+Shift+C"));
            }
            e.push(Entry::Separator);
            e.push(Entry::item(cmd_id(Cmd::Properties), "Properties\tAlt+Enter"));
            return e;
        }

        // Home: Quick access pins, recent and frequent folders, recent files, favorites.
        if home {
            e.push(Entry::item(cmd_id(Cmd::Open), "Open\tEnter"));
            if one && all_dirs {
                e.push(Entry::item(cmd_id(Cmd::OpenInNewTab), "Open in new tab"));
                e.push(Entry::item(cmd_id(Cmd::OpenInNewWindow), "Open in new window"));
            }
            if one && all_files {
                e.push(Entry::item(crate::popup::OPENWITH_ID, "Open with"));
            }
            if one {
                e.push(Entry::item(X_OPEN_LOC, "Open file location"));
            }
            e.push(Entry::Separator);
            if all_dirs {
                let pinned = paths.iter().all(|p| self.settings.is_pinned(p));
                e.push(Entry::item(cmd_id(Cmd::PinToQuickAccess), if pinned { "Unpin from Quick access" } else { "Pin to Quick access" }));
                if one && pinned {
                    e.extend(self.nav_extra_entries(&paths[0], false).into_iter().filter(|x| !matches!(x, Entry::Separator)));
                }
            }
            if all_files {
                let fav = paths.iter().all(|p| self.is_favorite(p));
                e.push(Entry::item(X_FAV, if fav { "Remove from Favorites" } else { "Add to Favorites" }));
            }
            if section.starts_with("Recent") || section == "Frequent folders" {
                e.push(Entry::item(X_REMOVE_RECENT, "Remove from Recent"));
            }
            e.push(Entry::Separator);
            e.push(Entry::item(cmd_id(Cmd::Copy), "Copy\tCtrl+C"));
            e.push(Entry::item(cmd_id(Cmd::CopyPath), "Copy as path\tCtrl+Shift+C"));
            if all_files {
                e.push(Entry::item(X_SHARE, "Share"));
            }
            e.push(Entry::Separator);
            e.push(Entry::item(cmd_id(Cmd::Properties), "Properties\tAlt+Enter"));
            return e;
        }

        // Inside a ZIP: read-only.
        if in_zip {
            e.push(Entry::item(cmd_id(Cmd::Open), "Open\tEnter"));
            e.push(Entry::item(cmd_id(Cmd::Copy), "Copy\tCtrl+C"));
            e.push(Entry::item(cmd_id(Cmd::CopyPath), "Copy as path\tCtrl+Shift+C"));
            e.push(Entry::Separator);
            e.push(Entry::item(cmd_id(Cmd::Properties), "Properties\tAlt+Enter"));
            return e;
        }

        let ext = first.as_ref().map(|i| i.extension()).unwrap_or_default();
        let text_like = matches!(ext.as_str(), "txt" | "md" | "log" | "ini" | "cfg" | "conf" | "json" | "xml" | "yml" | "yaml" | "toml" | "csv" | "bat" | "cmd" | "ps1" | "py" | "js" | "ts" | "rs" | "c" | "cpp" | "h" | "cs" | "html" | "css" | "reg");
        let font = matches!(ext.as_str(), "ttf" | "otf" | "ttc" | "fon");
        let any_archive = paths.iter().any(|p| rivet_archive::is_archive(std::path::Path::new(p)));

        // Open group.
        if n <= 15 {
            e.push(Entry::item(cmd_id(Cmd::Open), "Open\tEnter"));
        }
        if one && all_dirs {
            e.push(Entry::item(cmd_id(Cmd::OpenInNewTab), "Open in new tab"));
            e.push(Entry::item(cmd_id(Cmd::OpenInNewWindow), "Open in new window"));
        }
        if one && all_files {
            e.push(Entry::item(crate::popup::OPENWITH_ID, "Open with"));
            if text_like {
                e.push(Entry::item(X_EDIT, "Edit"));
            }
            if font {
                e.push(Entry::item(X_INSTALL_FONT, "Install"));
            }
            e.push(Entry::item(X_PREVIEW, "Preview\tSpace"));
        }
        if !e.is_empty() {
            e.push(Entry::Separator);
        }
        // Clipboard and naming: only where Rivet can write.
        if writable {
            e.push(Entry::item(cmd_id(Cmd::Cut), "Cut\tCtrl+X"));
        }
        e.push(Entry::item(cmd_id(Cmd::Copy), "Copy\tCtrl+C"));
        if one && all_dirs && rivet_win::clip::has_files() {
            e.push(Entry::item(cmd_id(Cmd::Paste), "Paste into folder\tCtrl+V"));
        }
        if writable {
            if one {
                e.push(Entry::item(cmd_id(Cmd::Rename), "Rename\tF2"));
            } else {
                e.push(Entry::item(cmd_id(Cmd::BatchRename), "Rename all…\tCtrl+Shift+F2"));
            }
            e.push(Entry::item(cmd_id(Cmd::Delete), "Delete\tDel"));
        }
        e.push(Entry::Separator);
        e.push(Entry::item(cmd_id(Cmd::CopyPath), "Copy as path\tCtrl+Shift+C"));
        if writable {
            e.push(Entry::item(cmd_id(Cmd::CreateShortcut), "Create shortcut"));
        }
        e.extend(self.add_to_entries(paths));
        if one && all_dirs {
            let pinned = self.settings.is_pinned(&paths[0]);
            e.push(Entry::item(cmd_id(Cmd::PinToQuickAccess), if pinned { "Unpin from Quick access" } else { "Pin to Quick access" }));
            e.push(Entry::item(cmd_id(Cmd::OpenTerminal), "Open in Terminal"));
            e.push(Entry::item(X_COPY_TREE, "Copy folder tree as text"));
        }
        if let Some(code) = crate::explorer::code_editor() {
            let _ = code;
            if one {
                e.push(Entry::item(X_OPEN_CODE, "Open in Visual Studio Code"));
            }
        }
        if any_archive {
            e.push(Entry::item(cmd_id(Cmd::ExtractHere), "Extract here"));
            e.push(Entry::item(cmd_id(Cmd::ExtractTo), "Extract to folder"));
        }
        if !(one && any_archive) {
            e.push(Entry::item(cmd_id(Cmd::Compress), "Compress to ZIP file"));
        }
        e.push(Entry::Separator);
        // What this type of file can do (images, programs, disk images, shortcuts, cloud files).
        e.extend(self.extra_item_entries(paths));
        e.extend(self.label_entries(paths));
        e.extend(self.plugin_entries(paths));
        e.push(Entry::Separator);
        e.push(Entry::item(cmd_id(Cmd::Properties), "Properties\tAlt+Enter"));
        e
    }

    pub fn own_background_entries(&self) -> Vec<Entry> {
        let v = self.view();
        let mode = v.map(|v| v.fv.mode).unwrap_or(ViewMode::Details);
        let sort = v.map(|v| v.fv.sort).unwrap_or_default();
        let group = v.map(|v| v.fv.group).unwrap_or(GroupBy::None);
        let views = ViewMode::ZOOM_ORDER.iter().rev().map(|m| Entry::with(MENU_VIEW + *m as u32, m.label(), true, *m == mode)).collect();
        let mut sorts: Vec<Entry> = Column::ALL.iter().map(|c| Entry::with(MENU_SORT + *c as u32, c.label(), true, sort.column == *c)).collect();
        sorts.push(Entry::Separator);
        sorts.push(Entry::with(MENU_ASC, "Ascending", true, sort.ascending));
        sorts.push(Entry::with(MENU_DESC, "Descending", true, !sort.ascending));
        let groups = [(GroupBy::None, "(None)"), (GroupBy::Name, "Name"), (GroupBy::Type, "Type"), (GroupBy::Modified, "Date modified"), (GroupBy::Size, "Size")].iter().map(|(g, l)| Entry::with(MENU_GROUP + *g as u32, *l, true, *g == group)).collect();
        let writable = self.can_write_here();
        let cur = self.cur_path();
        let fs = Self::is_fs_path(&cur);
        let searching = self.view().map(|v| v.search.is_some()).unwrap_or(false);
        let in_zip = cur.to_lowercase().contains(".zip");
        let undo_label = self.journal.peek_undo().map(|o| format!("Undo {}\tCtrl+Z", o.describe())).unwrap_or_else(|| "Undo\tCtrl+Z".into());
        let mut v = vec![
            Entry::Sub { text: "View".into(), items: views },
            Entry::Sub { text: "Sort by".into(), items: sorts },
            Entry::Sub { text: "Group by".into(), items: groups },
            Entry::item(cmd_id(Cmd::Refresh), "Refresh\tF5"),
        ];
        // Places that are not ordinary folders get their own short menus.
        if cur == rivet_win::shell::HOME || cur == RECYCLE_BIN || cur == rivet_win::shell::NETWORK || cur == THIS_PC || !fs || in_zip || searching {
            if cur == RECYCLE_BIN {
                v.push(Entry::Separator);
                v.push(Entry::item(crate::explorer::X_EMPTY_BIN, "Empty Recycle Bin"));
                v.push(Entry::item(crate::explorer::X_RESTORE_ALL, "Restore all items"));
            }
            if cur == rivet_win::shell::NETWORK {
                v.push(Entry::Separator);
                v.push(Entry::item(crate::explorer::X_MAP, "Map network drive…"));
                v.push(Entry::item(cmd_id(Cmd::ConnectNetwork), "Add a network location…"));
            }
            if in_zip {
                v.push(Entry::Separator);
                v.push(Entry::item(cmd_id(Cmd::CopyPath), "Copy as path"));
            }
            if searching {
                v.push(Entry::Separator);
                v.push(Entry::item(cmd_id(Cmd::SelectAll), "Select all\tCtrl+A"));
            }
            v.extend(self.extra_background_entries());
            return v;
        }
        v.extend([
            Entry::Separator,
            Entry::with(cmd_id(Cmd::Paste), "Paste\tCtrl+V", writable && rivet_win::clip::has_files(), false),
            Entry::with(cmd_id(Cmd::Undo), undo_label, self.journal.peek_undo().is_some(), false),
            Entry::Separator,
            Entry::with(cmd_id(Cmd::NewFolder), "New folder\tCtrl+Shift+N", writable, false),
            Entry::with(cmd_id(Cmd::NewTextFile), "New text document", writable, false),
            Entry::with(cmd_id(Cmd::OpenTerminal), "Open in Terminal", fs, false),
            Entry::with(cmd_id(Cmd::PinToQuickAccess), if self.settings.is_pinned(&self.cur_path()) { "Unpin from Quick access" } else { "Pin to Quick access" }, fs, false),
            Entry::item(cmd_id(Cmd::SelectAll), "Select all\tCtrl+A"),
        ]);
        v.extend(self.extra_background_entries());
        v.extend(self.plugin_entries(&[]));
        v
    }

    pub fn handle_menu_id(&mut self, id: u32) {
        if id == 0 {
            return;
        }
        let key = self.key();
        if self.label_menu(id) || self.plugin_menu(id) || self.extra_menu(id, None) {
            return;
        }
        let sel = self.selected_paths();
        if self.add_to_chosen(id, &sel) {
            return;
        }
        if id == MENU_RESTORE {
            self.restore_selected();
        } else if (MENU_OPENWITH..MENU_OPENWITH + 32).contains(&id) {
            if let Some(p) = self.selected_paths().into_iter().next() {
                let i = (id - MENU_OPENWITH) as usize;
                self.modals.push(Modal::Run(Box::new(move |_| {
                    let _ = rivet_win::shell::open_with_app(&p, i);
                })));
            }
        } else if id == MENU_ASC || id == MENU_DESC {
            if let Some(v) = self.views.get_mut(&key) {
                v.fv.sort.ascending = id == MENU_ASC;
            }
            self.rebuild_view(key);
            self.remember_view();
        } else if (MENU_VIEW..MENU_VIEW + 16).contains(&id) {
            if let Some(m) = ViewMode::ZOOM_ORDER.iter().copied().find(|m| *m as u32 == id - MENU_VIEW) {
                self.set_mode(m);
            }
        } else if (MENU_SORT..MENU_SORT + 16).contains(&id) {
            if let Some(c) = Column::ALL.iter().copied().find(|c| *c as u32 == id - MENU_SORT) {
                if let Some(v) = self.views.get_mut(&key) {
                    v.fv.sort.column = c;
                }
                self.rebuild_view(key);
                self.remember_view();
            }
        } else if (MENU_GROUP..MENU_GROUP + 16).contains(&id) {
            let g = [GroupBy::None, GroupBy::Name, GroupBy::Type, GroupBy::Modified, GroupBy::Size].into_iter().find(|g| *g as u32 == id - MENU_GROUP).unwrap_or(GroupBy::None);
            self.set_group(g);
        } else if (MENU_COLS..MENU_COLS + 16).contains(&id) {
            if let Some(v) = self.views.get_mut(&key) {
                if let Some(c) = v.fv.columns.iter_mut().find(|c| c.column as u32 == id - MENU_COLS) {
                    if c.column != Column::Name {
                        c.visible = !c.visible;
                    }
                }
                v.dirty = true;
            }
            self.remember_view();
        } else if (MENU_HISTORY..MENU_HISTORY + 100).contains(&id) {
            self.jump_history((id - MENU_HISTORY) as usize);
        } else if let Some(c) = cmd_from_id(id) {
            self.exec(c);
        }
        self.invalidate();
    }

    pub fn handle_shell_choice(&mut self, c: Choice) {
        match c {
            Choice::None => {}
            Choice::Own(id) => self.handle_menu_id(id),
            Choice::Verb(v) => match v.as_str() {
                "rename" => self.begin_rename(),
                "delete" => self.delete(false),
                "cut" => self.copy_to_clipboard(true),
                "copy" => self.copy_to_clipboard(false),
                "paste" => {
                    let into = self.selected_paths().into_iter().find(|p| rivet_win::fs::is_dir(p));
                    self.paste(into);
                }
                "pastelink" => self.paste_shortcut(),
                "link" => self.create_shortcut_here(),
                "properties" => self.exec(Cmd::Properties),
                "refresh" => self.refresh(),
                _ => {}
            },
            Choice::Invoked => {
                // A Shell handler ran (New, Send to, 7-Zip...). Watchers see file changes;
                // virtual views need a refresh.
                if !Self::is_fs_path(&self.cur_path()) {
                    let k = self.key();
                    self.load(k, true);
                }
            }
        }
    }

    pub fn context_menu_at(&mut self, pt: POINT, on_item: bool, shift: bool) {
        let path = self.cur_path();
        let paths = if on_item { self.selected_paths() } else { Vec::new() };
        let virtual_page = self.view().map(|v| v.virtual_page).unwrap_or(true);
        if on_item && !paths.is_empty() {
            let t = std::time::Instant::now();
            let own = self.own_item_entries(&paths);
            crate::app::perf("menu: own entries", t);
            self.modals.push(Modal::ShellMenu { pt, paths, folder: Some(path), own, extended: shift, then: Box::new(|app, c| app.handle_shell_choice(c)) });
        } else if !virtual_page && Self::is_fs_path(&path) {
            let own = self.own_background_entries();
            self.modals.push(Modal::ShellMenu { pt, paths: vec![], folder: Some(path), own, extended: shift, then: Box::new(|app, c| app.handle_shell_choice(c)) });
        } else {
            let own = self.own_background_entries();
            self.modals.push(Modal::Menu { pt, entries: own, then: Box::new(|app, id| app.handle_menu_id(id)) });
        }
    }

    pub fn context_menu_keyboard(&mut self) {
        let pane = self.ws.tab().active_pane;
        let pr = self.pane_rects.get(pane).copied().unwrap_or_default();
        let (on_item, x, y) = match self.view() {
            Some(v) if v.sel.count() > 0 => {
                let f = v.sel.focus.filter(|f| v.sel.is_selected(*f)).unwrap_or(v.sel.indices()[0]);
                let r = v.positions.get(f).copied().unwrap_or_default();
                (true, pr.x + r.x - v.scroll_x + 24.0, pr.y + r.y - v.scroll + r.h)
            }
            _ => (false, pr.x + 40.0, pr.y + 40.0),
        };
        let pt = self.to_screen(x, y);
        self.context_menu_at(pt, on_item, false);
    }

    pub fn to_screen(&self, x: f32, y: f32) -> POINT {
        let s = self.gfx.dpi / 96.0;
        let x = crate::gfx::unmirror_x(x);
        let mut p = POINT { x: (x * s) as i32, y: (y * s) as i32 };
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::ClientToScreen(self.hwnd, &mut p);
        }
        p
    }

    pub fn restore_selected(&mut self) {
        let paths = self.selected_paths();
        self.restore(paths, "Restored");
    }

    pub fn restore_all(&mut self) {
        let all: Vec<String> = self.view().map(|v| v.items.iter().map(|i| i.path.clone()).collect()).unwrap_or_default();
        self.restore(all, "Restored all items");
    }

    fn restore(&mut self, paths: Vec<String>, done: &'static str) {
        if paths.is_empty() {
            return;
        }
        let hwnd = self.hwnd.0 as isize;
        worker::spawn("rivet-restore", move || {
            let r = rivet_win::menu::invoke_verb(HWND(hwnd as *mut _), &paths, "undelete");
            post(Msg::ArchiveDone { id: u64::MAX - 1, result: r.map(|_| done.to_string()).map_err(|e| e.message()) });
        });
    }

    pub fn empty_bin(&mut self) {
        let (n, bytes) = shell::recycle_bin_info();
        if n == 0 {
            self.toast("The Recycle Bin is already empty.", false);
            return;
        }
        let body = format!("{} ({}) will be deleted permanently. This can't be undone.", rivet_core::format::items(n as usize), rivet_core::format::size_short(bytes));
        self.confirm("Empty the Recycle Bin?", body, "Empty", true, |a, yes| {
            if !yes {
                return;
            }
            let hwnd = a.hwnd.0 as isize;
            worker::spawn("rivet-empty-bin", move || {
                let r = shell::empty_recycle_bin(HWND(hwnd as *mut _));
                post(Msg::ArchiveDone { id: u64::MAX - 1, result: r.map(|_| "Recycle Bin emptied".to_string()).map_err(|e| e.message()) });
            });
        });
    }

    // ---------- overlays ----------

    pub fn open_overlay(&mut self, kind: OverlayKind) {
        self.end_edit(false);
        let needs_field = matches!(kind, OverlayKind::Palette | OverlayKind::SelectPattern | OverlayKind::BatchRename | OverlayKind::EditTags | OverlayKind::EditNote | OverlayKind::AddRule | OverlayKind::Download | OverlayKind::Connect | OverlayKind::MapDrive | OverlayKind::DriveLabel | OverlayKind::AddPin | OverlayKind::GroupName);
        let cue = match kind {
            OverlayKind::Palette | OverlayKind::SelectPattern => "Type to filter",
            OverlayKind::BatchRename => "New name pattern",
            OverlayKind::EditTags => "Tags, separated by commas",
            OverlayKind::EditNote => "Write a note",
            OverlayKind::AddRule => "Rule",
            OverlayKind::Download => "https://",
            OverlayKind::Connect => "\\\\server\\share or https://",
            OverlayKind::MapDrive => "\\\\server\\share  (or Z: \\\\server\\share)",
            OverlayKind::DriveLabel => "Drive name",
            OverlayKind::AddPin => "D:\\Working-Projects  or  C:\\Users\\me\\notes.txt",
            OverlayKind::GroupName => "Group name, for example Client work",
            _ => "",
        };
        let kind_copy = matches!(kind, OverlayKind::Download).then_some(OverlayKind::Download);
        let mut o = Overlay { kind, sel: 0, query: String::new(), items: Vec::new() };
        self.overlay_since = std::time::Instant::now();
        self.fill_overlay(&mut o);
        self.overlay = Some(o);
        if needs_field {
            self.editing = Some(EditKind::Overlay);
            crate::edits::set_text(self.edits.field, "");
            if matches!(kind_copy, Some(OverlayKind::Download)) {
                // A web address on the clipboard is probably the one to download.
                if let Some(t) = rivet_win::clip::get_text(self.hwnd).map(|t| t.trim().to_string()).filter(|t| (t.starts_with("http://") || t.starts_with("https://")) && !t.contains(char::is_whitespace)) {
                    crate::edits::set_text(self.edits.field, &t);
                    crate::edits::focus_select_all(self.edits.field);
                }
            }
            crate::edits::set_cue(self.edits.field, cue);
            self.pending_rename_layout = true;
        }
        self.invalidate();
    }

    pub fn fill_overlay(&self, o: &mut Overlay) {
        o.items.clear();
        match &o.kind {
            OverlayKind::Palette => {
                let q = o.query.trim().to_string();
                if q.contains('\\') || q.contains(':') {
                    if let Some(p) = self.resolve_input(&q) {
                        o.items.push((format!("Go to {p}"), String::new(), PaletteAction::Go(p)));
                    }
                }
                // Rank: label starts with the query, then a word in the label does, then the rest.
                let ql = q.to_lowercase();
                let mut hits: Vec<(u8, &rivet_core::commands::Entry)> = rivet_core::commands::COMMANDS
                    .iter()
                    .filter(|e| rivet_core::commands::palette_matches(e.label, &q) || rivet_core::commands::palette_matches(e.group, &q))
                    .map(|e| {
                        let l = e.label.to_lowercase();
                        let rank = if ql.is_empty() || l.starts_with(&ql) { 0 } else if l.split(' ').any(|w| w.starts_with(&ql)) { 1 } else if e.group.to_lowercase().starts_with(&ql) { 2 } else { 3 };
                        (rank, e)
                    })
                    .collect();
                hits.sort_by_key(|h| h.0);
                for (_, e) in hits {
                    let sc = rivet_core::commands::shortcut_text(e.cmd).unwrap_or_default();
                    o.items.push((format!("{}: {}", e.group, e.label), sc, PaletteAction::Cmd(e.cmd)));
                }
                if !q.is_empty() {
                    // Settings are searchable too: Enter changes them right here.
                    for (i, pl) in self.plugins.iter().enumerate() {
                        if rivet_core::commands::palette_matches(&pl.name, &q) {
                            o.items.push((format!("Plugin: {}", pl.name), String::new(), PaletteAction::Plugin(i)));
                        }
                    }
                    for (i, (label, value)) in self.settings_rows().into_iter().enumerate() {
                        if rivet_core::commands::palette_matches(&label, &q) {
                            o.items.push((format!("Setting: {label}"), value, PaletteAction::Setting(i)));
                        }
                    }
                    for p in self.settings.recent_folders.iter().take(30) {
                        if p.to_lowercase().contains(&q.to_lowercase()) {
                            o.items.push((format!("Go to {p}"), "Recent".into(), PaletteAction::Go(p.clone())));
                        }
                    }
                }
            }
            OverlayKind::Help => {
                for e in rivet_core::commands::COMMANDS {
                    let keys: Vec<String> = e.keys.iter().map(|k| rivet_core::commands::chord_text(*k)).collect();
                    if !keys.is_empty() {
                        o.items.push((format!("{}: {}", e.group, e.label), keys.join(", "), PaletteAction::Cmd(e.cmd)));
                    }
                }
            }
            _ => {}
        }
        let n = o.items.len();
        if o.sel >= n {
            o.sel = n.saturating_sub(1);
        }
    }

    pub fn settings_rows(&self) -> Vec<(String, String)> {
        let s = &self.settings;
        let b = |v: bool| if v { "On".to_string() } else { "Off".to_string() };
        vec![
            ("Theme".into(), format!("{:?}", s.theme)),
            ("Open Rivet to".into(), format!("{:?}", s.start)),
            ("Show hidden items".into(), b(s.show_hidden)),
            ("Show file name extensions".into(), b(s.show_extensions)),
            ("Show protected operating system files".into(), b(s.show_protected)),
            ("Item check boxes".into(), b(s.show_checkboxes)),
            ("Navigation pane".into(), b(s.show_nav_pane)),
            ("Details pane".into(), b(s.show_inspector)),
            ("Preview pane".into(), b(s.show_preview)),
            ("Status bar".into(), b(s.show_status_bar)),
            ("Command bar".into(), b(s.show_command_bar)),
            ("Compact rows".into(), b(s.compact_rows)),
            ("Touch mode (larger rows and targets)".into(), b(s.touch_mode)),
            ("Layout direction".into(), ["Automatic", "Left to right", "Right to left"][s.layout_direction.min(2) as usize].to_string()),
            ("Open items with a single click".into(), b(s.single_click_open)),
            ("Confirm before moving to the Recycle Bin".into(), b(s.confirm_recycle)),
            ("Expand navigation pane to the open folder".into(), b(s.expand_to_current)),
            ("Show recent folders in Home".into(), b(s.show_recent_in_home)),
            ("Show frequent folders in Home".into(), b(s.show_frequent_in_home)),
            ("Search includes subfolders".into(), b(s.search_subfolders)),
            ("Use the Windows Search index (searches file contents)".into(), b(s.use_search_index)),
            ("Install updates automatically".into(), b(s.auto_update)),
            ("Include pre-release updates".into(), b(s.update_prerelease)),
            ("Reduce motion".into(), b(s.reduce_motion)),
            ("Clear recent and frequent folders".into(), "Clear".into()),
            ("Reset all folder views".into(), "Reset".into()),
            ("Check for updates".into(), self.update.label()),
        ]
    }

    pub fn activate_setting(&mut self, i: usize) {
        let label = self.settings_rows().get(i).map(|r| r.0.clone()).unwrap_or_default();
        self.activate_label(&label);
    }

    /// Change the setting named `label` (toggle, cycle or run it) and save.
    pub fn activate_label(&mut self, label: &str) {
        use rivet_core::settings::Theme;
        match label {
            "Theme" => {
                self.settings.theme = match self.settings.theme {
                    Theme::System => Theme::Graphite,
                    Theme::Graphite => Theme::Daylight,
                    Theme::Daylight => Theme::Oled,
                    Theme::Oled => Theme::HighContrast,
                    Theme::HighContrast => Theme::System,
                };
                self.apply_theme();
            }
            "Open Rivet to" => {
                self.settings.start = match self.settings.start {
                    StartLocation::Home => StartLocation::ThisPc,
                    StartLocation::ThisPc => StartLocation::Downloads,
                    StartLocation::Downloads => StartLocation::LastSession,
                    StartLocation::LastSession => StartLocation::Home,
                }
            }
            "Open folders and Win+E in Rivet" => {
                let on = !self.default_fm;
                let body = if on {
                    "Folders, drives and Win+E will open in Rivet for your Windows account. File Explorer stays installed; turn this off to go back."
                } else {
                    "Folders, drives and Win+E will open in File Explorer again."
                };
                self.confirm(if on { "Use Rivet for folders?" } else { "Go back to File Explorer?" }, body, if on { "Use Rivet" } else { "Use File Explorer" }, false, move |a, yes| {
                    if yes {
                        let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                        if rivet_win::system::set_default_file_manager(on, &exe) {
                            a.default_fm = rivet_win::system::is_default_file_manager();
                        } else {
                            a.toast("Could not change the setting.", true);
                        }
                    }
                });
            }
            "Show hidden items" => self.exec(Cmd::ToggleHidden),
            "Show file name extensions" => self.exec(Cmd::ToggleExtensions),
            "Show protected operating system files" => self.exec(Cmd::ToggleProtected),
            "Item check boxes" => self.settings.show_checkboxes ^= true,
            "File operations in their own window" => self.settings.ops_window ^= true,
            "Folder sizes in the list" => {
                self.settings.list_folder_sizes ^= true;
                let k = self.key();
                self.size_folders_in_view(k);
            }
            "Show files in the navigation pane" => {
                self.settings.tree_files ^= true;
                self.nav_children.clear();
                self.rebuild_nav();
            }
            "Hide temporary folders in the navigation pane" => {
                self.settings.tidy_tree ^= true;
                self.nav_children.clear();
                self.rebuild_nav();
            }
            "Also catch apps that open File Explorer directly" => {
                self.settings.explorer_redirect ^= true;
                crate::explorer_watch::set(self.settings.explorer_redirect);
            }
            "Start Rivet when I sign in" => {
                let on = !rivet_win::extra::runs_at_login();
                let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                if rivet_win::extra::set_run_at_login(on, &exe) {
                    self.settings.start_at_login = on;
                } else {
                    self.toast("Couldn't change the startup setting.", true);
                }
            }
            "Download links with Rivet" => {
                let on = !rivet_win::extra::download_protocol_registered();
                let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                if !rivet_win::extra::register_download_protocol(on, &exe) {
                    self.toast("Couldn't change the link setting.", true);
                }
            }
            "Export settings" => {
                let docs = self.user_folders.iter().find(|k| k.label == "Documents").map(|k| k.path.clone()).unwrap_or_default();
                let path = rivet_core::names::join(&docs, "Rivet settings.json");
                match std::fs::write(&path, self.settings.to_json()) {
                    Ok(()) => {
                        self.toast(format!("Saved {path}"), false);
                    }
                    Err(e) => self.toast(format!("Couldn't save: {e}"), true),
                }
            }
            "Import settings" => {
                let docs = self.user_folders.iter().find(|k| k.label == "Documents").map(|k| k.path.clone()).unwrap_or_default();
                let path = rivet_core::names::join(&docs, "Rivet settings.json");
                match std::fs::read_to_string(&path) {
                    Ok(t) if serde_json_ok(&t) => {
                        let window = self.settings.window.clone();
                        self.settings = rivet_core::settings::Settings::from_json(&t);
                        self.settings.window = window;
                        self.apply_theme();
                        self.nav_children.clear();
                        self.rebuild_nav();
                        self.refresh();
                        self.toast("Settings imported", false);
                    }
                    Ok(_) => self.toast("That file isn't a Rivet settings file.", true),
                    Err(_) => self.toast(format!("Export first: {path} wasn't found."), true),
                }
            }
            "Always show icons, never thumbnails" => {
                self.settings.icons_only ^= true;
                self.bitmaps.clear();
            }
            "Display the full path in the title bar" => {
                self.settings.title_full_path ^= true;
                self.update_title();
            }
            "Show compressed or encrypted files in color" => self.settings.color_compressed ^= true,
            "Show pop-up description for items" => self.settings.infotips ^= true,
            "Display file size information in folder tips" => {
                self.settings.folder_tip_size ^= true;
                self.tip = None;
            }
            "Hide empty drives" => {
                self.settings.hide_empty_drives ^= true;
                self.rebuild_nav();
                if self.cur_path() == rivet_win::shell::THIS_PC {
                    self.refresh();
                }
            }
            "Typing in the list goes to the search box" => self.settings.type_to_search ^= true,
            "Show libraries in the navigation pane" => {
                self.settings.show_libraries ^= true;
                self.rebuild_nav();
            }
            "Navigation pane" => self.settings.show_nav_pane ^= true,
            "Details pane" => self.exec(Cmd::ToggleInspector),
            "Preview pane" => self.exec(Cmd::TogglePreview),
            "Status bar" => self.settings.show_status_bar ^= true,
            "Command bar" => self.settings.show_command_bar ^= true,
            "Touch mode (larger rows and targets)" => {
                self.settings.touch_mode ^= true;
                for v in self.views.values_mut() {
                    v.dirty = true;
                }
            }
            "Layout direction" => self.settings.layout_direction = (self.settings.layout_direction + 1) % 3,
            "Compact rows" => {
                self.settings.compact_rows ^= true;
                for v in self.views.values_mut() {
                    v.dirty = true;
                }
            }
            "Open items with a single click" => self.settings.single_click_open ^= true,
            "Confirm before moving to the Recycle Bin" => self.settings.confirm_recycle ^= true,
            "Expand navigation pane to the open folder" => self.settings.expand_to_current ^= true,
            "Show recent folders in Home" => self.settings.show_recent_in_home ^= true,
            "Show frequent folders in Home" => self.settings.show_frequent_in_home ^= true,
            "Search includes subfolders" => self.settings.search_subfolders ^= true,
            "Use the Windows Search index (searches file contents)" => self.settings.use_search_index ^= true,
            "Install updates automatically" => self.settings.auto_update ^= true,
            "Include pre-release updates" => self.settings.update_prerelease ^= true,
            "Reduce motion" => self.settings.reduce_motion ^= true,
            "Clear recent and frequent folders" => {
                self.settings.recent_folders.clear();
                self.settings.frequent.clear();
                self.toast("Cleared recent and frequent folders", false);
            }
            "Reset all folder views" => {
                self.settings.folder_views.clear();
                self.toast("Folder views reset", false);
            }
            "Check for updates" => self.exec(Cmd::CheckForUpdates),
            _ => {}
        }
        self.settings_dirty = true;
        self.save_settings();
        if let Some(mut o) = self.overlay.take() {
            self.fill_overlay(&mut o);
            self.overlay = Some(o);
        }
        self.invalidate();
    }

    pub fn overlay_query_changed(&mut self, q: String) {
        if let Some(mut o) = self.overlay.take() {
            o.query = q;
            o.sel = 0;
            self.fill_overlay(&mut o);
            self.overlay = Some(o);
        }
        self.invalidate();
    }

    pub fn overlay_accept(&mut self) {
        let Some(o) = self.overlay.take() else { return };
        match o.kind {
            OverlayKind::Palette => {
                self.end_edit(false);
                match o.items.get(o.sel).map(|i| i.2.clone()) {
                    Some(PaletteAction::Cmd(c)) => self.exec(c),
                    Some(PaletteAction::Go(p)) => self.navigate(&p),
                    Some(PaletteAction::Setting(i)) => self.activate_setting(i),
                    Some(PaletteAction::Plugin(i)) => self.run_plugin(i),
                    None => {}
                }
            }
            OverlayKind::SelectPattern => {
                self.end_edit(false);
                let pat = o.query.trim().to_string();
                if let Some(v) = self.view_mut() {
                    v.sel.clear();
                    for p in 0..v.order.len() {
                        let name = v.items[v.order[p]].name.clone();
                        if pat.split(';').any(|w| names::wildcard(w.trim(), &name)) {
                            v.sel.set(p, true);
                            if v.sel.focus.is_none() {
                                v.sel.focus = Some(p);
                            }
                        }
                    }
                }
                self.inspector_changed();
            }
            OverlayKind::BatchRename => {
                self.end_edit(false);
                self.apply_batch_rename(&o.query);
            }
            OverlayKind::EditTags | OverlayKind::EditNote => {
                self.end_edit(false);
                self.accept_labels(&o);
            }
            OverlayKind::AddRule => {
                self.end_edit(false);
                let q = o.query.clone();
                self.add_rule(&q);
            }
            OverlayKind::Download => {
                self.end_edit(false);
                let q = o.query.clone();
                self.open_download_dialog(&q);
            }
            OverlayKind::Connect => {
                self.end_edit(false);
                let q = o.query.clone();
                self.connect_location(&q);
            }
            OverlayKind::MapDrive => {
                self.end_edit(false);
                let q = o.query.clone();
                self.map_drive_from(&q);
            }
            OverlayKind::AddPin => {
                self.end_edit(false);
                let q = o.query.clone();
                self.add_pin_from(&q);
            }
            OverlayKind::GroupName => {
                self.end_edit(false);
                let q = o.query.clone();
                self.group_name_entered(&q);
            }
            OverlayKind::DriveLabel => {
                self.end_edit(false);
                let q = o.query.clone();
                self.set_drive_label_from(&q);
            }
            OverlayKind::Help | OverlayKind::About | OverlayKind::QuickLook | OverlayKind::Storage | OverlayKind::Duplicates | OverlayKind::Compare => {}
        }
        self.invalidate();
    }

    pub fn close_overlay(&mut self) {
        if self.overlay.take().is_some() {
            self.close_tools();
            self.compare = None;
            if self.editing == Some(EditKind::Overlay) {
                self.end_edit(false);
            }
            self.invalidate();
        }
    }

    pub fn batch_preview(&self, pattern: &str) -> Vec<(String, String)> {
        let items: Vec<Item> = self.view().map(|v| v.selected_items().into_iter().cloned().collect()).unwrap_or_default();
        batch_names(&items, pattern)
    }

    fn apply_batch_rename(&mut self, pattern: &str) {
        let hwnd = self.hwnd.0 as isize;
        let (sources, new_names): (Vec<String>, Vec<String>) = self.batch_preview(pattern).into_iter().filter(|(path, new)| new != names::leaf(path) && names::validate(new).is_ok()).unzip();
        if sources.is_empty() {
            return;
        }
        let label = format!("Renaming {}", rivet_core::format::items(sources.len()));
        self.start_job(label, Request { kind: OpKind::RenameEach(new_names), sources, dest: None, hwnd, rename_on_collision: false }, true, false);
    }

    // ---------- command-bar menus ----------

    pub fn history_menu(&mut self, pt: POINT) {
        let cur = self.ws.tab().pane().history.index();
        let entries: Vec<Entry> = self.ws.tab().pane().history.recent().into_iter().map(|(i, p)| Entry::with(MENU_HISTORY + i as u32, self.label_for(p), true, i == cur)).collect();
        self.modals.push(Modal::Menu { pt, entries, then: Box::new(|app, id| app.handle_menu_id(id)) });
    }

    /// Child folders of a breadcrumb segment, like Explorer's chevrons.
    pub fn crumb_menu(&mut self, pt: POINT, path: String) {
        let mut kids: Vec<Item> = if path == THIS_PC {
            self.drives.iter().map(|d| d.to_item()).collect()
        } else {
            rivet_win::fs::list(&path, self.filter()).unwrap_or_default().into_iter().filter(|i| i.kind == ItemKind::Folder).collect()
        };
        kids.sort_by(|a, b| rivet_core::sort::natural_cmp(&a.name, &b.name));
        kids.truncate(MENU_GO_MAX as usize);
        let cur = self.cur_path();
        let entries: Vec<Entry> = kids.iter().enumerate().map(|(i, k)| Entry::with(MENU_GO + i as u32, k.name.clone(), true, cur.to_lowercase().starts_with(&k.path.to_lowercase()))).collect();
        let targets: Vec<String> = kids.into_iter().map(|k| k.path).collect();
        self.modals.push(Modal::Menu {
            pt,
            entries,
            then: Box::new(move |app, id| {
                if (MENU_GO..MENU_GO + MENU_GO_MAX).contains(&id) {
                    if let Some(t) = targets.get((id - MENU_GO) as usize) {
                        app.navigate(t);
                    }
                }
            }),
        });
    }

    pub fn column_menu(&mut self, pt: POINT) {
        let cols = self.view().map(|v| v.fv.columns.clone()).unwrap_or_default();
        let mut entries: Vec<Entry> = cols.iter().map(|c| Entry::with(MENU_COLS + c.column as u32, c.column.label(), c.column != Column::Name, c.visible)).collect();
        entries.push(Entry::Separator);
        entries.push(Entry::item(cmd_id(Cmd::SizeColumnsToFit), "Size all columns to fit"));
        self.modals.push(Modal::Menu { pt, entries, then: Box::new(|app, id| app.handle_menu_id(id)) });
    }

    pub fn new_menu(&mut self, pt: POINT) {
        let w = self.can_write_here();
        let mut entries = vec![
            Entry::with(cmd_id(Cmd::NewFolder), "Folder\tCtrl+Shift+N", w, false),
            Entry::with(MENU_NEW_TXT, "Text document", w, false),
            Entry::with(MENU_NEW_ZIP, "Compressed (zipped) folder", w, false),
            Entry::with(cmd_id(Cmd::PasteShortcut), "Shortcut to copied items", w && rivet_win::clip::has_files(), false),
        ];
        entries.extend(self.new_type_entries());
        self.modals.push(Modal::Menu {
            pt,
            entries,
            then: Box::new(|app, id| match id {
                MENU_NEW_TXT => app.new_file("New Text Document.txt", b""),
                // An empty ZIP is only the end-of-central-directory record.
                MENU_NEW_ZIP => app.new_file("New Compressed (zipped) Folder.zip", &[0x50, 0x4B, 0x05, 0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
                other => app.handle_menu_id(other),
            }),
        });
    }

    pub fn more_menu(&mut self, pt: POINT) {
        let s = &self.settings;
        let has_sel = self.view().map(|v| v.sel.count() > 0).unwrap_or(false);
        let entries = vec![
            Entry::with(cmd_id(Cmd::Undo), "Undo\tCtrl+Z", self.journal.peek_undo().is_some(), false),
            Entry::with(cmd_id(Cmd::Redo), "Redo\tCtrl+Y", self.journal.peek_redo().is_some(), false),
            Entry::Separator,
            Entry::item(cmd_id(Cmd::SelectAll), "Select all\tCtrl+A"),
            Entry::item(cmd_id(Cmd::SelectNone), "Select none"),
            Entry::item(cmd_id(Cmd::InvertSelection), "Invert selection"),
            Entry::item(cmd_id(Cmd::SelectByPattern), "Select by pattern…"),
            Entry::Separator,
            Entry::item(cmd_id(Cmd::CopyPath), "Copy as path\tCtrl+Shift+C"),
            Entry::with(cmd_id(Cmd::Compress), "Compress to ZIP file", has_sel, false),
            Entry::with(cmd_id(Cmd::ExtractTo), "Extract to folder", has_sel, false),
            Entry::with(cmd_id(Cmd::CreateShortcut), "Create shortcut", has_sel, false),
            Entry::with(cmd_id(Cmd::BatchRename), "Batch rename…\tCtrl+Shift+F2", has_sel, false),
            Entry::item(cmd_id(Cmd::PinToQuickAccess), "Pin to Quick access"),
            Entry::item(cmd_id(Cmd::OpenTerminal), "Open in Terminal"),
            Entry::item(cmd_id(Cmd::ShowInSystemExplorer), "Show in File Explorer"),
            Entry::item(crate::explorer::X_MAP, "Map network drive…"),
            Entry::item(cmd_id(Cmd::SizeFolders), "Calculate folder sizes"),
            Entry::item(cmd_id(Cmd::StorageAnalyze), "Analyze storage…"),
            Entry::item(cmd_id(Cmd::FindDuplicates), "Find duplicate files…"),
            Entry::Separator,
            Entry::with(cmd_id(Cmd::ToggleHidden), "Hidden items\tCtrl+H", true, s.show_hidden),
            Entry::with(cmd_id(Cmd::ToggleExtensions), "File name extensions", true, s.show_extensions),
            Entry::with(cmd_id(Cmd::ToggleCheckboxes), "Item check boxes", true, s.show_checkboxes),
            Entry::with(cmd_id(Cmd::SplitPane), "Split view\tCtrl+Shift+S", true, self.ws.tab().is_split()),
            Entry::item(cmd_id(Cmd::ToggleTheme), "Switch theme"),
            Entry::Separator,
            Entry::item(cmd_id(Cmd::CommandPalette), "Command palette\tCtrl+Shift+P"),
            Entry::item(cmd_id(Cmd::Help), "Keyboard shortcuts\tF1"),
            Entry::item(cmd_id(Cmd::Settings), "Settings\tCtrl+,"),
            Entry::item(cmd_id(Cmd::CheckForUpdates), "Check for updates"),
            Entry::item(cmd_id(Cmd::About), "About Rivet"),
        ];
        self.modals.push(Modal::Menu { pt, entries, then: Box::new(|app, id| app.handle_menu_id(id)) });
    }

    pub fn sort_menu(&mut self, pt: POINT) {
        let mut entries = sub(self.own_background_entries(), "Sort by");
        entries.push(Entry::Separator);
        entries.push(Entry::Sub { text: "Group by".into(), items: sub(self.own_background_entries(), "Group by") });
        self.modals.push(Modal::Menu { pt, entries, then: Box::new(|app, id| app.handle_menu_id(id)) });
    }

    pub fn view_menu(&mut self, pt: POINT) {
        let mut entries = sub(self.own_background_entries(), "View");
        let s = &self.settings;
        entries.push(Entry::Separator);
        entries.push(Entry::with(cmd_id(Cmd::ToggleCheckboxes), "Item check boxes", true, s.show_checkboxes));
        entries.push(Entry::with(cmd_id(Cmd::ToggleExtensions), "File name extensions", true, s.show_extensions));
        entries.push(Entry::with(cmd_id(Cmd::ToggleHidden), "Hidden items", true, s.show_hidden));
        entries.push(Entry::Separator);
        entries.push(Entry::with(cmd_id(Cmd::ToggleNavPane), "Navigation pane", true, s.show_nav_pane));
        entries.push(Entry::with(cmd_id(Cmd::ToggleInspector), "Details pane", true, s.show_inspector));
        entries.push(Entry::with(cmd_id(Cmd::TogglePreview), "Preview pane", true, s.show_preview));
        entries.push(Entry::with(MENU_STATUS, "Status bar", true, s.show_status_bar));
        entries.push(Entry::with(MENU_COMPACT, "Compact view", true, s.compact_rows));
        self.modals.push(Modal::Menu {
            pt,
            entries,
            then: Box::new(|app, id| match id {
                MENU_STATUS => app.activate_setting(9),
                MENU_COMPACT => app.activate_setting(11),
                other => app.handle_menu_id(other),
            }),
        });
    }

    pub fn tab_menu(&mut self, pt: POINT, index: usize) {
        let entries = vec![
            Entry::item(MENU_TAB_DUP, "Duplicate tab"),
            Entry::item(MENU_TAB_WINDOW, "Move to new window"),
            Entry::Separator,
            Entry::item(MENU_TAB_CLOSE, "Close tab\tCtrl+W"),
            Entry::with(MENU_TAB_OTHERS, "Close other tabs", self.ws.tabs.len() > 1, false),
            Entry::with(MENU_TAB_RIGHT, "Close tabs to the right", index + 1 < self.ws.tabs.len(), false),
            Entry::Separator,
            Entry::with(cmd_id(Cmd::ReopenClosedTab), "Reopen closed tab\tCtrl+Shift+T", self.ws.can_reopen(), false),
        ];
        self.modals.push(Modal::Menu {
            pt,
            entries,
            then: Box::new(move |app, id| {
                match id {
                    MENU_TAB_DUP => {
                        app.ws.active = index;
                        app.ws.duplicate();
                    }
                    MENU_TAB_WINDOW => {
                        let p = app.ws.tabs[index].path().to_string();
                        app.new_window(Some(p));
                        app.close_tab(index);
                        return;
                    }
                    MENU_TAB_CLOSE => {
                        app.close_tab(index);
                        return;
                    }
                    MENU_TAB_OTHERS => {
                        let keep = app.ws.tabs[index].id;
                        while app.ws.tabs.len() > 1 {
                            let i = if app.ws.tabs[0].id == keep { 1 } else { 0 };
                            app.close_tab(i);
                        }
                    }
                    MENU_TAB_RIGHT => {
                        while app.ws.tabs.len() > index + 1 {
                            let last = app.ws.tabs.len() - 1;
                            app.close_tab(last);
                        }
                    }
                    other => app.handle_menu_id(other),
                }
                app.after_tab_switch();
            }),
        });
    }
}

/// Batch rename names. "find => replace" replaces text; otherwise the pattern is a template where
/// `*` is the original stem and a run of `#` a zero-padded counter. Extensions are kept.
pub fn batch_names(items: &[Item], pattern: &str) -> Vec<(String, String)> {
    // Find/replace keeps its spaces ("IMG_ => Photo " gives "Photo 1"); templates are trimmed.
    let pattern = if pattern.contains("=>") { pattern } else { pattern.trim() };
    items
        .iter()
        .enumerate()
        .map(|(n, it)| {
            let (stem, ext) = names::split_ext(&it.name, it.is_container());
            let new = if let Some((f, r)) = pattern.split_once("=>") {
                // Only the single space on each side of "=>" is separator; other spaces count.
                let f = f.strip_suffix(' ').unwrap_or(f);
                let r = r.strip_prefix(' ').unwrap_or(r);
                if f.is_empty() {
                    it.name.clone()
                } else {
                    format!("{}{}", stem.replace(f, r), ext)
                }
            } else if pattern.is_empty() {
                it.name.clone()
            } else {
                let mut s = pattern.replace('*', stem);
                if let Some(start) = s.find('#') {
                    let len = s[start..].chars().take_while(|c| *c == '#').count();
                    let num = format!("{:0width$}", n + 1, width = len);
                    s.replace_range(start..start + len, &num);
                } else if items.len() > 1 && !pattern.contains('*') {
                    s = format!("{s} ({})", n + 1);
                }
                format!("{s}{ext}")
            };
            (it.path.clone(), new)
        })
        .collect()
}

fn recycle(paths: Vec<String>, hwnd: isize) -> bool {
    let o = rivet_win::fileop::run(&Request { kind: OpKind::Recycle, sources: paths, dest: None, hwnd, rename_on_collision: false }, Default::default());
    o.error.is_none() && o.failed.is_empty()
}

fn rename(from: &str, to_name: &str, hwnd: isize) -> bool {
    let o = rivet_win::fileop::run(&Request { kind: OpKind::Rename(to_name.to_string()), sources: vec![from.to_string()], dest: None, hwnd, rename_on_collision: false }, Default::default());
    o.error.is_none() && o.failed.is_empty()
}

/// Run the inverse of a journal entry (on a worker thread).
pub fn undo_op(op: &Op, hwnd: isize) -> bool {
    match op {
        Op::Rename { from, to } => rename(to, names::leaf(from), hwnd),
        Op::RenameMany { pairs } => pairs.iter().rev().all(|(from, to)| rename(to, names::leaf(from), hwnd)),
        Op::Move { pairs } => pairs.iter().all(|(src, dst)| {
            let parent = names::parent(src).unwrap_or_default();
            rivet_win::fileop::move_one(dst, &parent, names::leaf(src), hwnd).error.is_none()
        }),
        Op::Copy { created } => recycle(created.clone(), hwnd),
        Op::Create { path } => recycle(vec![path.clone()], hwnd),
        Op::Recycle { originals } => {
            // Find each original in the Recycle Bin by name and original location, then restore.
            let bin = shell::list_namespace(RECYCLE_BIN).unwrap_or_default();
            let mut targets = Vec::new();
            for orig in originals {
                let parent = names::parent(orig).unwrap_or_default();
                let leaf = names::leaf(orig);
                let stem = names::split_ext(leaf, false).0;
                let found = bin
                    .iter()
                    .filter(|i| i.name.eq_ignore_ascii_case(leaf) || i.name.eq_ignore_ascii_case(stem))
                    .find(|i| i.origin.clone().or_else(|| shell::recycled_origin(&i.path)).map(|o| o.eq_ignore_ascii_case(&parent)).unwrap_or(false));
                if let Some(it) = found {
                    targets.push(it.path.clone());
                }
            }
            !targets.is_empty() && rivet_win::menu::invoke_verb(HWND(hwnd as *mut _), &targets, "undelete").is_ok()
        }
    }
}

pub fn redo_op(op: &Op, hwnd: isize) -> bool {
    match op {
        Op::Rename { from, to } => rename(from, names::leaf(to), hwnd),
        Op::RenameMany { pairs } => pairs.iter().all(|(from, to)| rename(from, names::leaf(to), hwnd)),
        Op::Move { pairs } => pairs.iter().all(|(src, dst)| {
            let parent = names::parent(dst).unwrap_or_default();
            rivet_win::fileop::move_one(src, &parent, names::leaf(dst), hwnd).error.is_none()
        }),
        Op::Copy { .. } => false,
        Op::Create { path } => rivet_win::fs::create_dir(path).is_ok(),
        Op::Recycle { originals } => recycle(originals.clone(), hwnd),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_templates() {
        let items = vec![Item::new("IMG_1.jpg", "C:\\IMG_1.jpg", ItemKind::File), Item::new("IMG_2.jpg", "C:\\IMG_2.jpg", ItemKind::File)];
        let n = batch_names(&items, "Holiday ###");
        assert_eq!(n[0].1, "Holiday 001.jpg");
        assert_eq!(n[1].1, "Holiday 002.jpg");
        assert_eq!(batch_names(&items, "IMG_ => Photo ")[0].1, "Photo 1.jpg");
        assert_eq!(batch_names(&items, "* edited")[1].1, "IMG_2 edited.jpg");
        assert_eq!(batch_names(&items, "Trip")[1].1, "Trip (2).jpg");
        assert_eq!(cmd_from_id(cmd_id(Cmd::NewFolder)), Some(Cmd::NewFolder));
    }
}

fn serde_json_ok(t: &str) -> bool {
    t.trim_start().starts_with('{') && t.contains("\"theme\"")
}
