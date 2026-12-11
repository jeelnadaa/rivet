//! Rivet's window in Windows' list of open folder windows (IShellWindows), as File Explorer's
//! are. With Rivet as the default file manager, Windows opens a folder for "Show in folder"
//! (browsers' downloads, "Open file location" in other apps) by starting Rivet, then looks for a
//! folder window showing it and asks that window to select the file. Registering lets Windows
//! find Rivet and hand it the selection; apps that tell a folder window to go somewhere else
//! (BrowseObject) move Rivet too.

use std::cell::RefCell;

use windows::core::*;
use windows_core::IUnknownImpl;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::Variant::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::worker::{post, Msg};

thread_local! {
    /// (the list, our cookie in it, the object Windows talks to, the folder shown).
    static REG: RefCell<Option<(IShellWindows, i32, IDispatch, String)>> = const { RefCell::new(None) };
}

/// The folder Rivet shows, read by SelectItem (which gets a name relative to it). Shared, as
/// Windows calls Rivet's objects on COM's own threads.
static SHOWN: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn shown() -> String {
    SHOWN.lock().map(|s| s.clone()).unwrap_or_default()
}

fn path_of(pidl: *const ITEMIDLIST) -> Option<String> {
    unsafe { SHGetNameFromIDList(pidl, SIGDN_DESKTOPABSOLUTEPARSING) }.ok().map(|p| unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    })
}

fn location(path: &str) -> Option<VARIANT> {
    let w: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut pidl = std::ptr::null_mut();
    unsafe {
        SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut pidl, 0, None).ok()?;
        let v = InitVariantFromBuffer(pidl as *const _, ILGetSize(Some(pidl)));
        CoTaskMemFree(Some(pidl as *const _));
        v.ok()
    }
}

/// Add Rivet's window to the list (only while Rivet is the default file manager, so File
/// Explorer never mistakes Rivet for one of its own windows otherwise).
pub fn register(hwnd: HWND, folder: &str) {
    if !rivet_win::system::is_default_file_manager() {
        return;
    }
    unsafe {
        let Ok(list) = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL) else { return };
        let view: IShellFolderViewDual = FolderView { hwnd }.into();
        let Ok(view) = view.cast::<IDispatch>() else { return };
        let browser: IWebBrowser2 = Browser { hwnd, view }.into();
        let Ok(disp) = browser.cast::<IDispatch>() else { return };
        // Announce the folder first (as File Explorer does for a new window): an app that just
        // launched Rivet for "Show in folder" is waiting for a window at that folder.
        if let Some(v) = location(folder) {
            let tid = windows::Win32::System::Threading::GetCurrentThreadId() as i32;
            let _ = list.RegisterPending(tid, &v, &VARIANT::default(), SWC_BROWSER);
        }
        let r = list.Register(&disp, hwnd.0 as i32, SWC_BROWSER);
        if let Ok(cookie) = r {
            REG.with(|r| *r.borrow_mut() = Some((list, cookie, disp, String::new())));
        }
    }
}

/// Tell Windows which folder Rivet shows now (disk folders, drives, phones).
pub fn navigated(path: &str) {
    REG.with(|r| {
        let mut r = r.borrow_mut();
        let Some((list, cookie, _, shown)) = r.as_mut() else { return };
        if shown.as_str() == path || path.starts_with("rivet:") {
            return;
        }
        if let Some(v) = location(path) {
            unsafe {
                let _ = list.OnNavigate(*cookie, &v);
            }
            *shown = path.to_string();
            if let Ok(mut s) = SHOWN.lock() {
                *s = path.to_string();
            }
        }
    });
}

pub fn revoke() {
    REG.with(|r| {
        if let Some((list, cookie, _, _)) = r.borrow_mut().take() {
            unsafe {
                let _ = list.Revoke(cookie);
            }
        }
    });
}

