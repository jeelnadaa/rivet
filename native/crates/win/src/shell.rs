//! Shell integration: open, Open with, Properties, type names, shortcuts, terminal, virtual
//! folders (Recycle Bin, Network, Libraries) and shell item helpers.

use crate::{from_wide, take_pwstr, wide};
use rivet_core::{Item, ItemKind};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Virtual locations Rivet shows itself or through the Shell namespace.
pub const HOME: &str = "rivet:home";
pub const THIS_PC: &str = "rivet:thispc";
pub const RECYCLE_BIN: &str = "shell:::{645FF040-5081-101B-9F08-00AA002F954E}";
pub const NETWORK: &str = "shell:::{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}";
pub const LIBRARIES: &str = "shell:::{031E4825-7B94-4dc3-B131-E946B44C8DD5}";

pub fn is_virtual(path: &str) -> bool {
    path.starts_with("rivet:") || path.starts_with("shell:") || path.starts_with("::")
}

pub fn virtual_label(path: &str) -> Option<&'static str> {
    match path {
        HOME => Some("Home"),
        THIS_PC => Some("This PC"),
        RECYCLE_BIN => Some("Recycle Bin"),
        NETWORK => Some("Network"),
        LIBRARIES => Some("Libraries"),
        _ => None,
    }
}

thread_local! {
    static TYPES: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

/// Friendly type name for an extension ("Text Document"), cached per extension.
pub fn type_name(item: &Item) -> String {
    if let Some(t) = &item.type_name {
        return t.clone();
    }
    match item.kind {
        ItemKind::Folder => return "File folder".into(),
        ItemKind::Drive => return "Local Disk".into(),
        ItemKind::Virtual => return "System Folder".into(),
        _ => {}
    }
    let ext = item.extension();
    if let Some(t) = TYPES.with(|c| c.borrow().get(&ext).cloned()) {
        return t;
    }
    let probe = if ext.is_empty() { "file".to_string() } else { format!("x.{ext}") };
    let w = wide(&probe);
    let mut info = SHFILEINFOW::default();
    let ok = unsafe { SHGetFileInfoW(PCWSTR(w.as_ptr()), FILE_ATTRIBUTE_NORMAL, Some(&mut info), std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES) };
    let mut t = if ok != 0 { from_wide(&info.szTypeName) } else { String::new() };
    if t.is_empty() {
        t = if ext.is_empty() { "File".into() } else { format!("{} File", ext.to_uppercase()) };
    }
    TYPES.with(|c| c.borrow_mut().insert(ext, t.clone()));
    t
}

fn exec(hwnd: HWND, verb: Option<&str>, file: &str, params: Option<&str>, dir: Option<&str>, mask: u32) -> windows::core::Result<()> {
    let f = wide(file);
    let v = verb.map(wide);
    let p = params.map(wide);
    let d = dir.map(wide);
    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: mask,
        hwnd,
        lpVerb: v.as_ref().map(|v| PCWSTR(v.as_ptr())).unwrap_or(PCWSTR::null()),
        lpFile: PCWSTR(f.as_ptr()),
        lpParameters: p.as_ref().map(|v| PCWSTR(v.as_ptr())).unwrap_or(PCWSTR::null()),
        lpDirectory: d.as_ref().map(|v| PCWSTR(v.as_ptr())).unwrap_or(PCWSTR::null()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut sei) }
}

/// Open a file with its default handler (Enter / double-click).
pub fn open(hwnd: HWND, path: &str) -> windows::core::Result<()> {
    let dir = rivet_core::names::parent(path);
    exec(hwnd, None, path, None, dir.as_deref(), SEE_MASK_INVOKEIDLIST)
}

/// Start a program (on PATH or registered in App Paths) with arguments, as the Run box does.
pub fn run(hwnd: HWND, file: &str, params: Option<&str>, dir: Option<&str>) -> windows::core::Result<()> {
    exec(hwnd, None, file, params, dir, 0)
}

/// Run a verb such as "runas", "edit", "print".
pub fn verb(hwnd: HWND, path: &str, verb: &str) -> windows::core::Result<()> {
    exec(hwnd, Some(verb), path, None, None, SEE_MASK_INVOKEIDLIST)
}

