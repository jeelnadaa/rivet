//! UI Automation provider, so Narrator, NVDA, JAWS and automation tools can read and operate the
//! custom-drawn parts of the window: caption and command buttons, tabs, breadcrumbs, the navigation
//! tree and every file list.
//!
//! Elements are identified by a stable `Key` (a path or a hit kind), never by index, and are
//! resolved against the live `App` on each call. Calls arrive on the UI thread
//! (`ProviderOptions_UseComThreading`). Anything that changes state is posted back to the window
//! as `WM_APP_UIA`, so it never runs inside a UIA callback.
#![allow(non_upper_case_globals)] // UIA_* ids are matched as patterns

use crate::app::{App, Hit};
use crate::input::Button;
use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use windows::core::{implement, IUnknownImpl, Error, IUnknown, Interface, Result, BOOL, BSTR, HRESULT};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4, VT_UNKNOWN};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE, WM_APP, WM_SYSCOMMAND};

pub const WM_APP_UIA: u32 = WM_APP + 21;
const ROOT_OBJECT_ID: i32 = -25; // UiaRootObjectId
const HEADER_ITEM: i32 = 50035; // UIA_HeaderItemControlTypeId

#[derive(Clone, PartialEq, Debug)]
pub enum Key {
    Root,
    Ctl(Hit),
    Tree,
    Nav(String),
    List(usize),
    Item(usize, String),
}

/// A state change requested through UIA, run later from the window procedure.
pub enum Action {
    Click(Hit),
    Select(usize, String, u8),
    Open(usize, String),
    Scroll(usize, String),
    Expand(String, bool),
    Navigate(String),
}

thread_local! {
    static ROOT: RefCell<Option<IRawElementProviderSimple>> = const { RefCell::new(None) };
    static LAST_FOCUS: RefCell<Option<Key>> = const { RefCell::new(None) };
}

