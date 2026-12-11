//! OLE drag and drop.
//!
//! Source: Rivet hands the Shell's own data object to DoDragDrop, so drops into Explorer, the
//! desktop, mail clients and other apps work like dragging from Explorer.
//! Target: Rivet works out which folder is under the cursor and forwards the whole drag to that
//! folder's Shell drop target. Move vs copy across volumes, Ctrl / Shift / Alt modifiers, the
//! right-drag menu, virtual files (mail attachments, phones) and conflict prompts are therefore
//! Explorer's own behaviour.

use crate::shell::{item_for, Pidls};
use std::cell::RefCell;
use windows::core::{implement, Interface, Ref, BOOL, HRESULT};
use windows::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HWND, POINT, POINTL, S_OK};
use windows::Win32::System::Com::{CoCreateInstance, IDataObject, CLSCTX_INPROC_SERVER, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_RBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::*;

#[implement(IDropSource)]
struct Source;

impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            DRAGDROP_S_CANCEL
        } else if keys.0 & (MK_LBUTTON.0 | MK_RBUTTON.0) == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }
    fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Start a drag of `paths` (blocking until the drop finishes). Returns the effect performed.
pub fn drag_files(paths: &[String]) -> DROPEFFECT {
    let Ok(obj) = crate::shell::data_object(paths) else { return DROPEFFECT_NONE };
    // The Shell data object already carries a drag image when created through the item array;
    // the helper adds the standard thumbnail stack for good measure.
    let src: IDropSource = Source.into();
    let mut eff = DROPEFFECT_NONE;
    unsafe {
        let _ = DoDragDrop(&obj, &src, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK, &mut eff);
    }
    eff
}

/// Callbacks from the drop target into the UI.
pub trait DropHost {
    /// Folder (or file-system container) under client point (x, y), if any.
    fn folder_at(&self, x: i32, y: i32) -> Option<String>;
    /// Highlight the folder being hovered (None clears).
    fn hover(&self, folder: Option<&str>, x: i32, y: i32);
    /// A drop completed into `folder`.
    fn dropped(&self, folder: &str);
    /// Files dropped on a file-system folder. `effect` is the one the user chose (copy, move or
    /// link); `ask` is set for a right-button drag. Return true to run the transfer yourself
    /// (with your own progress and conflict UI) instead of the Shell.
    fn drop_files(&self, _folder: &str, _paths: Vec<String>, _effect: DROPEFFECT, _ask: bool) -> bool {
        false
    }
}

/// File paths carried by a data object (CF_HDROP), if it has any.
pub fn data_paths(d: &IDataObject) -> Vec<String> {
    let fe = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe {
        let Ok(mut m) = d.GetData(&fe) else { return shell_item_paths(d) };
        let paths = crate::clip::paths_from_hdrop(HDROP(m.u.hGlobal.0));
        ReleaseStgMedium(&mut m);
        paths
    }
}

/// Items with no disk path (a phone's files): their Shell parsing names, read from the
/// "Shell IDList Array" (CIDA: a parent ID list and one relative ID list per item).
fn shell_item_paths(d: &IDataObject) -> Vec<String> {
    let v = cida_paths(d);
    if !v.is_empty() {
        return v;
    }
    shell_array_paths(d)
}

