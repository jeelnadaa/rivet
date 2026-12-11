//! Explorer features Rivet draws itself, on Windows backends (`rivet_win::extra`): drive
//! commands, network drives, image rotation and wallpaper, Run as administrator, Mount,
//! OneDrive pinning, Share, Favorites, the New menu's document types, taskbar progress and
//! the jump list, pop-up item descriptions and the address bar running commands.

use crate::app::{App, Modal, OverlayKind};
use rivet_win::shell::HOME;
use crate::worker::{self, post, Msg};
use rivet_core::item::{Item, ItemKind};
use rivet_core::names;
use rivet_win::extra;
use rivet_win::menu::Entry;
use rivet_win::shell::{RECYCLE_BIN, THIS_PC};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const X_EJECT: u32 = 3100;
pub const X_FORMAT: u32 = 3101;
pub const X_LABEL: u32 = 3102;
pub const X_DISCONNECT: u32 = 3103;
pub const X_MAP: u32 = 3104;
pub const X_WALLPAPER: u32 = 3110;
pub const X_ROT_L: u32 = 3111;
pub const X_ROT_R: u32 = 3112;
pub const X_RUNAS: u32 = 3113;
pub const X_MOUNT: u32 = 3114;
pub const X_KEEP: u32 = 3115;
pub const X_FREE: u32 = 3116;
pub const X_OPEN_LOC: u32 = 3117;
pub const X_SHARE: u32 = 3118;
pub const X_FAV: u32 = 3119;
pub const X_COPY_ADDR: u32 = 3120;
pub const X_EDIT_ADDR: u32 = 3121;
pub const X_PIN_UP: u32 = 3122;
pub const X_PIN_DOWN: u32 = 3123;
pub const X_UNBLOCK: u32 = 3124;
pub const X_COLLAPSE_GROUPS: u32 = 3125;
pub const X_EXPAND_GROUPS: u32 = 3126;
pub const X_REMOVE_RECENT: u32 = 3127;
pub const X_EDIT: u32 = 3128;
pub const X_INSTALL_FONT: u32 = 3129;
pub const X_PREVIEW: u32 = 3160;
pub const X_COPY_TREE: u32 = 3161;
pub const X_OPEN_CODE: u32 = 3162;
pub const X_EMPTY_BIN: u32 = 3163;
pub const X_RESTORE_ALL: u32 = 3164;
/// Disconnect a mapped drive picked from a list: base + letter index.
pub const X_DISC_PICK: u32 = 3130;
/// New ▸ document type i.
pub const X_NEW: u32 = 3200;
pub const X_NEW_MAX: u32 = 3400;
/// Recent search i.
pub const X_RECENT_SEARCH: u32 = 3400;

thread_local! {
    /// The drive whose label is being edited, or the tree node a menu was opened on.
    static TARGET: RefCell<String> = const { RefCell::new(String::new()) };
    static TASKBAR: RefCell<Option<extra::Taskbar>> = const { RefCell::new(None) };
    static JUMP_KEY: RefCell<String> = const { RefCell::new(String::new()) };
    static TIP_CANCEL: RefCell<Option<Arc<AtomicBool>>> = const { RefCell::new(None) };
}

fn ext_of(p: &str) -> String {
    rivet_core::item::extension_of(names::leaf(p))
}

fn is_drive_root(p: &str) -> bool {
    p.len() <= 3 && p.as_bytes().get(1) == Some(&b':')
}

pub fn is_image(p: &str) -> bool {
    matches!(ext_of(p).as_str(), "jpg" | "jpeg" | "png" | "bmp" | "gif" | "tif" | "tiff" | "jfif" | "webp")
}

fn is_program(p: &str) -> bool {
    matches!(ext_of(p).as_str(), "exe" | "bat" | "cmd" | "msi" | "com" | "ps1")
}

fn is_mountable(p: &str) -> bool {
    matches!(ext_of(p).as_str(), "iso" | "vhd" | "vhdx" | "img")
}

thread_local! {
    static HOVER: RefCell<(String, std::time::Instant)> = RefCell::new((String::new(), std::time::Instant::now()));
}

/// Seconds the pointer has rested on this item ("" when on no item).
pub fn hover_item(path: &str) -> f32 {
    HOVER.with(|h| {
        let mut h = h.borrow_mut();
        if h.0 != path {
            *h = (path.to_string(), std::time::Instant::now());
        }
        if path.is_empty() {
            0.0
        } else {
            h.1.elapsed().as_secs_f32()
        }
    })
}

thread_local! {
    static BLOCKED: RefCell<(String, bool)> = RefCell::new((String::new(), false));
}

