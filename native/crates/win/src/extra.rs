//! Windows backends for Explorer features that Rivet draws itself: taskbar progress and the
//! jump list, the New menu's document types, network drives, wallpaper and image rotation,
//! drive label / format / eject, size on disk, Mark of the Web, cloud file states and which
//! app has a file open.

use crate::{from_wide, wide};
use std::sync::OnceLock;
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::NetworkManagement::WNet::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::StructuredStorage::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::RestartManager::*;
use windows::Win32::System::Variant::{VARIANT, VT_LPWSTR};
use windows::Win32::UI::Shell::Common::*;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;

// ---------- taskbar ----------

/// The window's taskbar button: a progress bar while transfers run, as Explorer shows.
pub struct Taskbar {
    list: Option<ITaskbarList3>,
    last: Option<(u64, u64, u8)>,
}

impl Default for Taskbar {
    fn default() -> Self {
        Self::new()
    }
}

impl Taskbar {
    pub fn new() -> Self {
        let list = unsafe { CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok() };
        if let Some(l) = &list {
            unsafe {
                let _ = l.HrInit();
            }
        }
        Self { list, last: None }
    }

    /// `progress`: (done, total) while something runs, None when idle. `state`: 0 normal,
    /// 1 paused, 2 error.
    pub fn set(&mut self, hwnd: HWND, progress: Option<(u64, u64)>, state: u8) {
        let Some(l) = &self.list else { return };
        let key = progress.map(|(d, t)| (d * 1000 / t.max(1), 1000, state));
        if key == self.last {
            return;
        }
        self.last = key;
        unsafe {
            match key {
                None => {
                    let _ = l.SetProgressState(hwnd, TBPF_NOPROGRESS);
                }
                Some((d, t, s)) => {
                    let _ = l.SetProgressState(hwnd, if s == 1 { TBPF_PAUSED } else if s == 2 { TBPF_ERROR } else { TBPF_NORMAL });
                    let _ = l.SetProgressValue(hwnd, d, t);
                }
            }
        }
    }
}

/// A string PROPVARIANT (VT_LPWSTR), which the jump list's title property expects.
fn lpwstr_variant(s: &str) -> PROPVARIANT {
    let w = wide(s);
    unsafe {
        let p = CoTaskMemAlloc(w.len() * 2) as *mut u16;
        std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
        let mut v = PROPVARIANT::default();
        let inner = &mut *v.Anonymous.Anonymous;
        inner.vt = VT_LPWSTR;
        inner.Anonymous.pwszVal = PWSTR(p);
        v
    }
}

/// Replace the taskbar jump list: one category per (title, [(label, folder)]). Each entry
/// starts `exe` on that folder.
pub fn set_jump_list(exe: &str, categories: &[(&str, Vec<(String, String)>)]) -> windows::core::Result<()> {
    unsafe {
        let list: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
        let mut slots = 0u32;
        let _removed: IObjectArray = list.BeginList(&mut slots)?;
        let exe_w = wide(exe);
        for (title, entries) in categories {
            if entries.is_empty() {
                continue;
            }
            let coll: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
            for (label, path) in entries.iter().take(slots.max(5) as usize) {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(PCWSTR(exe_w.as_ptr()))?;
                let args = wide(&format!("\"{path}\""));
                link.SetArguments(PCWSTR(args.as_ptr()))?;
                let icon = wide("%SystemRoot%\\System32\\imageres.dll");
                let _ = link.SetIconLocation(PCWSTR(icon.as_ptr()), 3);
                let tip = wide(path);
                let _ = link.SetDescription(PCWSTR(tip.as_ptr()));
                let store: IPropertyStore = link.cast()?;
                let v = lpwstr_variant(label);
                store.SetValue(&windows::Win32::Storage::EnhancedStorage::PKEY_Title, &v)?;
                store.Commit()?;
                coll.AddObject(&link)?;
            }
            let arr: IObjectArray = coll.cast()?;
            let t = wide(title);
            // Fails when the user has turned off recent items in Start; the other categories still go in.
            let _ = list.AppendCategory(PCWSTR(t.as_ptr()), &arr);
        }
        list.CommitList()
    }
}

// ---------- New ▸ document types (ShellNew) ----------

#[derive(Clone, Debug)]
pub enum Template {
    Empty,
    File(String),
    Data(Vec<u8>),
}

#[derive(Clone, Debug)]
pub struct NewType {
    /// ".docx"
    pub ext: String,
    /// "Microsoft Word Document"
    pub label: String,
    pub template: Template,
}

