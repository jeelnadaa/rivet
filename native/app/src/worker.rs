//! Background work and the message channel back to the UI thread.
//! Workers never touch UI state: they send a `Msg` and nudge the window with WM_APP_WAKE.

use rivet_core::Item;
use rivet_win::icons::Pixels;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_WAKE: u32 = WM_APP + 1;
pub const WM_APP_WATCH: u32 = WM_APP + 2;
pub const WM_APP_EDITKEY: u32 = WM_APP + 3;
pub const WM_APP_MODAL: u32 = WM_APP + 4;
pub const WM_APP_TESTKEY: u32 = WM_APP + 20;

pub enum Msg {
    CompareDone { token: u64, diffs: Vec<rivet_core::compare::Diff> },
    TermOutput(Option<Vec<u8>>),
    Alert { title: String, body: String },
    /// A background action finished: say so, and reload these files' thumbnails.
    Done { text: String, error: bool, refresh: Vec<String> },
    /// A folder's pop-up description.
    Tip { path: String, text: String },
    Mapped { remote: String, result: Result<char, String> },
    PropsSize { token: u64, size: (u64, u64, u64), done: bool },
    PropsDisk { token: u64, bytes: u64 },
    Probed { token: u64, result: Result<(String, Option<u64>, Option<String>), String> },
    Connected { path: String, label: String, ok: bool },
    Git { path: String, root: Option<String>, status: Option<rivet_core::git::Status> },
    RuleHit { rule: usize, path: String },
    Listed { token: u64, result: Result<Vec<Item>, String> },
    /// Items read so far from a folder that is still loading.
    Partial { token: u64, items: Vec<Item> },
    /// The Shell part of a context menu, built on the shell-menu thread.
    ShellReady { token: u64, extras: Vec<rivet_win::menu::Node>, apps: Vec<rivet_win::shell::AssocApp> },
    /// The shell-menu thread ran (or declined) the chosen command.
    ShellChosen { token: u64, choice: rivet_win::menu::Choice },
    /// Apps for the Open with dialog.
    Apps { token: u64, apps: Vec<rivet_win::extra::AppChoice> },
    /// A watched folder, listed again after a change.
    Relisted { token: u64, items: Vec<Item> },
    Icon { key: IconKey, px: Option<Pixels> },
    Search { token: u64, ev: rivet_win::search::Event },
    JobDone { id: u64, outcome: rivet_win::fileop::Outcome },
    ArchiveDone { id: u64, result: Result<String, String> },
    FolderSize { path: String, bytes: u64, files: u64, folders: u64 },
    Drives(Vec<rivet_win::fs::Drive>),
    /// Phones, cameras and other non-drive items in This PC.
    Devices(Vec<Item>),
    /// Windows asks this window (as a folder window) to show a folder, and maybe select an item.
    ShellOpen { folder: String, select: Option<String> },
    /// Display names for Shell paths (path, name).
    ShellNames(Vec<(String, String)>),
    Preview { path: String, text: Option<String> },
    Update(crate::updater::Event),
    TreeChildren { path: String, children: Vec<(String, String, bool)> },
    StorageProgress { token: u64, files: u64, bytes: u64, current: String },
    StorageDone { token: u64, root: Box<rivet_win::analyze::Node> },
    DupProgress { token: u64, current: String },
    DupDone { token: u64, sets: Vec<rivet_win::analyze::DupSet> },
}

static HWND_V: AtomicIsize = AtomicIsize::new(0);
static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();

pub fn init(hwnd: HWND) -> Receiver<Msg> {
    HWND_V.store(hwnd.0 as isize, Ordering::Relaxed);
    let (tx, rx) = channel();
    let _ = TX.set(Mutex::new(tx));
    rx
}

pub fn hwnd() -> HWND {
    HWND(HWND_V.load(Ordering::Relaxed) as *mut _)
}

