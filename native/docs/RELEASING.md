# Releasing Rivet

Releases are automatic. Every push to `main` that changes the app, crates, installer or
build config runs [`.github/workflows/release.yml`](../../.github/workflows/release.yml). The
workflow does the following:

1. It picks the next version from the latest `vX.Y.Z` tag and the commit messages since:
   - `BREAKING CHANGE`, `type!:` or `[major]` gives a major bump.
   - `feat:` or `[minor]` gives a minor bump.
   - Anything else is a patch.

   The first release uses the version in `native/Cargo.toml` (0.1.0). Put `[skip release]` in a
   commit message to push without releasing. **Actions → Release → Run workflow** forces a bump.
2. It runs the tests and builds `rivet.exe` and `Rivet-X.Y.Z-x64.msi`. Rust (`Swatinem/rust-cache`)
   and WiX/NuGet are cached between runs.
3. It signs `latest.json` with the Ed25519 update key and checks the signature.
4. It tags `vX.Y.Z` and publishes a GitHub release with the MSI and `latest.json`.

Installed copies check the releases daily, verify `latest.json` against the public key compiled
into the app (`crates/update/update-key.pub`), download the MSI, check its size and SHA-256, and
install it silently (`msiexec /qn`, per user, no UAC).

## One-time setup: the signing secret

The private key was generated on the developer machine at `%USERPROFILE%\.rivet\update-signing.key`
and is never committed. Add it to the repository as the `RIVET_SIGNING_KEY` secret:

```powershell
gh secret set RIVET_SIGNING_KEY --repo jeelnadaa/rivet --body (Get-Content "$env:USERPROFILE\.rivet\update-signing.key" -Raw).Trim()
```

Back the key file up somewhere safe. If it is lost, installed copies can no longer verify
updates. You would then have to ship a build with a new public key, which users install by hand.
Run `cargo run -p rivet-update --bin rivet-release -- keygen --force` only if you accept that.

## Building locally

```powershell
cd native
dotnet tool restore
./tools/build-msi.ps1 -Version 0.1.0              # MSI only
./tools/build-msi.ps1 -Version 0.1.0 -Manifest    # MSI and signed latest.json (uses the local key)
```

Output goes to `native/dist/`. The script also writes the version into `native/Cargo.toml`.

Requirements: the Rust stable MSVC toolchain, the Visual Studio C++ build tools and the .NET 8+ SDK
(for the WiX v5 local tool).