pub const BLOCKED_PREVIEW: &str = "This file came from the internet, so its preview is turned off to protect this PC. If you trust it, open Properties and choose Unblock.";

/// Mark of the Web check for the previewed file, read once per file.
pub fn blocked_cached(path: &str) -> bool {
    BLOCKED.with(|b| {
        let mut b = b.borrow_mut();
        if b.0 != path {
            *b = (path.to_string(), extra::is_blocked(path));
        }
        b.1
    })
}

/// Forget the cached check (after Unblock).
pub fn forget_blocked() {
    BLOCKED.with(|b| b.borrow_mut().0.clear());
}

pub fn set_target(s: &str) {
    TARGET.with(|t| *t.borrow_mut() = s.to_string());
}

pub fn target() -> String {
    TARGET.with(|t| t.borrow().clone())
}

impl App {
    fn drive_of(&self, root: &str) -> Option<rivet_win::fs::Drive> {
        self.drives.iter().find(|d| d.root.eq_ignore_ascii_case(root)).cloned()
    }

    /// Entries Explorer shows for drives, images, programs, disk images, cloud files and
    /// shortcuts. Added to Rivet's item menu.
    pub fn extra_item_entries(&self, paths: &[String]) -> Vec<Entry> {
        let mut e = Vec::new();
        if paths.is_empty() {
            return e;
        }
        let one = paths.len() == 1;
        let p0 = paths[0].as_str();
        if one && is_drive_root(p0) {
            if let Some(d) = self.drive_of(p0) {
                use rivet_win::fs::DriveKind::*;
                let system = std::env::var("SystemDrive").map(|s| p0.to_lowercase().starts_with(&s.to_lowercase())).unwrap_or(false);
                if matches!(d.kind, Removable | Optical) {
                    e.push(Entry::item(X_EJECT, "Eject"));
                }
                if matches!(d.kind, Fixed | Removable) && !system && d.ready {
                    e.push(Entry::item(X_FORMAT, "Format…"));
                }
                if matches!(d.kind, Fixed | Removable) && d.ready {
                    e.push(Entry::item(X_LABEL, "Rename drive…"));
                }
                if d.kind == Network {
                    e.push(Entry::item(X_DISCONNECT, "Disconnect"));
                }
                if !e.is_empty() {
                    e.push(Entry::Separator);
                }
            }
            return e;
        }
        if one && is_image(p0) {
            e.push(Entry::item(X_WALLPAPER, "Set as desktop background"));
        }
        if paths.iter().all(|p| extra::can_rotate(p)) {
            e.push(Entry::item(X_ROT_R, "Rotate right"));
            e.push(Entry::item(X_ROT_L, "Rotate left"));
        }
        if one && is_program(p0) {
            e.push(Entry::item(X_RUNAS, "Run as administrator"));
        }
        if one && is_mountable(p0) {
            e.push(Entry::item(X_MOUNT, "Mount"));
        }
        if one && ext_of(p0) == "lnk" {
            e.push(Entry::item(X_OPEN_LOC, "Open file location"));
        }
        if paths.iter().any(|p| extra::in_cloud(p)) {
            e.push(Entry::item(X_KEEP, "Always keep on this device"));
            e.push(Entry::item(X_FREE, "Free up space"));
        }
        if one && !rivet_win::fs::is_dir(p0) && extra::is_blocked(p0) {
            e.push(Entry::item(X_UNBLOCK, "Unblock (downloaded from the internet)"));
        }
        if paths.iter().all(|p| !rivet_win::fs::is_dir(p)) {
            let fav = paths.iter().all(|p| self.is_favorite(p));
            e.push(Entry::item(X_FAV, if fav { "Remove from Favorites" } else { "Add to Favorites" }));
        }
        if paths.iter().all(|p| !rivet_win::fs::is_dir(p)) {
            e.push(Entry::item(X_SHARE, "Share"));
        }
        if !e.is_empty() {
            e.push(Entry::Separator);
        }
        e
    }

    /// Entries for a This PC background menu: map and disconnect network drives.
    pub fn extra_background_entries(&self) -> Vec<Entry> {
        let mut e = Vec::new();
        let path = self.cur_path();
        if path == THIS_PC {
            e.push(Entry::Separator);
            e.push(Entry::item(X_MAP, "Map network drive…"));
            let mapped: Vec<Entry> = self
                .drives
                .iter()
                .filter(|d| d.kind == rivet_win::fs::DriveKind::Network)
                .filter_map(|d| {
                    let c = d.root.chars().next()?.to_ascii_uppercase();
                    Some(Entry::item(X_DISC_PICK + (c as u32 - 'A' as u32), d.display()))
                })
                .collect();
            if !mapped.is_empty() {
                e.push(Entry::Sub { text: "Disconnect network drive".into(), items: mapped });
            }
        }
        if self.view().map(|v| !v.headers.is_empty()).unwrap_or(false) {
            e.push(Entry::Separator);
            e.push(Entry::item(X_COLLAPSE_GROUPS, "Collapse all groups"));
            e.push(Entry::item(X_EXPAND_GROUPS, "Expand all groups"));
        }
        e
    }