fn reg_open(root: HKEY, sub: &str) -> Option<HKEY> {
    let w = wide(sub);
    let mut k = HKEY::default();
    unsafe { RegOpenKeyExW(root, PCWSTR(w.as_ptr()), None, KEY_READ, &mut k) }.is_ok().then_some(k)
}

fn reg_value(k: HKEY, name: Option<&str>) -> Option<(REG_VALUE_TYPE, Vec<u8>)> {
    let n = name.map(wide);
    let np = n.as_ref().map(|n| PCWSTR(n.as_ptr())).unwrap_or(PCWSTR::null());
    let mut ty = REG_VALUE_TYPE(0);
    let mut len = 0u32;
    unsafe {
        if RegQueryValueExW(k, np, None, Some(&mut ty), None, Some(&mut len)).is_err() {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        RegQueryValueExW(k, np, None, Some(&mut ty), Some(buf.as_mut_ptr()), Some(&mut len)).ok().ok()?;
        buf.truncate(len as usize);
        Some((ty, buf))
    }
}

fn reg_string(k: HKEY, name: Option<&str>) -> Option<String> {
    let (ty, b) = reg_value(k, name)?;
    if ty != REG_SZ && ty != REG_EXPAND_SZ {
        return None;
    }
    let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let s = from_wide(&w);
    Some(if ty == REG_EXPAND_SZ { crate::fs::expand_env(&s) } else { s })
}

fn shellnew_from(k: HKEY) -> Option<Template> {
    if reg_value(k, Some("NullFile")).is_some() {
        return Some(Template::Empty);
    }
    if let Some(f) = reg_string(k, Some("FileName")) {
        return Some(Template::File(f));
    }
    if let Some((ty, b)) = reg_value(k, Some("Data")) {
        let data = if ty == REG_SZ || ty == REG_EXPAND_SZ {
            let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            from_wide(&w).into_bytes()
        } else {
            b
        };
        return Some(Template::Data(data));
    }
    None
}

fn scan_shellnew() -> Vec<NewType> {
    // Rivet has its own entries for these.
    const SKIP: &[&str] = &[".lnk", ".zip", ".txt", ".library-ms", ".url", ".appref-ms", ".bfc", ".contact"];
    let mut out: Vec<NewType> = Vec::new();
    let mut i = 0u32;
    loop {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        let r = unsafe { RegEnumKeyExW(HKEY_CLASSES_ROOT, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None) };
        if r.is_err() {
            break;
        }
        i += 1;
        let ext = String::from_utf16_lossy(&name[..len as usize]);
        if !ext.starts_with('.') || SKIP.iter().any(|s| s.eq_ignore_ascii_case(&ext)) {
            continue;
        }
        let Some(ek) = reg_open(HKEY_CLASSES_ROOT, &ext) else { continue };
        let mut template = reg_open(ek, "ShellNew").and_then(|k| {
            let t = shellnew_from(k);
            unsafe {
                let _ = RegCloseKey(k);
            }
            t
        });
        if template.is_none() {
            if let Some(prog) = reg_string(ek, None) {
                template = reg_open(ek, &format!("{prog}\\ShellNew")).and_then(|k| {
                    let t = shellnew_from(k);
                    unsafe {
                        let _ = RegCloseKey(k);
                    }
                    t
                });
            }
        }
        unsafe {
            let _ = RegCloseKey(ek);
        }
        let Some(template) = template else { continue };
        let label = crate::shell::type_name(&rivet_core::item::Item::new(format!("x{ext}"), format!("x{ext}"), rivet_core::item::ItemKind::File));
        if label.is_empty() || out.iter().any(|t| t.label == label) {
            continue;
        }
        out.push(NewType { ext: ext.to_lowercase(), label, template });
    }
    out.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
    out
}

/// The document types Windows offers under New (read once, then cached).
static SHELLNEW: OnceLock<Vec<NewType>> = OnceLock::new();

pub fn shellnew_types() -> &'static [NewType] {
    SHELLNEW.get_or_init(scan_shellnew)
}

/// The types, if the startup scan has finished (the New menu never waits for it).
pub fn shellnew_types_if_ready() -> Option<&'static [NewType]> {
    SHELLNEW.get().map(|v| v.as_slice())
}

