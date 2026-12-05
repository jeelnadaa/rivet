//! Native popup menus: Rivet's own menus, merged with the Shell's context menu so every
//! installed handler (7-Zip, Git, OneDrive, Defender, Open with, Send to, New, ...) is there.

use crate::shell::Pidls;
use crate::wide;
use std::cell::RefCell;
use windows::core::{Interface, PCSTR, PCWSTR};
use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::Common::{ITEMIDLIST, STRRET};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const SHELL_FIRST: u32 = 0x1000;
pub const SHELL_LAST: u32 = 0x7FFF;
const CMIC_MASK_UNICODE: u32 = 0x0000_4000;

thread_local! {
    /// The Shell menu currently open, so the window procedure can forward owner-draw messages.
    static ACTIVE: RefCell<Option<IContextMenu2>> = const { RefCell::new(None) };
}

/// Forward WM_INITMENUPOPUP / WM_DRAWITEM / WM_MEASUREITEM / WM_MENUCHAR to an open Shell menu.
/// Returns Some(result) when the message was handled.
pub fn forward(msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    ACTIVE.with(|a| {
        let a = a.borrow();
        let cm2 = a.as_ref()?;
        if let Ok(cm3) = cm2.cast::<IContextMenu3>() {
            let mut r = LRESULT(0);
            if unsafe { cm3.HandleMenuMsg2(msg, wp, lp, Some(&mut r)) }.is_ok() {
                return Some(r);
            }
        } else if unsafe { cm2.HandleMenuMsg(msg, wp, lp) }.is_ok() {
            return Some(LRESULT(0));
        }
        None
    })
}

/// A menu entry for Rivet's own part of a menu.
#[derive(Clone)]
pub enum Entry {
    Item { id: u32, text: String, enabled: bool, checked: bool },
    Sub { text: String, items: Vec<Entry> },
    Separator,
}

impl Entry {
    pub fn item(id: u32, text: impl Into<String>) -> Entry {
        Entry::Item { id, text: text.into(), enabled: true, checked: false }
    }
    pub fn with(id: u32, text: impl Into<String>, enabled: bool, checked: bool) -> Entry {
        Entry::Item { id, text: text.into(), enabled, checked }
    }
}

fn build(menu: HMENU, items: &[Entry]) {
    for e in items {
        unsafe {
            match e {
                Entry::Item { id, text, enabled, checked } => {
                    let w = wide(text);
                    let mut f = MF_STRING;
                    if !enabled {
                        f |= MF_GRAYED;
                    }
                    if *checked {
                        f |= MF_CHECKED;
                    }
                    let _ = AppendMenuW(menu, f, *id as usize, PCWSTR(w.as_ptr()));
                }
                Entry::Sub { text, items } => {
                    if let Ok(sub) = CreatePopupMenu() {
                        build(sub, items);
                        let w = wide(text);
                        let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(w.as_ptr()));
                    }
                }
                Entry::Separator => {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                }
            }
        }
    }
}

/// Show Rivet's own menu at screen point `pt`; returns the chosen id or 0.
/// Set while the app is laid out right to left: menus open mirrored.
pub static RTL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn track_flags() -> u32 {
    let mut f = (TPM_RETURNCMD | TPM_RIGHTBUTTON).0;
    if RTL.load(std::sync::atomic::Ordering::Relaxed) {
        f |= TPM_LAYOUTRTL.0 | TPM_RIGHTALIGN.0;
    }
    f
}

pub fn popup(hwnd: HWND, pt: POINT, items: &[Entry]) -> u32 {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return 0 };
        build(m, items);
        let _ = SetForegroundWindow(hwnd);
        let id = TrackPopupMenuEx(m, track_flags(), pt.x, pt.y, hwnd, None).0 as u32;
        let _ = DestroyMenu(m);
        id
    }
}

/// What the user picked from a merged menu.
pub enum Choice {
    None,
    /// One of Rivet's ids.
    Own(u32),
    /// A Shell verb Rivet implements itself (rename, delete, cut, copy, paste, properties, ...).
    Verb(String),
    /// The Shell ran the command.
    Invoked,
}

fn is_recycled(p: &str) -> bool {
    p.to_lowercase().contains("\\$recycle.bin\\")
}