    /// Breadcrumb and tree extras: Copy/Edit address on a crumb, reorder a pinned folder.
    pub fn nav_extra_entries(&self, path: &str, crumb: bool) -> Vec<Entry> {
        let mut e = Vec::new();
        if crumb {
            e.push(Entry::item(X_COPY_ADDR, "Copy address"));
            e.push(Entry::item(X_EDIT_ADDR, "Edit address"));
        } else if is_drive_root(path) {
            // Drive nodes: Eject, Format, Rename drive, Disconnect.
            return self.extra_item_entries(&[path.to_string()]);
        } else if let Some(i) = self.settings.pins.iter().position(|p| p.path.eq_ignore_ascii_case(path)) {
            e.push(Entry::with(X_PIN_UP, "Move up", i > 0, false));
            e.push(Entry::with(X_PIN_DOWN, "Move down", i + 1 < self.settings.pins.len(), false));
        }
        if !e.is_empty() {
            e.push(Entry::Separator);
        }
        e
    }

    pub fn is_favorite(&self, p: &str) -> bool {
        self.settings.favorites.iter().any(|f| f.eq_ignore_ascii_case(p))
    }

    /// Menu ids from the lists above. `target` is the tree / crumb node, if any.
    pub fn extra_menu(&mut self, id: u32, target: Option<&str>) -> bool {
        let hwnd = self.hwnd;
        let paths: Vec<String> = match target {
            Some(t) => vec![t.to_string()],
            None => self.selected_paths(),
        };
        let p0 = paths.first().cloned().unwrap_or_default();
        match id {
            X_EJECT => {
                let root = p0.clone();
                self.modals.push(Modal::Run(Box::new(move |_| {
                    let _ = rivet_win::menu::invoke_verb(hwnd, &[root], "eject");
                })));
                self.refresh_drives_later();
            }
            X_FORMAT => {
                let root = p0.clone();
                self.modals.push(Modal::Run(Box::new(move |_| extra::format_drive(hwnd, &root))));
                self.refresh_drives_later();
            }
            X_LABEL => {
                let cur = self.drive_of(&p0).map(|d| d.label).unwrap_or_default();
                set_target(&p0);
                self.open_overlay(OverlayKind::DriveLabel);
                crate::edits::set_text(self.edits.field, &cur);
                crate::edits::focus_select_all(self.edits.field);
            }
            X_DISCONNECT => self.disconnect(p0.chars().next().unwrap_or('?')),
            X_MAP => self.open_overlay(OverlayKind::MapDrive),
            X_WALLPAPER => {
                worker::spawn("rivet-wallpaper", move || {
                    let r = extra::set_wallpaper(&p0);
                    post(Msg::Done { text: if r.is_ok() { "Desktop background set".into() } else { format!("Could not set the background: {}", r.err().map(|e| e.message()).unwrap_or_default()) }, error: false, refresh: Vec::new() });
                });
            }
            X_ROT_L | X_ROT_R => {
                let cw = id == X_ROT_R;
                worker::spawn("rivet-rotate", move || {
                    let mut failed = Vec::new();
                    for p in &paths {
                        if let Err(e) = extra::rotate_image(p, cw) {
                            failed.push(format!("{}: {}", names::leaf(p), e.message()));
                        }
                    }
                    let text = if failed.is_empty() { String::new() } else { format!("Could not rotate {}", failed.join("; ")) };
                    post(Msg::Done { error: !failed.is_empty(), text, refresh: paths });
                });
            }
            X_RUNAS => self.modals.push(Modal::Run(Box::new(move |_| {
                let _ = rivet_win::shell::verb(hwnd, &p0, "runas");
            }))),
            X_MOUNT => {
                self.modals.push(Modal::Run(Box::new(move |_| {
                    if rivet_win::shell::verb(hwnd, &p0, "mount").is_err() {
                        let _ = rivet_win::shell::open(hwnd, &p0);
                    }
                })));
                self.refresh_drives_later();
            }
            X_OPEN_LOC => match rivet_win::shell::resolve_shortcut(&p0) {
                Some(t) => match names::parent(&t) {
                    Some(dir) => self.navigate_select(&dir, Some(t)),
                    None => self.navigate(&t),
                },
                None => self.toast("This shortcut doesn't point to a file or folder.", true),
            },
            X_KEEP | X_FREE => {
                let keep = id == X_KEEP;
                worker::spawn("rivet-cloud", move || {
                    let n = extra::set_cloud_pin(&paths, keep);
                    let text = if keep { format!("{n} item(s) will stay on this device") } else { format!("Freeing up space for {n} item(s)") };
                    post(Msg::Done { text, error: false, refresh: paths });
                });
            }
            X_UNBLOCK => {
                forget_blocked();
                if extra::unblock(&p0) {
                    self.toast("Unblocked", false);
                } else {
                    self.toast("Could not unblock this file.", true);
                }
            }
            X_SHARE => {
                self.modals.push(Modal::Run(Box::new(move |_| {
                    if rivet_win::menu::invoke_verb(hwnd, &paths, "Windows.ModernShare").is_err() {
                        post(Msg::Done { text: "Sharing isn't available for these items.".into(), error: true, refresh: Vec::new() });
                    }
                })));
            }
            X_FAV => {
                let all = paths.iter().all(|p| self.is_favorite(p));
                for p in &paths {
                    self.settings.favorites.retain(|f| !f.eq_ignore_ascii_case(p));
                    if !all {
                        self.settings.favorites.insert(0, p.clone());
                    }
                }
                self.settings.favorites.truncate(64);
                self.settings_dirty = true;
                self.save_settings();
                if self.cur_path() == HOME {
                    self.refresh();
                }
            }
            X_REMOVE_RECENT => {
                for p in &paths {
                    self.settings.recent_folders.retain(|r| !r.eq_ignore_ascii_case(p));
                    self.settings.frequent.retain(|k, _| !k.eq_ignore_ascii_case(p));
                    rivet_win::extra::forget_recent_file(p);
                }
                self.settings_dirty = true;
                self.save_settings();
                self.refresh();
            }
            X_EDIT => self.modals.push(Modal::Run(Box::new(move |_| {
                if rivet_win::shell::verb(hwnd, &p0, "edit").is_err() {
                    let _ = rivet_win::shell::run(hwnd, "notepad.exe", Some(&format!("\"{p0}\"")), None);
                }
            }))),
            X_INSTALL_FONT => self.modals.push(Modal::Run(Box::new(move |_| {
                let _ = rivet_win::shell::verb(hwnd, &p0, "install");
            }))),
            X_PREVIEW => self.open_overlay(OverlayKind::QuickLook),
            X_COPY_TREE => {
                let root = p0.clone();
                let filter = self.filter();
                worker::spawn("rivet-tree-text", move || {
                    let (text, n) = extra_tree_text(&root, filter);
                    rivet_win::clip::set_text(worker::hwnd(), &text);
                    post(Msg::Done { text: format!("Copied the tree of {} ({n} lines)", names::leaf(&root)), error: false, refresh: Vec::new() });
                });
            }
            X_OPEN_CODE => {
                if let Some(code) = code_editor() {
                    let _ = rivet_win::shell::run(hwnd, &code, Some(&format!("\"{p0}\"")), None);
                }
            }
            X_EMPTY_BIN => self.empty_bin(),
            X_RESTORE_ALL => self.restore_all(),
            X_COPY_ADDR => {
                rivet_win::clip::set_text(hwnd, &p0);
            }
            X_EDIT_ADDR => self.begin_address(),
            X_PIN_UP | X_PIN_DOWN => {
                if let Some(i) = self.settings.pins.iter().position(|p| p.path.eq_ignore_ascii_case(&p0)) {
                    let j = if id == X_PIN_UP { i.checked_sub(1) } else { (i + 1 < self.settings.pins.len()).then_some(i + 1) };
                    if let Some(j) = j {
                        self.settings.pins.swap(i, j);
                        self.settings_dirty = true;
                        self.save_settings();
                        self.rebuild_nav();
                        if self.cur_path() == HOME {
                            self.refresh();
                        }
                    }
                }
            }
            X_COLLAPSE_GROUPS | X_EXPAND_GROUPS => {
                let key = self.key();
                if let Some(v) = self.views.get_mut(&key) {
                    if id == X_COLLAPSE_GROUPS {
                        let labels: Vec<String> = v.headers.iter().map(|h| h.label.clone()).collect();
                        v.collapsed.extend(labels);
                    } else {
                        v.collapsed.clear();
                    }
                    v.dirty = true;
                }
            }
            _ if (X_DISC_PICK..X_DISC_PICK + 26).contains(&id) => self.disconnect((b'A' + (id - X_DISC_PICK) as u8) as char),
            _ if (X_NEW..X_NEW_MAX).contains(&id) => {
                let i = (id - X_NEW) as usize;
                if let Some(t) = extra::shellnew_types().get(i) {
                    self.new_from_template(t);
                }
            }
            _ if (X_RECENT_SEARCH..X_RECENT_SEARCH + 20).contains(&id) => {
                if let Some(q) = self.settings.recent_searches.get((id - X_RECENT_SEARCH) as usize).cloned() {
                    self.set_search_text(&q);
                    self.start_search(&q);
                }
            }
            _ => return false,
        }
        self.invalidate();
        true
    }