fn gone() -> Error {
    Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

fn read<R>(f: impl FnOnce(&mut App) -> Option<R>) -> Result<R> {
    crate::with_app(f).flatten().ok_or_else(gone)
}

fn simple(hwnd: HWND, key: Key) -> IRawElementProviderSimple {
    Node { hwnd, key }.into()
}

fn fragment(hwnd: HWND, key: Key) -> IRawElementProviderFragment {
    Node { hwnd, key }.into()
}

fn post(hwnd: HWND, a: Action) {
    let raw = Box::into_raw(Box::new(a));
    unsafe {
        if PostMessageW(Some(hwnd), WM_APP_UIA, WPARAM(0), LPARAM(raw as isize)).is_err() {
            drop(Box::from_raw(raw));
        }
    }
}

// ---------- the model ----------

/// Hits that are operable controls worth exposing (the rest are surfaces or resize grips).
fn is_control(h: &Hit) -> bool {
    !matches!(
        h,
        Hit::Caption
            | Hit::Address
            | Hit::Search
            | Hit::Nav(_)
            | Hit::NavToggle(_)
            | Hit::NavResize
            | Hit::InspectorResize
            | Hit::Pane(_)
            | Hit::ColResize(..)
            | Hit::VScroll(_)
            | Hit::ScrollBar(_)
            | Hit::Group(..)
            | Hit::Overlay
            | Hit::Checkbox(..)
    )
}

fn controls(app: &App) -> Vec<Hit> {
    let mut out: Vec<Hit> = Vec::new();
    for (_, h) in &app.hits {
        if is_control(h) && !out.contains(h) {
            out.push(h.clone());
        }
    }
    out
}

fn pane_count(app: &App) -> usize {
    app.ws.tab().panes.len()
}

fn children(app: &App, key: &Key) -> Vec<Key> {
    match key {
        Key::Root => {
            let mut v: Vec<Key> = controls(app).into_iter().map(Key::Ctl).collect();
            if app.settings.show_nav_pane {
                v.push(Key::Tree);
            }
            v.extend((0..pane_count(app)).map(Key::List));
            v
        }
        Key::Tree => app.nav_nodes.iter().filter(|n| !n.section).map(|n| Key::Nav(n.path.clone())).collect(),
        Key::List(p) => match app.views.get(&app.key_for_pane(*p)) {
            Some(v) => v.order.iter().map(|&i| Key::Item(*p, v.items[i].path.clone())).collect(),
            None => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn parent(key: &Key) -> Option<Key> {
    match key {
        Key::Root => None,
        Key::Ctl(_) | Key::Tree | Key::List(_) => Some(Key::Root),
        Key::Nav(_) => Some(Key::Tree),
        Key::Item(p, _) => Some(Key::List(*p)),
    }
}

fn item_pos(app: &App, p: usize, path: &str) -> Option<usize> {
    app.views.get(&app.key_for_pane(p))?.pos_of(path)
}

fn exists(app: &App, key: &Key) -> bool {
    match key {
        Key::Root | Key::Tree => true,
        Key::List(p) => *p < pane_count(app),
        Key::Item(p, path) => item_pos(app, *p, path).is_some(),
        Key::Nav(path) => app.nav_nodes.iter().any(|n| !n.section && n.path == *path),
        Key::Ctl(h) => app.hits.iter().any(|(_, x)| x == h),
    }
}

fn focus_key(app: &App) -> Option<Key> {
    if app.overlay.is_some() || app.editing.is_some() {
        return None;
    }
    if app.focus_nav {
        let n = app.nav_nodes.get(app.nav_focus)?;
        return Some(Key::Nav(n.path.clone()));
    }
    let p = app.ws.tab().active_pane;
    let v = app.views.get(&app.key_for_pane(p))?;
    match v.sel.focus.and_then(|f| v.item_at(f)) {
        Some(it) => Some(Key::Item(p, it.path.clone())),
        None => Some(Key::List(p)),
    }
}

fn hit_rect(app: &App, h: &Hit) -> Option<crate::gfx::Rect> {
    app.hits.iter().rev().find(|(_, x)| x == h).map(|(r, _)| *r)
}

/// Client DIP rectangle of an element, if it is laid out.
fn rect_of(app: &App, key: &Key) -> Option<crate::gfx::Rect> {
    use crate::gfx::Rect;
    match key {
        Key::Root => None,
        Key::Ctl(h) => hit_rect(app, h),
        Key::Nav(path) => hit_rect(app, &Hit::Nav(path.clone())),
        Key::Tree => Some(app.sidebar_rect),
        Key::List(p) => app.pane_rects.get(*p).copied(),
        Key::Item(p, path) => {
            let pr = *app.pane_rects.get(*p)?;
            let v = app.views.get(&app.key_for_pane(*p))?;
            let pos = v.pos_of(path)?;
            let r = *v.positions.get(pos)?;
            let r = Rect::new(pr.x + r.x - v.scroll_x, pr.y + r.y - v.scroll, r.w, r.h);
            // Clip to the pane; off-screen items report an empty rectangle.
            let x = r.x.max(pr.x);
            let y = r.y.max(pr.y);
            let w = (r.x + r.w).min(pr.x + pr.w) - x;
            let h = (r.y + r.h).min(pr.y + pr.h) - y;
            Some(if w > 0.0 && h > 0.0 { Rect::new(x, y, w, h) } else { Rect::new(0.0, 0.0, 0.0, 0.0) })
        }
    }
}

pub(crate) fn hit_name(app: &App, h: &Hit, hwnd: HWND) -> String {
    use rivet_core::commands::entry;
    match h {
        Hit::Min => "Minimize".into(),
        Hit::Max => if crate::is_maximized(hwnd) { "Restore" } else { "Maximize" }.into(),
        Hit::Close => "Close".into(),
        Hit::Tab(i) => app.ws.tabs.get(*i).map(|t| app.label_for(t.pane().path())).unwrap_or_default(),
        Hit::TabClose(i) => format!("Close tab {}", app.ws.tabs.get(*i).map(|t| app.label_for(t.pane().path())).unwrap_or_default()),
        Hit::NewTab => "New tab".into(),
        Hit::Back => "Back".into(),
        Hit::Forward => "Forward".into(),
        Hit::Up => "Up to parent folder".into(),
        Hit::Refresh => "Refresh".into(),
        Hit::History => "Recent locations".into(),
        Hit::Crumb(p) => app.label_for(p),
        Hit::CrumbMenu(p) => format!("Folders in {}", app.label_for(p)),
        Hit::Cmd(c) => entry(*c).label.to_string(),
        Hit::NewMenu => "New".into(),
        Hit::SortMenu => "Sort".into(),
        Hit::ViewMenu => "View".into(),
        Hit::MoreMenu => "See more".into(),
        Hit::RecycleEmpty => "Empty Recycle Bin".into(),
        Hit::RecycleRestore => "Restore".into(),
        Hit::PaneHeader(i) => app.ws.tab().panes.get(*i).map(|p| format!("Pane {}", app.label_for(p.path()))).unwrap_or_default(),
        Hit::ColHeader(_, c) => c.label().to_string(),
        Hit::StatusView(m) => format!("{} view", m.label()),
        Hit::OpenSettings => "Settings".into(),
        Hit::SidebarToggle => "Show or hide the navigation pane".into(),
        Hit::TermToggle => "Terminal".into(),
        Hit::TermPanel => "Terminal".into(),
        Hit::TermClose => "End the terminal session".into(),
        Hit::TermHide => "Hide the terminal".into(),
        Hit::TermCd => "Go to the open folder".into(),
        Hit::TermResize => "Resize the terminal".into(),
        Hit::PropsClose => "Close".into(),
        Hit::PropsDone => "Done".into(),
        Hit::PropsToggle(0) => "Read-only".into(),
        Hit::PropsToggle(_) => "Hidden".into(),
        Hit::PropsButton(_) => "Security and more".into(),
        Hit::PropsCopy(s) => format!("Copy {s}"),
        Hit::ProgressCard(_) => "Show transfers".into(),
        Hit::Jobs => "Transfers".into(),
        Hit::JobCancel(_) => "Cancel transfer".into(),
        Hit::JobPause(_) => "Pause transfer".into(),
        Hit::JobsClear => "Clear finished transfers".into(),
        Hit::UpdateNow => "Restart to update".into(),
        Hit::UpdateLater => "Update later".into(),
        Hit::ToastAction => app.toast.as_ref().and_then(|t| t.action.as_ref()).map(|a| a.0.clone()).unwrap_or_else(|| "Action".into()),
        Hit::ToastClose => "Dismiss".into(),
        Hit::OverlayItem(k) => app.overlay.as_ref().and_then(|o| o.items.get(*k)).map(|i| i.0.clone()).unwrap_or_default(),
        Hit::OverlayClose => "Close".into(),
        Hit::Retry => "Try again".into(),
        Hit::OpenInExplorer => "Open in File Explorer".into(),
        other => format!("{other:?}"),
    }
}

fn name_of(app: &App, key: &Key, hwnd: HWND) -> String {
    match key {
        Key::Root => String::new(),
        Key::Ctl(h) => hit_name(app, h, hwnd),
        Key::Tree => "Navigation pane".into(),
        Key::Nav(path) => app.nav_nodes.iter().find(|n| n.path == *path).map(|n| n.label.clone()).unwrap_or_default(),
        Key::List(p) => app.ws.tab().panes.get(*p).map(|x| format!("Items in {}", app.label_for(x.path()))).unwrap_or_default(),
        Key::Item(p, path) => {
            let v = &app.views[&app.key_for_pane(*p)];
            v.pos_of(path).and_then(|i| v.item_at(i)).map(|it| crate::paint::display_name(it, app.settings.show_extensions)).unwrap_or_default()
        }
    }
}

fn control_type(key: &Key) -> i32 {
    match key {
        Key::Root => UIA_WindowControlTypeId.0,
        Key::Tree => UIA_TreeControlTypeId.0,
        Key::Nav(_) => UIA_TreeItemControlTypeId.0,
        Key::List(_) => UIA_ListControlTypeId.0,
        Key::Item(..) => UIA_ListItemControlTypeId.0,
        Key::Ctl(Hit::Tab(_)) => UIA_TabItemControlTypeId.0,
        Key::Ctl(Hit::ColHeader(..)) => HEADER_ITEM,
        Key::Ctl(Hit::OverlayItem(_)) => UIA_ListItemControlTypeId.0,
        Key::Ctl(Hit::Crumb(_)) => UIA_SplitButtonControlTypeId.0,
        Key::Ctl(_) => UIA_ButtonControlTypeId.0,
    }
}

fn runtime_id(key: &Key) -> i32 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{key:?}").to_lowercase().hash(&mut h);
    (h.finish() as u32 & 0x7FFF_FFFF) as i32
}

fn bstr(s: String) -> VARIANT {
    VARIANT::from(BSTR::from(s))
}

// ---------- the provider ----------

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot,
    IInvokeProvider,
    ISelectionProvider,
    ISelectionItemProvider,
    IScrollItemProvider,
    IExpandCollapseProvider
)]
pub struct Node {
    hwnd: HWND,
    key: Key,
}

impl Node {
    fn live(&self) -> Result<()> {
        read(|a| exists(a, &self.key).then_some(()))
    }

    fn nav_expandable(&self) -> bool {
        match &self.key {
            Key::Nav(path) => crate::with_app(|a| a.nav_nodes.iter().any(|n| n.path == *path && n.expandable)).unwrap_or(false),
            _ => false,
        }
    }
}

impl IRawElementProviderSimple_Impl for Node_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0))
    }

    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> Result<IUnknown> {
        let k = &self.key;
        let ok = match id {
            UIA_InvokePatternId => matches!(k, Key::Ctl(_) | Key::Item(..) | Key::Nav(_)),
            UIA_SelectionPatternId => matches!(k, Key::List(_) | Key::Tree),
            UIA_SelectionItemPatternId => matches!(k, Key::Item(..) | Key::Nav(_) | Key::Ctl(Hit::Tab(_))),
            UIA_ScrollItemPatternId => matches!(k, Key::Item(..)),
            UIA_ExpandCollapsePatternId => self.nav_expandable(),
            _ => false,
        };
        if ok {
            let me: IRawElementProviderSimple = self.to_interface();
            me.cast()
        } else {
            Err(Error::empty())
        }
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let key = self.key.clone();
        let hwnd = self.hwnd;
        if key == Key::Root {
            return Ok(match id {
                UIA_FrameworkIdPropertyId => bstr("Rivet".into()),
                _ => VARIANT::default(),
            });
        }
        read(move |a| {
            if !exists(a, &key) {
                return None;
            }
            let focusable = !matches!(key, Key::Ctl(_));
            Some(match id {
                UIA_NamePropertyId => bstr(name_of(a, &key, hwnd)),
                UIA_ControlTypePropertyId => VARIANT::from(control_type(&key)),
                UIA_AutomationIdPropertyId => bstr(match &key {
                    Key::Ctl(h) => format!("{h:?}"),
                    Key::Tree => "NavigationTree".into(),
                    Key::List(p) => format!("ItemsView{p}"),
                    Key::Nav(p) | Key::Item(_, p) => p.clone(),
                    Key::Root => String::new(),
                }),
                UIA_FrameworkIdPropertyId => bstr("Rivet".into()),
                UIA_ClassNamePropertyId => bstr(match &key {
                    Key::Item(..) => "RivetItem".into(),
                    Key::List(_) => "RivetItemsView".into(),
                    Key::Tree | Key::Nav(_) => "RivetTree".into(),
                    _ => "RivetButton".into(),
                }),
                UIA_IsEnabledPropertyId => VARIANT::from(true),
                UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => VARIANT::from(true),
                UIA_IsKeyboardFocusablePropertyId => VARIANT::from(focusable),
                UIA_HasKeyboardFocusPropertyId => VARIANT::from(focus_key(a).as_ref() == Some(&key)),
                UIA_LevelPropertyId => match &key {
                    Key::Nav(path) => VARIANT::from(a.nav_nodes.iter().find(|n| n.path == *path).map(|n| n.depth as i32 + 1).unwrap_or(1)),
                    _ => VARIANT::default(),
                },
                UIA_ItemTypePropertyId | UIA_HelpTextPropertyId | UIA_ItemStatusPropertyId => match &key {
                    Key::Item(p, path) => {
                        let v = &a.views[&a.key_for_pane(*p)];
                        let Some(it) = v.pos_of(path).and_then(|i| v.item_at(i)) else { return Some(VARIANT::default()) };
                        use rivet_core::sort::Column;
                        let cell = |c| crate::paint::cell_text(it, c, true, &a.sizes);
                        match id {
                            UIA_ItemTypePropertyId => bstr(cell(Column::Type)),
                            UIA_HelpTextPropertyId => {
                                let mut parts = vec![format!("Date modified {}", cell(Column::Modified))];
                                let size = cell(Column::Size);
                                if !size.is_empty() {
                                    parts.push(format!("Size {size}"));
                                }
                                if let Some(o) = &it.origin {
                                    parts.push(format!("Original location {o}"));
                                }
                                bstr(parts.join(", "))
                            }
                            _ => {
                                if a.cut.contains(&path.to_lowercase()) {
                                    bstr("Cut".into())
                                } else {
                                    VARIANT::default()
                                }
                            }
                        }
                    }
                    Key::Ctl(Hit::Cmd(c)) if id == UIA_HelpTextPropertyId => {
                        rivet_core::commands::shortcut_text(*c).map(|s| bstr(format!("Shortcut {s}"))).unwrap_or_default()
                    }
                    _ => VARIANT::default(),
                },
                UIA_AcceleratorKeyPropertyId => match &key {
                    Key::Ctl(Hit::Cmd(c)) => rivet_core::commands::shortcut_text(*c).map(bstr).unwrap_or_default(),
                    _ => VARIANT::default(),
                },
                _ => VARIANT::default(),
            })
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        if self.key == Key::Root {
            unsafe { UiaHostProviderFromHwnd(self.hwnd) }
        } else {
            Err(Error::empty())
        }
    }
}

impl IRawElementProviderFragment_Impl for Node_Impl {
    fn Navigate(&self, dir: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let key = self.key.clone();
        let target = read(move |a| {
            if !exists(a, &key) {
                return None;
            }
            Some(match dir {
                NavigateDirection_Parent => parent(&key),
                NavigateDirection_FirstChild => match &key {
                    Key::List(p) => {
                        let v = a.views.get(&a.key_for_pane(*p))?;
                        v.item_at(0).map(|it| Key::Item(*p, it.path.clone()))
                    }
                    k => children(a, k).into_iter().next(),
                },
                NavigateDirection_LastChild => match &key {
                    Key::List(p) => {
                        let v = a.views.get(&a.key_for_pane(*p))?;
                        v.order.len().checked_sub(1).and_then(|l| v.item_at(l)).map(|it| Key::Item(*p, it.path.clone()))
                    }
                    k => children(a, k).into_iter().last(),
                },
                NavigateDirection_NextSibling | NavigateDirection_PreviousSibling => {
                    let next = dir == NavigateDirection_NextSibling;
                    match &key {
                        Key::Root => None,
                        Key::Item(p, path) => {
                            let v = a.views.get(&a.key_for_pane(*p))?;
                            let pos = v.pos_of(path)?;
                            let to = if next { pos.checked_add(1) } else { pos.checked_sub(1) }?;
                            v.item_at(to).map(|it| Key::Item(*p, it.path.clone()))
                        }
                        k => {
                            let sibs = children(a, &parent(k)?);
                            let i = sibs.iter().position(|s| s == k)?;
                            let to = if next { i.checked_add(1) } else { i.checked_sub(1) }?;
                            sibs.get(to).cloned()
                        }
                    }
                }
                _ => None,
            })
        })?;
        match target {
            Some(k) => Ok(fragment(self.hwnd, k)),
            None => Err(Error::empty()),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        if self.key == Key::Root {
            return Ok(std::ptr::null_mut());
        }
        unsafe {
            let sa = SafeArrayCreateVector(VT_I4, 0, 2);
            let vals = [UiaAppendRuntimeId as i32, runtime_id(&self.key)];
            for (i, v) in vals.iter().enumerate() {
                SafeArrayPutElement(sa, &(i as i32), v as *const i32 as *const _)?;
            }
            Ok(sa)
        }
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let key = self.key.clone();
        read(move |a| {
            if key == Key::Root {
                return Some(UiaRect::default());
            }
            let r = rect_of(a, &key)?;
            if r.w <= 0.0 || r.h <= 0.0 {
                return Some(UiaRect::default());
            }
            let p0 = a.to_screen(r.x, r.y);
            let p1 = a.to_screen(r.x + r.w, r.y + r.h);
            // Right-to-left layouts swap the corners.
            Some(UiaRect { left: p0.x.min(p1.x) as f64, top: p0.y as f64, width: (p1.x - p0.x).abs() as f64, height: (p1.y - p0.y) as f64 })
        })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        self.live()?;
        match &self.key {
            Key::Item(p, path) => post(self.hwnd, Action::Select(*p, path.clone(), 0)),
            Key::Nav(path) => post(self.hwnd, Action::Navigate(path.clone())),
            _ => {}
        }
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Node { hwnd: self.hwnd, key: Key::Root }.into_interface_root()
    }
}

impl Node {
    fn into_interface_root(self) -> Result<IRawElementProviderFragmentRoot> {
        let s: IRawElementProviderSimple = self.into();
        s.cast()
    }
}

impl IRawElementProviderFragmentRoot_Impl for Node_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let hwnd = self.hwnd;
        let key = read(move |a| {
            let mut pt = POINT { x: x as i32, y: y as i32 };
            unsafe {
                let _ = ScreenToClient(hwnd, &mut pt);
            }
            let s = a.gfx.dpi / 96.0;
            let (cx, cy) = (crate::gfx::unmirror_x(pt.x as f32 / s), pt.y as f32 / s);
            for (p, pr) in a.pane_rects.iter().enumerate() {
                if pr.contains(cx, cy) {
                    let v = a.views.get(&a.key_for_pane(p))?;
                    let (lx, ly) = (cx - pr.x + v.scroll_x, cy - pr.y + v.scroll);
                    return Some(match v.hit(lx, ly).and_then(|i| v.item_at(i)) {
                        Some(it) => Key::Item(p, it.path.clone()),
                        None => Key::List(p),
                    });
                }
            }
            for (r, h) in a.hits.iter().rev() {
                if r.contains(cx, cy) {
                    if let Hit::Nav(path) = h {
                        return Some(Key::Nav(path.clone()));
                    }
                    if is_control(h) {
                        return Some(Key::Ctl(h.clone()));
                    }
                }
            }
            if a.sidebar_rect.contains(cx, cy) {
                return Some(Key::Tree);
            }
            Some(Key::Root)
        })?;
        Ok(fragment(hwnd, key))
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        match crate::with_app(|a| focus_key(a)).flatten() {
            Some(k) => Ok(fragment(self.hwnd, k)),
            None => Err(Error::empty()),
        }
    }
}

