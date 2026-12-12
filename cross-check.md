# Explorer cross-check

Every feature of Windows 11 File Explorer (24H2/25H2, stable channel), down to the small ones,
checked against Rivet. Rivet draws its own interface for all of them. Windows is used only
underneath: file operations, Shell handlers, thumbnails, the registry and a few system sheets
listed below.

Checked on 2026-12-11 against branch `native-app`, from the code and the running app.

**Status**
- **Done**: Rivet has it, drawn by Rivet.
- **Done (Windows)**: Rivet offers it, and the action opens a Windows sheet or dialog. These are system
  tools that Rivet deliberately does not redraw (permissions, disk tools, the app picker, UAC).
- **Alt**: Rivet covers the same need a different way. The "Rivet" column says how.
- **Partial**: part of it is there. The gap is stated.
- **Missing**: not there yet.
- **N/A**: does not apply to a separate app (for example the Explorer process itself).

---

## 1. Window and title bar

| Feature | Rivet | Status |
|---|---|---|
| Tabs in the title bar, each with folder icon and name | Own tab strip with icon, name, close button | Done |
| New tab button (+) | + button, Ctrl+T | Done |
| Tab tooltip with the full path | Tabs show the full path on hover | Done |
| Close tab with its × or middle-click | × and middle-click | Done |
| Drag tabs to reorder | Drag to reorder | Done |
| Drag a tab out to a new window | Tear-out | Done |
| Tab context menu: duplicate, close, close others, close to the right, move to new window | Own tab menu, plus Reopen closed tab | Done |
| Ctrl+Tab / Ctrl+Shift+Tab / Ctrl+1–9 | Same keys | Done |
| Minimise, maximise, close buttons | Own caption buttons | Done |
| Snap Layouts on hover over Maximise | Reports the maximise button to Windows (HTMAXBUTTON) | Done |
| Double-click the title bar to maximise or restore | Same | Done |
| Right-click the title bar for the system menu, Alt+Space | Windows system menu | Done (Windows) |
| Resize from every edge and corner | Custom hit testing on all edges | Done |
| Per-monitor DPI, mixed DPI | Per-monitor v2 | Done |
| Follows light/dark mode | System, Graphite, Daylight, OLED, High contrast | Done |
| Mica backdrop | Rivet's own solid themed surfaces | Alt |
| Window title is the folder name | Same; full path optional (see Folder Options) | Done |
| Taskbar thumbnail, Alt+Tab title | From the window title | Done |
| Taskbar progress bar while copying | Taskbar progress while jobs run (ITaskbarList3) | Done |
| Taskbar jump list (pinned and frequent folders) | Jump list with pinned and recent folders | Done |
| New window (Ctrl+N), close window (Alt+F4, Ctrl+W on last tab) | Same | Done |
| Remember size, position and maximised state | Saved in settings | Done |
| Reopen tabs from last time | "Restore tabs" setting | Done |
| Full screen (F11) | Same | Done |
| Win+E opens the file manager | Optional switch "Open folders and Win+E in Rivet" | Done |
| Another app's "Show in folder" (browser downloads, Electron apps) opens the folder with the file selected | With the switch on, Rivet is one of Windows' folder windows: an open Rivet window showing the folder selects the file, otherwise a new Rivet window opens there and selects it | Done (SHOpenFolderAndSelectItems: selected in 0.8 s with Rivet closed) |
| Apps that run `explorer.exe /select,<file>` themselves | Optional (Settings ▸ Windows, off by default): while Rivet runs, a new File Explorer window that opens with an item selected is closed once loaded and the item is shown in Rivet. Windows opened on purpose (Home, a folder, Ctrl+N) and Rivet's own "Show in File Explorer" stay in File Explorer | Done (redirected in about 1.5 s; a folder opened with `explorer.exe <folder>` stayed) |

## 2. Command bar (toolbar)