fn cida_paths(d: &IDataObject) -> Vec<String> {
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{ILCombine, ILFree, IShellItem, SHCreateItemFromIDList, SIGDN_DESKTOPABSOLUTEPARSING};
    let name = crate::wide("Shell IDList Array");
    let cf = unsafe { windows::Win32::System::DataExchange::RegisterClipboardFormatW(windows::core::PCWSTR(name.as_ptr())) };
    let fe = FORMATETC { cfFormat: cf as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    let mut out = Vec::new();
    unsafe {
        let Ok(mut m) = d.GetData(&fe) else { return out };
        let g = m.u.hGlobal;
        let base = windows::Win32::System::Memory::GlobalLock(g) as *const u8;
        if !base.is_null() {
            let count = *(base as *const u32) as usize;
            let offs = base.add(4) as *const u32;
            let parent = base.add(*offs as usize) as *const ITEMIDLIST;
            for i in 0..count {
                let child = base.add(*offs.add(i + 1) as usize) as *const ITEMIDLIST;
                let full = ILCombine(Some(parent), Some(child));
                if !full.is_null() {
                    if let Ok(it) = SHCreateItemFromIDList::<IShellItem>(full) {
                        let p = crate::shell::display_name(&it, SIGDN_DESKTOPABSOLUTEPARSING);
                        if !p.is_empty() {
                            out.push(p);
                        }
                    }
                    ILFree(Some(full));
                }
            }
            let _ = windows::Win32::System::Memory::GlobalUnlock(g);
        }
        ReleaseStgMedium(&mut m);
    }
    out
}

fn shell_array_paths(d: &IDataObject) -> Vec<String> {
    use windows::Win32::UI::Shell::{IShellItemArray, SHCreateShellItemArrayFromDataObject, SIGDN_DESKTOPABSOLUTEPARSING};
    let Ok(arr) = (unsafe { SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(d) }) else { return Vec::new() };
    let n = unsafe { arr.GetCount() }.unwrap_or(0);
    (0..n).filter_map(|i| unsafe { arr.GetItemAt(i) }.ok()).map(|it| crate::shell::display_name(&it, SIGDN_DESKTOPABSOLUTEPARSING)).filter(|p| !p.is_empty()).collect()
}

struct State {
    /// The drag started with the right button (ask what to do on drop).
    right: bool,
    data: Option<IDataObject>,
    folder: Option<String>,
    target: Option<IDropTarget>,
}

#[implement(IDropTarget)]
pub struct Target {
    hwnd: HWND,
    host: Box<dyn DropHost>,
    state: RefCell<State>,
    helper: Option<IDropTargetHelper>,
}

fn shell_target(hwnd: HWND, folder: &str) -> Option<IDropTarget> {
    // Use the item's own drop target (works for folders, drives, zip folders and executables).
    let pidls = Pidls::parse(&[folder.to_string()]).ok()?;
    unsafe {
        let mut last = std::ptr::null_mut();
        let parent: IShellFolder = SHBindToParent(pidls.0[0], Some(&mut last)).ok()?;
        let child = ILFindLastID(pidls.0[0]) as *const _;
        if let Ok(t) = parent.GetUIObjectOf::<IDropTarget>(hwnd, &[child], None) {
            return Some(t);
        }
        // Roots such as C:\ have no parent folder object; ask the item itself.
        let it = item_for(folder).ok()?;
        let sf: IShellFolder = it.BindToHandler(None, &BHID_SFObject).ok()?;
        sf.CreateViewObject(hwnd).ok()
    }
}

impl Target {
    fn client(&self, pt: &POINTL) -> POINT {
        let mut p = POINT { x: pt.x, y: pt.y };
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::ScreenToClient(self.hwnd, &mut p);
        }
        p
    }

    fn retarget(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) {
        let c = self.client(pt);
        let folder = self.host.folder_at(c.x, c.y);
        let mut st = self.state.borrow_mut();
        // Rivet's own targets ("rivet:..." such as navigation pane groups) take a link to the
        // files: nothing is copied or moved.
        if let Some(f) = folder.as_ref().filter(|f| f.starts_with("rivet:")) {
            if let Some(t) = st.target.take() {
                unsafe {
                    let _ = t.DragLeave();
                }
            }
            st.folder = Some(f.clone());
            unsafe {
                *effect = if st.data.is_some() { DROPEFFECT_LINK } else { DROPEFFECT_NONE };
            }
            self.host.hover(Some(f), c.x, c.y);
            return;
        }
        if folder != st.folder {
            if let Some(t) = st.target.take() {
                unsafe {
                    let _ = t.DragLeave();
                }
            }
            st.folder = folder.clone();
            if let (Some(f), Some(d)) = (&folder, st.data.clone()) {
                st.target = shell_target(self.hwnd, f);
                if let Some(t) = &st.target {
                    unsafe {
                        let _ = t.DragEnter(&d, keys, *pt, effect);
                    }
                    self.host.hover(Some(f), c.x, c.y);
                    return;
                }
            }
        }
        match (&st.target, &st.folder) {
            (Some(t), Some(f)) => unsafe {
                if t.DragOver(keys, *pt, effect).is_err() {
                    *effect = DROPEFFECT_NONE;
                }
                self.host.hover(Some(f), c.x, c.y);
            },
            _ => unsafe {
                *effect = DROPEFFECT_NONE;
                self.host.hover(None, c.x, c.y);
            },
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
        {
            let mut st = self.state.borrow_mut();
            st.data = data.cloned();
            st.right = keys.0 & MK_RBUTTON.0 != 0;
            st.folder = None;
            st.target = None;
        }
        self.retarget(keys, pt, effect);
        if let (Some(h), Some(d)) = (&self.helper, data.as_ref()) {
            let p = POINT { x: pt.x, y: pt.y };
            unsafe {
                let _ = h.DragEnter(self.hwnd, d, &p, *effect);
            }
        }
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
        self.retarget(keys, pt, effect);
        if let Some(h) = &self.helper {
            let p = POINT { x: pt.x, y: pt.y };
            unsafe {
                let _ = h.DragOver(&p, *effect);
            }
        }
        Ok(())
    }
    fn DragLeave(&self) -> windows::core::Result<()> {
        let mut st = self.state.borrow_mut();
        if let Some(t) = st.target.take() {
            unsafe {
                let _ = t.DragLeave();
            }
        }
        st.data = None;
        st.folder = None;
        self.host.hover(None, 0, 0);
        if let Some(h) = &self.helper {
            unsafe {
                let _ = h.DragLeave();
            }
        }
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> windows::core::Result<()> {
        self.retarget(keys, pt, effect);
        if let (Some(h), Some(d)) = (&self.helper, data.as_ref()) {
            let p = POINT { x: pt.x, y: pt.y };
            unsafe {
                let _ = h.Drop(d, &p, *effect);
            }
        }
        let (target, folder, right) = {
            let mut st = self.state.borrow_mut();
            st.data = None;
            (st.target.take(), st.folder.take(), st.right)
        };
        self.host.hover(None, 0, 0);
        if let (Some(f), Some(d)) = (folder.as_ref().filter(|f| f.starts_with("rivet:")), data.as_ref()) {
            let paths = data_paths(d);
            if !paths.is_empty() && self.host.drop_files(f, paths, DROPEFFECT_LINK, false) {
                unsafe {
                    *effect = DROPEFFECT_LINK;
                }
            } else {
                unsafe {
                    *effect = DROPEFFECT_NONE;
                }
            }
            return Ok(());
        }
        if let (Some(t), Some(f), Some(d)) = (&target, &folder, data.as_ref()) {
            let paths = if crate::fs::is_dir(f) { data_paths(d) } else { Vec::new() };
            let eff = unsafe { *effect };
            if !paths.is_empty() && (right || eff.0 & (DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0) != 0) && self.host.drop_files(f, paths, eff, right) {
                unsafe {
                    let _ = t.DragLeave();
                    // A move is done by Rivet, so the source must not delete anything itself.
                    *effect = if eff.0 & DROPEFFECT_MOVE.0 != 0 || right { DROPEFFECT_NONE } else { eff };
                }
                return Ok(());
            }
        }
        match (target, folder, data.as_ref()) {
            (Some(t), Some(f), Some(d)) => unsafe {
                let r = t.Drop(d, keys, *pt, effect);
                if r.is_ok() {
                    self.host.dropped(&f);
                }
                r
            },
            _ => unsafe {
                *effect = DROPEFFECT_NONE;
                Ok(())
            },
        }
    }
}

/// Register `hwnd` as a drop target. Keep the returned interface alive for the window's lifetime.
pub fn register(hwnd: HWND, host: Box<dyn DropHost>) -> windows::core::Result<IDropTarget> {
    let helper: Option<IDropTargetHelper> = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok();
    let t: IDropTarget = Target { hwnd, host, state: RefCell::new(State { right: false, data: None, folder: None, target: None }), helper }.into();
    unsafe { RegisterDragDrop(hwnd, &t)? };
    Ok(t)
}

pub fn revoke(hwnd: HWND) {
    unsafe {
        let _ = RevokeDragDrop(hwnd);
    }
}

#[allow(dead_code)]
fn _check(o: &IDataObject) -> windows::core::Result<IDataObject> {
    o.cast()
}