impl IInvokeProvider_Impl for Node_Impl {
    fn Invoke(&self) -> Result<()> {
        self.live()?;
        let a = match &self.key {
            Key::Ctl(h) => Action::Click(h.clone()),
            Key::Item(p, path) => Action::Open(*p, path.clone()),
            Key::Nav(path) => Action::Navigate(path.clone()),
            _ => return Err(Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))),
        };
        post(self.hwnd, a);
        Ok(())
    }
}

impl ISelectionProvider_Impl for Node_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let key = self.key.clone();
        let keys = read(move |a| {
            Some(match &key {
                Key::List(p) => {
                    let v = a.views.get(&a.key_for_pane(*p))?;
                    v.sel.indices().into_iter().filter_map(|i| v.item_at(i)).map(|it| Key::Item(*p, it.path.clone())).collect::<Vec<_>>()
                }
                Key::Tree => {
                    let cur = a.cur_path();
                    a.nav_nodes.iter().filter(|n| !n.section && n.path.eq_ignore_ascii_case(&cur)).map(|n| Key::Nav(n.path.clone())).take(1).collect()
                }
                _ => Vec::new(),
            })
        })?;
        unsafe {
            let sa = SafeArrayCreateVector(VT_UNKNOWN, 0, keys.len() as u32);
            for (i, k) in keys.into_iter().enumerate() {
                let el = simple(self.hwnd, k);
                SafeArrayPutElement(sa, &(i as i32), el.as_raw())?;
            }
            Ok(sa)
        }
    }

    fn CanSelectMultiple(&self) -> Result<BOOL> {
        Ok(matches!(self.key, Key::List(_)).into())
    }

    fn IsSelectionRequired(&self) -> Result<BOOL> {
        Ok(false.into())
    }
}

