//! Mouse, keyboard, edit-control and worker-message handling.

use crate::app::*;
use crate::edits::{ID_ADDRESS, ID_FIELD, ID_RENAME, ID_SEARCH};
use crate::gfx::Rect;
use crate::updater::{Event as UpEvent, State as UpState};
use crate::worker::Msg;
use rivet_core::commands::{lookup, vk, Chord, Cmd};
use rivet_core::settings::ViewMode;
use rivet_core::ItemKind;
use rivet_win::shell::{HOME, RECYCLE_BIN};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const DRAG_THRESHOLD: f32 = 5.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// Set by the window procedure when the button-down came from a finger rather than a mouse.
pub static TOUCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn double_click_ms() -> u64 {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() as u64 }
}

impl App {
    pub fn hit_at(&self, x: f32, y: f32) -> Option<(Rect, Hit)> {
        self.hits.iter().rev().find(|(r, _)| r.contains(x, y)).cloned()
    }

    /// Hit test for WM_NCHITTEST (client DIPs).
    pub fn caption_hit(&self, x: f32, y: f32) -> Option<Hit> {
        if self.fullscreen || y >= TITLE_H || self.overlay.is_some() {
            return None;
        }
        self.hit_at(x, y).map(|(_, h)| h)
    }

    pub(crate) fn pane_local(&self, pane: usize, x: f32, y: f32) -> Option<(f32, f32)> {
        let pr = *self.pane_rects.get(pane)?;
        let v = self.views.get(&self.key_for_pane(pane))?;
        Some((x - pr.x + v.scroll_x, y - pr.y + v.scroll))
    }

    fn activate_pane(&mut self, pane: usize) {
        let t = self.ws.tab_mut();
        if t.is_split() && t.active_pane != pane && pane < t.panes.len() {
            t.active_pane = pane;
            self.update_title();
            self.inspector_changed();
        }
    }

    fn menu_below(&self, r: Rect) -> windows::Win32::Foundation::POINT {
        self.to_screen(r.x, r.b() + 2.0)
    }

    // ---------- mouse ----------

    pub fn mouse_down(&mut self, x: f32, y: f32, button: Button, ctrl: bool, shift: bool, dbl: bool) {
        self.mouse = (x, y);
        // While a menu is open a click outside only closes it (like any menu).
        if self.popup_mouse_down(x, y) || self.dialog_mouse_down(x, y) {
            return;
        }
        if self.props.is_some() {
            if let Some((_, h)) = self.hit_at(x, y) {
                self.props_click(&h);
            } else {
                self.close_properties();
            }
            return;
        }
        if self.dl.is_some() {
            match self.hit_at(x, y) {
                Some((_, h)) => {
                    self.dl_click(&h);
                }
                None => self.close_download_dialog(),
            }
            return;
        }
        if self.ow.is_some() {
            match self.hit_at(x, y) {
                Some((_, h)) => self.ow_click(&h),
                None => self.close_open_with(),
            }
            return;
        }
        self.focus_nav = false;
        let hit = self.hit_at(x, y);
        if self.editing.map(|e| e != EditKind::Overlay).unwrap_or(false) {
            // Clicking elsewhere commits a rename / cancels address editing, like Explorer.
            let commit = matches!(self.editing, Some(EditKind::Rename { .. }));
            self.end_edit(commit);
        }
        if self.jobs_open && !matches!(hit, Some((_, Hit::Overlay | Hit::Jobs | Hit::JobCancel(_) | Hit::JobPause(_) | Hit::JobsClear))) {
            self.jobs_open = false;
        }
        if !matches!(hit, Some((_, Hit::TermPanel | Hit::TermCd | Hit::TermResize))) {
            self.term_blur();
        }
        let Some((r, h)) = hit else { return };
        if button == Button::Middle {
            self.middle_click(h);
            return;
        }
        if button == Button::Right {
            // Selection changes on right-press; the menu opens on release.
            if let Hit::Pane(p) = h {
                self.activate_pane(p);
                if let Some((lx, ly)) = self.pane_local(p, x, y) {
                    let key = self.key_for_pane(p);
                    let v = self.views.get_mut(&key).unwrap();
                    match v.hit(lx, ly) {
                        Some(pos) => v.sel.context_click(pos),
                        None if !ctrl => v.sel.clear(),
                        None => {}
                    }
                    self.inspector_changed();
                }
            }
            self.invalidate();
            return;
        }
        match h {
            Hit::Caption | Hit::Min | Hit::Max | Hit::Close | Hit::MenuItem(..) | Hit::MenuPanel | Hit::DialogButton(_) | Hit::DialogPanel | Hit::DialogBackdrop | Hit::PageBack | Hit::OpsDetails => {}
            Hit::CompareAction(a) => self.compare_action(a),
            Hit::PropsPanel | Hit::PropsBackdrop | Hit::PropsClose | Hit::PropsDone | Hit::PropsToggle(_) | Hit::PropsButton(_) | Hit::PropsCopy(_) => {
                self.props_click(&h);
            }
            Hit::OwApp(_) | Hit::OwOnce | Hit::OwAlways | Hit::OwCancel | Hit::OwPanel | Hit::OwBackdrop | Hit::OwWinDefaults => self.ow_click(&h),
            Hit::DlDest(_) | Hit::DlExtract | Hit::DlStart | Hit::DlCancel | Hit::DlPanel | Hit::DlBackdrop => {
                self.dl_click(&h);
            }
            Hit::TermPanel | Hit::TermClose | Hit::TermHide | Hit::TermCd | Hit::TermToggle => {
                self.term_click(&h);
            }
            Hit::TermResize => {
                let h0 = self.term.as_ref().map(|t| t.height).unwrap_or(260.0);
                self.press = Some(Press::TermResize { y0: y, h0 });
            }
            Hit::PageClose | Hit::PageSection(_) | Hit::PageRow(_) | Hit::PageChoice(..) => {
                self.page_click(&h);
            }
            Hit::OpenSettings => {
                if self.page.is_some() {
                    self.close_settings_page();
                } else {
                    self.open_settings_page();
                }
            }
            Hit::SidebarToggle => self.exec(Cmd::ToggleNavPane),
            Hit::ProgressCard(_) => {
                self.jobs_open = true;
                self.invalidate();
            }
            Hit::Tab(i) => {
                if i != self.ws.active {
                    self.ws.active = i;
                    self.after_tab_switch();
                }
                self.press = Some(Press::Tab { index: i, x0: x, moved: false, torn: false });
            }
            Hit::TabClose(i) => self.close_tab(i),
            Hit::NewTab => self.new_tab(None),
            Hit::Back => self.go_history(true),
            Hit::Forward => self.go_history(false),
            Hit::Up => self.go_up(),
            Hit::Refresh => self.refresh(),
            Hit::History => {
                let pt = self.menu_below(r);
                self.history_menu(pt);
            }
            Hit::Crumb(p) => {
                if dbl {
                    self.begin_address();
                } else {
                    self.press = Some(Press::Location { path: p, x0: x, y0: y });
                }
            }
            Hit::CrumbMenu(p) => {
                let pt = self.menu_below(r);
                self.crumb_menu(pt, p);
            }
            Hit::Address => self.begin_address(),
            Hit::Search => {
                let again = crate::edits::has_focus(self.edits.search);
                crate::edits::focus(self.edits.search);
                // A second click in the empty box lists recent searches.
                if again && self.search_text().trim().is_empty() {
                    let r = self.search_rect.unwrap_or_default();
                    let pt = self.to_screen(r.x, r.b() + 4.0);
                    self.recent_search_menu(pt);
                }
            }
            Hit::Cmd(c) => self.exec(c),
            Hit::NewMenu => {
                let pt = self.menu_below(r);
                self.new_menu(pt);
            }
            Hit::SortMenu => {
                let pt = self.menu_below(r);
                self.sort_menu(pt);
            }
            Hit::ViewMenu => {
                let pt = self.menu_below(r);
                self.view_menu(pt);
            }
            Hit::MoreMenu => {
                let pt = self.menu_below(r);
                self.more_menu(pt);
            }
            Hit::RecycleEmpty => self.empty_bin(),
            Hit::RecycleRestore => {
                if self.view().map(|v| v.sel.count() > 0).unwrap_or(false) {
                    self.restore_selected();
                } else {
                    self.restore_all();
                }
            }
            Hit::NavUnpin(p) => {
                let label = rivet_core::names::leaf(&p).to_string();
                self.settings.pins.retain(|x| !x.path.eq_ignore_ascii_case(&p));
                self.settings_dirty = true;
                self.rebuild_nav();
                self.toast(format!("Unpinned {label}. Right-click any folder > Pin to Quick access to pin it again."), false);
            }
            Hit::Nav(p) if p == crate::app::ADD_PIN => self.ask_add_pin(None),
            Hit::Nav(p) if p == crate::navgroups::NAV_BLANK => {}
            Hit::Nav(p) if crate::navgroups::group_of_path(&p).is_some() => {
                // Toggles on release; dragging moves the group into another one.
                if let Some(i) = self.nav_nodes.iter().position(|n| n.path == p) {
                    self.nav_focus = i;
                }
                self.group_drag = Some((p.clone(), false));
                self.press = Some(Press::Location { path: p, x0: x, y0: y });
            }
            Hit::Nav(p) if dbl && !p.is_empty() && App::is_fs_path(&p) && !rivet_win::fs::is_dir(&p) => {
                // Double-click a file in the pane: open it.
                let hwnd = self.hwnd;
                self.modals.push(Modal::Run(Box::new(move |_| {
                    let _ = rivet_win::shell::open(hwnd, &p);
                })));
            }
            Hit::Nav(p) => {
                if let Some(i) = self.nav_nodes.iter().position(|n| n.path == p) {
                    self.nav_focus = i;
                }
                if !p.is_empty() {
                    // Opens on release; dragging carries the folder somewhere instead.
                    self.press = Some(Press::Location { path: p, x0: x, y0: y });
                }
            }
            Hit::NavToggle(p) => self.toggle_nav(&p),
            Hit::NavResize => self.press = Some(Press::NavResize { x0: x, w0: self.settings.nav_width }),
            Hit::InspectorResize => self.press = Some(Press::InspectorResize { x0: x, w0: self.settings.inspector_width }),
            Hit::Pane(p) => self.pane_down(p, x, y, ctrl, shift, dbl),
            Hit::PaneHeader(p) => self.activate_pane(p),
            Hit::ColHeader(p, c) => {
                self.activate_pane(p);
                // Sorts on release unless the header is dragged to a new position.
                self.press = Some(Press::ColDrag { pane: p, col: c, x0: x, moved: false });
            }
            Hit::ColResize(p, c) => {
                self.activate_pane(p);
                if dbl {
                    self.fit_columns();
                } else {
                    let w0 = self.views.get(&self.key_for_pane(p)).and_then(|v| v.drawn_width(c)).unwrap_or(100.0);
                    self.press = Some(Press::ColResize { pane: p, col: c, x0: x, w0 });
                }
            }
            Hit::ScrollBar(a) => self.scrollbar_down(a, x, y),
            Hit::VScroll(p) => {
                let s0 = self.views.get(&self.key_for_pane(p)).map(|v| if v.horizontal { v.scroll_x } else { v.scroll }).unwrap_or(0.0);
                self.press = Some(Press::Scroll { pane: p, y0: y, s0 });
            }
            Hit::Group(p, i) => {
                let key = self.key_for_pane(p);
                if let Some(v) = self.views.get_mut(&key) {
                    if let Some(hd) = v.headers.get(i) {
                        let label = hd.label.clone();
                        if dbl || x < self.pane_rects[p].x + 40.0 || true {
                            if !v.collapsed.remove(&label) {
                                v.collapsed.insert(label);
                            }
                            v.dirty = true;
                        }
                    }
                }
            }
            Hit::StatusView(m) => self.set_mode(m),
            Hit::Jobs => self.jobs_open = !self.jobs_open,
            h @ (Hit::JobCancel(_) | Hit::JobPause(_)) => self.job_hit(h),
            Hit::JobsClear => self.jobs.retain(|j| j.finished.is_none()),
            Hit::UpdateNow => self.install_update_now(),
            Hit::UpdateLater => self.update_banner = false,
            Hit::ToastAction => {
                if let Some(c) = self.toast.take().and_then(|t| t.action.map(|a| a.1)) {
                    self.exec(c);
                }
            }
            Hit::ToastClose => self.toast = None,
            Hit::Overlay => {}
            h @ (Hit::ToolCell(_) | Hit::ToolBack | Hit::ToolRow(..) | Hit::ToolButton(_)) => {
                self.tool_click(&h, dbl);
            }
            Hit::OverlayItem(k) => {
                if let Some(o) = self.overlay.as_mut() {
                    o.sel = k;
                }
                self.overlay_accept();
            }
            Hit::OverlayClose => self.close_overlay(),
            Hit::Retry => self.refresh(),
            Hit::OpenInExplorer => {
                let _ = rivet_win::shell::reveal_in_explorer(&self.cur_path());
            }
            Hit::Checkbox(p, pos) => {
                self.activate_pane(p);
                if let Some(v) = self.views.get_mut(&self.key_for_pane(p)) {
                    v.sel.click(pos, true, false);
                }
                self.inspector_changed();
            }
        }
        self.invalidate();
    }

