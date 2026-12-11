//! Rivet's own copy, move and delete for plain files on local disks.
//!
//! IFileOperation handles every case Windows knows about, but it works one item at a time and
//! is slow with many small files. When every source and the destination are ordinary files and
//! folders on local drives (no links, junctions, cloud placeholders or offline files), Rivet
//! does the work itself:
//! - a move on the same drive is a rename of each top-level item, so it takes no time at all;
//! - a copy creates the folders first, then copies files on several threads with CopyFileExW
//!   (large files unbuffered, so they don't flush the cache);
//! - a move to another drive copies, then deletes each source that copied without errors;
//! - a permanent delete removes files on several threads, then the folders, deepest first.
//!
//! `run` returns `None` before touching anything when a request is not plain, and the caller
//! hands it to IFileOperation instead.

use crate::fileop::{Kind, Outcome, Progress, Request};
use crate::wide;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::*;

const ATTR_DIR: u32 = 0x10;
/// Reparse points (links, junctions, cloud files), offline and recall-on-access files.
const NOT_PLAIN: u32 = 0x400 | 0x1000 | 0x40000 | 0x400000;
/// Progress is counted in units: one per file plus one per 64 KiB.
const UNIT: u64 = 64 * 1024;
const UNBUFFERED_FROM: u64 = 256 * 1024 * 1024;

struct FileTask {
    src: String,
    dst: String,
    size: u64,
    top: usize,
}

#[derive(Default)]
struct Plan {
    /// Folders to create, parents before children: (source, destination, attributes).
    dirs: Vec<(String, String, u32)>,
    files: Vec<FileTask>,
    bytes: u64,
}

/// `\\?\` for paths near or past MAX_PATH.
fn long(p: &str) -> Vec<u16> {
    if p.len() >= 240 && !p.starts_with(r"\\?\") {
        wide(&format!(r"\\?\{p}"))
    } else {
        wide(p)
    }
}

fn attrs(p: &str) -> Option<u32> {
    let w = long(p);
    let a = unsafe { GetFileAttributesW(PCWSTR(w.as_ptr())) };
    (a != INVALID_FILE_ATTRIBUTES).then_some(a)
}

fn local_drive(p: &str) -> Option<char> {
    let b = p.as_bytes();
    if b.len() < 3 || b[1] != b':' || b[2] != b'\\' || !b[0].is_ascii_alphabetic() {
        return None;
    }
    let root = wide(&p[..3]);
    // DRIVE_REMOVABLE (2) and DRIVE_FIXED (3) only: network, optical and RAM disks go to the Shell.
    let t = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
    matches!(t, 2 | 3).then(|| b[0].to_ascii_uppercase() as char)
}

fn leaf(p: &str) -> &str {
    p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(p)
}

fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('\\') {
        format!("{dir}{name}")
    } else {
        format!("{dir}\\{name}")
    }
}

/// Explorer's names for a copy that would collide: "a - Copy.txt", "a - Copy (2).txt".
fn copy_name(dest: &str, name: &str, is_dir: bool) -> String {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if !is_dir && i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    let mut n = 1;
    loop {
        let candidate = if n == 1 { format!("{stem} - Copy{ext}") } else { format!("{stem} - Copy ({n}){ext}") };
        if attrs(&join(dest, &candidate)).is_none() {
            return candidate;
        }
        n += 1;
    }
}

/// Walk `src` into the plan. False when something under it is not plain.
fn plan_tree(src: &str, dst: &str, a: u32, top: usize, plan: &mut Plan) -> bool {
    if a & NOT_PLAIN != 0 {
        return false;
    }
    if a & ATTR_DIR == 0 {
        let size = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
        plan.bytes += size;
        plan.files.push(FileTask { src: src.to_string(), dst: dst.to_string(), size, top });
        return true;
    }
    plan.dirs.push((src.to_string(), dst.to_string(), a));
    let mut ok = true;
    let mut kids = Vec::new();
    crate::fs::for_each(src, |fd| {
        if fd.dwFileAttributes & NOT_PLAIN != 0 {
            ok = false;
            return false;
        }
        let name = crate::from_wide(&fd.cFileName);
        let size = ((fd.nFileSizeHigh as u64) << 32) | fd.nFileSizeLow as u64;
        kids.push((name, fd.dwFileAttributes, size));
        true
    });
    if !ok {
        return false;
    }
    for (name, ka, size) in kids {
        let (s, d) = (join(src, &name), join(dst, &name));
        if ka & ATTR_DIR != 0 {
            if !plan_tree(&s, &d, ka, top, plan) {
                return false;
            }
        } else {
            plan.bytes += size;
            plan.files.push(FileTask { src: s, dst: d, size, top });
        }
    }
    true
}

