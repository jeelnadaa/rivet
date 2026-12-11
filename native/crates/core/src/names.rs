//! Windows file-name rules (validation, collision names, path helpers).

/// Why a name is not allowed. Messages follow Explorer's wording, shortened.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum NameError {
    Empty,
    InvalidChar(char),
    Reserved(String),
    TrailingDotOrSpace,
    TooLong,
}

impl std::fmt::Display for NameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NameError::Empty => write!(f, "Type a name."),
            NameError::InvalidChar(c) => write!(f, "A file name can't contain {c}. Characters \\ / : * ? \" < > | aren't allowed."),
            NameError::Reserved(n) => write!(f, "{n} is reserved by Windows. Choose another name."),
            NameError::TrailingDotOrSpace => write!(f, "A name can't end with a dot or a space."),
            NameError::TooLong => write!(f, "The name is too long (255 characters at most)."),
        }
    }
}

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3",
    "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Validate a single path component as Windows does for File Explorer rename / new folder.
pub fn validate(name: &str) -> Result<(), NameError> {
    let trimmed_start = name.trim_start_matches(' ');
    if trimmed_start.is_empty() {
        return Err(NameError::Empty);
    }
    if let Some(c) = name.chars().find(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || (*c as u32) < 32) {
        return Err(NameError::InvalidChar(c));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err(NameError::TrailingDotOrSpace);
    }
    if name.encode_utf16().count() > 255 {
        return Err(NameError::TooLong);
    }
    let base = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    if RESERVED.contains(&base.as_str()) || base == "COM¹" || base == "COM²" || base == "COM³" {
        return Err(NameError::Reserved(base));
    }
    Ok(())
}

/// Explorer-style "keep both" name: `Report.pdf` -> `Report (2).pdf`, `Report (2).pdf` -> `Report (3).pdf`.
/// `exists` is asked for each candidate (case-insensitive comparison is the caller's job).
pub fn unique_name(name: &str, is_folder: bool, mut exists: impl FnMut(&str) -> bool) -> String {
    if !exists(name) {
        return name.to_string();
    }
    let (stem, ext) = split_ext(name, is_folder);
    // strip an existing " (n)" suffix so numbering continues instead of nesting
    let base = match stem.rfind(" (") {
        Some(i) if stem.ends_with(')') && stem[i + 2..stem.len() - 1].chars().all(|c| c.is_ascii_digit()) && i + 2 < stem.len() - 1 => &stem[..i],
        _ => stem,
    };
    for n in 2.. {
        let cand = format!("{base} ({n}){ext}");
        if !exists(&cand) {
            return cand;
        }
    }
    unreachable!()
}

/// Explorer's "New folder", "New folder (2)" sequence.
pub fn new_folder_name(mut exists: impl FnMut(&str) -> bool) -> String {
    unique_name("New folder", true, &mut exists)
}

/// Copy naming used when pasting into the same folder: `a.txt` -> `a - Copy.txt`, then `a - Copy (2).txt`.
pub fn copy_name(name: &str, is_folder: bool, mut exists: impl FnMut(&str) -> bool) -> String {
    let (stem, ext) = split_ext(name, is_folder);
    unique_name(&format!("{stem} - Copy{ext}"), is_folder, &mut exists)
}

pub fn split_ext(name: &str, is_folder: bool) -> (&str, &str) {
    if is_folder {
        return (name, "");
    }
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// Parent of a Windows path, keeping drive roots (`C:\`) and UNC roots (`\\server\share`) intact.
pub fn parent(path: &str) -> Option<String> {
    let p = path.trim_end_matches('\\');
    if p.len() <= 2 && p.ends_with(':') {
        return None; // drive root
    }
    if p.starts_with("\\\\") {
        let parts: Vec<&str> = p[2..].split('\\').collect();
        if parts.len() <= 2 {
            return None; // \\server\share
        }
    }
    let i = p.rfind('\\')?;
    let up = &p[..i];
    if up.len() == 2 && up.ends_with(':') {
        return Some(format!("{up}\\"));
    }
    if up.is_empty() {
        return None;
    }
    Some(up.to_string())
}

/// True when `path` is `root` or inside it (case-insensitive, component-wise).
pub fn is_within(path: &str, root: &str) -> bool {
    let p = path.trim_end_matches('\\').to_lowercase();
    let r = root.trim_end_matches('\\').to_lowercase();
    !r.is_empty() && (p == r || (p.starts_with(&r) && p[r.len()..].starts_with('\\')))
}

/// Last component of a path for display (`C:\` -> `C:`).
/// Names temporary-file tools make: *.tmp / *.temp, ~ or $ prefixes, and the random
/// "abcd1234.x9z" names of Path.GetRandomFileName.
pub fn is_temp_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    if l.ends_with(".tmp") || l.ends_with(".temp") || l.starts_with('~') || l.starts_with('$') {
        return true;
    }
    // Random 8.3 names are all lowercase letters and digits ("gaenurdv.pdi", "x2kq0f3a.1bz").
    let raw = name.as_bytes();
    raw.len() == 12 && raw[8] == b'.' && raw.iter().enumerate().all(|(i, c)| i == 8 || c.is_ascii_lowercase() || c.is_ascii_digit())
}

