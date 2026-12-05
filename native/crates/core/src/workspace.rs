//! Tabs and panes. Each tab owns its own history; a tab can show one or two panes side by side.

use crate::nav::History;

pub type TabId = u64;

#[derive(Clone, Debug)]
pub struct Pane {
    pub history: History,
}

impl Pane {
    pub fn new(path: &str) -> Self {
        Pane { history: History::new(path) }
    }
    pub fn path(&self) -> &str {
        self.history.current()
    }
}

#[derive(Clone, Debug)]
pub struct Tab {
    pub id: TabId,
    pub panes: Vec<Pane>,
    pub active_pane: usize,
    pub pinned: bool,
}

impl Tab {
    pub fn pane(&self) -> &Pane {
        &self.panes[self.active_pane]
    }
    pub fn pane_mut(&mut self) -> &mut Pane {
        &mut self.panes[self.active_pane]
    }
    pub fn path(&self) -> &str {
        self.pane().path()
    }
    pub fn is_split(&self) -> bool {
        self.panes.len() > 1
    }
}

#[derive(Debug, Default)]
pub struct Workspace {
    pub tabs: Vec<Tab>,
    pub active: usize,
    closed: Vec<(usize, Tab)>,
    next_id: TabId,
}

impl Workspace {
    pub fn new(start: &str) -> Self {
        let mut w = Workspace::default();
        w.open(start, true);
        w
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    /// Open a tab after the active one (Explorer opens new tabs next to the current tab).
    pub fn open(&mut self, path: &str, activate: bool) -> TabId {
        self.next_id += 1;
        let tab = Tab { id: self.next_id, panes: vec![Pane::new(path)], active_pane: 0, pinned: false };
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        self.tabs.insert(at, tab);
        if activate || self.tabs.len() == 1 {
            self.active = at;
        }
        self.next_id
    }

    pub fn duplicate(&mut self) {
        let mut t = self.tab().clone();
        self.next_id += 1;
        t.id = self.next_id;
        t.pinned = false;
        self.tabs.insert(self.active + 1, t);
        self.active += 1;
    }

    /// Close a tab. Returns false when it was the last tab (the caller closes the window).
    pub fn close(&mut self, i: usize) -> bool {
        if self.tabs.len() <= 1 {
            return false;
        }
        let t = self.tabs.remove(i);
        self.closed.push((i, t));
        if self.closed.len() > 20 {
            self.closed.remove(0);
        }
        if self.active > i || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        true
    }

    pub fn reopen(&mut self) -> bool {
        match self.closed.pop() {
            Some((i, t)) => {
                let at = i.min(self.tabs.len());
                self.tabs.insert(at, t);
                self.active = at;
                true
            }
            None => false,
        }
    }

    pub fn can_reopen(&self) -> bool {
        !self.closed.is_empty()
    }

    pub fn next(&mut self, forward: bool) {
        let n = self.tabs.len();
        self.active = if forward { (self.active + 1) % n } else { (self.active + n - 1) % n };
    }

    /// Ctrl+1..8 picks that tab, Ctrl+9 the last.
    pub fn select_number(&mut self, n: usize) {
        if n == 9 {
            self.active = self.tabs.len() - 1;
        } else if n >= 1 && n <= self.tabs.len() {
            self.active = n - 1;
        }
    }

    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return;
        }
        let t = self.tabs.remove(from);
        self.tabs.insert(to, t);
        if self.active == from {
            self.active = to;
        } else if from < self.active && to >= self.active {
            self.active -= 1;
        } else if from > self.active && to <= self.active {
            self.active += 1;
        }
    }

    pub fn toggle_split(&mut self) {
        let t = self.tab_mut();
        if t.is_split() {
            t.panes.truncate(1);
            t.active_pane = 0;
        } else {
            let p = t.path().to_string();
            t.panes.push(Pane::new(&p));
            t.active_pane = 1;
        }
    }

    pub fn paths(&self) -> Vec<String> {
        self.tabs.iter().map(|t| t.path().to_string()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_lifecycle() {
        let mut w = Workspace::new("A");
        w.open("B", true);
        w.open("C", false);
        assert_eq!(w.paths(), ["A", "B", "C"]);
        assert_eq!(w.active, 1);
        assert!(w.close(1));
        assert_eq!(w.tab().path(), "C"); // the tab to the right takes over
        assert!(w.reopen());
        assert_eq!(w.tab().path(), "B");
        w.move_tab(1, 2);
        assert_eq!(w.paths(), ["A", "C", "B"]);
        assert_eq!(w.active, 2);
        w.select_number(9);
        assert_eq!(w.active, 2);
        assert!(w.close(0) && w.close(0));
        assert!(!w.close(0));
    }
}
