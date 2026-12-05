//! Search query language, a subset of Windows Search Advanced Query Syntax that runs offline:
//! words match names, `*`/`?` wildcards, quoted phrases, and filters
//! `ext:pdf`, `kind:image`, `size:>10mb`, `size:empty|tiny|small|medium|large|huge|gigantic`,
//! `modified:today|yesterday|thisweek|thismonth|thisyear|>2026-01-01`, `type:folder|file`, `-word` to exclude.

use crate::item::{category, Category, Item};
use crate::names::wildcard;

#[derive(Clone, Debug, PartialEq)]
enum Term {
    Word(String),
    Not(String),
    Ext(Vec<String>),
    Kind(Category),
    SizeGt(u64),
    SizeLt(u64),
    SizeRange(u64, u64),
    ModifiedAfter(u64),
    ModifiedBefore(u64),
    ModifiedWithin(u64),
    FoldersOnly,
    FilesOnly,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    terms: Vec<Term>,
    pub errors: Vec<String>,
}

const DAY: u64 = 864_000_000_000;

fn parse_size(s: &str) -> Option<u64> {
    let s = s.trim().to_lowercase();
    let (num, mult) = if let Some(n) = s.strip_suffix("gb") {
        (n, 1u64 << 30)
    } else if let Some(n) = s.strip_suffix("mb") {
        (n, 1 << 20)
    } else if let Some(n) = s.strip_suffix("kb") {
        (n, 1 << 10)
    } else if let Some(n) = s.strip_suffix('b') {
        (n, 1)
    } else {
        (s.as_str(), 1)
    };
    num.trim().parse::<f64>().ok().map(|v| (v * mult as f64) as u64)
}

/// Parse "YYYY-MM-DD" into a UTC FILETIME at midnight.
fn parse_date(s: &str) -> Option<u64> {
    let mut it = s.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + 11_644_473_600;
    (secs >= 0).then(|| secs as u64 * 10_000_000)
}

