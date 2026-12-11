//! Application state and every command. Painting lives in paint.rs, input in input.rs.

use crate::gfx::{Gfx, Rect};
use crate::menus::{redo_op, undo_op};
use crate::theme::{palette, Palette};
use crate::view::{SearchRun, View};
use crate::worker::{self, post, IconKey, IconLoader, Msg};
use rivet_core::commands::Cmd;
use rivet_core::journal::{Journal, Op};
use rivet_core::names;
use rivet_core::settings::{Settings, StartLocation, ViewMode};
use rivet_core::sort::{Column, GroupBy, SortKey};
use rivet_core::workspace::{TabId, Workspace};
use rivet_core::{Item, ItemKind};
use rivet_win::fileop::{Kind as OpKind, Outcome, Progress, Request};
use rivet_win::menu::{Choice, Entry};
use rivet_win::shell::{self, HOME, RECYCLE_BIN, THIS_PC};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

pub const TITLE_H: f32 = 48.0;
pub const NAV_H: f32 = 48.0;
pub const CMD_H: f32 = 42.0;
pub const STATUS_H: f32 = 28.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    /// The pin at the end of a pinned row: unpin it.
    NavUnpin(String),
    /// The operations window's More / Fewer details.
    OpsDetails,
    /// A scroll bar drawn by scrollbars.rs.
    ScrollBar(crate::scrollbars::Area),
    CompareAction(u8),
    PageClose,
    PageBack,
    PageSection(usize),
    PageRow(usize),
    PageChoice(usize, usize),
    OpenSettings,
    SidebarToggle,
    DialogButton(usize),
    DialogPanel,
    DialogBackdrop,
    ProgressCard(u64),
    TermPanel,
    TermClose,
    TermHide,
    TermCd,
    TermToggle,
    TermResize,
    PropsPanel,
    PropsBackdrop,
    PropsClose,
    PropsDone,
    PropsToggle(u8),
    PropsButton(u8),
    DlDest(usize),
    DlExtract,
    DlStart,
    DlCancel,
    DlPanel,
    DlBackdrop,
    OwApp(usize),
    OwOnce,
    OwAlways,
    OwCancel,
    OwPanel,
    OwBackdrop,
    OwWinDefaults,
    PropsCopy(String),
    MenuItem(usize, usize),
    MenuPanel,
    Caption,
    Min,
    Max,
    Close,
    Tab(usize),
    TabClose(usize),
    NewTab,
    Back,
    Forward,
    Up,
    Refresh,
    History,
    Crumb(String),
    CrumbMenu(String),
    Address,
    Search,
    Cmd(Cmd),
    NewMenu,
    SortMenu,
    ViewMenu,
    MoreMenu,
    RecycleEmpty,
    RecycleRestore,
    Nav(String),
    NavToggle(String),
    NavResize,
    InspectorResize,
    Pane(usize),
    PaneHeader(usize),
    ColHeader(usize, Column),
    ColResize(usize, Column),
    VScroll(usize),
    Group(usize, usize),
    StatusView(ViewMode),
    Jobs,
    JobCancel(u64),
    JobPause(u64),
    JobsClear,
    UpdateNow,
    UpdateLater,
    ToastAction,
    ToastClose,
    Overlay,
    OverlayItem(usize),
    OverlayClose,
    Retry,
    OpenInExplorer,
    Checkbox(usize, usize),
    /// Storage treemap cell (child index), back up a level, duplicate row (set, file), tool button.
    ToolCell(usize),
    ToolBack,
    ToolRow(usize, usize),
    ToolButton(u8),
}

/// Something that must run outside the App borrow because it pumps messages.
pub enum Modal {
    Menu { pt: POINT, entries: Vec<Entry>, then: Box<dyn FnOnce(&mut App, u32)> },
    ShellMenu { pt: POINT, paths: Vec<String>, folder: Option<String>, own: Vec<Entry>, extended: bool, then: Box<dyn FnOnce(&mut App, Choice)> },
    Drag { paths: Vec<String> },
    Confirm { title: String, main: String, content: String, danger: bool, then: Box<dyn FnOnce(&mut App, bool)> },
    Run(Box<dyn FnOnce(HWND)>),
}

pub enum Press {
    Marquee { pane: usize, x0: f32, y0: f32, base: Option<Vec<bool>>, moved: bool },
    Item { pane: usize, pos: usize, x0: f32, y0: f32, ctrl: bool, shift: bool, was_selected: bool },
    ColResize { pane: usize, col: Column, x0: f32, w0: f32 },
    NavResize { x0: f32, w0: f32 },
    InspectorResize { x0: f32, w0: f32 },
    Tab { index: usize, x0: f32, moved: bool, torn: bool },
    ColDrag { pane: usize, col: Column, x0: f32, moved: bool },
    /// A finger on the list: a drag pans, a tap acts as a click.
    Pan { pane: usize, x0: f32, y0: f32, s0: f32, moved: bool, ctrl: bool, shift: bool },
    /// A sidebar entry or breadcrumb pressed: a drag carries the folder, a click opens it.
    Location { path: String, x0: f32, y0: f32 },
    TermResize { y0: f32, h0: f32 },
    Scroll { pane: usize, y0: f32, s0: f32 },
    /// Dragging a scrollbars.rs thumb: scroll = s0 + (pointer - at0) * per_px.
    Bar { area: crate::scrollbars::Area, at0: f32, s0: f32, per_px: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Address,
    Rename { pane: usize, multi: bool },
    Overlay,
}

pub struct Edits {
    pub address: HWND,
    pub search: HWND,
    pub rename: HWND,
    pub field: HWND,
}

pub struct Job {
    pub id: u64,
    pub label: String,
    pub progress: Arc<Progress>,
    pub started: std::time::Instant,
    pub finished: Option<Result<String, String>>,
    pub kind: OpKind,
    pub sources: Vec<String>,
    pub dest: Option<String>,
    pub cut_paste: bool,
    pub record: bool,
}

pub struct Toast {
    pub text: String,
    pub action: Option<(String, Cmd)>,
    pub until: std::time::Instant,
    pub error: bool,
}

pub enum OverlayKind {
    Palette,
    Help,
    SelectPattern,
    BatchRename,
    About,
    /// Treemap of what takes space under the current folder.
    Storage,
    /// Files with identical contents.
    Duplicates,
    /// Large preview of the focused item (Space).
    QuickLook,
    EditTags,
    EditNote,
    Download,
    Connect,
    AddRule,
    /// Two-pane compare and sync.
    Compare,
    MapDrive,
    DriveLabel,
    /// Add any file or folder to the navigation pane (or one of its groups).
    AddPin,
    /// Name a new navigation pane group, or rename one.
    GroupName,
}

pub struct Overlay {
    pub kind: OverlayKind,
    pub sel: usize,
    pub query: String,
    pub items: Vec<(String, String, PaletteAction)>,
}

#[derive(Clone)]
pub enum PaletteAction {
    Cmd(Cmd),
    Go(String),
    Setting(usize),
    Plugin(usize),
}

pub struct NavNode {
    pub path: String,
    pub label: String,
    pub depth: u32,
    pub expandable: bool,
    pub expanded: bool,
    pub icon: NavIcon,
    pub section: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NavIcon {
    Home,
    Folder,
    Drive,
    Pc,
    Network,
    Bin,
    Known(u32),
    /// A file listed in the tree (its real icon is drawn).
    File,
    /// A folder drawn with its own Windows icon (Desktop, Downloads, ...).
    Shell,
}

pub struct Inspector {
    pub path: String,
    pub size: Option<(u64, u64, u64)>,
    pub size_cancel: Arc<AtomicBool>,
    pub preview: Option<String>,
    pub preview_path: String,
}

pub struct App {
    pub hwnd: HWND,
    pub gfx: Gfx,
    pub pal: Palette,
    pub settings: Settings,
    pub settings_path: PathBuf,
    pub settings_dirty: bool,
    pub ws: Workspace,
    pub views: HashMap<(TabId, usize), View>,
    pub w: f32,
    pub h: f32,
    pub hits: Vec<(Rect, Hit)>,
    pub hover: Option<Hit>,
    pub mouse: (f32, f32),
    pub press: Option<Press>,
    pub edits: Edits,
    pub editing: Option<EditKind>,
    pub icons: IconLoader,
    pub bitmaps: HashMap<IconKey, Option<ID2D1Bitmap>>,
    pub bitmap_epoch: u64,
    pub jobs: Vec<Job>,
    pub jobs_open: bool,
    pub journal: Journal,
    pub modals: Vec<Modal>,
    pub popup: Option<crate::popup::Popup>,
    pub term: Option<crate::terminal::Term>,
    pub term_open: bool,
    /// Git working tree of the open folder: (root, status).
    pub git: Option<(String, rivet_core::git::Status)>,
    pub default_fm: bool,
    pub plugins: Vec<rivet_core::plugins::Plugin>,
    pub plugin_errors: Vec<String>,
    pub props: Option<crate::properties::Props>,
    pub dialogs: Vec<crate::dialog::Dialog>,
    pub page: Option<crate::settings_page::Page>,
    /// Colour labels, tags and notes.
    pub meta: rivet_core::meta::Meta,
    /// Items whose tags or note are being edited.
    pub label_targets: Vec<String>,
    pub compare: Option<crate::organize::CompareRun>,
    /// Sidebar open amount (0 hidden .. 1 shown), animated toward the setting.
    pub nav_t: f32,
    /// When the hovered target last changed (hover backgrounds fade in).
    pub hover_since: std::time::Instant,
    /// When the open folder last changed (the listing fades in).
    pub loc_since: std::time::Instant,
    /// When the current overlay opened.
    pub overlay_since: std::time::Instant,
    pub nav_at: std::time::Instant,
    /// Set during paint when something is mid-animation; the window repaints at ~60 Hz.
    pub animating: bool,
    pub overlay: Option<Overlay>,
    pub toast: Option<Toast>,
    pub nav_nodes: Vec<NavNode>,
    pub nav_expanded: HashSet<String>,
    /// (path, name, is folder): folders first, then files when `tree_files` is on.
    pub nav_children: HashMap<String, Vec<(String, String, bool)>>,
    pub nav_scroll: f32,
    pub drives: Vec<rivet_win::fs::Drive>,
    /// Phones, cameras and other Shell devices in This PC (found on a worker).
    pub devices: Vec<Item>,
    /// Display names of Shell paths seen in listings (a phone's id path -> "Pixel 8").
    pub shell_names: HashMap<String, String>,
    pub user_folders: Vec<rivet_win::fs::Known>,
    pub cut: HashSet<String>,
    pub cut_seq: u32,
    pub drop_hover: Option<String>,
    pub update: crate::updater::State,
    pub update_banner: bool,
    pub inspector: Inspector,
    pub next_token: u64,
    pub search_due: Option<std::time::Instant>,
    pub pane_rects: Vec<Rect>,
    pub fullscreen: bool,
    pub caption_hover: Option<Hit>,
    pub focus_nav: bool,
    pub nav_focus: usize,
    pub last_click: (std::time::Instant, f32, f32),
    pub rename_target: Option<String>,
    pub closing: bool,
    pub scroll_to_focus_later: Option<(TabId, usize)>,
    pub pending_rename_now: bool,
    pub pending_rename_layout: bool,
    pub sizes: HashMap<String, u64>,
    pub update_manifest: Option<rivet_update::Manifest>,
    pub rename_due: Option<(std::time::Instant, String)>,
    pub last_save: std::time::Instant,
    pub sidebar_rect: Rect,
    pub search_rect: Option<Rect>,
    pub address_rect: Option<Rect>,
    pub rename_rect: Option<Rect>,
    pub field_rect: Option<Rect>,
    /// Spring-loading while dragging: what the pointer rests on and since when.
    pub spring: Option<(String, std::time::Instant, bool)>,
    /// Scroll the tree to the current folder once its node exists.
    pub nav_reveal: bool,
    /// Where a Windows preview handler should draw this frame (file, layout rect).
    pub handler_target: Option<(String, Rect)>,
    /// The last preview handler failure (file, message).
    pub handler_error: Option<(String, String)>,
    /// Text loaded for Quick Look (file, text if it is text).
    pub quick_text: Option<(String, Option<String>)>,
    pub storage: Option<crate::tools::Storage>,
    pub dups: Option<crate::tools::Dups>,
    /// The last pop-up description worked out on a worker (path, text), and the one asked for.
    pub tip: Option<(String, String)>,
    pub tip_pending: Option<String>,
    pub perf_paint: Option<std::time::Instant>,
    /// Values easing towards a target (see `App::tween`), by key.
    pub tweens: HashMap<String, crate::paint::Tween>,
    pub frame: u64,
    /// The tree node expanded last and when: its children fade in.
    pub expand_anim: Option<(String, std::time::Instant)>,
    /// The download dialog, while open.
    pub dl: Option<crate::download::Dl>,
    pub ow: Option<crate::openwith::Ow>,
    /// The context menu waiting for its Shell part: (shell-menu token, popup opened at).
    pub shell_menu: Option<(u64, std::time::Instant)>,
    /// The group the Add / group-name box acts on (empty: top of the pane / a new group).
    pub pin_group_target: String,
    /// A pinned item to move into the group being named.
    pub pin_move_pending: Vec<String>,
    /// The group a new group goes inside ("" = top level).
    pub pin_group_parent: String,
    /// The group header being dragged in the navigation pane, and the row under the pointer.
    pub group_drag: Option<(String, bool)>,
    /// Cancels the background folder-size pass of the last folder opened.
    pub size_pass: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// The file operations window, while something runs.
    pub ops: Option<crate::opswin::OpsWin>,
    /// Where each scroll bar was drawn at the last paint (see scrollbars.rs).
    pub scroll_geo: HashMap<crate::scrollbars::Area, crate::scrollbars::Geo>,
    /// What to do with the Shell command the shell-menu thread is running.
    pub shell_then: Option<(u64, Box<dyn FnOnce(&mut App, rivet_win::menu::Choice)>)>,
}

/// Group heading for an item (virtual pages such as This PC group by their Shell type).
pub fn group_label_for(virtual_page: bool, group: GroupBy, i: &Item) -> String {
    if virtual_page {
        return i.type_name.clone().unwrap_or_default();
    }
    rivet_core::sort::group_label(i, group, rivet_win::now_filetime(), &|x| shell::type_name(x))
}

/// Timing notes for performance work (RIVET_PERF=<file>).
pub fn perf(label: &str, t: std::time::Instant) {
    if let Some(f) = std::env::var_os("RIVET_PERF") {
        let line = format!("{label} {:.1} ms
", t.elapsed().as_secs_f64() * 1000.0);
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(f).and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
    }
}

thread_local! {
    /// Watch tokens with a re-list in flight, and whether another change came in meanwhile.
    static RELISTING: std::cell::RefCell<HashMap<u64, bool>> = std::cell::RefCell::new(HashMap::new());
}

pub fn settings_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Rivet").join("settings.json")
}

/// The Linux node: WSL distributions are shares on this server.
pub const WSL: &str = r"\\wsl.localhost";

pub fn vk(path: &str) -> String {
    path.trim_end_matches('\\').to_lowercase()
}

/// The navigation pane's "Add a folder" row (not a location).
pub const ADD_PIN: &str = "rivet:add-pin";

impl App {
    /// The tree row to highlight for the open folder: the row itself, or when it is not shown
    /// (its parents are collapsed), the deepest shown row that contains it.
    pub fn nav_current_index(&self) -> Option<usize> {
        let cur = self.cur_path();
        if let Some(i) = self.nav_nodes.iter().position(|n| !n.section && n.path.eq_ignore_ascii_case(&cur)) {
            return Some(i);
        }
        if !Self::is_fs_path(&cur) {
            return None;
        }
        let low = cur.to_lowercase();
        self.nav_nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| !n.section && Self::is_fs_path(&n.path) && !n.path.is_empty())
            .filter(|(_, n)| {
                let np = n.path.to_lowercase();
                let np = np.trim_end_matches('\\');
                low.len() > np.len() && low.starts_with(np) && low.as_bytes()[np.len()] == b'\\'
            })
            .max_by_key(|(_, n)| n.path.trim_end_matches('\\').len())
            .map(|(i, _)| i)
    }