    fn disconnect(&mut self, letter: char) {
        match extra::disconnect_drive(letter) {
            Ok(()) => {
                self.toast(format!("Disconnected {letter}:"), false);
                self.refresh_drives_later();
                if self.cur_path().to_uppercase().starts_with(&format!("{letter}:")) {
                    self.navigate(THIS_PC);
                }
            }
            Err(e) => self.toast(format!("Could not disconnect {letter}: {e}"), true),
        }
    }

    /// The Map network drive prompt: "\\server\share", optionally after a letter ("Z: \\server\share").
    pub fn map_drive_from(&mut self, text: &str) {
        let t = text.trim();
        if t.is_empty() {
            return;
        }
        let (letter, remote) = match t.split_once(char::is_whitespace) {
            Some((l, r)) if l.len() == 2 && l.ends_with(':') && l.chars().next().unwrap().is_ascii_alphabetic() => (l.chars().next().map(|c| c.to_ascii_uppercase()), r.trim().to_string()),
            _ => (None, t.to_string()),
        };
        let remote = remote.trim_matches('"').trim_end_matches('\\').to_string();
        if !remote.starts_with("\\\\") {
            self.toast("Type a network folder such as \\\\server\\share.", true);
            return;
        }
        let hwnd = self.hwnd;
        self.modals.push(Modal::Run(Box::new(move |_| {
            // Windows asks for a user name and password here when the share needs them.
            let r = extra::map_drive(hwnd, letter, &remote, true);
            post(Msg::Mapped { remote, result: r });
        })));
    }