/// Items in the Recycle Bin must come from the Recycle Bin's own folder so their menu has
/// Restore ("undelete"); their file-system paths alone give a plain file menu.
fn recycle_menu_for(hwnd: HWND, paths: &[String]) -> windows::core::Result<IContextMenu> {
    let bin = crate::shell::item_for(crate::shell::RECYCLE_BIN)?;
    unsafe {
        let sf: IShellFolder = bin.BindToHandler(None, &BHID_SFObject)?;
        let mut en = None;
        let _ = sf.EnumObjects(hwnd, (SHCONTF_FOLDERS.0 | SHCONTF_NONFOLDERS.0 | SHCONTF_INCLUDEHIDDEN.0) as u32, &mut en);
        let en = en.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        let wanted: Vec<String> = paths.iter().map(|p| p.to_lowercase()).collect();
        let mut kids: Vec<*mut ITEMIDLIST> = Vec::new();
        loop {
            let mut one = [std::ptr::null_mut(); 1];
            let mut n = 0u32;
            if en.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let mut sr = STRRET::default();
            let mut keep = false;
            if sf.GetDisplayNameOf(one[0], SHGDN_FORPARSING, &mut sr).is_ok() {
                let mut out = windows::core::PWSTR::null();
                if StrRetToStrW(&mut sr, Some(one[0]), &mut out).is_ok() {
                    keep = wanted.contains(&crate::take_pwstr(out).to_lowercase());
                }
            }
            if keep {
                kids.push(one[0]);
            } else {
                CoTaskMemFree(Some(one[0] as *const _));
            }
        }
        if kids.is_empty() {
            return Err(windows::core::Error::from(E_FAIL));
        }
        let children: Vec<*const ITEMIDLIST> = kids.iter().map(|p| *p as *const _).collect();
        let r = sf.GetUIObjectOf(hwnd, &children, None);
        for k in kids {
            CoTaskMemFree(Some(k as *const _));
        }
        r
    }
}

fn context_menu_for(hwnd: HWND, paths: &[String]) -> windows::core::Result<IContextMenu> {
    if !paths.is_empty() && paths.iter().all(|p| is_recycled(p)) {
        return recycle_menu_for(hwnd, paths);
    }
    let pidls = Pidls::parse(paths)?;
    unsafe {
        let mut last = std::ptr::null_mut();
        let folder: IShellFolder = SHBindToParent(pidls.0[0], Some(&mut last))?;
        let children: Vec<_> = pidls.0.iter().map(|p| ILFindLastID(*p) as *const _).collect();
        folder.GetUIObjectOf(hwnd, &children, None)
    }
}

fn background_menu_for(hwnd: HWND, folder: &str) -> windows::core::Result<IContextMenu> {
    let it = crate::shell::item_for(folder)?;
    unsafe {
        let sf: IShellFolder = it.BindToHandler(None, &BHID_SFObject)?;
        sf.CreateViewObject(hwnd)
    }
}

fn verb_of(cm: &IContextMenu, id: u32) -> String {
    let mut buf = [0u16; 128];
    unsafe {
        if cm.GetCommandString((id - SHELL_FIRST) as usize, GCS_VERBW, None, windows::core::PSTR(buf.as_mut_ptr() as *mut u8), buf.len() as u32).is_ok() {
            return crate::from_wide(&buf).to_lowercase();
        }
    }
    String::new()
}

/// Verbs Rivet handles itself so behaviour (inline rename, journal, job list) stays consistent.
const OWN_VERBS: [&str; 9] = ["rename", "delete", "cut", "copy", "paste", "properties", "link", "pastelink", "refresh"];

/// Show `own` items followed by the Shell's menu for `paths` (or the folder background when
/// `paths` is empty and `folder` is given). `extended` adds Shift+right-click verbs.
pub fn shell_popup(hwnd: HWND, pt: POINT, paths: &[String], folder: Option<&str>, own: &[Entry], extended: bool) -> Choice {
    let cm = if !paths.is_empty() { context_menu_for(hwnd, paths) } else if let Some(f) = folder { background_menu_for(hwnd, f) } else { return Choice::None };
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return Choice::None };
        build(m, own);
        let cm = cm.ok();
        if let Some(cm) = &cm {
            if !own.is_empty() {
                let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
            }
            let mut flags = CMF_NORMAL | CMF_CANRENAME;
            if extended {
                flags |= CMF_EXTENDEDVERBS;
            }
            let n = GetMenuItemCount(Some(m)).max(0) as u32;
            let _ = cm.QueryContextMenu(m, n, SHELL_FIRST, SHELL_LAST, flags);
            ACTIVE.with(|a| *a.borrow_mut() = cm.cast::<IContextMenu2>().ok());
        }
        let _ = SetForegroundWindow(hwnd);
        let id = TrackPopupMenuEx(m, track_flags(), pt.x, pt.y, hwnd, None).0 as u32;
        ACTIVE.with(|a| *a.borrow_mut() = None);
        let choice = if id == 0 {
            Choice::None
        } else if id < SHELL_FIRST {
            Choice::Own(id)
        } else if let Some(cm) = &cm {
            let verb = verb_of(cm, id);
            if OWN_VERBS.contains(&verb.as_str()) {
                Choice::Verb(verb)
            } else {
                let dir = folder.map(wide);
                let info = CMINVOKECOMMANDINFOEX {
                    cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                    fMask: CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE,
                    hwnd,
                    lpVerb: PCSTR((id - SHELL_FIRST) as usize as *const u8),
                    lpVerbW: PCWSTR((id - SHELL_FIRST) as usize as *const u16),
                    lpDirectoryW: dir.as_ref().map(|d| PCWSTR(d.as_ptr())).unwrap_or(PCWSTR::null()),
                    nShow: SW_SHOWNORMAL.0,
                    ptInvoke: pt,
                    ..Default::default()
                };
                let _ = cm.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO);
                Choice::Invoked
            }
        } else {
            Choice::None
        };
        let _ = DestroyMenu(m);
        choice
    }
}

