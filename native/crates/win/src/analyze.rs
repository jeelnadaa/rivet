//! Storage analysis: a size tree for the treemap, and duplicate files by content.

use crate::fs::for_each;
use crate::from_wide;
use rivet_core::names::join;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT};

/// Files kept per folder; the rest are summed into one "smaller files" node.
const KEEP_FILES: usize = 300;

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub files: u64,
    pub is_dir: bool,
    /// Several small files summed together (not a real item).
    pub rest: bool,
    pub children: Vec<Node>,
}

/// Scan `root` into a size tree (children largest first). `progress(files, bytes, current)` is
/// called now and then; cancellation returns what was scanned so far.
pub fn scan(root: &str, cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64, &str)) -> Node {
    let mut seen = (0u64, 0u64);
    let mut last = std::time::Instant::now();
    let name = rivet_core::names::leaf(root).to_string();
    scan_dir(root, name, cancel, progress, &mut seen, &mut last)
}

fn scan_dir(dir: &str, name: String, cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64, &str), seen: &mut (u64, u64), last: &mut std::time::Instant) -> Node {
    let mut node = Node { name, path: dir.to_string(), is_dir: true, ..Default::default() };
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    for_each(dir, |fd| {
        let n = from_wide(&fd.cFileName);
        if fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
            // Junctions and symlinks are not followed (no double counting, no loops).
            if fd.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 {
                dirs.push(n);
            }
        } else {
            let size = ((fd.nFileSizeHigh as u64) << 32) | fd.nFileSizeLow as u64;
            files.push(Node { path: join(dir, &n), name: n, size, files: 1, ..Default::default() });
        }
        !cancel.load(Ordering::Relaxed)
    });
    seen.0 += files.len() as u64;
    seen.1 += files.iter().map(|f| f.size).sum::<u64>();
    if last.elapsed().as_millis() > 150 {
        progress(seen.0, seen.1, dir);
        *last = std::time::Instant::now();
    }
    for d in dirs {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let p = join(dir, &d);
        node.children.push(scan_dir(&p, d, cancel, progress, seen, last));
    }
    files.sort_by(|a, b| b.size.cmp(&a.size));
    if files.len() > KEEP_FILES {
        let tail = files.split_off(KEEP_FILES);
        let size = tail.iter().map(|f| f.size).sum();
        files.push(Node { name: format!("{} smaller files", tail.len()), path: dir.to_string(), size, files: tail.len() as u64, rest: true, ..Default::default() });
    }
    node.children.extend(files);
    node.children.sort_by(|a, b| b.size.cmp(&a.size));
    node.size = node.children.iter().map(|c| c.size).sum();
    node.files = node.children.iter().map(|c| c.files).sum();
    node
}

#[derive(Clone, Debug)]
pub struct DupSet {
    pub size: u64,
    /// (path, modified FILETIME)
    pub files: Vec<(String, u64)>,
}

impl DupSet {
    /// Space freed by keeping one copy.
    pub fn wasted(&self) -> u64 {
        self.size * (self.files.len() as u64).saturating_sub(1)
    }
}

fn hash(path: &str, limit: Option<u64>) -> Option<[u8; 32]> {
    let f = std::fs::File::open(path).ok()?;
    let mut r: Box<dyn Read> = match limit {
        Some(l) => Box::new(f.take(l)),
        None => Box::new(f),
    };
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = r.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.finalize().into())
}

/// Files under `root` with identical contents (same size, then same SHA-256 of the first 64 KB,
/// then of the whole file). Files smaller than `min_size` are ignored. Largest waste first.
pub fn duplicates(root: &str, min_size: u64, cancel: &AtomicBool, progress: &mut dyn FnMut(&str)) -> Vec<DupSet> {
    let mut by_size: HashMap<u64, Vec<(String, u64)>> = HashMap::new();
    let mut stack = vec![root.to_string()];
    let mut last = std::time::Instant::now();
    while let Some(d) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Vec::new();
        }
        for_each(&d, |fd| {
            let n = from_wide(&fd.cFileName);
            if fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
                if fd.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 {
                    stack.push(join(&d, &n));
                }
            } else {
                let size = ((fd.nFileSizeHigh as u64) << 32) | fd.nFileSizeLow as u64;
                if size >= min_size.max(1) {
                    let m = ((fd.ftLastWriteTime.dwHighDateTime as u64) << 32) | fd.ftLastWriteTime.dwLowDateTime as u64;
                    by_size.entry(size).or_default().push((join(&d, &n), m));
                }
            }
            true
        });
        if last.elapsed().as_millis() > 150 {
            progress(&d);
            last = std::time::Instant::now();
        }
    }
    let mut out = Vec::new();
    for (size, group) in by_size.into_iter().filter(|(_, g)| g.len() > 1) {
        if cancel.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let mut by_head: HashMap<[u8; 32], Vec<(String, u64)>> = HashMap::new();
        for f in group {
            if let Some(h) = hash(&f.0, Some(64 * 1024)) {
                by_head.entry(h).or_default().push(f);
            }
        }
        for (_, g) in by_head.into_iter().filter(|(_, g)| g.len() > 1) {
            progress(&g[0].0);
            let groups: Vec<Vec<(String, u64)>> = if size <= 64 * 1024 {
                vec![g]
            } else {
                let mut full: HashMap<[u8; 32], Vec<(String, u64)>> = HashMap::new();
                for f in g {
                    if let Some(h) = hash(&f.0, None) {
                        full.entry(h).or_default().push(f);
                    }
                }
                full.into_values().collect()
            };
            for mut files in groups.into_iter().filter(|g| g.len() > 1) {
                files.sort_by(|a, b| b.1.cmp(&a.1)); // newest first
                out.push(DupSet { size, files });
            }
        }
    }
    out.sort_by(|a, b| b.wasted().cmp(&a.wasted()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_and_duplicates() {
        let d = std::env::temp_dir().join(format!("rivet-analyze-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a").join("b")).unwrap();
        let big = vec![7u8; 100_000];
        std::fs::write(d.join("one.bin"), &big).unwrap();
        std::fs::write(d.join("a").join("two.bin"), &big).unwrap();
        let mut other = big.clone();
        other[99_999] = 8; // same size and same head, different tail
        std::fs::write(d.join("a").join("b").join("three.bin"), &other).unwrap();
        std::fs::write(d.join("a").join("small.txt"), b"hi").unwrap();
        let root = d.to_str().unwrap();
        let t = scan(root, &AtomicBool::new(false), &mut |_, _, _| {});
        assert_eq!(t.size, 300_002);
        assert_eq!(t.files, 4);
        assert_eq!(t.children[0].name, "a"); // largest first
        let sets = duplicates(root, 1, &AtomicBool::new(false), &mut |_| {});
        assert_eq!(sets.len(), 1, "{sets:?}");
        assert_eq!(sets[0].files.len(), 2);
        assert_eq!(sets[0].wasted(), 100_000);
        let _ = std::fs::remove_dir_all(&d);
    }
}