fn tokenize(q: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for ch in q.chars() {
        match ch {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

impl Query {
    pub fn parse(q: &str, now: u64) -> Query {
        let mut terms = Vec::new();
        let mut errors = Vec::new();
        for tok in tokenize(q) {
            let lower = tok.to_lowercase();
            let (key, val) = match lower.split_once(':') {
                Some((k, v)) if !k.is_empty() && k.len() > 1 => (k.to_string(), v.to_string()),
                _ => (String::new(), lower.clone()),
            };
            let t = match key.as_str() {
                "" => {
                    if let Some(rest) = lower.strip_prefix('-').filter(|r| !r.is_empty()) {
                        Some(Term::Not(rest.to_string()))
                    } else {
                        Some(Term::Word(lower))
                    }
                }
                "ext" | "extension" => Some(Term::Ext(val.split([',', ';']).map(|e| e.trim_start_matches(['.', '*']).to_string()).filter(|e| !e.is_empty()).collect())),
                "kind" => match val.as_str() {
                    "folder" | "folders" => Some(Term::FoldersOnly),
                    "doc" | "document" | "documents" => Some(Term::Kind(Category::Document)),
                    "image" | "picture" | "pictures" | "photo" => Some(Term::Kind(Category::Image)),
                    "music" | "audio" => Some(Term::Kind(Category::Audio)),
                    "video" | "movie" | "videos" => Some(Term::Kind(Category::Video)),
                    "archive" | "zip" | "compressed" => Some(Term::Kind(Category::Archive)),
                    "code" | "program" | "source" => Some(Term::Kind(Category::Code)),
                    "app" | "exe" | "executable" => Some(Term::Kind(Category::Executable)),
                    "font" => Some(Term::Kind(Category::Font)),
                    _ => None,
                },
                "type" => match val.as_str() {
                    "folder" | "dir" => Some(Term::FoldersOnly),
                    "file" => Some(Term::FilesOnly),
                    _ => None,
                },
                "size" => match val.as_str() {
                    "empty" => Some(Term::SizeRange(0, 0)),
                    "tiny" => Some(Term::SizeRange(1, 16 << 10)),
                    "small" => Some(Term::SizeRange(16 << 10, 1 << 20)),
                    "medium" => Some(Term::SizeRange(1 << 20, 128 << 20)),
                    "large" => Some(Term::SizeRange(128 << 20, 1 << 30)),
                    "huge" => Some(Term::SizeRange(1 << 30, 4 << 30)),
                    "gigantic" => Some(Term::SizeRange(4 << 30, u64::MAX)),
                    v if v.starts_with('>') => parse_size(&v[1..]).map(Term::SizeGt),
                    v if v.starts_with('<') => parse_size(&v[1..]).map(Term::SizeLt),
                    v => parse_size(v).map(|s| Term::SizeRange(s, s)),
                },
                "modified" | "date" | "datemodified" => match val.as_str() {
                    "today" => Some(Term::ModifiedAfter(now - now % DAY)),
                    "yesterday" => Some(Term::ModifiedWithin(2 * DAY)),
                    "thisweek" | "week" => Some(Term::ModifiedWithin(7 * DAY)),
                    "thismonth" | "month" => Some(Term::ModifiedWithin(31 * DAY)),
                    "thisyear" | "year" => Some(Term::ModifiedWithin(365 * DAY)),
                    v if v.starts_with('>') => parse_date(&v[1..]).map(Term::ModifiedAfter),
                    v if v.starts_with('<') => parse_date(&v[1..]).map(Term::ModifiedBefore),
                    v => parse_date(v).map(Term::ModifiedAfter),
                },
                _ => Some(Term::Word(lower.clone())),
            };
            match t {
                Some(t) => terms.push(t),
                None => errors.push(format!("Not understood: {tok}")),
            }
        }
        Query { terms, errors }
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// Plain words (no wildcards), for handing to a full-text index.
    pub fn words(&self) -> Vec<String> {
        self.terms.iter().filter_map(|t| match t {
            Term::Word(w) if !w.contains('*') && !w.contains('?') => Some(w.clone()),
            _ => None,
        }).collect()
    }

    /// True when the query has wildcard words an index can't take.
    pub fn has_wildcards(&self) -> bool {
        self.terms.iter().any(|t| matches!(t, Term::Word(w) if w.contains('*') || w.contains('?')))
    }

    /// Every term except plain words: an index match on contents is still a match.
    pub fn matches_filters(&self, item: &Item, now: u64) -> bool {
        let words: Vec<&Term> = self.terms.iter().filter(|t| !matches!(t, Term::Word(w) if !w.contains('*') && !w.contains('?'))).collect();
        Query { terms: words.into_iter().cloned().collect(), errors: Vec::new() }.matches(item, now)
    }

    pub fn matches(&self, item: &Item, now: u64) -> bool {
        let name = item.name.to_lowercase();
        self.terms.iter().all(|t| match t {
            Term::Word(w) => {
                if w.contains('*') || w.contains('?') {
                    wildcard(w, &name)
                } else {
                    name.contains(w.as_str())
                }
            }
            Term::Not(w) => !name.contains(w.as_str()),
            Term::Ext(exts) => {
                let e = item.extension();
                exts.iter().any(|x| *x == e)
            }
            Term::Kind(c) => category(item) == *c,
            Term::SizeGt(s) => !item.is_container() && item.size.unwrap_or(0) > *s,
            Term::SizeLt(s) => !item.is_container() && item.size.unwrap_or(0) < *s,
            Term::SizeRange(a, b) => !item.is_container() && (*a..=*b).contains(&item.size.unwrap_or(0)),
            Term::ModifiedAfter(t) => item.modified >= *t,
            Term::ModifiedBefore(t) => item.modified < *t && item.modified != 0,
            Term::ModifiedWithin(d) => item.modified != 0 && now.saturating_sub(item.modified) <= *d,
            Term::FoldersOnly => item.is_container(),
            Term::FilesOnly => !item.is_container(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::ItemKind;

    fn file(n: &str, size: u64, modified: u64) -> Item {
        let mut i = Item::new(n, n, ItemKind::File);
        i.size = Some(size);
        i.modified = modified;
        i
    }

    #[test]
    fn filters() {
        let now = parse_date("2026-12-05").unwrap() + DAY / 2;
        let q = Query::parse("report ext:pdf size:>1mb", now);
        assert!(q.errors.is_empty());
        assert!(q.matches(&file("Q3 Report.pdf", 2 << 20, 0), now));
        assert!(!q.matches(&file("Q3 Report.pdf", 10, 0), now));
        assert!(!q.matches(&file("Q3 Report.docx", 2 << 20, 0), now));
        let q = Query::parse("\"q3 rep\" -draft modified:today", now);
        assert!(q.matches(&file("Q3 Report.pdf", 1, now - 100), now));
        assert!(!q.matches(&file("Q3 Report draft.pdf", 1, now - 100), now));
        assert!(!q.matches(&file("Q3 Report.pdf", 1, now - 2 * DAY), now));
        let q = Query::parse("img_??.png kind:image", now);
        assert!(q.matches(&file("IMG_01.png", 1, 0), now));
        assert_eq!(Query::parse("size:banana", now).errors.len(), 1);
    }
}