    fn pane_down(&mut self, p: usize, x: f32, y: f32, ctrl: bool, shift: bool, dbl: bool) {
        self.activate_pane(p);
        if !dbl && TOUCH.swap(false, std::sync::atomic::Ordering::Relaxed) {
            let s0 = self.views.get(&self.key_for_pane(p)).map(|v| if v.horizontal { v.scroll_x } else { v.scroll }).unwrap_or(0.0);
            self.press = Some(Press::Pan { pane: p, x0: x, y0: y, s0, moved: false, ctrl, shift });
            return;
        }
        let Some((lx, ly)) = self.pane_local(p, x, y) else { return };
        let key = self.key_for_pane(p);
        let now = Instant::now();
        let v = self.views.get_mut(&key).unwrap();
        if let Some(gi) = v.group_at(lx, ly) {
            // Clicking a group header selects the group (Explorer); the chevron toggles it.
            let label = v.headers[gi].label.clone();
            if lx < v.headers[gi].rect.x + 24.0 || dbl {
                if !v.collapsed.remove(&label) {
                    v.collapsed.insert(label);
                }
                v.dirty = true;
            } else {
                let start = v.headers[..gi].iter().map(|h| if h.collapsed { h.count } else { h.count }).sum::<usize>();
                let end = start + v.headers[gi].count;
                if !ctrl {
                    v.sel.clear();
                }
                for i in start..end.min(v.order.len()) {
                    v.sel.set(i, true);
                }
                v.sel.focus = Some(start);
                v.sel.anchor = Some(start);
            }
            self.inspector_changed();
            return;
        }
        match v.hit(lx, ly) {
            Some(pos) => {
                if dbl && !ctrl && !shift {
                    self.rename_due = None;
                    if let Some(it) = v.item_at(pos).cloned() {
                        v.sel.click(pos, false, false);
                        self.open_item(&it, false);
                    }
                    return;
                }
                let was_selected = v.sel.is_selected(pos);
                let single_focused = was_selected && v.sel.count() == 1 && v.sel.focus == Some(pos);
                if !(was_selected && !ctrl && !shift) {
                    v.sel.click(pos, ctrl, shift);
                }
                // Slow second click on the selected name starts rename (Explorer).
                if single_focused && !ctrl && !shift && self.last_click.0.elapsed().as_millis() as u64 > double_click_ms() {
                    if let Some(it) = v.item_at(pos) {
                        self.rename_due = Some((now + Duration::from_millis(double_click_ms() + 50), it.path.clone()));
                    }
                } else {
                    self.rename_due = None;
                }
                self.press = Some(Press::Item { pane: p, pos, x0: x, y0: y, ctrl, shift, was_selected });
            }
            None => {
                self.rename_due = None;
                let base = if ctrl || shift { Some(v.sel.snapshot()) } else { None };
                if !ctrl && !shift {
                    v.sel.clear();
                }
                self.press = Some(Press::Marquee { pane: p, x0: lx, y0: ly, base, moved: false });
            }
        }
        self.last_click = (now, x, y);
        self.inspector_changed();
    }

    fn middle_click(&mut self, h: Hit) {
        match h {
            Hit::Tab(i) => self.close_tab(i),
            Hit::Nav(p) | Hit::Crumb(p) if !p.is_empty() => self.new_tab(Some(p)),
            Hit::Pane(pn) => {
                if let Some((lx, ly)) = self.pane_local(pn, self.mouse.0, self.mouse.1) {
                    let key = self.key_for_pane(pn);
                    if let Some(it) = self.views.get(&key).and_then(|v| v.hit(lx, ly).and_then(|p| v.item_at(p).cloned())) {
                        if it.is_container() {
                            self.ws.open(&it.path, false);
                            let id = self.ws.tabs[(self.ws.active + 1).min(self.ws.tabs.len() - 1)].id;
                            self.open_view((id, 0), &it.path);
                        } else {
                            self.open_item(&it, false);
                        }
                    }
                }
            }
            _ => {}
        }
        self.invalidate();
    }

