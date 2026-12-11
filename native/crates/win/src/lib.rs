//! Windows platform layer: filesystem enumeration, the Shell (file operations, icons, thumbnails,
//! context menus, properties), clipboard, drag and drop, folder watching, search and dates.
//!
//! Everything that touches Win32 lives here so the UI crate deals in `rivet_core` types.

pub mod analyze;
pub mod clip;
pub mod dates;
pub mod dnd;
pub mod extra;
pub mod fastop;
pub mod fileop;
pub mod fs;
pub mod icons;
pub mod index;
pub mod menu;
pub mod pty;
pub mod search;
pub mod system;
pub mod shell;
pub mod watch;

use windows::core::{PCWSTR, PWSTR};

/// NUL-terminated UTF-16 for Win32 calls.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A `PCWSTR` over a buffer returned by `wide`. The buffer must outlive the pointer.
pub fn pcwstr(w: &[u16]) -> PCWSTR {
    PCWSTR(w.as_ptr())
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Take ownership of a COM-allocated string and free it.
pub fn take_pwstr(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe {
        let s = p.to_string().unwrap_or_default();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// Current time as FILETIME (100 ns ticks since 1601, UTC).
pub fn now_filetime() -> u64 {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (d.as_secs() + 11_644_473_600) * 10_000_000 + d.subsec_nanos() as u64 / 100
}

/// Initialise COM for the calling thread as a single-threaded apartment (UI and Shell threads).
pub fn com_init_sta() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED | windows::Win32::System::Com::COINIT_DISABLE_OLE1DDE);
    }
}
