# Rivet

A fast native file manager for Windows. It's written in Rust on Win32 and Direct2D, with no
browser engine. It works offline, collects no telemetry and has no AI features.

- **Download:** the latest `Rivet-X.Y.Z-x64.msi` from [Releases](https://github.com/jeelnadaa/rivet/releases).
  It installs per user, without admin rights, and keeps itself up to date.
- **Status:** see [PROGRESS.md](PROGRESS.md) for the Explorer parity audit and what is done and what is left.

## What it does

- Explorer's model: tabs, split panes, every view mode (Details through Extra large icons),
  grouping and per-folder views, Home, This PC, Recycle Bin and Network.
- Its own interface throughout: menus, dialogs, copy progress, Settings, Properties and tooltips
  are drawn by Rivet and animated. Windows does the file work underneath.
- Explorer's shortcuts, plus a command palette (Ctrl+Shift+P).
- Fast: a folder of 100,000 files opens in about a quarter of a second. Copies of plain local
  files run in parallel on Rivet's own engine (about 14 times faster than the Shell with many
  small files) and same-drive moves are instant; links, cloud files, network shares and the
  Recycle Bin go through Windows' engine (IFileOperation). Rivet asks about conflicts itself,
  and rename, move, copy, create and delete can be undone (Ctrl+Z / Ctrl+Y).
- Third-party menu entries (7-Zip, WinRAR, ...) under "More options", Open with (Rivet's own
  app picker with Just once and Always), and drag and drop with other apps.
- A navigation pane you arrange: Desktop, Downloads, Documents, Pictures, Music and Videos
  pinned to start with (unpin any of them), pin any file or folder, and gather them into
  groups nested up to five levels. Right-click the pane, use "Add to navigation pane" on any
  item, or drag files and groups onto a group.
- A copy window like Explorer's: its own taskbar entry with progress, a speed graph, time and
  items left, pause and cancel. Closing it cancels the operations.
- Folder sizes fill in by themselves in the list.
- An app you choose with "Always" puts its icon on every file of that type.
- Optionally the default file manager: folders, drives and Win+E open in Rivet
  (Settings ▸ Windows, per user and reversible). "Show in folder" in a browser or another app
  opens Rivet with the file selected; an optional setting also catches apps that start
  File Explorer directly. A folder opened from inside a File Explorer window stays
  in that Explorer window.
- Phones, cameras and other devices appear in This PC: browse them and copy files to and from them.
- Big or slow folders show their first items while the rest is still loading.
- Instant search with filters such as `ext:pdf size:>10MB modified:week -draft`, batch rename,
  select by pattern, folder sizes, and ZIP/TAR compress and extract.
- A built-in terminal (Ctrl+\`), Git status in lists and the status bar, colour labels, tags
  and notes, folder compare and sync, automation rules, downloads from a URL, network
  locations, and plugins defined in JSON.
- Right-click menus that fit what you clicked: a drive, a folder, an image, a text file, several
  items, an entry on Home, a file inside a ZIP, the Recycle Bin or a node in the tree.
- Its own download dialog (`rivet.exe --download=<url>` or `rivet-download:` links) with the file's
  type and size, a choice of folder, free space and extract-when-done.
- Settings to open folders and Win+E in Rivet, start at sign-in, and export or import settings.
- Graphite, Daylight, OLED and high contrast themes.

## Repository

| Path | What |
|---|---|
| [`native/`](native/) | The app: Rust workspace (`app`, `crates/core`, `crates/win`, `crates/archive`, `crates/update`), WiX installer, build tools |
| [`PROGRESS.md`](PROGRESS.md) | Implementation status and parity audit |
| [`SPEC.md`](SPEC.md) | Product specification |
| [`EXPLORER-PARITY.md`](EXPLORER-PARITY.md) | Explorer behaviours to match and test |
| [`design-gpt/`](design-gpt/README.md) | Interactive design prototype ([handoff](design-gpt/DESIGN.md), [screen map](design-gpt/SCREEN-MAP.md)) |
| [`site/`](site/README.md) | Website and launch film (Cloudflare Pages) |

## Build from source

Requirements:
- Windows 10 or 11
- The Rust stable MSVC toolchain
- The Visual Studio C++ build tools
- The .NET 8+ SDK, only for the installer

```powershell
cd native
cargo run -p rivet --release            # run the app
cargo test --workspace                  # run the tests
./tools/build-msi.ps1 -Version 0.4.3    # build dist/Rivet-0.4.3-x64.msi
```

Rivet uses Satoshi when it is installed and falls back to Segoe UI Variable.

## Releases and updates

Each meaningful push to `main` bumps the version, builds the MSI on GitHub Actions (cached),
signs the update manifest and publishes a release. Installed copies check daily, verify the
Ed25519 signature and the SHA-256, and update silently. See
[native/docs/RELEASING.md](native/docs/RELEASING.md). Releases need the `RIVET_SIGNING_KEY`
repository secret.

## Design prototype

Open `design-gpt/index.html` in a browser. To get the Satoshi typeface, run
`npm run fonts --prefix design-gpt` once. It downloads the pinned, unmodified font from Fontshare;
the font itself is not redistributed in this repository.
