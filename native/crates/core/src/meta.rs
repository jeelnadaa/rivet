//! Labels Rivet keeps for files and folders: a colour, tags and a note. Stored by Rivet itself
//! (meta.json next to the settings), so they work on any drive and never touch the files.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Colour labels, in menu order. Index 0 means "no colour".
pub const COLORS: [(&str, u32); 7] = [("None", 0), ("Red", 0xFF8A80), ("Orange", 0xF5B36B), ("Yellow", 0xEBD66B), ("Green", 0xA8D98A), ("Blue", 0x8EC1F0), ("Purple", 0xC6B9EC)];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Label {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub color: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

impl Label {
    pub fn is_empty(&self) -> bool {
        self.color == 0 && self.tags.is_empty() && self.note.is_empty()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Meta {
    /// Lower-cased full path → label.
    #[serde(default)]
    pub items: BTreeMap<String, Label>,
}

fn key(path: &str) -> String {
    path.trim_end_matches('\\').to_lowercase()
}

/// "work, Urgent ,  work" → ["work", "Urgent"] (trimmed, no duplicates, case kept).
pub fn parse_tags(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in text.split([',', ';']) {
        let t = t.trim().trim_start_matches('#').trim();
        if !t.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(t)) {
            out.push(t.to_string());
        }
    }
    out
}

impl Meta {
    pub fn from_json(text: &str) -> Meta {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    pub fn get(&self, path: &str) -> Option<&Label> {
        self.items.get(&key(path))
    }

    pub fn color(&self, path: &str) -> u8 {
        self.get(path).map(|l| l.color).unwrap_or(0)
    }

    fn edit(&mut self, path: &str, f: impl FnOnce(&mut Label)) {
        let k = key(path);
        let mut l = self.items.remove(&k).unwrap_or_default();
        f(&mut l);
        if !l.is_empty() {
            self.items.insert(k, l);
        }
    }

    pub fn set_color(&mut self, path: &str, color: u8) {
        self.edit(path, |l| l.color = color.min(COLORS.len() as u8 - 1));
    }

    pub fn set_tags(&mut self, path: &str, tags: Vec<String>) {
        self.edit(path, |l| l.tags = tags);
    }

    pub fn set_note(&mut self, path: &str, note: &str) {
        self.edit(path, |l| l.note = note.trim().to_string());
    }

    /// Keep labels with an item (and everything inside a folder) when it is renamed or moved.
    pub fn moved(&mut self, from: &str, to: &str) {
        let (f, t) = (key(from), key(to));
        if f == t {
            return;
        }
        let prefix = format!("{f}\\");
        let moving: Vec<String> = self.items.keys().filter(|k| **k == f || k.starts_with(&prefix)).cloned().collect();
        for k in moving {
            if let Some(l) = self.items.remove(&k) {
                let nk = format!("{t}{}", &k[f.len()..]);
                self.items.insert(nk, l);
            }
        }
    }

    /// Copies get the same labels as their originals.
    pub fn copied(&mut self, from: &str, to: &str) {
        if let Some(l) = self.get(from).cloned() {
            self.items.insert(key(to), l);
        }
    }

    /// Every tag in use, most used first.
    pub fn all_tags(&self) -> Vec<(String, usize)> {
        let mut counts: BTreeMap<String, (String, usize)> = BTreeMap::new();
        for l in self.items.values() {
            for t in &l.tags {
                counts.entry(t.to_lowercase()).or_insert_with(|| (t.clone(), 0)).1 += 1;
            }
        }
        let mut v: Vec<(String, usize)> = counts.into_values().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        v
    }

    /// Paths carrying `tag` (case-insensitive).
    pub fn tagged(&self, tag: &str) -> Vec<String> {
        self.items.iter().filter(|(_, l)| l.tags.iter().any(|t| t.eq_ignore_ascii_case(tag))).map(|(k, _)| k.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_follow_moves_and_round_trip() {
        let mut m = Meta::default();
        m.set_color("C:\\A\\b.txt", 2);
        m.set_tags("C:\\A", parse_tags("work, #Urgent, work"));
        m.set_note("C:\\A\\b.txt", "  call back ");
        assert_eq!(m.get("c:\\a").unwrap().tags, vec!["work", "Urgent"]);
        m.moved("C:\\A", "D:\\Z");
        assert_eq!(m.color("D:\\Z\\B.TXT"), 2);
        assert_eq!(m.get("d:\\z\\b.txt").unwrap().note, "call back");
        assert!(m.get("c:\\a\\b.txt").is_none());
        m.set_color("D:\\Z\\b.txt", 0);
        m.set_note("D:\\Z\\b.txt", "");
        assert!(m.get("d:\\z\\b.txt").is_none(), "empty labels are dropped");
        let back = Meta::from_json(&m.to_json());
        assert_eq!(back.tagged("URGENT"), vec!["d:\\z".to_string()]);
        assert_eq!(back.all_tags()[0].1, 1);
    }
}
