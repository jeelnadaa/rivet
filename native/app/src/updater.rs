//! Auto-update flow: check GitHub Releases at most daily, download and verify in the background,
//! then install on restart (button) or silently when Rivet closes.

use crate::worker::{post, spawn, Msg};
use rivet_update::{Check, Manifest};
use std::path::PathBuf;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub enum Event {
    Checked { manual: bool, result: Result<Check, String> },
    Progress(u64, u64),
    Downloaded(Result<PathBuf, String>),
}

#[derive(Clone, Debug, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    UpToDate(String),
    Downloading { version: String, done: u64, total: u64 },
    Ready(Manifest, PathBuf),
    Failed(String),
}

impl State {
    pub fn label(&self) -> String {
        match self {
            State::Idle => format!("Rivet {VERSION}"),
            State::Checking => "Checking for updates…".into(),
            State::UpToDate(v) => format!("Rivet {VERSION} is up to date (latest {v})."),
            State::Downloading { version, done, total } => {
                let pct = if *total > 0 { done * 100 / total } else { 0 };
                format!("Downloading Rivet {version}… {pct}%")
            }
            State::Ready(m, _) => format!("Rivet {} is ready. Restart to update.", m.version),
            State::Failed(e) => format!("Update check failed: {e}"),
        }
    }
}

pub fn check(manual: bool, prerelease: bool) {
    spawn("rivet-update-check", move || {
        let r = rivet_update::check(VERSION, prerelease).map_err(|e| e.to_string());
        post(Msg::Update(Event::Checked { manual, result: r }));
    });
}

pub fn download(m: Manifest) {
    spawn("rivet-update-download", move || {
        let dir = rivet_update::updates_dir();
        let mut last = std::time::Instant::now();
        let r = rivet_update::download(&m, &dir, &mut |d, t| {
            if last.elapsed().as_millis() > 250 {
                last = std::time::Instant::now();
                post(Msg::Update(Event::Progress(d, t)));
            }
            true
        });
        if let Ok(p) = &r {
            rivet_update::clean_old(&dir, &p.file_name().unwrap_or_default().to_string_lossy());
        }
        post(Msg::Update(Event::Downloaded(r.map_err(|e| e.to_string()))));
    });
}

/// Hand the verified installer to msiexec. With `relaunch`, Rivet starts again afterwards.
pub fn install(msi: &std::path::Path, relaunch: bool) -> bool {
    let exe = std::env::current_exe().ok();
    rivet_update::install_and_relaunch(msi, if relaunch { exe.as_deref() } else { None }).is_ok()
}