    pub fn right_up(&mut self, x: f32, y: f32, shift: bool) {
        let Some((r, h)) = self.hit_at(x, y) else { return };
        let is_crumb = matches!(h, Hit::Crumb(_));
        let pt = self.to_screen(x, y);
        match h {
            Hit::Pane(p) => {
                let on_item = self.pane_local(p, x, y).and_then(|(lx, ly)| self.views.get(&self.key_for_pane(p)).and_then(|v| v.hit(lx, ly))).is_some();
                self.context_menu_at(pt, on_item, shift);
            }
            Hit::Tab(i) | Hit::TabClose(i) => self.tab_menu(pt, i),
            Hit::ColHeader(..) | Hit::ColResize(..) => self.column_menu(pt),
            Hit::Nav(p) if p == crate::app::ADD_PIN || p == crate::navgroups::NAV_BLANK => self.add_row_menu(pt),
            Hit::Nav(p) if crate::navgroups::group_of_path(&p).is_some() => {
                let g = crate::navgroups::group_of_path(&p).unwrap_or_default().to_string();
                self.group_menu(pt, g);
            }
            Hit::Nav(p) | Hit::Crumb(p) if !p.is_empty() => {
                if App::is_fs_path(&p) {
                    let parent = rivet_core::names::parent(&p);
                    let mut own = self.nav_extra_entries(&p, is_crumb);
                    if !is_crumb && self.settings.is_pinned(&p) {
                        own.extend(self.group_entries(&p));
                        own.push(rivet_win::menu::Entry::item(crate::navgroups::ADD_REMOVE, "Remove from navigation pane"));
                        own.push(rivet_win::menu::Entry::Separator);
                    } else {
                        own.extend(self.add_to_entries(std::slice::from_ref(&p)));
                        own.push(rivet_win::menu::Entry::Separator);
                    }
                    own.extend([
                        rivet_win::menu::Entry::item(crate::menus::cmd_id(Cmd::OpenInNewTab), "Open in new tab"),
                        rivet_win::menu::Entry::item(crate::menus::cmd_id(Cmd::OpenInNewWindow), "Open in new window"),
                        rivet_win::menu::Entry::item(crate::menus::cmd_id(Cmd::PinToQuickAccess), if self.settings.is_pinned(&p) { "Unpin from Quick access" } else { "Pin to Quick access" }),
                        rivet_win::menu::Entry::Separator,
                    ]);
                    let target = p.clone();
                    self.modals.push(Modal::ShellMenu {
                        pt,
                        paths: vec![p],
                        folder: parent,
                        own,
                        extended: shift,
                        then: Box::new(move |app, c| match c {
                            rivet_win::menu::Choice::Own(id) => match crate::menus::cmd_from_id(id) {
                                Some(Cmd::OpenInNewTab) => app.new_tab(Some(target.clone())),
                                Some(Cmd::OpenInNewWindow) => app.new_window(Some(target.clone())),
                                Some(Cmd::PinToQuickAccess) => {
                                    let label = rivet_core::names::leaf(&target).to_string();
                                    app.settings.toggle_pin(&target, &label);
                                    app.settings_dirty = true;
                                    app.rebuild_nav();
                                }
                                _ if app.add_to_chosen(id, std::slice::from_ref(&target)) => {}
                                _ => {
                                    app.extra_menu(id, Some(&target));
                                }
                            },
                            rivet_win::menu::Choice::Verb(v) if v == "properties" => app.open_properties(vec![target.clone()]),
                            rivet_win::menu::Choice::Verb(v) if v == "delete" => {
                                let t = target.clone();
                                app.start_job(format!("Deleting {}", rivet_core::names::leaf(&t)), rivet_win::fileop::Request { kind: rivet_win::fileop::Kind::Recycle, sources: vec![t], dest: None, hwnd: app.hwnd.0 as isize, rename_on_collision: false }, true, false);
                            }
                            rivet_win::menu::Choice::Verb(v) if v == "rename" => {}
                            _ => {}
                        }),
                    });
                } else {
                    // Home, This PC, Network, Recycle Bin and Libraries each get their own menu.
                    use crate::explorer::*;
                    use rivet_win::menu::Entry;
                    let mut entries = vec![Entry::item(1, "Open in new tab"), Entry::item(3, "Open in new window")];
                    if p == RECYCLE_BIN {
                        entries.push(Entry::Separator);
                        entries.push(Entry::item(X_EMPTY_BIN, "Empty Recycle Bin"));
                        entries.push(Entry::item(X_RESTORE_ALL, "Restore all items"));
                    } else if p == rivet_win::shell::THIS_PC || p == rivet_win::shell::NETWORK {
                        entries.push(Entry::Separator);
                        entries.push(Entry::item(X_MAP, "Map network drive…"));
                        if p == rivet_win::shell::NETWORK {
                            entries.push(Entry::item(crate::menus::cmd_id(Cmd::ConnectNetwork), "Add a network location…"));
                        }
                    } else if p == HOME {
                        entries.push(Entry::Separator);
                        entries.push(Entry::item(4, "Clear recent folders"));
                    }
                    let target = p.clone();
                    self.modals.push(Modal::Menu {
                        pt,
                        entries,
                        then: Box::new(move |app, id| match id {
                            1 => app.new_tab(Some(target.clone())),
                            3 => app.new_window(Some(target.clone())),
                            4 => {
                                app.settings.recent_folders.clear();
                                app.settings.frequent.clear();
                                app.settings_dirty = true;
                                if app.cur_path() == HOME {
                                    app.refresh();
                                }
                            }
                            X_EMPTY_BIN => app.empty_bin(),
                            X_RESTORE_ALL => app.restore_all(),
                            other => app.handle_menu_id(other),
                        }),
                    });
                }
            }
            Hit::Address | Hit::Search => {}
            _ => {
                let _ = r;
            }
        }
        self.invalidate();
    }