impl ISelectionItemProvider_Impl for Node_Impl {
    fn Select(&self) -> Result<()> {
        self.live()?;
        match &self.key {
            Key::Item(p, path) => post(self.hwnd, Action::Select(*p, path.clone(), 0)),
            Key::Nav(path) => post(self.hwnd, Action::Navigate(path.clone())),
            Key::Ctl(h) => post(self.hwnd, Action::Click(h.clone())),
            _ => {}
        }
        Ok(())
    }

    fn AddToSelection(&self) -> Result<()> {
        self.live()?;
        match &self.key {
            Key::Item(p, path) => post(self.hwnd, Action::Select(*p, path.clone(), 1)),
            _ => return self.Select(),
        }
        Ok(())
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        self.live()?;
        if let Key::Item(p, path) = &self.key {
            post(self.hwnd, Action::Select(*p, path.clone(), 2));
        }
        Ok(())
    }

    fn IsSelected(&self) -> Result<BOOL> {
        let key = self.key.clone();
        read(move |a| {
            Some(match &key {
                Key::Item(p, path) => {
                    let v = a.views.get(&a.key_for_pane(*p))?;
                    v.sel.is_selected(v.pos_of(path)?)
                }
                Key::Nav(path) => path.eq_ignore_ascii_case(&a.cur_path()),
                Key::Ctl(Hit::Tab(i)) => *i == a.ws.active,
                _ => false,
            })
        })
        .map(BOOL::from)
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        match parent(&self.key) {
            Some(k) => Ok(simple(self.hwnd, k)),
            None => Err(Error::empty()),
        }
    }
}

