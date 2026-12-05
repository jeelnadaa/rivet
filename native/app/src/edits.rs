//! Native EDIT controls for text entry: address bar (with Shell autocomplete), search, inline
//! rename and overlay fields. Native controls give IME, clipboard, undo and accessibility.

use crate::worker::WM_APP_EDITKEY;
use std::cell::Cell;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus, VK_CONTROL, VK_SHIFT};
use windows::Win32::UI::Shell::{DefSubclassProc, SHAutoComplete, SetWindowSubclass, SHACF_AUTOSUGGEST_FORCE_ON, SHACF_FILESYSTEM, SHACF_URLMRU};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::Win32::UI::Controls::{EM_GETSEL, EM_SCROLLCARET, EM_SETMARGINS, EM_SETSEL};

pub const ID_ADDRESS: usize = 101;
pub const ID_SEARCH: usize = 102;
pub const ID_RENAME: usize = 103;
pub const ID_FIELD: usize = 104;

thread_local! {
    static COLORS: Cell<(u32, u32)> = const { Cell::new((0xEDF3F2, 0x2B2E2C)) };
    static BRUSH: Cell<isize> = const { Cell::new(0) };
    static FONT: Cell<isize> = const { Cell::new(0) };
}

pub fn set_colors(text: u32, bg: u32) {
    COLORS.with(|c| c.set((text, bg)));
    BRUSH.with(|b| unsafe {
        if b.get() != 0 {
            let _ = DeleteObject(HGDIOBJ(b.get() as *mut _));
        }
        b.set(CreateSolidBrush(COLORREF(bg)).0 as isize);
    });
}

/// WM_CTLCOLOREDIT handler.
pub fn ctl_color(hdc: HDC) -> LRESULT {
    let (t, b) = COLORS.with(|c| c.get());
    unsafe {
        SetTextColor(hdc, COLORREF(t));
        SetBkColor(hdc, COLORREF(b));
    }
    LRESULT(BRUSH.with(|b| b.get()))
}

pub fn set_font(dpi: f32, family: &str) {
    let h = -((13.3 * dpi / 96.0).round() as i32);
    let w = rivet_win::wide(family);
    unsafe {
        let f = CreateFontW(h, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_PITCH.0 as u32, PCWSTR(w.as_ptr()));
        FONT.with(|old| {
            if old.get() != 0 {
                let _ = DeleteObject(HGDIOBJ(old.get() as *mut _));
            }
            old.set(f.0 as isize);
        });
    }
}

pub fn apply_font(edit: HWND) {
    let f = FONT.with(|f| f.get());
    unsafe {
        SendMessageW(edit, WM_SETFONT, Some(WPARAM(f as usize)), Some(LPARAM(1)));
    }
}

unsafe extern "system" fn subclass(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, id: usize, _data: usize) -> LRESULT {
    let parent = unsafe { GetParent(hwnd) }.unwrap_or_default();
    let mods = || unsafe {
        let mut m = 0usize;
        if GetKeyState(VK_CONTROL.0 as i32) < 0 {
            m |= 1;
        }
        if GetKeyState(VK_SHIFT.0 as i32) < 0 {
            m |= 2;
        }
        m
    };
    match msg {
        WM_KEYDOWN => {
            let k = wp.0 as u16;
            // Enter, Escape, Tab, Up, Down, PgUp, PgDn go to the app (palette lists, rename commit).
            let routed = matches!(k, 0x0D | 0x1B | 0x09 | 0x26 | 0x28 | 0x21 | 0x22) || (k == 0x41 && mods() & 1 != 0 && id != ID_SEARCH && false);
            if routed {
                // Let the Shell autocomplete drop-down handle its own keys while it is open.
                unsafe {
                    let _ = PostMessageW(Some(parent), WM_APP_EDITKEY, WPARAM(id), LPARAM((k as isize) | ((mods() as isize) << 16)));
                }
                return LRESULT(0);
            }
            if k == 0x41 && mods() == 1 {
                // Ctrl+A selects all (classic EDIT doesn't).
                unsafe { SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) };
                return LRESULT(0);
            }
        }
        WM_CHAR => {
            let c = wp.0 as u32;
            if matches!(c, 0x0D | 0x1B | 0x09 | 0x01) {
                return LRESULT(0); // no beep
            }
            if id == ID_RENAME {
                // Block characters Windows refuses in names, as Explorer does (with a hint).
                if let Some(ch) = char::from_u32(c) {
                    if matches!(ch, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                        unsafe {
                            let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_OK);
                            let _ = PostMessageW(Some(parent), WM_APP_EDITKEY, WPARAM(id), LPARAM(0xFFFF));
                        }
                        return LRESULT(0);
                    }
                }
            }
        }
        WM_KILLFOCUS => unsafe {
            let _ = PostMessageW(Some(parent), WM_APP_EDITKEY, WPARAM(id), LPARAM(0));
        },
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

