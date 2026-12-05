//! Native archive suite (SPEC AR): list, extract and create ZIP; list and extract TAR, TAR.GZ.
//!
//! Extraction is defensive: entries that escape the destination (`..`, absolute paths, drive
//! prefixes) are refused, total expanded size and entry count are capped against zip bombs, and
//! every step can be cancelled through the progress callback.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, Write};
use std::path::{Component, Path, PathBuf};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Format(String),
    Unsafe(String),
    TooLarge(String),
    Unsupported(String),
    Cancelled,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Format(m) => write!(f, "The archive is damaged or not supported: {m}"),
            Error::Unsafe(m) => write!(f, "Refused an entry that would be written outside the destination: {m}"),
            Error::TooLarge(m) => write!(f, "Stopped: {m}"),
            Error::Unsupported(m) => write!(f, "{m}"),
            Error::Cancelled => write!(f, "Cancelled"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        match e {
            zip::result::ZipError::Io(e) => Error::Io(e),
            zip::result::ZipError::UnsupportedArchive(m) => Error::Unsupported(format!("Unsupported archive feature: {m}")),
            other => Error::Format(other.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Zip,
    Tar,
    TarGz,
    /// 7z, RAR, XZ/BZ2/Zstandard tarballs, CAB, ISO and friends, read through the libarchive
    /// `tar.exe` that ships with Windows 10 1803+ and Windows 11.
    External,
}

/// Extensions handled by Windows' libarchive (`tar.exe`), longest first.
const EXTERNAL: &[&str] = &[".tar.xz", ".tar.bz2", ".tar.zst", ".tar.lz", ".tar.lzma", ".txz", ".tbz2", ".tbz", ".tzst", ".7z", ".rar", ".cab", ".iso", ".xz", ".bz2", ".zst", ".lzh", ".lha", ".cpio", ".xar", ".pkg", ".deb", ".rpm"];

pub fn kind_of(path: &Path) -> Option<Kind> {
    let n = path.file_name()?.to_string_lossy().to_lowercase();
    if n.ends_with(".tar.gz") || n.ends_with(".tgz") {
        Some(Kind::TarGz)
    } else if n.ends_with(".tar") {
        Some(Kind::Tar)
    } else if n.ends_with(".zip") || n.ends_with(".jar") || n.ends_with(".nupkg") || n.ends_with(".vsix") || n.ends_with(".epub") {
        Some(Kind::Zip)
    } else if EXTERNAL.iter().any(|e| n.ends_with(e)) && system_tar().is_some() {
        Some(Kind::External)
    } else {
        None
    }
}

pub fn is_archive(path: &Path) -> bool {
    kind_of(path).is_some()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub compressed: u64,
    pub is_dir: bool,
    pub encrypted: bool,
}

/// Limits applied while extracting.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub max_total: u64,
    pub max_entries: usize,
    /// Highest expansion ratio allowed for a single entry (uncompressed / compressed).
    pub max_ratio: u64,
    /// Entries smaller than this are never refused for their ratio (sparse files compress very well).
    pub ratio_floor: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { max_total: 64 << 30, max_entries: 1_000_000, max_ratio: 2_000, ratio_floor: 256 << 20 }
    }
}

/// Progress callback: (bytes done, bytes total, current entry). Return false to cancel.
pub type Progress<'a> = &'a mut dyn FnMut(u64, u64, &str) -> bool;

/// Turn an archive entry name into a relative path that stays inside the destination.
pub fn safe_relative(name: &str) -> Result<PathBuf> {
    let norm = name.replace('\\', "/");
    if norm.starts_with('/') || norm.contains(':') {
        return Err(Error::Unsafe(name.to_string()));
    }
    let mut out = PathBuf::new();
    for c in Path::new(&norm).components() {
        match c {
            Component::Normal(p) => {
                let s = p.to_string_lossy();
                // Strip characters Windows refuses; keep the rest of the name.
                let cleaned: String = s.chars().map(|c| if matches!(c, '<' | '>' | '"' | '|' | '?' | '*') || (c as u32) < 32 { '_' } else { c }).collect();
                let cleaned = cleaned.trim_end_matches(['.', ' ']).to_string();
                if cleaned.is_empty() {
                    continue;
                }
                out.push(cleaned);
            }
            Component::CurDir => {}
            _ => return Err(Error::Unsafe(name.to_string())),
        }
    }
    Ok(out)
}