/// The window as Windows' automation sees a folder window (IWebBrowser2), plus the Shell
/// browser interfaces in-process callers use.
#[implement(IWebBrowser2, IServiceProvider, IShellBrowser)]
struct Browser {
    hwnd: HWND,
    /// The window's document: the folder view, where "Show in folder" selects the item.
    view: IDispatch,
}

#[implement(IShellFolderViewDual, IServiceProvider, IShellView)]
struct FolderView {
    hwnd: HWND,
}

/// IShellFolderViewDual::SelectItem: the item comes as a path, an item ID list, or a FolderItem.
fn select_item(v: *const VARIANT, flags: i32) -> Result<()> {
    if v.is_null() || flags & SVSI_SELECT.0 == 0 {
        return Ok(());
    }
    let v = unsafe { &*v };
    let path = if let Ok(b) = BSTR::try_from(v) {
        Some(b.to_string())
    } else if let Ok(d) = IDispatch::try_from(v) {
        d.cast::<FolderItem>().ok().and_then(|f| unsafe { f.Path() }.ok()).map(|b| b.to_string())
    } else {
        // VT_ARRAY | VT_UI1: an item ID list, relative to the folder shown or absolute.
        unsafe {
            let a = v.Anonymous.Anonymous.Anonymous.parray;
            if v.vt().0 == (VT_ARRAY.0 | VT_UI1.0) && !a.is_null() {
                let pidl = (*a).pvData as *const ITEMIDLIST;
                path_of(pidl).filter(|p| p.contains('\\') || p.starts_with("::"))
            } else {
                None
            }
        }
    };
    if let Some(p) = path {
        let folder = std::path::Path::new(&p).parent().map(|x| x.to_string_lossy().into_owned()).unwrap_or_else(shown);
        post(Msg::ShellOpen { folder, select: Some(p) });
    }
    Ok(())
}

fn notimpl<T>() -> Result<T> {
    Err(E_NOTIMPL.into())
}

impl IDispatch_Impl for Browser_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        notimpl()
    }
    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> {
        Err(DISP_E_UNKNOWNNAME.into())
    }
    fn Invoke(&self, _: i32, _: *const GUID, _: u32, _: DISPATCH_FLAGS, _: *const DISPPARAMS, _: *mut VARIANT, _: *mut EXCEPINFO, _: *mut u32) -> Result<()> {
        Err(DISP_E_MEMBERNOTFOUND.into())
    }
}

impl IWebBrowser_Impl for Browser_Impl {
    fn GoBack(&self) -> windows::core::Result<()> {
        notimpl()
    }
    fn GoForward(&self) -> windows::core::Result<()> {
        notimpl()
    }
    fn GoHome(&self) -> windows::core::Result<()> {
        notimpl()
    }
    fn GoSearch(&self) -> windows::core::Result<()> {
        notimpl()
    }
    fn Navigate(&self, _url: &windows::core::BSTR, _flags: *const windows::Win32::System::Variant::VARIANT, _targetframename: *const windows::Win32::System::Variant::VARIANT, _postdata: *const windows::Win32::System::Variant::VARIANT, _headers: *const windows::Win32::System::Variant::VARIANT) -> windows::core::Result<()> {
        notimpl()
    }
    fn Refresh(&self) -> windows::core::Result<()> {
        notimpl()
    }
    fn Refresh2(&self, _level: *const windows::Win32::System::Variant::VARIANT) -> windows::core::Result<()> {
        notimpl()
    }
    fn Stop(&self) -> windows::core::Result<()> {
        notimpl()
    }
    fn Application(&self) -> windows::core::Result<windows::Win32::System::Com::IDispatch> {
        notimpl()
    }
    fn Parent(&self) -> windows::core::Result<windows::Win32::System::Com::IDispatch> {
        notimpl()
    }
    fn Container(&self) -> windows::core::Result<windows::Win32::System::Com::IDispatch> {
        notimpl()
    }
    fn Document(&self) -> windows::core::Result<windows::Win32::System::Com::IDispatch> {
        Ok(self.view.clone())
    }
    fn TopLevelContainer(&self) -> windows::core::Result<windows::Win32::Foundation::VARIANT_BOOL> {
        notimpl()
    }
    fn Type(&self) -> windows::core::Result<windows::core::BSTR> {
        notimpl()
    }
    fn Left(&self) -> windows::core::Result<i32> {
        notimpl()
    }
    fn SetLeft(&self, _left: i32) -> windows::core::Result<()> {
        notimpl()
    }
    fn Top(&self) -> windows::core::Result<i32> {
        notimpl()
    }
    fn SetTop(&self, _top: i32) -> windows::core::Result<()> {
        notimpl()
    }
    fn Width(&self) -> windows::core::Result<i32> {
        notimpl()
    }
    fn SetWidth(&self, _width: i32) -> windows::core::Result<()> {
        notimpl()
    }
    fn Height(&self) -> windows::core::Result<i32> {
        notimpl()
    }
    fn SetHeight(&self, _height: i32) -> windows::core::Result<()> {
        notimpl()
    }
    fn LocationName(&self) -> windows::core::Result<windows::core::BSTR> {
        Ok(BSTR::from(shown().rsplit('\\').next().unwrap_or_default()))
    }
    fn LocationURL(&self) -> windows::core::Result<windows::core::BSTR> {
        Ok(BSTR::from(shown()))
    }
    fn Busy(&self) -> windows::core::Result<windows::Win32::Foundation::VARIANT_BOOL> {
        Ok(VARIANT_FALSE)
    }
}

