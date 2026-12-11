//! One folder view: items, visible order, grouping, selection, scrolling and layout.

use crate::gfx::Rect;
use rivet_core::select::Selection;
use rivet_core::settings::{FolderView, ViewMode};
use rivet_core::sort::{natural_cmp, Column, GroupBy};
use rivet_core::Item;
use std::collections::HashSet;

/// FNV-1a over the case-folded path, without allocating.
fn path_hash(p: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for c in p.chars() {
        let c = if c.is_ascii() { c.to_ascii_lowercase() } else { c.to_lowercase().next().unwrap_or(c) };
        h ^= c as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub struct GroupHeader {
    pub rect: Rect,
    pub label: String,
    pub count: usize,
    pub collapsed: bool,
}

pub struct SearchRun {
    pub query: String,
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub running: bool,
    pub folders: u64,
    pub current: String,
}

pub struct View {
    pub path: String,
    pub items: Vec<Item>,
    /// Visible items in display order (indices into `items`).
    pub order: Vec<usize>,
    pub sel: Selection,
    pub fv: FolderView,
    pub scroll: f32,
    pub scroll_x: f32,
    pub loading: bool,
    pub error: Option<String>,
    pub token: u64,
    pub watcher: Option<rivet_win::watch::Watcher>,
    pub search: Option<SearchRun>,
    /// Quick filter typed in the filter field (name contains, case-insensitive).
    pub filter: String,
    pub collapsed: HashSet<String>,
    pub positions: Vec<Rect>,
    pub headers: Vec<GroupHeader>,
    pub content_w: f32,
    pub content_h: f32,
    pub horizontal: bool,
    pub layout_w: f32,
    pub layout_h: f32,
    pub dirty: bool,
    pub type_buf: String,
    pub type_at: std::time::Instant,
    /// Item to select once the listing arrives (reveal / after rename / new folder).
    pub pending_select: Option<String>,
    pub pending_rename: bool,
    pub virtual_page: bool,
    /// Lower-cased paths in display order as of the last rebuild (selection identity).
    /// Path hashes in display order (case-folded), to keep the selection across a re-sort.
    order_keys: Vec<u64>,
}

pub const PAD: f32 = 10.0;
pub const GROUP_H: f32 = 36.0;
pub const HEADER_H: f32 = 32.0;

impl View {
    pub fn new(path: &str, fv: FolderView) -> View {
        View {
            path: path.to_string(),
            items: Vec::new(),
            order: Vec::new(),
            sel: Selection::new(0),
            fv,
            scroll: 0.0,
            scroll_x: 0.0,
            loading: true,
            error: None,
            token: 0,
            watcher: None,
            search: None,
            filter: String::new(),
            collapsed: HashSet::new(),
            positions: Vec::new(),
            headers: Vec::new(),
            content_w: 0.0,
            content_h: 0.0,
            horizontal: false,
            layout_w: 0.0,
            layout_h: 0.0,
            dirty: true,
            type_buf: String::new(),
            type_at: std::time::Instant::now(),
            pending_select: None,
            pending_rename: false,
            virtual_page: false,
            order_keys: Vec::new(),
        }
    }

    pub fn item_at(&self, pos: usize) -> Option<&Item> {
        self.order.get(pos).and_then(|i| self.items.get(*i))
    }

    pub fn focused(&self) -> Option<&Item> {
        self.sel.focus.and_then(|p| self.item_at(p))
    }

    pub fn selected_items(&self) -> Vec<&Item> {
        self.sel.indices().into_iter().filter_map(|p| self.item_at(p)).collect()
    }

    pub fn selected_paths(&self) -> Vec<String> {
        self.selected_items().iter().map(|i| i.path.clone()).collect()
    }

    pub fn pos_of(&self, path: &str) -> Option<usize> {
        self.order.iter().position(|&i| self.items[i].path.eq_ignore_ascii_case(path))
    }

    fn keys(&self) -> Vec<u64> {
        self.order.iter().map(|&i| path_hash(&self.items[i].path)).collect()
    }

    /// Re-sort / re-filter, keeping selection and focus by identity.
    pub fn rebuild(&mut self, type_name: &dyn Fn(&Item) -> String, group_label: &dyn Fn(&Item) -> String) {
        // The items may already have been replaced, so use the keys saved by the last rebuild.
        let old_keys = std::mem::take(&mut self.order_keys);
        let filt = self.filter.to_lowercase();
        // Sort a copy of the items' indices.
        let mut idx: Vec<usize> = (0..self.items.len()).filter(|&i| filt.is_empty() || self.items[i].name.to_lowercase().contains(&filt)).collect();
        if !self.virtual_page {
            rivet_core::sort::sort_indices(&self.items, &mut idx, self.fv.sort, type_name);
        }
        // Grouping keeps the sort inside each group; groups are ordered by label.
        if self.fv.group != GroupBy::None || self.virtual_page {
            let mut labelled: Vec<(String, usize)> = idx.iter().map(|&i| (group_label(&self.items[i]), i)).collect();
            if !self.virtual_page {
                labelled.sort_by(|a, b| natural_cmp(&a.0, &b.0));
            } else {
                // Virtual pages keep their section order (stable by first appearance).
                let mut order: Vec<String> = Vec::new();
                for (l, _) in &labelled {
                    if !order.contains(l) {
                        order.push(l.clone());
                    }
                }
                labelled.sort_by_key(|(l, _)| order.iter().position(|o| o == l).unwrap_or(0));
            }
            idx = labelled.into_iter().map(|(_, i)| i).collect();
        }
        self.order = idx;
        let new_keys = self.keys();
        self.sel = self.sel.remap(&old_keys, &new_keys);
        self.order_keys = new_keys;
        self.dirty = true;
    }

    /// Compute item rectangles (content coordinates) for the given viewport size.
    pub fn relayout(&mut self, w: f32, h: f32, density: i8, group_label: &dyn Fn(&Item) -> String) {
        self.layout_w = w;
        self.layout_h = h;
        self.dirty = false;
        self.positions.clear();
        self.headers.clear();
        let mode = self.fv.mode;
        let grouped = self.fv.group != GroupBy::None || self.virtual_page;
        self.horizontal = mode == ViewMode::List && !grouped;
        let (cw, ch) = cell_size(mode, density, w, self.details_width());
        let n = self.order.len();
        self.positions.reserve(n);
        if self.horizontal {
            let rows = (((h - 2.0 * PAD) / ch).floor() as usize).max(1);
            for p in 0..n {
                let (c, r) = (p / rows, p % rows);
                self.positions.push(Rect::new(PAD + c as f32 * cw, PAD + r as f32 * ch, cw, ch));
            }
            self.content_w = PAD * 2.0 + n.div_ceil(rows) as f32 * cw;
            self.content_h = h;
            return;
        }
        let top = if mode == ViewMode::Details { HEADER_H } else { 0.0 };
        let full_row = matches!(mode, ViewMode::Details | ViewMode::Content);
        let cols = if full_row { 1 } else { (((w - 2.0 * PAD) / cw).floor() as usize).max(1) };
        let row_w = if full_row { cw.max(w - 2.0 * PAD) } else { cw };
        let mut y = top + PAD / 2.0;
        let mut p = 0;
        while p < n {
            let mut end = n;
            if grouped {
                let label = group_label(&self.items[self.order[p]]);
                end = p + 1;
                while end < n && group_label(&self.items[self.order[end]]) == label {
                    end += 1;
                }
                let collapsed = self.collapsed.contains(&label);
                self.headers.push(GroupHeader { rect: Rect::new(PAD, y, (w - 2.0 * PAD).max(cw), GROUP_H), label, count: end - p, collapsed });
                y += GROUP_H;
                if collapsed {
                    for _ in p..end {
                        self.positions.push(Rect::new(PAD, y, 0.0, 0.0));
                    }
                    p = end;
                    continue;
                }
            }
            let mut col = 0;
            for _ in p..end {
                self.positions.push(Rect::new(PAD + col as f32 * cw, y, row_w, ch));
                col += 1;
                if col == cols {
                    col = 0;
                    y += ch;
                }
            }
            if col != 0 {
                y += ch;
            }
            if grouped {
                y += 6.0;
            }
            p = end;
        }
        self.content_h = y + PAD;
        self.content_w = if mode == ViewMode::Details { self.details_width() + 2.0 * PAD } else { w };
    }

    pub fn details_width(&self) -> f32 {
        self.visible_columns().iter().map(|c| c.1).sum()
    }

    /// Visible columns with their drawn widths. When they would not fit the pane, the Name
    /// column gives up space first (down to 160) so the other columns stay in view.
    pub fn visible_columns(&self) -> Vec<(Column, f32)> {
        let mut v: Vec<(Column, f32)> = self.fv.columns.iter().filter(|c| c.visible).map(|c| (c.column, c.width)).collect();
        let recycled = self.items.first().map(|i| i.origin.is_some()).unwrap_or(false);
        if (self.search.is_some() || recycled) && !v.iter().any(|c| c.0 == Column::Path) {
            v.insert(1, (Column::Path, 260.0));
        }
        let total: f32 = v.iter().map(|c| c.1).sum();
        let room = self.layout_w - 2.0 * PAD - 4.0;
        if self.layout_w > 0.0 && total > room {
            if let Some(n) = v.iter_mut().find(|c| c.0 == Column::Name) {
                n.1 = (n.1 - (total - room)).max(160.0f32.min(n.1));
            }
        }
        v
    }

    /// The width a column is drawn at (for starting a resize from what the user sees).
    pub fn drawn_width(&self, col: Column) -> Option<f32> {
        self.visible_columns().into_iter().find(|c| c.0 == col).map(|c| c.1)
    }

    /// Positions whose rect intersects the viewport (content coordinates).
    pub fn visible_range(&self, vp: Rect) -> std::ops::Range<usize> {
        let n = self.positions.len();
        if n == 0 {
            return 0..0;
        }
        if self.horizontal {
            let start = self.positions.partition_point(|r| r.r() < vp.x);
            let end = self.positions.partition_point(|r| r.x <= vp.r());
            return start..end.max(start);
        }
        let start = self.positions.partition_point(|r| r.b() < vp.y);
        let end = self.positions.partition_point(|r| r.y <= vp.b());
        start..end.max(start)
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let vp = Rect::new(x - 1.0, y - 1.0, 2.0, 2.0);
        self.visible_range(vp).find(|&p| {
            let r = self.positions[p];
            r.h > 0.0 && r.contains(x, y)
        })
    }

    pub fn group_at(&self, x: f32, y: f32) -> Option<usize> {
        self.headers.iter().position(|h| h.rect.contains(x, y))
    }

    /// Spatial keyboard navigation for grid modes: nearest item in a direction.
    pub fn neighbor(&self, from: usize, dx: i32, dy: i32) -> Option<usize> {
        let a = *self.positions.get(from)?;
        let (ax, ay) = (a.x + a.w / 2.0, a.y + a.h / 2.0);
        let mut best: Option<(f32, usize)> = None;
        for (p, r) in self.positions.iter().enumerate() {
            if p == from || r.h <= 0.0 {
                continue;
            }
            let (bx, by) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
            let (ddx, ddy) = (bx - ax, by - ay);
            let ok = match (dx, dy) {
                (1, 0) => ddx > 1.0 && ddy.abs() < a.h / 2.0,
                (-1, 0) => ddx < -1.0 && ddy.abs() < a.h / 2.0,
                (0, 1) => ddy > 1.0,
                (0, -1) => ddy < -1.0,
                _ => false,
            };
            if !ok {
                continue;
            }
            let d = if dx != 0 { ddx.abs() } else { ddy.abs() * 4.0 + ddx.abs() };
            if best.map(|b| d < b.0).unwrap_or(true) {
                best = Some((d, p));
            }
        }
        if best.is_none() && dx != 0 {
            // Wrap to the next / previous item in reading order.
            let n = self.positions.len();
            return if dx > 0 { (from + 1 < n).then_some(from + 1) } else { from.checked_sub(1) };
        }
        best.map(|b| b.1)
    }

    pub fn ensure_visible(&mut self, pos: usize, vp_w: f32, vp_h: f32) {
        let Some(r) = self.positions.get(pos).copied() else { return };
        if self.horizontal {
            if r.x < self.scroll_x {
                self.scroll_x = r.x - PAD;
            } else if r.r() > self.scroll_x + vp_w {
                self.scroll_x = r.r() - vp_w + PAD;
            }
            self.scroll_x = self.scroll_x.max(0.0);
            return;
        }
        let top = if self.fv.mode == ViewMode::Details { HEADER_H } else { 0.0 };
        if r.y - top < self.scroll {
            self.scroll = (r.y - top - 4.0).max(0.0);
        } else if r.b() > self.scroll + vp_h {
            self.scroll = r.b() - vp_h + 4.0;
        }
    }

    pub fn clamp_scroll(&mut self, vp_w: f32, vp_h: f32) {
        self.scroll = self.scroll.min((self.content_h - vp_h).max(0.0)).max(0.0);
        self.scroll_x = self.scroll_x.min((self.content_w - vp_w).max(0.0)).max(0.0);
    }

    /// Type-to-select: jump to the next item whose name starts with the typed prefix.
    pub fn type_select(&mut self, ch: char) -> Option<usize> {
        if self.type_at.elapsed().as_millis() > 900 {
            self.type_buf.clear();
        }
        self.type_at = std::time::Instant::now();
        self.type_buf.extend(ch.to_lowercase());
        let buf = self.type_buf.clone();
        let n = self.order.len();
        if n == 0 {
            return None;
        }
        // Repeating the same letter cycles through matches, like Explorer.
        let same = buf.chars().all(|c| Some(c) == buf.chars().next());
        let prefix = if same && buf.chars().count() > 1 { buf.chars().next().unwrap().to_string() } else { buf };
        let start = self.sel.focus.map(|f| if same { f + 1 } else { f }).unwrap_or(0);
        (0..n).map(|k| (start + k) % n).find(|&p| self.item_at(p).map(|i| i.name.to_lowercase().starts_with(&prefix)).unwrap_or(false))
    }
}

/// Cell size for a view mode. `density` is -1 compact, 0 standard, 1 touch (44 px rows, the
/// minimum comfortable touch target).
pub fn cell_size(mode: ViewMode, density: i8, w: f32, details_w: f32) -> (f32, f32) {
    let row = |c: f32, n: f32, t: f32| match density {
        d if d < 0 => c,
        0 => n,
        _ => t,
    };
    match mode {
        ViewMode::Details => (details_w, row(26.0, 32.0, 44.0)),
        ViewMode::List => (260.0, row(24.0, 28.0, 40.0)),
        ViewMode::SmallIcons => (230.0, row(24.0, 28.0, 40.0)),
        ViewMode::Content => ((w - 2.0 * PAD).max(300.0), 68.0),
        ViewMode::Tiles => (300.0, 76.0),
        ViewMode::MediumIcons => (108.0, 124.0),
        ViewMode::LargeIcons => (146.0, 168.0),
        ViewMode::ExtraLargeIcons => (284.0, 316.0),
    }
}