    pub fn set_drive_label_from(&mut self, text: &str) {
        let root = target();
        match extra::set_drive_label(&root, text.trim()) {
            Ok(()) => {
                self.refresh_drives();
                self.rebuild_nav();
                if self.cur_path() == THIS_PC {
                    self.refresh();
                }
            }
            Err(e) => self.toast(format!("Could not rename the drive: {e}"), true),
        }
    }

    fn new_from_template(&mut self, t: &extra::NewType) {
        if !self.can_write_here() {
            return;
        }
        let dir = self.cur_path();
        let base = format!("New {}{}", t.label, t.ext);
        let name = names::unique_name(&base, false, |n| rivet_win::fs::exists(&names::join(&dir, n)));
        let path = names::join(&dir, &name);
        match extra::create_from_template(t, &path) {
            Ok(()) => {
                self.journal.record(rivet_core::journal::Op::Create { path: path.clone() });
                self.select_and_rename(path);
            }
            Err(e) => self.toast(e.to_string(), true),
        }
    }

    /// New ▸ entries for the document types installed apps registered (Word, Excel, ...).
    pub fn new_type_entries(&self) -> Vec<Entry> {
        let w = self.can_write_here();
        let types = extra::shellnew_types_if_ready();
        let mut e: Vec<Entry> = Vec::new();
        if let Some(types) = types {
            if !types.is_empty() {
                e.push(Entry::Separator);
            }
            for (i, t) in types.iter().enumerate().take((X_NEW_MAX - X_NEW) as usize) {
                e.push(Entry::with(X_NEW + i as u32, t.label.clone(), w, false));
            }
        }
        e
    }

    /// Typed in the address bar: run programs and open web addresses, as Explorer does.
    /// Returns true when it handled the text.
    pub fn run_address(&mut self, text: &str) -> bool {
        let t = text.trim();
        if t.is_empty() {
            return false;
        }
        let low = t.to_lowercase();
        if low.starts_with("http://") || low.starts_with("https://") || low.starts_with("www.") || low.starts_with("mailto:") || low.starts_with("ms-settings:") {
            let url = if low.starts_with("www.") { format!("https://{t}") } else { t.to_string() };
            let _ = rivet_win::shell::open_url(&url);
            return true;
        }
        if let Some(p) = self.resolve_input(t) {
            if !Self::is_fs_path(&p) || rivet_win::fs::exists(&p) {
                return false;
            }
        }
        // "notepad", "cmd /k dir", "\"C:\\Tools\\x.exe\" --flag": a program on PATH or App Paths.
        let (prog, args) = if let Some(rest) = t.strip_prefix('"') {
            match rest.split_once('"') {
                Some((p, a)) => (p.to_string(), a.trim().to_string()),
                None => (rest.to_string(), String::new()),
            }
        } else {
            match t.split_once(' ') {
                Some((p, a)) => (p.to_string(), a.trim().to_string()),
                None => (t.to_string(), String::new()),
            }
        };
        if prog.contains('\\') && !rivet_win::fs::exists(&prog) {
            return false;
        }
        let hwnd = self.hwnd;
        let dir = self.cur_path();
        let dir = Self::is_fs_path(&dir).then_some(dir);
        rivet_win::shell::run(hwnd, &prog, (!args.is_empty()).then_some(args.as_str()), dir.as_deref()).is_ok()
    }