struct Shared<'a> {
    progress: &'a Progress,
    files_done: AtomicU64,
    bytes_done: AtomicU64,
    aborted: AtomicBool,
}

impl Shared<'_> {
    fn publish(&self) {
        let (f, b) = (self.files_done.load(Ordering::Relaxed), self.bytes_done.load(Ordering::Relaxed));
        let units = f + b / UNIT;
        self.progress.done.store(units.min(u32::MAX as u64) as u32, Ordering::Relaxed);
        self.progress.items_done.store(f, Ordering::Relaxed);
        self.progress.bytes_done.store(b, Ordering::Relaxed);
    }
    /// Wait while paused; true when cancelled.
    fn stop(&self) -> bool {
        while self.progress.paused.load(Ordering::Relaxed) && !self.progress.cancel.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let c = self.progress.cancel.load(Ordering::Relaxed);
        if c {
            self.aborted.store(true, Ordering::Relaxed);
        }
        c
    }
}

struct CallCtx<'a> {
    shared: &'a Shared<'a>,
    last: std::cell::Cell<i64>,
}

unsafe extern "system" fn on_progress(_total: i64, done: i64, _ss: i64, _sd: i64, _n: u32, _r: LPPROGRESS_ROUTINE_CALLBACK_REASON, _a: HANDLE, _b: HANDLE, data: *const core::ffi::c_void) -> COPYPROGRESSROUTINE_PROGRESS {
    let ctx = unsafe { &*(data as *const CallCtx) };
    let delta = done - ctx.last.get();
    ctx.last.set(done);
    if delta > 0 {
        ctx.shared.bytes_done.fetch_add(delta as u64, Ordering::Relaxed);
        ctx.shared.publish();
    }
    if ctx.shared.stop() {
        PROGRESS_CANCEL
    } else {
        PROGRESS_CONTINUE
    }
}

fn copy_file(t: &FileTask, shared: &Shared) -> Result<(), String> {
    let (s, d) = (long(&t.src), long(&t.dst));
    let flags = if t.size >= UNBUFFERED_FROM { COPY_FILE_NO_BUFFERING } else { COPYFILE_FLAGS(0) };
    let attempt = || {
        // Small files skip the callback: it costs more than the copy.
        if t.size < 4 * 1024 * 1024 {
            let r = unsafe { CopyFileExW(PCWSTR(s.as_ptr()), PCWSTR(d.as_ptr()), None, None, None, flags) };
            if r.is_ok() {
                shared.bytes_done.fetch_add(t.size, Ordering::Relaxed);
            }
            r
        } else {
            let ctx = CallCtx { shared, last: std::cell::Cell::new(0) };
            unsafe { CopyFileExW(PCWSTR(s.as_ptr()), PCWSTR(d.as_ptr()), Some(on_progress), Some(&ctx as *const _ as *const _), None, flags) }
        }
    };
    match attempt() {
        Ok(()) => Ok(()),
        // A read-only or hidden file being replaced: clear its attributes and try again.
        Err(e) if e.code().0 as u32 == 0x80070005 && attrs(&t.dst).is_some() => {
            unsafe {
                let _ = SetFileAttributesW(PCWSTR(d.as_ptr()), FILE_ATTRIBUTE_NORMAL);
            }
            attempt().map_err(|e| e.message())
        }
        Err(e) => Err(e.message()),
    }
}

fn threads_for(n: usize) -> usize {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    cores.clamp(2, 8).min(n.max(1))
}

/// Run `work` over `0..n` on a few threads. Returns per-index errors.
fn parallel(n: usize, shared: &Shared, work: impl Fn(usize) -> Result<(), String> + Sync) -> Vec<(usize, String)> {
    let next = AtomicUsize::new(0);
    let errors = Mutex::new(Vec::new());
    std::thread::scope(|sc| {
        for _ in 0..threads_for(n) {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n || shared.stop() {
                    break;
                }
                if let Err(e) = work(i) {
                    errors.lock().unwrap().push((i, e));
                }
                shared.files_done.fetch_add(1, Ordering::Relaxed);
                shared.publish();
            });
        }
    });
    errors.into_inner().unwrap()
}

