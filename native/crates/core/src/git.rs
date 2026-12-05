//! Git working-tree status, parsed from `git status --porcelain=v1 -z --branch`.

use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub branch: String,
    pub ahead: u32,
    pub behind: u32,
    /// Relative path (backslashes, lower-cased) → state letter: M modified, A added,
    /// D deleted, R renamed, ? untracked, U conflict.
    pub files: HashMap<String, char>,
}

impl Status {
    /// State of a path relative to the repository root. Folders report the "strongest" state of
    /// anything inside them.
    pub fn state(&self, rel: &str) -> Option<char> {
        let k = rel.replace('/', "\\").to_lowercase();
        if let Some(c) = self.files.get(&k) {
            return Some(*c);
        }
        let prefix = format!("{k}\\");
        let mut best: Option<char> = None;
        for (p, c) in &self.files {
            if p.starts_with(&prefix) {
                best = Some(match (best, *c) {
                    (Some('U'), _) | (_, 'U') => 'U',
                    (Some('M'), _) | (_, 'M') => 'M',
                    (Some(b), _) => b,
                    (None, c) => c,
                });
            }
        }
        best
    }

    pub fn changed(&self) -> usize {
        self.files.len()
    }
}

/// Parse NUL-separated porcelain v1 output with a `## branch...upstream [ahead 1, behind 2]` header.
pub fn parse(out: &str) -> Status {
    let mut s = Status::default();
    let mut parts = out.split('\0').peekable();
    while let Some(rec) = parts.next() {
        if rec.is_empty() {
            continue;
        }
        if let Some(h) = rec.strip_prefix("## ") {
            let h = h.strip_prefix("No commits yet on ").unwrap_or(h);
            let (name, rest) = match h.find("...") {
                Some(i) => (&h[..i], &h[i..]),
                None => (h.split(' ').next().unwrap_or(h), ""),
            };
            s.branch = name.trim_start_matches("No commits yet on ").to_string();
            if let (Some(a), Some(b)) = (rest.find('['), rest.find(']')) {
                for item in rest[a + 1..b].split(", ") {
                    if let Some(n) = item.strip_prefix("ahead ") {
                        s.ahead = n.parse().unwrap_or(0);
                    } else if let Some(n) = item.strip_prefix("behind ") {
                        s.behind = n.parse().unwrap_or(0);
                    }
                }
            }
            continue;
        }
        if rec.len() < 4 {
            continue;
        }
        let (x, y) = (rec.as_bytes()[0] as char, rec.as_bytes()[1] as char);
        let path = &rec[3..];
        if x == 'R' || x == 'C' {
            parts.next(); // the original name follows
        }
        let st = if x == 'U' || y == 'U' || (x == 'A' && y == 'A') || (x == 'D' && y == 'D') {
            'U'
        } else if x == '?' {
            '?'
        } else if x == 'R' {
            'R'
        } else if x == 'A' {
            'A'
        } else if x == 'D' || y == 'D' {
            'D'
        } else {
            'M'
        };
        s.files.insert(path.trim_end_matches('/').replace('/', "\\").to_lowercase(), st);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain() {
        let out = "## main...origin/main [ahead 2, behind 1]\0 M src/app.rs\0?? notes/\0A  new.txt\0R  b.txt\0a.txt\0UU c.txt\0";
        let s = parse(out);
        assert_eq!(s.branch, "main");
        assert_eq!((s.ahead, s.behind), (2, 1));
        assert_eq!(s.state("src\\app.rs"), Some('M'));
        assert_eq!(s.state("SRC"), Some('M'), "folders roll up");
        assert_eq!(s.state("notes"), Some('?'));
        assert_eq!(s.state("b.txt"), Some('R'));
        assert_eq!(s.state("a.txt"), None);
        assert_eq!(s.state("c.txt"), Some('U'));
        assert_eq!(s.changed(), 5);
        assert_eq!(parse("## No commits yet on dev\0").branch, "dev");
    }
}
