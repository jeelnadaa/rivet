//! Folder watching with ReadDirectoryChangesW. A watcher thread posts a window message (debounced)
//! when the folder changes; the UI then re-lists and reconciles by path, keeping selection.

use crate::wide;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, INFINITE};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub struct Watcher {
    stop: Arc<AtomicBool>,
    wake: isize,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Watcher {
    /// Watch `dir`. On change, posts `msg` with wParam = `token` to `hwnd` at most every 150 ms.
    pub fn start(dir: &str, hwnd: HWND, msg: u32, token: usize) -> Option<Watcher> {
        let w = wide(dir);
        let h = unsafe {
            CreateFileW(
                PCWSTR(w.as_ptr()),
                FILE_LIST_DIRECTORY.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
                None,
            )
        }
        .ok()?;
        let wake = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.ok()?;
        let stop = Arc::new(AtomicBool::new(false));
        let s2 = stop.clone();
        let (hd, hw, hwnd_v) = (h.0 as isize, wake.0 as isize, hwnd.0 as isize);
        let thread = std::thread::Builder::new()
            .name("rivet-watch".into())
            .spawn(move || {
                let h = HANDLE(hd as *mut _);
                let wake = HANDLE(hw as *mut _);
                let hwnd = HWND(hwnd_v as *mut _);
                let ev = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.unwrap_or_default();
                let mut buf = vec![0u32; 16 * 1024];
                let mut last_post = std::time::Instant::now() - std::time::Duration::from_secs(1);
                while !s2.load(Ordering::Relaxed) {
                    let mut ov = OVERLAPPED { hEvent: ev, ..Default::default() };
                    let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_ATTRIBUTES | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
                    let ok = unsafe { ReadDirectoryChangesW(h, buf.as_mut_ptr() as *mut _, (buf.len() * 4) as u32, false, filter, None, Some(&mut ov), None) };
                    if ok.is_err() {
                        break; // folder deleted or handle gone; the UI notices on next refresh
                    }
                    let r = unsafe { WaitForMultipleObjects(&[ev, wake], false, INFINITE) };
                    if r != WAIT_OBJECT_0 {
                        unsafe {
                            let _ = CancelIoEx(h, Some(&ov));
                        }
                        break;
                    }
                    let mut n = 0u32;
                    if unsafe { GetOverlappedResult(h, &ov, &mut n, false) }.is_err() {
                        break;
                    }
                    unsafe {
                        let _ = windows::Win32::System::Threading::ResetEvent(ev);
                    }
                    // Coalesce bursts (copying many files) into one refresh.
                    let since = last_post.elapsed();
                    if since < std::time::Duration::from_millis(150) {
                        std::thread::sleep(std::time::Duration::from_millis(150) - since);
                    }
                    last_post = std::time::Instant::now();
                    unsafe {
                        let _ = PostMessageW(Some(hwnd), msg, WPARAM(token), LPARAM(0));
                    }
                }
                unsafe {
                    let _ = CloseHandle(ev);
                    let _ = CloseHandle(h);
                    let _ = CloseHandle(wake);
                }
            })
            .ok()?;
        Some(Watcher { stop, wake: hw, thread: Some(thread) })
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        unsafe {
            let _ = SetEvent(HANDLE(self.wake as *mut _));
        }
        // Don't block the UI on a slow network handle; the thread exits on its own.
        if let Some(t) = self.thread.take() {
            if t.is_finished() {
                let _ = t.join();
            }
        }
    }
}