    pub fn mouse_move(&mut self, x: f32, y: f32) {
        if self.popup.is_some() || self.dialog_open() {
            self.mouse = (x, y);
            let h = self.hit_at(x, y).map(|(_, h)| h);
            if h != self.hover {
                self.hover_since = Instant::now();
                self.hover = h;
                self.invalidate();
            }
            self.popup_hover(x, y);
            return;
        }
        let old = self.mouse;
        self.mouse = (x, y);
        self.caption_hover = None;
        let new_hover = self.hit_at(x, y).map(|(_, h)| h);
        let hover_changed = new_hover != self.hover;
        if hover_changed {
            self.hover_since = Instant::now();
        }
        self.hover = new_hover;
        let Some(press) = self.press.take() else {
            // Repaint only when hover moves to another target or across rows in a pane.
            if hover_changed || matches!(self.hover, Some(Hit::Pane(_))) && self.row_changed(old, (x, y)) {
                self.invalidate();
            }
            return;
        };
        self.press = Some(match press {
            Press::TermResize { y0, h0 } => {
                self.term_resize_to(h0, y0, y);
                Press::TermResize { y0, h0 }
            }
            Press::Location { path, x0, y0 } if crate::navgroups::group_of_path(&path).is_some() => {
                if (x - x0).abs() > DRAG_THRESHOLD || (y - y0).abs() > DRAG_THRESHOLD {
                    self.group_drag = Some((path.clone(), true));
                }
                if matches!(self.group_drag, Some((_, true))) {
                    let over = match self.hit_at(x, y).map(|h| h.1) {
                        Some(Hit::Nav(t)) | Some(Hit::NavToggle(t)) => self.nav_drop_group(&t).or_else(|| self.pinned_group_of(&t)).map(|g| if g.is_empty() { crate::app::ADD_PIN.to_string() } else { crate::navgroups::group_key(&g) }),
                        _ => None,
                    };
                    if self.drop_hover != over {
                        self.drop_hover = over;
                        self.invalidate();
                    }
                }
                Press::Location { path, x0, y0 }
            }
            Press::Location { path, x0, y0 } => {
                if ((x - x0).abs() > DRAG_THRESHOLD || (y - y0).abs() > DRAG_THRESHOLD) && rivet_win::fs::exists(&path) {
                    unsafe {
                        let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                    }
                    self.modals.push(Modal::Drag { paths: vec![path] });
                    return;
                }
                Press::Location { path, x0, y0 }
            }
            Press::Item { pane, pos, x0, y0, ctrl, shift, was_selected } => {
                if (x - x0).abs() > DRAG_THRESHOLD || (y - y0).abs() > DRAG_THRESHOLD {
                    self.rename_due = None;
                    let paths = self.selected_paths();
                    if !paths.is_empty() && !self.view().map(|v| v.virtual_page && self.cur_path() == HOME && false).unwrap_or(false) {
                        unsafe {
                            let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                        }
                        self.modals.push(Modal::Drag { paths });
                    }
                    self.invalidate();
                    return;
                }
                Press::Item { pane, pos, x0, y0, ctrl, shift, was_selected }
            }
            Press::Marquee { pane, x0, y0, base, moved } => {
                let moved = moved || (self.pane_local(pane, x, y).map(|(lx, ly)| (lx - x0).abs() > 3.0 || (ly - y0).abs() > 3.0).unwrap_or(false));
                if moved {
                    self.update_marquee(pane, x0, y0, base.as_deref());
                }
                self.invalidate();
                Press::Marquee { pane, x0, y0, base, moved }
            }
            Press::ColResize { pane, col, x0, w0 } => {
                let key = self.key_for_pane(pane);
                if let Some(v) = self.views.get_mut(&key) {
                    if let Some(c) = v.fv.columns.iter_mut().find(|c| c.column == col) {
                        c.width = (w0 + x - x0).max(40.0);
                    }
                    v.dirty = true;
                }
                self.invalidate();
                Press::ColResize { pane, col, x0, w0 }
            }
            Press::NavResize { x0, w0 } => {
                self.settings.nav_width = (w0 + x - x0).clamp(150.0, 420.0);
                self.settings_dirty = true;
                self.mark_all_dirty();
                self.invalidate();
                Press::NavResize { x0, w0 }
            }
            Press::InspectorResize { x0, w0 } => {
                self.settings.inspector_width = (w0 - (x - x0)).clamp(200.0, 520.0);
                self.settings_dirty = true;
                self.mark_all_dirty();
                self.invalidate();
                Press::InspectorResize { x0, w0 }
            }
            Press::Pan { pane, x0, y0, s0, moved, ctrl, shift } => {
                let moved = moved || (y - y0).abs() > 8.0 || (x - x0).abs() > 8.0;
                if moved {
                    let key = self.key_for_pane(pane);
                    let pr = self.pane_rects.get(pane).copied().unwrap_or_default();
                    if let Some(v) = self.views.get_mut(&key) {
                        if v.horizontal {
                            v.scroll_x = s0 - (x - x0);
                        } else {
                            v.scroll = s0 - (y - y0);
                        }
                        v.clamp_scroll(pr.w, pr.h);
                    }
                    self.invalidate();
                }
                Press::Pan { pane, x0, y0, s0, moved, ctrl, shift }
            }
            Press::ColDrag { pane, col, x0, moved } => {
                let moved = moved || (x - x0).abs() > DRAG_THRESHOLD;
                if moved {
                    if let Some((r, Hit::ColHeader(p2, over) | Hit::ColResize(p2, over))) = self.hit_at(x, y) {
                        if p2 == pane && over != col {
                            let key = self.key_for_pane(pane);
                            if let Some(v) = self.views.get_mut(&key) {
                                let cols = &mut v.fv.columns;
                                if let (Some(from), Some(to)) = (cols.iter().position(|c| c.column == col), cols.iter().position(|c| c.column == over)) {
                                    // Only swap once the pointer passes the middle of the neighbour.
                                    let past = if to > from { x > r.x + r.w / 2.0 } else { x < r.x + r.w / 2.0 };
                                    if past {
                                        let c = cols.remove(from);
                                        cols.insert(to, c);
                                        v.dirty = true;
                                    }
                                }
                            }
                        }
                    }
                    self.invalidate();
                }
                Press::ColDrag { pane, col, x0, moved }
            }
            Press::Tab { index, x0, moved, torn: _ } => {
                let n = self.ws.tabs.len();
                let mut index = index;
                let moved = moved || (x - x0).abs() > DRAG_THRESHOLD;
                // Pull a tab well clear of the strip to tear it out into its own window.
                let torn = n > 1 && (y > TITLE_H + 48.0 || y < -24.0 || x < -24.0 || x > self.w + 24.0);
                if torn {
                    self.invalidate();
                    return self.press = Some(Press::Tab { index, x0, moved: true, torn });
                }
                if moved {
                    // Find the tab under the pointer and move there.
                    if let Some((_, Hit::Tab(j) | Hit::TabClose(j))) = self.hit_at(x, (TITLE_H / 2.0).min(y.max(10.0))) {
                        if j != index && j < n {
                            self.ws.move_tab(index, j);
                            index = j;
                            self.invalidate();
                        }
                    }
                }
                Press::Tab { index, x0, moved, torn }
            }
            Press::Bar { area, at0, s0, per_px } => {
                self.scrollbar_drag(area, x, y, at0, s0, per_px);
                Press::Bar { area, at0, s0, per_px }
            }
            Press::Scroll { pane, y0, s0 } => {
                let key = self.key_for_pane(pane);
                let pr = self.pane_rects.get(pane).copied().unwrap_or_default();
                if let Some(v) = self.views.get_mut(&key) {
                    let range = (v.content_h - pr.h).max(1.0);
                    v.scroll = (s0 + (y - y0) * v.content_h / pr.h.max(1.0)).clamp(0.0, range);
                }
                self.invalidate();
                Press::Scroll { pane, y0, s0 }
            }
        });
    }

    fn row_changed(&self, a: (f32, f32), b: (f32, f32)) -> bool {
        let Some(Hit::Pane(p)) = self.hover else { return false };
        let key = self.key_for_pane(p);
        let Some(v) = self.views.get(&key) else { return false };
        let (Some(la), Some(lb)) = (self.pane_local(p, a.0, a.1), self.pane_local(p, b.0, b.1)) else { return true };
        v.hit(la.0, la.1) != v.hit(lb.0, lb.1)
    }

    pub(crate) fn mark_all_dirty(&mut self) {
        for v in self.views.values_mut() {
            v.dirty = true;
        }
    }

    fn update_marquee(&mut self, pane: usize, x0: f32, y0: f32, base: Option<&[bool]>) {
        let Some((lx, ly)) = self.pane_local(pane, self.mouse.0, self.mouse.1) else { return };
        let key = self.key_for_pane(pane);
        let Some(v) = self.views.get_mut(&key) else { return };
        let mr = Rect::new(x0.min(lx), y0.min(ly), (lx - x0).abs(), (ly - y0).abs());
        let hits: Vec<usize> = v.visible_range(mr).filter(|&p| v.positions[p].h > 0.0 && v.positions[p].intersects(&mr)).collect();
        v.sel.marquee(&hits, base);
        self.inspector_changed();
    }

    pub fn mouse_up(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
        if self.popup.is_some() || self.dialog_open() {
            self.press = None;
            self.popup_mouse_up(x, y);
            return;
        }
        match self.press.take() {
            Some(Press::Location { path, .. }) if crate::navgroups::group_of_path(&path).is_some() => {
                let drag = self.group_drag.take();
                let target = self.drop_hover.take();
                match (drag, target) {
                    (Some((_, true)), Some(t)) => {
                        let g = crate::navgroups::group_of_path(&path).unwrap_or_default().to_string();
                        let into = self.nav_drop_group(&t).unwrap_or_default();
                        if into != g {
                            self.move_group(&g, &into);
                        }
                    }
                    (Some((_, true)), None) => {}
                    _ => self.toggle_nav(&path),
                }
                self.invalidate();
            }
            Some(Press::Location { path, .. }) => {
                // Still pressed means it never became a drag (mouse_move turns a move past the
                // threshold into one), so this is a click: open it even if the tree moved under
                // the pointer meanwhile (children loading, rows animating). A file shows in the
                // main window, selected in its folder; a double-click opens it.
                if App::is_fs_path(&path) && !rivet_win::fs::is_dir(&path) && rivet_win::fs::exists(&path) {
                    if let Some(dir) = rivet_core::names::parent(&path) {
                        self.navigate_select(&dir, Some(path.clone()));
                    }
                } else {
                    self.navigate(&path);
                }
            }
            Some(Press::Item { pane, pos, ctrl, shift, was_selected, .. }) => {
                if was_selected && !ctrl && !shift {
                    let key = self.key_for_pane(pane);
                    if let Some(v) = self.views.get_mut(&key) {
                        v.sel.click(pos, false, false);
                    }
                    self.inspector_changed();
                }
            }
            Some(Press::Marquee { .. }) => {}
            Some(Press::Pan { pane, x0, y0, moved: false, ctrl, shift, .. }) => {
                // A tap: replay it as a click.
                self.pane_down(pane, x0, y0, ctrl, shift, false);
                return self.mouse_up(x, y);
            }
            Some(Press::Pan { .. }) => {}
            Some(Press::ColDrag { pane, col, moved, .. }) => {
                if moved {
                    self.remember_view();
                } else {
                    self.activate_pane(pane);
                    self.set_sort(col);
                }
            }
            Some(Press::Tab { index, torn: true, .. }) => self.tear_out(index),
            Some(Press::ColResize { .. }) => self.remember_view(),
            Some(Press::NavResize { .. }) | Some(Press::InspectorResize { .. }) => self.settings_dirty = true,
            _ => {}
        }
        self.invalidate();
    }