    pub fn new(hwnd: HWND, dpi: f32, edits: Edits, start: Option<String>) -> App {
        let sp = settings_path();
        let mut settings = std::fs::read_to_string(&sp).map(|t| Settings::from_json(&t)).unwrap_or_default();
        let user_folders = rivet_win::fs::user_folders();
        if !settings.default_pins_added {
            // Once: Explorer's Quick access pins (Desktop, Downloads, Documents, Pictures, Music,
            // Videos) go at the top, before anything pinned already. Unpinning them later sticks.
            let mut at = 0;
            for k in &user_folders {
                if !settings.is_pinned(&k.path) {
                    settings.pins.insert(at, rivet_core::settings::Pin { path: k.path.clone(), label: k.label.to_string(), group: String::new() });
                    at += 1;
                }
            }
            settings.default_pins_added = true;
        }
        let start_path = start.clone().unwrap_or_else(|| match settings.start {
            StartLocation::Home | StartLocation::LastSession => HOME.to_string(),
            StartLocation::ThisPc => THIS_PC.to_string(),
            StartLocation::Downloads => rivet_win::fs::downloads(),
        });
        let mut ws = Workspace::new(&start_path);
        if start.is_none() && settings.restore_tabs && settings.start == StartLocation::LastSession && !settings.last_tabs.is_empty() {
            ws = Workspace::new(&settings.last_tabs[0]);
            for t in settings.last_tabs.iter().skip(1) {
                ws.open(t, false);
            }
        }
        let pal = palette(settings.theme);
        let gfx = Gfx::new(hwnd, dpi).expect("Direct2D");
        let mut app = App {
            hwnd,
            gfx,
            pal,
            settings,
            settings_path: sp,
            settings_dirty: false,
            ws,
            views: HashMap::new(),
            w: 1200.0,
            h: 800.0,
            hits: Vec::new(),
            hover: None,
            mouse: (0.0, 0.0),
            press: None,
            edits,
            editing: None,
            icons: IconLoader::new(),
            bitmaps: HashMap::new(),
            bitmap_epoch: 0,
            jobs: Vec::new(),
            jobs_open: false,
            journal: Journal::default(),
            modals: Vec::new(),
            popup: None,
            term: None,
            term_open: false,
            git: None,
            default_fm: {
                rivet_win::system::migrate_default_file_manager();
                rivet_win::system::is_default_file_manager()
            },
            plugins: Vec::new(),
            plugin_errors: Vec::new(),
            props: None,
            dialogs: Vec::new(),
            page: None,
            meta: crate::organize::load_meta(),
            label_targets: Vec::new(),
            compare: None,
            nav_t: 1.0,
            hover_since: std::time::Instant::now(),
            loc_since: std::time::Instant::now(),
            overlay_since: std::time::Instant::now(),
            nav_at: std::time::Instant::now(),
            animating: false,
            overlay: None,
            toast: None,
            nav_nodes: Vec::new(),
            nav_expanded: HashSet::new(),
            nav_children: HashMap::new(),
            nav_scroll: 0.0,
            drives: Vec::new(),
            devices: Vec::new(),
            shell_names: HashMap::new(),
            user_folders,
            cut: HashSet::new(),
            cut_seq: 0,
            drop_hover: None,
            update: Default::default(),
            update_banner: false,
            inspector: Inspector { path: String::new(), size: None, size_cancel: Arc::new(AtomicBool::new(false)), preview: None, preview_path: String::new() },
            next_token: 1,
            search_due: None,
            pane_rects: Vec::new(),
            fullscreen: false,
            caption_hover: None,
            focus_nav: false,
            nav_focus: 0,
            last_click: (std::time::Instant::now(), 0.0, 0.0),
            rename_target: None,
            closing: false,
            scroll_to_focus_later: None,
            pending_rename_now: false,
            pending_rename_layout: false,
            sizes: HashMap::new(),
            update_manifest: None,
            rename_due: None,
            last_save: std::time::Instant::now(),
            sidebar_rect: Rect::default(),
            search_rect: None,
            address_rect: None,
            rename_rect: None,
            field_rect: None,
            spring: None,
            nav_reveal: false,
            handler_target: None,
            handler_error: None,
            quick_text: None,
            storage: None,
            dups: None,
            tip: None,
            tip_pending: None,
            perf_paint: None,
            tweens: HashMap::new(),
            frame: 0,
            expand_anim: None,
            dl: None,
            ow: None,
            shell_menu: None,
            pin_group_target: String::new(),
            pin_move_pending: Vec::new(),
            pin_group_parent: String::new(),
            group_drag: None,
            size_pass: None,
            ops: None,
            scroll_geo: HashMap::new(),
            shell_then: None,
        };
        app.nav_expanded.insert(THIS_PC.to_string());
        app.refresh_devices_later();
        app.refresh_drives();
        let keys: Vec<(TabId, usize)> = app.ws.tabs.iter().map(|t| (t.id, 0)).collect();
        for k in keys {
            let p = app.ws.tabs.iter().find(|t| t.id == k.0).unwrap().path().to_string();
            app.open_view(k, &p);
        }
        app.rebuild_nav();
        crate::explorer::prefetch();
        crate::explorer::warm_context_menus(hwnd.0 as isize);
        app.update_jump_list();
        // Daily background update check (no identifiers sent; see rivet-update).
        let now = rivet_win::now_filetime();
        if app.settings.auto_update && now.saturating_sub(app.settings.last_update_check) > 864_000_000_000 {
            app.settings.last_update_check = now;
            app.settings_dirty = true;
            app.update = crate::updater::State::Checking;
            crate::updater::check(false, app.settings.update_prerelease);
        }
        app
    }

    // ---------- small helpers ----------

    pub fn invalidate(&self) {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn key(&self) -> (TabId, usize) {
        let t = self.ws.tab();
        (t.id, t.active_pane)
    }

    pub fn key_for_pane(&self, pane: usize) -> (TabId, usize) {
        (self.ws.tab().id, pane)
    }

    pub fn view(&self) -> Option<&View> {
        self.views.get(&self.key())
    }

    pub fn view_mut(&mut self) -> Option<&mut View> {
        let k = self.key();
        self.views.get_mut(&k)
    }

    pub fn cur_path(&self) -> String {
        self.ws.tab().path().to_string()
    }

    pub fn is_fs_path(p: &str) -> bool {
        !shell::is_virtual(p)
    }

    pub fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast { text: text.into(), action: None, until: std::time::Instant::now() + std::time::Duration::from_secs(if error { 7 } else { 4 }), error });
        self.invalidate();
    }

