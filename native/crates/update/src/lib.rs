//! Auto-updater (SPEC UPD) for GitHub Releases of `jeelnadaa/rivet`.
//!
//! Every release carries `latest.json`:
//! ```json
//! { "version": "0.2.0", "notes": "...", "published": "2026-12-05",
//!   "msi": { "name": "Rivet-0.2.0-x64.msi", "url": "https://github.com/...", "sha256": "<hex>", "size": 123 },
//!   "signature": "<base64 Ed25519 signature of signed_message()>" }
//! ```
//! The app trusts a release only when the manifest signature verifies against the public key
//! compiled into the binary, and the downloaded MSI matches the signed size and SHA-256.
//! Nothing is sent but the HTTPS requests themselves: no identifiers, no telemetry.

pub mod fetch;
use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const REPO: &str = "jeelnadaa/rivet";
pub const MANIFEST_ASSET: &str = "latest.json";

/// Release-signing public key (base64, 32 bytes). The private half never enters the repository.
pub const PUBLIC_KEY_B64: &str = include_str!("../update-key.pub");

#[derive(Debug)]
pub enum Error {
    Network(String),
    NoRelease,
    BadManifest(String),
    BadSignature,
    BadDownload(String),
    Io(std::io::Error),
    Cancelled,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Network(m) => write!(f, "Couldn't reach GitHub: {m}"),
            Error::NoRelease => write!(f, "No published release was found."),
            Error::BadManifest(m) => write!(f, "The release manifest is invalid: {m}"),
            Error::BadSignature => write!(f, "The release signature did not verify. The update was not installed."),
            Error::BadDownload(m) => write!(f, "The download did not match the signed release: {m}"),
            Error::Io(e) => write!(f, "{e}"),
            Error::Cancelled => write!(f, "Cancelled"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        Error::Network(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub published: String,
    pub msi: Asset,
    pub signature: String,
}

impl Manifest {
    /// The exact bytes the release key signs. Line-based so no JSON canonicalisation is needed.
    pub fn signed_message(&self) -> Vec<u8> {
        format!("rivet-update-v1\n{}\n{}\n{}\n{}\n{}\n", self.version, self.msi.name, self.msi.url, self.msi.sha256.to_lowercase(), self.msi.size).into_bytes()
    }

    pub fn verify(&self, key: &VerifyingKey) -> Result<()> {
        let sig = base64::engine::general_purpose::STANDARD.decode(self.signature.trim()).map_err(|_| Error::BadSignature)?;
        let sig = Signature::from_slice(&sig).map_err(|_| Error::BadSignature)?;
        key.verify(&self.signed_message(), &sig).map_err(|_| Error::BadSignature)?;
        if !self.msi.url.starts_with(&format!("https://github.com/{REPO}/releases/download/")) {
            return Err(Error::BadManifest("the installer is not hosted on this project's releases".into()));
        }
        if self.msi.sha256.len() != 64 || !self.msi.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::BadManifest("sha256 is not 64 hex digits".into()));
        }
        if self.msi.name.contains(['/', '\\', ':']) || !self.msi.name.to_lowercase().ends_with(".msi") {
            return Err(Error::BadManifest("unexpected installer name".into()));
        }
        Version::parse(&self.version).ok_or_else(|| Error::BadManifest("version is not semantic".into()))?;
        Ok(())
    }
}

pub fn public_key() -> Option<VerifyingKey> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(PUBLIC_KEY_B64.trim()).ok()?;
    VerifyingKey::from_bytes(&bytes.try_into().ok()?).ok()
}