pub fn list(path: &Path) -> Result<Vec<Entry>> {
    match kind_of(path) {
        Some(Kind::Zip) => {
            let mut z = zip::ZipArchive::new(BufReader::new(File::open(path)?))?;
            let mut v = Vec::with_capacity(z.len());
            for i in 0..z.len() {
                let f = z.by_index_raw(i)?;
                v.push(Entry { name: f.name().to_string(), size: f.size(), compressed: f.compressed_size(), is_dir: f.is_dir(), encrypted: f.encrypted() });
            }
            Ok(v)
        }
        Some(k @ (Kind::Tar | Kind::TarGz)) => {
            let mut v = Vec::new();
            with_tar(path, k, |ar| {
                for e in ar.entries()? {
                    let e = e?;
                    let name = e.path()?.to_string_lossy().into_owned();
                    let size = e.header().size().unwrap_or(0);
                    v.push(Entry { name, size, compressed: size, is_dir: e.header().entry_type().is_dir(), encrypted: false });
                }
                Ok(())
            })?;
            Ok(v)
        }
        Some(Kind::External) => external_list(path),
        None => Err(Error::Unsupported("This file type is not an archive Rivet can open.".into())),
    }
}

/// Windows' own bsdtar (libarchive), never a `tar` found on PATH.
pub fn system_tar() -> Option<PathBuf> {
    let root = std::env::var_os("SystemRoot")?;
    let p = Path::new(&root).join("System32").join("tar.exe");
    p.exists().then_some(p)
}

fn tar_command() -> Result<std::process::Command> {
    let exe = system_tar().ok_or_else(|| Error::Unsupported("This Windows has no tar.exe, so 7z and RAR archives can't be opened.".into()))?;
    let mut c = std::process::Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c.stdin(std::process::Stdio::null());
    Ok(c)
}

fn external_list(path: &Path) -> Result<Vec<Entry>> {
    let out = tar_command()?.arg("-tf").arg(path).output()?;
    if !out.status.success() {
        let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if msg.to_lowercase().contains("passphrase") || msg.to_lowercase().contains("encrypt") {
            Error::Unsupported("This archive is password-protected.".into())
        } else {
            Error::Format(msg)
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| Entry { name: l.trim_end_matches('/').to_string(), size: 0, compressed: 0, is_dir: l.ends_with('/'), encrypted: false })
        .collect())
}

