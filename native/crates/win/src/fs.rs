//! Fast folder enumeration, drives and well-known folders.

use crate::{from_wide, take_pwstr, wide};
use rivet_core::item::attr;
use rivet_core::{Item, ItemKind};
use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::UI::Shell::*;

fn ft(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}

/// What a listing should include.
#[derive(Clone, Copy, Debug, Default)]
pub struct Filter {
    pub hidden: bool,
    pub protected: bool,
}

impl Filter {
    pub fn allows(&self, attributes: u32) -> bool {
        let hidden = attributes & attr::HIDDEN != 0;
        let system = attributes & attr::SYSTEM != 0;
        if hidden && system {
            return self.protected && self.hidden;
        }
        !hidden || self.hidden
    }
}

/// Long-path aware form of a folder path for FindFirstFileExW.
fn search_pattern(dir: &str) -> String {
    let d = dir.trim_end_matches('\\');
    let base = if d.len() + 2 >= 248 && !d.starts_with("\\\\?\\") {
        if let Some(unc) = d.strip_prefix("\\\\") {
            format!("\\\\?\\UNC\\{unc}")
        } else {
            format!("\\\\?\\{d}")
        }
    } else {
        d.to_string()
    };
    format!("{base}\\*")
}

pub fn item_from_find(dir: &str, fd: &WIN32_FIND_DATAW) -> Item {
    let name = from_wide(&fd.cFileName);
    let is_dir = fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    let b = name.as_bytes();
    let ends = |x: &[u8]| b.len() >= x.len() && b[b.len() - x.len()..].eq_ignore_ascii_case(x);
    let kind = if is_dir {
        ItemKind::Folder
    } else if ends(b".lnk") || ends(b".url") {
        ItemKind::Link
    } else {
        ItemKind::File
    };
    let path = rivet_core::names::join(dir, &name);
    let mut i = Item::new(name, path, kind);
    i.attributes = fd.dwFileAttributes;
    i.modified = ft(fd.ftLastWriteTime);
    i.created = ft(fd.ftCreationTime);
    i.accessed = ft(fd.ftLastAccessTime);
    if !is_dir {
        i.size = Some(((fd.nFileSizeHigh as u64) << 32) | fd.nFileSizeLow as u64);
    }
    i
}

/// List a folder. Returns the OS error on failure (access denied, missing, not ready).
pub fn list(dir: &str, filter: Filter) -> Result<Vec<Item>, windows::core::Error> {
    list_with(dir, filter, |_| {})
}

