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

/// Append a key for `s` that orders, compared as a slice, exactly like `natural_cmp`.
/// Building keys once and comparing slices sorts 100,000 names many times faster than
/// calling `natural_cmp` for every comparison.
///
/// A digit run becomes `'0'`, the length without leading zeros, the digits, then the full
/// length. `'0'` against any other character orders like the first digit would, because no
/// other character falls between '0' and '9'.
pub fn natural_key(s: &str, out: &mut Vec<u32>) {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_digit() {
            let start = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            let run = &b[start..i];
            let trimmed = &run[run.iter().position(|&d| d != b'0').unwrap_or(run.len())..];
            out.push('0' as u32);
            out.push(trimmed.len() as u32);
            out.extend(trimmed.iter().map(|&d| d as u32));
            out.push(run.len() as u32);
        } else if c < 0x80 {
            out.push(c.to_ascii_lowercase() as u32);
            i += 1;
        } else {
            let ch = s[i..].chars().next().unwrap();
            out.push(fold(ch) as u32);
            i += ch.len_utf8();
        }
    }
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

pub fn kind_rank(i: &Item) -> u8 {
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

#[cfg(test)]
mod natural_key_tests {
    use super::*;
    #[test]
    fn keys_order_like_natural_cmp() {
        let names = ["file 10.txt", "file 2.txt", "file 02.txt", "File 2.TXT", "a", "A", "a0", "a00", "a1b", "a01b", "a-1", "a_1", "a 1", "Äpfel", "apfel", "zebra", "10", "9", "009", "x9y", "x10", "x", "", "résumé", "Resume", "~tmp", "file 2", "file 2 (1)", "a.b", "a b", "ab", "a1", "a1.txt", "1a", "01a"];
        let key = |s: &str| {
            let mut k = Vec::new();
            natural_key(s, &mut k);
            k
        };
        for a in names {
            for b in names {
                assert_eq!(key(a).cmp(&key(b)), natural_cmp(a, b), "{a:?} vs {b:?}");
            }
        }
    }
}

/// Sort item indices like `compare`, using precomputed keys (fast for very large folders).
pub fn sort_indices(items: &[Item], idx: &mut [usize], key: SortKey, type_name: &dyn Fn(&Item) -> String) {
    if key.column == Column::Path {
        idx.sort_by(|&a, &b| compare(&items[a], &items[b], key, type_name));
        return;
    }
    // Name keys, packed in one buffer.
    let mut buf: Vec<u32> = Vec::with_capacity(idx.len() * 16);
    let mut span = vec![(0u32, 0u32); items.len()];
    for &i in idx.iter() {
        let s = buf.len();
        natural_key(&items[i].name, &mut buf);
        span[i] = (s as u32, buf.len() as u32);
    }
    // One number per item for the sort column (types are ranked by their sorted names).
    let mut col = vec![0u64; items.len()];
    match key.column {
        Column::Type => {
            let names: Vec<String> = (0..items.len()).map(|i| if idx.is_empty() { String::new() } else { items[i].type_name.clone().unwrap_or_else(|| type_name(&items[i])) }).collect();
            let mut distinct: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
            distinct.sort_by(|a, b| natural_cmp(a, b));
            distinct.dedup();
            let rank: std::collections::HashMap<&str, u64> = distinct.iter().enumerate().map(|(r, s)| (*s, r as u64)).collect();
            for &i in idx.iter() {
                col[i] = rank[names[i].as_str()];
            }
        }
        Column::Modified => idx.iter().for_each(|&i| col[i] = items[i].modified),
        Column::Created => idx.iter().for_each(|&i| col[i] = items[i].created),
        Column::Accessed => idx.iter().for_each(|&i| col[i] = items[i].accessed),
        Column::Size => idx.iter().for_each(|&i| col[i] = items[i].size.unwrap_or(0)),
        Column::Attributes => idx.iter().for_each(|&i| col[i] = items[i].attributes as u64),
        Column::Name | Column::Path => {}
    }
    let nk = |i: usize| &buf[span[i].0 as usize..span[i].1 as usize];
    idx.sort_by(|&a, &b| {
        let o = kind_rank(&items[a]).cmp(&kind_rank(&items[b])).then(col[a].cmp(&col[b])).then_with(|| nk(a).cmp(nk(b)));
        if key.ascending {
            o
        } else {
            o.reverse()
        }
    });
}

#[cfg(test)]
mod sort_indices_tests {
    use super::*;
    use crate::ItemKind;
    #[test]
    fn matches_compare() {
        let mut items = Vec::new();
        for (n, k, sz, m) in [("b10.txt", ItemKind::File, 5, 3), ("b9.txt", ItemKind::File, 5, 2), ("A", ItemKind::Folder, 0, 9), ("a2.pdf", ItemKind::File, 1, 1), ("Z.jpg", ItemKind::File, 9, 9), ("c", ItemKind::Folder, 0, 1)] {
            let mut i = Item::new(n.to_string(), format!("C:/x/{n}"), k);
            i.size = (k == ItemKind::File).then_some(sz);
            i.modified = m;
            items.push(i);
        }
        let tn = |i: &Item| if i.kind == ItemKind::Folder { "File folder".to_string() } else { format!("{} File", i.extension()) };
        for column in [Column::Name, Column::Type, Column::Size, Column::Modified] {
            for ascending in [true, false] {
                let key = SortKey { column, ascending };
                let mut a: Vec<usize> = (0..items.len()).collect();
                let mut b = a.clone();
                a.sort_by(|&x, &y| compare(&items[x], &items[y], key, &tn));
                sort_indices(&items, &mut b, key, &tn);
                assert_eq!(a, b, "{column:?} {ascending}");
            }
        }
    }
}
