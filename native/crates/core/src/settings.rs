//! User settings, persisted as JSON in %LOCALAPPDATA%\Rivet\settings.json.
//! Unknown or missing fields fall back to defaults so older files keep loading.

use crate::sort::{Column, GroupBy, SortKey};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    System,
    Graphite,
    Daylight,
    Oled,
    HighContrast,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ViewMode {
    Details,
    List,
    Tiles,
    Content,
    SmallIcons,
    MediumIcons,
    LargeIcons,
    ExtraLargeIcons,
}

impl ViewMode {
    pub fn is_grid(self) -> bool {
        matches!(self, ViewMode::MediumIcons | ViewMode::LargeIcons | ViewMode::ExtraLargeIcons | ViewMode::Tiles)
    }
    /// Icon edge in DIPs for this mode.
    pub fn icon_size(self) -> f32 {
        match self {
            ViewMode::Details | ViewMode::List | ViewMode::SmallIcons => 16.0,
            ViewMode::Content | ViewMode::Tiles => 48.0,
            ViewMode::MediumIcons => 48.0,
            ViewMode::LargeIcons => 96.0,
            ViewMode::ExtraLargeIcons => 256.0,
        }
    }
    pub const ZOOM_ORDER: [ViewMode; 8] = [
        ViewMode::Details,
        ViewMode::List,
        ViewMode::SmallIcons,
        ViewMode::Content,
        ViewMode::Tiles,
        ViewMode::MediumIcons,
        ViewMode::LargeIcons,
        ViewMode::ExtraLargeIcons,
    ];
    pub fn zoom(self, larger: bool) -> ViewMode {
        let i = Self::ZOOM_ORDER.iter().position(|m| *m == self).unwrap_or(0);
        let j = if larger { (i + 1).min(Self::ZOOM_ORDER.len() - 1) } else { i.saturating_sub(1) };
        Self::ZOOM_ORDER[j]
    }
    pub fn label(self) -> &'static str {
        match self {
            ViewMode::Details => "Details",
            ViewMode::List => "List",
            ViewMode::Tiles => "Tiles",
            ViewMode::Content => "Content",
            ViewMode::SmallIcons => "Small icons",
            ViewMode::MediumIcons => "Medium icons",
            ViewMode::LargeIcons => "Large icons",
            ViewMode::ExtraLargeIcons => "Extra large icons",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColumnState {
    pub column: Column,
    pub width: f32,
    pub visible: bool,
}

/// Remembered view for one folder (Explorer's per-folder view memory).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderView {
    pub mode: ViewMode,
    pub sort: SortKey,
    pub group: GroupBy,
    pub columns: Vec<ColumnState>,
}

impl Default for ColumnState {
    fn default() -> Self {
        ColumnState { column: Column::Name, width: 280.0, visible: true }
    }
}

impl Default for FolderView {
    fn default() -> Self {
        FolderView { mode: ViewMode::Details, sort: SortKey::default(), group: GroupBy::None, columns: default_columns() }
    }
}

pub fn default_columns() -> Vec<ColumnState> {
    let w = |column, width, visible| ColumnState { column, width, visible };
    vec![
        w(Column::Name, 300.0, true),
        w(Column::Modified, 160.0, true),
        w(Column::Type, 150.0, true),
        w(Column::Size, 96.0, true),
        w(Column::Created, 160.0, false),
        w(Column::Accessed, 160.0, false),
        w(Column::Attributes, 90.0, false),
        w(Column::Path, 260.0, false),
    ]
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub path: String,
    pub label: String,
    /// The navigation pane group it sits in; empty = the top of the pane.
    pub group: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartLocation {
    Home,
    ThisPc,
    Downloads,
    LastSession,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConflictDefault {
    Ask,
    KeepBoth,
    Replace,
    Skip,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowPlacement {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub maximized: bool,
}

impl Default for WindowPlacement {
    fn default() -> Self {
        WindowPlacement { x: i32::MIN, y: i32::MIN, w: 1280, h: 800, maximized: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub accent_lime: bool,
    pub show_hidden: bool,
    pub show_extensions: bool,
    pub show_protected: bool,
    pub show_checkboxes: bool,
    pub show_nav_pane: bool,
    pub show_inspector: bool,
    pub show_preview: bool,
    pub show_status_bar: bool,
    pub show_command_bar: bool,
    pub compact_rows: bool,
    /// Expand the tree down to the open folder. Off: the nearest visible parent is highlighted.
    #[serde(rename = "expand_tree_to_open")]
    pub expand_to_current: bool,
    pub folders_first: bool,
    pub confirm_recycle: bool,
    pub single_click_open: bool,
    pub show_recent_in_home: bool,
    pub show_frequent_in_home: bool,
    pub start: StartLocation,
    pub restore_tabs: bool,
    pub conflict_default: ConflictDefault,
    pub default_view: FolderView,
    pub folder_views: HashMap<String, FolderView>,
    pub pins: Vec<Pin>,
    /// Your own navigation pane groups, in order.
    pub pin_groups: Vec<String>,
    /// Desktop, Downloads, Documents, Pictures, Music and Videos were pinned once (as in File
    /// Explorer); removing any of them afterwards sticks.
    pub default_pins_added: bool,
    pub recent_folders: Vec<String>,
    pub frequent: HashMap<String, u32>,
    pub last_tabs: Vec<String>,
    pub window: WindowPlacement,
    pub nav_width: f32,
    pub inspector_width: f32,
    pub auto_update: bool,
    pub update_prerelease: bool,
    pub last_update_check: u64,
    pub skipped_version: String,
    pub terminal: String,
    pub reduce_motion: bool,
    pub ui_scale: f32,
    pub radius: f32,
    pub search_subfolders: bool,
    pub use_search_index: bool,
    /// 0 follows the Windows display language, 1 left to right, 2 right to left.
    pub layout_direction: u8,
    /// Larger rows and targets for touch screens.
    pub touch_mode: bool,
    pub max_parallel_jobs: u32,
    /// Automation rules (see `rules`).
    pub rules: Vec<crate::rules::Rule>,
    /// Folder Options: always show icons, never thumbnails.
    pub icons_only: bool,
    /// Folder Options: the full path in the title bar.
    pub title_full_path: bool,
    /// Folder Options: compressed files in blue, encrypted in green.
    pub color_compressed: bool,
    /// Folder Options: pop-up descriptions for items.
    pub infotips: bool,
    /// Folder Options: folder sizes in those pop-ups.
    pub folder_tip_size: bool,
    /// Folder Options: hide drives with no media (card readers, empty DVD drives).
    pub hide_empty_drives: bool,
    /// Typing in the list goes to the search box instead of selecting by name.
    pub type_to_search: bool,
    /// Libraries in the navigation pane.
    pub show_libraries: bool,
    /// Pinned files, shown as Favorites in Home.
    pub favorites: Vec<String>,
    /// Recent searches, newest first.
    pub recent_searches: Vec<String>,
    /// Keep temporary folders (*.tmp, ~..., random names) out of the navigation pane.
    pub tidy_tree: bool,
    /// List files under folders in the navigation pane, not only folders.
    pub tree_files: bool,
    /// Work out folder sizes for the Size column when a folder opens.
    pub list_folder_sizes: bool,
    /// Show copies, moves and deletes in their own window (as File Explorer does).
    pub ops_window: bool,
    /// That window shows the speed graph and details.
    pub ops_details: bool,
    /// Start Rivet (minimized) when the user signs in.
    pub start_at_login: bool,
    /// Move File Explorer windows that other apps open with `explorer.exe /select` to Rivet.
    pub explorer_redirect: bool,
    /// "Always" from Rivet's Open with dialog: extension -> (app name, app id).
    pub open_with: std::collections::BTreeMap<String, (String, String)>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: Theme::System,
            accent_lime: true,
            show_hidden: false,
            show_extensions: true,
            show_protected: false,
            show_checkboxes: false,
            show_nav_pane: true,
            show_inspector: true,
            show_preview: false,
            show_status_bar: true,
            show_command_bar: true,
            compact_rows: false,
            expand_to_current: false,
            folders_first: true,
            confirm_recycle: false,
            single_click_open: false,
            show_recent_in_home: true,
            show_frequent_in_home: true,
            start: StartLocation::Home,
            restore_tabs: true,
            conflict_default: ConflictDefault::Ask,
            default_view: FolderView::default(),
            folder_views: HashMap::new(),
            pins: Vec::new(),
            pin_groups: Vec::new(),
            default_pins_added: false,
            recent_folders: Vec::new(),
            frequent: HashMap::new(),
            last_tabs: Vec::new(),
            window: WindowPlacement::default(),
            nav_width: 216.0,
            inspector_width: 272.0,
            auto_update: true,
            update_prerelease: false,
            last_update_check: 0,
            skipped_version: String::new(),
            terminal: "wt.exe".into(),
            reduce_motion: false,
            ui_scale: 1.0,
            radius: 12.0,
            search_subfolders: true,
            use_search_index: true,
            layout_direction: 0,
            touch_mode: false,
            max_parallel_jobs: 2,
            rules: Vec::new(),
            icons_only: false,
            title_full_path: false,
            color_compressed: false,
            infotips: true,
            folder_tip_size: true,
            hide_empty_drives: true,
            type_to_search: false,
            show_libraries: false,
            favorites: Vec::new(),
            recent_searches: Vec::new(),
            tidy_tree: true,
            tree_files: true,
            list_folder_sizes: true,
            ops_window: true,
            ops_details: true,
            start_at_login: false,
            explorer_redirect: false,
            open_with: Default::default(),
        }
    }
}

impl Settings {
    pub fn from_json(text: &str) -> Settings {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    fn key(path: &str) -> String {
        path.trim_end_matches('\\').to_lowercase()
    }

    pub fn view_for(&self, path: &str) -> FolderView {
        self.folder_views.get(&Self::key(path)).cloned().unwrap_or_else(|| self.default_view.clone())
    }

    pub fn remember_view(&mut self, path: &str, v: FolderView) {
        if self.folder_views.len() > 4000 {
            self.folder_views.clear(); // Explorer's bag limit is similar; keep the file small.
        }
        self.folder_views.insert(Self::key(path), v);
    }

    /// Record a visit for Recent and Frequent folders in Home.
    pub fn visited(&mut self, path: &str) {
        if path.starts_with("rivet:") || path.is_empty() {
            return;
        }
        self.recent_folders.retain(|p| !p.eq_ignore_ascii_case(path));
        self.recent_folders.insert(0, path.to_string());
        self.recent_folders.truncate(30);
        *self.frequent.entry(Self::key(path)).or_insert(0) += 1;
        if self.frequent.len() > 500 {
            let mut v: Vec<_> = self.frequent.drain().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1));
            v.truncate(250);
            self.frequent = v.into_iter().collect();
        }
    }

    pub fn frequent_folders(&self, n: usize) -> Vec<String> {
        let mut v: Vec<_> = self.frequent.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        v.into_iter().take(n).map(|(k, _)| self.recent_folders.iter().find(|r| Self::key(r) == *k).cloned().unwrap_or_else(|| k.clone())).collect()
    }

    pub fn is_pinned(&self, path: &str) -> bool {
        self.pins.iter().any(|p| p.path.eq_ignore_ascii_case(path))
    }

    pub fn toggle_pin(&mut self, path: &str, label: &str) {
        if self.is_pinned(path) {
            self.pins.retain(|p| !p.path.eq_ignore_ascii_case(path));
        } else {
            self.pins.push(Pin { path: path.into(), label: label.into(), group: String::new() });
        }
    }

    pub fn column_width(&self, c: Column) -> f32 {
        self.default_view.columns.iter().find(|s| s.column == c).map(|s| s.width).unwrap_or(120.0)
    }
}

impl Default for Pin {
    fn default() -> Self {
        Pin { path: String::new(), label: String::new(), group: String::new() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_tolerance() {
        let mut s = Settings::default();
        s.show_hidden = true;
        s.visited("C:\\Work");
        s.visited("C:\\work");
        let back = Settings::from_json(&s.to_json());
        assert_eq!(back, s);
        assert_eq!(back.recent_folders.len(), 1);
        let partial = Settings::from_json("{\"show_hidden\": true, \"unknown\": 3}");
        assert!(partial.show_hidden && partial.show_extensions);
        assert_eq!(Settings::from_json("not json"), Settings::default());
    }

    #[test]
    fn per_folder_views() {
        let mut s = Settings::default();
        let mut v = FolderView::default();
        v.mode = ViewMode::LargeIcons;
        s.remember_view("C:\\Pics\\", v.clone());
        assert_eq!(s.view_for("c:\\pics").mode, ViewMode::LargeIcons);
        assert_eq!(s.view_for("C:\\Other").mode, ViewMode::Details);
        assert_eq!(ViewMode::Details.zoom(false), ViewMode::Details);
        assert_eq!(ViewMode::LargeIcons.zoom(true), ViewMode::ExtraLargeIcons);
    }
}
