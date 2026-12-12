//! Optional (Settings ▸ Windows): apps that run `explorer.exe /select,<file>` themselves bypass
//! the default file manager, so File Explorer opens. While Rivet runs and is the default, it
//! watches Windows' list of folder windows; a new File Explorer window that opens with an item
//! already selected (what /select does) is closed and the item is shown in Rivet instead.
//! Windows the user opens in File Explorer (Home, Ctrl+N, a folder in a new window) open with
//! nothing selected and are left alone, as is Rivet's own "Show in File Explorer".

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;

use crate::worker::{post, Msg};

static ON: AtomicBool = AtomicBool::new(false);
/// File Explorer windows already looked at (never moved later).
static KNOWN: Mutex<Option<HashSet<isize>>> = Mutex::new(None);
static CHECKING: AtomicBool = AtomicBool::new(false);

thread_local! {
    static SUB: std::cell::RefCell<Option<(IConnectionPoint, u32)>> = const { std::cell::RefCell::new(None) };
}

/// Turn the watch on or off (the setting). One Rivet process watches at a time.
pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
    if !on || SUB.with(|s| s.borrow().is_some()) {
        return;
    }
    unsafe {
        // Several Rivet windows are separate processes: only the first one watches.
        static OWNER: AtomicBool = AtomicBool::new(false);
        if !OWNER.load(Ordering::Relaxed) {
            let m = windows::Win32::System::Threading::CreateMutexW(None, true, w!("Local\\RivetExplorerWatch"));
            if m.is_err() || GetLastError() == ERROR_ALREADY_EXISTS {
                return;
            }
            OWNER.store(true, Ordering::Relaxed);
        }
        *KNOWN.lock().unwrap() = Some(explorer_windows().into_iter().map(|(h, _)| h).collect());
        let Ok(list) = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL) else { return };
        let Ok(cpc) = list.cast::<IConnectionPointContainer>() else { return };
        let Ok(cp) = cpc.FindConnectionPoint(&DShellWindowsEvents::IID) else { return };
        let sink: IDispatch = Sink.into();
        if let Ok(cookie) = cp.Advise(&sink) {
            SUB.with(|s| *s.borrow_mut() = Some((cp, cookie)));
        }
    }
}

pub fn stop() {
    SUB.with(|s| {
        if let Some((cp, cookie)) = s.borrow_mut().take() {
            unsafe {
                let _ = cp.Unadvise(cookie);
            }
        }
    });
}

/// File Explorer's windows in the list: (window, its IWebBrowser2).
fn explorer_windows() -> Vec<(isize, IWebBrowser2)> {
    let mut out = Vec::new();
    unsafe {
        let Ok(list) = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL) else { return out };
        for i in 0..list.Count().unwrap_or(0) {
            let Ok(d) = list.Item(&VARIANT::from(i)) else { continue };
            let Ok(b) = d.cast::<IWebBrowser2>() else { continue };
            let Ok(h) = b.HWND() else { continue };
            let mut cls = [0u16; 32];
            let n = GetClassNameW(HWND(h.0 as *mut _), &mut cls) as usize;
            if String::from_utf16_lossy(&cls[..n]) == "CabinetWClass" {
                out.push((h.0, b));
            }
        }
    }
    out
}

/// When the current check ends (ms since the watch began); each new window pushes it out.
static UNTIL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn now_ms() -> u64 {
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// A new window registered: give it a moment to load and select its item, then decide.
fn check_new_windows() {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    UNTIL.store(now_ms() + 2500, Ordering::Release);
    if CHECKING.swap(true, Ordering::AcqRel) {
        return; // the running check sees this window too
    }
    crate::worker::spawn("rivet-explorer-watch", || {
        rivet_win::com_init_sta();
        while now_ms() < UNTIL.load(Ordering::Acquire) {
            std::thread::sleep(std::time::Duration::from_millis(150));
            if !rivet_win::system::is_default_file_manager() || rivet_win::shell::revealed_recently() {
                break;
            }
            for (h, b) in explorer_windows() {
                if KNOWN.lock().unwrap().as_ref().is_some_and(|k| k.contains(&h)) {
                    continue;
                }
                // Let the window finish opening: closing one mid-way makes File Explorer
                // open a broken replacement.
                if unsafe { b.Busy() }.map(|v| v.as_bool()).unwrap_or(true) {
                    continue;
                }
                if let Some((folder, item)) = selection(&b) {
                    if let Some(k) = KNOWN.lock().unwrap().as_mut() {
                        k.insert(h);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(HWND(h as *mut _)), windows::Win32::UI::WindowsAndMessaging::WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    post(Msg::ShellOpen { folder, select: Some(item) });
                }
            }
        }
        // Whatever is still open was opened on purpose: leave it in File Explorer.
        let all: Vec<isize> = explorer_windows().into_iter().map(|(h, _)| h).collect();
        if let Some(k) = KNOWN.lock().unwrap().as_mut() {
            k.extend(all);
        }
        CHECKING.store(false, Ordering::Release);
    });
}

/// The folder a File Explorer window shows and its first selected item, if any.
fn selection(b: &IWebBrowser2) -> Option<(String, String)> {
    unsafe {
        let view = b.Document().ok()?.cast::<IShellFolderViewDual>().ok()?;
        let items = view.SelectedItems().ok()?;
        if items.Count().ok()? < 1 {
            return None;
        }
        let item = items.Item(&VARIANT::from(0i32)).ok()?.Path().ok()?.to_string();
        let folder = view.Folder().ok()?.cast::<Folder2>().ok()?.Self_().ok()?.Path().ok()?.to_string();
        (!item.is_empty() && !folder.is_empty()).then_some((folder, item))
    }
}

#[implement(IDispatch)]
struct Sink;

impl IDispatch_Impl for Sink_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        Err(E_NOTIMPL.into())
    }
    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> {
        Err(DISP_E_UNKNOWNNAME.into())
    }
    fn Invoke(&self, id: i32, _: *const GUID, _: u32, _: DISPATCH_FLAGS, _: *const DISPPARAMS, _: *mut VARIANT, _: *mut EXCEPINFO, _: *mut u32) -> Result<()> {
        // 200: WindowRegistered.
        if id == 200 {
            check_new_windows();
        }
        Ok(())
    }
}
