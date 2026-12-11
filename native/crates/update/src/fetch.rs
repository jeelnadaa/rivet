//! Rivet's download manager: fetch a URL into a folder with progress, cancel and resume.

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .user_agent(format!("Rivet/{}", env!("CARGO_PKG_VERSION")))
        .http_status_as_error(false)
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build()
        .into()
}

/// Characters Windows does not allow in file names.
fn clean(name: &str) -> String {
    let s: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    let s = s.trim().trim_end_matches('.').to_string();
    if s.is_empty() {
        "download".into()
    } else {
        s
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The file name a URL suggests (its last path segment).
pub fn name_from_url(url: &str) -> String {
    let no_q = url.split(['?', '#']).next().unwrap_or(url);
    let path = no_q.splitn(4, '/').nth(3).unwrap_or("");
    let last = path.rsplit('/').find(|s| !s.is_empty()).unwrap_or("");
    clean(&percent_decode(last))
}

/// `filename=` from a Content-Disposition header.
pub fn name_from_disposition(h: &str) -> Option<String> {
    if let Some(i) = h.find("filename*=") {
        let v = h[i + 10..].split(';').next()?.trim();
        let v = v.split("''").nth(1).unwrap_or(v);
        return Some(clean(&percent_decode(v.trim_matches('"'))));
    }
    let i = h.find("filename=")?;
    let v = h[i + 9..].split(';').next()?.trim().trim_matches('"');
    Some(clean(v))
}

fn unique(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (2..).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap()
}

/// Download `url` into `dir`. `progress(done, total)` returns false to cancel (total is 0 when
/// the server does not say). Interrupted transfers retry and resume where the server allows.
pub fn fetch(url: &str, dir: &Path, progress: &mut dyn FnMut(u64, u64, &str) -> bool) -> Result<PathBuf, String> {
    fetch_as(url, dir, None, progress)
}

/// What a download will be, asked before it starts: (file name, size, MIME type). Servers
/// that refuse HEAD are asked for the first byte instead.
pub fn probe(url: &str) -> Result<(String, Option<u64>, Option<String>), String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("Only http:// and https:// addresses can be downloaded.".into());
    }
    let a = agent();
    let mut name = name_from_url(url);
    let head = |r: &ureq::http::Response<ureq::Body>| -> (Option<String>, Option<u64>, Option<String>) {
        let h = r.headers();
        let disp = h.get("content-disposition").and_then(|v| v.to_str().ok()).and_then(name_from_disposition);
        let len = h.get("content-range").and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit('/').next()).and_then(|v| v.parse::<u64>().ok()).or_else(|| h.get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()));
        let ty = h.get("content-type").and_then(|v| v.to_str().ok()).map(|v| v.split(';').next().unwrap_or(v).trim().to_string());
        (disp, len, ty)
    };
    let r = a.head(url).call().map_err(|e| format!("Couldn't reach the server: {e}"))?;
    let (mut disp, mut len, mut ty) = if r.status().as_u16() < 400 { head(&r) } else { (None, None, None) };
    if r.status().as_u16() >= 400 || len.is_none() {
        if let Ok(r2) = a.get(url).header("Range", "bytes=0-0").call() {
            if r2.status().as_u16() >= 400 && r.status().as_u16() >= 400 {
                return Err(format!("The server answered {} {}", r2.status().as_u16(), r2.status().canonical_reason().unwrap_or("")));
            }
            let (d2, l2, t2) = head(&r2);
            if r2.status().as_u16() == 206 || l2.map(|l| l > 1).unwrap_or(false) {
                len = len.or(l2);
            }
            disp = disp.or(d2);
            ty = ty.or(t2);
        }
    }
    if let Some(d) = disp {
        name = d;
    }
    Ok((name, len, ty))
}

/// `fetch` saving under `want` (cleaned, made unique) instead of the server's name.
pub fn fetch_as(url: &str, dir: &Path, want: Option<&str>, progress: &mut dyn FnMut(u64, u64, &str) -> bool) -> Result<PathBuf, String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("Only http:// and https:// addresses can be downloaded.".into());
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let a = agent();
    let mut name = name_from_url(url);
    let part = dir.join(format!(".{}.rivetpart", crate::hex(&{
        use sha2::Digest;
        sha2::Sha256::digest(url.as_bytes())
    })[..16].to_string()));
    let mut total = 0u64;
    let mut attempts = 0;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        let mut req = a.get(url);
        if have > 0 {
            req = req.header("Range", &format!("bytes={have}-"));
        }
        let mut resp = match req.call() {
            Ok(r) => r,
            Err(e) => {
                attempts += 1;
                if attempts > 4 {
                    return Err(format!("Couldn't download: {e}"));
                }
                std::thread::sleep(Duration::from_secs(attempts));
                if !progress(have, total, &name) {
                    let _ = fs::remove_file(&part);
                    return Err("Cancelled".into());
                }
                continue;
            }
        };
        let status = resp.status().as_u16();
        if status >= 400 {
            let _ = fs::remove_file(&part);
            return Err(format!("The server answered {status} {}", resp.status().canonical_reason().unwrap_or("")));
        }
        if let Some(w) = want {
            name = clean(w);
        } else if let Some(d) = resp.headers().get("content-disposition").and_then(|v| v.to_str().ok()).and_then(name_from_disposition) {
            name = d;
        }
        let len = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
        let resumed = status == 206;
        let start = if resumed { have } else { 0 };
        total = len.map(|l| l + start).unwrap_or(0);
        let mut out = OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(&part).map_err(|e| e.to_string())?;
        let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
        let mut done = start;
        let r: Result<(), String> = loop {
            match reader.read(&mut buf) {
                Ok(0) => break Ok(()),
                Ok(n) => {
                    if let Err(e) = out.write_all(&buf[..n]) {
                        break Err(e.to_string());
                    }
                    done += n as u64;
                    if !progress(done, total, &name) {
                        drop(out);
                        let _ = fs::remove_file(&part);
                        return Err("Cancelled".into());
                    }
                }
                Err(e) => break Err(e.to_string()),
            }
        };
        drop(out);
        match r {
            Ok(()) if total == 0 || done >= total => {
                let target = unique(dir, &name);
                fs::rename(&part, &target).map_err(|e| e.to_string())?;
                return Ok(target);
            }
            Ok(()) | Err(_) => {
                attempts += 1;
                if attempts > 4 {
                    return Err(format!("The download stopped at {done} bytes. Try again to resume."));
                }
                std::thread::sleep(Duration::from_secs(attempts));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(name_from_url("https://example.com/files/My%20Report.pdf?x=1"), "My Report.pdf");
        assert_eq!(name_from_url("https://example.com/"), "download");
        assert_eq!(name_from_disposition("attachment; filename=\"a b.zip\""), Some("a b.zip".into()));
        assert_eq!(name_from_disposition("attachment; filename*=UTF-8''r%C3%A9sum%C3%A9.pdf"), Some("résumé.pdf".into()));
        assert_eq!(clean("a:b?.txt."), "a_b_.txt");
    }
}