pub fn post(m: Msg) {
    if let Some(tx) = TX.get() {
        let _ = tx.lock().unwrap().send(m);
        unsafe {
            let _ = PostMessageW(Some(hwnd()), WM_APP_WAKE, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(name.into()).spawn(move || {
        rivet_win::com_init_sta();
        f()
    });
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum IconKey {
    /// Generic icon by extension (or "<dir>" / "<file>") at a pixel size.
    Ext(String, u32),
    /// Icon specific to a file (exe, lnk, ico, drive, virtual folder).
    Own(String, u32),
    /// Thumbnail of a file.
    Thumb(String, u32),
    /// The icon of the app Rivet always opens an extension with: (extension, app id, size).
    App(String, String, u32),
}

struct Queue {
    stack: Mutex<Vec<IconKey>>,
    cv: Condvar,
}

/// Icon and thumbnail loader: newest requests first, so what is on screen loads before what
/// scrolled away. Two threads: one for icons (fast), one for thumbnails (slow handlers).
pub struct IconLoader {
    icons: Arc<Queue>,
    thumbs: Arc<Queue>,
    pending: HashSet<IconKey>,
}

fn worker(q: Arc<Queue>, thumbs: bool) {
    let mut index_cache: HashMap<(i32, u32), Option<Pixels>> = HashMap::new();
    loop {
        let key = {
            let mut s = q.stack.lock().unwrap();
            while s.is_empty() {
                s = q.cv.wait(s).unwrap();
            }
            s.pop().unwrap()
        };
        let px = match &key {
            IconKey::Thumb(p, s) => rivet_win::icons::thumbnail(p, *s, true),
            IconKey::Ext(e, s) => {
                let (probe, dir) = if e == "<dir>" { ("C:\\Windows".to_string(), true) } else { (format!("x.{e}"), false) };
                let idx = rivet_win::icons::icon_index(&probe, dir, true);
                index_cache.entry((idx, *s)).or_insert_with(|| rivet_win::icons::icon_pixels(idx, *s)).clone()
            }
            IconKey::App(ext, id, _) => match id.strip_prefix("exe:") {
                Some(exe) => rivet_win::extra::exe_icon(exe),
                // A registered handler: its icon as the Open with list shows it.
                None => rivet_win::extra::apps_for(&format!(r"C:\x.{ext}")).into_iter().find(|a| a.id == *id).and_then(|a| a.icon),
            },
            IconKey::Own(p, s) => {
                // Shell devices (a phone over USB) have no path the icon index understands:
                // ask the Shell item for its icon at any size.
                if (*s > 48 && !thumbs) || p.starts_with("::") {
                    rivet_win::icons::thumbnail(p, *s, false)
                } else {
                    let dir = rivet_win::fs::is_dir(p) || p.starts_with("shell:") || p.starts_with("::");
                    let idx = rivet_win::icons::icon_index(p, dir, false);
                    rivet_win::icons::icon_pixels(idx, *s)
                }
            }
        };
        post(Msg::Icon { key, px });
    }
}

impl IconLoader {
    pub fn new() -> IconLoader {
        let icons = Arc::new(Queue { stack: Mutex::new(Vec::new()), cv: Condvar::new() });
        let thumbs = Arc::new(Queue { stack: Mutex::new(Vec::new()), cv: Condvar::new() });
        let (a, b) = (icons.clone(), thumbs.clone());
        spawn("rivet-icons", move || worker(a, false));
        spawn("rivet-thumbs", move || worker(b, true));
        IconLoader { icons, thumbs, pending: HashSet::new() }
    }

    pub fn request(&mut self, key: IconKey) {
        if !self.pending.insert(key.clone()) {
            return;
        }
        let q = if matches!(key, IconKey::Thumb(..)) { &self.thumbs } else { &self.icons };
        let mut s = q.stack.lock().unwrap();
        s.push(key);
        if s.len() > 600 {
            let drop: Vec<IconKey> = s.drain(..200).collect();
            for k in drop {
                self.pending.remove(&k);
            }
        }
        q.cv.notify_one();
    }

    pub fn done(&mut self, key: &IconKey) {
        self.pending.remove(key);
    }

    pub fn clear_pending(&mut self) {
        self.icons.stack.lock().unwrap().clear();
        self.thumbs.stack.lock().unwrap().clear();
        self.pending.clear();
    }
}

/// Read the start of a text file for the preview pane (bounded, UTF-8 / UTF-16 aware).
pub fn read_preview(path: &str) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 64 * 1024];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    if buf.starts_with(&[0xFF, 0xFE]) {
        let u: Vec<u16> = buf[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return Some(String::from_utf16_lossy(&u));
    }
    let start = if buf.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
    let body = &buf[start..];
    // Binary check: NULs or many control characters mean "no text preview".
    let ctrl = body.iter().filter(|b| **b == 0 || (**b < 9) || (**b > 13 && **b < 32)).count();
    if body.contains(&0) || ctrl * 20 > body.len().max(1) {
        return None;
    }
    Some(String::from_utf8_lossy(body).into_owned())
}
