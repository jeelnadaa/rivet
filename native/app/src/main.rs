//! Rivet: a fast native file manager for Windows. Win32 window, Direct2D drawing.
#![windows_subsystem = "windows"]

mod app;
mod edits;
mod gfx;
mod input;
mod menus;
mod dialog;
mod organize;
mod paint;
mod settings_page;
mod popup;
mod terminal;
mod extras;
mod properties;
mod preview;
mod theme;
mod tools;
mod uia;
mod updater;
mod explorer;
mod download;
mod openwith;
mod shellmenu;
mod scrollbars;
mod navgroups;
mod opswin;
mod shellwin;
mod explorer_watch;
mod view;
mod worker;

use app::{App, Edits, Hit, Modal};
use input::Button;
use std::cell::{Cell, RefCell};
use std::sync::mpsc::Receiver;
use windows::core::{w, PCSTR, PCWSTR};
use windows::core::BOOL;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static RX: RefCell<Option<Receiver<worker::Msg>>> = const { RefCell::new(None) };
    static MODAL_POSTED: Cell<bool> = const { Cell::new(false) };
    static NC_PRESSED: Cell<u32> = const { Cell::new(0) };
    static SAVED_PLACEMENT: Cell<Option<WINDOWPLACEMENT>> = const { Cell::new(None) };
    static TRACKING: Cell<bool> = const { Cell::new(false) };
}

const TIMER_TICK: usize = 1;
/// One-shot frame timer while something animates.
const TIMER_ANIM: usize = 2;

/// Run `f` against the app if it isn't already borrowed (re-entrant messages are ignored).
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| match a.try_borrow_mut() {
        Ok(mut g) => g.as_mut().map(f),
        Err(_) => None,
    })
}

fn scale(hwnd: HWND) -> f32 {
    unsafe { GetDpiForWindow(hwnd) as f32 / 96.0 }
}

fn lp_xy(lp: LPARAM) -> (i32, i32) {
    ((lp.0 & 0xFFFF) as i16 as i32, ((lp.0 >> 16) & 0xFFFF) as i16 as i32)
}

fn key_state(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(vk.0 as i32) < 0 }
}

pub fn is_maximized(hwnd: HWND) -> bool {
    unsafe { IsZoomed(hwnd).as_bool() }
}

type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
type AllowDarkModeForWindow = unsafe extern "system" fn(HWND, BOOL) -> BOOL;
type FlushMenuThemes = unsafe extern "system" fn();

/// Dark title-bar colours, dark context menus and dark scrollbars on edits (uxtheme ordinals
/// 133/135/136 are what Explorer itself uses; missing ordinals are skipped).
pub fn apply_window_theme(hwnd: HWND, dark: bool) {
    unsafe {
        let v: BOOL = dark.into();
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &v as *const _ as _, 4);
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as _, 4);
        if let Ok(ux) = LoadLibraryW(w!("uxtheme.dll")) {
            if let Some(f) = GetProcAddress(ux, PCSTR(135 as *const u8)) {
                let f: SetPreferredAppMode = std::mem::transmute(f);
                f(if dark { 2 } else { 3 });
            }
            if let Some(f) = GetProcAddress(ux, PCSTR(133 as *const u8)) {
                let f: AllowDarkModeForWindow = std::mem::transmute(f);
                let _ = f(hwnd, dark.into());
            }
            if let Some(f) = GetProcAddress(ux, PCSTR(136 as *const u8)) {
                let f: FlushMenuThemes = std::mem::transmute(f);
                f();
            }
        }
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE);
    }
}

pub fn set_fullscreen(hwnd: HWND, on: bool) {
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if on {
            let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            let _ = GetWindowPlacement(hwnd, &mut wp);
            SAVED_PLACEMENT.with(|s| s.set(Some(wp)));
            let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(mon, &mut mi);
            SetWindowLongW(hwnd, GWL_STYLE, (style & !WS_OVERLAPPEDWINDOW.0) as i32);
            let r = mi.rcMonitor;
            let _ = SetWindowPos(hwnd, Some(HWND_TOP), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
        } else {
            SetWindowLongW(hwnd, GWL_STYLE, (style | WS_OVERLAPPEDWINDOW.0) as i32);
            if let Some(wp) = SAVED_PLACEMENT.with(|s| s.take()) {
                let _ = SetWindowPlacement(hwnd, &wp);
            }
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
        }
    }
}

