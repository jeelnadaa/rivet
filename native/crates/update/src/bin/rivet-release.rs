//! Release helper for maintainers.
//!
//!   rivet-release keygen [--force]
//!       Creates the Ed25519 update-signing key at %USERPROFILE%\.rivet\update-signing.key
//!       (outside the repository) and writes the public half to crates/update/update-key.pub.
//!   rivet-release manifest --msi <file> --version <x.y.z> [--notes <file>] [--out latest.json]
//!       Hashes the MSI and writes a signed latest.json for the GitHub release.
//!       The key is read from RIVET_SIGNING_KEY (base64) or the key file above.
//!   rivet-release verify <latest.json> [--msi <file>]
//!       Checks a manifest against the public key compiled into this build.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use rivet_update::{sha256_file, Asset, Manifest, Version, REPO};
use std::path::{Path, PathBuf};
use std::process::exit;

fn key_path() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    home.join(".rivet").join("update-signing.key")
}

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("rivet-release: {msg}");
    exit(1)
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn load_key() -> SigningKey {
    let text = match std::env::var("RIVET_SIGNING_KEY") {
        Ok(v) if !v.trim().is_empty() => v,
        _ => std::fs::read_to_string(key_path()).unwrap_or_else(|e| fail(format!("no signing key ({}): {e}", key_path().display()))),
    };
    let bytes = B64.decode(text.trim()).unwrap_or_else(|_| fail("signing key is not base64"));
    let arr: [u8; 32] = bytes.try_into().unwrap_or_else(|_| fail("signing key must be 32 bytes"));
    SigningKey::from_bytes(&arr)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("keygen") => {
            let kp = key_path();
            if kp.exists() && !args.iter().any(|a| a == "--force") {
                fail(format!("{} already exists (pass --force to replace it; old releases would stop verifying)", kp.display()));
            }
            let mut seed = [0u8; 32];
            getrandom::getrandom(&mut seed).unwrap_or_else(|e| fail(e));
            let sk = SigningKey::from_bytes(&seed);
            std::fs::create_dir_all(kp.parent().unwrap()).unwrap_or_else(|e| fail(e));
            std::fs::write(&kp, B64.encode(sk.to_bytes())).unwrap_or_else(|e| fail(e));
            let pubb = B64.encode(sk.verifying_key().to_bytes());
            let pub_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("update-key.pub");
            std::fs::write(&pub_path, &pubb).unwrap_or_else(|e| fail(e));
            println!("Private key: {} (keep it secret; add it to the release workflow as RIVET_SIGNING_KEY)", kp.display());
            println!("Public key:  {} -> {}", pub_path.display(), pubb);
        }
        Some("manifest") => {
            let msi = PathBuf::from(arg(&args, "--msi").unwrap_or_else(|| fail("--msi is required")));
            let version = arg(&args, "--version").unwrap_or_else(|| fail("--version is required"));
            if Version::parse(&version).is_none() {
                fail("version must look like 1.2.3 or 1.2.3-beta.1");
            }
            let notes = arg(&args, "--notes").map(|p| std::fs::read_to_string(p).unwrap_or_else(|e| fail(e))).unwrap_or_default();
            let out = PathBuf::from(arg(&args, "--out").unwrap_or_else(|| "latest.json".into()));
            let name = msi.file_name().unwrap_or_else(|| fail("bad msi path")).to_string_lossy().into_owned();
            let size = std::fs::metadata(&msi).unwrap_or_else(|e| fail(e)).len();
            let sha256 = sha256_file(&msi).unwrap_or_else(|e| fail(e));
            let tag = format!("v{}", version.trim_start_matches('v'));
            let mut m = Manifest {
                version: version.trim_start_matches('v').to_string(),
                notes,
                published: String::new(),
                msi: Asset { url: format!("https://github.com/{REPO}/releases/download/{tag}/{name}"), name, sha256, size },
                signature: String::new(),
            };
            let sk = load_key();
            m.signature = B64.encode(sk.sign(&m.signed_message()).to_bytes());
            m.verify(&sk.verifying_key()).unwrap_or_else(|e| fail(e));
            if rivet_update::public_key().map(|k| k != sk.verifying_key()).unwrap_or(true) {
                eprintln!("warning: this key does not match crates/update/update-key.pub compiled into the app");
            }
            std::fs::write(&out, serde_json::to_string_pretty(&m).unwrap()).unwrap_or_else(|e| fail(e));
            println!("Wrote {} for {} ({} bytes, sha256 {})", out.display(), m.msi.name, m.msi.size, m.msi.sha256);
        }
        Some("verify") => {
            let p = args.get(1).unwrap_or_else(|| fail("verify <latest.json>"));
            let m: Manifest = serde_json::from_str(&std::fs::read_to_string(p).unwrap_or_else(|e| fail(e))).unwrap_or_else(|e| fail(e));
            let key = rivet_update::public_key().unwrap_or_else(|| fail("no public key compiled in"));
            m.verify(&key).unwrap_or_else(|e| fail(e));
            if let Some(msi) = arg(&args, "--msi") {
                let got = sha256_file(Path::new(&msi)).unwrap_or_else(|e| fail(e));
                if !got.eq_ignore_ascii_case(&m.msi.sha256) {
                    fail("MSI hash does not match the manifest");
                }
            }
            println!("OK: {} {} verifies", m.version, m.msi.name);
        }
        _ => {
            eprintln!("usage: rivet-release keygen | manifest --msi <file> --version <v> [--notes f] [--out f] | verify <latest.json> [--msi f]");
            exit(2);
        }
    }
}