impl IWebBrowserApp_Impl for Browser_Impl {
    fn Quit(&self) -> windows::core::Result<()> {
        notimpl()
    }
    fn ClientToWindow(&self, _pcx: *mut i32, _pcy: *mut i32) -> windows::core::Result<()> {
        notimpl()
    }
    fn PutProperty(&self, _property: &windows::core::BSTR, _vtvalue: &windows::Win32::System::Variant::VARIANT) -> windows::core::Result<()> {
        notimpl()
    }
    fn GetProperty(&self, _property: &windows::core::BSTR) -> windows::core::Result<windows::Win32::System::Variant::VARIANT> {
        notimpl()
    }
    fn Name(&self) -> windows::core::Result<windows::core::BSTR> {
        notimpl()
    }
    fn HWND(&self) -> windows::core::Result<windows::Win32::Foundation::SHANDLE_PTR> {
        Ok(SHANDLE_PTR(self.hwnd.0 as isize))
    }
    fn FullName(&self) -> windows::core::Result<windows::core::BSTR> {
        notimpl()
    }
    fn Path(&self) -> windows::core::Result<windows::core::BSTR> {
        notimpl()
    }
    fn Visible(&self) -> windows::core::Result<windows::Win32::Foundation::VARIANT_BOOL> {
        Ok(VARIANT_TRUE)
    }
    fn SetVisible(&self, _value: windows::Win32::Foundation::VARIANT_BOOL) -> windows::core::Result<()> {
        notimpl()
    }
    fn StatusBar(&self) -> windows::core::Result<windows::Win32::Foundation::VARIANT_BOOL> {
        notimpl()
    }
    fn SetStatusBar(&self, _value: windows::Win32::Foundation::VARIANT_BOOL) -> windows::core::Result<()> {
        notimpl()
    }
    fn StatusText(&self) -> windows::core::Result<windows::core::BSTR> {
        notimpl()
    }
    fn SetStatusText(&self, _statustext: &windows::core::BSTR) -> windows::core::Result<()> {
        notimpl()
    }
    fn ToolBar(&self) -> windows::core::Result<i32> {
        notimpl()
    }
    fn SetToolBar(&self, _value: i32) -> windows::core::Result<()> {
        notimpl()
    }
    fn MenuBar(&self) -> windows::core::Result<windows::Win32::Foundation::VARIANT_BOOL> {
        notimpl()
    }
    fn SetMenuBar(&self, _value: windows::Win32::Foundation::VARIANT_BOOL) -> windows::core::Result<()> {
        notimpl()
    }
    fn FullScreen(&self) -> windows::core::Result<windows::Win32::Foundation::VARIANT_BOOL> {
        notimpl()
    }
    fn SetFullScreen(&self, _bfullscreen: windows::Win32::Foundation::VARIANT_BOOL) -> windows::core::Result<()> {
        notimpl()
    }
}