/// Write a new document of this type at `path`.
pub fn create_from_template(t: &NewType, path: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    match &t.template {
        Template::Empty => Ok(()),
        Template::Data(d) => f.write_all(d),
        Template::File(name) => {
            drop(f);
            let p = std::path::Path::new(name);
            let candidates: Vec<std::path::PathBuf> = if p.is_absolute() {
                vec![p.to_path_buf()]
            } else {
                let mut v = Vec::new();
                for base in ["%APPDATA%\\Microsoft\\Windows\\Templates", "%ProgramData%\\Microsoft\\Windows\\Templates", "%SystemRoot%\\ShellNew"] {
                    v.push(std::path::PathBuf::from(crate::fs::expand_env(base)).join(name));
                }
                v
            };
            match candidates.into_iter().find(|c| c.exists()) {
                Some(src) => {
                    std::fs::copy(src, path)?;
                    // A new document is new: not the template's date.
                    let f = std::fs::OpenOptions::new().write(true).open(path)?;
                    let now = std::time::SystemTime::now();
                    f.set_times(std::fs::FileTimes::new().set_modified(now).set_accessed(now))
                }
                None => Ok(()), // An empty document still opens in its app.
            }
        }
    }
}

// ---------- network drives ----------

fn win32_message(code: u32) -> String {
    windows::core::Error::from(WIN32_ERROR(code).to_hresult()).message()
}

/// The highest unused drive letter (Explorer suggests Z: first).
pub fn free_letter() -> Option<char> {
    let mask = unsafe { windows::Win32::Storage::FileSystem::GetLogicalDrives() };
    (b'D'..=b'Z').rev().find(|i| mask & (1 << (i - b'A')) == 0).map(|b| b as char)
}

/// Map `remote` (\\server\share) to a drive letter. Windows asks for credentials when needed.
/// Returns the letter used.
pub fn map_drive(hwnd: HWND, letter: Option<char>, remote: &str, reconnect: bool) -> Result<char, String> {
    let letter = letter.or_else(free_letter).ok_or("No drive letter is free.")?;
    let mut local = wide(&format!("{letter}:"));
    let mut rem = wide(remote);
    let nr = NETRESOURCEW { dwType: RESOURCETYPE_DISK, lpLocalName: PWSTR(local.as_mut_ptr()), lpRemoteName: PWSTR(rem.as_mut_ptr()), ..Default::default() };
    let mut flags = CONNECT_INTERACTIVE;
    if reconnect {
        flags |= CONNECT_UPDATE_PROFILE;
    }
    let r = unsafe { WNetAddConnection3W(Some(hwnd), &nr, PCWSTR::null(), PCWSTR::null(), flags) };
    if r == NO_ERROR {
        Ok(letter)
    } else {
        Err(win32_message(r.0))
    }
}

pub fn disconnect_drive(letter: char) -> Result<(), String> {
    let l = wide(&format!("{letter}:"));
    let r = unsafe { WNetCancelConnection2W(PCWSTR(l.as_ptr()), CONNECT_UPDATE_PROFILE, false) };
    if r == NO_ERROR {
        Ok(())
    } else {
        Err(win32_message(r.0))
    }
}

/// The share a mapped drive letter points to.
pub fn mapped_target(letter: char) -> Option<String> {
    let l = wide(&format!("{letter}:"));
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let r = unsafe { WNetGetConnectionW(PCWSTR(l.as_ptr()), Some(PWSTR(buf.as_mut_ptr())), &mut len) };
    (r == NO_ERROR).then(|| from_wide(&buf))
}

// ---------- images ----------

pub fn set_wallpaper(path: &str) -> windows::core::Result<()> {
    unsafe {
        let wp: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
        let w = wide(path);
        wp.SetWallpaper(PCWSTR::null(), PCWSTR(w.as_ptr()))
    }
}

/// File types Rivet can rotate (single-frame images WIC can write back).
pub fn can_rotate(path: &str) -> bool {
    let e = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(e.as_str(), "jpg" | "jpeg" | "png" | "bmp" | "tif" | "tiff")
}