    pub fn wheel(&mut self, x: f32, y: f32, delta: f32, ctrl: bool, shift: bool, horizontal: bool) {
        if self.popup.is_some() || self.dialog_open() {
            return;
        }
        if self.ow.is_some() {
            self.ow_wheel(delta);
            return;
        }
        if self.page.is_some() {
            self.page_wheel(delta);
            return;
        }
        if matches!(self.overlay.as_ref().map(|o| &o.kind), Some(OverlayKind::Compare)) {
            self.compare_wheel(delta);
            return;
        }
        if self.overlay.is_none() && matches!(self.hit_at(x, y).map(|h| h.1), Some(Hit::TermPanel)) {
            self.term_wheel(delta);
            return;
        }
        if matches!(self.overlay.as_ref().map(|o| &o.kind), Some(OverlayKind::Duplicates)) {
            self.tool_wheel(delta);
            self.invalidate();
            return;
        }
        if self.overlay.is_some() {
            if let Some(o) = self.overlay.as_mut() {
                let n = o.items.len();
                if n > 0 {
                    o.sel = if delta > 0.0 { o.sel.saturating_sub(1) } else { (o.sel + 1).min(n - 1) };
                }
            }
            self.invalidate();
            return;
        }
        if ctrl {
            if let Some(m) = self.view().map(|v| v.fv.mode.zoom(delta > 0.0)) {
                self.set_mode(m);
            }
            return;
        }
        let lines = 3.0 * 40.0 * delta / 120.0;
        match self.hit_at(x, y).map(|(_, h)| h) {
            Some(Hit::Nav(_) | Hit::NavToggle(_) | Hit::ScrollBar(crate::scrollbars::Area::Nav)) => {
                self.nav_scroll = (self.nav_scroll - lines).max(0.0);
            }
            Some(Hit::Pane(p) | Hit::ColHeader(p, _) | Hit::ColResize(p, _) | Hit::Group(p, _) | Hit::VScroll(p) | Hit::Checkbox(p, _)) => {
                let key = self.key_for_pane(p);
                let pr = self.pane_rects.get(p).copied().unwrap_or_default();
                if let Some(v) = self.views.get_mut(&key) {
                    if v.horizontal || horizontal || shift {
                        v.scroll_x -= if horizontal { -lines } else { lines };
                    } else {
                        v.scroll -= lines;
                    }
                    v.clamp_scroll(pr.w, pr.h);
                }
                // Keep marquee tracking while scrolling.
                // `take` only a marquee: any other press must survive.
                if let Some(Press::Marquee { pane, x0, y0, base, .. }) = self.press.take_if(|p| matches!(p, Press::Marquee { .. })) {
                    self.update_marquee(pane, x0, y0, base.as_deref());
                    self.press = Some(Press::Marquee { pane, x0, y0, base, moved: true });
                }
            }
            _ => {}
        }
        self.invalidate();
    }

    // ---------- keyboard ----------

    /// Returns true when the key was handled.
    pub fn key_down(&mut self, key: u16, ctrl: bool, shift: bool, alt: bool) -> bool {
        if self.popup.is_some() {
            return self.popup_key(key);
        }
        if self.dialog_open() {
            return self.dialog_key(key, shift);
        }
        if self.props.is_some() {
            return self.props_key(key);
        }
        if self.dl.is_some() {
            return self.dl_key(key);
        }
        if self.ow.is_some() {
            self.ow_key(key);
            return true;
        }
        if self.page.is_some() && self.overlay.is_none() {
            // Plain keys stay on the page; shortcuts with Ctrl still work.
            if self.page_key(key) || !ctrl {
                return true;
            }
        }
        if self.overlay.is_some() {
            return self.overlay_key(key);
        }
        if self.term_focused() && self.term_key(key, ctrl, shift, alt) {
            return true;
        }
        if self.jobs_open && key == vk::ESCAPE {
            self.jobs_open = false;
            self.invalidate();
            return true;
        }
        if self.focus_nav && !ctrl && !alt && self.nav_key(key, shift) {
            return true;
        }
        if !ctrl && !alt && self.view_key(key, shift) {
            return true;
        }
        if ctrl && !alt && self.view_key_ctrl(key, shift) {
            return true;
        }
        // Ctrl+1..9 selects tabs (Ctrl+9 = last) like browsers and Explorer.
        if ctrl && !shift && !alt && (0x31..=0x39).contains(&key) {
            self.ws.select_number((key - 0x30) as usize);
            self.after_tab_switch();
            self.invalidate();
            return true;
        }
        if let Some(cmd) = lookup(Chord { key, ctrl, shift, alt }) {
            self.exec(cmd);
            return true;
        }
        if key == vk::ESCAPE {
            if self.press.is_some() {
                self.press = None;
            } else if !self.search_text().is_empty() {
                self.set_search_text("");
                self.start_search("");
            } else if !self.cut.is_empty() {
                self.cut.clear();
            } else if let Some(v) = self.view_mut() {
                v.sel.clear();
            }
            self.inspector_changed();
            self.invalidate();
            return true;
        }
        if key == vk::TAB && !ctrl && !alt {
            // Tab cycles: view → navigation pane → search → view.
            if self.focus_nav {
                self.focus_nav = false;
                crate::edits::focus(self.edits.search);
            } else if self.settings.show_nav_pane {
                self.focus_nav = true;
                let cur = self.cur_path();
                if let Some(i) = self.nav_nodes.iter().position(|n| n.path.eq_ignore_ascii_case(&cur)) {
                    self.nav_focus = i;
                }
            }
            self.invalidate();
            return true;
        }
        false
    }

    fn overlay_key(&mut self, key: u16) -> bool {
        if matches!(self.overlay.as_ref().map(|o| &o.kind), Some(OverlayKind::Compare)) {
            match key {
                vk::ESCAPE => self.close_overlay(),
                vk::DOWN => self.compare_wheel(-60.0),
                vk::UP => self.compare_wheel(60.0),
                _ => return false,
            }
            return true;
        }
        if matches!(self.overlay.as_ref().map(|o| &o.kind), Some(OverlayKind::Storage | OverlayKind::Duplicates)) {
            if key == vk::ESCAPE {
                self.close_overlay();
                return true;
            }
            return self.tool_key(key);
        }
        if matches!(self.overlay.as_ref().map(|o| &o.kind), Some(OverlayKind::QuickLook)) {
            match key {
                vk::ESCAPE | vk::SPACE => self.close_overlay(),
                vk::RETURN => {
                    self.close_overlay();
                    if let Some(it) = self.view().and_then(|v| v.focused().cloned()) {
                        self.open_item(&it, false);
                    }
                }
                vk::LEFT | vk::RIGHT | vk::UP | vk::DOWN | vk::HOME | vk::END | vk::PRIOR | vk::NEXT => {
                    self.view_key(key, false);
                }
                _ => return false,
            }
            self.invalidate();
            return true;
        }
        match key {
            vk::ESCAPE => self.close_overlay(),
            vk::UP | vk::DOWN | vk::PRIOR | vk::NEXT => {
                if let Some(o) = self.overlay.as_mut() {
                    let n = o.items.len();
                    if n > 0 {
                        o.sel = match key {
                            vk::UP => o.sel.saturating_sub(1),
                            vk::DOWN => (o.sel + 1).min(n - 1),
                            vk::PRIOR => o.sel.saturating_sub(10),
                            _ => (o.sel + 10).min(n - 1),
                        };
                    }
                }
            }
            vk::RETURN | vk::SPACE => self.overlay_accept(),
            _ => return false,
        }
        self.invalidate();
        true
    }

