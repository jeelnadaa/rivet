//! Rivet's own menus. Every menu (context, tab, column, breadcrumb, "New", "Sort", ...) is drawn
//! in the window with the app's look, including the Shell's entries (Open with, Send to,
//! 7-Zip, WinRAR, Defender, ...), which are read from the Shell menu and run through it.

use crate::app::{App, Hit, Modal};
use crate::gfx::{Align, Font, Rect};
use crate::theme::Rgba;
use rivet_win::menu::{Choice, Node, Prepared};
use std::collections::HashMap;
use std::time::Instant;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

pub enum Then {
    Own(Box<dyn FnOnce(&mut App, u32)>),
    /// The Shell part arrives a moment after the menu opens (see `attach_shell`).
    Shell(Option<Prepared>, Box<dyn FnOnce(&mut App, Choice)>),
}

pub struct Popup {
    pub nodes: Vec<Node>,
    /// Open submenu chain (indices) below the root level.
    pub path: Vec<usize>,
    /// Highlighted item per level.
    pub hover: Vec<Option<usize>>,
    pub origin: (f32, f32),
    pub screen: POINT,
    pub opened: Instant,
    pub rects: Vec<Rect>,
    pub then: Option<Then>,
    bitmaps: HashMap<Vec<usize>, Option<ID2D1Bitmap>>,
}

/// Marks the "More options" entry whose children come from the Shell.
pub const MORE_ID: u32 = 0xFFFF_FFF0;

/// Marks Rivet's own "Open with" entry, filled with the apps registered for the file type.
pub const OPENWITH_ID: u32 = 0xFFFF_FFF1;

fn loading() -> Vec<Node> {
    vec![Node { text: "Loading…".into(), ..Default::default() }]
}

pub fn more_node() -> Node {
    Node { id: MORE_ID, text: "More options".into(), enabled: true, children: loading(), ..Default::default() }
}

/// Icons for Rivet's own commands (Segoe Fluent Icons).
fn glyph_for(id: u32) -> Option<u32> {
    use crate::paint::g;
    use rivet_core::commands::Cmd::*;
    if id == MORE_ID {
        return Some(g::MORE);
    }
    if id == OPENWITH_ID {
        return Some(0xE7AC);
    }
    if (crate::menus::MENU_OPENWITH..crate::menus::MENU_OPENWITH + 32).contains(&id) {
        return Some(0xECAA);
    }
    if (crate::extras::MENU_PLUGIN..crate::extras::MENU_PLUGIN + crate::extras::MAX_PLUGINS).contains(&id) {
        return Some(0xEA86);
    }
    if id == crate::organize::MENU_COLOR {
        return Some(0xE790);
    }
    if id == crate::organize::MENU_TAGS {
        return Some(0xE8EC);
    }
    if id == crate::organize::MENU_NOTE {
        return Some(0xE70B);
    }
    if id == crate::menus::MENU_RESTORE {
        return Some(g::UNDO);
    }
    {
        use crate::explorer::*;
        let gl = match id {
            X_EJECT => Some(0xF847),
            X_FORMAT => Some(0xEDA2),
            X_LABEL => Some(g::RENAME),
            X_DISCONNECT => Some(0xE8CD),
            X_MAP => Some(0xE8CE),
            X_WALLPAPER => Some(0xE7F4),
            X_ROT_L => Some(0xE80C),
            X_ROT_R => Some(0xE7AD),
            X_RUNAS => Some(0xEA18),
            X_MOUNT => Some(0xE958),
            X_KEEP => Some(0xE896),
            X_FREE => Some(0xE753),
            X_OPEN_LOC => Some(0xE838),
            X_SHARE => Some(0xE72D),
            X_FAV => Some(0xE734),
            X_COPY_ADDR => Some(g::COPY),
            X_EDIT_ADDR => Some(g::RENAME),
            X_PIN_UP => Some(0xE74A),
            X_PIN_DOWN => Some(0xE74B),
            X_UNBLOCK => Some(0xE785),
            X_EDIT => Some(0xE70F),
            X_PREVIEW => Some(0xE7B3),
            X_INSTALL_FONT => Some(0xE8D2),
            X_COPY_TREE => Some(0xE8B7),
            X_OPEN_CODE => Some(0xE943),
            X_REMOVE_RECENT => Some(0xE711),
            X_EMPTY_BIN => Some(0xE74D),
            X_RESTORE_ALL => Some(0xE777),
            _ if (X_NEW..X_NEW_MAX).contains(&id) => Some(g::DOC),
            _ => None,
        };
        if gl.is_some() {
            return gl;
        }
    }
    Some(match crate::menus::cmd_from_id(id)? {
        Open => 0xE8E5,
        OpenInNewTab => 0xECCD,
        OpenInNewWindow => 0xE8A7,
        OpenWith => 0xE7AC,
        Cut => g::CUT,
        Copy => g::COPY,
        Paste | PasteShortcut => g::PASTE,
        Rename | BatchRename => g::RENAME,
        Delete | DeletePermanently => g::DELETE,
        CopyPath => 0xE71B,
        CreateShortcut => 0xE71B,
        PinToQuickAccess => g::PIN,
        OpenTerminal => 0xE756,
        Compress => 0xF012,
        ExtractHere | ExtractTo => 0xE8B7,
        Properties => g::PROPERTIES,
        Refresh => g::REFRESH,
        Undo => g::UNDO,
        Redo => 0xE7A6,
        NewFolder => 0xE8F4,
        NewTextFile => g::DOC,
        SelectAll => 0xE8B3,
        SizeFolders | StorageAnalyze => 0xEDA2,
        FindDuplicates => 0xE8C8,
        _ => return None,
    })
}