    /// Record a search for the recent-searches list.
    pub fn remember_search(&mut self, q: &str) {
        let q = q.trim();
        if q.len() < 2 {
            return;
        }
        self.settings.recent_searches.retain(|s| !s.eq_ignore_ascii_case(q));
        self.settings.recent_searches.insert(0, q.to_string());
        self.settings.recent_searches.truncate(12);
        self.settings_dirty = true;
    }

    pub fn recent_search_menu(&mut self, pt: windows::Win32::Foundation::POINT) -> bool {
        if self.settings.recent_searches.is_empty() {
            return false;
        }
        let mut entries: Vec<Entry> = self.settings.recent_searches.iter().enumerate().map(|(i, s)| Entry::item(X_RECENT_SEARCH + i as u32, s.clone())).collect();
        entries.push(Entry::Separator);
        entries.push(Entry::item(X_RECENT_SEARCH + 19, "Clear search history"));
        self.modals.push(Modal::Menu {
            pt,
            entries,
            then: Box::new(|app, id| {
                if id == X_RECENT_SEARCH + 19 {
                    app.settings.recent_searches.clear();
                    app.settings_dirty = true;
                } else {
                    app.extra_menu(id, None);
                }
            }),
        });
        true
    }

    pub fn on_mapped(&mut self, remote: String, result: Result<char, String>) {
        match result {
            Ok(l) => {
                self.refresh_drives();
                self.rebuild_nav();
                self.navigate(&format!("{l}:\\"));
                self.toast(format!("{remote} is now drive {l}:"), false);
            }
            Err(e) => self.toast(format!("Could not map {remote}: {e}"), true),
        }
    }

    pub fn on_done(&mut self, text: String, error: bool, refresh: Vec<String>) {
        if !text.is_empty() {
            self.toast(text, error);
        }
        if !refresh.is_empty() {
            let low: Vec<String> = refresh.iter().map(|p| p.to_lowercase()).collect();
            self.bitmaps.retain(|k, _| !matches!(k, crate::worker::IconKey::Thumb(p, _) if low.contains(&p.to_lowercase())));
            let k = self.key();
            self.load(k, true);
        }
        self.invalidate();
    }

    /// Scroll a pane while something is dragged near its top or bottom edge.
    pub fn drag_autoscroll(&mut self) {
        if self.drop_hover.is_none() {
            return;
        }
        let (mx, my) = self.mouse;
        for pane in 0..self.pane_rects.len() {
            let pr = self.pane_rects[pane];
            if mx < pr.x || mx > pr.r() || my < pr.y - 4.0 || my > pr.b() + 4.0 {
                continue;
            }
            let top = pr.y + 56.0;
            let bottom = pr.b() - 28.0;
            let d = if my < top { -((top - my) / 2.0).clamp(4.0, 24.0) } else if my > bottom { ((my - bottom) / 2.0).clamp(4.0, 24.0) } else { 0.0 };
            if d == 0.0 {
                continue;
            }
            let key = self.key_for_pane(pane);
            if let Some(v) = self.views.get_mut(&key) {
                let before = v.scroll;
                v.scroll += d;
                v.clamp_scroll(pr.w, pr.h);
                if v.scroll != before {
                    self.invalidate();
                }
            }
        }
    }

    // ---------- taskbar and jump list ----------

    /// Mirror running transfers on the taskbar button.
    pub fn update_taskbar(&self) {
        let running: Vec<&crate::app::Job> = self.jobs.iter().filter(|j| j.finished.is_none()).collect();
        let progress = if running.is_empty() {
            None
        } else {
            let (d, t) = running.iter().fold((0u64, 0u64), |(d, t), j| (d + j.progress.done.load(Ordering::Relaxed) as u64, t + j.progress.total.load(Ordering::Relaxed).max(1) as u64));
            Some((d, t.max(1)))
        };
        let paused = running.iter().all(|j| j.progress.paused.load(Ordering::Relaxed)) && !running.is_empty();
        let hwnd = self.hwnd;
        TASKBAR.with(|t| {
            let mut t = t.borrow_mut();
            if t.is_none() {
                if progress.is_none() {
                    return;
                }
                *t = Some(extra::Taskbar::new());
            }
            if let Some(tb) = t.as_mut() {
                tb.set(hwnd, progress, if paused { 1 } else { 0 });
            }
        });
    }

