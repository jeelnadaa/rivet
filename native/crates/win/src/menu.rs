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
