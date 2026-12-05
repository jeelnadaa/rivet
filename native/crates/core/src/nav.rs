//! Per-tab navigation history (Back, Forward, Up, the history drop-down).

use serde::{Deserialize, Serialize};

const MAX: usize = 100;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct History {
    entries: Vec<String>,
    index: usize,
}

impl History {
    pub fn new(start: impl Into<String>) -> Self {
        History { entries: vec![start.into()], index: 0 }
    }

    pub fn current(&self) -> &str {
        self.entries.get(self.index).map(String::as_str).unwrap_or("")
    }

    /// Navigate to a new location: drops the forward stack, ignores a repeat of the current location.
    pub fn push(&mut self, path: impl Into<String>) {
        let path = path.into();
        if self.entries.is_empty() {
            self.entries.push(path);
            self.index = 0;
            return;
        }
        if self.current().eq_ignore_ascii_case(&path) {
            return;
        }
        self.entries.truncate(self.index + 1);
        self.entries.push(path);
        if self.entries.len() > MAX {
            self.entries.remove(0);
        }
        self.index = self.entries.len() - 1;
    }

    /// Replace the current entry (used when a location is renamed or resolves to another path).
    pub fn replace_current(&mut self, path: impl Into<String>) {
        if let Some(e) = self.entries.get_mut(self.index) {
            *e = path.into();
        }
    }

    pub fn can_back(&self) -> bool {
        self.index > 0
    }

    pub fn can_forward(&self) -> bool {
        self.index + 1 < self.entries.len()
    }

    pub fn back(&mut self) -> Option<&str> {
        if self.can_back() {
            self.index -= 1;
            Some(self.current())
        } else {
            None
        }
    }

    pub fn forward(&mut self) -> Option<&str> {
        if self.can_forward() {
            self.index += 1;
            Some(self.current())
        } else {
            None
        }
    }

    /// Jump to an entry from the recent-locations menu.
    pub fn jump(&mut self, i: usize) -> Option<&str> {
        if i < self.entries.len() {
            self.index = i;
            Some(self.current())
        } else {
            None
        }
    }

    /// Entries newest first with their indices, as in the recent-locations drop-down.
    pub fn recent(&self) -> Vec<(usize, &str)> {
        self.entries.iter().enumerate().rev().map(|(i, s)| (i, s.as_str())).take(10).collect()
    }

    pub fn index(&self) -> usize {
        self.index
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_forward() {
        let mut h = History::new("C:\\");
        h.push("C:\\a");
        h.push("C:\\a\\b");
        assert_eq!(h.back(), Some("C:\\a"));
        assert_eq!(h.back(), Some("C:\\"));
        assert_eq!(h.back(), None);
        assert_eq!(h.forward(), Some("C:\\a"));
        h.push("D:\\");
        assert!(!h.can_forward());
        h.push("d:\\");
        assert_eq!(h.recent().len(), 3);
    }
}
