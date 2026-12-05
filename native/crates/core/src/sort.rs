//! Sorting and grouping that match File Explorer: natural ("logical") name order, folders first.

use crate::item::{category, Category, Item, ItemKind};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Column {
    Name,
    Modified,
    Type,
    Size,
    Created,
    Accessed,
    Attributes,
    Path,
}

impl Column {
    pub const ALL: [Column; 8] = [Column::Name, Column::Modified, Column::Type, Column::Size, Column::Created, Column::Accessed, Column::Attributes, Column::Path];
    pub fn label(self) -> &'static str {
        match self {
            Column::Name => "Name",
            Column::Modified => "Date modified",
            Column::Type => "Type",
            Column::Size => "Size",
            Column::Created => "Date created",
            Column::Accessed => "Date accessed",
            Column::Attributes => "Attributes",
            Column::Path => "Folder",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortKey {
    pub column: Column,
    pub ascending: bool,
}

impl Default for SortKey {
    fn default() -> Self {
        SortKey { column: Column::Name, ascending: true }
    }
}

/// StrCmpLogicalW-like comparison: digit runs compare numerically, the rest case-insensitively.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ai.peek().copied().filter(|c| c.is_ascii_digit()) {
                    na.push(c);
                    ai.next();
                }
                let mut nb = String::new();
                while let Some(c) = bi.peek().copied().filter(|c| c.is_ascii_digit()) {
                    nb.push(c);
                    bi.next();
                }
                let ta = na.trim_start_matches('0');
                let tb = nb.trim_start_matches('0');
                let o = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb)).then_with(|| na.len().cmp(&nb.len()));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                let (lx, ly) = (fold(x), fold(y));
                if lx != ly {
                    return lx.cmp(&ly);
                }
                ai.next();
                bi.next();
            }
        }
    }
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn kind_rank(i: &Item) -> u8 {
    match i.kind {
        ItemKind::Drive | ItemKind::Virtual => 0,
        ItemKind::Folder => 1,
        _ => 2,
    }
}

/// Explorer ordering of two items for a sort key. Folders stay ahead of files in ascending order
/// and behind them in descending order.
pub fn compare(a: &Item, b: &Item, key: SortKey, type_name: &dyn Fn(&Item) -> String) -> Ordering {
    let rank = kind_rank(a).cmp(&kind_rank(b));
    let by = match key.column {
        Column::Name => natural_cmp(&a.name, &b.name),
        Column::Modified => a.modified.cmp(&b.modified),
        Column::Created => a.created.cmp(&b.created),
        Column::Accessed => a.accessed.cmp(&b.accessed),
        Column::Size => a.size.unwrap_or(0).cmp(&b.size.unwrap_or(0)),
        Column::Type => match (&a.type_name, &b.type_name) {
            (Some(x), Some(y)) => natural_cmp(x, y),
            _ => natural_cmp(&type_name(a), &type_name(b)),
        },
        Column::Attributes => a.attributes.cmp(&b.attributes),
        Column::Path => natural_cmp(&a.path, &b.path),
    }
    .then_with(|| natural_cmp(&a.name, &b.name));
    let o = rank.then(by);
    if key.ascending {
        o
    } else {
        o.reverse()
    }
}

/// Sort in place (see `compare`).
pub fn sort_items(items: &mut [Item], key: SortKey, type_name: impl Fn(&Item) -> String) {
    items.sort_by(|a, b| compare(a, b, key, &type_name));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroupBy {
    None,
    Name,
    Type,
    Modified,
    Size,
}

/// Group label for an item, as Explorer groups them.
pub fn group_label(i: &Item, by: GroupBy, now_filetime: u64, type_name: &dyn Fn(&Item) -> String) -> String {
    match by {
        GroupBy::None => String::new(),
        GroupBy::Name => {
            let c = i.name.chars().next().map(|c| c.to_ascii_uppercase()).unwrap_or('#');
            match c {
                'A'..='H' => "A - H".into(),
                'I'..='P' => "I - P".into(),
                'Q'..='Z' => "Q - Z".into(),
                '0'..='9' => "0 - 9".into(),
                _ => "Other".into(),
            }
        }
        GroupBy::Type => {
            if i.is_container() {
                "File folder".into()
            } else {
                type_name(i)
            }
        }
        GroupBy::Size => match (i.is_container(), i.size.unwrap_or(0)) {
            (true, _) => "Folders".into(),
            (_, 0) => "Empty (0 KB)".into(),
            (_, s) if s < 16 * 1024 => "Tiny (0 - 16 KB)".into(),
            (_, s) if s < 1024 * 1024 => "Small (16 KB - 1 MB)".into(),
            (_, s) if s < 128 * 1024 * 1024 => "Medium (1 - 128 MB)".into(),
            (_, s) if s < 1024 * 1024 * 1024 => "Large (128 MB - 1 GB)".into(),
            (_, s) if s < 4 * 1024 * 1024 * 1024 => "Huge (1 - 4 GB)".into(),
            _ => "Gigantic (> 4 GB)".into(),
        },
        GroupBy::Modified => {
            const DAY: u64 = 864_000_000_000;
            if i.modified == 0 {
                return "Unknown".into();
            }
            let age = now_filetime.saturating_sub(i.modified);
            let today_start = now_filetime - now_filetime % DAY;
            if i.modified >= today_start {
                "Today".into()
            } else if i.modified >= today_start - DAY {
                "Yesterday".into()
            } else if age < 7 * DAY {
                "Earlier this week".into()
            } else if age < 31 * DAY {
                "Earlier this month".into()
            } else if age < 365 * DAY {
                "Earlier this year".into()
            } else {
                "A long time ago".into()
            }
        }
    }
}

pub fn matches_filter(i: &Item, filter: Category) -> bool {
    filter == Category::Other || category(i) == filter
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut v = vec!["file10.txt", "File2.txt", "file1.txt", "file02.txt", "a"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["a", "file1.txt", "File2.txt", "file02.txt", "file10.txt"]);
    }

    #[test]
    fn folders_first_both_directions() {
        let mut v = vec![Item::new("b", "b", ItemKind::File), Item::new("z", "z", ItemKind::Folder), Item::new("a", "a", ItemKind::File)];
        sort_items(&mut v, SortKey { column: Column::Name, ascending: true }, |_| String::new());
        assert_eq!(v.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["z", "a", "b"]);
        sort_items(&mut v, SortKey { column: Column::Name, ascending: false }, |_| String::new());
        assert_eq!(v.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["b", "a", "z"]);
    }
}
