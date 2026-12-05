//! Explorer's selection model (SPEC EXP-10): a selected set, a focused item and an anchor that are
//! independent of each other. All indices refer to the view's current visible order.

#[derive(Clone, Debug, Default)]
pub struct Selection {
    selected: Vec<bool>,
    count: usize,
    pub focus: Option<usize>,
    pub anchor: Option<usize>,
}

impl Selection {
    pub fn new(len: usize) -> Self {
        Selection { selected: vec![false; len], count: 0, focus: None, anchor: None }
    }

    pub fn len(&self) -> usize {
        self.selected.len()
    }

    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn is_selected(&self, i: usize) -> bool {
        self.selected.get(i).copied().unwrap_or(false)
    }

    pub fn indices(&self) -> Vec<usize> {
        self.selected.iter().enumerate().filter(|(_, s)| **s).map(|(i, _)| i).collect()
    }

    pub fn set(&mut self, i: usize, on: bool) {
        if let Some(s) = self.selected.get_mut(i) {
            if *s != on {
                *s = on;
                if on {
                    self.count += 1;
                } else {
                    self.count -= 1;
                }
            }
        }
    }

    pub fn clear(&mut self) {
        self.selected.iter_mut().for_each(|s| *s = false);
        self.count = 0;
    }

    pub fn select_all(&mut self) {
        self.selected.iter_mut().for_each(|s| *s = true);
        self.count = self.selected.len();
    }

    pub fn invert(&mut self) {
        self.selected.iter_mut().for_each(|s| *s = !*s);
        self.count = self.selected.len() - self.count;
    }

    fn range(&mut self, a: usize, b: usize, on: bool) {
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        for i in lo..=hi.min(self.len().saturating_sub(1)) {
            self.set(i, on);
        }
    }

    /// Mouse click on an item.
    pub fn click(&mut self, i: usize, ctrl: bool, shift: bool) {
        if i >= self.len() {
            return;
        }
        match (ctrl, shift) {
            (false, false) => {
                self.clear();
                self.set(i, true);
                self.anchor = Some(i);
            }
            (true, false) => {
                let on = !self.is_selected(i);
                self.set(i, on);
                self.anchor = Some(i);
            }
            (false, true) => {
                let a = self.anchor.unwrap_or(i);
                self.clear();
                self.range(a, i, true);
            }
            (true, true) => {
                // Ctrl+Shift adds the anchor range to the existing selection.
                let a = self.anchor.unwrap_or(i);
                self.range(a, i, true);
            }
        }
        self.focus = Some(i);
    }

    /// Right-click: an unselected item becomes the only selection; a selected one keeps the set.
    pub fn context_click(&mut self, i: usize) {
        if !self.is_selected(i) {
            self.click(i, false, false);
        } else {
            self.focus = Some(i);
        }
    }

    /// Keyboard movement to `i` (arrows, Home, End, Page keys).
    /// Plain: select only `i`. Shift: anchor range. Ctrl: move focus only. Ctrl+Shift: add range.
    pub fn key_move(&mut self, i: usize, ctrl: bool, shift: bool) {
        if self.is_empty() {
            return;
        }
        let i = i.min(self.len() - 1);
        match (ctrl, shift) {
            (true, false) => {}
            (false, false) => {
                self.clear();
                self.set(i, true);
                self.anchor = Some(i);
            }
            (false, true) => {
                let a = self.anchor.or(self.focus).unwrap_or(i);
                self.anchor = Some(a);
                self.clear();
                self.range(a, i, true);
            }
            (true, true) => {
                let a = self.anchor.or(self.focus).unwrap_or(i);
                self.anchor = Some(a);
                self.range(a, i, true);
            }
        }
        self.focus = Some(i);
    }

    /// Ctrl+Space toggles the focused item; Space alone selects it.
    pub fn space(&mut self, ctrl: bool) {
        if let Some(f) = self.focus {
            if ctrl {
                let on = !self.is_selected(f);
                self.set(f, on);
            } else {
                self.set(f, true);
            }
            self.anchor = Some(f);
        }
    }

    /// Marquee (rubber band) result. With Ctrl the band toggles relative to `base`.
    pub fn marquee(&mut self, hits: &[usize], base: Option<&[bool]>) {
        match base {
            Some(b) => {
                for (i, on) in b.iter().enumerate() {
                    self.set(i, *on);
                }
                for &i in hits {
                    let on = !b.get(i).copied().unwrap_or(false);
                    self.set(i, on);
                }
            }
            None => {
                self.clear();
                for &i in hits {
                    self.set(i, true);
                }
            }
        }
        if let Some(&last) = hits.last() {
            self.focus = Some(last);
            if self.anchor.is_none() {
                self.anchor = hits.first().copied();
            }
        }
    }

    pub fn snapshot(&self) -> Vec<bool> {
        self.selected.clone()
    }

    /// Rebuild the selection for a new item order or a refreshed listing, matching items by key
    /// (normally the full path, compared case-insensitively by the caller's key function).
    pub fn remap<K: Eq + std::hash::Hash + Clone>(&self, old_keys: &[K], new_keys: &[K]) -> Selection {
        use std::collections::HashMap;
        let pos: HashMap<&K, usize> = new_keys.iter().enumerate().map(|(i, k)| (k, i)).collect();
        let mut s = Selection::new(new_keys.len());
        for i in self.indices() {
            if let Some(&j) = old_keys.get(i).and_then(|k| pos.get(k)) {
                s.set(j, true);
            }
        }
        let map = |o: Option<usize>| o.and_then(|i| old_keys.get(i)).and_then(|k| pos.get(k).copied());
        s.focus = map(self.focus).or_else(|| {
            // Focused item disappeared: keep the focus at the same position, as Explorer does.
            self.focus.filter(|_| !new_keys.is_empty()).map(|f| f.min(new_keys.len() - 1))
        });
        s.anchor = map(self.anchor);
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_modes() {
        let mut s = Selection::new(10);
        s.click(2, false, false);
        s.click(5, false, true);
        assert_eq!(s.indices(), [2, 3, 4, 5]);
        s.click(8, true, false);
        assert_eq!(s.count(), 5);
        s.click(9, true, true); // anchor is 8 now
        assert_eq!(s.indices(), [2, 3, 4, 5, 8, 9]);
        s.click(3, true, false);
        assert!(!s.is_selected(3));
    }

    #[test]
    fn keyboard_focus_independent() {
        let mut s = Selection::new(5);
        s.key_move(0, false, false);
        s.key_move(1, true, false);
        s.key_move(2, true, false);
        assert_eq!(s.indices(), [0]);
        s.space(true);
        assert_eq!(s.indices(), [0, 2]);
        s.key_move(4, true, true);
        assert_eq!(s.indices(), [0, 2, 3, 4]);
        s.invert();
        assert_eq!(s.indices(), [1]);
    }

    #[test]
    fn remap_by_key() {
        let mut s = Selection::new(3);
        s.click(1, false, false);
        let r = s.remap(&["a", "b", "c"], &["c", "b", "a", "d"]);
        assert_eq!(r.indices(), [1]);
        assert_eq!(r.focus, Some(1));
        let gone = s.remap(&["a", "b", "c"], &["a", "c"]);
        assert_eq!(gone.count(), 0);
        assert_eq!(gone.focus, Some(1));
    }
}
