//! Hosts Windows preview handlers (IPreviewHandler): PDF, Word, Excel, PowerPoint, Outlook
//! messages, fonts, video and anything else that registers one, the same components Explorer's
//! preview pane uses. Handlers draw into a child window placed over the area the app reserves.
//!
//! The host lives outside `App` and is driven from the window procedure after painting, because
//! loading a handler makes cross-process COM calls that pump messages.

use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::{Interface, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, STGM_READ, STGM_SHARE_DENY_NONE};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithFile, IInitializeWithStream};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The shell extension id preview handlers register under.
const PREVIEW_HANDLER: &str = "{8895b1c6-b41f-4c1c-a562-0d564250836f}";

struct Host {
    hwnd: HWND,
    handler: Option<IPreviewHandler>,
    path: String,
    rect: RECT,
    failed: Option<String>,
}

thread_local! {
    static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    static CLSIDS: RefCell<HashMap<String, Option<GUID>>> = RefCell::new(HashMap::new());
}

fn ext_of(path: &str) -> String {
    let leaf = rivet_core::names::leaf(path);
    match leaf.rfind('.') {
        Some(i) if i > 0 => leaf[i..].to_lowercase(),
        _ => String::new(),
    }
}

/// The preview handler registered for a file's type, if any (cached per extension).
pub fn handler_for(path: &str) -> Option<GUID> {
    let ext = ext_of(path);
    if ext.is_empty() {
        return None;
    }
    CLSIDS.with(|c| {
        if let Some(v) = c.borrow().get(&ext) {
            return *v;
        }
        let v = unsafe {
            let mut buf = [0u16; 64];
            let mut n = buf.len() as u32;
            let hr = AssocQueryStringW(ASSOCF_INIT_DEFAULTTOSTAR, ASSOCSTR_SHELLEXTENSION, &HSTRING::from(ext.as_str()), &HSTRING::from(PREVIEW_HANDLER), Some(PWSTR(buf.as_mut_ptr())), &mut n);
            if hr.is_ok() {
                let s = String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)]);
                windows::Win32::System::Com::CLSIDFromString(&HSTRING::from(s)).ok()
            } else {
                None
            }
        };
        c.borrow_mut().insert(ext, v);
        v
    })
}

pub fn has_handler(path: &str) -> bool {
    handler_for(path).is_some()
}

extern "system" fn host_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn create_host(parent: HWND) -> HWND {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let class = windows::core::w!("RivetPreviewHost");
        let wc = WNDCLASSW { lpfnWndProc: Some(host_proc), hInstance: hinst.into(), lpszClassName: class, ..Default::default() };
        RegisterClassW(&wc);
        CreateWindowExW(WINDOW_EX_STYLE(0), class, PCWSTR::null(), WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, 0, 0, Some(parent), None, Some(hinst.into()), None).unwrap_or_default()
    }
}

fn load(host: HWND, path: &str, rc: &RECT, dark: (u32, u32)) -> windows::core::Result<IPreviewHandler> {
    let clsid = handler_for(path).ok_or_else(windows::core::Error::empty)?;
    unsafe {
        // Out of process first (prevhost.exe isolates a crashing handler), then in process.
        let h: IPreviewHandler = CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER).or_else(|_| CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER))?;
        let wpath = HSTRING::from(path);
        let mut ok = false;
        if let Ok(i) = h.cast::<IInitializeWithStream>() {
            if let Ok(st) = SHCreateStreamOnFileEx(&wpath, (STGM_READ | STGM_SHARE_DENY_NONE).0, 0, false, None) {
                ok = i.Initialize(&st, STGM_READ.0).is_ok();
            }
        }
        if !ok {
            if let Ok(i) = h.cast::<IInitializeWithItem>() {
                if let Ok(item) = rivet_win::shell::item_for(path) {
                    ok = i.Initialize(&item, STGM_READ.0).is_ok();
                }
            }
        }
        if !ok {
            if let Ok(i) = h.cast::<IInitializeWithFile>() {
                ok = i.Initialize(&wpath, STGM_READ.0).is_ok();
            }
        }
        if !ok {
            return Err(windows::core::Error::empty());
        }
        if let Ok(v) = h.cast::<IPreviewHandlerVisuals>() {
            let _ = v.SetBackgroundColor(COLORREF(dark.0));
            let _ = v.SetTextColor(COLORREF(dark.1));
        }
        h.SetWindow(host, rc)?;
        h.DoPreview()?;
        Ok(h)
    }
}

fn unload(h: &mut Host) {
    if let Some(p) = h.handler.take() {
        unsafe {
            let _ = p.Unload();
        }
    }
    h.path.clear();
    h.failed = None;
}

/// Show `path` in the window-pixel rectangle `rc` (client coordinates of `parent`), or hide the
/// host when `target` is None. `colors` are COLORREF background and text for handlers that theme.
/// Returns an error message when the handler failed, so the caller can say so.
pub fn sync(parent: HWND, target: Option<(String, RECT)>, colors: (u32, u32)) -> Option<String> {
    HOST.with(|cell| {
        // Loading pumps messages, so a paint can arrive mid-load: skip until it finishes.
        let Ok(mut cell) = cell.try_borrow_mut() else { return None };
        let h = cell.get_or_insert_with(|| Host { hwnd: create_host(parent), handler: None, path: String::new(), rect: RECT::default(), failed: None });
        match target {
            None => {
                if h.handler.is_some() || !h.path.is_empty() {
                    unload(h);
                }
                unsafe {
                    let _ = ShowWindow(h.hwnd, SW_HIDE);
                }
                None
            }
            Some((path, rc)) => {
                let w = rc.right - rc.left;
                let hh = rc.bottom - rc.top;
                if rc != h.rect {
                    h.rect = rc;
                    unsafe {
                        let _ = SetWindowPos(h.hwnd, None, rc.left, rc.top, w.max(1), hh.max(1), SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                    if let Some(p) = &h.handler {
                        let inner = RECT { left: 0, top: 0, right: w, bottom: hh };
                        unsafe {
                            let _ = p.SetRect(&inner);
                        }
                    }
                }
                if path != h.path {
                    unload(h);
                    h.path = path.clone();
                    unsafe {
                        let _ = ShowWindow(h.hwnd, SW_SHOWNOACTIVATE);
                    }
                    let inner = RECT { left: 0, top: 0, right: w, bottom: hh };
                    match load(h.hwnd, &path, &inner, colors) {
                        Ok(p) => h.handler = Some(p),
                        Err(e) => {
                            unsafe {
                                let _ = ShowWindow(h.hwnd, SW_HIDE);
                            }
                            h.failed = Some(if e.code().is_ok() { "No preview available.".into() } else { e.message() });
                        }
                    }
                }
                h.failed.clone()
            }
        }
    })
}

/// Release the handler before the window goes away.
pub fn shutdown() {
    HOST.with(|cell| {
        if let Some(h) = cell.try_borrow_mut().ok().as_mut().and_then(|c| c.as_mut()) {
            unload(h);
        }
    });
}
