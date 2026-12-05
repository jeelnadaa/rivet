# Rivet progress

Status of the native app against [SPEC.md](SPEC.md) and the
[Explorer parity audit](EXPLORER-PARITY.md). Updated 2026-12-05.

Status codes:
- **Done**: built and exercised on Windows 11 (26300), either by automated tests or by driving the real window.
- **Built**: implemented and compiling, but not yet exercised end to end.
- **Partial**: some of the behaviour exists. The gap is stated.
- **Todo**: not started.

## Architecture

Rust workspace in [`native/`](native/). It uses no web engine, collects no telemetry and has no AI features.

| Crate | Role |
|---|---|
| `rivet-core` | Platform-free logic: items, natural sort, grouping, search query grammar, selection model, history, tabs/panes, command table and shortcuts, settings (JSON), undo journal, formatting. 21 unit tests. |
| `rivet-win` | Windows layer: FindFirstFileEx listing (long paths), drives, known folders, Shell namespace (Home, This PC, Recycle Bin, Network, Libraries), IFileOperation jobs with per-item outcomes, clipboard (CF_HDROP + Preferred DropEffect), Shell context menus, OLE drag source/target, ReadDirectoryChangesW watcher, icons/thumbnails, recursive search. 10 tests, including real copy/rename/delete and a Recycle Bin round trip on temp fixtures. |
| `rivet-archive` | ZIP and TAR(.GZ) list/extract/create with zip-slip, entry-count, size and ratio limits. 3 tests. |
| `rivet-update` | GitHub Releases check, Ed25519-signed `latest.json`, streamed SHA-256 download, silent MSI hand-off. `rivet-release` CLI signs manifests. 4 tests. |
| `rivet` (app) | Win32 window, custom frame with Snap Layouts, Direct2D/DirectWrite drawing, native EDIT controls for text entry (IME, undo, autocomplete). |

Performance choices:
- Fixed local drives list synchronously, so there is no loading flash. Everything else lists on worker threads.
- Rows are virtualised.
- Icons and thumbnails load on two LIFO worker queues, so visible items come first.
- Folder sizes are calculated lazily and can be cancelled.
- Release build: fat LTO, `codegen-units = 1`, stripped. `rivet.exe` is 2.8 MB.

## Explorer parity, smallest to biggest

### Window and chrome
| Feature | Status |
|---|---|
| Custom title bar, drag, double-click maximize, Snap Layouts on hover over Maximize | Built (window renders; snap hover uses `HTMAXBUTTON`) |
| Min / max / close, resize from every edge, min size, per-monitor DPI v2 | Built |
| Dark / light / OLED / high contrast / follow system, dark menus and title bar | Built (Graphite verified) |
| Remember window placement, restore tabs (setting) | Built |
| Full screen (F11) | Built |

### Navigation
| Feature | Status |
|---|---|
| Back / Forward / Up / Refresh, Alt+arrows, Backspace, mouse X buttons | Done (Back verified, selection restored) |
| Breadcrumbs, chevron sibling menus, overflow collapse | Done (render); menus built |
| Editable address bar: Ctrl+L / Alt+D / F4, Shell autocomplete, env vars, `shell:` names, relative paths, 8.3 short names expanded | Done |
| History drop-down | Built |
| Home (Quick access + frequent folders), This PC (folders + drives with capacity bars), Recycle Bin, Network | Done (render) |
| Navigation tree: expand/collapse, lazy children, keyboard drill-in, drive arrival/removal | Partial (built; auto-reveal of the current folder in the tree is todo) |
| Type-to-select | Built |

### Tabs and windows
| Feature | Status |
|---|---|
| New tab (Ctrl+T), close (Ctrl+W, middle-click), reopen closed (Ctrl+Shift+T), Ctrl+Tab / Ctrl+1–9, duplicate | Done (new tab verified) |
| Drag to reorder tabs | Built |
| Tab context menu (duplicate, new window, close others / to the right) | Built |
| New window (Ctrl+N), open in new window | Built |
| Tab tear-out into a new window | Todo |
| Split view (two panes per tab) | Built (extra) |

### File views
| Feature | Status |
|---|---|
| Details, List, Tiles, Content, Small/Medium/Large/Extra large icons, Ctrl+wheel and Ctrl+Shift+1–8 | Done (Details, Tiles, Large icons verified) |
| Column sort (natural numeric), show/hide, resize, size-to-fit (Ctrl+Numpad +) | Done (sort verified); rest built |
| Column reorder by drag | Todo |
| Group by name/type/date/size, collapse groups, select group | Built |
| Per-folder view memory | Built |
| Hidden / protected / extensions toggles, checkboxes | Built |
| Thumbnails for images/video/documents | Done (wallpaper folder verified) |
| Status bar: count, selection size, running jobs, view switcher | Done |
| Details pane: name, type, size (folders sized lazily), dates, attributes, location | Done |
| Preview pane: text/code with encoding detection, images | Partial (no Office/PDF preview-handler hosting yet) |

