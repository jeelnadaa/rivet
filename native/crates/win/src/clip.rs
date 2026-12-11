//! Clipboard: files (CF_HDROP + Preferred DropEffect, the format Explorer uses for cut/copy),
//! and text for Copy as path.

use crate::{from_wide, wide};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};

pub const DROPEFFECT_COPY: u32 = 1;
pub const DROPEFFECT_MOVE: u32 = 2;

fn effect_format() -> u32 {
    let n = wide("Preferred DropEffect");
    unsafe { RegisterClipboardFormatW(PCWSTR(n.as_ptr())) }
}

struct Open;
impl Open {
    fn new(hwnd: HWND) -> Option<Open> {
        for _ in 0..10 {
            if unsafe { OpenClipboard(Some(hwnd)) }.is_ok() {
                return Some(Open);
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        None
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

fn global_from(bytes: &[u8]) -> Option<HGLOBAL> {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?;
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(h);
        Some(h)
    }
}

/// Build a DROPFILES block (wide, double-NUL terminated).
pub fn hdrop_bytes(paths: &[String]) -> Vec<u8> {
    let header = std::mem::size_of::<DROPFILES>();
    let mut v = vec![0u8; header];
    let df = DROPFILES { pFiles: header as u32, fWide: true.into(), ..Default::default() };
    unsafe { std::ptr::copy_nonoverlapping(&df as *const _ as *const u8, v.as_mut_ptr(), header) };
    for p in paths {
        for u in p.encode_utf16().chain(std::iter::once(0)) {
            v.extend_from_slice(&u.to_le_bytes());
        }
    }
    v.extend_from_slice(&[0, 0]);
    v
}

/// Put files on the clipboard for Copy (`cut` false) or Cut (`cut` true).
pub fn set_files(hwnd: HWND, paths: &[String], cut: bool) -> bool {
    // Items with no disk path (files on a phone over USB) go on the clipboard as the Shell's
    // own data object, which every file manager and Explorer can paste.
    if paths.iter().any(|p| p.starts_with("::")) {
        let Ok(d) = crate::shell::data_object(paths) else { return false };
        return unsafe { windows::Win32::System::Ole::OleSetClipboard(&d) }.is_ok();
    }
    let Some(_o) = Open::new(hwnd) else { return false };
    unsafe {
        let _ = EmptyClipboard();
        let Some(h) = global_from(&hdrop_bytes(paths)) else { return false };
        if SetClipboardData(CF_HDROP.0 as u32, Some(HANDLE(h.0))).is_err() {
            return false;
        }
        let eff = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY };
        if let Some(h) = global_from(&eff.to_le_bytes()) {
            let _ = SetClipboardData(effect_format(), Some(HANDLE(h.0)));
        }
        // Also offer the paths as text so pasting into an editor gives something useful.
        let text = paths.join("\r\n");
        let w: Vec<u8> = text.encode_utf16().chain(std::iter::once(0)).flat_map(|u| u.to_le_bytes()).collect();
        if let Some(h) = global_from(&w) {
            let _ = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(h.0)));
        }
    }
    true
}

pub fn set_text(hwnd: HWND, text: &str) -> bool {
    let Some(_o) = Open::new(hwnd) else { return false };
    unsafe {
        let _ = EmptyClipboard();
        let w: Vec<u8> = text.encode_utf16().chain(std::iter::once(0)).flat_map(|u| u.to_le_bytes()).collect();
        match global_from(&w) {
            Some(h) => SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(h.0))).is_ok(),
            None => false,
        }
    }
}

pub fn paths_from_hdrop(h: HDROP) -> Vec<String> {
    unsafe {
        let n = DragQueryFileW(h, u32::MAX, None);
        (0..n)
            .map(|i| {
                let len = DragQueryFileW(h, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(h, i, Some(&mut buf));
                from_wide(&buf)
            })
            .collect()
    }
}

/// Files on the clipboard and whether they were cut.
pub fn get_files(hwnd: HWND) -> Option<(Vec<String>, bool)> {
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_err() {
            // Shell items without disk paths (copied from a phone in Rivet or Explorer).
            let d = windows::Win32::System::Ole::OleGetClipboard().ok()?;
            let paths = crate::dnd::data_paths(&d);
            return if paths.is_empty() { None } else { Some((paths, false)) };
        }
        let _o = Open::new(hwnd)?;
        let h = GetClipboardData(CF_HDROP.0 as u32).ok()?;
        let paths = paths_from_hdrop(HDROP(h.0));
        let mut cut = false;
        if let Ok(e) = GetClipboardData(effect_format()) {
            let p = GlobalLock(HGLOBAL(e.0)) as *const u32;
            if !p.is_null() {
                cut = *p & DROPEFFECT_MOVE != 0;
                let _ = GlobalUnlock(HGLOBAL(e.0));
            }
        }
        Some((paths, cut))
    }
}

pub fn has_files() -> bool {
    let idlist = wide("Shell IDList Array");
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() || IsClipboardFormatAvailable(RegisterClipboardFormatW(PCWSTR(idlist.as_ptr()))).is_ok() }
}

pub fn get_text(hwnd: HWND) -> Option<String> {
    unsafe {
        IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).ok()?;
        let _o = Open::new(hwnd)?;
        let h = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
        let p = GlobalLock(HGLOBAL(h.0)) as *const u16;
        if p.is_null() {
            return None;
        }
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        let _ = GlobalUnlock(HGLOBAL(h.0));
        Some(s)
    }
}

/// Clipboard sequence number; changes whenever any app writes the clipboard.
pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}
