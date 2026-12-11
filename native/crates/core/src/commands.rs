//! Every user command, its label for menus and the command palette, and its default shortcut.
//! Shortcuts follow File Explorer where Explorer has one.

/// A key chord. `key` uses Windows virtual-key codes so the table matches what the window receives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub key: u16,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

const fn k(key: u16) -> Chord {
    Chord { key, ctrl: false, shift: false, alt: false }
}
const fn c(key: u16) -> Chord {
    Chord { key, ctrl: true, shift: false, alt: false }
}
const fn cs(key: u16) -> Chord {
    Chord { key, ctrl: true, shift: true, alt: false }
}
const fn a(key: u16) -> Chord {
    Chord { key, ctrl: false, shift: false, alt: true }
}
const fn s(key: u16) -> Chord {
    Chord { key, ctrl: false, shift: true, alt: false }
}

pub mod vk {
    pub const BACK: u16 = 0x08;
    pub const TAB: u16 = 0x09;
    pub const RETURN: u16 = 0x0D;
    pub const ESCAPE: u16 = 0x1B;
    pub const SPACE: u16 = 0x20;
    pub const PRIOR: u16 = 0x21;
    pub const NEXT: u16 = 0x22;
    pub const END: u16 = 0x23;
    pub const HOME: u16 = 0x24;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const INSERT: u16 = 0x2D;
    pub const DELETE: u16 = 0x2E;
    pub const F1: u16 = 0x70;
    pub const F2: u16 = 0x71;
    pub const F3: u16 = 0x72;
    pub const F4: u16 = 0x73;
    pub const F5: u16 = 0x74;
    pub const F6: u16 = 0x75;
    pub const F10: u16 = 0x79;
    pub const F11: u16 = 0x7A;
    pub const APPS: u16 = 0x5D;
    pub const OEM_PLUS: u16 = 0xBB;
    pub const OEM_MINUS: u16 = 0xBD;
    pub const OEM_COMMA: u16 = 0xBC;
    pub const ADD: u16 = 0x6B;
    pub const SUBTRACT: u16 = 0x6D;
    pub const BROWSER_BACK: u16 = 0xA6;
    pub const BROWSER_FORWARD: u16 = 0xA7;
    pub const BROWSER_REFRESH: u16 = 0xA8;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cmd {
    // Navigation
    Back,
    Forward,
    Up,
    Refresh,
    FocusAddress,
    AddressDropDown,
    FocusSearch,
    Home,
    ThisPc,
    RecycleBin,
    Downloads,
    // Tabs and windows
    NewTab,
    CloseTab,
    ReopenClosedTab,
    NextTab,
    PrevTab,
    DuplicateTab,
    NewWindow,
    CloseWindow,
    SplitPane,
    SwitchPane,
    // Items
    Open,
    OpenInNewTab,
    OpenInNewWindow,
    OpenWith,
    Rename,
    BatchRename,
    Delete,
    DeletePermanently,
    Properties,
    Cut,
    Copy,
    Paste,
    PasteShortcut,
    CopyPath,
    NewFolder,
    NewTextFile,
    CreateShortcut,
    Undo,
    Redo,
    SelectAll,
    SelectNone,
    InvertSelection,
    SelectByPattern,
    PinToQuickAccess,
    OpenTerminal,
    ShowInSystemExplorer,
    // Archives
    Compress,
    ExtractHere,
    ExtractTo,
    // View
    ViewDetails,
    ViewList,
    ViewTiles,
    ViewContent,
    ViewSmallIcons,
    ViewMediumIcons,
    ViewLargeIcons,
    ViewExtraLargeIcons,
    ZoomIn,
    ZoomOut,
    ToggleHidden,
    ToggleExtensions,
    ToggleProtected,
    ToggleInspector,
    TogglePreview,
    ToggleNavPane,
    ToggleCheckboxes,
    ToggleTheme,
    FullScreen,
    SizeColumnsToFit,
    // Tools
    CommandPalette,
    Settings,
    Jobs,
    Downloads2,
    ConnectNetwork,
    Plugins,
    StorageAnalyze,
    SizeFolders,
    FindDuplicates,
    CompareFolders,
    ToggleTerminal,
    ExpandToCurrent,
    EditTags,
    EditNote,
    Rules,
    CheckForUpdates,
    ContextMenu,
    Help,
    About,
}

pub struct Entry {
    pub cmd: Cmd,
    pub label: &'static str,
    pub group: &'static str,
    pub keys: &'static [Chord],
}

macro_rules! entries {
    ($( $cmd:ident, $label:expr, $group:expr, [$($key:expr),*] ;)*) => {
        pub static COMMANDS: &[Entry] = &[ $( Entry { cmd: Cmd::$cmd, label: $label, group: $group, keys: &[$($key),*] } ),* ];
    };
}

entries! {
    Back, "Back", "Navigate", [a(vk::LEFT), k(vk::BACK), k(vk::BROWSER_BACK)];
    Forward, "Forward", "Navigate", [a(vk::RIGHT), k(vk::BROWSER_FORWARD)];
    Up, "Up to parent folder", "Navigate", [a(vk::UP)];
    Refresh, "Refresh", "Navigate", [k(vk::F5), c(b'R' as u16), k(vk::BROWSER_REFRESH)];
    FocusAddress, "Edit address", "Navigate", [a(b'D' as u16), c(b'L' as u16)];
    AddressDropDown, "Address history", "Navigate", [k(vk::F4)];
    FocusSearch, "Search", "Navigate", [c(b'E' as u16), c(b'F' as u16), k(vk::F3)];
    ExpandToCurrent, "Expand navigation pane to open folder", "Navigate", [cs(b'E' as u16)];
    Home, "Home", "Navigate", [a(vk::HOME)];
    ThisPc, "This PC", "Navigate", [];
    RecycleBin, "Recycle Bin", "Navigate", [];
    Downloads, "Downloads folder", "Navigate", [];
    NewTab, "New tab", "Tabs", [c(b'T' as u16)];
    CloseTab, "Close tab", "Tabs", [c(b'W' as u16)];
    ReopenClosedTab, "Reopen closed tab", "Tabs", [cs(b'T' as u16)];
    NextTab, "Next tab", "Tabs", [c(vk::TAB)];
    PrevTab, "Previous tab", "Tabs", [cs(vk::TAB)];
    DuplicateTab, "Duplicate tab", "Tabs", [];
    NewWindow, "New window", "Tabs", [c(b'N' as u16)];
    CloseWindow, "Close window", "Tabs", [a(vk::F4)];
    SplitPane, "Split view", "Tabs", [cs(b'S' as u16)];
    SwitchPane, "Switch pane", "Tabs", [k(vk::F6)];
    Open, "Open", "Item", [k(vk::RETURN)];
    OpenInNewTab, "Open in new tab", "Item", [c(vk::RETURN)];
    OpenInNewWindow, "Open in new window", "Item", [];
    OpenWith, "Open with…", "Item", [];
    Rename, "Rename", "Item", [k(vk::F2)];
    BatchRename, "Batch rename…", "Item", [cs(vk::F2)];
    Delete, "Delete", "Item", [k(vk::DELETE), c(b'D' as u16)];
    DeletePermanently, "Delete permanently…", "Item", [s(vk::DELETE)];
    Properties, "Properties", "Item", [a(vk::RETURN)];
    Cut, "Cut", "Item", [c(b'X' as u16)];
    Copy, "Copy", "Item", [c(b'C' as u16), c(vk::INSERT)];
    Paste, "Paste", "Item", [c(b'V' as u16), s(vk::INSERT)];
    PasteShortcut, "Paste shortcut", "Item", [];
    CopyPath, "Copy as path", "Item", [cs(b'C' as u16)];
    NewFolder, "New folder", "Item", [cs(b'N' as u16)];
    NewTextFile, "New text document", "Item", [];
    CreateShortcut, "Create shortcut", "Item", [];
    Undo, "Undo", "Item", [c(b'Z' as u16)];
    Redo, "Redo", "Item", [c(b'Y' as u16)];
    SelectAll, "Select all", "Selection", [c(b'A' as u16)];
    SelectNone, "Select none", "Selection", [];
    InvertSelection, "Invert selection", "Selection", [];
    SelectByPattern, "Select by pattern…", "Selection", [];
    PinToQuickAccess, "Pin to Quick access", "Item", [];
    OpenTerminal, "Open in Terminal", "Item", [];
    ShowInSystemExplorer, "Show in File Explorer", "Item", [];
    Compress, "Compress to ZIP file", "Archive", [];
    ExtractHere, "Extract here", "Archive", [];
    ExtractTo, "Extract to folder", "Archive", [];
    ViewDetails, "Details", "View", [cs(b'6' as u16)];
    ViewList, "List", "View", [cs(b'5' as u16)];
    ViewTiles, "Tiles", "View", [cs(b'7' as u16)];
    ViewContent, "Content", "View", [cs(b'8' as u16)];
    ViewSmallIcons, "Small icons", "View", [cs(b'4' as u16)];
    ViewMediumIcons, "Medium icons", "View", [cs(b'3' as u16)];
    ViewLargeIcons, "Large icons", "View", [cs(b'2' as u16)];
    ViewExtraLargeIcons, "Extra large icons", "View", [cs(b'1' as u16)];
    ZoomIn, "Larger items", "View", [c(vk::OEM_PLUS)];
    ZoomOut, "Smaller items", "View", [c(vk::OEM_MINUS), c(vk::SUBTRACT)];
    ToggleHidden, "Show hidden items", "View", [c(b'H' as u16)];
    ToggleExtensions, "Show file name extensions", "View", [];
    ToggleProtected, "Show protected operating system files", "View", [];
    ToggleInspector, "Details pane", "View", [Chord { key: b'P' as u16, ctrl: false, shift: true, alt: true }];
    TogglePreview, "Preview pane", "View", [a(b'P' as u16)];
    ToggleNavPane, "Navigation pane", "View", [];
    ToggleCheckboxes, "Item check boxes", "View", [];
    ToggleTheme, "Switch light/dark theme", "View", [];
    FullScreen, "Full screen", "View", [k(vk::F11)];
    SizeColumnsToFit, "Size all columns to fit", "View", [c(vk::ADD)];
    CommandPalette, "Command palette", "Tools", [cs(b'P' as u16), c(b'K' as u16)];
    Settings, "Settings", "Tools", [c(vk::OEM_COMMA)];
    Jobs, "Transfers and jobs", "Tools", [cs(b'J' as u16)];
    Downloads2, "Download from URL", "Tools", [];
    ConnectNetwork, "Add a network location", "Tools", [];
    Plugins, "Plugins", "Tools", [];
    StorageAnalyze, "Analyze storage (treemap)", "Tools", [cs(b'A' as u16)];
    SizeFolders, "Calculate folder sizes here", "Tools", [];
    FindDuplicates, "Find duplicate files", "Tools", [cs(b'D' as u16)];
    CompareFolders, "Compare and sync the two panes", "Tools", [cs(b'Y' as u16)];
    ToggleTerminal, "Terminal", "View", [c(0xC0)];
    EditTags, "Edit tags", "Item", [];
    EditNote, "Edit note", "Item", [];
    Rules, "Automation rules", "Tools", [];
    CheckForUpdates, "Check for updates", "Tools", [];
    ContextMenu, "Context menu", "Item", [s(vk::F10), k(vk::APPS)];
    Help, "Keyboard shortcuts", "Tools", [k(vk::F1)];
    About, "About Rivet", "Tools", [];
}

pub fn entry(cmd: Cmd) -> &'static Entry {
    COMMANDS.iter().find(|e| e.cmd == cmd).expect("every command has an entry")
}