| Feature | Rivet | Status |
|---|---|---|
| New ▾: Folder | New ▾ Folder, Ctrl+Shift+N | Done |
| New ▾: Shortcut | "Shortcut to copied items" and Create shortcut | Done |
| New ▾: Text document | Same | Done |
| New ▾: Compressed (zipped) folder | Same | Done |
| New ▾: registered document types (Bitmap, Word, Excel, Rich Text, …) from ShellNew | New ▸ lists ShellNew types (Word, Excel, …) and copies the template | Done |
| Cut, Copy, Paste, Rename, Share, Delete buttons | Share is in the item menu (Windows share sheet) | Done |
| Sort ▾ by Name, Date modified, Type, Size, more columns; Ascending/Descending | Same, plus Date created, Date accessed, Attributes, Folder | Done |
| Sort ▾ Group by ▾ | Group by Name, Type, Date modified, Size, (None) | Done |
| View ▾ eight layouts | Extra large, Large, Medium, Small icons, List, Details, Tiles, Content | Done |
| View ▾ Compact view | Same | Done |
| View ▾ Show ▾ Navigation pane, Details pane, Preview pane, Item check boxes, File name extensions, Hidden items | Same, plus Status bar | Done |
| Filter (Home, by file type) | Query grammar in the search box (`kind:`, `ext:`) | Alt |
| ⋯ Undo | Undo and Redo, with the action named | Done |
| ⋯ Pin to Quick access | Same | Done |
| ⋯ Select all / Select none / Invert selection | Same, plus Select by pattern | Done |
| ⋯ Properties | Rivet's own Properties panel | Done |
| ⋯ Options (Folder Options) | Settings page | Done |
| ⋯ Map network drive / Disconnect network drive | ⋯ and This PC menu: Map network drive; drive menu: Disconnect | Done |
| ⋯ Add a network location | Own prompt (UNC, smb://, WebDAV) | Done |
| ⋯ Compress to ZIP, Copy path | Same | Done |
| Contextual: images ▸ Rotate left/right, Set as desktop background | Rotate left/right (WIC, lossless metadata) and Set as desktop background | Done |
| Contextual: drives ▸ Eject, Format, Optimize, Cleanup | Drive menu: Eject, Format, Rename drive, Disconnect (Rivet's own entries) | Done |
| Contextual: Recycle Bin ▸ Empty, Restore all, Restore selected | Banner buttons in the Recycle Bin | Done |
| Contextual: archives ▸ Extract all | Extract here, Extract to folder | Done |
| Details button (right end) toggles the details pane | Same | Done |
| Hide the command bar | "Show command bar" setting | Done |

## 3. Address bar

| Feature | Rivet | Status |
|---|---|---|
| Breadcrumbs: click a segment to go there | Same | Done |
| Chevron after each segment lists its subfolders | Same, Rivet-drawn menu | Done |
| Overflow: hidden leading segments behind « | Leading segments collapse to fit | Done |
| Click empty space to edit the path | Same | Done |
| Alt+D, Ctrl+L focus the address; F4 opens its history | Same | Done |
| History drop-down | Same | Done |
| Autocomplete while typing | Windows autocomplete on the field | Done |
| Environment variables (`%TEMP%`) | Expanded | Done |
| `shell:` names (shell:downloads, shell:startup, …) | Common names resolved; any other `shell:` path goes to the Shell | Done |
| Relative paths, `..`, forward slashes | Same | Done |
| UNC paths `\\server\share` | Same | Done |
| Typing a file path opens the file | Same | Done |
| Typing a program (`cmd`, `notepad`, `control`) runs it | Address bar runs programs (cmd, notepad, control) | Done |
| Typing a URL opens the browser | Address bar opens URLs in the browser | Done |
| Error for a bad path ("Windows can't find…") | Rivet toast with the same wording | Done |
| Folder icon at the left; drag it to make a shortcut | Icon shown; drag the breadcrumb segments as folders | Done |
| Right-click: Copy address, Copy address as text, Edit address | Breadcrumb menu: Copy address, Edit address | Done |
| Back, Forward, Up, Refresh buttons | Same | Done |
| Back/Forward history list (right-click or hold) | History menu (F4 / dropdown) | Done |
| Mouse back/forward buttons | Same | Done |

## 4. Search box

| Feature | Rivet | Status |
|---|---|---|
| Search the current folder and subfolders as you type | Incremental, cancellable | Done |
| Ctrl+E, Ctrl+F, F3 focus search | Same | Done |
| Results show a Folder column | Same | Done |
| Open file location from a result | "Show in folder" | Done |
| Esc clears the search | Same | Done |
| Advanced Query Syntax: `kind:`, `ext:`, `size:`, `date:`/`modified:`, quotes, NOT/`-` | Rivet's grammar: `ext:`, `kind:`, `size:`, `modified:`, quotes, `-exclude` | Done |
| Search options: current folder vs all subfolders | "Search subfolders" setting | Done |
| Search file contents (indexed) | Windows Search index setting | Done |
| Recent searches list | Recent searches drop down from the empty search box | Done |
| Save search | Pin the folder; searches are not saved | Missing |
| Search inside zip folders | Zip folders browse as folders; search does not enter them | Partial |
| "Searches might be slow in non-indexed locations" notice | Not needed: Rivet's own search is fast without the index | Alt |

## 5. Navigation pane

| Feature | Rivet | Status |
|---|---|---|
| Home | Same | Done |
| Gallery (photo timeline) | Missing | Missing |
| OneDrive node | OneDrive roots below Home with cloud-state badges | Done |
| Quick access: pinned and frequent folders | Desktop, Downloads, Documents, Pictures, Music and Videos pinned by default with an unpin button; files too; nested groups; frequent folders on Home | Done |
| Pin by dragging a folder onto the pane, reorder pins | Pins: Move up / Move down in the pane menu | Done |
| Desktop, Downloads, Documents, Pictures, Music, Videos | Same (known folders) | Done |
| This PC with drives | Same | Done |
| Network | Same | Done |
| Linux (WSL distributions) | Linux node lists WSL distributions | Done |
| Libraries (optional) | Libraries node (option in Settings) | Done |
| Recycle Bin (with "Show all folders") | Recycle Bin entry | Done |
| Expand chevrons, lazy loading | Same, plus files under expanded folders (setting, on by default) | Done |
| Expand to the open folder | Setting, off by default: the nearest shown parent is highlighted instead | Done |
| Ctrl+Shift+E expands the tree to the open folder | Ctrl+Shift+E | Done |
| Keyboard: arrows, Left collapses or goes to parent, Right expands, Enter opens | Same | Done |
| Numpad * expands everything under a node, numpad +/- | Numpad * / + / - | Done |
| Right-click a node: open in new tab/window, pin/unpin, properties, delete | Same | Done |
| Middle-click a node opens it in a new tab | Same | Done |
| Drop files on a node to copy or move | Same, with spring-loading | Done |
| Resize the pane with a splitter | Same | Done |
| Hide the pane | View ▸ Navigation pane, sidebar button | Done |
| Drives appear and disappear live (USB) | Device change notifications | Done |

## 6. Home

| Feature | Rivet | Status |
|---|---|---|
| Quick access folders grid | Pinned folders | Done |
| Favorites (pinned files) | Add to Favorites for files; Favorites section on Home | Done |
| Recent files | Same (from Windows' recent list) | Done |
| Remove from recent / clear history | Remove from Recent per item; Clear recent folders on Home's menu | Done |
| Privacy: show recent files, frequent folders | Same settings | Done |
| Drives with capacity bars | Drives section on Home | Done |
| Shared / Recommended (Microsoft 365 accounts) | Needs a Microsoft 365 business account | N/A |

## 7. File list (all views)

| Feature | Rivet | Status |
|---|---|---|
| Eight view modes, Ctrl+Shift+1–8 | Same keys | Done |
| Ctrl+mouse wheel resizes / cycles views | Same | Done |
| Per-folder view memory | Same | Done |
| Reset folder views to the default | Settings ▸ reset | Done |
| Natural number sort (file2 before file10) | Same | Done |
| Folders first | Same (setting) | Done |
| Thumbnails for images, video, PDF, Office | Shell thumbnails | Done |
| Always show icons, never thumbnails (option) | Setting: Always show icons, never thumbnails | Done |
| Overlay: shortcut arrow | Shortcut arrow badge | Done |
| Overlay: OneDrive/cloud states | Online-only / local / pinned badges; Always keep / Free up space | Done |
| Overlay: symbolic link / junction | Link badge on junctions and symlinks | Done |
| Compressed (blue) / encrypted (green) names in colour (option) | Setting: compressed and encrypted names in colour | Done |
| Hidden items drawn faded | Same | Done |
| Cut items drawn faded until pasted | Same | Done |
| Hover highlight, selection, focus ring | Same | Done |
| Item check boxes | Same | Done |
| Pop-up description (infotip) on hover: type, size, date, dimensions | Infotip after a short hover (type, size, date; folder size tip) | Done |
| "This folder is empty." | Same | Done |
| Type-ahead: typing letters selects the matching item | Same | Done |
| Live updates when files change | Directory watcher | Done |
| Auto-scroll while drag-selecting past the edge | Marquee auto-scrolls past the edge | Done |
| Smooth scrolling, scroll bar | Same | Done |

## 8. Details view

| Feature | Rivet | Status |
|---|---|---|
| Name, Date modified, Type, Size | Same | Done |
| More columns: Date created, Date accessed, Attributes | Same | Done |
| Folder (path) column in search results | Same | Done |
| Hundreds of property columns (Dimensions, Length, Authors, Title, Rating, Tags, …) | Missing | Missing |
| Show/hide columns from the header's right-click menu | Same | Done |
| Resize columns by dragging | Same | Done |
| Double-click a divider to fit that column | Same | Done |
| Size all columns to fit (Ctrl+Numpad +) | Same | Done |
| Reorder columns by dragging | Same | Done |
| Sort by clicking a header, click again to reverse, arrow shown | Same | Done |
| Header filter drop-downs (filter by value) | Query grammar in the search box | Alt |
| Columns shrink to fit a narrow window | Name gives up space first | Done |

## 9. Grouping

| Feature | Rivet | Status |
|---|---|---|
| Group by Name, Type, Date, Size | Same | Done |
| Date groups: Today, Yesterday, Earlier this week, Last week, … | Same | Done |
| Size groups: Tiny, Small, Medium, Large, Huge, Gigantic | Same | Done |
| Collapse/expand a group from its header | Same | Done |
| Click a group header to select its items | Click a group header to select its items | Done |
| Collapse all groups / Expand all groups | Background menu: Collapse / Expand all groups | Done |

## 10. Selection and keyboard in the list

| Feature | Rivet | Status |
|---|---|---|
| Click, Ctrl+click, Shift+click | Same | Done |
| Marquee (rubber band), Ctrl adds | Same | Done |
| Arrows, Home, End, Page Up/Down, Shift extends | Same | Done |
| Ctrl+arrows move focus, Ctrl+Space toggles | Same | Done |
| Ctrl+A, Select none, Invert selection | Same | Done |
| Selection kept after refresh and view change | Same | Done |
| Enter opens; Alt+Enter Properties; Shift+F10 / Menu key context menu | Same | Done |
| Backspace goes back | Same | Done |
| Ctrl+Enter / Ctrl+double-click opens a folder in a new window/tab | Opens in a new tab | Done |
| Single-click to open (option) | Same | Done |

## 11. Renaming and new items

| Feature | Rivet | Status |
|---|---|---|
| F2 inline rename selects the name without the extension | Same | Done |
| Tab moves on to rename the next item | Same | Done |
| Esc cancels, Enter commits | Same | Done |
| Invalid characters refused with a message | Same | Done |
| Reserved names (CON, NUL, …), trailing dots and spaces | Validated | Done |
| Changing the extension asks first | Same | Done |
| Name already exists | Rivet message | Done |
| Rename several items: "Name (1)", "Name (2)" | Same, one undo step | Done |
| Batch rename with preview (templates, find => replace) | Rivet extra | Done |
| New folder named "New folder (2)" when taken | Same | Done |
| Paste in the same folder gives "Name - Copy" | Same | Done |

## 12. Context menu

| Feature | Rivet | Status |
|---|---|---|
| Rivet-drawn menu with icons and shortcuts | Same | Done |
| Open, Open in new tab, Open in new window | Same | Done |
| Open with ▸ apps, Choose another app | Apps listed by Rivet; "Choose another app" is Rivet's own dialog: search, every installed app, Just once and Always | Built |
| Cut, Copy, Paste into folder, Rename, Delete | Same | Done |
| Copy as path, Create shortcut | Same | Done |
| Pin to Quick access | Same | Done |
| Compress to ZIP; Extract here / to folder | Same | Done |
| Open in Terminal | Same | Done |
| Properties | Rivet Properties | Done |
| Share | Share (Windows share sheet) | Done |
| Pin to Start, Send to, Print, Install (fonts), Restore previous versions, Scan with Defender, 7-Zip, … | "More options" lists every Shell and third-party entry | Done (Windows) |
| Run as administrator (programs) | Run as administrator in the item menu for programs | Done |
| Mount (ISO, VHD) | Mount for ISO and VHD | Done |
| Set as desktop background, Rotate (images) | Set as desktop background, Rotate | Done |
| Eject, Format, Rename drive (drives) | Eject, Format, Rename drive | Done |
| Background: View, Sort by, Group by, Refresh, Paste, Paste shortcut, Undo, New, Properties | Same | Done |
| Shift+right-click shows the extended menu | Same | Done |
| Menu keys, Shift+F10, Esc closes | Same | Done |
| Plugins in the menu | Rivet extra | Done |
| Colour labels, tags, notes | Rivet extra | Done |

## 13. Clipboard

| Feature | Rivet | Status |
|---|---|---|
| Cut, Copy, Paste with Explorer's formats (works with other apps) | Same | Done |
| Ctrl+Insert / Shift+Insert | Same | Done |
| Paste shortcut | Same | Done |
| Copy as path (quoted) | Same | Done |
| Cut items faded; clipboard replaced clears it | Same | Done |

## 14. Drag and drop

| Feature | Rivet | Status |
|---|---|---|
| Same drive moves, other drive copies | Same | Done |
| Ctrl copies, Shift moves, Alt makes a shortcut | Same | Done |
| Right-drag menu: Copy here, Move here, Create shortcuts here, Cancel | Rivet menu | Done |
| Drag to and from other apps | OLE drag and drop | Done |
| Drop onto folders, tree nodes, tabs, breadcrumbs, drives | Same | Done |
| Spring-loaded folders (hover opens) | Same | Done |
| Auto-scroll near the edge while dragging | Auto-scroll near the edge while dragging | Done |
| Drop label "Move to Documents" by the cursor | Drop label by the cursor (Move to / Copy to <folder>) | Done |
| Drag files onto a program file to open them with it | Missing | Missing |
| Drag a folder or file onto the navigation pane to pin it | Drop on a group or the top of the pane; groups drag into other groups | Done |

## 15. Copying, moving and deleting

| Feature | Rivet | Status |
|---|---|---|
| Progress with speed, ETA, items left | Rivet operations window (own taskbar entry, speed graph, closing cancels), plus the Transfers panel | Done |
| Pause, cancel | Same | Done |
| Several jobs at once | Same (parallel limit setting) | Done |
| Conflict: Replace, Skip, Keep both, apply to all | Rivet dialog | Done |
| Folder merge | Replace merges folders (stated in the dialog) | Done |
| "File in use" with the app's name | In-use errors name the app (Restart Manager) | Done |
| Access denied: retry as administrator (UAC) | Windows elevation prompt | Done (Windows) |
| Path too long | Error reported | Done |
| Delete to the Recycle Bin, optional confirmation | Same | Done |
| Shift+Delete deletes permanently, always confirmed | Same | Done |
| Undo / redo (Ctrl+Z / Ctrl+Y) | Same, Rivet journal | Done |
| Drives without a Recycle Bin warn that deletion is permanent | Windows reports it; Rivet shows it | Done |

## 16. Recycle Bin

| Feature | Rivet | Status |
|---|---|---|
| List with Original location and Date deleted | Same | Done |
| Restore selected / Restore all | Same | Done |
| Empty Recycle Bin (confirmed) | Rivet confirmation | Done |
| Delete permanently from the bin | Same | Done |
| Recycle Bin properties (size limit per drive) | Windows sheet | Done (Windows) |

## 17. Preview pane and details pane

| Feature | Rivet | Status |
|---|---|---|
| Preview pane toggle (Alt+P) | Same | Done |
| Details pane toggle (Alt+Shift+P) | Same | Done |
| Images and text drawn by the app | Rivet's own preview | Done |
| PDF, Word, Excel, PowerPoint, email, audio, video | Windows preview handlers hosted in Rivet's pane | Done (Windows) |
| "No preview available" | Same | Done |
| Downloaded files (Mark of the Web) not previewed | Blocked downloads are not previewed until unblocked | Done |
| Details pane: thumbnail, name, type, size, dates | Same | Done |
| Multiple selection: count and total size | Same | Done |
| Edit tags/rating in the details pane | Rivet tags and notes | Alt |
| Resize the panes | Same | Done |

## 18. Properties

| Feature | Rivet | Status |
|---|---|---|
| Icon, name, type, location, size, contains | Rivet Properties panel | Done |
| Size on disk | Size on disk | Done |
| Created, modified, accessed | Same | Done |
| Read-only and Hidden check boxes | Switches | Done |
| Advanced attributes: archive, index, compress, encrypt | Windows sheet ("Security and more…") | Done (Windows) |
| "Opens with" and Change | Open with menu | Done |
| Unblock (downloaded files) | Unblock button | Done |
| Shortcut: target, start in, Open file location | Target row and Open file location button | Done |
| Security, Details, Previous Versions, Sharing, Customize tabs | Windows sheet ("Security and more…") | Done (Windows) |
| Drive: capacity, used and free with a chart | Drive bar in Properties and on This PC | Done |
| Drive tools: check, optimise, clean up | Windows sheet | Done (Windows) |
| Several items at once | Totals for the selection | Done |

## 19. Folder Options (Rivet: Settings)

| Option | Rivet | Status |
|---|---|---|
| Open File Explorer to Home / This PC | Start location setting | Done |
| Browse folders in the same window | Same window, tabs | Done |
| Single-click / double-click to open | Same | Done |
| Show recent files / frequent folders, clear history | Same | Done |
| Always show icons, never thumbnails | Setting added | Done |
| Display file size information in folder tips | Setting added | Done |
| Display the full path in the title bar | Setting added | Done |
| Hidden files and folders | Same | Done |
| Hide empty drives | Setting added | Done |
| Hide extensions for known file types | Same | Done |
| Hide protected operating system files | Same | Done |
| Restore previous folder windows at logon | Restore tabs | Done |
| Show drive letters | Always shown | Done |
| Show encrypted or compressed NTFS files in colour | Setting added | Done |
| Show pop-up description for folder and desktop items | Setting added | Done |
| Show preview handlers in preview pane | Preview pane toggle | Done |
| Show status bar | Same | Done |
| Use check boxes to select items | Same | Done |
| When typing into list view: select the item / type into the search box | Setting: typing goes to the search box | Done |
| Navigation pane: expand to open folder, show all folders, show libraries | Settings: expand to open folder, show libraries, hide temporary folders | Done |
| Search: include system directories, compressed files, file contents | Protected-files setting, index setting | Partial |
| Reset folders / Restore defaults | Same | Done |
| Launch folder windows in a separate process | Rivet is its own process | N/A |

## 20. This PC, drives and devices

| Feature | Rivet | Status |
|---|---|---|
| Drives with label, letter, capacity bar, free space | Same | Done |
| Bar turns red when nearly full | Same | Done |
| Removable drives appear live | Same | Done |
| Eject | Drive menu: Eject | Done |
| Format | Drive menu: Format | Done |
| Rename the drive label | Drive menu: Rename drive | Done |
| BitLocker, Optimize, Disk Cleanup | "More options" / Windows sheet | Done (Windows) |
| Map network drive / Disconnect | Map network drive / Disconnect | Done |
| Mapped drives listed | Same | Done |
| Phones and cameras (MTP) | Listed in This PC and the navigation pane with capacity; browse storage and folders with names in the breadcrumbs, tab and title; copy and paste from and into the phone through Windows' engine | Done (Pixel 8 over USB: 626-photo folder listed in 0.66 s, first items after 60 ms; a 2 MB file copied in 0.25 s) |
| Other Shell locations under This PC (network locations, Wi-Fi devices) | Listed with the devices | Built |
| CD/DVD burning | "More options" | Done (Windows) |
| Mount ISO/VHD | Mount in the item menu | Done |

## 21. Network and cloud

| Feature | Rivet | Status |
|---|---|---|
| Network: computers and shares | Shell namespace | Done |
| Credentials prompt for shares | Windows prompt | Done (Windows) |
| WebDAV and `\\server\share` locations | Own prompt | Done |
| OneDrive status (cloud, available, always kept) | Cloud badges and Properties | Done |
| Always keep on this device / Free up space | Always keep / Free up space in the item menu | Done |

## 22. Keyboard shortcuts

| Shortcut | Rivet | Status |
|---|---|---|
| Ctrl+N, Ctrl+W, Ctrl+T, Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+1–9 | Same | Done |
| Ctrl+E, Ctrl+F, F3 | Same | Done |
| Alt+D, Ctrl+L, F4 | Same | Done |
| Ctrl+Shift+N | Same | Done |
| Ctrl+Shift+E (expand tree to current folder) | Ctrl+Shift+E | Done |
| Alt+P, Alt+Shift+P | Same | Done |
| Alt+Enter | Same | Done |
| Alt+Left, Alt+Right, Alt+Up, Backspace | Same | Done |
| F2, F5, F6, F11 | Same | Done |
| Shift+F10, Menu key | Same | Done |
| Ctrl+A, Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+Z, Ctrl+Y | Same | Done |
| Ctrl+D / Delete, Shift+Delete | Same | Done |
| Ctrl+Shift+C (copy as path) | Same | Done |
| Ctrl+mouse wheel, Ctrl+Shift+1–8 | Same | Done |
| Ctrl+Numpad + (size all columns to fit) | Same | Done |
| Numpad * / + / − in the tree | Numpad * / + / - | Done |
| Alt+F4 | Same | Done |
| Esc cancels the current action | Same | Done |

## 23. Accessibility and input

| Feature | Rivet | Status |
|---|---|---|
| Narrator / screen readers (UI Automation) | Own UIA provider for list, tree, tabs and controls | Done |
| High contrast | High contrast theme, follows Windows | Done |
| Text scaling | UI scale setting | Done |
| Full keyboard operation, F6 between regions | Same | Done |
| Touch: long-press for the menu, larger targets | Touch mode, long-press | Done |
| Right-to-left languages | RTL layout | Done |
| Reduce motion | Same | Done |

## 24. Stability

| Feature | Rivet | Status |
|---|---|---|
| Slow folders don't freeze the window | Listing on worker threads | Done |
| Thumbnails load in the background, cancelled when scrolled away | Same | Done |
| Folder changes from outside show up live | Directory watcher | Done |
| A crashing Shell extension doesn't take the window down | Extensions only run when "More options" is opened | Done |

---

## Missing and partial, as a work list

Built in this pass (marked Done above): taskbar progress and jump list, ShellNew types, map and
disconnect drives, image rotate and wallpaper, drive commands, Run as administrator and Mount,
programs and URLs in the address bar, overlay badges, infotips, the Folder Options switches,
size on disk / Unblock / shortcut target, OneDrive / Linux / Libraries in the pane, Ctrl+Shift+E
and numpad keys, recent searches, group selection, auto-scroll, in-use app names, Share, blocked
previews, tab tooltips, Favorites, pin order, breadcrumb menu, drop labels.

Context menus are built for what was clicked: drives, folders, files by type (Edit for text,
Install for fonts, Extract for archives, Rotate for images), several items (Rename all, no Open
with), Home entries (Unpin, Remove from Recent, Open file location), items inside a ZIP (read
only), the Recycle Bin, and each tree node (This PC, Network, Home, Recycle Bin, drives).

Still open:

1. Save search.
2. Search inside ZIP folders.
3. Gallery (photo timeline).
4. Property columns (Dimensions, Length, Authors, …).
5. Drop files onto a program to open them with it.
6. Search options for system folders and compressed files.
7. Phones and cameras beyond browsing.