    fn nav_key(&mut self, key: u16, _shift: bool) -> bool {
        let n = self.nav_nodes.len();
        if n == 0 {
            return false;
        }
        let step = |from: usize, d: i32, nodes: &[NavNode]| -> usize {
            let mut i = from as i32;
            loop {
                i += d;
                if i < 0 || i >= nodes.len() as i32 {
                    return from;
                }
                if !nodes[i as usize].section {
                    return i as usize;
                }
            }
        };
        let i = self.nav_focus.min(n - 1);
        match key {
            vk::UP => self.nav_focus = step(i, -1, &self.nav_nodes),
            vk::DOWN => self.nav_focus = step(i, 1, &self.nav_nodes),
            vk::HOME => self.nav_focus = 0,
            vk::END => self.nav_focus = n - 1,
            vk::RIGHT => {
                let nd = &self.nav_nodes[i];
                if nd.expandable && !nd.expanded {
                    let p = nd.path.clone();
                    self.toggle_nav(&p);
                } else {
                    self.nav_focus = step(i, 1, &self.nav_nodes);
                }
            }
            vk::LEFT => {
                let nd = &self.nav_nodes[i];
                if nd.expandable && nd.expanded {
                    let p = nd.path.clone();
                    self.toggle_nav(&p);
                } else {
                    let d = nd.depth;
                    if d > 0 {
                        if let Some(j) = (0..i).rev().find(|&j| self.nav_nodes[j].depth < d && !self.nav_nodes[j].section) {
                            self.nav_focus = j;
                        }
                    }
                }
            }
            // Numpad + and - open and close a node; * opens it and every folder inside it.
            0x6B | 0x6D => {
                let nd = &self.nav_nodes[i];
                if nd.expandable && nd.expanded == (key == 0x6D) {
                    let p = nd.path.clone();
                    self.toggle_nav(&p);
                }
            }
            0x6A => {
                let p = self.nav_nodes[i].path.clone();
                let k = if p == rivet_win::shell::THIS_PC { p.clone() } else { crate::app::vk(&p) };
                self.nav_expanded.insert(k.clone());
                if let Some(kids) = self.nav_children.get(&k).cloned() {
                    for (c, _, _) in kids.into_iter().filter(|k| k.2) {
                        self.nav_expanded.insert(crate::app::vk(&c));
                    }
                }
                self.rebuild_nav();
            }
            vk::RETURN | vk::SPACE => {
                let p = self.nav_nodes[i].path.clone();
                if p == crate::app::ADD_PIN {
                    self.ask_add_pin(None);
                } else if crate::navgroups::group_of_path(&p).is_some() {
                    self.toggle_nav(&p);
                } else if !p.is_empty() {
                    self.navigate(&p);
                }
            }
            vk::ESCAPE => self.focus_nav = false,
            _ => return false,
        }
        // Keep the focused node visible.
        let y = self.nav_focus as f32 * 30.0;
        let h = self.sidebar_rect.h - 16.0;
        if y < self.nav_scroll {
            self.nav_scroll = y;
        } else if y + 30.0 > self.nav_scroll + h {
            self.nav_scroll = y + 30.0 - h;
        }
        self.invalidate();
        true
    }

    fn view_key(&mut self, key: u16, shift: bool) -> bool {
        let pane = self.ws.tab().active_pane;
        let pr = self.pane_rects.get(pane).copied().unwrap_or(Rect::new(0.0, 0.0, 800.0, 600.0));
        let k = self.key();
        let Some(v) = self.views.get_mut(&k) else { return false };
        let n = v.order.len();
        let details = v.fv.mode == ViewMode::Details || v.fv.mode == ViewMode::Content;
        let per_page = {
            let row = v.positions.first().map(|r| r.h).unwrap_or(28.0).max(1.0);
            ((pr.h - 40.0) / row).max(1.0) as i32
        };
        let target = match key {
            vk::UP | vk::DOWN | vk::LEFT | vk::RIGHT if n > 0 => {
                let (dx, dy) = match key {
                    vk::UP => (0, -1),
                    vk::DOWN => (0, 1),
                    vk::LEFT => (-1, 0),
                    _ => (1, 0),
                };
                if details && dx != 0 {
                    // Details: Left/Right scroll horizontally like Explorer.
                    v.scroll_x = (v.scroll_x + dx as f32 * 40.0).max(0.0);
                    v.clamp_scroll(pr.w, pr.h);
                    self.invalidate();
                    return true;
                }
                match v.sel.focus {
                    None => Some(0),
                    Some(f) => v.neighbor(f, dx, dy).or(Some(f)),
                }
            }
            vk::HOME if n > 0 => Some(0),
            vk::END if n > 0 => Some(n - 1),
            vk::PRIOR if n > 0 => {
                let f = v.sel.focus.unwrap_or(0);
                let mut t = f;
                for _ in 0..per_page {
                    t = v.neighbor(t, 0, -1).unwrap_or(t);
                }
                Some(t)
            }
            vk::NEXT if n > 0 => {
                let f = v.sel.focus.unwrap_or(0);
                let mut t = f;
                for _ in 0..per_page {
                    t = v.neighbor(t, 0, 1).unwrap_or(t);
                }
                Some(t)
            }
            vk::SPACE if n > 0 => {
                // Space on an item that is already selected opens Quick Look.
                if v.sel.focus.map(|f| v.sel.is_selected(f)).unwrap_or(false) {
                    self.open_overlay(OverlayKind::QuickLook);
                    return true;
                }
                if v.sel.focus.is_none() {
                    v.sel.key_move(0, false, false);
                } else {
                    v.sel.space(false);
                }
                self.inspector_changed();
                self.invalidate();
                return true;
            }
            vk::RETURN => {
                if shift {
                    return false;
                }
                self.open_selection(false);
                return true;
            }
            vk::BACK => {
                self.go_history(true);
                return true;
            }
            _ => return false,
        };
        if let Some(t) = target {
            v.sel.key_move(t, false, shift);
            v.ensure_visible(t, pr.w, pr.h);
            self.inspector_changed();
            self.invalidate();
        }
        true
    }

    fn view_key_ctrl(&mut self, key: u16, shift: bool) -> bool {
        // Ctrl+arrows move focus without selecting; Ctrl+Space toggles (Explorer).
        let pane = self.ws.tab().active_pane;
        let pr = self.pane_rects.get(pane).copied().unwrap_or(Rect::new(0.0, 0.0, 800.0, 600.0));
        let k = self.key();
        let Some(v) = self.views.get_mut(&k) else { return false };
        if v.order.is_empty() {
            return false;
        }
        let f = v.sel.focus.unwrap_or(0);
        let t = match key {
            vk::UP => v.neighbor(f, 0, -1),
            vk::DOWN => v.neighbor(f, 0, 1),
            vk::LEFT if v.fv.mode.is_grid() => v.neighbor(f, -1, 0),
            vk::RIGHT if v.fv.mode.is_grid() => v.neighbor(f, 1, 0),
            vk::HOME => Some(0),
            vk::END => Some(v.order.len() - 1),
            vk::SPACE => {
                v.sel.space(true);
                self.inspector_changed();
                self.invalidate();
                return true;
            }
            _ => return false,
        };
        if let Some(t) = t {
            v.sel.key_move(t, true, shift);
            v.ensure_visible(t, pr.w, pr.h);
        }
        self.inspector_changed();
        self.invalidate();
        true
    }

    pub fn char_typed(&mut self, ch: char) {
        if ch.is_control() || self.overlay.is_some() || self.term_char(ch) {
            return;
        }
        if self.focus_nav && matches!(ch, '*' | '+' | '-') {
            return;
        }
        if self.settings.type_to_search && !self.focus_nav && !ch.is_whitespace() {
            // Folder Options: typing in the list goes to the search box.
            let t = format!("{}{ch}", self.search_text());
            self.set_search_text(&t);
            crate::edits::focus(self.edits.search);
            crate::edits::select(self.edits.search, t.chars().count() as i32, t.chars().count() as i32);
            self.search_due = Some(Instant::now() + std::time::Duration::from_millis(250));
            return;
        }
        let pane = self.ws.tab().active_pane;
        let pr = self.pane_rects.get(pane).copied().unwrap_or_default();
        let k = self.key();
        if let Some(v) = self.views.get_mut(&k) {
            if let Some(p) = v.type_select(ch) {
                v.sel.key_move(p, false, false);
                v.ensure_visible(p, pr.w, pr.h);
            }
        }
        self.inspector_changed();
        self.invalidate();
    }

    // ---------- edit controls ----------