impl IWebBrowser2_Impl for Browser_Impl {
    fn Navigate2(&self, _url: *const windows::Win32::System::Variant::VARIANT, _flags: *const windows::Win32::System::Variant::VARIANT, _targetframename: *const windows::Win32::System::Variant::VARIANT, _postdata: *const windows::Win32::System::Variant::VARIANT, _headers: *const windows::Win32::System::Variant::VARIANT) -> windows::core::Result<()> {
        notimpl()
    }
    fn QueryStatusWB(&self, _cmdid: windows::Win32::System::Ole::OLECMDID) -> windows::core::Result<windows::Win32::System::Ole::OLECMDF> {
        notimpl()
    }
    fn ExecWB(&self, _cmdid: windows::Win32::System::Ole::OLECMDID, _cmdexecopt: windows::Win32::System::Ole::OLECMDEXECOPT, _pvain: *const windows::Win32::System::Variant::VARIANT, _pvaout: *mut windows::Win32::System::Variant::VARIANT) -> windows::core::Result<()> {
        notimpl()
    }
    fn ShowBrowserBar(&self, _pvaclsid: *const windows::Win32::System::Variant::VARIANT, _pvarshow: *const windows::Win32::System::Variant::VARIANT, _pvarsize: *const windows::Win32::System::Variant::VARIANT) -> windows::core::Result<()> {
        notimpl()
    }
    fn ReadyState(&self) -> windows::core::Result<windows::Win32::System::Ole::READYSTATE> {
        Ok(READYSTATE_COMPLETE)
    }
    fn Offline(&self) -> windows::core::Result<windows::Win32::Foundation::VARIANT_BOOL> {
        notimpl()
    }
    fn SetOffline(&self, _boffline: windows::Win32::Foundation::VARIANT_BOOL) -> windows::core::Result<()> {
        notimpl()
    }
    fn Silent(&self) -> windows::core::Result<windows::Win32::Foundation::VARIANT_BOOL> {
        notimpl()
    }
    fn SetSilent(&self, _bsilent: windows::Win32::Foundation::VARIANT_BOOL) -> windows::core::Result<()> {
        notimpl()
    }
    fn RegisterAsBrowser(&self) -> windows::core::Result<windows::Win32::Foundation::VARIANT_BOOL> {
        notimpl()
    }
    fn SetRegisterAsBrowser(&self, _bregister: windows::Win32::Foundation::VARIANT_BOOL) -> windows::core::Result<()> {
        notimpl()
    }
    fn RegisterAsDropTarget(&self) -> windows::core::Result<windows::Win32::Foundation::VARIANT_BOOL> {
        notimpl()
    }
    fn SetRegisterAsDropTarget(&self, _bregister: windows::Win32::Foundation::VARIANT_BOOL) -> windows::core::Result<()> {
        notimpl()
    }
    fn TheaterMode(&self) -> windows::core::Result<windows::Win32::Foundation::VARIANT_BOOL> {
        notimpl()
    }
    fn SetTheaterMode(&self, _bregister: windows::Win32::Foundation::VARIANT_BOOL) -> windows::core::Result<()> {
        notimpl()
    }
    fn AddressBar(&self) -> windows::core::Result<windows::Win32::Foundation::VARIANT_BOOL> {
        notimpl()
    }
    fn SetAddressBar(&self, _value: windows::Win32::Foundation::VARIANT_BOOL) -> windows::core::Result<()> {
        notimpl()
    }
    fn Resizable(&self) -> windows::core::Result<windows::Win32::Foundation::VARIANT_BOOL> {
        notimpl()
    }
    fn SetResizable(&self, _value: windows::Win32::Foundation::VARIANT_BOOL) -> windows::core::Result<()> {
        notimpl()
    }
}

