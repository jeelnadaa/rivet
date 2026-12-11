//! Integration with the rest of the system: Git working trees, and (when the user turns it on)
//! opening folders and Win+E in Rivet instead of File Explorer.

use crate::wide;
use std::os::windows::process::CommandExt;
use windows::core::PCWSTR;
use windows::Win32::System::Registry::*;

const NO_WINDOW: u32 = 0x0800_0000;

/// The folder holding `.git` at or above `path`.
pub fn git_root(path: &str) -> Option<String> {
    let mut p = std::path::PathBuf::from(path);
    loop {
        if p.join(".git").exists() {
            return Some(p.to_string_lossy().trim_end_matches('\\').to_string());
        }
        if !p.pop() {
            return None;
        }
    }
}

/// `git status` for the repository at `root`, or None when Git is not installed.
pub fn git_status(root: &str) -> Option<rivet_core::git::Status> {
    let out = std::process::Command::new("git")
        .args(["-C", root, "--no-optional-locks", "status", "--porcelain=v1", "-z", "--branch", "--untracked-files=normal"])
        .creation_flags(NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(rivet_core::git::parse(&String::from_utf8_lossy(&out.stdout)))
}

fn set(sub: &str, name: Option<&str>, value: &str) -> bool {
    let k = wide(&format!("Software\\Classes\\{sub}"));
    let n = name.map(wide);
    let v: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), n.as_ref().map(|n| PCWSTR(n.as_ptr())).unwrap_or(PCWSTR::null()), REG_SZ.0, Some(v.as_ptr() as *const _), (v.len() * 2) as u32).is_ok()
    }
}

fn get(sub: &str) -> Option<String> {
    let k = wide(&format!("Software\\Classes\\{sub}"));
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR::null(), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len)).ok().ok()?;
    }
    Some(crate::from_wide(&buf))
}

fn delete_tree(sub: &str) {
    let k = wide(&format!("Software\\Classes\\{sub}"));
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()));
        let _ = RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()));
    }
}

/// Delete a key only when it has no subkeys left (values go with it).
fn delete_if_empty(sub: &str) {
    let k = wide(&format!("Software\\Classes\\{sub}"));
    unsafe {
        let _ = RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()));
    }
}

fn get_named(sub: &str, name: &str) -> Option<String> {
    let k = wide(&format!("Software\\Classes\\{sub}"));
    let n = wide(name);
    let mut buf = vec![0u16; 256];
    let mut len = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len)).ok().ok()?;
    }
    Some(crate::from_wide(&buf))
}

fn delete_named(sub: &str, name: &str) {
    let k = wide(&format!(r"Software\Classes\{sub}"));
    let n = wide(name);
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()));
    }
}

fn delete_default(sub: &str) {
    let k = wide(&format!("Software\\Classes\\{sub}"));
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR::null());
    }
}

/// The "This PC / Home" object Win+E opens.
const WIN_E: &str = "CLSID\\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";

/// Is Rivet set to open folders (per user)?
/// The verb the default switch adds. It is separate from the installer's "Open in Rivet" entry
/// and passes `--from-shell`, so Rivet can tell "a folder was opened" from "the user picked
/// Open in Rivet" and hand folders opened inside File Explorer back to File Explorer.
const DEFAULT_VERB: &str = "rivetdefault";

pub fn is_default_file_manager() -> bool {
    get("Directory\\shell").is_some_and(|v| v.eq_ignore_ascii_case(DEFAULT_VERB) || v.eq_ignore_ascii_case("rivet"))
}

/// Versions before 0.4 made the installer's verb the default (so folders opened inside File
/// Explorer also went to Rivet). Move such a setup to the separate verb.
/// The exe is the one already registered, so a copy of Rivet run from elsewhere never takes
/// the registration over.
pub fn migrate_default_file_manager() {
    if !get("Directory\\shell").is_some_and(|v| v.eq_ignore_ascii_case("rivet")) {
        return;
    }
    let Some(cmd) = get("Directory\\shell\\rivet\\command") else { return };
    let Some(exe) = cmd.trim().strip_prefix('"').and_then(|c| c.split('"').next()).map(|e| e.to_string()) else { return };
    set_default_file_manager(false, &exe);
    set_default_file_manager(true, &exe);
}