/// Extract through libarchive into a private staging folder, then move the results into `dest`
/// with Rivet's naming rules, so a failed or cancelled extraction leaves nothing half-written.
fn extract_external(path: &Path, dest: &Path, overwrite: bool, limits: Limits, progress: Progress) -> Result<usize> {
    let entries = external_list(path)?;
    if entries.len() > limits.max_entries {
        return Err(Error::TooLarge(format!("the archive has more than {} entries", limits.max_entries)));
    }
    for e in &entries {
        safe_relative(&e.name)?;
    }
    let total_files = entries.iter().filter(|e| !e.is_dir).count().max(1) as u64;
    let stage = dest.join(format!(".rivet-extract-{}", std::process::id()));
    fs::create_dir_all(&stage)?;
    let cleanup = |e: Error| {
        let _ = fs::remove_dir_all(&stage);
        Err(e)
    };
    let mut child = match tar_command()?.arg("-xvf").arg(path).arg("-C").arg(&stage).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => return cleanup(e.into()),
    };
    let stderr = child.stderr.take().unwrap();
    let mut done = 0u64;
    let mut errors = String::new();
    for line in io::BufRead::lines(io::BufReader::new(stderr)).map_while(|l| l.ok()) {
        if let Some(name) = line.strip_prefix("x ") {
            done += 1;
            if !progress(done.min(total_files), total_files, name) {
                let _ = child.kill();
                let _ = child.wait();
                return cleanup(Error::Cancelled);
            }
            // Bomb guard: the staged size can't exceed the limit.
            if done % 64 == 0 && dir_size(&stage) > limits.max_total {
                let _ = child.kill();
                let _ = child.wait();
                return cleanup(Error::TooLarge("the extracted size passed the safety limit".into()));
            }
        } else {
            errors.push_str(&line);
            errors.push('\n');
        }
    }
    let status = child.wait()?;
    if !status.success() {
        let low = errors.to_lowercase();
        return cleanup(if low.contains("passphrase") || low.contains("encrypt") {
            Error::Unsupported("This archive is password-protected.".into())
        } else {
            Error::Format(errors.trim().to_string())
        });
    }
    if dir_size(&stage) > limits.max_total {
        return cleanup(Error::TooLarge("the extracted size passed the safety limit".into()));
    }
    let mut written = 0usize;
    for e in fs::read_dir(&stage)? {
        let e = e?;
        let rel = PathBuf::from(e.file_name());
        let to = target_for(dest, &rel, overwrite);
        if overwrite && to.exists() {
            if to.is_dir() {
                let _ = fs::remove_dir_all(&to);
            } else {
                let _ = fs::remove_file(&to);
            }
        }
        fs::rename(e.path(), &to)?;
        written += 1;
    }
    let _ = fs::remove_dir_all(&stage);
    Ok(written.max(done as usize))
}

fn dir_size(p: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![p.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = fs::read_dir(&d) {
            for e in rd.flatten() {
                match e.metadata() {
                    Ok(m) if m.is_dir() => stack.push(e.path()),
                    Ok(m) => total += m.len(),
                    _ => {}
                }
            }
        }
    }
    total
}

fn with_tar<T>(path: &Path, k: Kind, f: impl FnOnce(&mut tar::Archive<Box<dyn Read>>) -> io::Result<T>) -> Result<T> {
    let file = BufReader::new(File::open(path)?);
    let r: Box<dyn Read> = if k == Kind::TarGz { Box::new(flate2::read::GzDecoder::new(file)) } else { Box::new(file) };
    let mut ar = tar::Archive::new(r);
    Ok(f(&mut ar)?)
}

/// Suggested folder for "Extract to": the archive name without its extension, made unique.
pub fn default_destination(archive: &Path) -> PathBuf {
    let parent = archive.parent().unwrap_or(Path::new("."));
    let name = archive.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let lower = name.to_lowercase();
    let stem = [".tar.gz", ".tgz", ".tar", ".zip", ".jar", ".nupkg", ".vsix", ".epub"]
        .iter()
        .chain(EXTERNAL.iter())
        .find_map(|e| lower.ends_with(e).then(|| &name[..name.len() - e.len()]))
        .unwrap_or(&name)
        .to_string();
    let mut cand = parent.join(&stem);
    let mut n = 2;
    while cand.exists() {
        cand = parent.join(format!("{stem} ({n})"));
        n += 1;
    }
    cand
}

/// Extract everything into `dest` (created if missing). Existing files are replaced only when
/// `overwrite` is set; otherwise a " (n)" name is used. Returns the number of files written.
pub fn extract(path: &Path, dest: &Path, overwrite: bool, limits: Limits, progress: Progress) -> Result<usize> {
    fs::create_dir_all(dest)?;
    match kind_of(path) {
        Some(Kind::Zip) => extract_zip(path, dest, overwrite, limits, progress),
        Some(Kind::External) => extract_external(path, dest, overwrite, limits, progress),
        Some(k) => extract_tar(path, k, dest, overwrite, limits, progress),
        None => Err(Error::Unsupported("This file type is not an archive Rivet can extract.".into())),
    }
}