/// Sets the grey hint shown while the field is empty.
pub fn set_cue(h: HWND, cue: &str) {
    let w = rivet_win::wide(cue);
    unsafe {
        SendMessageW(h, windows::Win32::UI::Controls::EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(w.as_ptr() as isize)));
    }
}

pub fn create(parent: HWND, id: usize, visible: bool, cue: &str) -> HWND {
    let class = rivet_win::wide("EDIT");
    let style = WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32) | if visible { WS_VISIBLE } else { WINDOW_STYLE(0) };
    let h = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), PCWSTR(class.as_ptr()), PCWSTR::null(), style, 0, 0, 10, 10, Some(parent), Some(HMENU(id as *mut _)), None, None) }.unwrap_or_default();
    apply_font(h);
    unsafe {
        let _ = SetWindowSubclass(h, Some(subclass), id, 0);
        set_cue(h, cue);
        // Small inner margins so text isn't glued to the field edge.
        SendMessageW(h, EM_SETMARGINS, Some(WPARAM((EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize)), Some(LPARAM((4 | (4 << 16)) as isize)));
        if id == ID_ADDRESS {
            let _ = SHAutoComplete(h, SHACF_FILESYSTEM | SHACF_URLMRU | SHACF_AUTOSUGGEST_FORCE_ON);
        }
    }
    h
}

pub fn get_text(h: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(h);
        let mut buf = vec![0u16; n as usize + 1];
        GetWindowTextW(h, &mut buf);
        rivet_win::from_wide(&buf)
    }
}

pub fn set_text(h: HWND, s: &str) {
    let w = rivet_win::wide(s);
    unsafe {
        let _ = SetWindowTextW(h, PCWSTR(w.as_ptr()));
    }
}

pub fn select(h: HWND, start: i32, end: i32) {
    unsafe {
        SendMessageW(h, EM_SETSEL, Some(WPARAM(start as usize)), Some(LPARAM(end as isize)));
    }
}

/// Place the control at a DIP rect and show it (the caller passes the DPI scale).
pub fn place(h: HWND, x: f32, y: f32, w: f32, hgt: f32, scale: f32) {
    let x = crate::gfx::mirror_rect(crate::gfx::Rect::new(x, y, w, hgt)).x;
    unsafe {
        let mut r = windows::Win32::Foundation::RECT::default();
        let _ = GetWindowRect(h, &mut r);
        let (nx, ny, nw, nh) = ((x * scale).round() as i32, (y * scale).round() as i32, (w * scale).round() as i32, (hgt * scale).round() as i32);
        let mut p = windows::Win32::Foundation::POINT { x: r.left, y: r.top };
        let _ = ScreenToClient(GetParent(h).unwrap_or_default(), &mut p);
        let visible = IsWindowVisible(h).as_bool();
        if p.x != nx || p.y != ny || r.right - r.left != nw || r.bottom - r.top != nh || !visible {
            let _ = SetWindowPos(h, None, nx, ny, nw, nh, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

/// Show and focus the control, keeping the start of its selection in view (a selection made
/// while the control was hidden and tiny would otherwise leave the text scrolled away).
pub fn show_focus(h: HWND) {
    unsafe {
        let _ = ShowWindow(h, SW_SHOW);
        let _ = SetFocus(Some(h));
        let (mut a, mut b) = (0u32, 0u32);
        SendMessageW(h, EM_GETSEL, Some(WPARAM(&mut a as *mut u32 as usize)), Some(LPARAM(&mut b as *mut u32 as isize)));
        SendMessageW(h, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(0)));
        SendMessageW(h, EM_SCROLLCARET, None, None);
        SendMessageW(h, EM_SETSEL, Some(WPARAM(a as usize)), Some(LPARAM(b as isize)));
    }
}

pub fn hide(h: HWND) {
    unsafe {
        let _ = ShowWindow(h, SW_HIDE);
    }
}

pub fn focus(h: HWND) {
    unsafe {
        let _ = SetFocus(Some(h));
    }
}

pub fn focus_select_all(h: HWND) {
    focus(h);
    select(h, 0, -1);
}

pub fn has_focus(h: HWND) -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() == h }
}
