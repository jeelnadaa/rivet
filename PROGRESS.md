# Rivet progress

Status of the native app against [SPEC.md](SPEC.md) and the
[Explorer parity audit](EXPLORER-PARITY.md) and the feature-by-feature [cross-check](cross-check.md). Updated 2026-12-12.

Status codes:
- **Done**: built and exercised on Windows 11 (26300), by automated tests or by driving the real window.
- **Built**: implemented and compiling, not yet exercised end to end.
- **Partial**: some of the behaviour exists. The gap is stated.
- **Todo**: not started.

Design rule (from the owner, 2026-12-05): everything the user sees is Rivet's own and fast. Windows
is used as a backend (file operations, Shell handlers, associations), never for UI, except where
noted under "Windows UI that remains".

## Architecture

Rust workspace in [`native/`](native/). No web engine, no telemetry, no AI features.

| Crate | Role |
|---|---|
| `rivet-core` | Platform-free logic: items, natural sort, grouping, search grammar, selection, history, tabs/panes, commands and shortcuts, settings, undo journal, formatting, labels (colour/tags/notes), folder compare, automation rules, plugins, Git status parsing, a VT100/xterm screen. 29 tests. |
| `rivet-win` | Windows layer: listing (long paths), drives, known folders, Shell namespace, IFileOperation jobs (always without Windows UI), clipboard, Shell menu extras, OLE drag and drop, change watcher, icons/thumbnails, search (walk and Windows Search index), ConPTY, Git, registry integration. 12 tests. |
| `rivet-archive` | ZIP and TAR(.GZ) list/extract/create with zip-slip and bomb limits. 4 tests. |
| `rivet-update` | Signed GitHub Releases updater and the resumable URL downloader. 5 tests. |
| `rivet` (app) | Win32 window, custom frame, Direct2D/DirectWrite drawing of every surface: lists, menus, dialogs, progress, settings, properties, terminal, tooltips. 1 test. |

Performance: virtualised rows, worker-thread listing, LIFO icon queues, lazy cancellable folder
sizes, animation timers that run only while something moves. Release build: fat LTO,
`codegen-units = 1`, stripped, 3.8 MB, no compiler warnings.

## Rivet's own UI (replacing Windows')

| Surface | Status |
|---|---|
| Context menus for items, the background, tabs, sidebar and breadcrumbs: Rivet-drawn, icons, submenus, keyboard, animated reveal; rows shrink to fit short windows | Done |
| Shell extensions (7-Zip, WinRAR, Defender, ...) under "More options", read from IContextMenu after the menu is up | Done |
| "Open with" list from the system's handlers, drawn by Rivet | Done |
| "Choose another app": Rivet's own dialog with search, icons, the Windows default, recommended apps, every installed app, keyboard, and **Just once / Always** (Always is remembered per extension in Rivet) | Built (compiles; app list measured at 0.6 s warm) |
| Context menus: the Windows part (7-Zip, WinRAR, Git, ...) is built on its own thread and warmed at startup, so the first right-click never waits for extensions to load | Done (window stall on the first right-click: 12 ms, was 577 ms) |
| Scroll bars on every scrolling area (file list both ways, navigation pane, Settings, Open with, terminal history): thin at rest, wider on hover, draggable, click the track to page | Built |
| Resize lines (navigation pane, details pane, columns, terminal) show an accent line on hover and a thicker line with a grip while held | Done (checked while dragging the pane edge) |
| Motion pass: one speed setting for every animation (a bit slower than before), tabs grow in and the active tab slides, the open folder's highlight slides in the tree, chevrons turn, new tree rows fade in, toggles slide, toasts slide and fade, selection fades | Built |
| Plugins in the menus and palette | Done |
| Dialogs: confirmations, file conflicts (Replace / Keep both / Skip / Cancel), errors, Recycle Bin empty | Done (conflict "Keep both" verified) |
| Copy/move progress cards with ETA, pause and cancel; Transfers panel | Done (6,000-file copy verified, no Windows dialog) |
| Settings page with sections and live preview | Done |
| Properties panel: type, path (click to copy), size and contents counted in the background, dates, Read-only and Hidden switches, drive usage | Done (folder of 6,000 files and the Hidden switch verified) |
| Tooltips for icon buttons, with shortcuts | Done |
| Built-in terminal | Done |

### Windows UI that remains
- "Security and more..." in Properties opens the Windows property sheet (permissions, versions, details tab).
- Windows-wide default apps are changed in Windows Settings (the Open with dialog links there); Rivet's "Always" applies inside Rivet.
- Elevation (UAC) prompts and credential prompts for network shares come from Windows.
- Drag images while dragging are drawn by the Shell's drag helper.

## Explorer parity, smallest to biggest