fn target_for(dest: &Path, rel: &Path, overwrite: bool) -> PathBuf {
    let t = dest.join(rel);
    if overwrite || !t.exists() {
        return t;
    }
    let stem = t.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = t.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let parent = t.parent().unwrap_or(dest).to_path_buf();
    (2..).map(|n| parent.join(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap()
}

fn copy_limited(r: &mut dyn Read, w: &mut dyn Write, done: &mut u64, total: u64, cap: u64, name: &str, progress: &mut dyn FnMut(u64, u64, &str) -> bool) -> Result<u64> {
    let mut buf = vec![0u8; 256 * 1024];
    let mut written = 0u64;
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            return Ok(written);
        }
        written += n as u64;
        if written > cap {
            return Err(Error::TooLarge(format!("{name} expands far beyond its compressed size")));
        }
        w.write_all(&buf[..n])?;
        *done += n as u64;
        if !progress(*done, total, name) {
            return Err(Error::Cancelled);
        }
    }
}

fn extract_zip(path: &Path, dest: &Path, overwrite: bool, limits: Limits, progress: Progress) -> Result<usize> {
    let mut z = zip::ZipArchive::new(BufReader::new(File::open(path)?))?;
    if z.len() > limits.max_entries {
        return Err(Error::TooLarge(format!("the archive has {} entries", z.len())));
    }
    let mut total = 0u64;
    for i in 0..z.len() {
        total = total.saturating_add(z.by_index_raw(i)?.size());
    }
    if total > limits.max_total {
        return Err(Error::TooLarge("the archive expands beyond the size limit".into()));
    }
    let mut done = 0u64;
    let mut files = 0;
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        if f.encrypted() {
            return Err(Error::Unsupported("Password-protected ZIP entries are not supported yet.".into()));
        }
        let name = f.name().to_string();
        let rel = safe_relative(&name)?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        if f.is_dir() {
            fs::create_dir_all(dest.join(&rel))?;
            continue;
        }
        let target = target_for(dest, &rel, overwrite);
        if let Some(p) = target.parent() {
            fs::create_dir_all(p)?;
        }
        if f.size() > limits.ratio_floor && f.size() / f.compressed_size().max(1) > limits.max_ratio {
            return Err(Error::TooLarge(format!("{name} expands far beyond its compressed size")));
        }
        // Never write more than the header declares: a lying header is treated as damage.
        let cap = f.size();
        let mut out = BufWriter::new(File::create(&target)?);
        let r = copy_limited(&mut f, &mut out, &mut done, total, cap, &name, progress);
        drop(out);
        if let Err(e) = r {
            let _ = fs::remove_file(&target);
            return Err(e);
        }
        files += 1;
    }
    Ok(files)
}

fn extract_tar(path: &Path, k: Kind, dest: &Path, overwrite: bool, limits: Limits, progress: Progress) -> Result<usize> {
    let total = fs::metadata(path)?.len().saturating_mul(if k == Kind::TarGz { 4 } else { 1 });
    let mut done = 0u64;
    let mut files = 0usize;
    let mut err: Option<Error> = None;
    with_tar(path, k, |ar| {
        for (n, e) in ar.entries()?.enumerate() {
            if n >= limits.max_entries {
                err = Some(Error::TooLarge("too many entries".into()));
                break;
            }
            let mut e = e?;
            let name = e.path()?.to_string_lossy().into_owned();
            let rel = match safe_relative(&name) {
                Ok(r) => r,
                Err(x) => {
                    err = Some(x);
                    break;
                }
            };
            if rel.as_os_str().is_empty() {
                continue;
            }
            let ty = e.header().entry_type();
            if ty.is_dir() {
                fs::create_dir_all(dest.join(&rel))?;
                continue;
            }
            if !ty.is_file() {
                continue; // links and devices are skipped: they could point outside the destination
            }
            let target = target_for(dest, &rel, overwrite);
            if let Some(p) = target.parent() {
                fs::create_dir_all(p)?;
            }
            let mut out = BufWriter::new(File::create(&target)?);
            let est = total.max(done + 1);
            match copy_limited(&mut e, &mut out, &mut done, est, limits.max_total, &name, progress) {
                Ok(_) => files += 1,
                Err(x) => {
                    drop(out);
                    let _ = fs::remove_file(&target);
                    err = Some(x);
                    break;
                }
            }
            if done > limits.max_total {
                err = Some(Error::TooLarge("the archive expands beyond the size limit".into()));
                break;
            }
        }
        Ok(())
    })?;
    match err {
        Some(e) => Err(e),
        None => Ok(files),
    }
}

