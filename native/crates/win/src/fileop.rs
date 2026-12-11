//! File operations through IFileOperation, the engine File Explorer itself uses: native conflict
//! dialogs (Replace / Skip / Compare), elevation prompts, Recycle Bin, long paths and cloud
//! providers all behave exactly like Explorer. A progress sink records the real per-item
//! outcomes so the job list and the undo journal reflect what actually happened.

use crate::shell::{display_name, item_array, item_for};
use crate::wide;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use windows::core::{implement, Interface, Ref, HRESULT, PCWSTR};
use windows::Win32::Foundation::{E_ABORT, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Copy,
    Move,
    /// Send to the Recycle Bin.
    Recycle,
    /// Delete permanently (the caller has already confirmed with the exact paths).
    Delete,
    Rename(String),
    /// Rename each source to the name at the same index, as one operation.
    RenameEach(Vec<String>),
    NewFolder(String),
    NewFile(String),
}

#[derive(Clone, Debug)]
pub struct Request {
    pub kind: Kind,
    pub sources: Vec<String>,
    /// Destination folder for Copy, Move, NewFolder, NewFile.
    pub dest: Option<String>,
    /// Owner window for the native progress / conflict UI (0 = no UI).
    pub hwnd: isize,
    /// Rename on collision ("a - Copy.txt") instead of asking (paste into the same folder).
    pub rename_on_collision: bool,
}

/// Live progress shared with the UI.
#[derive(Default, Debug)]
pub struct Progress {
    pub total: AtomicU32,
    pub done: AtomicU32,
    pub cancel: AtomicBool,
    pub paused: AtomicBool,
    pub current: Mutex<String>,
    /// Bytes and files, when the engine knows them (Rivet's own engine does; 0 = unknown).
    pub bytes_total: std::sync::atomic::AtomicU64,
    pub bytes_done: std::sync::atomic::AtomicU64,
    pub items_total: std::sync::atomic::AtomicU64,
    pub items_done: std::sync::atomic::AtomicU64,
}

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// (source, result path) for every item that completed.
    pub completed: Vec<(String, String)>,
    /// (path, message) for every item that failed.
    pub failed: Vec<(String, String)>,
    pub aborted: bool,
    pub error: Option<String>,
}

#[implement(IFileOperationProgressSink)]
struct Sink {
    progress: Arc<Progress>,
    outcome: Arc<Mutex<Outcome>>,
}

fn path_of(item: Ref<IShellItem>) -> String {
    item.as_ref().map(|i| display_name(i, SIGDN_DESKTOPABSOLUTEPARSING)).unwrap_or_default()
}

impl Sink {
    fn check(&self) -> windows::core::Result<()> {
        while self.progress.paused.load(Ordering::Relaxed) && !self.progress.cancel.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        if self.progress.cancel.load(Ordering::Relaxed) {
            Err(E_ABORT.into())
        } else {
            Ok(())
        }
    }
    fn record(&self, src: Ref<IShellItem>, hr: HRESULT, created: Ref<IShellItem>) {
        let s = path_of(src);
        let mut o = self.outcome.lock().unwrap();
        if hr.is_ok() {
            let c = path_of(created);
            o.completed.push((s, c));
        } else if hr != E_ABORT && hr.0 != 0x80270000u32 as i32 {
            // COPYENGINE_E_USER_CANCELLED (0x80270000) and skips are not failures.
            o.failed.push((s, windows::core::Error::from(hr).message()));
        }
    }
    fn pre(&self, item: Ref<IShellItem>) -> windows::core::Result<()> {
        if let Ok(mut c) = self.progress.current.lock() {
            *c = path_of(item);
        }
        self.check()
    }
}

impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _hr: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _f: u32, item: Ref<IShellItem>, _n: &PCWSTR) -> windows::core::Result<()> {
        self.pre(item)
    }
    fn PostRenameItem(&self, _f: u32, item: Ref<IShellItem>, _n: &PCWSTR, hr: HRESULT, created: Ref<IShellItem>) -> windows::core::Result<()> {
        self.record(item, hr, created);
        Ok(())
    }
    fn PreMoveItem(&self, _f: u32, item: Ref<IShellItem>, _d: Ref<IShellItem>, _n: &PCWSTR) -> windows::core::Result<()> {
        self.pre(item)
    }
    fn PostMoveItem(&self, _f: u32, item: Ref<IShellItem>, _d: Ref<IShellItem>, _n: &PCWSTR, hr: HRESULT, created: Ref<IShellItem>) -> windows::core::Result<()> {
        self.record(item, hr, created);
        Ok(())
    }
    fn PreCopyItem(&self, _f: u32, item: Ref<IShellItem>, _d: Ref<IShellItem>, _n: &PCWSTR) -> windows::core::Result<()> {
        self.pre(item)
    }
    fn PostCopyItem(&self, _f: u32, item: Ref<IShellItem>, _d: Ref<IShellItem>, _n: &PCWSTR, hr: HRESULT, created: Ref<IShellItem>) -> windows::core::Result<()> {
        self.record(item, hr, created);
        Ok(())
    }
    fn PreDeleteItem(&self, _f: u32, item: Ref<IShellItem>) -> windows::core::Result<()> {
        self.pre(item)
    }
    fn PostDeleteItem(&self, _f: u32, item: Ref<IShellItem>, hr: HRESULT, created: Ref<IShellItem>) -> windows::core::Result<()> {
        self.record(item, hr, created);
        Ok(())
    }
    fn PreNewItem(&self, _f: u32, _d: Ref<IShellItem>, _n: &PCWSTR) -> windows::core::Result<()> {
        self.check()
    }
    fn PostNewItem(&self, _f: u32, _d: Ref<IShellItem>, _n: &PCWSTR, _t: &PCWSTR, _a: u32, hr: HRESULT, item: Ref<IShellItem>) -> windows::core::Result<()> {
        let mut o = self.outcome.lock().unwrap();
        if hr.is_ok() {
            o.completed.push((String::new(), path_of(item)));
        } else {
            o.failed.push((String::new(), windows::core::Error::from(hr).message()));
        }
        Ok(())
    }
    fn UpdateProgress(&self, total: u32, done: u32) -> windows::core::Result<()> {
        self.progress.total.store(total, Ordering::Relaxed);
        self.progress.done.store(done, Ordering::Relaxed);
        self.check()
    }
    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Run a request on the calling thread (which must have COM initialised). Blocks until done.
pub fn run(req: &Request, progress: Arc<Progress>) -> Outcome {
    if let Some(o) = crate::fastop::run(req, &progress) {
        return o;
    }
    let outcome = Arc::new(Mutex::new(Outcome::default()));
    let r = (|| -> windows::core::Result<bool> {
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            let mut flags = FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR;
            match &req.kind {
                Kind::Recycle => flags |= FOFX_RECYCLEONDELETE | FOF_NOCONFIRMATION,
                Kind::Delete => {
                    flags = FOF_NOCONFIRMATION | FOFX_EARLYFAILURE;
                }
                Kind::Rename(_) | Kind::RenameEach(_) => flags |= FOF_NOCONFIRMATION,
                _ => {}
            }
            if req.rename_on_collision {
                flags |= FOF_RENAMEONCOLLISION;
            }
            // Rivet shows its own progress, conflict and error UI: the copy engine stays silent.
            // Name collisions were settled before the request (Replace overwrites, Keep both
            // sets `rename_on_collision`, Skip leaves the item out).
            flags |= FOF_NO_UI;
            op.SetOperationFlags(flags)?;
            if req.hwnd != 0 {
                op.SetOwnerWindow(HWND(req.hwnd as *mut _))?;
            }
            let sink: IFileOperationProgressSink = Sink { progress: progress.clone(), outcome: outcome.clone() }.into();
            let cookie = op.Advise(&sink)?;
            let dest = match &req.dest {
                Some(d) => Some(item_for(d)?),
                None => None,
            };
            match &req.kind {
                Kind::Copy | Kind::Move => {
                    let dest = dest.as_ref().ok_or_else(|| windows::core::Error::new(E_ABORT, "No destination"))?;
                    let arr = item_array(&req.sources)?;
                    if req.kind == Kind::Copy {
                        op.CopyItems(&arr, dest)?;
                    } else {
                        op.MoveItems(&arr, dest)?;
                    }
                }
                Kind::Recycle | Kind::Delete => {
                    let arr = item_array(&req.sources)?;
                    op.DeleteItems(&arr)?;
                }
                Kind::Rename(name) => {
                    let it = item_for(&req.sources[0])?;
                    let n = wide(name);
                    op.RenameItem(&it, PCWSTR(n.as_ptr()), None::<&IFileOperationProgressSink>)?;
                }
                Kind::RenameEach(names) => {
                    for (src, name) in req.sources.iter().zip(names) {
                        let it = item_for(src)?;
                        let n = wide(name);
                        op.RenameItem(&it, PCWSTR(n.as_ptr()), None::<&IFileOperationProgressSink>)?;
                    }
                }
                Kind::NewFolder(name) | Kind::NewFile(name) => {
                    let dest = dest.as_ref().ok_or_else(|| windows::core::Error::new(E_ABORT, "No destination"))?;
                    let n = wide(name);
                    let attr = if matches!(req.kind, Kind::NewFolder(_)) { 0x10 } else { 0x80 };
                    op.NewItem(dest, attr, PCWSTR(n.as_ptr()), PCWSTR::null(), None::<&IFileOperationProgressSink>)?;
                }
            }
            let perf = op.PerformOperations();
            let _ = op.Unadvise(cookie);
            let aborted = op.GetAnyOperationsAborted().map(|b| b.as_bool()).unwrap_or(false);
            match perf {
                Ok(()) => Ok(aborted),
                Err(e) if e.code() == E_ABORT || e.code().0 == 0x80270000u32 as i32 => Ok(true),
                Err(e) => Err(e),
            }
        }
    })();
    let mut o = outcome.lock().unwrap().clone();
    match r {
        Ok(aborted) => o.aborted = aborted || progress.cancel.load(Ordering::Relaxed),
        Err(e) => o.error = Some(e.message()),
    }
    o
}