/// Make Rivet open folders, drives and Win+E for this user, or undo it. Only the current
/// user's registry (HKCU) is touched; undoing restores File Explorer. Folders opened from
/// inside a File Explorer window still open there (see `hand_back_to_explorer`).
pub fn set_default_file_manager(on: bool, exe: &str) -> bool {
    // Older versions put the default on the installer's verb, marked with this value.
    const MARK: &str = "RivetDefaultSwitch";
    if on {
        let cmd = format!("\"{exe}\" --from-shell \"%1\"");
        let mut ok = true;
        for c in ["Directory", "Drive"] {
            let verb = format!("{c}\\shell\\{DEFAULT_VERB}");
            // Plain "Open", and never "Extended" or otherwise hidden: File Explorer skips a hidden
            // default verb and falls back to the next one (an app's "Play with ..." entry).
            ok &= set(&verb, None, "Open");
            delete_named(&verb, "Extended");
            ok &= set(&format!("{verb}\\command"), None, &cmd);
            ok &= set(&format!("{c}\\shell"), None, DEFAULT_VERB);
        }
        ok &= set(&format!("{WIN_E}\\shell\\opennewwindow\\command"), None, &format!("\"{exe}\""));
        ok &= set(&format!("{WIN_E}\\shell\\opennewwindow\\command"), Some("DelegateExecute"), "");
        ok
    } else {
        for c in ["Directory", "Drive"] {
            if get(&format!("{c}\\shell")).is_some_and(|v| v.eq_ignore_ascii_case(DEFAULT_VERB) || v.eq_ignore_ascii_case("rivet")) {
                delete_default(&format!("{c}\\shell"));
            }
            delete_tree(&format!("{c}\\shell\\{DEFAULT_VERB}"));
            let old = format!("{c}\\shell\\rivet");
            if get_named(&old, MARK).is_some() {
                delete_tree(&old);
            }
        }
        // Only what the switch added: the Win+E command, then its parents if nothing else is left.
        delete_tree(&format!("{WIN_E}\\shell\\opennewwindow"));
        delete_if_empty(&format!("{WIN_E}\\shell"));
        delete_if_empty(WIN_E);
        true
    }
}

/// When a folder was opened from inside a File Explorer window (double-click, Enter), send that
/// window to the folder instead of opening Rivet. Returns true when File Explorer took it.
pub fn hand_back_to_explorer(path: &str) -> bool {
    use windows::core::Interface;
    use windows::Win32::System::Com::{CoCreateInstance, IServiceProvider, CLSCTX_ALL};
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetClassNameW, GetForegroundWindow, GA_ROOT};
    unsafe {
        let fg = GetForegroundWindow();
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, &mut cls) as usize;
        let class = String::from_utf16_lossy(&cls[..n]);
        if class != "CabinetWClass" && class != "ExploreWClass" {
            return false; // the desktop, another app, Win+R: Rivet opens it
        }
        let Ok(windows) = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL) else { return false };
        let count = windows.Count().unwrap_or(0);
        for i in 0..count {
            let Ok(d) = windows.Item(&windows::Win32::System::Variant::VARIANT::from(i)) else { continue };
            let Ok(sp) = d.cast::<IServiceProvider>() else { continue };
            let Ok(sb) = sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser) else { continue };
            let Ok(h) = sb.GetWindow() else { continue };
            if GetAncestor(h, GA_ROOT) != fg {
                continue;
            }
            let w = wide(path);
            let pidl = ILCreateFromPathW(PCWSTR(w.as_ptr()));
            if pidl.is_null() {
                return false;
            }
            let ok = sb.BrowseObject(pidl, SBSP_SAMEBROWSER | SBSP_ABSOLUTE).is_ok();
            ILFree(Some(pidl));
            return ok;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_this_repository() {
        let here = std::env::current_dir().unwrap();
        let root = super::git_root(here.to_str().unwrap());
        assert!(root.is_some(), "the workspace is inside a git checkout");
        if let Some(s) = super::git_status(&root.unwrap()) {
            assert!(!s.branch.is_empty());
        }
    }
}