impl IShellFolderViewDual_Impl for FolderView_Impl {
    fn Application(&self) -> windows::core::Result<windows::Win32::System::Com::IDispatch> {
        notimpl()
    }
    fn Parent(&self) -> windows::core::Result<windows::Win32::System::Com::IDispatch> {
        notimpl()
    }
    fn Folder(&self) -> windows::core::Result<Folder> {
        notimpl()
    }
    fn SelectedItems(&self) -> windows::core::Result<FolderItems> {
        notimpl()
    }
    fn FocusedItem(&self) -> windows::core::Result<FolderItem> {
        notimpl()
    }
    fn SelectItem(&self, pvfi: *const windows::Win32::System::Variant::VARIANT, dwflags: i32) -> windows::core::Result<()> {
        select_item(pvfi, dwflags)
    }
    fn PopupItemMenu(&self, _pfi: windows::core::Ref<FolderItem>, _vx: &windows::Win32::System::Variant::VARIANT, _vy: &windows::Win32::System::Variant::VARIANT) -> windows::core::Result<windows::core::BSTR> {
        notimpl()
    }
    fn Script(&self) -> windows::core::Result<windows::Win32::System::Com::IDispatch> {
        notimpl()
    }
    fn ViewOptions(&self) -> windows::core::Result<i32> {
        notimpl()
    }
}

impl IDispatch_Impl for FolderView_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        notimpl()
    }
    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> {
        Err(DISP_E_UNKNOWNNAME.into())
    }
    fn Invoke(&self, _: i32, _: *const GUID, _: u32, _: DISPATCH_FLAGS, _: *const DISPPARAMS, _: *mut VARIANT, _: *mut EXCEPINFO, _: *mut u32) -> Result<()> {
        Err(DISP_E_MEMBERNOTFOUND.into())
    }
}

impl IServiceProvider_Impl for FolderView_Impl {
    fn QueryService(&self, service: *const GUID, riid: *const GUID, ppv: *mut *mut core::ffi::c_void) -> Result<()> {
        let s = unsafe { *service };
        // SID_SFolderView (the IFolderView IID): the view itself.
        if s == IFolderView::IID || s == IShellView::IID {
            let unk: IUnknown = self.to_interface();
            return unsafe { unk.query(riid, ppv) }.ok();
        }
        Err(E_NOINTERFACE.into())
    }
}

impl IServiceProvider_Impl for Browser_Impl {
    fn QueryService(&self, service: *const GUID, riid: *const GUID, ppv: *mut *mut core::ffi::c_void) -> Result<()> {
        let s = unsafe { *service };
        // SID_SShellBrowser is the IShellBrowser IID.
        if s == SID_STopLevelBrowser || s == IShellBrowser::IID {
            let unk: IUnknown = self.to_interface();
            return unsafe { unk.query(riid, ppv) }.ok();
        }
        Err(E_NOINTERFACE.into())
    }
}

impl IOleWindow_Impl for Browser_Impl {
    fn GetWindow(&self) -> Result<HWND> {
        Ok(self.hwnd)
    }
    fn ContextSensitiveHelp(&self, _: BOOL) -> Result<()> {
        notimpl()
    }
}

impl IOleWindow_Impl for FolderView_Impl {
    fn GetWindow(&self) -> Result<HWND> {
        Ok(self.hwnd)
    }
    fn ContextSensitiveHelp(&self, _: BOOL) -> Result<()> {
        notimpl()
    }
}