/// Run queued modal UI (menus, drag, dialogs) outside the App borrow.
fn run_modals(hwnd: HWND) {
    MODAL_POSTED.with(|m| m.set(false));
    loop {
        let Some(m) = with_app(|a| if a.modals.is_empty() { None } else { Some(a.modals.remove(0)) }).flatten() else { break };
        match m {
            Modal::Menu { pt, entries, then } => {
                let nodes = rivet_win::menu::own_nodes(&entries);
                with_app(|a| a.open_popup(pt, nodes, popup::Then::Own(then)));
            }
            Modal::ShellMenu { pt, paths, folder, own, extended, then } => {
                // Rivet's part shows at once; what installed handlers add is read from the
                // Shell right after the first frame and drawn under "More options".
                let mut nodes = rivet_win::menu::own_nodes(&own);
                if !nodes.is_empty() {
                    nodes.push(rivet_win::menu::Node { separator: true, ..Default::default() });
                }
                nodes.push(popup::more_node());
                // The Shell part is built on its own thread; the window keeps drawing meanwhile.
                with_app(|a| {
                    a.open_popup(pt, nodes, popup::Then::Shell(None, then));
                    if let Some(opened) = a.popup.as_ref().map(|p| p.opened) {
                        let token = a.next_token;
                        a.next_token += 1;
                        a.shell_menu = Some((token, opened));
                        shellmenu::build(token, hwnd, paths, folder, extended);
                    }
                });
            }
            Modal::Drag { paths } => {
                let _ = rivet_win::dnd::drag_files(&paths);
                with_app(|a| {
                    a.drop_hover = None;
                    if !App::is_fs_path(&a.cur_path()) {
                        a.refresh();
                    }
                });
            }
            Modal::Confirm { title, main, content, danger, then } => {
                // Rivet's own dialog: the headline is the question, the button says what happens.
                with_app(|a| a.confirm(main, content, &title, danger, then));
            }
            Modal::Run(f) => f(hwnd),
        }
        with_app(|a| a.invalidate());
    }
}

fn after(hwnd: HWND) {
    let pending = with_app(|a| !a.modals.is_empty()).unwrap_or(false);
    if pending && !MODAL_POSTED.with(|m| m.replace(true)) {
        unsafe {
            let _ = PostMessageW(Some(hwnd), worker::WM_APP_MODAL, WPARAM(0), LPARAM(0));
        }
    }
}

struct DropHost {
    hwnd: HWND,
}

impl rivet_win::dnd::DropHost for DropHost {
    fn folder_at(&self, x: i32, y: i32) -> Option<String> {
        let s = scale(self.hwnd);
        with_app(|a| a.drop_folder_at(gfx::unmirror_x(x as f32 / s), y as f32 / s)).flatten()
    }
    fn hover(&self, folder: Option<&str>, x: i32, y: i32) {
        let s = scale(self.hwnd);
        with_app(|a| {
            a.mouse = (gfx::unmirror_x(x as f32 / s), y as f32 / s);
            let f = folder.map(|f| f.to_string());
            if a.drop_hover != f {
                a.drop_hover = f;
                a.invalidate();
            }
            a.spring_hover(folder.is_some());
        });
    }
    fn drop_files(&self, folder: &str, paths: Vec<String>, effect: windows::Win32::System::Ole::DROPEFFECT, ask: bool) -> bool {
        with_app(|a| a.drop_transfer(folder.to_string(), paths, effect.0, ask)).unwrap_or(false)
    }
    fn dropped(&self, _folder: &str) {
        with_app(|a| {
            a.drop_hover = None;
            a.spring = None;
            if !App::is_fs_path(&a.cur_path()) {
                a.refresh();
            }
            a.invalidate();
        });
    }
}