    /// Pinned and recent folders in the taskbar jump list (rebuilt when they change).
    pub fn update_jump_list(&self) {
        let pins: Vec<(String, String)> = self.settings.pins.iter().filter(|p| Self::is_fs_path(&p.path)).map(|p| (if p.label.is_empty() { names::leaf(&p.path).to_string() } else { p.label.clone() }, p.path.clone())).collect();
        let recent: Vec<(String, String)> = self
            .settings
            .recent_folders
            .iter()
            .filter(|p| Self::is_fs_path(p) && !self.settings.is_pinned(p))
            .take(8)
            .map(|p| (self.label_for(p), p.clone()))
            .collect();
        let key = format!("{pins:?}{recent:?}");
        let changed = JUMP_KEY.with(|k| {
            let mut k = k.borrow_mut();
            if *k == key {
                false
            } else {
                *k = key;
                true
            }
        });
        if !changed {
            return;
        }
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        worker::spawn("rivet-jumplist", move || {
            let _ = extra::set_jump_list(&exe, &[("Pinned", pins), ("Recent", recent)]);
        });
    }

    // ---------- pop-up descriptions (infotips) ----------

    /// The pop-up description for an item: Explorer's type, size and date lines; folders list
    /// what they hold (worked out on a worker, see `Msg::Tip`).
    pub fn infotip_for(&mut self, it: &Item) -> Option<String> {
        if !self.settings.infotips {
            return None;
        }
        if let Some((p, t)) = &self.tip {
            if p == &it.path {
                return Some(t.clone());
            }
        }
        let mut lines: Vec<String> = Vec::new();
        match it.kind {
            ItemKind::Drive => {
                if let Some((free, total)) = it.capacity {
                    lines.push(format!("Free space: {}", rivet_core::format::size_short(free)));
                    lines.push(format!("Total size: {}", rivet_core::format::size_short(total)));
                }
            }
            ItemKind::Folder if Self::is_fs_path(&it.path) => {
                if it.created != 0 {
                    lines.push(format!("Date created: {}", rivet_win::dates::long(it.created)));
                }
                self.request_folder_tip(it);
            }
            _ => {
                if let Some(t) = it.type_name.clone().or_else(|| Some(rivet_win::shell::type_name(it))) {
                    if !t.is_empty() {
                        lines.push(format!("Type: {t}"));
                    }
                }
                if let Some(s) = it.size {
                    lines.push(format!("Size: {}", rivet_core::format::size_short(s)));
                }
                if it.modified != 0 {
                    lines.push(format!("Date modified: {}", rivet_win::dates::long(it.modified)));
                }
                if let Some(o) = &it.origin {
                    if self.cur_path() == RECYCLE_BIN {
                        lines.push(format!("Original location: {o}"));
                    }
                }
                if let Some(state) = extra::cloud_state(&it.path, it.attributes) {
                    lines.push(
                        match state {
                            extra::CloudState::OnlineOnly => "Available when online",
                            extra::CloudState::Local => "Available on this device",
                            extra::CloudState::Pinned => "Always available on this device",
                        }
                        .to_string(),
                    );
                }
            }
        }
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    fn request_folder_tip(&mut self, it: &Item) {
        let path = it.path.clone();
        if TIP_CANCEL.with(|c| c.borrow().is_some()) && self.tip_pending.as_deref() == Some(path.as_str()) {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        TIP_CANCEL.with(|c| {
            if let Some(old) = c.borrow_mut().replace(cancel.clone()) {
                old.store(true, Ordering::Relaxed);
            }
        });
        self.tip_pending = Some(path.clone());
        let sizes = self.settings.folder_tip_size;
        let created = it.created;
        let filter = self.filter();
        worker::spawn("rivet-tip", move || {
            let mut lines = Vec::new();
            if created != 0 {
                lines.push(format!("Date created: {}", rivet_win::dates::long(created)));
            }
            if sizes {
                let (b, _, _) = rivet_win::fs::folder_size(&path, &cancel);
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                lines.push(format!("Size: {}", rivet_core::format::size_short(b)));
            }
            let kids = rivet_win::fs::list(&path, filter).unwrap_or_default();
            let mut folders: Vec<&str> = kids.iter().filter(|k| k.is_container()).map(|k| k.name.as_str()).collect();
            let mut files: Vec<&str> = kids.iter().filter(|k| !k.is_container()).map(|k| k.name.as_str()).collect();
            folders.sort_by(|a, b| rivet_core::sort::natural_cmp(a, b));
            files.sort_by(|a, b| rivet_core::sort::natural_cmp(a, b));
            let list = |v: &[&str]| -> String {
                let mut s = v.iter().take(6).copied().collect::<Vec<_>>().join(", ");
                if v.len() > 6 {
                    s.push_str(", …");
                }
                s
            };
            if !folders.is_empty() {
                lines.push(format!("Folders: {}", list(&folders)));
            }
            if !files.is_empty() {
                lines.push(format!("Files: {}", list(&files)));
            }
            if kids.is_empty() {
                lines.push("Empty folder".into());
            }
            post(Msg::Tip { path, text: lines.join("\n") });
        });
    }
}

/// Windows' sharing-violation and lock messages ("being used by another process", "is open in").
pub fn is_in_use_error(msg: &str) -> bool {
    let m = msg.to_lowercase();
    m.contains("used by another process") || m.contains("is open in") || m.contains("0x80070020") || m.contains("locked a portion")
}

/// Visual Studio Code, if installed (per user or for all users).
pub fn code_editor() -> Option<String> {
    thread_local! {
        static CODE: RefCell<Option<Option<String>>> = const { RefCell::new(None) };
    }
    CODE.with(|c| {
        c.borrow_mut()
            .get_or_insert_with(|| {
                let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
                let pf = std::env::var("ProgramFiles").unwrap_or_default();
                // The isolated test profile moves LOCALAPPDATA; the real one is under the user profile.
                let profile = std::env::var("USERPROFILE").unwrap_or_default();
                [format!("{local}\\Programs\\Microsoft VS Code\\Code.exe"), format!("{profile}\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe"), format!("{pf}\\Microsoft VS Code\\Code.exe")].into_iter().find(|p| std::path::Path::new(p).exists())
            })
            .clone()
    })
}

/// A folder's tree as indented text (folders first, at most 5,000 lines).
fn extra_tree_text(root: &str, filter: rivet_win::fs::Filter) -> (String, usize) {
    let mut out = format!("{}\n", names::leaf(root));
    let mut lines = 1usize;
    fn walk(dir: &str, prefix: &str, filter: rivet_win::fs::Filter, out: &mut String, lines: &mut usize) {
        let mut kids = rivet_win::fs::list(dir, filter).unwrap_or_default();
        kids.sort_by(|a, b| b.is_container().cmp(&a.is_container()).then_with(|| rivet_core::sort::natural_cmp(&a.name, &b.name)));
        let n = kids.len();
        for (i, k) in kids.into_iter().enumerate() {
            if *lines >= 5000 {
                out.push_str(&format!("{prefix}…\n"));
                return;
            }
            let last = i + 1 == n;
            out.push_str(&format!("{prefix}{}{}\n", if last { "└── " } else { "├── " }, k.name));
            *lines += 1;
            if k.kind == ItemKind::Folder && k.attributes & 0x400 == 0 {
                walk(&k.path, &format!("{prefix}{}", if last { "    " } else { "│   " }), filter, out, lines);
            }
        }
    }
    walk(root, "", filter, &mut out, &mut lines);
    (out, lines)
}

/// Load the New menu's document types in the background at startup (the registry scan takes
/// a moment).
/// Build one file menu and one folder menu in the background, so the installed shell
/// extensions (7-Zip, WinRAR, Git, ...) are loaded before the first right-click instead of
/// during it (about 0.5 s the first time, 0.1 s after).
pub fn warm_context_menus(hwnd: isize) {
    worker::spawn("rivet-warm-menus", move || {
        std::thread::sleep(std::time::Duration::from_millis(800));
        let dir = std::env::temp_dir().join("rivet-warm");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("warm.txt");
        let _ = std::fs::write(&file, b"");
        let (d, f) = (dir.to_string_lossy().to_string(), file.to_string_lossy().to_string());
        let h = windows::Win32::Foundation::HWND(hwnd as *mut _);
        // Token 0 never matches an open menu, so these results are dropped.
        crate::shellmenu::build(0, h, vec![f], Some(d.clone()), false);
        crate::shellmenu::build(0, h, vec![d.clone()], Some(d.clone()), false);
        crate::shellmenu::build(0, h, Vec::new(), Some(d), false);
    });
}

pub fn prefetch() {
    worker::spawn("rivet-shellnew", || {
        let _ = extra::shellnew_types();
        // The Open with dialog's installed programs.
        let _ = extra::installed_programs();
    });
}