impl IScrollItemProvider_Impl for Node_Impl {
    fn ScrollIntoView(&self) -> Result<()> {
        self.live()?;
        if let Key::Item(p, path) = &self.key {
            post(self.hwnd, Action::Scroll(*p, path.clone()));
        }
        Ok(())
    }
}

impl IExpandCollapseProvider_Impl for Node_Impl {
    fn Expand(&self) -> Result<()> {
        self.live()?;
        if let Key::Nav(path) = &self.key {
            post(self.hwnd, Action::Expand(path.clone(), true));
        }
        Ok(())
    }

    fn Collapse(&self) -> Result<()> {
        self.live()?;
        if let Key::Nav(path) = &self.key {
            post(self.hwnd, Action::Expand(path.clone(), false));
        }
        Ok(())
    }

    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> {
        let key = self.key.clone();
        read(move |a| {
            let Key::Nav(path) = &key else { return Some(ExpandCollapseState_LeafNode) };
            let n = a.nav_nodes.iter().find(|n| n.path == *path)?;
            Some(if !n.expandable {
                ExpandCollapseState_LeafNode
            } else if n.expanded {
                ExpandCollapseState_Expanded
            } else {
                ExpandCollapseState_Collapsed
            })
        })
    }
}

// ---------- window hooks ----------