    pub fn toast_undo(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast { text: text.into(), action: Some(("Undo".into(), Cmd::Undo)), until: std::time::Instant::now() + std::time::Duration::from_secs(6), error: false });
        self.invalidate();
    }

    pub fn save_settings(&mut self) {
        self.settings.last_tabs = self.ws.paths().into_iter().filter(|p| !p.is_empty()).collect();
        if let Some(d) = self.settings_path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = self.settings_path.with_extension("json.tmp");
        if std::fs::write(&tmp, self.settings.to_json()).is_ok() {
            let _ = std::fs::rename(&tmp, &self.settings_path);
        }
        self.settings_dirty = false;
        self.update_jump_list();
    }

    pub fn filter(&self) -> rivet_win::fs::Filter {
        rivet_win::fs::Filter { hidden: self.settings.show_hidden, protected: self.settings.show_protected }
    }

    pub fn label_for(&self, path: &str) -> String {
        if let Some(l) = shell::virtual_label(path) {
            return l.to_string();
        }
        if let Some(n) = self.shell_names.get(path) {
            return n.clone();
        }
        if path.len() <= 3 && path.ends_with(":\\") {
            if let Some(d) = self.drives.iter().find(|d| d.root.eq_ignore_ascii_case(path)) {
                return d.display();
            }
        }
        if let Some(p) = self.settings.pins.iter().find(|p| p.path.eq_ignore_ascii_case(path)) {
            if !p.label.is_empty() {
                return p.label.clone();
            }
        }
        let l = names::leaf(path);
        if l.is_empty() {
            path.to_string()
        } else {
            l.to_string()
        }
    }

    /// Right-to-left layout: by setting, or following the Windows display language.
    pub fn is_rtl(&self) -> bool {
        match self.settings.layout_direction {
            1 => false,
            2 => true,
            _ => {
                let lang = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3FF;
                matches!(lang, 0x01 | 0x0D | 0x20 | 0x29 | 0x5A | 0x63 | 0x65 | 0x80 | 0x8C | 0x92)
            }
        }
    }

    /// Row density: -1 compact, 0 standard, 1 touch.
    pub fn density(&self) -> i8 {
        if self.settings.touch_mode {
            1
        } else if self.settings.compact_rows {
            -1
        } else {
            0
        }
    }

    /// Drives to show: Folder Options can hide empty card readers and DVD drives.
    pub fn visible_drives(&self) -> Vec<rivet_win::fs::Drive> {
        use rivet_win::fs::DriveKind::*;
        self.drives.iter().filter(|d| !(self.settings.hide_empty_drives && !d.ready && matches!(d.kind, Removable | Optical))).cloned().collect()
    }

    pub fn refresh_drives(&mut self) {
        self.drives = rivet_win::fs::drives();
    }

    /// Re-list drives on a worker (a dead network mapping can block for seconds), then update
    /// the tree and This PC.
    pub fn refresh_drives_later(&self) {
        worker::spawn("rivet-drives", || post(Msg::Drives(rivet_win::fs::drives())));
        self.refresh_devices_later();
    }

    /// Re-list phones, cameras and other devices in This PC on a worker: asking a phone over
    /// USB can take a moment, so the window never waits for it.
    pub fn refresh_devices_later(&self) {
        let skip: Vec<String> = self.user_folders.iter().map(|k| k.path.to_lowercase().trim_end_matches('\\').to_string()).collect();
        worker::spawn("rivet-devices", move || {
            post(Msg::Devices(shell::this_pc_devices(&skip)));
        });
    }

    // ---------- navigation and loading ----------

    /// Turn what the user typed or pasted into a location (quotes, %VARS%, shell: names, "This PC").
    pub fn resolve_input(&self, text: &str) -> Option<String> {
        let t = text.trim().trim_matches('"').trim();
        if t.is_empty() {
            return None;
        }
        let low = t.to_lowercase();
        let named = match low.as_str() {
            "home" | "quick access" => Some(HOME.to_string()),
            "this pc" | "computer" | "my computer" | "shell:mycomputerfolder" => Some(THIS_PC.to_string()),
            "recycle bin" | "shell:recyclebinfolder" => Some(RECYCLE_BIN.to_string()),
            "network" | "shell:networkplacesfolder" => Some(shell::NETWORK.to_string()),
            "shell:downloads" | "downloads" => Some(rivet_win::fs::downloads()),
            "shell:desktop" | "desktop" => self.user_folders.iter().find(|k| k.label == "Desktop").map(|k| k.path.clone()),
            "shell:documents" | "shell:personal" | "documents" => self.user_folders.iter().find(|k| k.label == "Documents").map(|k| k.path.clone()),
            "shell:profile" | "~" => Some(rivet_win::fs::profile()),
            _ => None,
        };
        if named.is_some() {
            return named;
        }
        if t.starts_with("shell:") || t.starts_with("::") || t.starts_with("rivet:") {
            return Some(t.to_string());
        }
        let mut p = rivet_win::fs::expand_env(t).replace('/', "\\");
        if p.len() == 2 && p.ends_with(':') {
            p.push('\\');
        }
        if !p.contains(':') && !p.starts_with("\\\\") {
            // Relative to the current folder, like Explorer's address bar.
            let base = self.cur_path();
            if Self::is_fs_path(&base) {
                p = names::join(&base, &p);
            }
        }
        if !p.starts_with("\\\\") || rivet_win::fs::exists(&p) {
            p = rivet_win::fs::normalize(&p);
        }
        Some(p)
    }

    pub fn open_view(&mut self, key: (TabId, usize), path: &str) {
        let mut fv = self.settings.view_for(path);
        let virtual_page = path == HOME || path == THIS_PC;
        if virtual_page && !self.settings.folder_views.contains_key(&vk(path)) {
            fv.mode = ViewMode::Tiles;
        }
        if path == RECYCLE_BIN && !self.settings.folder_views.contains_key(&vk(path)) {
            fv.mode = ViewMode::Details;
        }
        let mut v = View::new(path, fv);
        v.virtual_page = virtual_page;
        self.views.insert(key, v);
        self.load(key, false);
    }

    /// Go to `path` in the active pane, recording history.
    pub fn navigate(&mut self, path: &str) {
        self.navigate_select(path, None);
    }

    pub fn navigate_select(&mut self, path: &str, select: Option<String>) {
        let path = path.to_string();
        if Self::is_fs_path(&path) && !path.starts_with("\\\\") {
            match rivet_win::fs::attributes(&path) {
                None => {
                    self.toast(format!("Windows can't find '{path}'. Check the spelling and try again."), true);
                    return;
                }
                Some(a) if a & 0x10 == 0 => {
                    // A file: zip archives open as folders (like Explorer), anything else opens.
                    if rivet_archive::kind_of(std::path::Path::new(&path)) == Some(rivet_archive::Kind::Zip) {
                    } else {
                        let hwnd = self.hwnd;
                        let p = path.clone();
                        self.modals.push(Modal::Run(Box::new(move |_| {
                            let _ = shell::open(hwnd, &p);
                        })));
                        return;
                    }
                }
                _ => {}
            }
        }
        self.end_edit(false);
        self.remember_view();
        self.ws.tab_mut().pane_mut().history.push(path.clone());
        let key = self.key();
        self.open_view(key, &path);
        if let Some(s) = select {
            if let Some(v) = self.views.get_mut(&key) {
                v.pending_select = Some(s);
                self.apply_pending(key);
            }
        }
        self.settings.visited(&path);
        self.settings_dirty = true;
        self.after_location_change();
    }

    /// Expand the tree down to the open folder (Ctrl+Shift+E, or after each move when set).
    pub fn expand_nav_to_current(&mut self) {
        let p = self.cur_path();
        if Self::is_fs_path(&p) {
            let mut child = p.clone();
            let mut cur = names::parent(&p);
            while let Some(c) = cur {
                self.nav_expanded.insert(vk(&c));
                // A cached child list without the next step (a hidden folder, or one made
                // since) is listed again.
                if let Some(kids) = self.nav_children.get(&vk(&c)) {
                    if !kids.iter().any(|k| k.0.eq_ignore_ascii_case(&child)) {
                        self.nav_children.remove(&vk(&c));
                    }
                }
                child = c.clone();
                cur = names::parent(&c);
            }
            // Drive roots live under This PC unless the folder sits under a pinned folder.
            let pinned = self.settings.pins.iter().any(|pin| names::is_within(&p, &pin.path));
            if !pinned {
                self.nav_expanded.insert(THIS_PC.to_string());
            }
            self.nav_reveal = true;
        }
    }

    pub(crate) fn after_location_change(&mut self) {
        self.loc_since = std::time::Instant::now();
        self.request_git();
        self.set_search_text("");
        if self.settings.expand_to_current {
            self.expand_nav_to_current();
        }
        self.rebuild_nav();
        self.update_title();
        self.inspector_changed();
        self.invalidate();
    }

    pub fn update_title(&self) {
        let cur = self.cur_path();
        crate::shellwin::navigated(&cur);
        let name = if self.settings.title_full_path && Self::is_fs_path(&cur) { cur.clone() } else { self.label_for(&cur) };
        let t = format!("{name} - Rivet");
        let w = rivet_win::wide(&t);
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(self.hwnd, rivet_win::pcwstr(&w));
        }
    }

    pub fn go_history(&mut self, back: bool) {
        self.remember_view();
        let child = self.cur_path();
        let p = {
            let h = &mut self.ws.tab_mut().pane_mut().history;
            if back { h.back().map(String::from) } else { h.forward().map(String::from) }
        };
        if let Some(p) = p {
            let key = self.key();
            self.open_view(key, &p);
            // Going back selects the folder we came out of, like Explorer.
            if back && names::parent(&child).map(|x| x.eq_ignore_ascii_case(&p)).unwrap_or(false) {
                if let Some(v) = self.views.get_mut(&key) {
                    v.pending_select = Some(child);
                }
                self.apply_pending(key);
            }
            self.after_location_change();
        }
    }

    pub fn go_up(&mut self) {
        let cur = self.cur_path();
        let up = if cur.len() <= 3 && cur.ends_with(":\\") {
            Some(THIS_PC.to_string())
        } else if let Some(levels) = shell::device_levels(&cur) {
            // A phone's folder: up a level inside the device, then This PC.
            Some(if levels.len() >= 2 { levels[levels.len() - 2].clone() } else { THIS_PC.to_string() })
        } else if shell::is_virtual(&cur) {
            if cur == THIS_PC || cur == RECYCLE_BIN { Some(HOME.to_string()) } else { None }
        } else {
            names::parent(&cur)
        };
        if let Some(u) = up {
            self.navigate_select(&u, Some(cur));
        }
    }

    pub fn jump_history(&mut self, i: usize) {
        self.remember_view();
        let p = self.ws.tab_mut().pane_mut().history.jump(i).map(String::from);
        if let Some(p) = p {
            let key = self.key();
            self.open_view(key, &p);
            self.after_location_change();
        }
    }

    pub fn remember_view(&mut self) {
        if let Some(v) = self.view() {
            if v.search.is_some() {
                return;
            }
            let (p, fv) = (v.path.clone(), v.fv.clone());
            if fv != self.settings.view_for(&p) {
                self.settings.remember_view(&p, fv);
                self.settings_dirty = true;
            }
        }
    }

    fn home_items(&self) -> Vec<Item> {
        let mut out = Vec::new();
        // Tiles show where an entry lives (`origin`) under its name; drives keep their bar.
        let sec = |mut i: Item, s: &str| {
            i.type_name = Some(s.to_string());
            if i.origin.is_none() && i.kind != ItemKind::Drive {
                i.origin = names::parent(&i.path).map(|p| self.label_for(&p));
            }
            if let Some(st) = rivet_win::fs::stat(&i.path) {
                i.modified = st.modified;
            }
            i
        };
        let folder = |p: &str| -> Item {
            if names::parent(p).is_none() {
                if let Some(d) = self.drives.iter().find(|d| d.root.trim_end_matches('\\').eq_ignore_ascii_case(p.trim_end_matches('\\'))) {
                    return d.to_item();
                }
            }
            Item::new(self.label_for(p), p.to_string(), ItemKind::Folder)
        };
        for f in &self.settings.favorites {
            if let Some(mut it) = rivet_win::fs::stat(f) {
                it.origin = names::parent(f).map(|p| self.label_for(&p));
                out.push(sec(it, "Favorites"));
            }
        }
        for p in &self.settings.pins {
            let mut i = Item::new(if p.label.is_empty() { names::leaf(&p.path).to_string() } else { p.label.clone() }, p.path.clone(), ItemKind::Folder);
            i.attributes = 0x10;
            out.push(sec(i, "Quick access"));
        }
        if self.settings.show_frequent_in_home {
            for p in self.settings.frequent_folders(8) {
                if self.settings.is_pinned(&p) || shell::is_virtual(&p) || !rivet_win::fs::exists(&p) {
                    continue;
                }
                out.push(sec(folder(&p), "Frequent folders"));
            }
        }
        if self.settings.show_recent_in_home {
            let mut n = 0;
            for p in &self.settings.recent_folders {
                if n >= 12 || shell::is_virtual(p) || out.iter().any(|i| i.path.eq_ignore_ascii_case(p)) || !rivet_win::fs::exists(p) {
                    continue;
                }
                out.push(sec(folder(p), "Recent folders"));
                n += 1;
            }
            for f in rivet_win::shell::recent_files(12) {
                if let Some(mut it) = rivet_win::fs::stat(&f) {
                    it.origin = names::parent(&f).map(|p| self.label_for(&p));
                    out.push(sec(it, "Recent files"));
                }
            }
        }
        out
    }

    fn this_pc_items(&self) -> Vec<Item> {
        let mut out = Vec::new();
        for k in &self.user_folders {
            let mut i = Item::new(k.label, k.path.clone(), ItemKind::Folder);
            i.type_name = Some("Folders".into());
            i.origin = Some(k.path.clone());
            if let Some(st) = rivet_win::fs::stat(&k.path) {
                i.modified = st.modified;
            }
            out.push(i);
        }
        for d in &self.visible_drives() {
            let mut i = d.to_item();
            i.type_name = Some(if d.kind == rivet_win::fs::DriveKind::Network { "Network locations".into() } else { "Devices and drives".into() });
            out.push(i);
        }
        // Phones, cameras and other devices, grouped with the drives as Explorer does.
        for d in &self.devices {
            let mut i = d.clone();
            if i.type_name.as_deref().map(|t| t.to_lowercase().contains("network")).unwrap_or(false) {
                i.type_name = Some("Network locations".into());
            } else {
                i.type_name = Some("Devices and drives".into());
            }
            out.push(i);
        }
        out
    }

    /// (Re)load a view. With `keep`, the current items stay until the new list arrives.
    pub fn load(&mut self, key: (TabId, usize), keep: bool) {
        let token = self.next_token;
        self.next_token += 1;
        let filter = self.filter();
        let Some(v) = self.views.get_mut(&key) else { return };
        v.token = token;
        v.error = None;
        if !keep {
            v.loading = true;
        }
        let path = v.path.clone();
        if path == HOME || path == THIS_PC {
            if path == THIS_PC {
                self.refresh_drives();
                // Phones and cameras arrive a moment later (and re-list This PC if they changed).
                self.refresh_devices_later();
            }
            let items = if path == HOME { self.home_items() } else { self.this_pc_items() };
            self.apply_listing(key, token, Ok(items));
            return;
        }
        // A phone's folders: look up the names of every level the first time (address bar, tab).
        if let Some(levels) = shell::device_levels(&path) {
            let missing: Vec<String> = levels.into_iter().filter(|l| !self.shell_names.contains_key(l)).collect();
            if !missing.is_empty() {
                worker::spawn("rivet-names", move || {
                    let names = missing.into_iter().filter_map(|p| shell::shell_display_name(&p).map(|n| (p, n))).collect();
                    post(Msg::ShellNames(names));
                });
            }
        }
        let fast = Self::is_fs_path(&path) && !path.starts_with("\\\\") && self.drives.iter().any(|d| path.to_lowercase().starts_with(&d.root.to_lowercase()) && d.kind == rivet_win::fs::DriveKind::Fixed) && !path.to_lowercase().contains(".zip\\") && !path.to_lowercase().ends_with(".zip");
        let list = move |partial: &mut dyn FnMut(&Vec<Item>)| -> Result<Vec<Item>, String> {
            let t0 = std::time::Instant::now();
            let bare_server = path.starts_with(r"\\") && !path.trim_start_matches('\\').trim_end_matches('\\').contains('\\');
            let r = if App::is_fs_path(&path) && !bare_server && !path.to_lowercase().ends_with(".zip") && !path.to_lowercase().contains(".zip\\") {
                rivet_win::fs::list_with(&path, filter, |v| partial(v)).map_err(|e| e.message())
            } else {
                shell::list_namespace_with(&path, |v| partial(v)).map_err(|e| e.message())
            };
            perf("  enumerate", t0);
            r.map(|mut items| {
                for i in items.iter_mut() {
                    if i.type_name.is_none() {
                        i.type_name = Some(shell::type_name(i));
                    }
                }
                items
            })
        };
        if fast {
            // Local fixed disks list in a few milliseconds: do it now, no blank frame.
            let t = std::time::Instant::now();
            let r = list(&mut |_| {});
            perf("list", t);
            let t = std::time::Instant::now();
            self.apply_listing(key, token, r);
            perf("apply", t);
            self.perf_paint = Some(std::time::Instant::now());
        } else {
            worker::spawn("rivet-list", move || {
                // Show what has arrived every quarter second while a slow folder keeps loading.
                let start = std::time::Instant::now();
                let mut last = start;
                let mut shown = 0usize;
                let r = list(&mut |v: &Vec<Item>| {
                    let now = std::time::Instant::now();
                    if now.duration_since(start).as_millis() >= 150 && now.duration_since(last).as_millis() >= 250 && v.len() > shown {
                        last = now;
                        shown = v.len();
                        let mut items = v.clone();
                        for i in items.iter_mut() {
                            if i.type_name.is_none() {
                                i.type_name = Some(shell::type_name(i));
                            }
                        }
                        post(Msg::Partial { token, items });
                    }
                });
                post(Msg::Listed { token, result: r });
            });
        }
    }

    pub fn find_view_by_token(&self, token: u64) -> Option<(TabId, usize)> {
        self.views.iter().find(|(_, v)| v.token == token).map(|(k, _)| *k)
    }

    pub fn apply_listing(&mut self, key: (TabId, usize), token: u64, result: Result<Vec<Item>, String>) {
        if let Ok(items) = &result {
            for i in items.iter().filter(|i| !Self::is_fs_path(&i.path)) {
                self.shell_names.insert(i.path.clone(), i.name.clone());
            }
        }
        self.apply_listing_inner(key, token, result);
        if key == self.key() {
            self.size_folders_in_view(key);
        }
    }

    /// Items so far from a folder still loading: shown at once, the view stays "loading".
    pub fn apply_partial(&mut self, key: (TabId, usize), token: u64, items: Vec<Item>) {
        let Some(v) = self.views.get_mut(&key) else { return };
        if v.token != token || !v.loading {
            return;
        }
        v.items = items;
        let (vp, g) = (v.virtual_page, v.fv.group);
        v.rebuild(&|i| shell::type_name(i), &|i| group_label_for(vp, g, i));
        self.invalidate();
    }

    fn apply_listing_inner(&mut self, key: (TabId, usize), token: u64, result: Result<Vec<Item>, String>) {
        let hwnd = self.hwnd;
        let Some(v) = self.views.get_mut(&key) else { return };
        if v.token != token {
            return;
        }
        v.loading = false;
        match result {
            Ok(items) => {
                v.items = items;
                v.error = None;
            }
            Err(e) => {
                v.items.clear();
                v.error = Some(e);
            }
        }
        if v.search.is_none() {
            let path = v.path.clone();
            if Self::is_fs_path(&path) && v.error.is_none() && v.watcher.is_none() {
                v.watcher = rivet_win::watch::Watcher::start(&path, hwnd, worker::WM_APP_WATCH, token as usize);
            }
        }
        let (vp, g) = (v.virtual_page, v.fv.group);
        let t = std::time::Instant::now();
        v.rebuild(&|i| shell::type_name(i), &|i| group_label_for(vp, g, i));
        perf("  rebuild", t);
        let t = std::time::Instant::now();
        self.apply_pending(key);
        self.inspector_changed();
        perf("  pending+inspector", t);
        self.invalidate();
    }

    pub fn rebuild_view(&mut self, key: (TabId, usize)) {
        if let Some(v) = self.views.get_mut(&key) {
            let (vp, g) = (v.virtual_page, v.fv.group);
            v.rebuild(&|i| shell::type_name(i), &|i| group_label_for(vp, g, i));
        }
        self.invalidate();
    }

    pub fn apply_pending(&mut self, key: (TabId, usize)) {
        let Some(v) = self.views.get_mut(&key) else { return };
        let Some(sel) = v.pending_select.clone() else { return };
        if let Some(p) = v.pos_of(&sel) {
            v.pending_select = None;
            v.sel.click(p, false, false);
            v.dirty = true;
            let rename = std::mem::take(&mut v.pending_rename);
            self.scroll_to_focus_later = Some(key);
            if rename {
                self.pending_rename_now = true;
            }
        }
    }

    pub fn refresh(&mut self) {
        let key = self.key();
        if let Some(v) = self.views.get_mut(&key) {
            if v.search.is_some() {
                let q = v.search.as_ref().unwrap().query.clone();
                self.start_search(&q);
                return;
            }
            v.watcher = None;
        }
        self.load(key, true);
        self.refresh_drives();
        self.rebuild_nav();
    }

    pub fn on_watch(&mut self, token: u64) {
        // Re-list on a worker so a folder of 100,000 files never stalls the window. Changes
        // that arrive while a re-list runs are folded into one more pass when it finishes.
        let Some(key) = self.find_view_by_token(token) else { return };
        let filter = self.filter();
        let v = self.views.get_mut(&key).unwrap();
        if v.search.is_some() || v.loading {
            return;
        }
        let first = RELISTING.with(|r| {
            let mut r = r.borrow_mut();
            match r.get_mut(&token) {
                Some(again) => {
                    *again = true;
                    false
                }
                None => {
                    r.insert(token, false);
                    true
                }
            }
        });
        if !first {
            return;
        }
        let path = v.path.clone();
        worker::spawn("rivet-relist", move || {
            if let Ok(mut items) = rivet_win::fs::list(&path, filter) {
                for i in items.iter_mut() {
                    i.type_name = Some(shell::type_name(i));
                }
                post(Msg::Relisted { token, items });
            } else {
                post(Msg::Relisted { token, items: Vec::new() });
            }
        });
    }

    pub fn on_relisted(&mut self, token: u64, items: Vec<Item>) {
        let again = RELISTING.with(|r| r.borrow_mut().remove(&token)).unwrap_or(false);
        if let Some(key) = self.find_view_by_token(token) {
            let v = self.views.get_mut(&key).unwrap();
            if v.search.is_none() && !v.loading && (!items.is_empty() || rivet_win::fs::exists(&v.path)) {
                v.items = items;
                self.rebuild_view(key);
                self.apply_pending(key);
            }
        }
        if again {
            self.on_watch(token);
        }
    }

    // ---------- search ----------

    pub fn set_search_text(&mut self, t: &str) {
        let w = rivet_win::wide(t);
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(self.edits.search, rivet_win::pcwstr(&w));
        }
    }

    pub fn search_text(&self) -> String {
        crate::edits::get_text(self.edits.search)
    }

    pub fn start_search(&mut self, q: &str) {
        let key = self.key();
        let q = q.trim().to_string();
        let recursive = self.settings.search_subfolders;
        let use_index = self.settings.use_search_index;
        let filter = self.filter();
        let Some(v) = self.views.get_mut(&key) else { return };
        if let Some(s) = &v.search {
            s.cancel.store(true, Ordering::Relaxed);
        }
        if q.is_empty() {
            if v.search.take().is_some() {
                v.watcher = None;
                self.load(key, false);
            }
            self.invalidate();
            return;
        }
        let newest = self.settings.recent_searches.first().map(|s| s.to_lowercase()).unwrap_or_default();
        if !newest.is_empty() && (q.to_lowercase().starts_with(&newest) || newest.starts_with(&q.to_lowercase())) {
            self.settings.recent_searches.remove(0);
        }
        self.remember_search(&q);
        let Some(v) = self.views.get_mut(&key) else { return };
        if !Self::is_fs_path(&v.path) {
            // Virtual pages filter in place.
            v.filter = q.clone();
            self.rebuild_view(key);
            return;
        }
        let token = self.next_token;
        self.next_token += 1;
        let cancel = Arc::new(AtomicBool::new(false));
        let query = rivet_core::query::Query::parse(&q, rivet_win::now_filetime());
        if !query.errors.is_empty() {
            self.toast(query.errors.join("; "), true);
        }
        let v = self.views.get_mut(&key).unwrap();
        v.search = Some(SearchRun { query: q, cancel: cancel.clone(), running: true, folders: 0, current: String::new() });
        v.items.clear();
        v.order.clear();
        v.sel = rivet_core::select::Selection::new(0);
        v.token = token;
        v.loading = false;
        v.watcher = None;
        v.scroll = 0.0;
        v.dirty = true;
        let root = v.path.clone();
        worker::spawn("rivet-search", move || {
            let (tx, rx) = std::sync::mpsc::channel();
            let c2 = cancel.clone();
            std::thread::spawn(move || {
                // Indexed locations answer from the Windows Search index (names and contents),
                // like Explorer; everything else is walked.
                if use_index {
                    let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
                }
                let done = use_index && rivet_win::index::run(&root, &query, recursive, filter, c2.clone(), tx.clone());
                if !done {
                    rivet_win::search::run(&root, &query, recursive, filter, c2, tx);
                }
            });
            for ev in rx {
                post(Msg::Search { token, ev });
            }
        });
        self.invalidate();
    }

    pub fn on_search(&mut self, token: u64, ev: rivet_win::search::Event) {
        let Some(key) = self.find_view_by_token(token) else { return };
        let v = self.views.get_mut(&key).unwrap();
        match ev {
            rivet_win::search::Event::Batch(mut b) => {
                for i in b.iter_mut() {
                    i.type_name = Some(shell::type_name(i));
                }
                v.items.extend(b);
                self.rebuild_view(key);
            }
            rivet_win::search::Event::Progress { folders, current } => {
                if let Some(s) = &mut v.search {
                    s.folders = folders;
                    s.current = current;
                }
            }
            rivet_win::search::Event::Done { folders, .. } => {
                if let Some(s) = &mut v.search {
                    s.folders = folders;
                    s.running = false;
                }
            }
        }
        self.invalidate();
    }

    // ---------- selection-dependent helpers ----------

    pub fn selected_paths(&self) -> Vec<String> {
        self.view().map(|v| v.selected_paths()).unwrap_or_default()
    }

    pub fn selection_or_current(&self) -> Vec<String> {
        let s = self.selected_paths();
        if s.is_empty() && Self::is_fs_path(&self.cur_path()) {
            vec![self.cur_path()]
        } else {
            s
        }
    }

    pub fn can_write_here(&self) -> bool {
        let p = self.cur_path();
        Self::is_fs_path(&p) && self.view().map(|v| v.search.is_none() && v.error.is_none()).unwrap_or(false) && !p.to_lowercase().contains(".zip")
    }

    // ---------- open ----------

    pub fn open_item(&mut self, item: &Item, new_tab: bool) {
        let path = item.path.clone();
        let is_zip = !item.is_container() && rivet_archive::kind_of(std::path::Path::new(&item.name)) == Some(rivet_archive::Kind::Zip);
        let mut target = if item.is_container() || is_zip { Some(path.clone()) } else { None };
        if item.kind == ItemKind::Link && item.extension() == "lnk" {
            if let Some(t) = shell::resolve_shortcut(&path) {
                if rivet_win::fs::is_dir(&t) {
                    target = Some(t);
                }
            }
        }
        match target {
            Some(t) if new_tab => {
                self.ws.open(&t, false);
                let id = self.ws.tabs[self.ws.active + 1].id;
                self.open_view((id, 0), &t);
                self.invalidate();
            }
            Some(t) => self.navigate(&t),
            None if self.remembered_app(&path).is_some() => {
                // "Always" from Rivet's Open with dialog.
                let id = self.remembered_app(&path).unwrap();
                self.launch_with(&path, &id);
            }
            None => {
                let hwnd = self.hwnd;
                self.modals.push(Modal::Run(Box::new(move |_| {
                    if let Err(e) = shell::open(hwnd, &path) {
                        if e.code().0 as u32 != 0x800704C7 {
                            crate::worker::post(crate::worker::Msg::Alert { title: format!("Couldn't open {}", names::leaf(&path)), body: e.message() });
                        }
                    }
                })));
            }
        }
    }

    pub fn open_selection(&mut self, new_tab: bool) {
        let items: Vec<Item> = self.view().map(|v| v.selected_items().into_iter().cloned().collect()).unwrap_or_default();
        let items = if items.is_empty() { self.view().and_then(|v| v.focused().cloned()).into_iter().collect() } else { items };
        let mut navigated = false;
        for it in items.iter().take(16) {
            if it.is_container() && !new_tab {
                if navigated {
                    continue; // Explorer opens extra folders elsewhere; Rivet uses tabs.
                }
                navigated = true;
                self.open_item(it, false);
            } else {
                self.open_item(it, new_tab);
            }
        }
    }

    // ---------- file operations ----------

    pub fn start_job(&mut self, label: String, req: Request, record: bool, cut_paste: bool) -> u64 {
        let id = self.next_token;
        self.next_token += 1;
        let progress = Arc::new(Progress::default());
        self.jobs.push(Job { id, label, progress: progress.clone(), started: std::time::Instant::now(), finished: None, kind: req.kind.clone(), sources: req.sources.clone(), dest: req.dest.clone(), cut_paste, record });
        rivet_win::fileop::spawn(req, progress, move |outcome| post(Msg::JobDone { id, outcome }));
        self.invalidate();
        id
    }

    pub fn on_job_done(&mut self, id: u64, o: Outcome) {
        let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) else { return };
        let ok = o.error.is_none();
        j.finished = Some(match (&o.error, o.failed.len()) {
            (Some(e), _) => Err(e.clone()),
            (None, 0) if o.aborted => Err("Cancelled".into()),
            (None, 0) => Ok(format!("{} done", o.completed.len())),
            (None, n) => Err(format!("{n} failed: {}", o.failed[0].1)),
        });
        let (kind, record, cut_paste) = (j.kind.clone(), j.record, j.cut_paste);
        let j_sources = j.sources.clone();
        let completed: Vec<(String, String)> = o.completed.clone();
        if record && !completed.is_empty() {
            let op = match &kind {
                OpKind::Copy => Some(Op::Copy { created: completed.iter().map(|c| c.1.clone()).filter(|c| !c.is_empty()).collect() }),
                OpKind::Move => Some(Op::Move { pairs: completed.clone() }),
                OpKind::Recycle => Some(Op::Recycle { originals: completed.iter().map(|c| c.0.clone()).collect() }),
                OpKind::Rename(_) => completed.first().map(|c| Op::Rename { from: c.0.clone(), to: c.1.clone() }),
                OpKind::RenameEach(_) => Some(Op::RenameMany { pairs: completed.clone() }),
                OpKind::NewFolder(_) | OpKind::NewFile(_) => completed.first().map(|c| Op::Create { path: c.1.clone() }),
                OpKind::Delete => None,
            };
            self.labels_follow(&kind, &completed);
            if let Some(op) = op {
                let n = completed.len();
                self.journal.record(op);
                if matches!(kind, OpKind::Recycle) {
                    let what = if n == 1 { format!("\u{201C}{}\u{201D}", names::leaf(&completed[0].0)) } else { format!("{n} items") };
                    self.toast_undo(format!("Moved {what} to the Recycle Bin"));
                }
            }
        }
        if cut_paste && ok {
            unsafe {
                let _ = windows::Win32::System::DataExchange::OpenClipboard(Some(self.hwnd));
                let _ = windows::Win32::System::DataExchange::EmptyClipboard();
                let _ = windows::Win32::System::DataExchange::CloseClipboard();
            }
            self.cut.clear();
        }
        if let Some(e) = &o.error {
            self.toast(e.clone(), true);
        } else if !o.failed.is_empty() {
            self.toast(format!("{} couldn't be processed: {}", rivet_core::format::items(o.failed.len()), o.failed[0].1), true);
        }
        // "File in use": say which app has it open (Restart Manager), as Explorer does.
        let in_use: Vec<String> = o.failed.iter().filter(|f| crate::explorer::is_in_use_error(&f.1)).map(|f| f.0.clone()).collect();
        let whole = o.error.as_deref().map(crate::explorer::is_in_use_error).unwrap_or(false);
        if !in_use.is_empty() || whole {
            let paths = if in_use.is_empty() { j_sources.clone() } else { in_use };
            worker::spawn("rivet-inuse", move || {
                let apps = rivet_win::extra::apps_using(&paths);
                if let Some(a) = apps.first() {
                    let what = if paths.len() == 1 { format!("'{}'", names::leaf(&paths[0])) } else { "These files".to_string() };
                    let more = if apps.len() > 1 { format!(" (and {} more)", apps.len() - 1) } else { String::new() };
                    post(Msg::Done { text: format!("{what} is open in {a}{more}. Close it and try again."), error: true, refresh: Vec::new() });
                }
            });
        }
        // Select what was created (rename target, pasted items).
        if let Some(first) = completed.first().map(|c| c.1.clone()).filter(|s| !s.is_empty()) {
            let key = self.key();
            if let Some(v) = self.views.get_mut(&key) {
                if names::parent(&first).map(|p| p.eq_ignore_ascii_case(&v.path)).unwrap_or(false) {
                    v.pending_select = Some(first);
                }
            }
        }
        // Watchers refresh real folders; virtual and non-watched views refresh here.
        let keys: Vec<_> = self.views.keys().copied().collect();
        for k in keys {
            let reload = self.views.get(&k).map(|v| v.watcher.is_none() && v.search.is_none()).unwrap_or(false);
            if reload {
                self.load(k, true);
            } else {
                self.on_watch(self.views[&k].token);
            }
        }
        self.jobs.retain(|j| j.finished.is_none() || j.started.elapsed().as_secs() < 600);
        self.invalidate();
    }

    pub fn delete(&mut self, permanent: bool) {
        let paths = self.selected_paths();
        if paths.is_empty() || !self.view().map(|v| !v.virtual_page).unwrap_or(false) {
            return;
        }
        let in_bin = self.cur_path() == RECYCLE_BIN;
        let n = paths.len();
        let hwnd = self.hwnd.0 as isize;
        if permanent || in_bin {
            let list: Vec<String> = paths.iter().take(12).cloned().collect();
            let mut content = list.join("\n");
            if n > 12 {
                content.push_str(&format!("\n…and {} more", n - 12));
            }
            let main = if n == 1 { format!("Permanently delete \"{}\"?", names::leaf(&paths[0])) } else { format!("Permanently delete these {n} items?") };
            self.modals.push(Modal::Confirm {
                title: "Delete permanently".into(),
                main,
                content: format!("This can't be undone. They won't go to the Recycle Bin.\n\n{content}"),
                danger: true,
                then: Box::new(move |app, yes| {
                    if yes {
                        app.start_job(format!("Deleting {}", rivet_core::format::items(n)), Request { kind: OpKind::Delete, sources: paths, dest: None, hwnd, rename_on_collision: false }, false, false);
                    }
                }),
            });
            return;
        }
        let go = move |app: &mut App| {
            app.start_job(format!("Recycling {}", rivet_core::format::items(n)), Request { kind: OpKind::Recycle, sources: paths, dest: None, hwnd, rename_on_collision: false }, true, false);
        };
        if self.settings.confirm_recycle {
            self.modals.push(Modal::Confirm {
                title: "Delete".into(),
                main: if n == 1 { "Move this item to the Recycle Bin?".into() } else { format!("Move these {n} items to the Recycle Bin?") },
                content: String::new(),
                danger: false,
                then: Box::new(move |app, yes| {
                    if yes {
                        go(app)
                    }
                }),
            });
        } else {
            go(self);
        }
    }

    pub fn copy_to_clipboard(&mut self, cut: bool) {
        let paths = self.selected_paths();
        if paths.is_empty() || !self.can_write_paths(&paths) {
            return;
        }
        if rivet_win::clip::set_files(self.hwnd, &paths, cut) {
            self.cut = if cut { paths.iter().map(|p| p.to_lowercase()).collect() } else { HashSet::new() };
            self.cut_seq = rivet_win::clip::sequence();
            if !cut {
                self.toast(format!("Copied {}", rivet_core::format::items(paths.len())), false);
            }
        }
        self.invalidate();
    }

    fn can_write_paths(&self, paths: &[String]) -> bool {
        paths.iter().all(|p| Self::is_fs_path(p) || p.contains(":\\") || shell::device_levels(p).is_some())
    }

    pub fn paste(&mut self, into: Option<String>) {
        let dest = into.unwrap_or_else(|| self.cur_path());
        // Folders on disk, and folders on a phone or camera (Windows' copy engine writes there).
        if !Self::is_fs_path(&dest) && shell::device_levels(&dest).map(|l| l.len() < 2).unwrap_or(true) {
            return;
        }
        let Some((paths, cut)) = rivet_win::clip::get_files(self.hwnd) else {
            self.toast("There's nothing to paste.", false);
            return;
        };
        if paths.is_empty() {
            return;
        }
        self.transfer(paths, dest, cut, true);
    }

    /// Files dropped on a folder: copy or move them as a Rivet job, or ask (right-button drag)
    /// in Rivet's own menu. Links are left to the Shell.
    pub fn drop_transfer(&mut self, dest: String, paths: Vec<String>, effect: u32, ask: bool) -> bool {
        self.drop_hover = None;
        self.spring = None;
        if dest.starts_with("rivet:") {
            // A group, "Add a file or folder" or the empty pane: add them to the pane.
            self.drop_on_nav(&dest, paths);
            return true;
        }
        if paths.iter().all(|p| names::parent(p).map(|x| x.eq_ignore_ascii_case(&dest)).unwrap_or(false)) {
            return true; // dropped back where they came from: nothing to do
        }
        if ask {
            let mut pt = POINT::default();
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt);
            }
            let entries = vec![
                rivet_win::menu::Entry::item(1, "Copy here"),
                rivet_win::menu::Entry::item(2, "Move here"),
                rivet_win::menu::Entry::item(3, "Create shortcuts here"),
                rivet_win::menu::Entry::Separator,
                rivet_win::menu::Entry::item(4, "Cancel"),
            ];
            let nodes = rivet_win::menu::own_nodes(&entries);
            self.open_popup(
                pt,
                nodes,
                crate::popup::Then::Own(Box::new(move |app, id| match id {
                    1 => app.transfer(paths, dest, false, false),
                    2 => app.transfer(paths, dest, true, false),
                    3 => {
                        for p in paths {
                            let stem = names::leaf(&p).to_string();
                            let name = names::unique_name(&format!("{stem} - Shortcut.lnk"), false, |n| rivet_win::fs::exists(&names::join(&dest, n)));
                            if let Err(e) = shell::create_shortcut(&p, &names::join(&dest, &name)) {
                                app.toast(e.message(), true);
                            }
                        }
                    }
                    _ => {}
                })),
            );
            return true;
        }
        const MOVE: u32 = 2;
        const COPY: u32 = 1;
        if effect & MOVE != 0 {
            self.transfer(paths, dest, true, false);
        } else if effect & COPY != 0 {
            self.transfer(paths, dest, false, false);
        } else {
            return false;
        }
        self.invalidate();
        true
    }

    /// Copy or move `paths` into `dest` as a Rivet job. Name clashes are settled first in
    /// Rivet's own dialog (Replace / Keep both / Skip); pasting into the source folder makes
    /// copies ("a - Copy.txt").
    pub fn transfer(&mut self, paths: Vec<String>, dest: String, cut: bool, clipboard: bool) {
        let same = paths.iter().all(|p| names::parent(p).map(|x| x.eq_ignore_ascii_case(&dest)).unwrap_or(false));
        if cut && same {
            return; // moving into the same folder does nothing
        }
        if paths.iter().any(|p| names::is_within(&dest, p)) {
            self.toast("A folder can't be copied or moved into itself.", true);
            return;
        }
        let clashes: Vec<String> = if same { Vec::new() } else { paths.iter().filter(|p| rivet_win::fs::exists(&names::join(&dest, names::leaf(p)))).cloned().collect() };
        let label_dest = self.label_for(&dest);
        let dest_shown = dest.clone();
        let go = move |app: &mut App, sources: Vec<String>, keep_both: bool| {
            if sources.is_empty() {
                return;
            }
            let n = sources.len();
            let hwnd = app.hwnd.0 as isize;
            let kind = if cut { OpKind::Move } else { OpKind::Copy };
            let label = format!("{} {} to {}", if cut { "Moving" } else { "Copying" }, rivet_core::format::items(n), label_dest);
            app.start_job(label, Request { kind, sources, dest: Some(dest.clone()), hwnd, rename_on_collision: same || keep_both }, true, cut && clipboard);
        };
        if clashes.is_empty() {
            go(self, paths, false);
            return;
        }
        let n = clashes.len();
        let mut list: Vec<String> = clashes.iter().take(5).map(|p| names::leaf(p).to_string()).collect();
        if n > 5 {
            list.push(format!("and {} more", n - 5));
        }
        let title = if n == 1 { format!("\u{201C}{}\u{201D} is already there", names::leaf(&clashes[0])) } else { format!("{n} items are already there") };
        let body = format!("\u{201C}{}\u{201D} already has {} with the same name. Replace overwrites files and merges folders; Keep both adds a number to the new copy.", self.label_for(&dest_shown), if n == 1 { "an item" } else { "items" });
        let others: Vec<String> = paths.iter().filter(|p| !clashes.contains(p)).cloned().collect();
        use crate::dialog::Style;
        self.dialog(title, body, list, vec![("Replace", Style::Primary), ("Keep both", Style::Plain), ("Skip", Style::Plain), ("Cancel", Style::Plain)], 3, move |app, i| match i {
            0 => go(app, paths, false),
            1 => go(app, paths, true),
            2 => go(app, others, false),
            _ => {}
        });
    }

    pub fn paste_shortcut(&mut self) {
        let dest = self.cur_path();
        let Some((paths, _)) = rivet_win::clip::get_files(self.hwnd) else { return };
        for p in paths {
            let stem = names::leaf(&p).to_string();
            let name = names::unique_name(&format!("{stem} - Shortcut.lnk"), false, |n| rivet_win::fs::exists(&names::join(&dest, n)));
            if let Err(e) = shell::create_shortcut(&p, &names::join(&dest, &name)) {
                self.toast(e.message(), true);
            }
        }
    }

    pub fn copy_path(&mut self) {
        let paths = self.selection_or_current();
        if paths.is_empty() {
            return;
        }
        let text = paths.iter().map(|p| format!("\"{p}\"")).collect::<Vec<_>>().join("\r\n");
        rivet_win::clip::set_text(self.hwnd, &text);
        self.toast(if paths.len() == 1 { "Copied path".to_string() } else { format!("Copied {} paths", paths.len()) }, false);
    }

    pub fn new_folder(&mut self) {
        if !self.can_write_here() {
            return;
        }
        let dir = self.cur_path();
        let name = names::new_folder_name(|n| rivet_win::fs::exists(&names::join(&dir, n)));
        let path = names::join(&dir, &name);
        match rivet_win::fs::create_dir(&path) {
            Ok(()) => {
                self.journal.record(Op::Create { path: path.clone() });
                self.select_and_rename(path);
            }
            Err(e) => {
                // Protected folders need the Shell (it can elevate); fall back to IFileOperation.
                let hwnd = self.hwnd.0 as isize;
                if e.code().0 as u32 == 0x80070005 {
                    self.start_job(format!("New folder in {}", self.label_for(&dir)), Request { kind: OpKind::NewFolder(name), sources: vec![], dest: Some(dir), hwnd, rename_on_collision: true }, true, false);
                } else {
                    self.toast(e.message(), true);
                }
            }
        }
    }

    pub fn new_file(&mut self, base: &str, contents: &[u8]) {
        if !self.can_write_here() {
            return;
        }
        let dir = self.cur_path();
        let name = names::unique_name(base, false, |n| rivet_win::fs::exists(&names::join(&dir, n)));
        let path = names::join(&dir, &name);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path).and_then(|mut f| std::io::Write::write_all(&mut f, contents)) {
            Ok(()) => {
                self.journal.record(Op::Create { path: path.clone() });
                self.select_and_rename(path);
            }
            Err(e) => self.toast(e.to_string(), true),
        }
    }

    pub(crate) fn select_and_rename(&mut self, path: String) {
        let key = self.key();
        if let Some(v) = self.views.get_mut(&key) {
            v.pending_select = Some(path);
            v.pending_rename = true;
        }
        self.on_watch(self.views.get(&key).map(|v| v.token).unwrap_or(0));
        self.apply_pending(key);
    }

    pub fn create_shortcut_here(&mut self) {
        let dir = self.cur_path();
        for p in self.selected_paths() {
            let stem = names::leaf(&p).to_string();
            let name = names::unique_name(&format!("{stem} - Shortcut.lnk"), false, |n| rivet_win::fs::exists(&names::join(&dir, n)));
            if let Err(e) = shell::create_shortcut(&p, &names::join(&dir, &name)) {
                self.toast(e.message(), true);
            }
        }
    }

    /// Commit an inline rename typed by the user.
    pub fn commit_rename(&mut self, multi: bool, text: String) {
        let Some(target) = self.rename_target.take() else { return };
        let text = text.trim_end().to_string();
        let old = names::leaf(&target).to_string();
        if text.is_empty() || text == old {
            return;
        }
        if let Err(e) = names::validate(&text) {
            self.toast(e.to_string(), true);
            return;
        }
        let hwnd = self.hwnd.0 as isize;
        let is_dir = rivet_win::fs::is_dir(&target);
        if multi {
            // Explorer: every selected item becomes "Name (1)", "Name (2)", ... keeping extensions.
            let paths = self.selected_paths();
            let (stem, _) = names::split_ext(&text, false);
            let stem = stem.to_string();
            let new_names: Vec<String> = paths
                .iter()
                .enumerate()
                .map(|(n, p)| {
                    let ext = if rivet_win::fs::is_dir(p) { String::new() } else { names::split_ext(names::leaf(p), false).1.to_string() };
                    format!("{stem} ({}){ext}", n + 1)
                })
                .collect();
            let label = format!("Renaming {}", rivet_core::format::items(paths.len()));
            self.start_job(label, Request { kind: OpKind::RenameEach(new_names), sources: paths, dest: None, hwnd, rename_on_collision: false }, true, false);
            return;
        }
        let old_ext = names::split_ext(&old, is_dir).1.to_lowercase();
        let new_ext = names::split_ext(&text, is_dir).1.to_lowercase();
        let go = move |app: &mut App| {
            app.start_job(format!("Renaming {old}"), Request { kind: OpKind::Rename(text), sources: vec![target], dest: None, hwnd, rename_on_collision: false }, true, false);
        };
        if !is_dir && old_ext != new_ext && self.settings.show_extensions {
            self.modals.push(Modal::Confirm {
                title: "Rename".into(),
                main: "If you change a file name extension, the file might become unusable.".into(),
                content: "Are you sure you want to change it?".into(),
                danger: false,
                then: Box::new(move |app, yes| {
                    if yes {
                        go(app)
                    }
                }),
            });
        } else {
            go(self);
        }
    }

    // ---------- undo / redo ----------

    pub fn undo(&mut self) {
        let Some(op) = self.journal.take_undo() else {
            self.toast("Nothing to undo", false);
            return;
        };
        let hwnd = self.hwnd.0 as isize;
        let desc = op.describe();
        let op2 = op.clone();
        worker::spawn("rivet-undo", move || {
            let ok = undo_op(&op2, hwnd);
            post(Msg::ArchiveDone { id: u64::MAX - 1, result: if ok { Ok(format!("Undid {desc}")) } else { Err(format!("Couldn't undo {desc}")) } });
        });
        self.journal.undone(op);
    }

    pub fn redo(&mut self) {
        let Some(op) = self.journal.take_redo() else {
            self.toast("Nothing to redo", false);
            return;
        };
        let hwnd = self.hwnd.0 as isize;
        let desc = op.describe();
        let op2 = op.clone();
        worker::spawn("rivet-redo", move || {
            let ok = redo_op(&op2, hwnd);
            post(Msg::ArchiveDone { id: u64::MAX - 1, result: if ok { Ok(format!("Redid {desc}")) } else { Err(format!("Couldn't redo {desc}")) } });
        });
        self.journal.redone(op);
    }

    // ---------- archives ----------

    pub fn compress(&mut self) {
        let paths = self.selected_paths();
        if paths.is_empty() || !self.can_write_here() {
            return;
        }
        let dir = self.cur_path();
        let base = if paths.len() == 1 { names::split_ext(names::leaf(&paths[0]), rivet_win::fs::is_dir(&paths[0])).0.to_string() } else { self.label_for(&dir) };
        let name = names::unique_name(&format!("{base}.zip"), false, |n| rivet_win::fs::exists(&names::join(&dir, n)));
        let out = names::join(&dir, &name);
        self.archive_job(format!("Compressing to {name}"), move |prog| {
            let srcs: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
            rivet_archive::create_zip(&srcs, std::path::Path::new(&out), &mut |d, t, _| prog(d, t)).map(|_| out.clone()).map_err(|e| e.to_string())
        });
    }

    pub fn extract(&mut self, here: bool) {
        let archives: Vec<String> = self.selected_paths().into_iter().filter(|p| rivet_archive::is_archive(std::path::Path::new(p))).collect();
        if archives.is_empty() {
            self.toast("Select a .zip, .tar or .tar.gz file to extract.", false);
            return;
        }
        for a in archives {
            let ap = PathBuf::from(&a);
            let dest = if here { ap.parent().map(|p| p.to_path_buf()).unwrap_or_default() } else { rivet_archive::default_destination(&ap) };
            let label = format!("Extracting {}", names::leaf(&a));
            self.archive_job(label, move |prog| rivet_archive::extract(&ap, &dest, false, Default::default(), &mut |d, t, _| prog(d, t)).map(|_| dest.to_string_lossy().into_owned()).map_err(|e| e.to_string()));
        }
    }

    fn archive_job(&mut self, label: String, f: impl FnOnce(&mut dyn FnMut(u64, u64) -> bool) -> Result<String, String> + Send + 'static) {
        let id = self.next_token;
        self.next_token += 1;
        let progress = Arc::new(Progress::default());
        self.jobs.push(Job { id, label, progress: progress.clone(), started: std::time::Instant::now(), finished: None, kind: OpKind::Copy, sources: vec![], dest: None, cut_paste: false, record: false });
        worker::spawn("rivet-archive", move || {
            let p2 = progress.clone();
            let r = f(&mut |d, t| {
                let scale = (t / u32::MAX as u64).max(1);
                p2.total.store((t / scale) as u32, Ordering::Relaxed);
                p2.done.store((d / scale) as u32, Ordering::Relaxed);
                while p2.paused.load(Ordering::Relaxed) && !p2.cancel.load(Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                !p2.cancel.load(Ordering::Relaxed)
            });
            post(Msg::ArchiveDone { id, result: r });
        });
        self.jobs_open = true;
        self.invalidate();
    }

    pub fn on_archive_done(&mut self, id: u64, r: Result<String, String>) {
        if id == u64::MAX - 1 {
            match r {
                Ok(m) => self.toast(m, false),
                Err(e) => self.toast(e, true),
            }
            self.refresh();
            return;
        }
        if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
            j.finished = Some(r.clone());
        }
        match r {
            Ok(path) => {
                let key = self.key();
                if let Some(v) = self.views.get_mut(&key) {
                    v.pending_select = Some(path);
                }
                self.refresh();
            }
            Err(e) => self.toast(e, true),
        }
    }

    // ---------- inspector ----------

    pub fn inspector_changed(&mut self) {
        let target = self.view().and_then(|v| if v.sel.count() == 1 { v.focused().cloned().filter(|_| v.sel.is_selected(v.sel.focus.unwrap_or(usize::MAX))) } else { None });
        let path = target.as_ref().map(|t| t.path.clone()).unwrap_or_default();
        if path == self.inspector.path {
            return;
        }
        self.inspector.size_cancel.store(true, Ordering::Relaxed);
        self.inspector.path = path.clone();
        self.inspector.size = None;
        self.inspector.preview = None;
        self.inspector.preview_path.clear();
        if !self.settings.show_inspector && !self.settings.show_preview {
            return;
        }
        let Some(t) = target else { return };
        if t.kind == ItemKind::Folder && Self::is_fs_path(&t.path) {
            let cancel = Arc::new(AtomicBool::new(false));
            self.inspector.size_cancel = cancel.clone();
            let p = t.path.clone();
            worker::spawn("rivet-size", move || {
                let (b, f, d) = rivet_win::fs::folder_size(&p, &cancel);
                if !cancel.load(Ordering::Relaxed) {
                    post(Msg::FolderSize { path: p, bytes: b, files: f, folders: d });
                }
            });
        } else if self.settings.show_preview && !t.is_container() && t.size.unwrap_or(0) < 64 << 20 && rivet_core::item::category(&t) != rivet_core::item::Category::Image {
            let p = t.path.clone();
            worker::spawn("rivet-preview", move || {
                let text = worker::read_preview(&p);
                post(Msg::Preview { path: p, text });
            });
        }
    }

    // ---------- navigation pane ----------

    pub fn rebuild_nav(&mut self) {
        let mut out = Vec::new();
        out.push(NavNode { path: HOME.into(), label: "Home".into(), depth: 0, expandable: false, expanded: false, icon: NavIcon::Home, section: false });
        // OneDrive sits under Home, as in Explorer.
        for root in rivet_win::extra::cloud_roots() {
            let leaf = names::leaf(root).to_string();
            self.push_tree(&mut out, root, leaf, 0, NavIcon::Known(0xE753));
        }
        let groups = self.settings.pin_groups.clone();
        for p in self.settings.pins.clone().into_iter().filter(|p| p.group.is_empty() || !groups.contains(&p.group)) {
            if !rivet_win::fs::is_dir(&p.path) && rivet_win::fs::exists(&p.path) {
                let label = if p.label.is_empty() { names::leaf(&p.path).to_string() } else { p.label.clone() };
                out.push(NavNode { path: p.path.clone(), label, depth: 0, expandable: false, expanded: false, icon: NavIcon::File, section: false });
                continue;
            }
            let label = if p.label.is_empty() { names::leaf(&p.path).to_string() } else { p.label.clone() };
            // Known folders use their Windows icon (as in Explorer); other pins a folder.
            let icon = match label.as_str() {
                "Desktop" | "Downloads" | "Documents" | "Pictures" | "Music" | "Videos" => NavIcon::Shell,
                _ => NavIcon::Folder,
            };
            self.push_tree(&mut out, &p.path, label, 0, icon);
        }
        out.push(NavNode { path: ADD_PIN.into(), label: "Add a file or folder".into(), depth: 0, expandable: false, expanded: false, icon: NavIcon::Known(0xE710), section: false });
        // Your groups (nested), each a collapsible header over its groups, files and folders.
        self.push_groups(&mut out, "", 0);
        out.push(NavNode { path: String::new(), label: String::new(), depth: 0, expandable: false, expanded: false, icon: NavIcon::Folder, section: true });
        let pc_open = self.nav_expanded.contains(THIS_PC);
        out.push(NavNode { path: THIS_PC.into(), label: "This PC".into(), depth: 0, expandable: true, expanded: pc_open, icon: NavIcon::Pc, section: false });
        if pc_open {
            for d in self.visible_drives() {
                self.push_tree(&mut out, &d.root, d.display(), 1, NavIcon::Drive);
            }
            for d in self.devices.clone() {
                self.push_tree(&mut out, &d.path, d.name.clone(), 1, NavIcon::Shell);
            }
        }
        if self.settings.show_libraries {
            out.push(NavNode { path: shell::LIBRARIES.into(), label: "Libraries".into(), depth: 0, expandable: false, expanded: false, icon: NavIcon::Known(0xE8F1), section: false });
        }
        out.push(NavNode { path: shell::NETWORK.into(), label: "Network".into(), depth: 0, expandable: false, expanded: false, icon: NavIcon::Network, section: false });
        if !rivet_win::extra::wsl_distros().is_empty() {
            // Linux: the WSL distributions, each a share on \wsl.localhost.
            let open = self.nav_expanded.contains(&vk(WSL));
            out.push(NavNode { path: WSL.into(), label: "Linux".into(), depth: 0, expandable: true, expanded: open, icon: NavIcon::Known(0xE756), section: false });
            if open {
                for d in rivet_win::extra::wsl_distros() {
                    let p = format!(r"{WSL}\{d}");
                    self.push_tree(&mut out, &p, d.clone(), 1, NavIcon::Folder);
                }
            }
        }
        out.push(NavNode { path: RECYCLE_BIN.into(), label: "Recycle Bin".into(), depth: 0, expandable: false, expanded: false, icon: NavIcon::Bin, section: false });
        self.nav_nodes = out;
        if self.nav_reveal {
            let cur = self.cur_path();
            if let Some(i) = self.nav_nodes.iter().position(|n| !n.section && n.path.eq_ignore_ascii_case(&cur)) {
                self.nav_reveal = false;
                self.nav_focus = i;
                let y = i as f32 * 30.0;
                let h = (self.sidebar_rect.h - 16.0).max(60.0);
                if y < self.nav_scroll || y + 30.0 > self.nav_scroll + h {
                    self.nav_scroll = (y - h / 3.0).max(0.0);
                }
            }
        }
    }

    pub fn push_tree_pub(&mut self, out: &mut Vec<NavNode>, path: &str, label: String, depth: u32) {
        self.push_tree(out, path, label, depth, NavIcon::Folder);
    }

    /// Work out the sizes of the open folder's subfolders in the background, so the Size
    /// column fills in without clicking each one. Cancelled when another folder opens.
    pub fn size_folders_in_view(&mut self, key: (TabId, usize)) {
        if !self.settings.list_folder_sizes {
            return;
        }
        let Some(v) = self.views.get(&key) else { return };
        if v.virtual_page || !Self::is_fs_path(&v.path) || v.path.starts_with("\\\\") {
            return;
        }
        let folders: Vec<String> = v.items.iter().filter(|i| i.kind == ItemKind::Folder && !i.is_online_only()).map(|i| i.path.clone()).filter(|p| !self.sizes.contains_key(&p.to_lowercase())).collect();
        if let Some(old) = self.size_pass.take() {
            old.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if folders.is_empty() {
            return;
        }
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.size_pass = Some(cancel.clone());
        // A few threads share the list: small folders come back at once, big ones as they finish.
        let queue = std::sync::Arc::new(std::sync::Mutex::new(folders));
        for n in 0..3 {
            let (q, c) = (queue.clone(), cancel.clone());
            worker::spawn(if n == 0 { "rivet-sizes" } else { "rivet-sizes-n" }, move || loop {
                if c.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                let Some(f) = q.lock().ok().and_then(|mut q| if q.is_empty() { None } else { Some(q.remove(0)) }) else { return };
                let (b, fl, d) = rivet_win::fs::folder_size(&f, &c);
                if c.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                post(Msg::FolderSize { path: f, bytes: b, files: fl, folders: d });
            });
        }
    }

    fn push_tree(&mut self, out: &mut Vec<NavNode>, path: &str, label: String, depth: u32, icon: NavIcon) {
        let open = self.nav_expanded.contains(&vk(path));
        out.push(NavNode { path: path.into(), label, depth, expandable: true, expanded: open, icon, section: false });
        if open && depth < 24 {
            let kids = match self.nav_children.get(&vk(path)) {
                Some(k) => k.clone(),
                None => {
                    self.load_nav_children(path);
                    Vec::new()
                }
            };
            for (p, l, dir) in kids {
                if dir {
                    self.push_tree(out, &p, l, depth + 1, NavIcon::Folder);
                } else {
                    out.push(NavNode { path: p, label: l, depth: depth + 1, expandable: false, expanded: false, icon: NavIcon::File, section: false });
                }
            }
        }
    }

    fn load_nav_children(&mut self, path: &str) {
        self.nav_children.insert(vk(path), Vec::new());
        let p = path.to_string();
        let filter = self.filter();
        // Hidden folders on the way to the open folder stay in the tree so it can be revealed.
        let open = format!("{}\\", self.cur_path().to_lowercase());
        let tidy = self.settings.tidy_tree;
        let files = self.settings.tree_files;
        let exts = self.settings.show_extensions;
        worker::spawn("rivet-tree", move || {
            let all = rivet_win::fs::Filter { hidden: true, protected: true };
            // Phones and other Shell folders are listed through the Shell.
            let items = if App::is_fs_path(&p) {
                rivet_win::fs::list(&p, all).unwrap_or_default()
            } else {
                shell::list_namespace(&p).unwrap_or_default()
            };
            let mut kids: Vec<(String, String, bool)> = items
                .iter()
                .filter(|i| i.kind == ItemKind::Folder)
                .filter(|i| (filter.allows(i.attributes) && !(tidy && names::is_temp_name(&i.name))) || open.starts_with(&format!("{}\\", i.path.to_lowercase())))
                .map(|i| (i.path.clone(), i.name.clone(), true))
                .collect();
            kids.sort_by(|a, b| rivet_core::sort::natural_cmp(&a.1, &b.1));
            if files {
                // Files after the subfolders, as in the file list. Capped so a huge folder
                // does not flood the tree.
                let mut fs: Vec<(String, String, bool)> = items
                    .iter()
                    .filter(|i| i.kind != ItemKind::Folder && filter.allows(i.attributes) && !(tidy && names::is_temp_name(&i.name)))
                    .map(|i| {
                        let label = if exts { i.name.clone() } else { match i.name.rfind('.') {
                            Some(d) if d > 0 => i.name[..d].to_string(),
                            _ => i.name.clone(),
                        } };
                        (i.path.clone(), label, false)
                    })
                    .collect();
                fs.sort_by(|a, b| rivet_core::sort::natural_cmp(&a.1, &b.1));
                fs.truncate(2000);
                kids.extend(fs);
            }
            post(Msg::TreeChildren { path: p, children: kids });
        });
    }

    pub fn toggle_nav(&mut self, path: &str) {
        let k = if path == THIS_PC { THIS_PC.to_string() } else { vk(path) };
        if !self.nav_expanded.remove(&k) {
            self.nav_expanded.insert(k.clone());
            self.nav_children.remove(&k);
            self.expand_anim = Some((path.to_string(), std::time::Instant::now()));
        }
        self.rebuild_nav();
        self.invalidate();
    }

    // ---------- edits ----------

    pub fn end_edit(&mut self, commit: bool) {
        let Some(kind) = self.editing.take() else { return };
        match kind {
            EditKind::Address => {
                let t = crate::edits::get_text(self.edits.address);
                crate::edits::hide(self.edits.address);
                if commit && !self.run_address(&t) {
                    if let Some(p) = self.resolve_input(&t) {
                        self.navigate(&p);
                    }
                }
            }
            EditKind::Rename { multi, .. } => {
                let t = crate::edits::get_text(self.edits.rename);
                crate::edits::hide(self.edits.rename);
                if commit {
                    self.commit_rename(multi, t);
                } else {
                    self.rename_target = None;
                }
            }
            EditKind::Overlay => {
                crate::edits::hide(self.edits.field);
            }
        }
        crate::edits::focus(self.hwnd);
        self.invalidate();
    }

    pub fn begin_rename(&mut self) {
        if !self.can_write_here() && self.cur_path() != HOME {
            return;
        }
        let Some(v) = self.view() else { return };
        let Some(f) = v.sel.focus.filter(|f| v.sel.is_selected(*f)).or_else(|| v.sel.indices().first().copied()) else { return };
        let multi = v.sel.count() > 1;
        let Some(item) = v.item_at(f).cloned() else { return };
        if item.kind == ItemKind::Drive || v.virtual_page {
            return;
        }
        self.rename_target = Some(item.path.clone());
        self.editing = Some(EditKind::Rename { pane: self.ws.tab().active_pane, multi });
        let sel_end = if item.is_container() { item.name.encode_utf16().count() } else { names::split_ext(&item.name, false).0.encode_utf16().count() };
        crate::edits::set_text(self.edits.rename, &item.name);
        crate::edits::select(self.edits.rename, 0, sel_end as i32);
        self.pending_rename_layout = true;
        self.invalidate();
    }

    pub fn begin_address(&mut self) {
        self.editing = Some(EditKind::Address);
        let p = self.cur_path();
        let text = if shell::is_virtual(&p) { self.label_for(&p) } else { p };
        crate::edits::set_text(self.edits.address, &text);
        crate::edits::select(self.edits.address, 0, -1);
        self.pending_rename_layout = true;
        self.invalidate();
    }

    // ---------- settings / view ----------

    pub fn set_mode(&mut self, m: ViewMode) {
        if let Some(v) = self.view_mut() {
            v.fv.mode = m;
            v.dirty = true;
            v.scroll = 0.0;
            v.scroll_x = 0.0;
        }
        self.remember_view();
        self.scroll_to_focus_later = Some(self.key());
        self.invalidate();
    }

    pub fn set_sort(&mut self, c: Column) {
        let key = self.key();
        if let Some(v) = self.views.get_mut(&key) {
            if v.fv.sort.column == c {
                v.fv.sort.ascending = !v.fv.sort.ascending;
            } else {
                v.fv.sort = SortKey { column: c, ascending: !matches!(c, Column::Modified | Column::Created | Column::Accessed | Column::Size) };
            }
        }
        self.rebuild_view(key);
        self.remember_view();
    }

    pub fn set_group(&mut self, g: GroupBy) {
        let key = self.key();
        if let Some(v) = self.views.get_mut(&key) {
            v.fv.group = g;
            v.collapsed.clear();
        }
        self.rebuild_view(key);
        self.remember_view();
    }

    pub fn apply_theme(&mut self) {
        self.pal = palette(self.settings.theme);
        crate::apply_window_theme(self.hwnd, self.pal.dark);
        crate::edits::set_colors(self.pal.text.colorref(), self.pal.raised.colorref());
        self.invalidate();
    }

    pub fn toggle_setting(&mut self, f: impl FnOnce(&mut Settings)) {
        f(&mut self.settings);
        self.settings_dirty = true;
        self.save_settings();
        let keys: Vec<_> = self.views.keys().copied().collect();
        for k in keys {
            if let Some(v) = self.views.get_mut(&k) {
                v.watcher = None;
            }
            self.load(k, true);
        }
        self.nav_children.clear();
        self.rebuild_nav();
        self.inspector.path.clear();
        self.inspector_changed();
        self.invalidate();
    }

    pub fn close_tab(&mut self, i: usize) {
        let id = self.ws.tabs[i].id;
        if !self.ws.close(i) {
            self.closing = true;
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(self.hwnd), windows::Win32::UI::WindowsAndMessaging::WM_CLOSE, Default::default(), Default::default());
            }
            return;
        }
        self.views.retain(|k, _| k.0 != id);
        self.after_tab_switch();
    }

    pub fn after_tab_switch(&mut self) {
        self.end_edit(false);
        self.request_git();
        let t = self.ws.tab().clone();
        for (i, p) in t.panes.iter().enumerate() {
            if !self.views.contains_key(&(t.id, i)) {
                self.open_view((t.id, i), p.path());
            }
        }
        self.after_location_change();
    }

    pub fn new_tab(&mut self, path: Option<String>) {
        let p = path.unwrap_or_else(|| HOME.to_string());
        self.ws.open(&p, true);
        let k = self.key();
        self.open_view(k, &p);
        self.after_location_change();
    }

    pub fn new_window(&self, path: Option<String>) {
        if let Ok(exe) = std::env::current_exe() {
            let mut c = std::process::Command::new(exe);
            if let Some(p) = path {
                c.arg(p);
            }
            let _ = c.spawn();
        }
    }

    // ---------- commands ----------

    pub fn exec(&mut self, cmd: Cmd) {
        use Cmd::*;
        match cmd {
            Back => self.go_history(true),
            Forward => self.go_history(false),
            Up => self.go_up(),
            Refresh => self.refresh(),
            FocusAddress => self.begin_address(),
            AddressDropDown => self.begin_address(),
            FocusSearch => crate::edits::focus_select_all(self.edits.search),
            Home => self.navigate(HOME),
            ThisPc => self.navigate(THIS_PC),
            RecycleBin => self.navigate(RECYCLE_BIN),
            Downloads2 => self.open_download(),
            ConnectNetwork => self.open_overlay(OverlayKind::Connect),
            Plugins => self.open_settings_section(crate::settings_page::PLUGINS),
            Downloads => {
                let d = rivet_win::fs::downloads();
                self.navigate(&d)
            }
            NewTab => self.new_tab(None),
            CloseTab => {
                let i = self.ws.active;
                self.close_tab(i)
            }
            ReopenClosedTab => {
                if self.ws.reopen() {
                    self.after_tab_switch();
                }
            }
            NextTab | PrevTab => {
                self.ws.next(cmd == NextTab);
                self.after_tab_switch();
            }
            DuplicateTab => {
                self.ws.duplicate();
                self.after_tab_switch();
            }
            NewWindow => self.new_window(Some(self.cur_path())),
            CloseWindow => unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(self.hwnd), windows::Win32::UI::WindowsAndMessaging::WM_CLOSE, Default::default(), Default::default());
            },
            SplitPane => {
                self.ws.toggle_split();
                self.after_tab_switch();
            }
            SwitchPane => {
                let t = self.ws.tab_mut();
                if t.is_split() {
                    t.active_pane = 1 - t.active_pane;
                    self.after_location_change();
                } else {
                    crate::edits::focus_select_all(self.edits.search);
                }
            }
            Open => self.open_selection(false),
            OpenInNewTab => self.open_selection(true),
            OpenInNewWindow => {
                if let Some(p) = self.selected_paths().first().cloned() {
                    self.new_window(Some(p));
                }
            }
            OpenWith => {
                if let Some(p) = self.selected_paths().first().cloned() {
                    let hwnd = self.hwnd;
                    let _ = hwnd;
                    self.open_with_dialog(&p);
                }
            }
            Rename => self.begin_rename(),
            BatchRename => self.open_overlay(OverlayKind::BatchRename),
            Delete => self.delete(false),
            DeletePermanently => self.delete(true),
            Properties => {
                let paths = self.selection_or_current();
                if !paths.is_empty() {
                    self.open_properties(paths);
                }
            }
            Cut => self.copy_to_clipboard(true),
            Copy => self.copy_to_clipboard(false),
            Paste => self.paste(None),
            PasteShortcut => self.paste_shortcut(),
            CopyPath => self.copy_path(),
            NewFolder => self.new_folder(),
            NewTextFile => self.new_file("New Text Document.txt", b""),
            CreateShortcut => self.create_shortcut_here(),
            Undo => self.undo(),
            Redo => self.redo(),
            SelectAll => {
                if let Some(v) = self.view_mut() {
                    v.sel.select_all();
                }
                self.inspector_changed();
            }
            SelectNone => {
                if let Some(v) = self.view_mut() {
                    v.sel.clear();
                }
                self.inspector_changed();
            }
            InvertSelection => {
                if let Some(v) = self.view_mut() {
                    v.sel.invert();
                }
                self.inspector_changed();
            }
            SelectByPattern => self.open_overlay(OverlayKind::SelectPattern),
            PinToQuickAccess => {
                let targets: Vec<String> = { let s = self.selected_paths(); if s.is_empty() { vec![self.cur_path()] } else { s } };
                for p in targets {
                    if Self::is_fs_path(&p) && rivet_win::fs::exists(&p) {
                        let label = names::leaf(&p).to_string();
                        self.settings.toggle_pin(&p, &label);
                    }
                }
                self.settings_dirty = true;
                self.rebuild_nav();
                if self.cur_path() == HOME {
                    self.refresh();
                }
            }
            OpenTerminal => {
                let dir = self.selected_paths().into_iter().find(|p| rivet_win::fs::is_dir(p)).unwrap_or_else(|| self.cur_path());
                if Self::is_fs_path(&dir) {
                    let _ = shell::open_terminal(&dir, &self.settings.terminal);
                }
            }
            ShowInSystemExplorer => {
                let p = self.selected_paths().first().cloned().unwrap_or_else(|| self.cur_path());
                let _ = shell::reveal_in_explorer(&p);
            }
            Compress => self.compress(),
            ExtractHere => self.extract(true),
            ExtractTo => self.extract(false),
            ViewDetails => self.set_mode(ViewMode::Details),
            ViewList => self.set_mode(ViewMode::List),
            ViewTiles => self.set_mode(ViewMode::Tiles),
            ViewContent => self.set_mode(ViewMode::Content),
            ViewSmallIcons => self.set_mode(ViewMode::SmallIcons),
            ViewMediumIcons => self.set_mode(ViewMode::MediumIcons),
            ViewLargeIcons => self.set_mode(ViewMode::LargeIcons),
            ViewExtraLargeIcons => self.set_mode(ViewMode::ExtraLargeIcons),
            ZoomIn | ZoomOut => {
                if let Some(m) = self.view().map(|v| v.fv.mode.zoom(cmd == ZoomIn)) {
                    self.set_mode(m);
                }
            }
            ToggleHidden => self.toggle_setting(|s| s.show_hidden = !s.show_hidden),
            ToggleExtensions => self.toggle_setting(|s| s.show_extensions = !s.show_extensions),
            ToggleProtected => {
                if !self.settings.show_protected {
                    self.modals.push(Modal::Confirm {
                        title: "Show protected files".into(),
                        main: "Show protected operating system files?".into(),
                        content: "These files are required to start and run Windows. Deleting or editing them can make your computer inoperable.".into(),
                        danger: true,
                        then: Box::new(|app, yes| {
                            if yes {
                                app.toggle_setting(|s| s.show_protected = true);
                            }
                        }),
                    });
                } else {
                    self.toggle_setting(|s| s.show_protected = false);
                }
            }
            ToggleInspector => {
                self.settings.show_inspector = !self.settings.show_inspector;
                if self.settings.show_inspector {
                    self.settings.show_preview = false;
                }
                self.settings_dirty = true;
                self.inspector.path.clear();
                self.inspector_changed();
            }
            TogglePreview => {
                self.settings.show_preview = !self.settings.show_preview;
                if self.settings.show_preview {
                    self.settings.show_inspector = false;
                }
                self.settings_dirty = true;
                self.inspector.path.clear();
                self.inspector_changed();
            }
            ToggleNavPane => {
                self.settings.show_nav_pane = !self.settings.show_nav_pane;
                self.settings_dirty = true;
            }
            ToggleCheckboxes => {
                self.settings.show_checkboxes = !self.settings.show_checkboxes;
                self.settings_dirty = true;
            }
            ToggleTheme => {
                use rivet_core::settings::Theme;
                self.settings.theme = match self.settings.theme {
                    Theme::System => if self.pal.dark { Theme::Daylight } else { Theme::Graphite },
                    Theme::Graphite => Theme::Daylight,
                    Theme::Daylight => Theme::Oled,
                    Theme::Oled => Theme::Graphite,
                    Theme::HighContrast => Theme::System,
                };
                self.settings_dirty = true;
                self.apply_theme();
            }
            FullScreen => {
                self.fullscreen = !self.fullscreen;
                crate::set_fullscreen(self.hwnd, self.fullscreen);
            }
            SizeColumnsToFit => self.fit_columns(),
            CommandPalette => self.open_overlay(OverlayKind::Palette),
            Settings => self.open_settings_page(),
            Jobs => self.jobs_open = !self.jobs_open,
            StorageAnalyze => self.open_storage(),
            FindDuplicates => self.open_duplicates(),
            CompareFolders => self.start_compare(),
            ToggleTerminal => self.toggle_terminal(),
            ExpandToCurrent => {
                self.settings.show_nav_pane = true;
                self.expand_nav_to_current();
                self.rebuild_nav();
                self.focus_nav = true;
                if let Some(i) = self.nav_nodes.iter().position(|n| !n.section && n.path.eq_ignore_ascii_case(&self.cur_path())) {
                    self.nav_focus = i;
                }
            }
            EditTags => self.edit_labels(OverlayKind::EditTags),
            EditNote => self.edit_labels(OverlayKind::EditNote),
            Rules => {
                self.open_settings_page();
                if let Some(pg) = self.page.as_mut() {
                    pg.section = crate::settings_page::RULES;
                }
            }
            SizeFolders => {
                let p = self.cur_path();
                if Self::is_fs_path(&p) {
                    self.toast("Sizing folders… sort by Size when it finishes.", false);
                    self.size_children();
                }
            }
            CheckForUpdates => {
                self.update = crate::updater::State::Checking;
                crate::updater::check(true, self.settings.update_prerelease);
                self.toast("Checking for updates…", false);
            }
            ContextMenu => self.context_menu_keyboard(),
            Help => self.open_overlay(OverlayKind::Help),
            About => self.open_overlay(OverlayKind::About),
        }
        self.invalidate();
    }
}