/// Find the command bound to a chord. Context decides some keys (Backspace in a text field is text).
pub fn lookup(ch: Chord) -> Option<Cmd> {
    COMMANDS.iter().find(|e| e.keys.contains(&ch)).map(|e| e.cmd)
}

/// "Ctrl+Shift+N" for menus and tooltips.
pub fn chord_text(ch: Chord) -> String {
    let mut s = String::new();
    if ch.ctrl {
        s.push_str("Ctrl+");
    }
    if ch.shift {
        s.push_str("Shift+");
    }
    if ch.alt {
        s.push_str("Alt+");
    }
    let key = ch.key;
    let name: String = match key {
        vk::BACK => "Backspace".into(),
        vk::TAB => "Tab".into(),
        vk::RETURN => "Enter".into(),
        vk::ESCAPE => "Esc".into(),
        vk::SPACE => "Space".into(),
        vk::LEFT => "Left".into(),
        vk::RIGHT => "Right".into(),
        vk::UP => "Up".into(),
        vk::DOWN => "Down".into(),
        vk::HOME => "Home".into(),
        vk::END => "End".into(),
        vk::INSERT => "Ins".into(),
        vk::DELETE => "Del".into(),
        vk::APPS => "Menu".into(),
        vk::OEM_PLUS | vk::ADD => "+".into(),
        vk::OEM_MINUS | vk::SUBTRACT => "-".into(),
        vk::OEM_COMMA => ",".into(),
        vk::BROWSER_BACK => "Browser Back".into(),
        vk::BROWSER_FORWARD => "Browser Forward".into(),
        vk::BROWSER_REFRESH => "Browser Refresh".into(),
        0x70..=0x87 => format!("F{}", key - 0x6F),
        0x30..=0x39 | 0x41..=0x5A => (key as u8 as char).to_string(),
        _ => format!("0x{key:02X}"),
    };
    s.push_str(&name);
    s
}

pub fn shortcut_text(cmd: Cmd) -> Option<String> {
    entry(cmd).keys.first().map(|k| chord_text(*k))
}

/// Command palette filter: every query word must prefix a word of the label, or occur in it.
pub fn palette_matches(label: &str, query: &str) -> bool {
    let l = label.to_lowercase();
    query.to_lowercase().split_whitespace().all(|q| l.contains(q))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_shortcuts() {
        assert_eq!(lookup(cs(b'N' as u16)), Some(Cmd::NewFolder));
        assert_eq!(lookup(k(vk::F2)), Some(Cmd::Rename));
        assert_eq!(lookup(a(vk::UP)), Some(Cmd::Up));
        assert_eq!(lookup(c(b'W' as u16)), Some(Cmd::CloseTab));
        assert_eq!(shortcut_text(Cmd::NewFolder).as_deref(), Some("Ctrl+Shift+N"));
        assert_eq!(shortcut_text(Cmd::Refresh).as_deref(), Some("F5"));
    }

    #[test]
    fn no_duplicate_bindings() {
        let mut seen = std::collections::HashSet::new();
        for e in COMMANDS {
            for key in e.keys {
                assert!(seen.insert(*key), "duplicate binding for {}", e.label);
            }
        }
    }
}
