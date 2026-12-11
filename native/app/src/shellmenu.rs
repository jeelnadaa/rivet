//! The Windows part of a context menu (entries that installed apps add, such as 7-Zip, WinRAR
//! and Git) is built and run on its own thread. Loading those extensions takes from 0.1 s to
//! well over 0.5 s the first time; on this thread the window never waits for them. Rivet's own
//! entries show at once and the rest arrives under "More options" when it is ready.
//!
//! A Shell context menu must be used on the thread that created it, so this thread also runs
//! the chosen command (and pumps messages for any window a handler opens).

use crate::worker::{post, Msg};
use rivet_win::menu::{Choice, Prepared};
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

enum Job {
    Build { token: u64, hwnd: isize, paths: Vec<String>, folder: Option<String>, extended: bool },
    Choose { token: u64, hwnd: isize, id: u32, pt: (i32, i32) },
}

const WAKE: u32 = WM_APP + 1;

static THREAD: OnceLock<(Sender<Job>, u32)> = OnceLock::new();

fn thread() -> &'static (Sender<Job>, u32) {
    THREAD.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        let (tid_tx, tid_rx) = channel::<u32>();
        std::thread::Builder::new()
            .name("rivet-shell-menu".into())
            .spawn(move || {
                rivet_win::com_init_sta();
                let mut msg = MSG::default();
                unsafe {
                    // Create this thread's message queue before anyone posts to it.
                    let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                    let _ = tid_tx.send(windows::Win32::System::Threading::GetCurrentThreadId());
                }
                let mut current: Option<(u64, Prepared)> = None;
                loop {
                    let r = unsafe { GetMessageW(&mut msg, None, 0, 0) };
                    if r.0 <= 0 {
                        break;
                    }
                    if msg.hwnd.is_invalid() && msg.message == WAKE {
                        while let Ok(job) = rx.try_recv() {
                            match job {
                                Job::Build { token, hwnd, paths, folder, extended } => {
                                    // Release the last menu before building the next one.
                                    drop(current.take());
                                    let h = HWND(hwnd as *mut _);
                                    let apps = if paths.len() == 1 && !rivet_win::fs::is_dir(&paths[0]) { rivet_win::shell::assoc_apps(&paths[0]) } else { Vec::new() };
                                    let t = std::time::Instant::now();
                                    let (prep, extras) = rivet_win::menu::shell_extras(h, &paths, folder.as_deref(), extended);
                                    crate::app::perf("menu: shell extras (own thread)", t);
                                    current = Some((token, prep));
                                    post(Msg::ShellReady { token, extras, apps });
                                }
                                Job::Choose { token, hwnd, id, pt } => {
                                    let choice = match current.take() {
                                        Some((t, prep)) if t == token => prep.choose(HWND(hwnd as *mut _), id, POINT { x: pt.0, y: pt.1 }),
                                        other => {
                                            current = other;
                                            Choice::None
                                        }
                                    };
                                    post(Msg::ShellChosen { token, choice });
                                }
                            }
                        }
                        continue;
                    }
                    unsafe {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            })
            .expect("shell menu thread");
        let tid = tid_rx.recv().unwrap_or(0);
        (tx, tid)
    })
}

fn send(job: Job) {
    let (tx, tid) = thread();
    if tx.send(job).is_ok() {
        unsafe {
            let _ = PostThreadMessageW(*tid, WAKE, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn build(token: u64, hwnd: HWND, paths: Vec<String>, folder: Option<String>, extended: bool) {
    send(Job::Build { token, hwnd: hwnd.0 as isize, paths, folder, extended });
}

pub fn choose(token: u64, hwnd: HWND, id: u32, pt: POINT) {
    send(Job::Choose { token, hwnd: hwnd.0 as isize, id, pt: (pt.x, pt.y) });
}