/// Rotate an image 90° and save it in place, keeping its format and metadata. JPEGs are
/// re-encoded at full quality.
pub fn rotate_image(path: &str, clockwise: bool) -> windows::core::Result<()> {
    let tmp = format!("{path}.rivet-rotate");
    let r = (|| unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let pw = wide(path);
        let dec = f.CreateDecoderFromFilename(PCWSTR(pw.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnLoad)?;
        let container = dec.GetContainerFormat()?;
        let frame = dec.GetFrame(0)?;
        let rot = f.CreateBitmapFlipRotator()?;
        rot.Initialize(&frame, if clockwise { WICBitmapTransformRotate90 } else { WICBitmapTransformRotate270 })?;
        let bmp = f.CreateBitmapFromSource(&rot, WICBitmapCacheOnLoad)?;
        let (mut w, mut h) = (0u32, 0u32);
        bmp.GetSize(&mut w, &mut h)?;
        let mut fmt = bmp.GetPixelFormat()?;
        let stream = f.CreateStream()?;
        let tw = wide(&tmp);
        stream.InitializeFromFilename(PCWSTR(tw.as_ptr()), GENERIC_WRITE.0)?;
        let enc = f.CreateEncoder(&container, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut fe: Option<IWICBitmapFrameEncode> = None;
        let mut bag: Option<IPropertyBag2> = None;
        enc.CreateNewFrame(&mut fe, &mut bag)?;
        let fe = fe.ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        if let Some(bag) = &bag {
            if container == GUID_ContainerFormatJpeg {
                let mut name = wide("ImageQuality");
                let opt = PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
                let v = VARIANT::from(1.0f32);
                let _ = bag.Write(1, &opt, &v);
            }
        }
        fe.Initialize(bag.as_ref())?;
        // Keep EXIF and the rest, then say the pixels are now upright.
        if let (Ok(bw), Ok(br)) = (fe.cast::<IWICMetadataBlockWriter>(), frame.cast::<IWICMetadataBlockReader>()) {
            let _ = bw.InitializeFromBlockReader(&br);
        }
        if let Ok(q) = fe.GetMetadataQueryWriter() {
            let one = PROPVARIANT::from(1u16);
            for key in ["/app1/ifd/{ushort=274}", "/ifd/{ushort=274}"] {
                let k = wide(key);
                let _ = q.SetMetadataByName(PCWSTR(k.as_ptr()), &one);
            }
        }
        fe.SetSize(w, h)?;
        fe.SetPixelFormat(&mut fmt)?;
        fe.WriteSource(&bmp, std::ptr::null())?;
        fe.Commit()?;
        enc.Commit()?;
        Ok::<(), windows::core::Error>(())
    })();
    if let Err(e) = r {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let (s, d) = (wide(&tmp), wide(path));
    unsafe { MoveFileExW(PCWSTR(s.as_ptr()), PCWSTR(d.as_ptr()), MOVEFILE_REPLACE_EXISTING) }
}

// ---------- drives ----------

/// Show Windows' Format dialog for a drive root such as "E:\".
pub fn format_drive(hwnd: HWND, root: &str) {
    let Some(c) = root.chars().next().filter(|c| c.is_ascii_alphabetic()) else { return };
    let idx = (c.to_ascii_uppercase() as u8 - b'A') as u32;
    unsafe {
        SHFormatDrive(hwnd, idx, SHFMT_ID_DEFAULT, SHFMT_OPT(0));
    }
}

pub fn set_drive_label(root: &str, label: &str) -> Result<(), String> {
    let (r, l) = (wide(root), wide(label));
    unsafe { SetVolumeLabelW(PCWSTR(r.as_ptr()), PCWSTR(l.as_ptr())) }.map_err(|e| e.message())
}

// ---------- size on disk ----------

fn cluster_size(path: &str) -> u64 {
    let root = if path.starts_with("\\\\") {
        // \\server\share\
        let parts: Vec<&str> = path.trim_start_matches('\\').splitn(3, '\\').collect();
        if parts.len() >= 2 {
            format!("\\\\{}\\{}\\", parts[0], parts[1])
        } else {
            return 4096;
        }
    } else {
        path.chars().take(3).collect()
    };
    let w = wide(&root);
    let (mut spc, mut bps) = (0u32, 0u32);
    if unsafe { GetDiskFreeSpaceW(PCWSTR(w.as_ptr()), Some(&mut spc), Some(&mut bps), None, None) }.is_ok() && spc * bps > 0 {
        (spc * bps) as u64
    } else {
        4096
    }
}

fn file_on_disk(path: &str, cluster: u64) -> u64 {
    let w = wide(path);
    let mut high = 0u32;
    let low = unsafe { GetCompressedFileSizeW(PCWSTR(w.as_ptr()), Some(&mut high)) };
    if low == INVALID_FILE_SIZE && unsafe { GetLastError() } != NO_ERROR {
        return 0;
    }
    let n = ((high as u64) << 32) | low as u64;
    n.div_ceil(cluster) * cluster
}

/// Space taken on the drive: sizes rounded up to whole clusters, compression and sparse
/// files counted as stored. Folders are walked; `cancel` is polled.
pub fn size_on_disk(paths: &[String], cancel: &std::sync::atomic::AtomicBool) -> u64 {
    let Some(first) = paths.first() else { return 0 };
    let cluster = cluster_size(first);
    let mut total = 0u64;
    let mut stack: Vec<String> = Vec::new();
    for p in paths {
        if crate::fs::is_dir(p) {
            stack.push(p.clone());
        } else {
            total += file_on_disk(p, cluster);
        }
    }
    while let Some(d) = stack.pop() {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }
        crate::fs::for_each(&d, |fd| {
            let path = rivet_core::names::join(&d, &from_wide(&fd.cFileName));
            if fd.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
                if fd.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0 {
                    stack.push(path);
                }
            } else {
                total += file_on_disk(&path, cluster);
            }
            true
        });
    }
    total
}