fn set_dir_meta(src: &str, dst: &str, a: u32) {
    use std::os::windows::fs::OpenOptionsExt;
    if let Ok(m) = std::fs::metadata(src) {
        if let Ok(f) = std::fs::OpenOptions::new().access_mode(0x100).custom_flags(0x0200_0000).open(dst) {
            let mut t = std::fs::FileTimes::new();
            if let Ok(x) = m.modified() {
                t = t.set_modified(x);
            }
            if let Ok(x) = m.accessed() {
                t = t.set_accessed(x);
            }
            let _ = f.set_times(t);
        }
    }
    let keep = a & !(ATTR_DIR | 0x2000_0000);
    if keep != 0 {
        let w = long(dst);
        unsafe {
            let _ = SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(keep));
        }
    }
}

/// Copy the planned tree. Returns, per top-level item, the first error under it.
fn copy_plan(plan: &Plan, tops: usize, shared: &Shared) -> Vec<Option<String>> {
    let mut top_err: Vec<Option<String>> = vec![None; tops];
    for (_, d, _) in &plan.dirs {
        let w = long(d);
        unsafe {
            let _ = CreateDirectoryW(PCWSTR(w.as_ptr()), None);
        }
    }
    if let Ok(mut c) = shared.progress.current.lock() {
        *c = plan.files.first().map(|f| f.src.clone()).unwrap_or_default();
    }
    // Large files first, so the long copies overlap with the many small ones.
    let mut order: Vec<usize> = (0..plan.files.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(plan.files[i].size));
    let errs = parallel(order.len(), shared, |k| {
        let t = &plan.files[order[k]];
        if let Ok(mut c) = shared.progress.current.try_lock() {
            c.clone_from(&t.src);
        }
        copy_file(t, shared)
    });
    for (k, e) in errs {
        let t = &plan.files[order[k]];
        if shared.aborted.load(Ordering::Relaxed) && e.contains("aborted") {
            continue;
        }
        top_err[t.top].get_or_insert(format!("{}: {e}", t.src));
    }
    // Folder dates and attributes last (copying files into them changes the dates).
    for (s, d, a) in plan.dirs.iter().rev() {
        set_dir_meta(s, d, *a);
    }
    top_err
}

fn delete_tree(root: &str, shared: &Shared) -> Result<(), String> {
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    fn walk(p: &str, files: &mut Vec<String>, dirs: &mut Vec<String>) {
        dirs.push(p.to_string());
        crate::fs::for_each(p, |fd| {
            let path = join(p, &crate::from_wide(&fd.cFileName));
            if fd.dwFileAttributes & ATTR_DIR != 0 && fd.dwFileAttributes & 0x400 == 0 {
                walk(&path, files, dirs);
            } else {
                files.push(path);
            }
            true
        });
    }
    match attrs(root) {
        Some(a) if a & ATTR_DIR != 0 && a & 0x400 == 0 => walk(root, &mut files, &mut dirs),
        Some(_) => files.push(root.to_string()),
        None => return Ok(()),
    }
    let del = |p: &str| -> Result<(), String> {
        let w = long(p);
        unsafe {
            if DeleteFileW(PCWSTR(w.as_ptr())).is_ok() {
                return Ok(());
            }
            let _ = SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_ATTRIBUTE_NORMAL);
            DeleteFileW(PCWSTR(w.as_ptr())).map_err(|e| format!("{p}: {}", e.message()))
        }
    };
    let errs = parallel(files.len(), shared, |i| del(&files[i]));
    if let Some((_, e)) = errs.into_iter().next() {
        return Err(e);
    }
    if shared.aborted.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    for d in dirs.iter().rev() {
        let w = long(d);
        unsafe {
            if RemoveDirectoryW(PCWSTR(w.as_ptr())).is_err() {
                let _ = SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_ATTRIBUTE_DIRECTORY);
                RemoveDirectoryW(PCWSTR(w.as_ptr())).map_err(|e| format!("{d}: {}", e.message()))?;
            }
        }
    }
    Ok(())
}