    pub fn edit_key(&mut self, id: usize, lp: isize) {
        if lp == 0xFFFF {
            self.toast("A file name can't contain any of these characters: \\ / : * ? \" < > |", true);
            return;
        }
        if lp == 0 {
            // Focus left the control.
            match id {
                ID_ADDRESS if self.editing == Some(EditKind::Address) => {
                    if !crate::edits::has_focus(self.edits.address) {
                        self.end_edit(false);
                    }
                }
                ID_RENAME if matches!(self.editing, Some(EditKind::Rename { .. })) => {
                    if !crate::edits::has_focus(self.edits.rename) {
                        self.end_edit(true);
                    }
                }
                _ => {}
            }
            self.invalidate();
            return;
        }
        let key = (lp & 0xFFFF) as u16;
        let mods = (lp >> 16) as usize;
        let shift = mods & 2 != 0;
        match (id, key) {
            (ID_ADDRESS, vk::RETURN) => self.end_edit(true),
            (ID_ADDRESS, vk::ESCAPE) => self.end_edit(false),
            (ID_RENAME, vk::RETURN) => self.end_edit(true),
            (ID_RENAME, vk::ESCAPE) => self.end_edit(false),
            (ID_RENAME, vk::TAB) => {
                // Tab commits and renames the next item (Explorer).
                self.end_edit(true);
                let pane = self.ws.tab().active_pane;
                let pr = self.pane_rects.get(pane).copied().unwrap_or_default();
                let k = self.key();
                if let Some(v) = self.views.get_mut(&k) {
                    if let Some(f) = v.sel.focus {
                        let n = v.order.len();
                        let t = if shift { f.saturating_sub(1) } else { (f + 1).min(n.saturating_sub(1)) };
                        v.sel.key_move(t, false, false);
                        v.ensure_visible(t, pr.w, pr.h);
                    }
                }
                self.begin_rename();
            }
            (ID_SEARCH, vk::RETURN) => {
                self.search_due = None;
                let q = self.search_text();
                self.start_search(&q);
            }
            (ID_SEARCH, vk::ESCAPE) => {
                self.search_due = None;
                self.set_search_text("");
                self.start_search("");
                crate::edits::focus(self.hwnd);
            }
            (ID_SEARCH, vk::DOWN) | (ID_SEARCH, vk::TAB) => crate::edits::focus(self.hwnd),
            (ID_FIELD, k) if self.ow.is_some() => {
                self.ow_key(k);
            }
            (ID_FIELD, vk::RETURN) if self.dl.is_some() => self.dl_start(),
            (ID_FIELD, vk::ESCAPE) if self.dl.is_some() => self.close_download_dialog(),
            (ID_FIELD, vk::RETURN) => self.overlay_accept(),
            (ID_FIELD, vk::ESCAPE) => self.close_overlay(),
            (ID_FIELD, k) => {
                self.overlay_key(k);
            }
            _ => {}
        }
        self.invalidate();
    }

    pub fn edit_changed(&mut self, id: usize) {
        match id {
            ID_SEARCH if crate::edits::has_focus(self.edits.search) => {
                self.search_due = Some(Instant::now() + Duration::from_millis(220));
            }
            ID_FIELD if self.ow.is_some() => self.ow_filter_changed(),
            ID_FIELD if self.editing == Some(EditKind::Overlay) => {
                let t = crate::edits::get_text(self.edits.field);
                self.overlay_query_changed(t);
            }
            _ => {}
        }
    }

    // ---------- timers ----------