/// Like `list`, calling `partial` with what has been read so far every 4096 entries, so a slow
/// folder (a network share, a huge folder) can show items while the rest is still coming.
pub fn list_with(dir: &str, filter: Filter, mut partial: impl FnMut(&Vec<Item>)) -> Result<Vec<Item>, windows::core::Error> {
    let pat = wide(&search_pattern(dir));
    let mut fd = WIN32_FIND_DATAW::default();
    let h = unsafe { FindFirstFileExW(PCWSTR(pat.as_ptr()), FindExInfoBasic, &mut fd as *mut _ as *mut _, FindExSearchNameMatch, None, FIND_FIRST_EX_LARGE_FETCH) };
    let h = match h {
        Ok(h) => h,
        Err(e) if e.code() == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND.to_hresult() => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::with_capacity(256);
    loop {
        let n = &fd.cFileName;
        let dot = n[0] == b'.' as u16 && (n[1] == 0 || (n[1] == b'.' as u16 && n[2] == 0));
        if !dot && filter.allows(fd.dwFileAttributes) {
            out.push(item_from_find(dir, &fd));
            if out.len() % 4096 == 0 {
                partial(&out);
            }
        }
        if unsafe { FindNextFileW(h, &mut fd) }.is_err() {
            break;
        }
    }
    unsafe {
        let _ = FindClose(h);
    }
    Ok(out)
}

/// Iterate a folder without collecting (used by search and size calculation).
pub fn for_each(dir: &str, mut f: impl FnMut(&WIN32_FIND_DATAW) -> bool) {
    let pat = wide(&search_pattern(dir));
    let mut fd = WIN32_FIND_DATAW::default();
    let Ok(h) = (unsafe { FindFirstFileExW(PCWSTR(pat.as_ptr()), FindExInfoBasic, &mut fd as *mut _ as *mut _, FindExSearchNameMatch, None, FIND_FIRST_EX_LARGE_FETCH) }) else {
        return;
    };
    loop {
        let n = &fd.cFileName;
        let dot = n[0] == b'.' as u16 && (n[1] == 0 || (n[1] == b'.' as u16 && n[2] == 0));
        if !dot && !f(&fd) {
            break;
        }
        if unsafe { FindNextFileW(h, &mut fd) }.is_err() {
            break;
        }
    }
    unsafe {
        let _ = FindClose(h);
    }
}

pub fn attributes(path: &str) -> Option<u32> {
    let w = wide(path);
    let a = unsafe { GetFileAttributesW(PCWSTR(w.as_ptr())) };
    (a != INVALID_FILE_ATTRIBUTES).then_some(a)
}

pub fn exists(path: &str) -> bool {
    attributes(path).is_some()
}

pub fn is_dir(path: &str) -> bool {
    attributes(path).map(|a| a & FILE_ATTRIBUTE_DIRECTORY.0 != 0).unwrap_or(false)
}

pub fn stat(path: &str) -> Option<Item> {
    let w = wide(path);
    let mut data = WIN32_FILE_ATTRIBUTE_DATA::default();
    unsafe { GetFileAttributesExW(PCWSTR(w.as_ptr()), GetFileExInfoStandard, &mut data as *mut _ as *mut _) }.ok()?;
    let is_dir = data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    let name = rivet_core::names::leaf(path).to_string();
    let mut i = Item::new(name, path, if is_dir { ItemKind::Folder } else { ItemKind::File });
    i.attributes = data.dwFileAttributes;
    i.modified = ft(data.ftLastWriteTime);
    i.created = ft(data.ftCreationTime);
    i.accessed = ft(data.ftLastAccessTime);
    if !is_dir {
        i.size = Some(((data.nFileSizeHigh as u64) << 32) | data.nFileSizeLow as u64);
    }
    Some(i)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Optical,
    Ram,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct Drive {
    pub root: String,
    pub label: String,
    pub kind: DriveKind,
    pub free: u64,
    pub total: u64,
    pub filesystem: String,
    pub ready: bool,
}

impl Drive {
    /// "Local Disk (C:)" style label.
    pub fn display(&self) -> String {
        let letter = self.root.trim_end_matches('\\');
        let label = if !self.label.is_empty() {
            self.label.clone()
        } else {
            match self.kind {
                DriveKind::Fixed => "Local Disk".into(),
                DriveKind::Removable => "USB Drive".into(),
                DriveKind::Network => "Network Drive".into(),
                DriveKind::Optical => "DVD Drive".into(),
                DriveKind::Ram => "RAM Disk".into(),
                DriveKind::Unknown => "Drive".into(),
            }
        };
        format!("{label} ({letter})")
    }

    pub fn to_item(&self) -> Item {
        let mut i = Item::new(self.display(), self.root.clone(), ItemKind::Drive);
        if self.ready {
            i.capacity = Some((self.free, self.total));
        }
        i.type_name = Some(match self.kind {
            DriveKind::Fixed => "Local Disk",
            DriveKind::Removable => "Removable Disk",
            DriveKind::Network => "Network Drive",
            DriveKind::Optical => "CD Drive",
            DriveKind::Ram => "RAM Disk",
            DriveKind::Unknown => "Drive",
        }
        .into());
        i
    }
}

pub fn drive_info(root: &str) -> Drive {
    let w = wide(root);
    let kind = match unsafe { GetDriveTypeW(PCWSTR(w.as_ptr())) } {
        2 => DriveKind::Removable,
        3 => DriveKind::Fixed,
        4 => DriveKind::Network,
        5 => DriveKind::Optical,
        6 => DriveKind::Ram,
        _ => DriveKind::Unknown,
    };
    let mut label = [0u16; 261];
    let mut fsname = [0u16; 64];
    // Avoid spinning up empty optical or card readers: query volume info only once space is known.
    let (mut free, mut total) = (0u64, 0u64);
    let ready = unsafe { GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), Some(&mut free), Some(&mut total), None) }.is_ok();
    if ready {
        unsafe {
            let _ = GetVolumeInformationW(PCWSTR(w.as_ptr()), Some(&mut label), None, None, None, Some(&mut fsname));
        }
    }
    Drive { root: root.to_string(), label: from_wide(&label), kind, free, total, filesystem: from_wide(&fsname), ready }
}

pub fn drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let mut old = windows::Win32::System::Diagnostics::Debug::THREAD_ERROR_MODE(0);
    unsafe {
        // Suppress "There is no disk in the drive" popups while probing.
        let _ = windows::Win32::System::Diagnostics::Debug::SetThreadErrorMode(windows::Win32::System::Diagnostics::Debug::SEM_FAILCRITICALERRORS, Some(&mut old));
    }
    let v = (0..26).filter(|i| mask & (1 << i) != 0).map(|i| drive_info(&format!("{}:\\", (b'A' + i as u8) as char))).collect();
    unsafe {
        let _ = windows::Win32::System::Diagnostics::Debug::SetThreadErrorMode(old, None);
    }
    v
}

pub fn known_folder(id: &GUID) -> Option<String> {
    unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok().map(take_pwstr).filter(|s| !s.is_empty())
}

pub struct Known {
    pub label: &'static str,
    pub path: String,
    pub icon: &'static str,
}

