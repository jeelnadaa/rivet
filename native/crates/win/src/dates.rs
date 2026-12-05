//! Locale-aware date text, matching Explorer's "05/12/2026 14:03" columns.

use crate::from_wide;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Globalization::*;
use windows::Win32::System::Time::*;

thread_local! {
    static CACHE: RefCell<HashMap<u64, String>> = RefCell::new(HashMap::new());
}

fn local(ft: u64) -> Option<SYSTEMTIME> {
    let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
    let mut utc = SYSTEMTIME::default();
    let mut loc = SYSTEMTIME::default();
    unsafe {
        FileTimeToSystemTime(&f, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut loc).ok()?;
    }
    Some(loc)
}

/// Short date and time ("05/12/2026 14:03"). Cached per minute since lists repeat timestamps.
pub fn short(ft: u64) -> String {
    if ft == 0 {
        return String::new();
    }
    let key = ft / 600_000_000;
    if let Some(s) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return s;
    }
    let s = match local(ft) {
        Some(st) => {
            let mut d = [0u16; 80];
            let mut t = [0u16; 80];
            unsafe {
                GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, Some(&st), PCWSTR::null(), Some(&mut d), PCWSTR::null());
                GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&st), PCWSTR::null(), Some(&mut t));
            }
            format!("{} {}", from_wide(&d), from_wide(&t))
        }
        None => rivet_core::format::filetime_iso(ft),
    };
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 20_000 {
            c.clear();
        }
        c.insert(key, s.clone());
    });
    s
}

/// Long form used by Properties ("Saturday, 5 December 2026, 14:03:22").
pub fn long(ft: u64) -> String {
    if ft == 0 {
        return String::new();
    }
    match local(ft) {
        Some(st) => {
            let mut d = [0u16; 120];
            let mut t = [0u16; 80];
            unsafe {
                GetDateFormatEx(PCWSTR::null(), DATE_LONGDATE, Some(&st), PCWSTR::null(), Some(&mut d), PCWSTR::null());
                GetTimeFormatEx(PCWSTR::null(), TIME_FORMAT_FLAGS(0), Some(&st), PCWSTR::null(), Some(&mut t));
            }
            format!("{}, {}", from_wide(&d), from_wide(&t))
        }
        None => rivet_core::format::filetime_iso(ft),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn formats() {
        let ft = crate::now_filetime();
        assert!(!super::short(ft).is_empty());
        assert!(super::long(ft).len() > 8);
        assert_eq!(super::short(0), "");
    }
}
