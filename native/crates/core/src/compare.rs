//! Folder comparison and sync planning (two-pane compare, mirror and two-way sync).

use std::collections::BTreeMap;

/// One file in a folder tree, relative to the compared root.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Relative path with backslashes ("sub\\a.txt").
    pub rel: String,
    pub size: u64,
    /// Last write time (FILETIME ticks).
    pub modified: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum State {
    OnlyLeft,
    OnlyRight,
    NewerLeft,
    NewerRight,
    /// Same time, different size.
    Different,
    Same,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            State::OnlyLeft => "Only on the left",
            State::OnlyRight => "Only on the right",
            State::NewerLeft => "Newer on the left",
            State::NewerRight => "Newer on the right",
            State::Different => "Different",
            State::Same => "Same",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diff {
    pub rel: String,
    pub state: State,
    pub left: Option<Entry>,
    pub right: Option<Entry>,
}

/// Times within two seconds count as equal (FAT and network shares round them).
const SLACK: u64 = 2 * 10_000_000;

pub fn compare(left: &[Entry], right: &[Entry]) -> Vec<Diff> {
    let mut map: BTreeMap<String, (Option<Entry>, Option<Entry>)> = BTreeMap::new();
    for e in left {
        map.entry(e.rel.to_lowercase()).or_default().0 = Some(e.clone());
    }
    for e in right {
        map.entry(e.rel.to_lowercase()).or_default().1 = Some(e.clone());
    }
    let mut out: Vec<Diff> = map
        .into_values()
        .map(|(l, r)| {
            let state = match (&l, &r) {
                (Some(_), None) => State::OnlyLeft,
                (None, Some(_)) => State::OnlyRight,
                (Some(a), Some(b)) => {
                    if a.modified > b.modified + SLACK {
                        State::NewerLeft
                    } else if b.modified > a.modified + SLACK {
                        State::NewerRight
                    } else if a.size != b.size {
                        State::Different
                    } else {
                        State::Same
                    }
                }
                (None, None) => State::Same,
            };
            let rel = l.as_ref().or(r.as_ref()).map(|e| e.rel.clone()).unwrap_or_default();
            Diff { rel, state, left: l, right: r }
        })
        .collect();
    out.sort_by(|a, b| a.state.cmp(&b.state).then(a.rel.to_lowercase().cmp(&b.rel.to_lowercase())));
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Make the right side match the left (copy missing and newer files right).
    LeftToRight,
    RightToLeft,
    /// Copy whatever is missing or newer in both directions. Nothing is deleted.
    TwoWay,
}

/// Relative paths to copy (from left to right, and from right to left).
pub fn plan(diffs: &[Diff], dir: Direction) -> (Vec<String>, Vec<String>) {
    let mut to_right = Vec::new();
    let mut to_left = Vec::new();
    for d in diffs {
        match (d.state, dir) {
            (State::OnlyLeft | State::NewerLeft, Direction::LeftToRight | Direction::TwoWay) => to_right.push(d.rel.clone()),
            (State::OnlyRight | State::NewerRight, Direction::RightToLeft | Direction::TwoWay) => to_left.push(d.rel.clone()),
            (State::NewerRight | State::Different, Direction::LeftToRight) => to_right.push(d.rel.clone()),
            (State::NewerLeft | State::Different, Direction::RightToLeft) => to_left.push(d.rel.clone()),
            _ => {}
        }
    }
    (to_right, to_left)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(rel: &str, size: u64, t: u64) -> Entry {
        Entry { rel: rel.into(), size, modified: t * 10_000_000 }
    }

    #[test]
    fn compare_and_plan() {
        let l = vec![e("a.txt", 1, 100), e("b.txt", 2, 100), e("Sub\\c.txt", 3, 200), e("same.txt", 5, 50)];
        let r = vec![e("b.txt", 2, 300), e("sub\\c.txt", 3, 100), e("d.txt", 4, 100), e("same.txt", 5, 51)];
        let d = compare(&l, &r);
        let st = |rel: &str| d.iter().find(|x| x.rel.eq_ignore_ascii_case(rel)).unwrap().state;
        assert_eq!(st("a.txt"), State::OnlyLeft);
        assert_eq!(st("d.txt"), State::OnlyRight);
        assert_eq!(st("b.txt"), State::NewerRight);
        assert_eq!(st("sub\\c.txt"), State::NewerLeft);
        assert_eq!(st("same.txt"), State::Same);
        let (to_r, to_l) = plan(&d, Direction::TwoWay);
        assert_eq!(to_r, vec!["a.txt", "Sub\\c.txt"]);
        assert_eq!(to_l, vec!["d.txt", "b.txt"]);
        let (to_r, to_l) = plan(&d, Direction::LeftToRight);
        assert!(to_l.is_empty());
        assert_eq!(to_r.len(), 3, "mirror also overwrites the newer right copy: {to_r:?}");
    }
}