// ---------- Mark of the Web ----------

/// The security zone a downloaded file came from (3 = Internet, 4 = Restricted), if marked.
pub fn zone_of(path: &str) -> Option<u32> {
    let s = std::fs::read_to_string(format!("{path}:Zone.Identifier")).ok()?;
    s.lines().find_map(|l| l.trim().strip_prefix("ZoneId=").and_then(|v| v.trim().parse().ok()))
}

/// True when Windows treats the file as downloaded from the internet.
pub fn is_blocked(path: &str) -> bool {
    zone_of(path).map(|z| z >= 3).unwrap_or(false)
}

/// Remove the mark (Properties ▸ Unblock).
pub fn unblock(path: &str) -> bool {
    std::fs::remove_file(format!("{path}:Zone.Identifier")).is_ok()
}

// ---------- cloud files (OneDrive and other sync providers) ----------

pub const ATTR_OFFLINE: u32 = 0x1000;
pub const ATTR_RECALL_ON_OPEN: u32 = 0x40000;
pub const ATTR_PINNED: u32 = 0x80000;
pub const ATTR_UNPINNED: u32 = 0x100000;
pub const ATTR_RECALL_ON_DATA_ACCESS: u32 = 0x400000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudState {
    /// Online-only: the content is fetched when opened.
    OnlineOnly,
    /// Downloaded and may be freed up again.
    Local,
    /// "Always keep on this device".
    Pinned,
}

/// Cloud roots of the signed-in sync providers (OneDrive personal and work).
pub fn cloud_roots() -> &'static [String] {
    static ROOTS: OnceLock<Vec<String>> = OnceLock::new();
    ROOTS.get_or_init(|| {
        let mut v: Vec<String> = Vec::new();
        for var in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
            if let Ok(p) = std::env::var(var) {
                let p = p.trim_end_matches('\\').to_string();
                if !p.is_empty() && crate::fs::is_dir(&p) && !v.iter().any(|x| x.eq_ignore_ascii_case(&p)) {
                    v.push(p);
                }
            }
        }
        v
    })
}

pub fn in_cloud(path: &str) -> bool {
    let low = path.to_lowercase();
    cloud_roots().iter().any(|r| {
        let r = r.to_lowercase();
        low == r || low.starts_with(&format!("{r}\\"))
    })
}

/// The sync state of an item inside a cloud folder, from its attributes.
pub fn cloud_state(path: &str, attributes: u32) -> Option<CloudState> {
    if !in_cloud(path) {
        return None;
    }
    Some(if attributes & ATTR_PINNED != 0 {
        CloudState::Pinned
    } else if attributes & (ATTR_RECALL_ON_DATA_ACCESS | ATTR_RECALL_ON_OPEN | ATTR_OFFLINE) != 0 {
        CloudState::OnlineOnly
    } else {
        CloudState::Local
    })
}

/// "Always keep on this device" (`keep`) or "Free up space" for files and folders (recursively).
/// The sync provider downloads or dehydrates them in the background.
pub fn set_cloud_pin(paths: &[String], keep: bool) -> usize {
    let mut changed = 0;
    let mut stack: Vec<String> = paths.to_vec();
    while let Some(p) = stack.pop() {
        let Some(a) = crate::fs::attributes(&p) else { continue };
        let na = if keep { (a | ATTR_PINNED) & !ATTR_UNPINNED } else { (a | ATTR_UNPINNED) & !ATTR_PINNED };
        if crate::fs::set_attributes(&p, na) {
            changed += 1;
        }
        if a & FILE_ATTRIBUTE_DIRECTORY.0 != 0 {
            crate::fs::for_each(&p, |fd| {
                stack.push(rivet_core::names::join(&p, &from_wide(&fd.cFileName)));
                true
            });
        }
    }
    changed
}