pub fn open_with(hwnd: HWND, path: &str) -> windows::core::Result<()> {
    let w = wide(path);
    let info = OPENASINFO { pcszFile: PCWSTR(w.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC };
    unsafe { SHOpenWithDialog(Some(hwnd), &info) }
}

/// The Windows Properties sheet. Multiple files open one combined sheet through a data object.
pub fn properties(hwnd: HWND, paths: &[String]) -> windows::core::Result<()> {
    if paths.len() == 1 {
        let w = wide(&paths[0]);
        let ok = unsafe { SHObjectProperties(Some(hwnd), SHOP_FILEPATH, PCWSTR(w.as_ptr()), PCWSTR::null()) };
        return if ok.as_bool() { Ok(()) } else { Err(windows::core::Error::from_thread()) };
    }
    let pidls = Pidls::parse(paths)?;
    let dobj: IDataObject = unsafe { SHCreateDataObject(None, Some(&pidls.ptrs()), None)? };
    unsafe { SHMultiFileProperties(&dobj, 0) }
}

/// Open Windows Terminal (or the configured terminal) in a folder.
pub fn open_terminal(dir: &str, terminal: &str) -> windows::core::Result<()> {
    let params = if terminal.to_lowercase().contains("wt") { format!("-d \"{dir}\"") } else { String::new() };
    exec(HWND::default(), None, terminal, Some(&params), Some(dir), 0).or_else(|_| exec(HWND::default(), None, "powershell.exe", Some("-NoExit"), Some(dir), 0))
}

static REVEALED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Rivet itself asked File Explorer to show an item in the last few seconds (that window is
/// meant to be File Explorer and is never moved to Rivet).
pub fn revealed_recently() -> bool {
    REVEALED.lock().ok().and_then(|t| *t).is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(5))
}

/// Show an item selected in File Explorer (the "escape hatch" for anything Rivet does not cover).
pub fn reveal_in_explorer(path: &str) -> windows::core::Result<()> {
    if let Ok(mut t) = REVEALED.lock() {
        *t = Some(std::time::Instant::now());
    }
    exec(HWND::default(), None, "explorer.exe", Some(&format!("/select,\"{path}\"")), None, 0)
}

pub fn open_url(url: &str) -> windows::core::Result<()> {
    exec(HWND::default(), None, url, None, None, 0)
}

/// Create a .lnk next to `target` or at `link`.
pub fn create_shortcut(target: &str, link: &str) -> windows::core::Result<()> {
    unsafe {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let t = wide(target);
        sl.SetPath(PCWSTR(t.as_ptr()))?;
        if let Some(p) = rivet_core::names::parent(target) {
            let d = wide(&p);
            sl.SetWorkingDirectory(PCWSTR(d.as_ptr()))?;
        }
        let pf: IPersistFile = sl.cast()?;
        let l = wide(link);
        pf.Save(PCWSTR(l.as_ptr()), true)
    }
}

/// Resolve a .lnk to its target path, if it points into the filesystem.
pub fn resolve_shortcut(link: &str) -> Option<String> {
    unsafe {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let pf: IPersistFile = sl.cast().ok()?;
        let l = wide(link);
        pf.Load(PCWSTR(l.as_ptr()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        sl.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let s = from_wide(&buf);
        (!s.is_empty()).then_some(s)
    }
}

/// Files the user opened lately (newest first), from the shortcuts Windows keeps in the
/// Recent folder. Only existing files, at most `n`.
pub fn recent_files(n: usize) -> Vec<String> {
    let Some(dir) = std::env::var_os("APPDATA").map(|a| std::path::PathBuf::from(a).join("Microsoft\\Windows\\Recent")) else { return Vec::new() };
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut links: Vec<(std::time::SystemTime, std::path::PathBuf)> = rd
        .flatten()
        .filter(|e| e.path().extension().map(|x| x.eq_ignore_ascii_case("lnk")).unwrap_or(false))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    links.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<String> = Vec::new();
    for (_, l) in links.into_iter().take(n * 4) {
        if out.len() >= n {
            break;
        }
        if let Some(t) = resolve_shortcut(&l.to_string_lossy()) {
            let p = std::path::Path::new(&t);
            if p.is_file() && !out.iter().any(|o| o.eq_ignore_ascii_case(&t)) {
                out.push(t);
            }
        }
    }
    out
}

/// Owned PIDLs parsed from paths; freed on drop.
pub struct Pidls(pub Vec<*mut ITEMIDLIST>);

impl Pidls {
    pub fn parse(paths: &[String]) -> windows::core::Result<Pidls> {
        let mut v = Pidls(Vec::with_capacity(paths.len()));
        for p in paths {
            let w = wide(p);
            let mut pidl = std::ptr::null_mut();
            if let Err(e) = unsafe { SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut pidl, 0, None) } {
                // Folders on a phone: resolve level by level, then take the item's ID list.
                let it = item_for(p).map_err(|_| e)?;
                pidl = unsafe { SHGetIDListFromObject(&it)? };
            }
            v.0.push(pidl);
        }
        Ok(v)
    }
    pub fn ptrs(&self) -> Vec<*const ITEMIDLIST> {
        self.0.iter().map(|p| *p as *const _).collect()
    }
}

impl Drop for Pidls {
    fn drop(&mut self) {
        for p in &self.0 {
            unsafe { CoTaskMemFree(Some(*p as *const _)) };
        }
    }
}

pub fn item_for(path: &str) -> windows::core::Result<IShellItem> {
    let w = wide(path);
    let r = unsafe { SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None) };
    if r.is_ok() {
        return r;
    }
    // Phones and cameras (MTP): Windows parses the device but not the folders inside it in one
    // go. Walk down from the device, one level at a time, as Explorer's own navigation does.
    match device_levels(path) {
        Some(levels) if levels.len() > 1 => device_item(&levels).ok_or_else(|| r.err().unwrap()),
        _ => r,
    }
}

fn device_item(levels: &[String]) -> Option<IShellItem> {
    let w = wide(&levels[0]);
    let mut cur: IShellItem = unsafe { SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None) }.ok()?;
    for full in &levels[1..] {
        let name = full.rsplit('\\').next()?;
        let n = wide(name);
        // The child's own name relative to its parent, then (if the handler refuses) a match
        // on the full parsing name among the parent's children.
        let next: Option<IShellItem> = unsafe { SHCreateItemFromRelativeName(&cur, PCWSTR(n.as_ptr()), None) }.ok().or_else(|| {
            let en: IEnumShellItems = unsafe { cur.BindToHandler(None, &BHID_EnumItems) }.ok()?;
            loop {
                let mut buf: [Option<IShellItem>; 1] = Default::default();
                let mut got = 0u32;
                if unsafe { en.Next(&mut buf, Some(&mut got)) }.is_err() || got == 0 {
                    return None;
                }
                let it = buf[0].take()?;
                if display_name(&it, SIGDN_DESKTOPABSOLUTEPARSING).eq_ignore_ascii_case(full) {
                    return Some(it);
                }
            }
        });
        cur = next?;
    }
    Some(cur)
}