/// Minimal semantic version (major.minor.patch with optional -prerelease), enough for ordering releases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl Version {
    pub fn parse(s: &str) -> Option<Version> {
        let s = s.trim().trim_start_matches(['v', 'V']);
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p.split('+').next().unwrap_or(p).to_string())),
            None => (s.split('+').next().unwrap_or(s), None),
        };
        let mut it = core.split('.');
        let v = Version { major: it.next()?.parse().ok()?, minor: it.next().unwrap_or("0").parse().ok()?, patch: it.next().unwrap_or("0").parse().ok()?, pre };
        it.next().is_none().then_some(v)
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Version {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch).cmp(&(o.major, o.minor, o.patch)).then_with(|| match (&self.pre, &o.pre) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (Some(_), None) => std::cmp::Ordering::Less,
            (Some(a), Some(b)) => cmp_pre(a, b),
        })
    }
}

fn cmp_pre(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut x, mut y) = (a.split('.'), b.split('.'));
    loop {
        match (x.next(), y.next()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(p), Some(q)) => {
                let o = match (p.parse::<u64>(), q.parse::<u64>()) {
                    (Ok(m), Ok(n)) => m.cmp(&n),
                    (Ok(_), Err(_)) => std::cmp::Ordering::Less,
                    (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
                    _ => p.cmp(q),
                };
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
        }
    }
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(60 * 30)))
        .user_agent(format!("Rivet-Updater/{}", env!("CARGO_PKG_VERSION")))
        // Windows' own TLS stack (SChannel): no bundled certificates to go stale.
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build()
        .into()
}

/// What a check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Check {
    UpToDate { latest: String },
    Available(Manifest),
}

/// Ask GitHub for the newest release (optionally including pre-releases) and verify its manifest.
pub fn check(current: &str, include_prerelease: bool) -> Result<Check> {
    let key = public_key().ok_or_else(|| Error::BadManifest("this build has no update key".into()))?;
    let a = agent();
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=10");
    let releases: Vec<GhRelease> = a.get(&url).header("Accept", "application/vnd.github+json").call()?.body_mut().read_json()?;
    let rel = releases.into_iter().filter(|r| !r.draft && (include_prerelease || !r.prerelease)).filter(|r| Version::parse(&r.tag_name).is_some()).max_by(|a, b| Version::parse(&a.tag_name).cmp(&Version::parse(&b.tag_name))).ok_or(Error::NoRelease)?;
    let asset = rel.assets.iter().find(|x| x.name == MANIFEST_ASSET).ok_or_else(|| Error::BadManifest(format!("{} has no {MANIFEST_ASSET}", rel.tag_name)))?;
    let text = a.get(&asset.browser_download_url).call()?.body_mut().with_config().limit(256 * 1024).read_to_string()?;
    let m: Manifest = serde_json::from_str(&text).map_err(|e| Error::BadManifest(e.to_string()))?;
    m.verify(&key)?;
    decide(current, m)
}

pub fn decide(current: &str, m: Manifest) -> Result<Check> {
    let cur = Version::parse(current).ok_or_else(|| Error::BadManifest("current version unreadable".into()))?;
    let new = Version::parse(&m.version).ok_or_else(|| Error::BadManifest("version unreadable".into()))?;
    if new > cur {
        Ok(Check::Available(m))
    } else {
        Ok(Check::UpToDate { latest: m.version })
    }
}

pub fn updates_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Rivet").join("updates")
}

/// Download the installer, verifying size and SHA-256 as it streams. `progress(done, total)`
/// returns false to cancel. A previously completed, verified download is reused.
pub fn download(m: &Manifest, dir: &Path, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let target = dir.join(&m.msi.name);
    if target.exists() && sha256_file(&target)?.eq_ignore_ascii_case(&m.msi.sha256) {
        return Ok(target);
    }
    let part = dir.join(format!("{}.partial", m.msi.name));
    let mut resp = agent().get(&m.msi.url).call()?;
    let mut reader = resp.body_mut().with_config().limit(m.msi.size + 1).reader();
    let mut out = File::create(&part)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 128 * 1024];
    let mut done = 0u64;
    let r: Result<()> = (|| {
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > m.msi.size {
                return Err(Error::BadDownload("larger than the signed size".into()));
            }
            h.update(&buf[..n]);
            out.write_all(&buf[..n])?;
            if !progress(done, m.msi.size) {
                return Err(Error::Cancelled);
            }
        }
        out.flush()?;
        if done != m.msi.size {
            return Err(Error::BadDownload(format!("{done} of {} bytes", m.msi.size)));
        }
        let got = hex(&h.finalize());
        if !got.eq_ignore_ascii_case(&m.msi.sha256) {
            return Err(Error::BadDownload("SHA-256 mismatch".into()));
        }
        Ok(())
    })();
    drop(out);
    match r {
        Ok(()) => {
            let _ = fs::remove_file(&target);
            fs::rename(&part, &target)?;
            Ok(target)
        }
        Err(e) => {
            let _ = fs::remove_file(&part);
            Err(e)
        }
    }
}