fn paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        BeginPaint(hwnd, &mut ps);
        let _ = EndPaint(hwnd, &ps);
    }
    with_app(|a| {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let (pw, ph) = ((rc.right - rc.left).max(1) as u32, (rc.bottom - rc.top).max(1) as u32);
        if a.gfx.ensure_target(pw, ph).is_err() {
            return;
        }
        let s = a.gfx.dpi / 96.0;
        a.w = pw as f32 / s;
        a.h = ph as f32 / s;
        a.gfx.begin();
        a.paint();
        if !a.gfx.end() {
            a.invalidate();
        }
        if a.animating {
            unsafe {
                SetTimer(Some(hwnd), TIMER_ANIM, 15, None);
            }
        }
    });
    sync_preview(hwnd);
}

/// Place (or hide) the Windows preview handler where the last paint reserved room for it.
/// Runs outside the App borrow: loading a handler pumps messages.
fn sync_preview(hwnd: HWND) {
    let Some((target, colors)) = with_app(|a| {
        let s = a.gfx.dpi / 96.0;
        let target = a.handler_target.clone().map(|(path, r)| {
            let r = gfx::mirror_rect(r);
            (path, RECT { left: (r.x * s) as i32, top: (r.y * s) as i32, right: ((r.x + r.w) * s) as i32, bottom: ((r.y + r.h) * s) as i32 })
        });
        let cref = |c: theme::Rgba| ((c.2 * 255.0) as u32) << 16 | ((c.1 * 255.0) as u32) << 8 | (c.0 * 255.0) as u32;
        (target, (cref(a.pal.panel), cref(a.pal.text)))
    }) else {
        return;
    };
    let path = target.as_ref().map(|t| t.0.clone());
    let err = preview::sync(hwnd, target, colors);
    with_app(|a| {
        let new = path.zip(err);
        if a.handler_error != new && new.is_some() {
            a.handler_error = new;
            a.invalidate();
        }
    });
}

fn nc_hit(hwnd: HWND, lp: LPARAM) -> Option<LRESULT> {
    let (sx, sy) = lp_xy(lp);
    let mut p = POINT { x: sx, y: sy };
    unsafe {
        let _ = ScreenToClient(hwnd, &mut p);
    }
    let s = scale(hwnd);
    let maxed = is_maximized(hwnd);
    let full = with_app(|a| a.fullscreen).unwrap_or(false);
    if !maxed && !full && p.y < (5.0 * s) as i32 && p.y >= 0 {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let corner = (16.0 * s) as i32;
        return Some(LRESULT(if p.x < corner { HTTOPLEFT } else if p.x > rc.right - corner { HTTOPRIGHT } else { HTTOP } as isize));
    }
    let hit = with_app(|a| a.caption_hit(gfx::unmirror_x(p.x as f32 / s), p.y as f32 / s)).flatten();
    match hit {
        Some(Hit::Caption) => Some(LRESULT(HTCAPTION as isize)),
        Some(Hit::Max) => Some(LRESULT(HTMAXBUTTON as isize)),
        Some(Hit::Min) => Some(LRESULT(HTMINBUTTON as isize)),
        Some(Hit::Close) => Some(LRESULT(HTCLOSE as isize)),
        _ => None,
    }
}

fn set_caption_hover(hwnd: HWND, ht: u32) {
    let h = match ht {
        HTMINBUTTON => Some(Hit::Min),
        HTMAXBUTTON => Some(Hit::Max),
        HTCLOSE => Some(Hit::Close),
        _ => None,
    };
    with_app(|a| {
        if a.caption_hover != h {
            a.caption_hover = h;
            a.hover = None;
            a.invalidate();
        }
    });
    if ht != 0 && !TRACKING.with(|t| t.replace(true)) {
        let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: hwnd, dwHoverTime: 0 };
        unsafe {
            let _ = TrackMouseEvent(&mut tme);
        }
    }
}