/// WM_GETOBJECT: hand UIA the root provider.
pub fn get_object(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if lp.0 as i32 != ROOT_OBJECT_ID {
        return None;
    }
    let root = ROOT.with(|r| r.borrow_mut().get_or_insert_with(|| simple(hwnd, Key::Root)).clone());
    Some(unsafe { UiaReturnRawElementProvider(hwnd, wp, lp, &root) })
}

/// WM_DESTROY: release every provider UIA still holds.
pub fn shutdown(hwnd: HWND) {
    ROOT.with(|r| r.borrow_mut().take());
    unsafe {
        UiaReturnRawElementProvider(hwnd, WPARAM(0), LPARAM(0), None::<&IRawElementProviderSimple>);
        let _ = UiaDisconnectAllProviders();
    }
}

/// After input: tell screen readers when keyboard focus moved to another element.
pub fn after_input(hwnd: HWND) {
    if !unsafe { UiaClientsAreListening() }.as_bool() {
        return;
    }
    let Some(now) = crate::with_app(|a| focus_key(a)) else { return };
    let changed = LAST_FOCUS.with(|l| {
        let mut l = l.borrow_mut();
        if *l != now {
            *l = now.clone();
            true
        } else {
            false
        }
    });
    if let (true, Some(k)) = (changed, now) {
        let el = simple(hwnd, k);
        unsafe {
            let _ = UiaRaiseAutomationEvent(&el, UIA_AutomationFocusChangedEventId);
            let _ = UiaRaiseAutomationEvent(&el, UIA_SelectionItem_ElementSelectedEventId);
        }
    }
}

