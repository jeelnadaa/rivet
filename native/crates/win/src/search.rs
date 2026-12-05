//! Offline recursive search under a folder. Results stream back in batches; a newer search
//! cancels the older one through its flag (stale result cancellation).

use crate::fs::{item_from_find, Filter};
use crate::from_wide;
use rivet_core::query::Query;
use rivet_core::Item;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT};

pub enum Event {
    Batch(Vec<Item>),
    Progress { folders: u64, current: String },
    Done { folders: u64, cancelled: bool },
}

/// Run on the calling thread until done or cancelled.
pub fn run(root: &str, query: &Query, recursive: bool, filter: Filter, cancel: Arc<AtomicBool>, tx: Sender<Event>) {
    let now = crate::now_filetime();
    let mut stack = vec![root.to_string()];
    let mut batch = Vec::new();
    let mut folders = 0u64;
    let mut last = std::time::Instant::now();
    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(Event::Done { folders, cancelled: true });
            return;
        }
        folders += 1;
        crate::fs::for_each(&dir, |fd| {
            if !filter.allows(fd.dwFileAttributes) {
                return true;
            }
            let is_dir = fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
            if is_dir && recursive && fd.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 {
                stack.push(rivet_core::names::join(&dir, &from_wide(&fd.cFileName)));
            }
            let item = item_from_find(&dir, fd);
            if query.matches(&item, now) {
                batch.push(item);
            }
            !cancel.load(Ordering::Relaxed)
        });
        if last.elapsed().as_millis() > 120 || batch.len() > 500 {
            if !batch.is_empty() && tx.send(Event::Batch(std::mem::take(&mut batch))).is_err() {
                return;
            }
            let _ = tx.send(Event::Progress { folders, current: dir.clone() });
            last = std::time::Instant::now();
        }
    }
    if !batch.is_empty() {
        let _ = tx.send(Event::Batch(batch));
    }
    let _ = tx.send(Event::Done { folders, cancelled: false });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_nested() {
        let d = std::env::temp_dir().join(format!("rivet-search-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a").join("b")).unwrap();
        std::fs::write(d.join("a").join("b").join("Report 2026.pdf"), b"x").unwrap();
        std::fs::write(d.join("note.txt"), b"x").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let q = Query::parse("report ext:pdf", crate::now_filetime());
        run(d.to_str().unwrap(), &q, true, Filter::default(), Arc::new(AtomicBool::new(false)), tx);
        let mut found = Vec::new();
        for e in rx.iter() {
            if let Event::Batch(b) = e {
                found.extend(b);
            }
        }
        assert_eq!(found.len(), 1);
        assert!(found[0].path.ends_with("Report 2026.pdf"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
