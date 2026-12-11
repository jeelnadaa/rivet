//! Downloads from a URL, network locations, and plugins (user-defined actions).

use crate::app::{App, Job, OverlayKind};
use crate::worker::{self, post, Msg};
use rivet_core::names;
use rivet_core::plugins;
use rivet_win::fileop::{Kind as OpKind, Progress};
use rivet_win::menu::Entry;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub const MENU_PLUGIN: u32 = 900;
pub const MAX_PLUGINS: u32 = 64;

pub fn plugins_dir() -> PathBuf {
    crate::app::settings_path().with_file_name("plugins")
}

const README: &str = "Rivet plugins\r\n\r\nEvery .json file in this folder adds actions to Rivet's context menu and command palette.\r\nRename example.json.disabled to example.json to try the examples, then edit them.\r\n\r\nFields:\r\n  name        what the menu shows\r\n  command     the program to run (a full path, or a name found on PATH)\r\n  args        arguments; placeholders {path} (once per selected item), {paths} (all selected items),\r\n              {folder} (the open folder), {name} (the item's file name)\r\n  for         any, files, folders or background (the empty-space menu)\r\n  extensions  only for these file types, e.g. [\"png\", \"jpg\"]\r\n  wait        true to refresh the folder when the program finishes\r\n\r\nPlugins only run when you choose them. Use Settings > Plugins > Reload after editing.\r\n";

/// Find `cmd` on PATH (with PATHEXT) unless it is already a path.
fn resolve_command(cmd: &str) -> PathBuf {
    let p = PathBuf::from(cmd);
    if p.is_absolute() || cmd.contains('\\') {
        return p;
    }
    let exts: Vec<String> = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into()).split(';').map(|s| s.to_lowercase()).collect();
    let has_ext = p.extension().is_some();
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) {
            if has_ext && d.join(cmd).is_file() {
                return d.join(cmd);
            }
            for e in &exts {
                let c = d.join(format!("{cmd}{e}"));
                if c.is_file() {
                    return c;
                }
            }
        }
    }
    p
}

/// `https://host:port/path` -> the Windows WebDAV UNC path `\\host@SSL@port\DavWWWRoot\path`.
pub fn webdav_unc(url: &str) -> Option<String> {
    let (ssl, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else {
        (false, url.strip_prefix("http://")?)
    };
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, ""),
    };
    if hostport.is_empty() {
        return None;
    }
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => (h, Some(p)),
        _ => (hostport, None),
    };
    let mut s = format!("\\\\{host}");
    if ssl {
        s.push_str("@SSL");
    }
    if let Some(p) = port {
        s.push('@');
        s.push_str(p);
    }
    s.push_str("\\DavWWWRoot");
    for seg in path.split('/').filter(|s| !s.is_empty()) {
        s.push('\\');
        s.push_str(seg);
    }
    Some(s)
}

impl App {
    // ---------- plugins ----------