const ROW: f32 = 32.0;
const SEP: f32 = 9.0;
const ANIM_MS: f32 = 140.0;

fn split(text: &str) -> (&str, &str) {
    match text.split_once('\t') {
        Some((a, b)) => (a, b),
        None => (text, ""),
    }
}

impl Popup {
    pub fn level(&self, l: usize) -> &[Node] {
        let mut items: &[Node] = &self.nodes;
        for &i in self.path.iter().take(l) {
            match items.get(i) {
                Some(n) => items = &n.children,
                None => return &[],
            }
        }
        items
    }

    fn levels(&self) -> usize {
        self.path.len() + 1
    }

    fn usable(n: &Node) -> bool {
        !n.separator && n.enabled
    }
}

impl App {
    /// Show a menu at a screen point.
    pub fn open_popup(&mut self, pt: POINT, nodes: Vec<Node>, then: Then) {
        self.close_popup();
        if nodes.is_empty() {
            match then {
                Then::Own(f) => f(self, 0),
                Then::Shell(_, f) => f(self, Choice::None),
            }
            return;
        }
        let mut c = pt;
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::ScreenToClient(self.hwnd, &mut c);
        }
        let s = self.gfx.dpi / 96.0;
        let origin = (crate::gfx::unmirror_x(c.x as f32 / s), c.y as f32 / s);
        let mut nodes = nodes;
        for n in nodes.iter_mut().filter(|n| n.id == OPENWITH_ID) {
            n.children = loading();
        }
        self.popup = Some(Popup { nodes, path: Vec::new(), hover: vec![None], origin, screen: pt, opened: Instant::now(), rects: Vec::new(), then: Some(then), bitmaps: HashMap::new() });
        self.invalidate();
    }

    /// Close without choosing.
    pub fn close_popup(&mut self) {
        if let Some(mut p) = self.popup.take() {
            match p.then.take() {
                Some(Then::Own(f)) => f(self, 0),
                Some(Then::Shell(_, f)) => f(self, Choice::None),
                None => {}
            }
            self.invalidate();
        }
    }

    fn choose_popup(&mut self, l: usize, i: usize) {
        let Some(p) = self.popup.as_mut() else { return };
        let Some(n) = p.level(l).get(i).cloned() else { return };
        if n.separator || !n.enabled {
            return;
        }
        if !n.children.is_empty() {
            p.path.truncate(l);
            p.path.push(i);
            p.hover.truncate(l + 1);
            p.hover[l] = Some(i);
            p.hover.push(n.children.iter().position(Popup::usable));
            self.invalidate();
            return;
        }
        let mut p = self.popup.take().unwrap();
        let screen = p.screen;
        match p.then.take() {
            Some(Then::Own(f)) => f(self, n.id),
            Some(Then::Shell(prep, f)) if n.id < rivet_win::menu::SHELL_FIRST => {
                drop(prep);
                f(self, Choice::Own(n.id));
            }
            Some(Then::Shell(Some(prep), f)) => {
                // A handler may show its own window: run it outside the App borrow.
                let id = n.id;
                self.modals.push(Modal::Run(Box::new(move |hwnd| {
                    let c = prep.choose(hwnd, id, screen);
                    drop(prep);
                    crate::with_app(|a| f(a, c));
                })));
            }
            Some(Then::Shell(None, f)) => f(self, Choice::None),
            None => {}
        }
        self.invalidate();
    }

    /// Fill "More options" with what installed handlers add, once the Shell has built it.
    pub fn attach_shell(&mut self, token: Instant, prep: Prepared, extras: Vec<Node>, apps: Vec<rivet_win::shell::AssocApp>) {
        let Some(p) = self.popup.as_mut() else { return };
        if p.opened != token {
            return; // that menu is gone
        }
        let mut extras = extras;
        if let Some(oi) = p.nodes.iter().position(|n| n.id == OPENWITH_ID) {
            // Rivet has its own "Open with"; drop the Shell's copy of it.
            let label = p.nodes[oi].text.to_lowercase();
            extras.retain(|n| n.text.to_lowercase() != label);
            let mut kids: Vec<Node> = apps.into_iter().enumerate().map(|(i, a)| Node { id: crate::menus::MENU_OPENWITH + i as u32, text: a.name, enabled: true, icon: a.icon, ..Default::default() }).collect();
            if !kids.is_empty() {
                kids.push(Node { separator: true, ..Default::default() });
            }
            kids.push(Node { id: crate::menus::cmd_id(rivet_core::commands::Cmd::OpenWith), text: "Choose another app…".into(), enabled: true, ..Default::default() });
            p.nodes[oi].children = kids;
            if p.path.first() == Some(&oi) {
                p.hover.truncate(2);
                p.hover[1] = None;
            }
        }
        let Some(mi) = p.nodes.iter().position(|n| n.id == MORE_ID) else { return };
        if extras.is_empty() {
            p.nodes.remove(mi);
            if mi > 0 && p.nodes.get(mi - 1).map(|n| n.separator).unwrap_or(false) {
                p.nodes.remove(mi - 1);
            }
            p.path.clear();
            p.hover.truncate(1);
            p.hover[0] = None;
        } else {
            p.nodes[mi].children = extras;
            if p.path.first() == Some(&mi) {
                p.path.truncate(1);
                p.hover.truncate(2);
                p.hover[1] = None;
            }
        }
        p.bitmaps.clear();
        if let Some(Then::Shell(slot, _)) = p.then.as_mut() {
            *slot = Some(prep);
        }
        self.invalidate();
    }

    /// Mouse down while a menu is open. Returns true when the menu took the click.
    pub fn popup_mouse_down(&mut self, x: f32, y: f32) -> bool {
        if self.popup.is_none() {
            return false;
        }
        match self.hit_at(x, y).map(|h| h.1) {
            Some(Hit::MenuItem(l, i)) => self.choose_popup(l, i),
            Some(Hit::MenuPanel) => {}
            _ => self.close_popup(),
        }
        true
    }

    pub fn popup_mouse_up(&mut self, x: f32, y: f32) -> bool {
        // Press-drag-release on an item chooses it, like Windows menus.
        if let (Some(p), Some(Hit::MenuItem(l, i))) = (&self.popup, self.hit_at(x, y).map(|h| h.1)) {
            if p.opened.elapsed().as_millis() > 300 && p.level(l).get(i).map(|n| n.children.is_empty()).unwrap_or(false) {
                self.choose_popup(l, i);
                return true;
            }
        }
        self.popup.is_some()
    }

    pub fn popup_hover(&mut self, x: f32, y: f32) {
        let Some(Hit::MenuItem(l, i)) = self.hit_at(x, y).map(|h| h.1) else { return };
        let Some(p) = self.popup.as_mut() else { return };
        if p.hover.get(l).copied().flatten() == Some(i) && (p.path.len() > l || p.level(l).get(i).map(|n| n.children.is_empty()).unwrap_or(true)) {
            return;
        }
        let has_kids = p.level(l).get(i).map(|n| !n.children.is_empty() && n.enabled).unwrap_or(false);
        p.path.truncate(l);
        p.hover.truncate(l + 1);
        p.hover[l] = Some(i);
        if has_kids {
            p.path.push(i);
            p.hover.push(None);
        }
        self.invalidate();
    }

    pub fn popup_key(&mut self, key: u16) -> bool {
        use rivet_core::commands::vk;
        let Some(p) = self.popup.as_mut() else { return false };
        let l = p.levels() - 1;
        let items = p.level(l).to_vec();
        let cur = p.hover[l];
        let step = |from: Option<usize>, d: i32| -> Option<usize> {
            let n = items.len() as i32;
            let mut i = from.map(|x| x as i32).unwrap_or(if d > 0 { -1 } else { n });
            for _ in 0..n {
                i = (i + d).rem_euclid(n);
                if Popup::usable(&items[i as usize]) {
                    return Some(i as usize);
                }
            }
            from
        };
        match key {
            vk::ESCAPE | vk::LEFT if l > 0 => {
                p.path.pop();
                p.hover.pop();
            }
            vk::ESCAPE => {
                self.close_popup();
                return true;
            }
            vk::LEFT => {}
            vk::DOWN => p.hover[l] = step(cur, 1),
            vk::UP => p.hover[l] = step(cur, -1),
            vk::HOME => p.hover[l] = step(None, 1),
            vk::END => p.hover[l] = step(None, -1),
            vk::RIGHT | vk::RETURN | vk::SPACE => {
                if let Some(i) = cur {
                    if key != vk::RIGHT || !items[i].children.is_empty() {
                        self.choose_popup(l, i);
                        return true;
                    }
                }
            }
            k if (0x30..=0x5A).contains(&k) => {
                // First letter jumps (and runs when it is unique), like Windows menus.
                let ch = (k as u8 as char).to_ascii_lowercase();
                let hits: Vec<usize> = items.iter().enumerate().filter(|(_, n)| Popup::usable(n) && n.text.to_lowercase().starts_with(ch)).map(|(i, _)| i).collect();
                match hits.len() {
                    0 => {}
                    1 => {
                        self.choose_popup(l, hits[0]);
                        return true;
                    }
                    _ => {
                        let next = hits.iter().find(|&&h| Some(h) > cur).or(hits.first()).copied();
                        p.hover[l] = next;
                    }
                }
            }
            _ => {}
        }
        self.invalidate();
        true
    }

    fn popup_bitmap(&mut self, key: Vec<usize>, px: Option<&rivet_win::icons::Pixels>) -> Option<ID2D1Bitmap> {
        let px = px?;
        let p = self.popup.as_ref()?;
        if let Some(b) = p.bitmaps.get(&key) {
            return b.clone();
        }
        let b = self.gfx.upload(px);
        self.popup.as_mut()?.bitmaps.insert(key, b.clone());
        b
    }

    pub fn paint_popup(&mut self) {
        let Some(p) = self.popup.as_ref() else { return };
        let pal = self.pal;
        let t = (p.opened.elapsed().as_secs_f32() * 1000.0 / ANIM_MS).min(1.0);
        let ease = if self.settings.reduce_motion { 1.0 } else { 1.0 - (1.0 - t).powi(3) };
        if ease < 1.0 {
            self.animating = true;
        }
        let levels = p.levels();
        let origin = p.origin;
        let mut rects: Vec<Rect> = Vec::new();
        let mut row_hs: Vec<f32> = Vec::new();
        for l in 0..levels {
            let p = self.popup.as_ref().unwrap();
            let items: Vec<Node> = p.level(l).to_vec();
            let hover = p.hover.get(l).copied().flatten();
            let path_here: Vec<usize> = p.path.iter().take(l).copied().collect();
            let open_child = p.path.get(l).copied();
            // Size to content.
            let mut tw = 0.0f32;
            let mut sw = 0.0f32;
            for n in &items {
                if n.separator {
                    continue;
                }
                let (a, b) = split(&n.text);
                tw = tw.max(self.gfx.measure(a, if n.default { Font::UiBold } else { Font::Ui }));
                if !b.is_empty() {
                    sw = sw.max(self.gfx.measure(b, Font::Small));
                }
            }
            let w = (44.0 + tw + if sw > 0.0 { sw + 34.0 } else { 0.0 } + 36.0).clamp(200.0, 460.0);
            // Rows shrink (down to 24 px) when the menu would not fit the window.
            let seps = items.iter().filter(|n| n.separator).count() as f32;
            let rows_n = (items.len() as f32 - seps).max(1.0);
            let rh = ((self.h - 8.0 - 10.0 - seps * SEP) / rows_n).clamp(24.0, ROW);
            row_hs.push(rh);
            let h: f32 = items.iter().map(|n| if n.separator { SEP } else { rh }).sum::<f32>() + 10.0;
            let (mut x, mut y) = if l == 0 {
                origin
            } else {
                let parent = rects[l - 1];
                let idx = open_child_index(&self.popup.as_ref().unwrap().path, l - 1);
                let py = parent.y + 5.0 + self.popup.as_ref().unwrap().level(l - 1).iter().take(idx).map(|n| if n.separator { SEP } else { row_hs[l - 1] }).sum::<f32>();
                (parent.r() - 4.0, py - 5.0)
            };
            // Keep inside the window: open upward or to the left when there is no room.
            if l == 0 && y + h > self.h - 4.0 && y - h > 4.0 {
                y -= h;
            }
            y = y.min(self.h - h - 4.0).max(4.0);
            if x + w > self.w - 4.0 {
                x = if l == 0 { x - w } else { rects[l - 1].x - w + 4.0 };
            }
            x = x.max(4.0);
            let r = Rect::new(x, y, w, h);
            rects.push(r);
            let shown = Rect::new(r.x, r.y, r.w, (r.h * ease).max(1.0));
            self.gfx.round(Rect::new(r.x + 1.0, r.y + 5.0, r.w, shown.h), 10.0, Rgba(0.0, 0.0, 0.0, 0.30));
            self.gfx.round(shown, 10.0, pal.raised);
            self.gfx.round_stroke(shown, 10.0, pal.border, 1.0);
            self.hit(r, Hit::MenuPanel);
            self.gfx.clip(shown);
            let mut iy = r.y + 5.0;
            for (i, n) in items.iter().enumerate() {
                if n.separator {
                    self.gfx.fill(Rect::new(r.x + 10.0, iy + SEP / 2.0, r.w - 20.0, 1.0), pal.border);
                    iy += SEP;
                    continue;
                }
                let row = Rect::new(r.x + 5.0, iy, r.w - 10.0, rh);
                let lit = hover == Some(i) || open_child == Some(i);
                if lit && n.enabled {
                    self.gfx.round(row, 6.0, pal.hover);
                }
                let ink = if n.enabled { pal.text } else { pal.muted.alpha(0.6) };
                let ic = Rect::new(row.x + 9.0, iy + (rh - 16.0) / 2.0, 16.0, 16.0);
                let mut key = path_here.clone();
                key.push(i);
                if let Some(b) = self.popup_bitmap(key, n.icon.as_ref()) {
                    self.gfx.bitmap(&b, ic, if n.enabled { 1.0 } else { 0.4 });
                } else if (crate::organize::MENU_COLOR + 1..crate::organize::MENU_COLOR + rivet_core::meta::COLORS.len() as u32).contains(&n.id) {
                    let c = crate::theme::hex(rivet_core::meta::COLORS[(n.id - crate::organize::MENU_COLOR) as usize].1);
                    self.gfx.circle(ic.x + 8.0, ic.y + 8.0, if n.checked { 7.0 } else { 5.5 }, c);
                } else if n.checked {
                    self.gfx.glyph(0xE73E, ic, Font::IconSmall, pal.action);
                } else if let Some(gl) = glyph_for(n.id).or_else(|| sub_glyph(&n.text)) {
                    self.gfx.glyph(gl, ic, Font::IconSmall, if n.enabled { pal.muted } else { pal.muted.alpha(0.5) });
                }
                let (a, b) = split(&n.text);
                let bold = n.default || (l == 0 && i == 0 && crate::menus::cmd_from_id(n.id) == Some(rivet_core::commands::Cmd::Open));
                self.gfx.text(a, Rect::new(row.x + 36.0, iy, row.w - 60.0 - sw, rh), if bold { Font::UiBold } else { Font::Ui }, ink, Align::Left);
                if !b.is_empty() {
                    self.gfx.text(b, Rect::new(row.r() - sw - 30.0, iy, sw + 4.0, rh), Font::Small, pal.muted, Align::Right);
                }
                if !n.children.is_empty() {
                    self.gfx.glyph(0xE76C, Rect::new(row.r() - 24.0, iy, 18.0, rh), Font::IconSmall, ink);
                }
                self.hit(row, Hit::MenuItem(l, i));
                iy += rh;
            }
            self.gfx.unclip();
        }
        if let Some(p) = self.popup.as_mut() {
            p.rects = rects;
        }
    }
}

fn open_child_index(path: &[usize], level: usize) -> usize {
    path.get(level).copied().unwrap_or(0)
}

/// Icons for submenus, which have no command of their own.
fn sub_glyph(text: &str) -> Option<u32> {
    Some(match text {
        "Colour label" => 0xE790,
        "View" => 0xE8A9,
        "Sort by" => 0xE8CB,
        "Group by" => 0xF168,
        "Plugins" => 0xEA86,
        "New" => 0xE710,
        _ => return None,
    })
}