### Window and chrome
| Feature | Status |
|---|---|
| Custom title bar, Snap Layouts on Maximize, resize from every edge, per-monitor DPI | Built |
| Graphite / Daylight / OLED / high contrast / follow system | Done |
| Remember window placement and tabs, full screen (F11) | Built |
| Animations: menu reveal, dialogs scale in, page/overlay fades, sidebar slide, hover fades, folder change fade; all off with Reduce motion | Done |

### Navigation
| Feature | Status |
|---|---|
| Back / Forward / Up / Refresh, Alt+arrows, Backspace, mouse X buttons | Done |
| Breadcrumbs with sibling menus; editable address bar with autocomplete, env vars, `shell:` names | Done |
| Home: pinned, frequent and recent folders, recent files, drives with capacity bars | Done |
| This PC, Recycle Bin (restore, empty, original location), Network | Done |
| Navigation tree: expand/collapse, lazy children, reveal the open folder, collapsible sidebar (button) | Done |
| Drag sidebar entries and breadcrumbs as folders | Done |
| Add a network location: `\\server\share`, `smb://`, WebDAV `https://` | Built (failure path exercised) |

### Tabs and windows
| Feature | Status |
|---|---|
| New / close / reopen tabs, Ctrl+Tab, Ctrl+1–9, duplicate, reorder by drag, tear out | Done (new tab), rest built |
| Split view; compare and sync the two panes | Done |

### File views
| Feature | Status |
|---|---|
| Details, List, Tiles, Content, four icon sizes, Ctrl+wheel | Done |
| Sort, column show/hide/resize/reorder, size to fit | Done (sort), rest built |
| Group by, per-folder view memory, hidden/protected/extensions toggles, check boxes | Done |
| Thumbnails | Done |
| Status bar: counts, selection size, jobs, Git branch, terminal and view switches | Done |
| Details pane and Preview pane (text, images, hosted preview handlers) | Done (text, images) |
| Colour labels, tags and notes shown in lists and the details pane | Done |
| Git state per file in Details | Done |

### Selection, naming, clipboard
| Feature | Status |
|---|---|
| Click / Ctrl / Shift / marquee / keyboard selection; kept across refresh | Done |
| F2 rename, new folder, new text file, batch rename with preview | Done |
| Cut / copy / paste with Explorer's formats, copy as path, create shortcut | Done |
| Drag and drop with other apps; drops on folders handled by Rivet's transfer engine; right-drag menu | Done |

### Transfers
| Feature | Status |
|---|---|
| Copy / move / recycle / delete via IFileOperation without Windows UI; conflicts asked by Rivet first | Done |
| Operations window like Explorer's: its own window and taskbar entry, centred on the screen, percent in the title, speed graph, name, time and items left, pause and cancel per job, More / Fewer details; closing it cancels all operations (setting, on by default) | Done (4 GB copy: paused with no new files, resumed; closing stopped it) |
| Undo / redo journal | Done |
| Download from URL: resumable, progress, pause, cancel, clipboard pickup | Done |

### Search
| Feature | Status |
|---|---|
| Incremental search in folder and subfolders with a Folder column | Done |
| Query grammar: `ext:`, `kind:`, `size:`, `modified:`, quotes, `-exclude` | Done (unit tests) |
| Windows Search index (file contents) | Built (setting) |

### Accessibility and input
| Feature | Status |
|---|---|
| Full keyboard operation and focus ring | Built |
| UI Automation provider for the drawn list, tree, tabs and controls | Built |
| High contrast, RTL layout, touch mode | Built |