/// Do `req` with Rivet's engine, or return `None` (nothing touched) when it should go to
/// IFileOperation.
pub fn run(req: &Request, progress: &Progress) -> Option<Outcome> {
    if std::env::var_os("RIVET_SHELL_COPY").is_some() || req.sources.is_empty() {
        return None;
    }
    let mut drives = Vec::new();
    let mut src_attrs = Vec::new();
    for s in &req.sources {
        drives.push(local_drive(s)?);
        let a = attrs(s)?;
        if a & NOT_PLAIN != 0 {
            return None;
        }
        src_attrs.push(a);
    }
    let shared = Shared { progress, files_done: AtomicU64::new(0), bytes_done: AtomicU64::new(0), aborted: AtomicBool::new(false) };
    let mut out = Outcome::default();
    match &req.kind {
        Kind::Copy | Kind::Move => {
            let dest = req.dest.as_deref()?;
            let dest_drive = local_drive(dest)?;
            let da = attrs(dest)?;
            if da & ATTR_DIR == 0 || da & NOT_PLAIN != 0 {
                return None;
            }
            let dl = format!("{}\\", dest.trim_end_matches('\\').to_lowercase());
            // Targets for each top-level item, settled before anything changes.
            let mut targets = Vec::new();
            for (s, &a) in req.sources.iter().zip(&src_attrs) {
                let sl = s.trim_end_matches('\\').to_lowercase();
                if dl.starts_with(&format!("{sl}\\")) {
                    return None; // into itself: the Shell explains why not
                }
                let mut t = join(dest, leaf(s));
                let same = t.eq_ignore_ascii_case(s);
                if same || (req.rename_on_collision && attrs(&t).is_some()) {
                    if req.kind == Kind::Move {
                        return None;
                    }
                    t = join(dest, &copy_name(dest, leaf(s), a & ATTR_DIR != 0));
                }
                targets.push(t);
            }
            let same_volume = drives.iter().all(|&d| d == dest_drive);
            if req.kind == Kind::Move && same_volume {
                // A rename per item. A folder onto an existing folder needs a merge: leave that to the Shell.
                for (t, &a) in targets.iter().zip(&src_attrs) {
                    if let Some(ta) = attrs(t) {
                        if ta & ATTR_DIR != 0 || a & ATTR_DIR != 0 {
                            return None;
                        }
                    }
                }
                progress.total.store(req.sources.len() as u32, Ordering::Relaxed);
                for (s, t) in req.sources.iter().zip(&targets) {
                    if shared.stop() {
                        break;
                    }
                    if let Ok(mut c) = progress.current.lock() {
                        *c = s.clone();
                    }
                    let (sw, tw) = (long(s), long(t));
                    let flags = if attrs(t).is_some() { MOVEFILE_REPLACE_EXISTING } else { MOVE_FILE_FLAGS(0) };
                    match unsafe { MoveFileExW(PCWSTR(sw.as_ptr()), PCWSTR(tw.as_ptr()), flags) } {
                        Ok(()) => out.completed.push((s.clone(), t.clone())),
                        Err(e) => out.failed.push((s.clone(), e.message())),
                    }
                    shared.files_done.fetch_add(1, Ordering::Relaxed);
                    shared.publish();
                }
            } else {
                let mut plan = Plan::default();
                for (i, ((s, t), &a)) in req.sources.iter().zip(&targets).zip(&src_attrs).enumerate() {
                    if !plan_tree(s, t, a, i, &mut plan) {
                        return None;
                    }
                }
                let units = plan.files.len() as u64 + plan.bytes / UNIT;
                progress.total.store(units.clamp(1, u32::MAX as u64) as u32, Ordering::Relaxed);
                progress.items_total.store(plan.files.len() as u64, Ordering::Relaxed);
                progress.bytes_total.store(plan.bytes, Ordering::Relaxed);
                let errs = copy_plan(&plan, req.sources.len(), &shared);
                for (i, (s, t)) in req.sources.iter().zip(&targets).enumerate() {
                    if shared.aborted.load(Ordering::Relaxed) {
                        break;
                    }
                    match &errs[i] {
                        Some(e) => out.failed.push((s.clone(), e.clone())),
                        None if req.kind == Kind::Move => match delete_tree(s, &shared) {
                            Ok(()) => out.completed.push((s.clone(), t.clone())),
                            Err(e) => out.failed.push((s.clone(), e)),
                        },
                        None => out.completed.push((s.clone(), t.clone())),
                    }
                }
            }
        }
        Kind::Delete => {
            // Links, junctions and cloud files anywhere inside go to the Shell.
            let mut check = Plan::default();
            for (i, (s, &a)) in req.sources.iter().zip(&src_attrs).enumerate() {
                if !plan_tree(s, s, a, i, &mut check) {
                    return None;
                }
            }
            progress.total.store(req.sources.len() as u32, Ordering::Relaxed);
            for s in &req.sources {
                if shared.stop() {
                    break;
                }
                if let Ok(mut c) = progress.current.lock() {
                    *c = s.clone();
                }
                match delete_tree(s, &shared) {
                    Ok(()) => out.completed.push((s.clone(), String::new())),
                    Err(e) if e == "Cancelled" => {}
                    Err(e) => out.failed.push((s.clone(), e)),
                }
            }
        }
        _ => return None,
    }
    out.aborted = shared.aborted.load(Ordering::Relaxed);
    progress.done.store(progress.total.load(Ordering::Relaxed), Ordering::Relaxed);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(n: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("rivet-fast-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn s(p: &std::path::Path) -> String {
        p.to_str().unwrap().to_string()
    }
    fn req(kind: Kind, src: Vec<String>, dest: Option<String>, rename: bool) -> Request {
        Request { kind, sources: src, dest, hwnd: 0, rename_on_collision: rename }
    }

    #[test]
    fn copy_move_delete_tree() {
        let d = tmp("a");
        let src = d.join("src");
        std::fs::create_dir_all(src.join("sub/deeper")).unwrap();
        for i in 0..50 {
            std::fs::write(src.join(format!("f{i}.txt")), format!("file {i}")).unwrap();
        }
        std::fs::write(src.join("sub/deeper/x.bin"), vec![7u8; 5_000_000]).unwrap();
        std::fs::write(src.join("sub/ro.txt"), b"ro").unwrap();
        let mut p = std::fs::metadata(src.join("sub/ro.txt")).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(src.join("sub/ro.txt"), p).unwrap();
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let pr = Progress::default();

        // copy
        let o = run(&req(Kind::Copy, vec![s(&src)], Some(s(&out)), false), &pr).expect("plain copy");
        assert!(o.failed.is_empty(), "{:?}", o.failed);
        assert_eq!(o.completed, vec![(s(&src), s(&out.join("src")))]);
        assert_eq!(std::fs::read(out.join("src/sub/deeper/x.bin")).unwrap().len(), 5_000_000);
        assert_eq!(std::fs::read_to_string(out.join("src/f49.txt")).unwrap(), "file 49");
        assert!(std::fs::metadata(out.join("src/sub/ro.txt")).unwrap().permissions().readonly());
        assert_eq!(pr.done.load(Ordering::Relaxed), pr.total.load(Ordering::Relaxed));

        // copy again over it (Replace), including the read-only file
        let o = run(&req(Kind::Copy, vec![s(&src)], Some(s(&out)), false), &Progress::default()).unwrap();
        assert!(o.failed.is_empty(), "{:?}", o.failed);

        // paste into the same folder: "src - Copy"
        let o = run(&req(Kind::Copy, vec![s(&src.join("f1.txt"))], Some(s(&src)), true), &Progress::default()).unwrap();
        assert_eq!(o.completed[0].1, s(&src.join("f1 - Copy.txt")));
        let o = run(&req(Kind::Copy, vec![s(&src.join("f1.txt"))], Some(s(&src)), true), &Progress::default()).unwrap();
        assert_eq!(o.completed[0].1, s(&src.join("f1 - Copy (2).txt")));

        // into itself goes to the Shell
        assert!(run(&req(Kind::Copy, vec![s(&src)], Some(s(&src.join("sub"))), false), &Progress::default()).is_none());

        // same-drive move is a rename
        let moved = d.join("moved");
        std::fs::create_dir_all(&moved).unwrap();
        let o = run(&req(Kind::Move, vec![s(&out.join("src"))], Some(s(&moved)), false), &Progress::default()).unwrap();
        assert!(o.failed.is_empty());
        assert!(moved.join("src/sub/deeper/x.bin").exists() && !out.join("src").exists());

        // a folder onto an existing folder needs a merge: Shell
        std::fs::create_dir_all(out.join("src")).unwrap();
        assert!(run(&req(Kind::Move, vec![s(&moved.join("src"))], Some(s(&out)), false), &Progress::default()).is_none());

        // permanent delete, read-only file included
        let o = run(&req(Kind::Delete, vec![s(&moved.join("src"))], None, false), &Progress::default()).unwrap();
        assert!(o.failed.is_empty(), "{:?}", o.failed);
        assert!(!moved.join("src").exists());

        let _ = std::process::Command::new("cmd").args(["/c", "attrib", "-r", "/s", &format!("{}\\*", s(&d))]).status();
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn links_go_to_the_shell() {
        let d = tmp("b");
        let target = d.join("target");
        std::fs::create_dir_all(&target).unwrap();
        let src = d.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let st = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &s(&src.join("j")), &s(&target)]).output().unwrap();
        assert!(st.status.success());
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        assert!(run(&req(Kind::Copy, vec![s(&src)], Some(s(&out)), false), &Progress::default()).is_none());
        assert!(run(&req(Kind::Delete, vec![s(&src.join("j"))], None, false), &Progress::default()).is_none());
        std::fs::remove_dir(src.join("j")).unwrap();
        std::fs::remove_dir_all(&d).unwrap();
    }
}