### Selection
| Feature | Status |
|---|---|
| Click, Ctrl, Shift ranges, Ctrl+arrows + Space, Ctrl+A, invert, select none | Done (click verified); keyboard built |
| Marquee with auto-scroll, additive with Ctrl/Shift | Built |
| Selection kept by identity across refresh, sort and listing changes | Done (fixed a crash here during testing) |
| Select by wildcard pattern (extra) | Built |

### Naming and editing
| Feature | Status |
|---|---|
| F2 rename selects the name without the extension; Enter / Esc / click-away commit; Tab moves on to the next item | Done |
| Slow second click to rename | Built |
| Invalid characters blocked with a hint, extension-change confirmation | Built |
| Multi-item rename (Explorer's "name (n)") | Built |
| New folder (Ctrl+Shift+N) enters rename | Done |
| New text file, empty ZIP, Shell "New" handlers | Built |
| Batch rename with live preview (extra) | Built |

### Clipboard and drag and drop
| Feature | Status |
|---|---|
| Cut / copy / paste with Explorer's formats, "- Copy" naming, cut ghosting | Done (copy/paste verified) |
| Paste shortcut, copy as path, create shortcut | Built |
| Drag out to other apps and drop in from them, drop on folders, tree, tabs and breadcrumbs, with Shell drop targets for effect negotiation | Built |
| Hover-to-open folders while dragging | Todo |

### Context menus and Shell
| Feature | Status |
|---|---|
| Item, multi-item and background menus merge Rivet's commands with the Shell menu (Open with, Send to, third-party handlers); Shift for extended verbs | Built |
| Properties (single and multiple items), Open with, open terminal here, show in File Explorer | Built |
| Recycle Bin: restore selected / all, empty, original location column | Done (restore verified) |

### Transfers
| Feature | Status |
|---|---|
| Copy / move / recycle / delete through IFileOperation, with Windows' own conflict and elevation dialogs | Done (copy, recycle verified) |
| Jobs flyout with progress, pause, cancel; parallel jobs | Built |
| Permanent delete (Shift+Del) with confirmation | Built |
| Undo / redo journal (Ctrl+Z / Ctrl+Y) for rename, move, copy, create, recycle | Done (recycle undo + redo verified) |

### Search
| Feature | Status |
|---|---|
| Incremental search in the current folder and subfolders, with a Folder column | Built |
| Query grammar: words, wildcards, quotes, `-exclude`, `ext:`, `kind:`, `size:`, `modified:` | Done (unit tests) |
| Windows Search index provider | Todo |

### Archives (extra, SPEC §7)
| Feature | Status |
|---|---|
| Browse ZIP through the Shell, Compress to ZIP, Extract here / to folder, TAR/TAR.GZ, zip-slip and bomb limits | Partial (library tested; app wiring built; 7z/RAR todo) |

### Accessibility and input
| Feature | Status |
|---|---|
| Full keyboard operation, focus ring, Tab between regions | Built |
| Screen reader (UI Automation provider for the custom-drawn list, tree and tabs) | **Todo**. Narrator can read the native text fields but not the file list yet. This is the biggest parity gap. |
| High contrast theme | Built |
| RTL layout, touch-specific targets | Todo |

## Beyond Explorer (extras)
| Feature | Status |
|---|---|
| Command palette (Ctrl+Shift+P / Ctrl+K) with ranked results, commands, settings and paths | Done |
| Settings overlay (24 options), keyboard shortcut sheet, About | Built |
| Folder size calculation, "size folders here" | Built |
| Split panes, OLED theme, pastel folder colours | Built |

## SPEC sections not started
- Download manager (§8)
- Universal Quick Look previews beyond text and images (§9)
- Storage treemap and duplicate finder (§10)
- Tags, sync and automation (§11)
- Embedded ConPTY terminal and Git status (§12). The external terminal launch is done.
- Remote providers beyond what the Shell namespace gives (§13)
- Plugins (§14)
- Default file manager / Win+E routing (§15). "Open in Rivet" on folders and drives is done.

## Installer, updates and releases
| Item | Status |
|---|---|
| Per-user WiX v5 MSI: no admin, `%LOCALAPPDATA%\Programs\Rivet`, Start menu, App Paths, "Open in Rivet" on folders/drives, launches after an interactive install | Done (silent install, major upgrade 0.1.0 → 0.1.1 and clean uninstall verified) |
| Auto-updater: daily check of GitHub Releases, Ed25519 signature + SHA-256 + size check, background download, "Restart now" banner, installs on exit if postponed, off switch in settings | Built. Check/verify logic is unit-tested; the live path needs the first GitHub release. |
| CI: every meaningful push to `main` bumps the version (patch; `feat:` = minor; `BREAKING CHANGE`/`!:` = major), tests, builds with Rust and WiX caches, signs `latest.json`, tags and publishes the release | Built ([workflow](.github/workflows/release.yml)). Needs the `RIVET_SIGNING_KEY` secret. |
| Code signing (Authenticode) | Todo, by decision: builds ship unsigned for now, so SmartScreen will warn. |

## Known issues
- Building `rivet` gives 14 warnings for unused code (fields reserved for planned features).
