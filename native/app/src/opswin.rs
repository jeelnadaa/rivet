//! The file operations window: Rivet's own version of Windows' "copying" dialog. It is a window
//! of its own, with its own taskbar button and taskbar progress, so it stays when Rivet is
//! minimised. It lists every running copy, move and delete with a speed graph, time and items
//! left, pause and cancel. Closing it cancels everything in it, as in File Explorer. It opens
//! when an operation has run for a moment and closes itself when the last one ends.

use crate::app::{App, Hit};
use crate::gfx::{Align, Font, Gfx, Rect};
use crate::paint::g;
use rivet_win::wide;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED};
use windows::Win32::UI::WindowsAndMessaging::*;

const W: f32 = 500.0;
const TIMER: usize = 7;
const WM_MOUSELEAVE: u32 = 0x02A3;
/// An operation shows here once it has run this long (quick ones never flash a window).
const SHOW_AFTER_MS: u128 = 700;

pub struct OpsWin {
    pub hwnd: HWND,
    gfx: Gfx,
    hits: Vec<(Rect, Hit)>,
    hover: Option<Hit>,
    mouse: (f32, f32),
    details: bool,
    /// Per job: (fraction done, speed) samples for the graph, and the last reading.
    hist: HashMap<u64, Vec<(f32, f32)>>,
    last: HashMap<u64, (Instant, u64, f32)>,
    idle_since: Option<Instant>,
    taskbar: Option<ITaskbarList3>,
    shown_h: i32,
    opened: Instant,
}

struct Row {
    id: u64,
    verb: String,
    from: String,
    to: String,
    frac: f32,
    paused: bool,
    current: String,
    elapsed: f32,
    bytes: (u64, u64),
    items: (u64, u64),
    cancelling: bool,
}

fn rows(app: &App) -> Vec<Row> {
    app.jobs
        .iter()
        .filter(|j| j.finished.is_none() && !j.sources.is_empty() && j.started.elapsed().as_millis() > SHOW_AFTER_MS)
        .map(|j| {
            let p = &j.progress;
            let (t, d) = (p.total.load(Ordering::Relaxed), p.done.load(Ordering::Relaxed));
            let frac = if t > 0 { (d as f32 / t as f32).min(1.0) } else { 0.0 };
            let from = j.sources.first().and_then(|s| rivet_core::names::parent(s)).map(|s| rivet_core::names::leaf(&s).to_string()).unwrap_or_default();
            let to = j.dest.as_deref().map(|d| rivet_core::names::leaf(d).to_string()).unwrap_or_default();
            Row {
                id: j.id,
                verb: j.label.clone(),
                from,
                to,
                frac,
                paused: p.paused.load(Ordering::Relaxed),
                current: p.current.lock().map(|c| c.clone()).unwrap_or_default(),
                elapsed: j.started.elapsed().as_secs_f32(),
                bytes: (p.bytes_done.load(Ordering::Relaxed), p.bytes_total.load(Ordering::Relaxed)),
                items: (p.items_done.load(Ordering::Relaxed), p.items_total.load(Ordering::Relaxed)),
                cancelling: p.cancel.load(Ordering::Relaxed),
            }
        })
        .collect()
}

fn time_left(secs: f32) -> String {
    if secs < 5.0 {
        "A few seconds".into()
    } else if secs < 90.0 {
        format!("About {} seconds", ((secs / 5.0).round() as u32 * 5).max(5))
    } else if secs < 3600.0 {
        format!("About {} minutes", (secs / 60.0).round() as u32)
    } else {
        format!("About {:.1} hours", secs / 3600.0)
    }
}

fn speed_text(bps: f32) -> String {
    format!("{}/s", rivet_core::format::size_short(bps.max(0.0) as u64))
}

impl App {
    /// Open the window when something has run for a moment; close it when nothing is left.
    pub fn ops_sync(&mut self) {
        if !self.settings.ops_window {
            return;
        }
        let running = !rows(self).is_empty();
        let any = self.jobs.iter().any(|j| j.finished.is_none() && !j.sources.is_empty());
        match (&mut self.ops, running) {
            (None, true) => self.open_ops(),
            (Some(o), _) if !any => {
                let since = *o.idle_since.get_or_insert_with(Instant::now);
                if since.elapsed().as_millis() > 350 {
                    self.close_ops();
                }
            }
            (Some(o), _) => {
                o.idle_since = None;
            }
            _ => {}
        }
    }