    pub fn load_plugins(&mut self) {
        let dir = plugins_dir();
        if !dir.exists() {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("README.txt"), README);
            let _ = std::fs::write(dir.join("example.json.disabled"), plugins::EXAMPLE);
        }
        let mut list = Vec::new();
        let mut errors = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case("json")).unwrap_or(false)).collect();
            files.sort();
            for f in files {
                let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
                match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| plugins::parse(&t, &name)) {
                    Ok(mut v) => list.append(&mut v),
                    Err(e) => errors.push(e),
                }
            }
        }
        list.truncate(MAX_PLUGINS as usize);
        self.plugins = list;
        self.plugin_errors = errors;
    }

    fn plugin_selection(&self) -> Vec<(String, bool)> {
        self.selected_paths().into_iter().filter(|p| Self::is_fs_path(p)).map(|p| {
            let d = rivet_win::fs::is_dir(&p);
            (p, d)
        }).collect()
    }

    /// Menu entries for the plugins that apply to `paths` (empty = the background menu).
    pub fn plugin_entries(&self, paths: &[String]) -> Vec<Entry> {
        let items: Vec<(String, bool)> = paths.iter().map(|p| (p.clone(), rivet_win::fs::is_dir(p))).collect();
        if !Self::is_fs_path(&self.cur_path()) {
            return Vec::new();
        }
        let hits: Vec<Entry> = self.plugins.iter().enumerate().filter(|(_, p)| p.applies_to(&items)).map(|(i, p)| Entry::item(MENU_PLUGIN + i as u32, p.name.clone())).collect();
        match hits.len() {
            0 => Vec::new(),
            1..=3 => {
                let mut v = vec![Entry::Separator];
                v.extend(hits);
                v
            }
            _ => vec![Entry::Separator, Entry::Sub { text: "Plugins".into(), items: hits }],
        }
    }

    pub fn plugin_menu(&mut self, id: u32) -> bool {
        if !(MENU_PLUGIN..MENU_PLUGIN + MAX_PLUGINS).contains(&id) {
            return false;
        }
        self.run_plugin((id - MENU_PLUGIN) as usize);
        true
    }

    pub fn run_plugin(&mut self, i: usize) {
        let Some(p) = self.plugins.get(i).cloned() else { return };
        let sel = self.plugin_selection();
        let folder = self.cur_path();
        if !p.applies_to(&sel) {
            self.toast(format!("\u{201C}{}\u{201D} doesn't apply to the selection.", p.name), true);
            return;
        }
        let paths: Vec<String> = sel.into_iter().map(|s| s.0).collect();
        let runs = p.invocations(&paths, &folder);
        let exe = resolve_command(&p.command);
        let name = p.name.clone();
        let wait = p.wait;
        worker::spawn("rivet-plugin", move || {
            let mut failed = None;
            let mut children = Vec::new();
            for args in runs {
                // A console of its own for console programs; GUI programs ignore it.
                match std::process::Command::new(&exe).args(&args).current_dir(&folder).creation_flags(0x0000_0010).spawn() {
                    Ok(c) => children.push(c),
                    Err(e) => {
                        failed = Some(format!("Couldn't run {}: {e}", p.command));
                        break;
                    }
                }
            }
            if let Some(e) = failed {
                post(Msg::ArchiveDone { id: u64::MAX - 1, result: Err(e) });
            } else if wait {
                let ok = children.iter_mut().all(|c| c.wait().map(|s| s.success()).unwrap_or(false));
                post(Msg::ArchiveDone { id: u64::MAX - 1, result: if ok { Ok(format!("{name} finished")) } else { Err(format!("{name} reported an error")) } });
            }
        });
    }

    // ---------- downloads ----------

    pub fn open_download(&mut self) {
        self.open_overlay(OverlayKind::Download);
        if let Some(t) = rivet_win::clip::get_text(self.hwnd) {
            let t = t.trim();
            if (t.starts_with("http://") || t.starts_with("https://")) && !t.contains(char::is_whitespace) {
                crate::edits::set_text(self.edits.field, t);
                crate::edits::focus_select_all(self.edits.field);
            }
        }
    }

    /// Download `url` into `dir` (as `name` when given) as a transfer job; downloaded files
    /// are marked as coming from the internet, as browsers do.
    pub fn start_download_to(&mut self, url: &str, dir: &str, name: Option<String>, extract: bool) {
        let url = url.trim().to_string();
        let dir = dir.to_string();
        let id = self.next_token;
        self.next_token += 1;
        let progress = Arc::new(Progress::default());
        let guess = name.clone().unwrap_or_else(|| rivet_update::fetch::name_from_url(&url));
        *progress.current.lock().unwrap() = guess.clone();
        self.jobs.push(Job { id, label: format!("Downloading {guess}"), progress: progress.clone(), started: std::time::Instant::now(), finished: None, kind: OpKind::Copy, sources: vec![url.clone()], dest: Some(dir.clone()), cut_paste: false, record: false });
        worker::spawn("rivet-download", move || {
            let p2 = progress.clone();
            let r = rivet_update::fetch::fetch_as(&url, std::path::Path::new(&dir), name.as_deref(), &mut |d, t, name| {
                // Progress counts in KiB so large files fit.
                p2.total.store((t / 1024).min(u32::MAX as u64) as u32, Ordering::Relaxed);
                p2.done.store((d / 1024).min(u32::MAX as u64) as u32, Ordering::Relaxed);
                if let Ok(mut c) = p2.current.lock() {
                    if *c != name {
                        *c = name.to_string();
                    }
                }
                while p2.paused.load(Ordering::Relaxed) && !p2.cancel.load(Ordering::Relaxed) {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                !p2.cancel.load(Ordering::Relaxed)
            });
            let r = r.map(|p| {
                let host = url.split("://").nth(1).unwrap_or("").split('/').next().unwrap_or("");
                let scheme = url.split("://").next().unwrap_or("https");
                let _ = std::fs::write(format!("{}:Zone.Identifier", p.display()), format!("[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl={scheme}://{host}/\r\nHostUrl={url}\r\n"));
                p
            });
            let r = match r {
                Ok(p) if extract => {
                    let dest = rivet_archive::default_destination(&p);
                    match rivet_archive::extract(&p, &dest, false, Default::default(), &mut |_, _, _| true) {
                        Ok(_) => Ok(dest.to_string_lossy().into_owned()),
                        Err(e) => Err(format!("Downloaded, but couldn't extract: {e}")),
                    }
                }
                Ok(p) => Ok(p.to_string_lossy().into_owned()),
                Err(e) => Err(e),
            };
            post(Msg::ArchiveDone { id, result: r });
        });
        self.jobs_open = true;
        self.invalidate();
    }

    // ---------- network locations ----------

    pub fn connect_location(&mut self, input: &str) {
        let s = input.trim().trim_end_matches(['/', '\\']);
        let lower = s.to_lowercase();
        let path = if s.starts_with("\\\\") {
            Some(s.to_string())
        } else if lower.starts_with("http://") || lower.starts_with("https://") {
            webdav_unc(s)
        } else if lower.starts_with("smb://") {
            Some(format!("\\\\{}", s[6..].replace('/', "\\")))
        } else {
            None
        };
        let Some(path) = path else {
            let scheme = lower.split("://").next().unwrap_or("").to_uppercase();
            if lower.contains("://") {
                self.toast(format!("{scheme} locations aren't supported. Use \\\\server\\share, smb:// or a WebDAV https:// address."), true);
            } else {
                self.toast("Enter \\\\server\\share, smb://server/share or a WebDAV https:// address.", true);
            }
            return;
        };
        let label = names::leaf(&path).to_string();
        let probe = path.clone();
        // Reaching a server can take a while (and Windows may ask for a password): do it off
        // the UI thread, then go there and pin it.
        worker::spawn("rivet-connect", move || {
            let ok = std::path::Path::new(&probe).is_dir();
            post(Msg::Connected { path: probe, label, ok });
        });
        self.toast(format!("Connecting to {path}\u{2026}"), false);
    }

    pub fn on_connected(&mut self, path: String, label: String, ok: bool) {
        if !ok {
            self.toast(format!("Couldn't reach {path}. Check the address and that you're on the right network."), true);
            return;
        }
        if !self.settings.is_pinned(&path) {
            self.settings.toggle_pin(&path, &label);
            self.settings_dirty = true;
            self.rebuild_nav();
        }
        self.navigate(&path);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn webdav() {
        assert_eq!(super::webdav_unc("https://dav.example.com/remote.php/webdav").as_deref(), Some("\\\\dav.example.com@SSL\\DavWWWRoot\\remote.php\\webdav"));
        assert_eq!(super::webdav_unc("http://nas:5005/").as_deref(), Some("\\\\nas@5005\\DavWWWRoot"));
        assert_eq!(super::webdav_unc("ftp://x"), None);
    }
}