## Beyond Explorer
| Feature | Status |
|---|---|
| Command palette with commands, settings, plugins and paths | Done |
| Built-in terminal (Ctrl+\`): your shell under ConPTY, colours, scrollback, paste, resize, cd to the open folder | Done |
| Git branch, ahead/behind and change count in the status bar | Done |
| Colour labels, tags, notes (follow moves and copies) | Done |
| Folder compare and two-way sync | Done |
| Automation rules: watch a folder, move/copy/tag/colour new files by pattern | Done (tag and move rules verified) |
| Plugins: JSON actions in the plugins folder, `{path}`, `{paths}`, `{folder}`, `{name}`, per type, wait-and-refresh | Done (Notepad example verified) |
| Storage treemap and duplicate finder (recycle the marked copies, with undo) | Done |
| Archives: ZIP/TAR create and extract; 7z/RAR through installed tools | Partial (7z/RAR need an installed handler) |
| Context menus built for what was clicked: drives, folders, files by type, several items, Home entries, ZIP contents, Recycle Bin, each tree node | Done (checked in the window) |
| Download dialog: name, type and size from the server, destination chips, free space, extract when done, Mark of the Web | Done |
| `rivet-download:` links and `--download=<url>` open the download dialog | Done (setting turns the link type on and off) |
| Start Rivet minimized when the user signs in | Done (Run key added and removed in testing) |
| Export and import settings | Done (export checked) |
| Copy folder tree as text | Done |
| Hide temporary folders (*.tmp, ~, random names) in the navigation pane | Done (setting, on by default) |
| Files in the navigation pane under expanded folders, with their icons (setting, on by default; off shows folders only) | Done (checked in the window) |
| A single click on a tree row opens it, even if the rows moved while the button was down | Done |
| Navigation pane: "Add a file or folder" (any path, files included); your own groups (new, rename, reorder, remove; Move to group on any pinned item; add straight into a group) | Done (a folder and a file added to a new group in the window) |
| Groups inside groups, up to five levels; right-click the empty pane for Add / New group / Add the open folder; "Add to navigation pane ▸" on every file and folder, with every group and sub-group listed | Done (sub-group made and a file added to it from the list menu, in the window) |
| Drag a group onto another group or onto "Add a file or folder" (the top); drag files from the list onto a group to pin them there | Done (group dragged out and back in; a file dropped on a group with a real mouse drag) |
| Clicking a pinned file in the pane opens its folder with the file selected; double-click opens the file | Done (checked in the window) |
| Explorer's Quick access folders (Desktop, Downloads, Documents, Pictures, Music, Videos) pinned on first run, with Windows' icons and an unpin button on the right | Done (Gallery is not built) |
| Navigation pane follows the open folder without expanding: the nearest shown parent (a drive, a pin) is highlighted, and expanding moves the highlight one level down. "Expand navigation pane to the open folder" is now off by default | Done (checked on D:) |
| Crash note: a panic writes `crash.log` next to the settings | Built |
| New logo, "Pinned R": an R drawn in one stroke with a rivet in its bowl. App icon at 16 to 256 px (a heavier cut at 24 px and below), installer, Settings ▸ About, site and favicon. Masters in `brand/` | Done (exe icon and About page checked) |
| Speed: a folder of 100,000 files lists, sorts and paints in about 250 ms (NTFS needs ~90 ms of that); sort keys are built once per item | Done (measured with RIVET_PERF) |
| Speed: Rivet's own copy, move and permanent delete for plain local files (parallel CopyFileExW, rename for same-drive moves); links, cloud files, network and ZIP go to IFileOperation | Done. 10,000 files + 384 MB: copy 5.4 s vs 73.9 s with the Shell, move 11 ms vs 337 ms, delete 1.7 s vs 4.8 s |
| Watched folders re-list on a worker; changes during a re-list fold into one more pass | Done (40 files into a 100k folder: longest stall 125 ms) |
| Open folders and Win+E in Rivet (per user, reversible) | Done. Turned on and off in testing: a drive opened in Rivet, and turning it off kept the installer's "Open in Rivet" entry. |
| "Show in folder" from other apps selects the file in Rivet (Rivet registers as a Shell folder window: IWebBrowser2, IShellFolderViewDual, IShellView::SelectItem) | Done. Tested with SHOpenFolderAndSelectItems with Rivet open on the folder and with Rivet closed (0.8 s). `explorer.exe /select` from other apps: optional redirect (off by default) while Rivet runs, tested. |
| Phones and other devices in This PC (MTP over USB, network locations): list, browse, copy and paste | Done with a Pixel 8. Copies go through IFileOperation; MTP sets the speed. |
| Folders show their first items while the rest is still loading (every 4096 items on disk, every batch of 32 for Shell locations such as phones) | Built |
| Folders opened from inside File Explorer stay in Explorer: Rivet's default verb hands the folder back to the Explorer window in front and exits. The verb is a plain "Open", never hidden, so Explorer never falls back to another app's entry (such as VLC's "Play") | Done (Explorer window navigated, Rivet exited; old installs are migrated) |
| Folder sizes in the list fill in without a click (three workers, cancelled when you leave the folder) | Done (checked on D:\Working-Projects) |
| An extension set to "Always" open with an app shows that app's icon on its files | Done (.txt with VLC, in the window) |

## Not done
- Remote providers that need their own protocol stack (SFTP, S3). Only Windows-reachable shares and WebDAV are supported.

## Installer, updates and releases
| Item | Status |
|---|---|
| Per-user WiX MSI (no admin), Start menu, App Paths, "Open in Rivet" on folders and drives | Done |
| Auto-updater: daily check, Ed25519 signature + SHA-256, background download, restart banner | Built (logic tested; live path needs the first release) |
| CI: meaningful pushes to `main` bump the version, test, build with caches, sign and publish | Built ([workflow](.github/workflows/release.yml)). `RIVET_SIGNING_KEY` secret is set. |
| Code signing (Authenticode) | Todo, by decision |