// ---------- who has a file open ----------

/// Names of the apps holding these files open (Restart Manager), for "file in use" messages.
pub fn apps_using(paths: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let mut session = 0u32;
        let mut key = [0u16; 64];
        if RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())) != ERROR_SUCCESS {
            return out;
        }
        let ws: Vec<Vec<u16>> = paths.iter().map(|p| wide(p)).collect();
        let ptrs: Vec<PCWSTR> = ws.iter().map(|w| PCWSTR(w.as_ptr())).collect();
        if RmRegisterResources(session, Some(&ptrs), None, None) == ERROR_SUCCESS {
            let (mut needed, mut n, mut reasons) = (0u32, 0u32, 0u32);
            let _ = RmGetList(session, &mut needed, &mut n, None, &mut reasons);
            if needed > 0 {
                let mut info = vec![RM_PROCESS_INFO::default(); needed as usize];
                n = needed;
                if RmGetList(session, &mut needed, &mut n, Some(info.as_mut_ptr()), &mut reasons) == ERROR_SUCCESS {
                    for i in info.iter().take(n as usize) {
                        let name = from_wide(&i.strAppName);
                        if !name.is_empty() && !out.contains(&name) {
                            out.push(name);
                        }
                    }
                }
            }
        }
        let _ = RmEndSession(session);
    }
    out
}

// ---------- WSL ----------

/// Installed WSL distributions (from the per-user Lxss registry key), read once.
pub fn wsl_distros() -> &'static [String] {
    static D: OnceLock<Vec<String>> = OnceLock::new();
    D.get_or_init(scan_wsl)
}

fn scan_wsl() -> Vec<String> {
    let mut out = Vec::new();
    let Some(k) = reg_open(HKEY_CURRENT_USER, "Software\\Microsoft\\Windows\\CurrentVersion\\Lxss") else { return out };
    let mut i = 0u32;
    loop {
        let mut name = [0u16; 128];
        let mut len = name.len() as u32;
        if unsafe { RegEnumKeyExW(k, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None) }.is_err() {
            break;
        }
        i += 1;
        let sub = String::from_utf16_lossy(&name[..len as usize]);
        if let Some(sk) = reg_open(k, &sub) {
            if let Some(d) = reg_string(sk, Some("DistributionName")) {
                out.push(d);
            }
            unsafe {
                let _ = RegCloseKey(sk);
            }
        }
    }
    unsafe {
        let _ = RegCloseKey(k);
    }
    out
}

// ---------- start at sign-in, rivet-download: links ----------

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

fn reg_set_string(root: HKEY, sub: &str, name: Option<&str>, value: &str) -> bool {
    let w = wide(sub);
    let mut k = HKEY::default();
    unsafe {
        if RegCreateKeyExW(root, PCWSTR(w.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut k, None).is_err() {
            return false;
        }
        let n = name.map(wide);
        let np = n.as_ref().map(|n| PCWSTR(n.as_ptr())).unwrap_or(PCWSTR::null());
        let v = wide(value);
        let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
        let ok = RegSetValueExW(k, np, None, REG_SZ, Some(bytes)).is_ok();
        let _ = RegCloseKey(k);
        ok
    }
}

/// True when Rivet starts at sign-in (HKCU Run).
pub fn runs_at_login() -> bool {
    reg_open(HKEY_CURRENT_USER, RUN_KEY)
        .map(|k| {
            let r = reg_string(k, Some("Rivet")).is_some();
            unsafe {
                let _ = RegCloseKey(k);
            }
            r
        })
        .unwrap_or(false)
}

pub fn set_run_at_login(on: bool, exe: &str) -> bool {
    if on {
        reg_set_string(HKEY_CURRENT_USER, RUN_KEY, Some("Rivet"), &format!("\"{exe}\" --startup"))
    } else {
        let Some(k) = reg_open_write(HKEY_CURRENT_USER, RUN_KEY) else { return false };
        let n = wide("Rivet");
        unsafe {
            let _ = RegDeleteValueW(k, PCWSTR(n.as_ptr()));
            let _ = RegCloseKey(k);
        }
        true
    }
}

fn reg_open_write(root: HKEY, sub: &str) -> Option<HKEY> {
    let w = wide(sub);
    let mut k = HKEY::default();
    unsafe { RegOpenKeyExW(root, PCWSTR(w.as_ptr()), None, KEY_READ | KEY_WRITE, &mut k) }.is_ok().then_some(k)
}

const PROTO: &str = "Software\\Classes\\rivet-download";

/// rivet-download:<url> links open Rivet's download dialog.
pub fn download_protocol_registered() -> bool {
    reg_open(HKEY_CURRENT_USER, PROTO)
        .map(|k| unsafe {
            let _ = RegCloseKey(k);
            true
        })
        .unwrap_or(false)
}

pub fn register_download_protocol(on: bool, exe: &str) -> bool {
    if on {
        reg_set_string(HKEY_CURRENT_USER, PROTO, None, "URL:Rivet download")
            && reg_set_string(HKEY_CURRENT_USER, PROTO, Some("URL Protocol"), "")
            && reg_set_string(HKEY_CURRENT_USER, &format!("{PROTO}\\DefaultIcon"), None, &format!("\"{exe}\",0"))
            && reg_set_string(HKEY_CURRENT_USER, &format!("{PROTO}\\shell\\open\\command"), None, &format!("\"{exe}\" \"--download=%1\""))
    } else {
        let w = wide(PROTO);
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(w.as_ptr())).is_ok() }
    }
}