pub fn leaf(path: &str) -> &str {
    let p = path.trim_end_matches('\\');
    match p.rfind('\\') {
        Some(i) => &p[i + 1..],
        None => p,
    }
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('\\') {
        format!("{dir}{name}")
    } else {
        format!("{dir}\\{name}")
    }
}

/// Breadcrumb segments: `C:\Users\Ana\Docs` -> [("C:\", "C:"), ("C:\Users", "Users"), ...].
pub fn segments(path: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut cur = Some(path.to_string());
    while let Some(p) = cur {
        let label = leaf(&p).to_string();
        cur = parent(&p);
        out.push((p, label));
    }
    out.reverse();
    out
}

/// Simple wildcard match used by "Select by pattern" and search (`*` and `?`, case-insensitive).
pub fn wildcard(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let n: Vec<char> = name.to_lowercase().chars().collect();
    let (mut pi, mut ni, mut star, mut mark) = (0usize, 0usize, None::<usize>, 0usize);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn within() {
        assert!(is_within(r"C:\Users\Ana\Docs", r"C:\Users\ana"));
        assert!(is_within(r"C:\Users", r"C:\Users\"));
        assert!(!is_within(r"C:\Users2", r"C:\Users"));
        assert!(is_within(r"C:\x", r"C:\"));
    }

    #[test]
    fn validation() {
        assert_eq!(validate(""), Err(NameError::Empty));
        assert_eq!(validate("a:b"), Err(NameError::InvalidChar(':')));
        assert_eq!(validate("CON"), Err(NameError::Reserved("CON".into())));
        assert_eq!(validate("con.txt"), Err(NameError::Reserved("CON".into())));
        assert_eq!(validate("report."), Err(NameError::TrailingDotOrSpace));
        assert!(validate("Console.txt").is_ok());
        assert!(validate(".gitignore").is_ok());
    }

    #[test]
    fn unique_names() {
        let taken = ["Report.pdf", "Report (2).pdf"];
        let ex = |n: &str| taken.iter().any(|t| t.eq_ignore_ascii_case(n));
        assert_eq!(unique_name("Report.pdf", false, ex), "Report (3).pdf");
        assert_eq!(unique_name("Report (2).pdf", false, ex), "Report (3).pdf");
        assert_eq!(new_folder_name(|n| n == "New folder"), "New folder (2)");
        assert_eq!(copy_name("a.txt", false, |_| false), "a - Copy.txt");
        assert_eq!(copy_name("a.txt", false, |n| n == "a - Copy.txt"), "a - Copy (2).txt");
    }

    #[test]
    fn paths() {
        assert_eq!(parent("C:\\Users\\Ana"), Some("C:\\Users".into()));
        assert_eq!(parent("C:\\Users"), Some("C:\\".into()));
        assert_eq!(parent("C:\\"), None);
        assert_eq!(parent("\\\\srv\\share"), None);
        assert_eq!(parent("\\\\srv\\share\\x"), Some("\\\\srv\\share".into()));
        assert_eq!(leaf("C:\\"), "C:");
        let s = segments("C:\\Users\\Ana");
        assert_eq!(s.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["C:", "Users", "Ana"]);
        assert_eq!(join("C:\\", "x"), "C:\\x");
    }

    #[test]
    fn wildcards() {
        assert!(wildcard("*.PDF", "a.pdf"));
        assert!(wildcard("img_??.png", "IMG_01.png"));
        assert!(!wildcard("*.pdf", "a.pdfx"));
        assert!(wildcard("*", ""));
    }
}

#[cfg(test)]
mod temp_name_tests {
    use super::is_temp_name;
    #[test]
    fn temp_names() {
        for n in ["a.tmp", "x.TEMP", "~build", "$Recycle", "gaenurdv.pdi", "x2kq0f3a.1bz"] {
            assert!(is_temp_name(n), "{n}");
        }
        for n in ["Documents", "projects", "Program Files", "README.md", "Backup.2024", "notes.txt"] {
            assert!(!is_temp_name(n), "{n}");
        }
    }
}