pub fn item_array(paths: &[String]) -> windows::core::Result<IShellItemArray> {
    let p = Pidls::parse(paths)?;
    unsafe { SHCreateShellItemArrayFromIDLists(&p.ptrs()) }
}

pub fn display_name(item: &IShellItem, sigdn: SIGDN) -> String {
    unsafe { item.GetDisplayName(sigdn) }.map(take_pwstr).unwrap_or_default()
}

/// Data object for a set of paths (clipboard and drag source). All paths should share a parent.
pub fn data_object(paths: &[String]) -> windows::core::Result<IDataObject> {
    let arr = item_array(paths)?;
    unsafe { arr.BindToHandler(None, &BHID_DataObject) }
}

/// Enumerate a Shell namespace folder (Recycle Bin, Network, Libraries, phones over MTP).
/// Items keep their parsing name as path so Shell verbs and context menus work on them.
pub fn list_namespace(path: &str) -> windows::core::Result<Vec<Item>> {
    list_namespace_with(path, |_| {})
}

/// Like `list_namespace`, calling `partial` with the items so far after every batch, so a
/// phone or a slow network folder shows its first items while the rest are still coming.
pub fn list_namespace_with(path: &str, mut partial: impl FnMut(&Vec<Item>)) -> windows::core::Result<Vec<Item>> {
    let folder = item_for(path)?;
    let en: IEnumShellItems = unsafe { folder.BindToHandler(None, &BHID_EnumItems)? };
    let mut out = Vec::new();
    loop {
        let mut buf: [Option<IShellItem>; 32] = Default::default();
        let mut n = 0u32;
        let r = unsafe { en.Next(&mut buf, Some(&mut n)) };
        for it in buf.iter().take(n as usize).flatten() {
            let name = display_name(it, SIGDN_NORMALDISPLAY);
            let parsing = display_name(it, SIGDN_DESKTOPABSOLUTEPARSING);
            let attrs = unsafe { it.GetAttributes(windows::Win32::System::SystemServices::SFGAO_FOLDER | windows::Win32::System::SystemServices::SFGAO_FILESYSTEM) }.unwrap_or_default();
            let folder = attrs.0 & windows::Win32::System::SystemServices::SFGAO_FOLDER.0 != 0;
            // Recycle Bin items display as their full original path: split it into the name
            // and the original location, as Explorer's Recycle Bin columns do.
            let (name, origin) = if name.len() > 3 && (name.as_bytes().get(1) == Some(&b':') || name.starts_with(r"\\")) {
                let leaf = rivet_core::names::leaf(&name).to_string();
                (leaf, rivet_core::names::parent(&name))
            } else {
                (name, None)
            };
            let mut i = Item::new(name, parsing, if folder { ItemKind::Folder } else { ItemKind::File });
            i.origin = origin;
            fill_from_props(it, &mut i);
            out.push(i);
        }
        if r.is_err() || n == 0 {
            break;
        }
        partial(&out);
    }
    Ok(out)
}