/// Remove a file from Windows' Recent items (Home ▸ Recent files ▸ Remove from Recent).
pub fn forget_recent_file(target: &str) {
    let Some(dir) = std::env::var_os("APPDATA").map(|a| std::path::PathBuf::from(a).join("Microsoft\\Windows\\Recent")) else { return };
    let Ok(rd) = std::fs::read_dir(&dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().map(|x| x.eq_ignore_ascii_case("lnk")).unwrap_or(false) {
            if let Some(t) = crate::shell::resolve_shortcut(&p.to_string_lossy()) {
                if t.eq_ignore_ascii_case(target) {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
    }
}

// ---------- Open with: every app that can open a file ----------

/// One app in Rivet's "Open with" dialog.
pub struct AppChoice {
    pub name: String,
    /// `h:<handler name>` for a registered handler, `exe:<path>` for an installed program.
    pub id: String,
    pub icon: Option<crate::icons::Pixels>,
    /// 0 the Windows default, 1 recommended, 2 other registered apps, 3 installed programs.
    pub group: u8,
}

fn icon_at(file: &str, idx: i32) -> Option<crate::icons::Pixels> {
    if file.is_empty() || file.starts_with('@') {
        return None;
    }
    let fw = wide(file);
    let mut large = windows::Win32::UI::WindowsAndMessaging::HICON::default();
    unsafe {
        let got = ExtractIconExW(PCWSTR(fw.as_ptr()), idx, Some(&mut large), None, 1);
        if got == 0 || large.is_invalid() {
            return None;
        }
        let px = crate::icons::hicon_pixels(large);
        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(large);
        px
    }
}

fn ext_of(path: &str) -> Option<String> {
    let leaf = path.rsplit('\\').next().unwrap_or(path);
    leaf.rfind('.').map(|i| leaf[i..].to_string())
}

fn all_handlers(path: &str) -> Vec<IAssocHandler> {
    handlers_with(path, ASSOC_FILTER_NONE)
}

fn handlers_with(path: &str, filter: ASSOC_FILTER) -> Vec<IAssocHandler> {
    let Some(ext) = ext_of(path) else { return Vec::new() };
    let w = wide(&ext);
    let mut out = Vec::new();
    unsafe {
        let Ok(en) = SHAssocEnumHandlers(PCWSTR(w.as_ptr()), filter) else { return out };
        loop {
            let mut h = [None];
            let mut n = 0u32;
            if en.Next(&mut h, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            if let Some(h) = h[0].take() {
                out.push(h);
            }
            if out.len() >= 64 {
                break;
            }
        }
    }
    out
}

/// The name Windows shows for the default app of `path`'s type.
fn default_app_name(path: &str) -> Option<String> {
    let ext = ext_of(path)?;
    let w = wide(&ext);
    let mut buf = vec![0u16; 512];
    let mut len = buf.len() as u32;
    unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_FRIENDLYAPPNAME, PCWSTR(w.as_ptr()), PCWSTR::null(), Some(PWSTR(buf.as_mut_ptr())), &mut len) }.ok().ok()?;
    let s = from_wide(&buf);
    (!s.is_empty()).then_some(s)
}

/// Programs from the Start menu (both the user's and all users'), as (name, exe).
pub fn start_menu_programs() -> Vec<(String, String)> {
    let mut roots = Vec::new();
    if let Some(a) = std::env::var_os("APPDATA") {
        roots.push(std::path::PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(a) = std::env::var_os("ProgramData") {
        roots.push(std::path::PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    let mut out: Vec<(String, String)> = Vec::new();
    fn walk(d: &std::path::Path, out: &mut Vec<(String, String)>, depth: u32) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 3 {
                    walk(&p, out, depth + 1);
                }
                continue;
            }
            if !p.extension().map(|x| x.eq_ignore_ascii_case("lnk")).unwrap_or(false) {
                continue;
            }
            let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let l = name.to_lowercase();
            if ["uninstall", "readme", "help", "documentation", "website", "release notes", "license"].iter().any(|w| l.contains(w)) {
                continue;
            }
            if let Some(t) = crate::shell::resolve_shortcut(&p.to_string_lossy()) {
                if t.to_lowercase().ends_with(".exe") && std::path::Path::new(&t).exists() && !out.iter().any(|o| o.1.eq_ignore_ascii_case(&t)) {
                    out.push((name, t));
                }
            }
        }
    }
    for r in roots {
        walk(&r, &mut out, 0);
    }
    out.sort_by_key(|a| a.0.to_lowercase());
    out
}

/// Everything that can open `path`: the default app first, then recommended and other
/// registered apps, then every program in the Start menu (for "it isn't listed").
pub fn apps_for(path: &str) -> Vec<AppChoice> {
    let default = default_app_name(path);
    let mut out: Vec<AppChoice> = Vec::new();
    let mut exes: Vec<String> = Vec::new();
    for h in all_handlers(path) {
        unsafe {
            let Ok(n) = h.GetName() else { continue };
            let id_name = crate::take_pwstr(n);
            let Ok(ui) = h.GetUIName() else { continue };
            let name = crate::take_pwstr(ui);
            if name.is_empty() || out.iter().any(|o| o.name == name) {
                continue;
            }
            let mut loc = PWSTR::null();
            let mut idx = 0i32;
            let icon = if h.GetIconLocation(&mut loc, &mut idx).is_ok() { icon_at(&crate::take_pwstr(loc), idx) } else { None };
            let group = if default.as_deref() == Some(name.as_str()) && !out.iter().any(|o| o.group == 0) {
                0
            } else if h.IsRecommended().is_ok() {
                1
            } else {
                2
            };
            exes.push(id_name.to_lowercase());
            out.push(AppChoice { name, id: format!("h:{id_name}"), icon, group });
        }
    }
    for (name, exe, icon) in installed_programs() {
        if exes.contains(&exe.to_lowercase()) || out.iter().any(|o| o.name.eq_ignore_ascii_case(name)) {
            continue;
        }
        out.push(AppChoice { name: name.clone(), id: format!("exe:{exe}"), icon: icon.clone(), group: 3 });
    }
    out.sort_by_key(|a| a.group);
    out
}

/// Open `path` with an app from `apps_for` (by its id).
pub fn open_with_choice(hwnd: HWND, path: &str, id: &str) -> Result<(), String> {
    if let Some(exe) = id.strip_prefix("exe:") {
        let dir = std::path::Path::new(path).parent().map(|p| p.to_string_lossy().to_string());
        return crate::shell::run(hwnd, exe, Some(&format!("\"{path}\"")), dir.as_deref()).map_err(|e| e.message());
    }
    let want = id.strip_prefix("h:").unwrap_or(id);
    let w = wide(path);
    for h in all_handlers(path) {
        unsafe {
            let name = h.GetName().map(|n| crate::take_pwstr(n)).unwrap_or_default();
            if name.eq_ignore_ascii_case(want) {
                let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).map_err(|e| e.message())?;
                let data: IDataObject = item.BindToHandler(None, &BHID_DataObject).map_err(|e| e.message())?;
                return h.Invoke(&data).map_err(|e| e.message());
            }
        }
    }
    Err("That app can no longer open this file.".into())
}

static INSTALLED: OnceLock<Vec<(String, String, Option<crate::icons::Pixels>)>> = OnceLock::new();

/// Start menu programs with their icons, read once (Rivet warms this at startup).
pub fn installed_programs() -> &'static [(String, String, Option<crate::icons::Pixels>)] {
    INSTALLED.get_or_init(|| start_menu_programs().into_iter().map(|(n, e)| {
        let i = icon_at(&e, 0);
        (n, e, i)
    }).collect())
}

/// An exe's first icon (32 px).
pub fn exe_icon(exe: &str) -> Option<crate::icons::Pixels> {
    icon_at(exe, 0)
}

