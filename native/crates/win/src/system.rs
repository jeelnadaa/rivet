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

fn delete_default(sub: &str) {
    let k = wide(&format!("Software\\Classes\\{sub}"));
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR::null());
    }
}

/// The "This PC / Home" object Win+E opens.
const WIN_E: &str = "CLSID\\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";

/// Is Rivet set to open folders (per user)?
pub fn is_default_file_manager() -> bool {
    get("Directory\\shell").as_deref() == Some("rivet")
}

/// Make Rivet open folders, drives and Win+E for this user, or undo it. Only the current
/// user's registry (HKCU) is touched; undoing restores File Explorer.
pub fn set_default_file_manager(on: bool, exe: &str) -> bool {
    if on {
        let cmd = format!("\"{exe}\" \"%1\"");
        let mut ok = true;
        for c in ["Directory", "Drive"] {
            ok &= set(&format!("{c}\\shell"), None, "rivet");
            ok &= set(&format!("{c}\\shell\\rivet"), None, "Open in Rivet");
            ok &= set(&format!("{c}\\shell\\rivet\\command"), None, &cmd);
        }
        ok &= set(&format!("{WIN_E}\\shell\\opennewwindow\\command"), None, &format!("\"{exe}\""));
        ok &= set(&format!("{WIN_E}\\shell\\opennewwindow\\command"), Some("DelegateExecute"), "");
        ok
    } else {
        for c in ["Directory", "Drive"] {
            if get(&format!("{c}\\shell")).as_deref() == Some("rivet") {
                delete_default(&format!("{c}\\shell"));
            }
            delete_tree(&format!("{c}\\shell\\rivet"));
        }
        delete_tree(WIN_E);
        true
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