/// Windows' This PC folder.
pub const COMPUTER: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";

/// The levels of a device path under This PC, outermost first:
/// `::{This PC}\\?\usb#...#{...}\SID-{...}\{...}` -> [device, storage, folder].
/// The device id itself contains backslashes (`\\?\`), so it can't be split naively.
pub fn device_levels(path: &str) -> Option<Vec<String>> {
    let rest = path.strip_prefix(COMPUTER)?.strip_prefix('\\')?;
    let (dev, tail) = if let Some(r) = rest.strip_prefix(r"\\?\") {
        match r.find('\\') {
            Some(i) => (format!(r"\\?\{}", &r[..i]), &r[i + 1..]),
            None => (rest.to_string(), ""),
        }
    } else {
        match rest.find('\\') {
            Some(i) => (rest[..i].to_string(), &rest[i + 1..]),
            None => (rest.to_string(), ""),
        }
    };
    let mut cur = format!(r"{COMPUTER}\{dev}");
    let mut out = vec![cur.clone()];
    for part in tail.split('\\').filter(|p| !p.is_empty()) {
        cur = format!(r"{cur}\{part}");
        out.push(cur.clone());
    }
    Some(out)
}

/// The Shell's display name for a path ("Pixel 8", "Internal shared storage").
pub fn shell_display_name(path: &str) -> Option<String> {
    item_for(path).ok().map(|i| display_name(&i, SIGDN_NORMALDISPLAY)).filter(|n| !n.is_empty())
}

/// Everything in This PC that isn't a drive letter or a user folder: phones and cameras over
/// USB (MTP/PTP), media players, scanners, network locations and other Shell devices.
/// `skip` holds the user folders (which This PC also lists) in lower case.
pub fn this_pc_devices(skip: &[String]) -> Vec<Item> {
    let Ok(items) = list_namespace(COMPUTER) else { return Vec::new() };
    items
        .into_iter()
        .filter(|i| {
            let p = i.path.to_lowercase();
            let drive_root = p.len() <= 3 && p.as_bytes().get(1) == Some(&b':');
            !drive_root && !skip.iter().any(|s| *s == p.trim_end_matches('\\'))
        })
        .map(|mut i| {
            // Shell devices are opened like folders, even when the Shell does not say so.
            i.kind = ItemKind::Folder;
            i
        })
        .collect()
}

pub(crate) fn fill_from_props(it: &IShellItem, i: &mut Item) {
    // Size, dates and the Recycle Bin's original location through the property system.
    let Ok(i2) = it.cast::<IShellItem2>() else { return };
    unsafe {
        if let Ok(v) = i2.GetUInt64(&windows::Win32::Storage::EnhancedStorage::PKEY_Size) {
            if !i.is_container() {
                i.size = Some(v);
            }
        }
        if let Ok(f) = i2.GetFileTime(&windows::Win32::Storage::EnhancedStorage::PKEY_DateModified) {
            i.modified = ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
        }
        if i.origin.is_some() {
            // Recycle Bin: show when it was deleted (PKEY_Recycle_DateDeleted), as Explorer does.
            let key = windows::Win32::Foundation::PROPERTYKEY { fmtid: GUID::from_u128(0x9b174b33_40ff_11d2_a27e_00c04fc30871), pid: 3 };
            if let Ok(f) = i2.GetFileTime(&key) {
                i.modified = ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
            }
        }
        // Storage on a device (a phone's "Internal shared storage"): free space and capacity.
        let fs_key = |pid| windows::Win32::Foundation::PROPERTYKEY { fmtid: GUID::from_u128(0x9b174b35_40ff_11d2_a27e_00c04fc30871), pid };
        if let (Ok(free), Ok(total)) = (i2.GetUInt64(&fs_key(2)), i2.GetUInt64(&fs_key(3))) {
            if total > 0 && free <= total {
                i.capacity = Some((free, total));
            }
        }
        if let Ok(s) = i2.GetString(&windows::Win32::Storage::EnhancedStorage::PKEY_ItemTypeText) {
            let t = take_pwstr(s);
            if !t.is_empty() {
                i.type_name = Some(t);
            }
        }
    }
}