impl IShellBrowser_Impl for Browser_Impl {
    fn InsertMenusSB(&self, _: HMENU, _: *mut OLEMENUGROUPWIDTHS) -> Result<()> {
        notimpl()
    }
    fn SetMenuSB(&self, _: HMENU, _: isize, _: HWND) -> Result<()> {
        notimpl()
    }
    fn RemoveMenusSB(&self, _: HMENU) -> Result<()> {
        notimpl()
    }
    fn SetStatusTextSB(&self, _: &PCWSTR) -> Result<()> {
        notimpl()
    }
    fn EnableModelessSB(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn TranslateAcceleratorSB(&self, _: *const MSG, _: u16) -> Result<()> {
        Err(S_FALSE.into())
    }
    fn BrowseObject(&self, pidl: *const ITEMIDLIST, _: u32) -> Result<()> {
        // Another app asks this folder window to go somewhere: Rivet goes there.
        let full = if pidl.is_null() { None } else { path_of(pidl) };
        if let Some(p) = full {
            post(Msg::ShellOpen { folder: p, select: None });
        }
        Ok(())
    }
    fn GetViewStateStream(&self, _: u32) -> Result<IStream> {
        notimpl()
    }
    fn GetControlWindow(&self, _: u32) -> Result<HWND> {
        notimpl()
    }
    fn SendControlMsg(&self, _: u32, _: u32, _: WPARAM, _: LPARAM, _: *mut LRESULT) -> Result<()> {
        notimpl()
    }
    fn QueryActiveShellView(&self) -> Result<IShellView> {
        self.view.cast()
    }
    fn OnViewWindowActive(&self, _: Ref<IShellView>) -> Result<()> {
        Ok(())
    }
    fn SetToolbarItems(&self, _: *const TBBUTTON, _: u32, _: u32) -> Result<()> {
        notimpl()
    }
}

impl IShellView_Impl for FolderView_Impl {
    fn TranslateAccelerator(&self, _: *const MSG) -> HRESULT {
        S_FALSE
    }
    fn EnableModeless(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn UIActivate(&self, _: u32) -> Result<()> {
        Ok(())
    }
    fn Refresh(&self) -> Result<()> {
        Ok(())
    }
    fn CreateViewWindow(&self, _: Ref<IShellView>, _: *const FOLDERSETTINGS, _: Ref<IShellBrowser>, _: *const RECT) -> Result<HWND> {
        notimpl()
    }
    fn DestroyViewWindow(&self) -> Result<()> {
        notimpl()
    }
    fn GetCurrentInfo(&self) -> Result<FOLDERSETTINGS> {
        Ok(FOLDERSETTINGS { ViewMode: FVM_DETAILS.0 as u32, fFlags: 0 })
    }
    fn AddPropertySheetPages(&self, _: u32, _: LPFNSVADDPROPSHEETPAGE, _: LPARAM) -> Result<()> {
        notimpl()
    }
    fn SaveViewState(&self) -> Result<()> {
        Ok(())
    }
    fn SelectItem(&self, pidl: *const ITEMIDLIST, flags: u32) -> Result<()> {
        // "Show in folder": select the item (its ID is relative to the folder Rivet shows).
        if pidl.is_null() || flags & SVSI_SELECT.0 as u32 == 0 {
            return Ok(());
        }
        let folder = shown();
        let w: Vec<u16> = folder.encode_utf16().chain(std::iter::once(0)).collect();
        let mut parent = std::ptr::null_mut();
        unsafe {
            SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut parent, 0, None)?;
            let full = ILCombine(Some(parent), Some(pidl));
            CoTaskMemFree(Some(parent as *const _));
            if !full.is_null() {
                if let Some(p) = path_of(full) {
                    post(Msg::ShellOpen { folder: folder.clone(), select: Some(p) });
                }
                ILFree(Some(full));
            }
        }
        Ok(())
    }
    fn GetItemObject(&self, _: &_SVGIO, _: *const GUID, _: *mut *mut core::ffi::c_void) -> Result<()> {
        notimpl()
    }
}