/// Move one item to `dest_folder` under `name` (used by undo of a move).
pub fn move_one(src: &str, dest_folder: &str, name: &str, hwnd: isize) -> Outcome {
    let progress = Arc::new(Progress::default());
    let outcome = Arc::new(Mutex::new(Outcome::default()));
    let r = (|| -> windows::core::Result<()> {
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR | FOF_NO_UI)?;
            if hwnd != 0 {
                op.SetOwnerWindow(HWND(hwnd as *mut _))?;
            }
            let sink: IFileOperationProgressSink = Sink { progress, outcome: outcome.clone() }.into();
            let c = op.Advise(&sink)?;
            let n = wide(name);
            op.MoveItem(&item_for(src)?, &item_for(dest_folder)?, PCWSTR(n.as_ptr()), None::<&IFileOperationProgressSink>)?;
            let r = op.PerformOperations();
            let _ = op.Unadvise(c);
            r
        }
    })();
    let mut o = outcome.lock().unwrap().clone();
    if let Err(e) = r {
        o.error = Some(e.message());
    }
    o
}

/// Run on a fresh STA thread and return immediately; `done` receives the outcome.
pub fn spawn(req: Request, progress: Arc<Progress>, done: impl FnOnce(Outcome) + Send + 'static) {
    std::thread::Builder::new()
        .name("rivet-fileop".into())
        .spawn(move || {
            crate::com_init_sta();
            let o = run(&req, progress);
            done(o);
        })
        .expect("spawn file operation thread");
}

#[allow(dead_code)]
fn _iface_check(x: &IShellItem) -> windows::core::Result<IShellItem> {
    x.cast()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(n: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rivet-op-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn copy_rename_new_delete() {
        crate::com_init_sta();
        let d = tmp("a");
        let a = d.join("a.txt");
        std::fs::write(&a, b"hi").unwrap();
        let s = |p: &std::path::Path| p.to_str().unwrap().to_string();
        // copy into the same folder with rename-on-collision -> "a - Copy.txt"
        let o = run(&Request { kind: Kind::Copy, sources: vec![s(&a)], dest: Some(s(&d)), hwnd: 0, rename_on_collision: true }, Default::default());
        assert!(o.error.is_none(), "{:?}", o.error);
        assert_eq!(o.completed.len(), 1);
        assert!(o.completed[0].1.ends_with("a - Copy.txt"), "{:?}", o.completed);
        // rename
        let o = run(&Request { kind: Kind::Rename("b.txt".into()), sources: vec![s(&a)], dest: None, hwnd: 0, rename_on_collision: false }, Default::default());
        assert!(o.error.is_none());
        assert!(d.join("b.txt").exists());
        // new folder
        let o = run(&Request { kind: Kind::NewFolder("New folder".into()), sources: vec![], dest: Some(s(&d)), hwnd: 0, rename_on_collision: false }, Default::default());
        assert!(o.error.is_none());
        assert!(d.join("New folder").is_dir());
        // permanent delete
        let o = run(&Request { kind: Kind::Delete, sources: vec![s(&d.join("b.txt"))], dest: None, hwnd: 0, rename_on_collision: false }, Default::default());
        assert!(o.error.is_none());
        assert!(!d.join("b.txt").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