fn track_client(hwnd: HWND) {
    if !TRACKING.with(|t| t.replace(true)) {
        let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
        unsafe {
            let _ = TrackMouseEvent(&mut tme);
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(r) = rivet_win::menu::forward(msg, wp, lp) {
        return r;
    }
    let r = handle(hwnd, msg, wp, lp);
    after(hwnd);
    if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_SETFOCUS | WM_CHAR)
        || msg == worker::WM_APP_TESTKEY
        || msg == worker::WM_APP_WAKE
        || msg == worker::WM_APP_EDITKEY
        || msg == uia::WM_APP_UIA
    {
        uia::after_input(hwnd);
    }
    match r {
        Some(r) => r,
        None => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let s = scale(hwnd);
    let ctrl = || key_state(VK_CONTROL);
    let shift = || key_state(VK_SHIFT);
    let client = |lp: LPARAM| {
        let (x, y) = lp_xy(lp);
        (gfx::unmirror_x(x as f32 / s), y as f32 / s)
    };
    match msg {
        WM_NCCALCSIZE if wp.0 != 0 => unsafe {
            let params = lp.0 as *mut NCCALCSIZE_PARAMS;
            let top = (*params).rgrc[0].top;
            let r = DefWindowProcW(hwnd, msg, wp, lp);
            (*params).rgrc[0].top = top;
            if is_maximized(hwnd) && !with_app(|a| a.fullscreen).unwrap_or(false) {
                let dpi = GetDpiForWindow(hwnd);
                (*params).rgrc[0].top += GetSystemMetricsForDpi(SM_CYFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            }
            Some(r)
        },
        WM_NCHITTEST => {
            let r = unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
            if r.0 as u32 != HTCLIENT {
                return Some(r);
            }
            Some(nc_hit(hwnd, lp).unwrap_or(LRESULT(HTCLIENT as isize)))
        }
        WM_NCMOUSEMOVE => {
            set_caption_hover(hwnd, wp.0 as u32);
            None
        }
        WM_NCMOUSELEAVE => {
            TRACKING.with(|t| t.set(false));
            set_caption_hover(hwnd, 0);
            None
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if matches!(wp.0 as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) => {
            NC_PRESSED.with(|p| p.set(wp.0 as u32));
            Some(LRESULT(0))
        }
        WM_NCLBUTTONUP if matches!(wp.0 as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) => {
            let pressed = NC_PRESSED.with(|p| p.replace(0));
            if pressed == wp.0 as u32 {
                unsafe {
                    match pressed {
                        HTMINBUTTON => {
                            let _ = ShowWindow(hwnd, SW_MINIMIZE);
                        }
                        HTMAXBUTTON => {
                            let _ = ShowWindow(hwnd, if is_maximized(hwnd) { SW_RESTORE } else { SW_MAXIMIZE });
                        }
                        _ => {
                            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                        }
                    }
                }
            }
            Some(LRESULT(0))
        }
        WM_NCRBUTTONUP if wp.0 as u32 == HTCAPTION => None,
        WM_PAINT => {
            paint(hwnd);
            Some(LRESULT(0))
        }
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_SIZE => {
            let (w, h) = ((lp.0 & 0xFFFF) as u32, ((lp.0 >> 16) & 0xFFFF) as u32);
            with_app(|a| {
                a.gfx.resize(w, h);
                a.w = w as f32 / s;
                a.h = h as f32 / s;
                for v in a.views.values_mut() {
                    v.dirty = true;
                }
                a.invalidate();
            });
            Some(LRESULT(0))
        }
        WM_GETMINMAXINFO => unsafe {
            let mmi = lp.0 as *mut MINMAXINFO;
            (*mmi).ptMinTrackSize = POINT { x: (520.0 * s) as i32, y: (380.0 * s) as i32 };
            Some(LRESULT(0))
        },
        WM_DPICHANGED => {
            let dpi = (wp.0 & 0xFFFF) as f32;
            let r = unsafe { &*(lp.0 as *const RECT) };
            with_app(|a| {
                a.gfx.set_dpi(dpi);
                edits::set_font(dpi, &a.gfx.edit_family());
                for h in [a.edits.address, a.edits.search, a.edits.rename, a.edits.field] {
                    edits::apply_font(h);
                }
                for v in a.views.values_mut() {
                    v.dirty = true;
                }
                a.bitmaps.clear();
            });
            unsafe {
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            Some(LRESULT(0))
        }
        WM_MOUSEMOVE => {
            track_client(hwnd);
            let (x, y) = client(lp);
            with_app(|a| a.mouse_move(x, y));
            Some(LRESULT(0))
        }
        WM_MOUSELEAVE => {
            TRACKING.with(|t| t.set(false));
            with_app(|a| {
                a.hover = None;
                a.invalidate();
            });
            Some(LRESULT(0))
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            unsafe {
                SetCapture(hwnd);
                if GetFocus() != hwnd && !with_app(|a| a.editing.is_some()).unwrap_or(false) {
                    let _ = SetFocus(Some(hwnd));
                }
            }
            let (x, y) = client(lp);
            let (c, sh) = (ctrl(), shift());
            // Promoted touch input carries the MI_WP_SIGNATURE with the touch bit.
            let extra = unsafe { GetMessageExtraInfo().0 as u32 };
            input::TOUCH.store(extra & 0xFFFF_FF80 == 0xFF51_5780, std::sync::atomic::Ordering::Relaxed);
            with_app(|a| a.mouse_down(x, y, Button::Left, c, sh, msg == WM_LBUTTONDBLCLK));
            Some(LRESULT(0))
        }
        WM_LBUTTONUP => {
            unsafe {
                let _ = ReleaseCapture();
            }
            let (x, y) = client(lp);
            with_app(|a| a.mouse_up(x, y));
            Some(LRESULT(0))
        }
        WM_RBUTTONDOWN => {
            unsafe {
                let _ = SetFocus(Some(hwnd));
            }
            let (x, y) = client(lp);
            let (c, sh) = (ctrl(), shift());
            with_app(|a| a.mouse_down(x, y, Button::Right, c, sh, false));
            Some(LRESULT(0))
        }
        WM_RBUTTONUP => {
            let (x, y) = client(lp);
            let sh = shift();
            with_app(|a| a.right_up(x, y, sh));
            Some(LRESULT(0))
        }
        WM_MBUTTONDOWN => {
            let (x, y) = client(lp);
            with_app(|a| a.mouse_down(x, y, Button::Middle, false, false, false));
            Some(LRESULT(0))
        }
        WM_XBUTTONUP => {
            let back = ((wp.0 >> 16) & 0xFFFF) as u16 == XBUTTON1;
            with_app(|a| a.go_history(back));
            Some(LRESULT(1))
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let (sx, sy) = lp_xy(lp);
            let mut p = POINT { x: sx, y: sy };
            unsafe {
                let _ = ScreenToClient(hwnd, &mut p);
            }
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as f32;
            let keys = (wp.0 & 0xFFFF) as u32;
            let (c, sh) = (keys & 0x0008 != 0, keys & 0x0004 != 0);
            with_app(|a| a.wheel(gfx::unmirror_x(p.x as f32 / s), p.y as f32 / s, delta, c, sh, msg == WM_MOUSEHWHEEL));
            Some(LRESULT(0))
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let k = wp.0 as u16;
            let alt = msg == WM_SYSKEYDOWN || key_state(VK_MENU);
            // Alt+F4 and Alt+Space stay with Windows.
            if alt && (k == VK_F4.0 || k == VK_SPACE.0) {
                return None;
            }
            let handled = with_app(|a| a.key_down(k, ctrl(), shift(), alt)).unwrap_or(false);
            if handled {
                Some(LRESULT(0))
            } else {
                None
            }
        }
        WM_SYSCHAR => {
            // Suppress the beep for Alt shortcuts we handled.
            Some(LRESULT(0)).filter(|_| (wp.0 as u32) != ' ' as u32)
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wp.0 as u32) {
                if !ctrl() {
                    with_app(|a| a.char_typed(c));
                }
            }
            Some(LRESULT(0))
        }
        WM_COMMAND => {
            let code = ((wp.0 >> 16) & 0xFFFF) as u32;
            let id = wp.0 & 0xFFFF;
            if code == EN_CHANGE {
                with_app(|a| a.edit_changed(id));
            }
            Some(LRESULT(0))
        }
        WM_CTLCOLOREDIT => Some(edits::ctl_color(HDC(wp.0 as *mut _))),
        WM_SETFOCUS => {
            with_app(|a| a.invalidate());
            Some(LRESULT(0))
        }
        WM_ACTIVATE => {
            with_app(|a| a.invalidate());
            None
        }
        WM_TIMER if wp.0 == TIMER_ANIM => {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_ANIM);
            }
            with_app(|a| a.invalidate());
            Some(LRESULT(0))
        }
        WM_TIMER if wp.0 == TIMER_TICK => {
            with_app(|a| a.tick());
            Some(LRESULT(0))
        }
        WM_SETTINGCHANGE => {
            with_app(|a| {
                if a.settings.theme == rivet_core::settings::Theme::System {
                    a.apply_theme();
                }
            });
            None
        }
        WM_DEVICECHANGE => {
            with_app(|a| a.refresh_drives_later());
            None
        }
        WM_CLOSE => {
            with_app(|a| {
                a.closing = true;
                let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                unsafe {
                    let _ = GetWindowPlacement(hwnd, &mut wp);
                }
                let r = wp.rcNormalPosition;
                a.settings.window = rivet_core::settings::WindowPlacement { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top, maximized: is_maximized(hwnd) };
                a.on_close();
            });
            unsafe {
                rivet_win::dnd::revoke(hwnd);
                shellwin::revoke();
                explorer_watch::stop();
                let _ = DestroyWindow(hwnd);
            }
            Some(LRESULT(0))
        }
        WM_GETOBJECT => uia::get_object(hwnd, wp, lp),
        WM_DESTROY => {
            preview::shutdown();
            uia::shutdown(hwnd);
            unsafe { PostQuitMessage(0) };
            Some(LRESULT(0))
        }
        _ if msg == worker::WM_APP_WAKE => {
            let msgs: Vec<worker::Msg> = RX.with(|r| r.borrow().as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default());
            if !msgs.is_empty() {
                // If the app is busy (re-entrant), put the messages back by re-posting them.
                let mut rest = Some(msgs);
                with_app(|a| {
                    for m in rest.take().unwrap() {
                        a.on_msg(m);
                    }
                });
                if let Some(ms) = rest {
                    for m in ms {
                        worker::post(m);
                    }
                }
            }
            Some(LRESULT(0))
        }
        _ if msg == worker::WM_APP_WATCH => {
            with_app(|a| a.on_watch(wp.0 as u64));
            Some(LRESULT(0))
        }
        _ if msg == worker::WM_APP_EDITKEY => {
            with_app(|a| a.edit_key(wp.0, lp.0));
            Some(LRESULT(0))
        }
        // Test hook: a key chord posted straight to this window (wParam = VK, lParam bits:
        // 1 Ctrl, 2 Shift, 4 Alt). Lets automated UI tests drive Rivet without global input.
        _ if msg == worker::WM_APP_TESTKEY => {
            let m = lp.0 as u32;
            let handled = with_app(|a| a.key_down(wp.0 as u16, m & 1 != 0, m & 2 != 0, m & 4 != 0)).unwrap_or(false);
            Some(LRESULT(handled as isize))
        }
        _ if msg == uia::WM_APP_UIA => {
            let a = unsafe { *Box::from_raw(lp.0 as *mut uia::Action) };
            with_app(|app| uia::perform(app, a));
            Some(LRESULT(0))
        }
        _ if msg == worker::WM_APP_MODAL => {
            run_modals(hwnd);
            Some(LRESULT(0))
        }
        _ => None,
    }
}

fn main() {
    // A crash leaves a note next to the settings (a GUI app has no console for the panic text).
    std::panic::set_hook(Box::new(|info| {
        let log = app::settings_path().with_file_name("crash.log");
        let bt = std::backtrace::Backtrace::force_capture();
        let line = format!("{:?} {info}\n{bt}\n\n", std::time::SystemTime::now());
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(log).and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
    }));
    let args: Vec<String> = std::env::args().skip(1).collect();
    let updated = args.iter().any(|a| a == "--updated");
    let start = args.iter().find(|a| !a.starts_with("--")).map(|a| {
        let p = a.trim_matches('"').to_string();
        if p.starts_with("shell:") || p.starts_with("::") || p.starts_with("rivet:") {
            p
        } else {
            rivet_win::fs::normalize(&p)
        }
    });
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = OleInitialize(None);
        // A folder opened inside File Explorer (Rivet is the default) stays in File Explorer.
        if args.iter().any(|a| a == "--from-shell") {
            if let Some(p) = &start {
                if rivet_win::system::hand_back_to_explorer(p) {
                    return;
                }
            }
        }
        let icc = INITCOMMONCONTROLSEX { dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_STANDARD_CLASSES };
        let _ = InitCommonControlsEx(&icc);
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let icon = LoadIconW(Some(hinst.into()), PCWSTR(1 as *const u16)).unwrap_or_default();
        let class = w!("RivetWindow");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            hIcon: icon,
            hIconSm: icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let saved = std::fs::read_to_string(app::settings_path()).map(|t| rivet_core::settings::Settings::from_json(&t)).unwrap_or_default();
        let (mut x, mut y, mut w, mut h) = (CW_USEDEFAULT, CW_USEDEFAULT, 1280, 820);
        let mut maximize = false;
        if saved.window.x != i32::MIN {
            let p = &saved.window;
            // Only restore a placement that is still on a monitor.
            let r = RECT { left: p.x, top: p.y, right: p.x + p.w, bottom: p.y + p.h };
            if !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() && p.w > 300 && p.h > 200 {
                (x, y, w, h) = (p.x, p.y, p.w, p.h);
                maximize = p.maximized;
            }
        } else {
            let dpi = GetDpiForSystem() as f32 / 96.0;
            w = (1280.0 * dpi) as i32;
            h = (820.0 * dpi) as i32;
        }
        // A torn-out tab opens under the pointer.
        if let Some((px, py)) = args.iter().find_map(|a| a.strip_prefix("--pos=")).and_then(|v| v.split_once(',')).and_then(|(a, b)| Some((a.parse::<i32>().ok()?, b.parse::<i32>().ok()?))) {
            (x, y) = (px - w / 5, py - 20);
            maximize = false;
        }
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("Rivet"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, x, y, w, h, None, None, Some(hinst.into()), None).expect("window");
        let dpi = GetDpiForWindow(hwnd) as f32;
        RX.with(|r| *r.borrow_mut() = Some(worker::init(hwnd)));

        edits::set_font(dpi, "Segoe UI");
        let edits_h = Edits {
            address: edits::create(hwnd, edits::ID_ADDRESS, false, ""),
            search: edits::create(hwnd, edits::ID_SEARCH, true, "Search"),
            rename: edits::create(hwnd, edits::ID_RENAME, false, ""),
            field: edits::create(hwnd, edits::ID_FIELD, false, "Type to filter"),
        };
        let mut app = App::new(hwnd, dpi, edits_h, start);
        edits::set_font(dpi, &app.gfx.edit_family());
        for h in [app.edits.address, app.edits.search, app.edits.rename, app.edits.field] {
            edits::apply_font(h);
        }
        app.apply_theme();
        app.start_rules();
        app.after_location_change();
        app.load_plugins();
        if updated {
            app.toast(format!("Updated to Rivet {}", updater::VERSION), false);
        }
        // A browser or script hands a download to Rivet: rivet.exe --download=<url>
        if let Some(u) = args.iter().find_map(|a| a.strip_prefix("--download=")) {
            // rivet-download:https://... links arrive with the scheme in front.
            let u = u.trim_start_matches("rivet-download:").trim_start_matches("//");
            app.open_download_dialog(u);
        }
        APP.with(|a| *a.borrow_mut() = Some(app));
        let _ = rivet_win::dnd::register(hwnd, Box::new(DropHost { hwnd }));
        // Be one of Windows' folder windows, so "Show in folder" can select the file in Rivet.
        let cur = with_app(|a| a.cur_path()).unwrap_or_default();
        shellwin::register(hwnd, &cur);
        shellwin::navigated(&cur);
        if with_app(|a| a.settings.explorer_redirect).unwrap_or(false) {
            explorer_watch::set(true);
        }
        SetTimer(Some(hwnd), TIMER_TICK, 100, None);
        let startup = args.iter().any(|a| a == "--startup");
        let _ = ShowWindow(hwnd, if startup { SW_SHOWMINNOACTIVE } else if maximize { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL });
        let _ = SetFocus(Some(hwnd));
        // Snap the frame so WM_NCCALCSIZE takes effect immediately.
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        APP.with(|a| a.borrow_mut().take());
        OleUninitialize();
    }
}