pub fn sha256_file(p: &Path) -> Result<String> {
    let mut f = File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Start the per-user MSI silently, then relaunch Rivet when it finishes. The caller exits right
/// after this returns so the installer can replace the running executable.
pub fn install_and_relaunch(msi: &Path, relaunch: Option<&Path>) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    let log = msi.with_extension("log");
    // cmd waits for msiexec, then starts the new build. Paths are quoted; they come from our own folders.
    let mut script = format!("timeout /t 2 /nobreak >nul & msiexec.exe /i \"{}\" /qn /norestart /l*v \"{}\"", msi.display(), log.display());
    if let Some(r) = relaunch {
        script.push_str(&format!(" & start \"\" \"{}\" --updated", r.display()));
    }
    std::process::Command::new("cmd.exe").raw_arg(format!("/d /c \"{script}\"")).creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS).spawn()?;
    Ok(())
}

/// Remove installers left from earlier updates.
pub fn clean_old(dir: &Path, keep: &str) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy() != keep {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn manifest(version: &str) -> Manifest {
        Manifest {
            version: version.into(),
            notes: String::new(),
            published: String::new(),
            msi: Asset { name: format!("Rivet-{version}-x64.msi"), url: format!("https://github.com/{REPO}/releases/download/v{version}/Rivet-{version}-x64.msi"), sha256: "ab".repeat(32), size: 42 },
            signature: String::new(),
        }
    }

    #[test]
    fn versions() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("0.2.0") > v("0.1.9"));
        assert!(v("v1.0.0") > v("1.0.0-rc.2"));
        assert!(v("1.0.0-rc.10") > v("1.0.0-rc.2"));
        assert!(v("1.0.0-beta") > v("1.0.0-alpha.5"));
        assert_eq!(v("1.2"), v("1.2.0"));
        assert!(Version::parse("1.2.3.4").is_none());
    }

    #[test]
    fn signature_round_trip_and_tamper() {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let mut m = manifest("0.2.0");
        m.signature = base64::engine::general_purpose::STANDARD.encode(sk.sign(&m.signed_message()).to_bytes());
        assert!(m.verify(&sk.verifying_key()).is_ok());
        let mut t = m.clone();
        t.msi.sha256 = "cd".repeat(32);
        assert!(matches!(t.verify(&sk.verifying_key()), Err(Error::BadSignature)));
        let other = SigningKey::from_bytes(&[8u8; 32]);
        assert!(m.verify(&other.verifying_key()).is_err());
        assert!(matches!(decide("0.1.0", m.clone()), Ok(Check::Available(_))));
        assert!(matches!(decide("0.2.0", m), Ok(Check::UpToDate { .. })));
    }

    #[test]
    fn rejects_foreign_url() {
        let sk = SigningKey::from_bytes(&[9u8; 32]);
        let mut m = manifest("0.3.0");
        m.msi.url = "https://example.com/evil.msi".into();
        m.signature = base64::engine::general_purpose::STANDARD.encode(sk.sign(&m.signed_message()).to_bytes());
        assert!(matches!(m.verify(&sk.verifying_key()), Err(Error::BadManifest(_))));
    }

    #[test]
    fn embedded_key_parses() {
        assert!(public_key().is_some());
    }
}