/// Desktop, Downloads, Documents, Pictures, Music, Videos as shown under Home and This PC.
pub fn user_folders() -> Vec<Known> {
    let ids: [(&str, GUID, &str); 6] = [
        ("Desktop", FOLDERID_Desktop, "desktop"),
        ("Downloads", FOLDERID_Downloads, "download"),
        ("Documents", FOLDERID_Documents, "doc"),
        ("Pictures", FOLDERID_Pictures, "image"),
        ("Music", FOLDERID_Music, "music"),
        ("Videos", FOLDERID_Videos, "video"),
    ];
    ids.iter().filter_map(|(l, g, i)| known_folder(g).map(|p| Known { label: l, path: p, icon: i })).collect()
}

pub fn downloads() -> String {
    known_folder(&FOLDERID_Downloads).unwrap_or_else(|| "C:\\".into())
}

pub fn profile() -> String {
    known_folder(&FOLDERID_Profile).unwrap_or_else(|| "C:\\".into())
}

/// Expand %VARS% in a typed address.
pub fn expand_env(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let w = wide(s);
    let mut buf = vec![0u16; 32768];
    let n = unsafe { windows::Win32::System::Environment::ExpandEnvironmentStringsW(PCWSTR(w.as_ptr()), Some(&mut buf)) };
    if n == 0 {
        s.to_string()
    } else {
        from_wide(&buf)
    }
}

/// Folder size by walking (for Properties and the inspector). `cancel` is polled.
pub fn folder_size(dir: &str, cancel: &std::sync::atomic::AtomicBool) -> (u64, u64, u64) {
    let (mut bytes, mut files, mut folders) = (0u64, 0u64, 0u64);
    let mut stack = vec![dir.to_string()];
    while let Some(d) = stack.pop() {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        for_each(&d, |fd| {
            let name = from_wide(&fd.cFileName);
            if fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
                folders += 1;
                if fd.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 {
                    stack.push(rivet_core::names::join(&d, &name));
                }
            } else {
                files += 1;
                bytes += ((fd.nFileSizeHigh as u64) << 32) | fd.nFileSizeLow as u64;
            }
            true
        });
    }
    (bytes, files, folders)
}

/// Create a folder directly (used for new folders when no undo record is wanted).
pub fn create_dir(path: &str) -> windows::core::Result<()> {
    let w = wide(path);
    unsafe { CreateDirectoryW(PCWSTR(w.as_ptr()), None) }
}

pub fn handle_valid(h: HANDLE) -> bool {
    !h.is_invalid() && !h.0.is_null()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_temp() {
        let d = std::env::temp_dir().join(format!("rivet-fs-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("a.txt"), b"12345").unwrap();
        let items = list(d.to_str().unwrap(), Filter::default()).unwrap();
        assert_eq!(items.len(), 2);
        let a = items.iter().find(|i| i.name == "a.txt").unwrap();
        assert_eq!(a.size, Some(5));
        assert!(a.modified > 0);
        assert!(items.iter().any(|i| i.name == "sub" && i.kind == ItemKind::Folder));
        assert!(!drives().is_empty());
        assert!(known_folder(&FOLDERID_Profile).is_some());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn filter_rules() {
        let f = Filter { hidden: true, protected: false };
        assert!(f.allows(attr::HIDDEN));
        assert!(!f.allows(attr::HIDDEN | attr::SYSTEM));
        assert!(f.allows(attr::SYSTEM));
        assert!(!Filter::default().allows(attr::HIDDEN));
    }
}

/// Absolute, long-name form of a path: resolves `.`/`..` and 8.3 short names
/// (`C:\Users\SOLARQ~1` becomes `C:\Users\solarquack`). Unknown parts are kept as typed.
pub fn normalize(p: &str) -> String {
    let w = wide(p);
    let mut buf = vec![0u16; 32768];
    let n = unsafe { GetFullPathNameW(PCWSTR(w.as_ptr()), Some(&mut buf), None) } as usize;
    let full = if n > 0 && n < buf.len() { String::from_utf16_lossy(&buf[..n]) } else { p.to_string() };
    let fw = wide(&full);
    let n = unsafe { GetLongPathNameW(PCWSTR(fw.as_ptr()), Some(&mut buf)) } as usize;
    let mut out = if n > 0 && n < buf.len() { String::from_utf16_lossy(&buf[..n]) } else { full };
    if out.len() > 3 && out.ends_with('\\') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod normalize_tests {
    #[test]
    fn resolves_dots() {
        assert_eq!(super::normalize(r"C:\Windows\System32\.."), r"C:\Windows");
        assert_eq!(super::normalize(r"C:\"), r"C:\");
    }
}

/// Set a file's attribute bits (read-only, hidden, ...). Directory and other read-only bits are
/// ignored by Windows.
pub fn set_attributes(path: &str, attributes: u32) -> bool {
    let w = wide(path);
    unsafe { SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(attributes & !FILE_ATTRIBUTE_DIRECTORY.0)).is_ok() }
}