    fn open_ops(&mut self) {
        unsafe {
            let hinst = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default();
            static REGISTERED: std::sync::Once = std::sync::Once::new();
            REGISTERED.call_once(|| {
                let icon = LoadIconW(Some(hinst.into()), PCWSTR(1 as *const u16)).unwrap_or_default();
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(proc),
                    hInstance: hinst.into(),
                    hIcon: icon,
                    hIconSm: icon,
                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                    lpszClassName: w!("RivetOperations"),
                    ..Default::default()
                };
                RegisterClassExW(&wc);
            });
            let s = self.gfx.dpi / 96.0;
            let (w, h) = ((W * s) as i32, (230.0 * s) as i32);
            // Centred on the screen Rivet is on (inside its work area, so never off screen or
            // under the taskbar), as File Explorer places its copy window.
            let (x, y) = {
                use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
                let mon = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                let wa = if GetMonitorInfoW(mon, &mut mi).as_bool() { mi.rcWork } else { RECT { left: 0, top: 0, right: 1280, bottom: 800 } };
                let x = wa.left + ((wa.right - wa.left) - w) / 2;
                // A little above the middle, leaving room to grow downwards with more details.
                let y = wa.top + ((wa.bottom - wa.top) - (h as f32 * 2.0) as i32).max(0) / 2;
                (x.max(wa.left), y.max(wa.top))
            };
            let Ok(hwnd) = CreateWindowExW(WS_EX_APPWINDOW, w!("RivetOperations"), w!("Rivet"), WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, x, y, w, h, None, None, Some(hinst.into()), None) else { return };
            crate::apply_window_theme(hwnd, self.pal.dark);
            let Ok(gfx) = Gfx::new(hwnd, self.gfx.dpi) else {
                let _ = DestroyWindow(hwnd);
                return;
            };
            let taskbar = windows::Win32::System::Com::CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, windows::Win32::System::Com::CLSCTX_ALL).ok().filter(|t| t.HrInit().is_ok());
            self.ops = Some(OpsWin { hwnd, gfx, hits: Vec::new(), hover: None, mouse: (-1.0, -1.0), details: self.settings.ops_details, hist: HashMap::new(), last: HashMap::new(), idle_since: None, taskbar, shown_h: h, opened: Instant::now() });
            self.ops_fit();
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetTimer(Some(hwnd), TIMER, 200, None);
        }
        self.invalidate();
    }

    fn close_ops(&mut self) {
        if let Some(o) = self.ops.take() {
            unsafe {
                if let Some(t) = &o.taskbar {
                    let _ = t.SetProgressState(o.hwnd, TBPF_NOPROGRESS);
                }
                let _ = KillTimer(Some(o.hwnd), TIMER);
                let _ = DestroyWindow(o.hwnd);
            }
        }
        self.invalidate();
    }

    /// Size the window to what it lists.
    fn ops_fit(&mut self) {
        let n = rows(self).len().clamp(1, 4) as f32;
        let Some(o) = self.ops.as_mut() else { return };
        let per = if o.details { 236.0 } else { 104.0 };
        let client = n * per + 52.0;
        let s = o.gfx.dpi / 96.0;
        let mut r = RECT { left: 0, top: 0, right: (W * s) as i32, bottom: (client * s) as i32 };
        unsafe {
            let _ = windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, false, WS_EX_APPWINDOW, o.gfx.dpi as u32);
            let h = r.bottom - r.top;
            if h != o.shown_h {
                o.shown_h = h;
                let mut cur = RECT::default();
                let _ = GetWindowRect(o.hwnd, &mut cur);
                let mut top = cur.top;
                {
                    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
                    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                    if GetMonitorInfoW(MonitorFromWindow(o.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() && top + h > mi.rcWork.bottom {
                        top = (mi.rcWork.bottom - h).max(mi.rcWork.top);
                    }
                }
                let _ = SetWindowPos(o.hwnd, None, cur.left, top, r.right - r.left, h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }

    /// Every 200 ms: sample speeds, update the title and taskbar, repaint.
    fn ops_tick(&mut self) {
        self.ops_sync();
        let rs = rows(self);
        let Some(o) = self.ops.as_mut() else { return };
        for r in &rs {
            let now = Instant::now();
            // Bytes when the engine reports them, else progress units.
            let amount = if r.bytes.1 > 0 { r.bytes.0 } else { (r.frac * 1_000_000.0) as u64 };
            if let Some((t0, a0, s0)) = o.last.get(&r.id).copied() {
                let dt = now.duration_since(t0).as_secs_f32();
                if dt >= 0.18 {
                    let inst = amount.saturating_sub(a0) as f32 / dt;
                    let sp = if r.paused { 0.0 } else { s0 * 0.6 + inst * 0.4 };
                    o.last.insert(r.id, (now, amount, sp));
                    let h = o.hist.entry(r.id).or_default();
                    if h.last().map(|l| r.frac > l.0 + 0.002 || r.paused).unwrap_or(true) {
                        h.push((r.frac, sp));
                    }
                }
            } else {
                o.last.insert(r.id, (now, amount, 0.0));
            }
        }
        let ids: Vec<u64> = rs.iter().map(|r| r.id).collect();
        o.hist.retain(|k, _| ids.contains(k));
        o.last.retain(|k, _| ids.contains(k));
        let title = match rs.len() {
            0 => "Finishing…".to_string(),
            1 => format!("{}% complete", (rs[0].frac * 100.0) as u32),
            n => format!("{n} operations running"),
        };
        let wt = wide(&title);
        unsafe {
            let _ = SetWindowTextW(o.hwnd, PCWSTR(wt.as_ptr()));
            if let Some(t) = &o.taskbar {
                let f = if rs.is_empty() { 1.0 } else { rs.iter().map(|r| r.frac).sum::<f32>() / rs.len() as f32 };
                let _ = t.SetProgressState(o.hwnd, if rs.iter().all(|r| r.paused) && !rs.is_empty() { TBPF_PAUSED } else { TBPF_NORMAL });
                let _ = t.SetProgressValue(o.hwnd, (f * 1000.0) as u64, 1000);
            }
            let _ = InvalidateRect(Some(o.hwnd), None, false);
        }
        self.ops_fit();
    }

    /// Draw the window, borrowing the App's drawing helpers by swapping in its own target.
    fn paint_ops(&mut self) {
        let Some(mut o) = self.ops.take() else { return };
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(o.hwnd, &mut rc);
        }
        let (pw, ph) = ((rc.right - rc.left).max(1) as u32, (rc.bottom - rc.top).max(1) as u32);
        std::mem::swap(&mut self.gfx, &mut o.gfx);
        std::mem::swap(&mut self.hits, &mut o.hits);
        std::mem::swap(&mut self.hover, &mut o.hover);
        let (w0, h0, m0) = (self.w, self.h, self.mouse);
        if self.gfx.ensure_target(pw, ph).is_ok() {
            self.gfx.resize(pw, ph);
            let s = self.gfx.dpi / 96.0;
            self.w = pw as f32 / s;
            self.h = ph as f32 / s;
            self.mouse = o.mouse;
            self.hits.clear();
            self.gfx.begin();
            let details = o.details;
            let hist = o.hist.clone();
            let speeds: HashMap<u64, f32> = o.last.iter().map(|(k, v)| (*k, v.2)).collect();
            let fade = (o.opened.elapsed().as_secs_f32() / crate::paint::motion(0.18)).min(1.0);
            self.paint_ops_body(details, &hist, &speeds, fade);
            if !self.gfx.end() {
                self.gfx.discard();
            }
        }
        self.w = w0;
        self.h = h0;
        self.mouse = m0;
        std::mem::swap(&mut self.gfx, &mut o.gfx);
        std::mem::swap(&mut self.hits, &mut o.hits);
        std::mem::swap(&mut self.hover, &mut o.hover);
        self.ops = Some(o);
    }

    fn paint_ops_body(&mut self, details: bool, hist: &HashMap<u64, Vec<(f32, f32)>>, speeds: &HashMap<u64, f32>, fade: f32) {
        let p = self.pal;
        let full = Rect::new(0.0, 0.0, self.w, self.h);
        self.gfx.fill(full, p.panel);
        self.gfx.push_opacity(1.0 - (1.0 - fade).powi(3));
        let rs = rows(self);
        let per = if details { 236.0 } else { 104.0 };
        let mut y = 0.0;
        for (i, r) in rs.iter().take(4).enumerate() {
            if i > 0 {
                self.gfx.fill(Rect::new(20.0, y, self.w - 40.0, 1.0), p.border);
            }
            let x = 22.0;
            let cw = self.w - 44.0;
            // What and where.
            // "Copying 3 items from Photos to Backup" (the job label already says "to ...").
            let verb = r.verb.split(" to ").next().unwrap_or(&r.verb).to_string();
            let line = if r.to.is_empty() || r.from.is_empty() { r.verb.clone() } else { format!("{verb} from {} to {}", r.from, r.to) };
            self.gfx.text(&line, Rect::new(x, y + 14.0, cw - 80.0, 20.0), Font::Small, p.text2, Align::Left);
            let head = if r.cancelling {
                "Cancelling…".to_string()
            } else if r.paused {
                format!("{}% complete · Paused", (r.frac * 100.0) as u32)
            } else {
                format!("{}% complete", (r.frac * 100.0) as u32)
            };
            self.gfx.text(&head, Rect::new(x, y + 34.0, cw - 80.0, 30.0), Font::Heading, p.text, Align::Left);
            self.button(Rect::new(x + cw - 68.0, y + 30.0, 32.0, 32.0), if r.paused { g::PLAY } else { g::PAUSE }, Hit::JobPause(r.id), !r.cancelling);
            self.button(Rect::new(x + cw - 32.0, y + 30.0, 32.0, 32.0), g::CLOSE, Hit::JobCancel(r.id), !r.cancelling);
            // The bar slides to its value.
            let f = self.tween(&format!("ops-bar:{}", r.id), r.frac, 0.25);
            let bar = Rect::new(x, y + 74.0, cw, 6.0);
            self.gfx.round(bar, 3.0, p.raised);
            if f > 0.0 {
                self.gfx.round(Rect::new(bar.x, bar.y, (bar.w * f).max(6.0), bar.h), 3.0, if r.paused { p.warn } else { p.action });
            }
            if details {
                // Speed graph, as File Explorer draws it: speed (height) across the job (width).
                let gr = Rect::new(x, y + 92.0, cw, 76.0);
                self.gfx.round(gr, 8.0, p.raised.alpha(0.6));
                let pts = hist.get(&r.id).cloned().unwrap_or_default();
                let max = pts.iter().map(|p| p.1).fold(1.0f32, f32::max) * 1.15;
                let mut last = (gr.x, gr.b());
                for (fx, sp) in &pts {
                    let px = gr.x + gr.w * fx.clamp(0.0, 1.0);
                    let py = gr.b() - gr.h * (sp / max).clamp(0.0, 1.0);
                    if px > last.0 {
                        // Filled columns under the line.
                        self.gfx.fill(Rect::new(last.0, py.min(last.1), (px - last.0).max(1.0), gr.b() - py.min(last.1)), p.action.alpha(0.22));
                        self.gfx.line(last.0, last.1, px, py, p.action, 1.5);
                    }
                    last = (px, py);
                }
                let sp = speeds.get(&r.id).copied().unwrap_or(0.0);
                if r.bytes.1 > 0 && sp > 0.0 {
                    let sy = gr.b() - gr.h * (sp / max).clamp(0.0, 1.0);
                    self.gfx.line(gr.x, sy, gr.r(), sy, p.text2.alpha(0.5), 1.0);
                    self.gfx.text(&format!("Speed: {}", speed_text(sp)), Rect::new(gr.x, (sy - 20.0).max(gr.y), gr.w - 8.0, 18.0), Font::SmallBold, p.text, Align::Right);
                }
                let name = rivet_core::names::leaf(&r.current).to_string();
                let left = if r.paused {
                    "Paused".to_string()
                } else if r.frac > 0.02 && r.elapsed > 1.0 {
                    time_left(r.elapsed * (1.0 - r.frac) / r.frac)
                } else {
                    "Calculating…".into()
                };
                let items = if r.items.1 > 0 {
                    let n = r.items.1.saturating_sub(r.items.0);
                    if r.bytes.1 > 0 {
                        format!("{} ({})", n, rivet_core::format::size_short(r.bytes.1.saturating_sub(r.bytes.0)))
                    } else {
                        n.to_string()
                    }
                } else {
                    "Calculating…".into()
                };
                let mut ly = y + 176.0;
                let mut lines = vec![("Name", name), ("Time remaining", left)];
                if r.items.1 > 0 {
                    lines.push(("Items remaining", items));
                }
                for (k, v) in lines {
                    self.gfx.text(k, Rect::new(x, ly, 120.0, 18.0), Font::Small, p.muted, Align::Left);
                    self.gfx.text(&v, Rect::new(x + 124.0, ly, cw - 124.0, 18.0), Font::Small, p.text, Align::Left);
                    ly += 18.0;
                }
            }
            y += per;
        }
        if rs.len() > 4 {
            self.gfx.text(&format!("and {} more", rs.len() - 4), Rect::new(22.0, y - 20.0, self.w - 44.0, 18.0), Font::Small, p.muted, Align::Left);
        }
        // Footer: details toggle.
        let fy = self.h - 44.0;
        self.gfx.fill(Rect::new(0.0, fy, self.w, 44.0), p.sidebar);
        let label = if details { "Fewer details" } else { "More details" };
        let lw = self.gfx.measure(label, Font::Small) + 30.0;
        let lr = Rect::new(18.0, fy + 8.0, lw, 28.0);
        if self.hovering(&Hit::OpsDetails) {
            let c = self.hover_col();
            self.gfx.round(lr, 6.0, c);
        }
        self.gfx.glyph(if details { g::CHEVRON_U } else { g::CHEVRON_D }, Rect::new(lr.x + 4.0, lr.y, 18.0, lr.h), Font::IconSmall, p.text2);
        self.gfx.text(label, Rect::new(lr.x + 24.0, lr.y, lw, lr.h), Font::Small, p.text2, Align::Left);
        self.hits.push((lr, Hit::OpsDetails));
        self.gfx.pop_opacity();
    }

    fn ops_hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.ops.as_ref()?.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|h| h.1.clone())
    }

    fn ops_mouse(&mut self, x: f32, y: f32) {
        let h = self.ops_hit(x, y);
        if let Some(o) = self.ops.as_mut() {
            o.mouse = (x, y);
            if o.hover != h {
                o.hover = h;
                unsafe {
                    let _ = InvalidateRect(Some(o.hwnd), None, false);
                }
            }
        }
    }

    fn ops_click(&mut self, x: f32, y: f32) {
        match self.ops_hit(x, y) {
            Some(Hit::OpsDetails) => {
                if let Some(o) = self.ops.as_mut() {
                    o.details = !o.details;
                    self.settings.ops_details = o.details;
                    self.settings_dirty = true;
                }
                self.ops_fit();
            }
            Some(h @ (Hit::JobPause(_) | Hit::JobCancel(_))) => self.job_hit(h),
            _ => {}
        }
        if let Some(o) = &self.ops {
            unsafe {
                let _ = InvalidateRect(Some(o.hwnd), None, false);
            }
        }
    }

    /// The window's close button: cancel everything in it (File Explorer does the same).
    fn ops_close(&mut self) {
        for j in self.jobs.iter().filter(|j| j.finished.is_none() && !j.sources.is_empty()) {
            j.progress.cancel.store(true, Ordering::Relaxed);
            j.progress.paused.store(false, Ordering::Relaxed);
        }
        self.toast("Cancelled the running operations", false);
        self.ops_tick();
    }
}

fn pt(app_dpi: f32, lp: LPARAM) -> (f32, f32) {
    let s = app_dpi / 96.0;
    ((lp.0 & 0xFFFF) as i16 as f32 / s, ((lp.0 >> 16) & 0xFFFF) as i16 as f32 / s)
}

extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) } as f32;
    match msg {
        WM_PAINT => {
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut ps);
                let _ = EndPaint(hwnd, &ps);
            }
            crate::with_app(|a| a.paint_ops());
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_TIMER if wp.0 == TIMER => {
            crate::with_app(|a| a.ops_tick());
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            unsafe {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
            }
            let (x, y) = pt(dpi, lp);
            crate::with_app(|a| a.ops_mouse(x, y));
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            crate::with_app(|a| a.ops_mouse(-1.0, -1.0));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = pt(dpi, lp);
            crate::with_app(|a| a.ops_click(x, y));
            LRESULT(0)
        }
        WM_CLOSE => {
            crate::with_app(|a| a.ops_close());
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}