    /// Called every 100 ms. Returns whether anything needs a repaint.
    /// Move a tab into a new window at the pointer.
    pub fn tear_out(&mut self, index: usize) {
        let Some(path) = self.ws.tabs.get(index).map(|t| t.path().to_string()) else { return };
        let mut pt = windows::Win32::Foundation::POINT::default();
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt);
        }
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg(format!("--pos={},{}", pt.x, pt.y)).arg(&path).spawn();
        }
        self.close_tab(index);
    }

    /// Explorer's spring-loading: rest on a tab, a breadcrumb, a collapsed tree node or a folder
    /// while dragging and it opens, so a drop can go deeper without letting go.
    pub fn spring_hover(&mut self, over: bool) {
        let target = if over { self.spring_target() } else { None };
        match (&target, &self.spring) {
            (Some(t), Some((cur, _, _))) if t == cur => {}
            (Some(t), _) => self.spring = Some((t.clone(), Instant::now(), false)),
            (None, _) => self.spring = None,
        }
    }

    fn spring_target(&self) -> Option<String> {
        let (x, y) = self.mouse;
        match self.hit_at(x, y)?.1 {
            Hit::Tab(i) if i != self.ws.active => Some(format!("tab:{i}")),
            Hit::Crumb(p) if !p.eq_ignore_ascii_case(&self.cur_path()) => Some(format!("go:{p}")),
            Hit::Nav(p) | Hit::NavToggle(p) => {
                let n = self.nav_nodes.iter().find(|n| n.path == p)?;
                if n.expandable && !n.expanded {
                    Some(format!("expand:{p}"))
                } else {
                    None
                }
            }
            Hit::Pane(pane) => {
                let v = self.views.get(&self.key_for_pane(pane))?;
                let (lx, ly) = self.pane_local(pane, x, y)?;
                let it = v.hit(lx, ly).and_then(|i| v.item_at(i))?;
                (it.is_container() && it.kind != ItemKind::Virtual && pane == self.ws.tab().active_pane).then(|| format!("go:{}", it.path))
            }
            _ => None,
        }
    }

    fn spring_fire(&mut self) {
        let Some((t, at, false)) = self.spring.clone() else { return };
        let delay = if t.starts_with("tab:") { 500 } else if t.starts_with("expand:") { 700 } else { 1100 };
        if at.elapsed().as_millis() < delay {
            return;
        }
        self.spring = Some((t.clone(), at, true));
        if let Some(i) = t.strip_prefix("tab:").and_then(|i| i.parse::<usize>().ok()) {
            if i < self.ws.tabs.len() {
                self.ws.active = i;
                self.after_tab_switch();
            }
        } else if let Some(p) = t.strip_prefix("expand:") {
            self.toggle_nav(p);
        } else if let Some(p) = t.strip_prefix("go:") {
            self.navigate(p);
        }
        self.invalidate();
    }

    /// Pause / resume or cancel a job (from a card, the jobs list or the operations window).
    pub fn job_hit(&mut self, h: Hit) {
        match h {
            Hit::JobCancel(id) => {
                if let Some(j) = self.jobs.iter().find(|j| j.id == id) {
                    j.progress.cancel.store(true, Ordering::Relaxed);
                    j.progress.paused.store(false, Ordering::Relaxed);
                }
            }
            Hit::JobPause(id) => {
                if let Some(j) = self.jobs.iter().find(|j| j.id == id) {
                    let p = j.progress.paused.load(Ordering::Relaxed);
                    j.progress.paused.store(!p, Ordering::Relaxed);
                }
            }
            _ => {}
        }
        self.invalidate();
    }

    pub fn tick(&mut self) {
        self.ops_sync();
        let now = Instant::now();
        self.spring_fire();
        self.update_taskbar();
        self.drag_autoscroll();
        if self.jobs.iter().any(|j| j.finished.is_none()) {
            self.invalidate(); // progress cards and the jobs list move on their own
        }
        if let Some(t) = self.search_due {
            if now >= t {
                self.search_due = None;
                let q = self.search_text();
                self.start_search(&q);
            }
        }
        if let Some((t, path)) = self.rename_due.clone() {
            if now >= t {
                self.rename_due = None;
                if self.view().and_then(|v| v.focused().map(|f| f.path == path && v.sel.count() == 1)).unwrap_or(false) && self.press.is_none() {
                    self.begin_rename();
                }
            }
        }
        // Only a moving marquee is taken here; a click held over this tick must not be lost.
        if let Some(Press::Marquee { pane, x0, y0, base, moved: true }) = self.press.take_if(|p| matches!(p, Press::Marquee { moved: true, .. })) {
            // Auto-scroll while marquee-selecting near the pane edges.
            let pr = self.pane_rects.get(pane).copied().unwrap_or_default();
            let key = self.key_for_pane(pane);
            let my = self.mouse.1;
            if let Some(v) = self.views.get_mut(&key) {
                let d = if my < pr.y + 20.0 { -(pr.y + 20.0 - my).min(60.0) } else if my > pr.b() - 20.0 { (my - pr.b() + 20.0).min(60.0) } else { 0.0 };
                if d != 0.0 {
                    v.scroll += d;
                    v.clamp_scroll(pr.w, pr.h);
                }
            }
            self.update_marquee(pane, x0, y0, base.as_deref());
            self.press = Some(Press::Marquee { pane, x0, y0, base, moved: true });
            self.invalidate();
        }
        if self.jobs.iter().any(|j| j.finished.is_none()) || self.toast.is_some() || matches!(self.update, UpState::Downloading { .. }) {
            self.invalidate();
        }
        if let Some(t) = &self.toast {
            if now > t.until {
                self.toast = None;
                self.invalidate();
            }
        }
        // Debounced settings save.
        if self.settings_dirty && self.last_save.elapsed() > Duration::from_secs(2) {
            self.last_save = now;
            self.save_settings();
        }
        // Clipboard changed elsewhere: drop the cut ghosting.
        if !self.cut.is_empty() && rivet_win::clip::sequence() != self.cut_seq {
            self.cut.clear();
            self.invalidate();
        }
    }

    // ---------- worker messages ----------

    pub fn on_msg(&mut self, m: Msg) {
        match m {
            Msg::Partial { token, items } => {
                if let Some(key) = self.find_view_by_token(token) {
                    self.apply_partial(key, token, items);
                }
            }
            Msg::Listed { token, result } => {
                if let Some(key) = self.find_view_by_token(token) {
                    self.apply_listing(key, token, result);
                    if key == self.key() {
                        self.request_git();
                    }
                }
            }
            Msg::Relisted { token, items } => self.on_relisted(token, items),
            Msg::Apps { token, apps } => self.on_apps(token, apps),
            Msg::ShellReady { token, extras, apps } => {
                if let Some((t, opened)) = self.shell_menu {
                    if t == token {
                        self.shell_menu = None;
                        self.attach_shell(opened, token, extras, apps);
                    }
                }
            }
            Msg::ShellChosen { token, choice } => {
                if let Some((t, f)) = self.shell_then.take() {
                    if t == token {
                        f(self, choice);
                    } else {
                        self.shell_then = Some((t, f));
                    }
                }
            }
            Msg::Icon { key, px } => {
                self.icons.done(&key);
                let bmp = px.as_ref().and_then(|p| self.gfx.upload(p));
                self.bitmaps.insert(key, bmp);
            }
            Msg::Search { token, ev } => self.on_search(token, ev),
            Msg::CompareDone { token, diffs } => self.on_compare_done(token, diffs),
            Msg::TermOutput(o) => self.on_term_output(o),
            Msg::Probed { token, result } => self.on_probed(token, result),
            Msg::PropsDisk { token, bytes } => self.on_props_disk(token, bytes),
            Msg::Done { text, error, refresh } => self.on_done(text, error, refresh),
            Msg::Tip { path, text } => {
                if self.tip_pending.as_deref() == Some(path.as_str()) {
                    self.tip = Some((path, text));
                    self.invalidate();
                }
            }
            Msg::Mapped { remote, result } => self.on_mapped(remote, result),
            Msg::Alert { title, body } => self.dialog(title, body, Vec::new(), vec![("OK", crate::dialog::Style::Primary)], 0, |_, _| {}),
            Msg::PropsSize { token, size, done } => self.on_props_size(token, size, done),
            Msg::Connected { path, label, ok } => self.on_connected(path, label, ok),
            Msg::Git { path, root, status } => self.on_git(path, root, status),
            Msg::RuleHit { rule, path } => self.on_rule_hit(rule, path),
            Msg::JobDone { id, outcome } => self.on_job_done(id, outcome),
            Msg::ArchiveDone { id, result } => self.on_archive_done(id, result),
            Msg::FolderSize { path, bytes, files, folders } => self.on_folder_size(path, bytes, files, folders),
            Msg::Devices(d) => {
                for i in &d {
                    self.shell_names.insert(i.path.clone(), i.name.clone());
                }
                let changed = d.len() != self.devices.len() || d.iter().zip(&self.devices).any(|(a, b)| a.path != b.path);
                self.devices = d;
                if changed {
                    self.rebuild_nav();
                    if self.cur_path() == rivet_win::shell::THIS_PC {
                        let k = self.key();
                        self.load(k, true);
                    }
                }
            }
            Msg::Drives(d) => {
                self.drives = d;
                self.rebuild_nav();
                if self.cur_path() == rivet_win::shell::THIS_PC {
                    let k = self.key();
                    self.load(k, true);
                }
            }
            Msg::Preview { path, text } => {
                if self.quick_text.as_ref().map(|q| q.0 == path).unwrap_or(false) {
                    self.quick_text = Some((path.clone(), text.clone()));
                }
                if path == self.inspector.path {
                    self.inspector.preview = text;
                    self.inspector.preview_path = path;
                }
            }
            Msg::Update(ev) => self.on_update(ev),
            m @ (Msg::StorageProgress { .. } | Msg::StorageDone { .. } | Msg::DupProgress { .. } | Msg::DupDone { .. }) => self.on_tool_msg(m),
            Msg::ShellOpen { folder, select } => {
                // "Show in folder" from another app: come to the front with the item selected.
                unsafe {
                    use windows::Win32::UI::WindowsAndMessaging::*;
                    if IsIconic(self.hwnd).as_bool() {
                        let _ = ShowWindow(self.hwnd, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(self.hwnd);
                }
                self.navigate_select(&folder, select);
            }
            Msg::ShellNames(names) => {
                self.shell_names.extend(names);
                self.invalidate();
            }
            Msg::TreeChildren { path, children } => {
                for (p, l, _) in children.iter().filter(|c| !Self::is_fs_path(&c.0)) {
                    self.shell_names.insert(p.clone(), l.clone());
                }
                self.nav_children.insert(vk_path(&path), children);
                self.rebuild_nav();
            }
        }
        self.invalidate();
    }

    fn on_update(&mut self, ev: UpEvent) {
        match ev {
            UpEvent::Checked { manual, result } => match result {
                Ok(rivet_update::Check::UpToDate { latest }) => {
                    self.update = UpState::UpToDate(latest);
                    if manual {
                        self.toast(self.update.label(), false);
                    }
                }
                Ok(rivet_update::Check::Available(m)) => {
                    if !manual && self.settings.skipped_version == m.version {
                        self.update = UpState::Idle;
                        return;
                    }
                    self.update = UpState::Downloading { version: m.version.clone(), done: 0, total: m.msi.size };
                    self.update_manifest = Some(m.clone());
                    if manual {
                        self.toast(format!("Downloading Rivet {}…", m.version), false);
                    }
                    crate::updater::download(m);
                }
                Err(e) => {
                    self.update = UpState::Failed(e.clone());
                    if manual {
                        self.toast(format!("Couldn't check for updates: {e}"), true);
                    }
                }
            },
            UpEvent::Progress(d, t) => {
                if let UpState::Downloading { done, total, .. } = &mut self.update {
                    *done = d;
                    *total = t;
                }
            }
            UpEvent::Downloaded(r) => match (r, self.update_manifest.take()) {
                (Ok(p), Some(m)) => {
                    self.update = UpState::Ready(m, p);
                    self.update_banner = true;
                }
                (Err(e), _) => self.update = UpState::Failed(e),
                (Ok(_), None) => self.update = UpState::Idle,
            },
        }
    }

    pub fn install_update_now(&mut self) {
        if let UpState::Ready(_, p) = &self.update {
            let p = p.clone();
            self.save_settings();
            if crate::updater::install(&p, true) {
                self.update = UpState::Idle;
                self.closing = true;
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(self.hwnd), windows::Win32::UI::WindowsAndMessaging::WM_CLOSE, Default::default(), Default::default());
                }
            } else {
                self.toast("Couldn't start the installer.", true);
            }
        }
    }

    /// Window is closing: persist state and, if an update is ready, install it quietly.
    pub fn on_close(&mut self) {
        self.remember_view();
        self.save_settings();
        if let UpState::Ready(_, p) = &self.update {
            let _ = crate::updater::install(p, false);
        }
        for v in self.views.values_mut() {
            v.watcher = None;
        }
    }

    /// Item kind helper used by the drop host.
    pub fn drop_folder_at(&self, x: f32, y: f32) -> Option<String> {
        match self.hit_at(x, y).map(|(_, h)| h)? {
            Hit::Pane(p) => {
                let key = self.key_for_pane(p);
                let v = self.views.get(&key)?;
                let (lx, ly) = self.pane_local(p, x, y)?;
                if let Some(it) = v.hit(lx, ly).and_then(|pos| v.item_at(pos)) {
                    if it.is_container() && it.kind != ItemKind::Virtual {
                        return Some(it.path.clone());
                    }
                    if it.extension() == "exe" || it.extension() == "lnk" {
                        return Some(it.path.clone());
                    }
                }
                if v.virtual_page {
                    return if v.path == RECYCLE_BIN { Some(RECYCLE_BIN.to_string()) } else { None };
                }
                Some(v.path.clone())
            }
            Hit::Nav(p) | Hit::Crumb(p) if !p.is_empty() && p != rivet_win::shell::THIS_PC && p != HOME => Some(p),
            Hit::Tab(i) => self.ws.tabs.get(i).map(|t| t.path().to_string()).filter(|p| App::is_fs_path(p)),
            _ => None,
        }
    }
}

fn vk_path(p: &str) -> String {
    crate::app::vk(p)
}