/// Original location of an item in the Recycle Bin ("C:\Users\Ana\Desktop").
pub fn recycled_origin(path: &str) -> Option<String> {
    let it = item_for(path).ok()?;
    let i2: IShellItem2 = it.cast().ok()?;
    // PKEY_Recycle_DeletedFrom isn't in the metadata; build it from its fmtid/pid.
    let key = windows::Win32::Foundation::PROPERTYKEY { fmtid: GUID::from_u128(0x9b174b33_40ff_11d2_a27e_00c04fc30871), pid: 2 };
    unsafe { i2.GetString(&key) }.ok().map(take_pwstr)
}

pub fn recycle_bin_info() -> (u64, u64) {
    let mut q = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = SHQueryRecycleBinW(PCWSTR::null(), &mut q);
    }
    (q.i64NumItems as u64, q.i64Size as u64)
}

pub fn empty_recycle_bin(hwnd: HWND) -> windows::core::Result<()> {
    // Rivet asks first in its own dialog; no Windows confirmation, progress window or sound.
    unsafe { SHEmptyRecycleBinW(Some(hwnd), PCWSTR::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) }
}

/// Tell Explorer and other apps that a folder changed.
pub fn notify_changed(path: &str) {
    let w = wide(path);
    unsafe { SHChangeNotify(SHCNE_UPDATEDIR, SHCNF_PATHW | SHCNF_FLUSHNOWAIT, Some(w.as_ptr() as *const _), None) };
}

/// Ensure `is_dir` semantics for the probe in type-name lookups.
pub fn attrs_for(item: &Item) -> FILE_FLAGS_AND_ATTRIBUTES {
    if item.is_container() {
        FILE_ATTRIBUTE_DIRECTORY
    } else {
        FILE_ATTRIBUTE_NORMAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_names() {
        crate::com_init_sta();
        let i = Item::new("a.txt", "C:\\a.txt", ItemKind::File);
        assert!(!type_name(&i).is_empty());
        let f = Item::new("x", "C:\\x", ItemKind::Folder);
        assert_eq!(type_name(&f), "File folder");
    }

    #[test]
    fn recycle_bin_lists() {
        crate::com_init_sta();
        // Must not fail even when empty.
        assert!(list_namespace(RECYCLE_BIN).is_ok());
    }
}

/// An app that can open a file type, for Rivet's own "Open with" menu.
pub struct AssocApp {
    pub name: String,
    pub icon: Option<crate::icons::Pixels>,
}

fn assoc_handlers(path: &str) -> Vec<IAssocHandler> {
    let ext = match path.rfind('.') {
        Some(i) if !path[i..].contains('\\') => path[i..].to_string(),
        _ => return Vec::new(),
    };
    let w = wide(&ext);
    let mut out = Vec::new();
    unsafe {
        let Ok(en) = SHAssocEnumHandlers(PCWSTR(w.as_ptr()), ASSOC_FILTER_RECOMMENDED) else { return out };
        loop {
            let mut h = [None];
            let mut n = 0u32;
            if en.Next(&mut h, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            if let Some(h) = h[0].take() {
                out.push(h);
            }
            if out.len() >= 16 {
                break;
            }
        }
    }
    out
}

/// Recommended apps for `path`'s type, with their icons.
pub fn assoc_apps(path: &str) -> Vec<AssocApp> {
    assoc_handlers(path)
        .into_iter()
        .filter_map(|h| unsafe {
            let name = take_pwstr(h.GetUIName().ok()?);
            let mut loc = windows::core::PWSTR::null();
            let mut idx = 0i32;
            let icon = if h.GetIconLocation(&mut loc, &mut idx).is_ok() {
                let file = take_pwstr(loc);
                let fw = wide(&file);
                let mut small = windows::Win32::UI::WindowsAndMessaging::HICON::default();
                let got = windows::Win32::UI::Shell::ExtractIconExW(PCWSTR(fw.as_ptr()), idx, None, Some(&mut small), 1);
                if got > 0 && !small.is_invalid() {
                    let px = crate::icons::hicon_pixels(small);
                    let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(small);
                    px
                } else {
                    None
                }
            } else {
                None
            };
            Some(AssocApp { name, icon })
        })
        .collect()
}

/// Open `path` with the `index`th app from `assoc_apps`.
pub fn open_with_app(path: &str, index: usize) -> windows::core::Result<()> {
    let h = assoc_handlers(path).into_iter().nth(index).ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_INVALIDARG))?;
    let w = wide(path);
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        h.Invoke(&data)
    }
}