/// Run an action requested through UIA.
pub fn perform(app: &mut App, a: Action) {
    match a {
        Action::Click(h) => {
            let cmd = match h {
                Hit::Min => Some(SC_MINIMIZE),
                Hit::Max => Some(if crate::is_maximized(app.hwnd) { SC_RESTORE } else { SC_MAXIMIZE }),
                Hit::Close => Some(SC_CLOSE),
                _ => None,
            };
            if let Some(c) = cmd {
                unsafe {
                    let _ = PostMessageW(Some(app.hwnd), WM_SYSCOMMAND, WPARAM(c as usize), LPARAM(0));
                }
                return;
            }
            if let Some(r) = hit_rect(app, &h) {
                let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                app.mouse_down(x, y, Button::Left, false, false, false);
                app.mouse_up(x, y);
            }
        }
        Action::Select(p, path, mode) => {
            app.focus_nav = false;
            let t = app.ws.tab_mut();
            if p < t.panes.len() {
                t.active_pane = p;
            }
            let key = app.key_for_pane(p);
            let Some(v) = app.views.get_mut(&key) else { return };
            let Some(pos) = v.pos_of(&path) else { return };
            match mode {
                0 => v.sel.click(pos, false, false),
                1 => v.sel.set(pos, true),
                _ => v.sel.set(pos, false),
            }
            app.inspector_changed();
            app.invalidate();
        }
        Action::Open(p, path) => {
            let key = app.key_for_pane(p);
            let it = app.views.get(&key).and_then(|v| v.pos_of(&path).and_then(|i| v.item_at(i)).cloned());
            if let Some(it) = it {
                app.open_item(&it, false);
            }
        }
        Action::Scroll(p, path) => {
            let key = app.key_for_pane(p);
            let Some(pr) = app.pane_rects.get(p).copied() else { return };
            if let Some(v) = app.views.get_mut(&key) {
                if let Some(pos) = v.pos_of(&path) {
                    v.ensure_visible(pos, pr.w, pr.h);
                }
            }
            app.invalidate();
        }
        Action::Expand(path, want) => {
            let state = app.nav_nodes.iter().find(|n| n.path == path).map(|n| (n.expandable, n.expanded));
            if let Some((true, now)) = state {
                if now != want {
                    app.toggle_nav(&path);
                }
            }
        }
        Action::Navigate(path) => app.navigate(&path),
    }
}