fn walk(root: &Path, base: &Path, out: &mut Vec<(PathBuf, String, bool)>) -> io::Result<()> {
    let md = fs::symlink_metadata(root)?;
    let rel = root.strip_prefix(base).unwrap_or(root).to_string_lossy().replace('\\', "/");
    if md.is_dir() {
        out.push((root.to_path_buf(), format!("{rel}/"), true));
        let mut kids: Vec<_> = fs::read_dir(root)?.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        kids.sort();
        for k in kids {
            walk(&k, base, out)?;
        }
    } else if md.is_file() {
        out.push((root.to_path_buf(), rel, false));
    }
    Ok(())
}

/// Create a ZIP from files and folders that share a parent (as "Compress to ZIP file" does).
pub fn create_zip(sources: &[PathBuf], out: &Path, progress: Progress) -> Result<usize> {
    let mut list = Vec::new();
    for s in sources {
        let base = s.parent().unwrap_or(Path::new(""));
        walk(s, base, &mut list)?;
    }
    let total: u64 = list.iter().filter(|e| !e.2).filter_map(|e| fs::metadata(&e.0).ok()).map(|m| m.len()).sum();
    let tmp = out.with_extension("zip.partial");
    let result = (|| -> Result<usize> {
        let mut z = zip::ZipWriter::new(BufWriter::new(File::create(&tmp)?));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(total > u32::MAX as u64);
        let mut done = 0u64;
        let mut files = 0;
        for (p, name, is_dir) in &list {
            if *is_dir {
                z.add_directory(name.as_str(), opts)?;
                continue;
            }
            let big = fs::metadata(p).map(|m| m.len() > u32::MAX as u64).unwrap_or(false);
            z.start_file(name.as_str(), opts.large_file(big))?;
            let mut f = BufReader::new(File::open(p)?);
            copy_limited(&mut f, &mut z, &mut done, total.max(1), u64::MAX, name, progress)?;
            files += 1;
        }
        let mut w = z.finish()?;
        w.flush()?;
        Ok(files)
    })();
    match result {
        Ok(n) => {
            if out.exists() {
                fs::remove_file(out)?;
            }
            fs::rename(&tmp, out)?;
            Ok(n)
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Read one entry into memory for preview (bounded).
pub fn read_entry(path: &Path, name: &str, max: u64) -> Result<Vec<u8>> {
    let mut z = zip::ZipArchive::new(BufReader::new(File::open(path)?))?;
    let f = z.by_name(name)?;
    let mut v = Vec::new();
    f.take(max).read_to_end(&mut v)?;
    Ok(v)
}

#[allow(dead_code)]
fn _assert_seek<R: Read + Seek>() {}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rivet-archive-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn seven_zip_through_libarchive() {
        if system_tar().is_none() {
            return;
        }
        let d = tmp("7z");
        fs::create_dir_all(d.join("src").join("inner")).unwrap();
        fs::write(d.join("src").join("inner").join("a.txt"), b"hello 7z").unwrap();
        let ar = d.join("pack.7z");
        let st = tar_command().unwrap().arg("-a").arg("-cf").arg(&ar).arg("-C").arg(d.join("src")).arg("inner").status().unwrap();
        assert!(st.success());
        assert_eq!(kind_of(&ar), Some(Kind::External));
        let names: Vec<String> = list(&ar).unwrap().into_iter().map(|e| e.name).collect();
        assert!(names.iter().any(|n| n.ends_with("a.txt")), "{names:?}");
        let out = d.join("out");
        extract(&ar, &out, false, Limits::default(), &mut |_, _, _| true).unwrap();
        assert_eq!(fs::read(out.join("inner").join("a.txt")).unwrap(), b"hello 7z");
        // A second extraction into the same folder gets Explorer-style " (2)" naming.
        extract(&ar, &out, false, Limits::default(), &mut |_, _, _| true).unwrap();
        assert!(out.join("inner (2)").join("a.txt").exists());
        assert!(fs::read_dir(&out).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(".rivet-extract")));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn rejects_escaping_names() {
        assert!(safe_relative("../evil.txt").is_err());
        assert!(safe_relative("a/../../evil").is_err());
        assert!(safe_relative("/etc/passwd").is_err());
        assert!(safe_relative("C:\\Windows\\x").is_err());
        assert_eq!(safe_relative("a/b/c.txt").unwrap(), PathBuf::from("a").join("b").join("c.txt"));
        assert_eq!(safe_relative("./a/what?.txt").unwrap(), PathBuf::from("a").join("what_.txt"));
    }

    #[test]
    fn zip_roundtrip() {
        let d = tmp("zip");
        let src = d.join("src");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a.txt"), b"hello").unwrap();
        fs::write(src.join("sub").join("b.bin"), vec![7u8; 100_000]).unwrap();
        let z = d.join("out.zip");
        let n = create_zip(&[src.clone()], &z, &mut |_, _, _| true).unwrap();
        assert_eq!(n, 2);
        let entries = list(&z).unwrap();
        assert!(entries.iter().any(|e| e.name == "src/sub/b.bin" && e.size == 100_000));
        let dest = default_destination(&z);
        assert_eq!(dest.file_name().unwrap(), "out");
        let files = extract(&z, &dest, false, Limits::default(), &mut |_, _, _| true).unwrap();
        assert_eq!(files, 2);
        assert_eq!(fs::read(dest.join("src").join("a.txt")).unwrap(), b"hello");
        // second extraction keeps both
        extract(&z, &dest, false, Limits::default(), &mut |_, _, _| true).unwrap();
        assert!(dest.join("src").join("a (2).txt").exists());
        // cancel stops and removes the partial file
        let c = d.join("cancel");
        let r = extract(&z, &c, false, Limits::default(), &mut |_, _, _| false);
        assert!(matches!(r, Err(Error::Cancelled)));
        // ratio limit trips on the highly compressible entry
        let tight = Limits { max_ratio: 2, ratio_floor: 0, ..Limits::default() };
        assert!(matches!(extract(&z, &d.join("bomb"), false, tight, &mut |_, _, _| true), Err(Error::TooLarge(_))));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn tar_gz_extract() {
        let d = tmp("tgz");
        let tgz = d.join("t.tar.gz");
        {
            let enc = flate2::write::GzEncoder::new(File::create(&tgz).unwrap(), flate2::Compression::default());
            let mut b = tar::Builder::new(enc);
            let data = b"tar data";
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, "dir/x.txt", &data[..]).unwrap();
            b.into_inner().unwrap().finish().unwrap();
        }
        assert_eq!(list(&tgz).unwrap()[0].name, "dir/x.txt");
        let out = d.join("o");
        assert_eq!(extract(&tgz, &out, false, Limits::default(), &mut |_, _, _| true).unwrap(), 1);
        assert_eq!(fs::read(out.join("dir").join("x.txt")).unwrap(), b"tar data");
        let _ = fs::remove_dir_all(&d);
    }
}