/// One entry of a menu read back from an HMENU, for drawing in Rivet's own menu.
#[derive(Clone, Default)]
pub struct Node {
    pub id: u32,
    pub text: String,
    pub enabled: bool,
    pub checked: bool,
    pub default: bool,
    pub separator: bool,
    pub icon: Option<crate::icons::Pixels>,
    pub children: Vec<Node>,
}

/// A Shell context menu kept alive while Rivet draws it; `choose` runs the picked command.
pub struct Prepared {
    cm: Option<IContextMenu>,
    hmenu: HMENU,
    folder: Option<String>,
}

impl Drop for Prepared {
    fn drop(&mut self) {
        ACTIVE.with(|a| *a.borrow_mut() = None);
        unsafe {
            let _ = DestroyMenu(self.hmenu);
        }
    }
}

fn clean_text(s: &str) -> String {
    // Drop mnemonic ampersands ("&&" is a literal "&").
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '&' {
            if it.peek() == Some(&'&') {
                out.push('&');
                it.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn read_menu(m: HMENU, depth: u32) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::new();
    let n = unsafe { GetMenuItemCount(Some(m)) }.max(0);
    for i in 0..n {
        let mut buf = [0u16; 260];
        let mut mi = MENUITEMINFOW {
            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING | MIIM_BITMAP,
            dwTypeData: windows::core::PWSTR(buf.as_mut_ptr()),
            cch: buf.len() as u32 - 1,
            ..Default::default()
        };
        if unsafe { GetMenuItemInfoW(m, i as u32, true, &mut mi) }.is_err() {
            continue;
        }
        if mi.fType.0 & MFT_SEPARATOR.0 != 0 {
            if out.last().map(|l| !l.separator).unwrap_or(false) {
                out.push(Node { separator: true, ..Default::default() });
            }
            continue;
        }
        let text = clean_text(&crate::from_wide(&buf[..(mi.cch as usize).min(buf.len())]));
        if text.is_empty() && mi.hSubMenu.is_invalid() {
            continue; // owner-drawn without text: nothing to show
        }
        let mut children = Vec::new();
        if !mi.hSubMenu.is_invalid() && depth < 4 {
            // Handlers fill submenus ("Open with", "Send to", "New") when they are about to open.
            let _ = forward(WM_INITMENUPOPUP, WPARAM(mi.hSubMenu.0 as usize), LPARAM(i as isize));
            children = read_menu(mi.hSubMenu, depth + 1);
            if children.is_empty() {
                continue;
            }
        }
        let bmp = mi.hbmpItem;
        let icon = if !bmp.is_invalid() && (bmp.0 as isize) > 11 { crate::icons::hbitmap_pixels(bmp) } else { None };
        out.push(Node {
            id: mi.wID,
            text,
            enabled: mi.fState.0 & (MFS_DISABLED.0 | MFS_GRAYED.0) == 0,
            checked: mi.fState.0 & MFS_CHECKED.0 != 0,
            default: mi.fState.0 & MFS_DEFAULT.0 != 0,
            separator: false,
            icon,
            children,
        });
    }
    while out.last().map(|l| l.separator).unwrap_or(false) {
        out.pop();
    }
    out
}

/// Build the merged menu (Rivet's `own` entries, then the Shell's) without showing it.
pub fn prepare(hwnd: HWND, paths: &[String], folder: Option<&str>, own: &[Entry], extended: bool) -> (Prepared, Vec<Node>) {
    let cm = if !paths.is_empty() { context_menu_for(hwnd, paths).ok() } else if let Some(f) = folder { background_menu_for(hwnd, f).ok() } else { None };
    unsafe {
        let m = CreatePopupMenu().unwrap_or_default();
        build(m, own);
        if let Some(cm) = &cm {
            if !own.is_empty() {
                let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
            }
            let mut flags = CMF_NORMAL | CMF_CANRENAME;
            if extended {
                flags |= CMF_EXTENDEDVERBS;
            }
            let n = GetMenuItemCount(Some(m)).max(0) as u32;
            let _ = cm.QueryContextMenu(m, n, SHELL_FIRST, SHELL_LAST, flags);
            ACTIVE.with(|a| *a.borrow_mut() = cm.cast::<IContextMenu2>().ok());
        }
        let nodes = read_menu(m, 0);
        (Prepared { cm, hmenu: m, folder: folder.map(|s| s.to_string()) }, nodes)
    }
}

/// Verbs whose Shell entries duplicate something Rivet already offers in its own menu.
const DUP_VERBS: [&str; 20] = [
    "rename", "delete", "cut", "copy", "paste", "properties", "link", "pastelink", "refresh", "open", "explore", "opennewwindow", "opennewprocess", "opennewtab", "copyaspath", "pintohome", "unpinfromhome", "pintostartscreen", "newfolder", "find",
];

fn strip_dups(cm: &IContextMenu, nodes: Vec<Node>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::new();
    for mut n in nodes {
        if n.separator {
            if out.last().map(|l| !l.separator).unwrap_or(false) {
                out.push(n);
            }
            continue;
        }
        if !n.children.is_empty() {
            n.children = strip_dups(cm, n.children);
            if n.children.iter().all(|c| c.separator) {
                continue;
            }
        } else if (SHELL_FIRST..=SHELL_LAST).contains(&n.id) && DUP_VERBS.contains(&verb_of(cm, n.id).as_str()) {
            continue;
        }
        out.push(n);
    }
    while out.last().map(|l| l.separator).unwrap_or(false) {
        out.pop();
    }
    if out.first().map(|l| l.separator).unwrap_or(false) {
        out.remove(0);
    }
    out
}

/// Only what installed handlers add (Open with, Send to, 7-Zip, Defender, ...), without the
/// entries Rivet already has. Rivet draws these under "More options".
pub fn shell_extras(hwnd: HWND, paths: &[String], folder: Option<&str>, extended: bool) -> (Prepared, Vec<Node>) {
    let (p, nodes) = prepare(hwnd, paths, folder, &[], extended);
    let nodes = match &p.cm {
        Some(cm) => strip_dups(cm, nodes),
        None => nodes,
    };
    (p, nodes)
}

/// Rivet's own entries as nodes (no Shell part).
pub fn own_nodes(own: &[Entry]) -> Vec<Node> {
    own.iter()
        .map(|e| match e {
            Entry::Item { id, text, enabled, checked } => Node { id: *id, text: clean_text(text), enabled: *enabled, checked: *checked, ..Default::default() },
            Entry::Sub { text, items } => Node { text: clean_text(text), enabled: true, children: own_nodes(items), ..Default::default() },
            Entry::Separator => Node { separator: true, ..Default::default() },
        })
        .collect()
}

impl Prepared {
    /// Run the chosen id (0 = dismissed).
    pub fn choose(&self, hwnd: HWND, id: u32, pt: POINT) -> Choice {
        if id == 0 {
            return Choice::None;
        }
        if id < SHELL_FIRST {
            return Choice::Own(id);
        }
        let Some(cm) = &self.cm else { return Choice::None };
        let verb = verb_of(cm, id);
        if OWN_VERBS.contains(&verb.as_str()) {
            return Choice::Verb(verb);
        }
        let dir = self.folder.as_deref().map(wide);
        let info = CMINVOKECOMMANDINFOEX {
            cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE,
            hwnd,
            lpVerb: PCSTR((id - SHELL_FIRST) as usize as *const u8),
            lpVerbW: PCWSTR((id - SHELL_FIRST) as usize as *const u16),
            lpDirectoryW: dir.as_ref().map(|d| PCWSTR(d.as_ptr())).unwrap_or(PCWSTR::null()),
            nShow: SW_SHOWNORMAL.0,
            ptInvoke: pt,
            ..Default::default()
        };
        unsafe {
            let _ = cm.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO);
        }
        Choice::Invoked
    }
}

/// Invoke a canonical Shell verb on items without showing a menu ("undelete", "eject", "openas", ...).
pub fn invoke_verb(hwnd: HWND, paths: &[String], verb: &str) -> windows::core::Result<()> {
    let cm = context_menu_for(hwnd, paths)?;
    unsafe {
        let m = CreatePopupMenu()?;
        let _ = cm.QueryContextMenu(m, 0, SHELL_FIRST, SHELL_LAST, CMF_NORMAL | CMF_EXTENDEDVERBS);
        let a = std::ffi::CString::new(verb).unwrap_or_default();
        let w = wide(verb);
        let info = CMINVOKECOMMANDINFOEX {
            cbSize: std::mem::size_of::<CMINVOKECOMMANDINFOEX>() as u32,
            fMask: CMIC_MASK_UNICODE,
            hwnd,
            lpVerb: PCSTR(a.as_ptr() as *const u8),
            lpVerbW: PCWSTR(w.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let r = cm.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO);
        let _ = DestroyMenu(m);
        r
    }
}
