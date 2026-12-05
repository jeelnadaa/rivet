# Rivet — final design candidate

Status: **Draft until owner visual sign-off**. Date: 2026-12-04. Deliverable: interactive app design and native implementation handoff. Source of product requirements: root SPEC.md. Owner direction: bold studio tool, all-out motion, app-focused, no sound.

## Concept

**An architect's material library: graphite shelves, tactile folder objects, luminous indexing tabs.**

Mood: capable, tactile, composed. Anti-words: corporate, chaotic.

Industrial Studio is an off-catalogue direction. Native file-manager conventions anchor navigation, selection, shortcuts, and operation semantics. Dimensional pastel folders and bracketed lime selection provide the identity. Work surfaces remain quiet; there are no decorative ambient loops, marketing metrics, or AI features.

Alternative direction tiles are rendered inside Design system: Drafting room (blue-grey, mono, ruled), Paper archive (paper/serif/editorial), Industrial Studio (graphite/sculpted/expressive). The owner selected bold studio before implementation.

## Foundations

All tokens live in styles.css `@layer base`. Semantic roles are shared by every tool.

| Role | Graphite | Daylight |
|---|---|---|
| Workspace | #1D1F1D | #F5F5EF |
| Sidebar | #191B19 | #EAECE3 |
| Panel | #242624 | #FFFEF8 |
| Raised | #2C2E2B | #E9ECDF |
| Border | #3A3D37 | #C7CCBD |
| Text | #F2F3ED | #252B21 |
| Secondary text | #AFB3A8 | #525E48 |
| Muted metadata | #92998B | #5E6956 |
| Action / focus | #D5F28A | #465E20 |
| On action | #23291A | #FFFFFF |
| Selection surface | #343E29 | #DCE7C6 |
| Lavender | #C6B9EC | #604B8A |

Additional modes: OLED uses near-black surfaces; High contrast uses black/white/yellow with explicit outlines. Forced-colors system preferences remain functional.

The palette was seeded from lime material labels and warm graphite through DENT's palette tool. Values were refined toward neutral work surfaces. Light action fill is darkened for readable text. Folder category colors are decorative, never the only indication of type or state.

### Typography

- Windows: Satoshi Variable → Segoe UI Variable Text → Segoe UI → sans-serif. Source code and paths: Consolas → Courier New → monospace.
- Base 16px expressed through rem descendants; ordinary file text ≈13.3px, navigation ≈14px, modal labels ≈12.8px. Headings 30–42px according to width.
- Tight display tracking; tabular numerals for sizes/times/progress. Names remain copyable text, never canvas.
- The owner explicitly selected Satoshi. Its original variable WOFF2 is embedded locally under the retained official ITF FFL v2.0, with Windows fallback for IME/language coverage. Fonts are not modified, subset, converted or offered as a separate font library.

### Geometry and layout

- 216px sidebar, 52px title/tab bar, one compact navigation/search row, file work surface and optional 272px inspector. No persistent status strip or duplicate command row.
- 18px default panel radius (adjustable 8–26px); 12px default control radius; 16–32px section rhythm. Compact details rows remain appropriate for a pointer-driven desktop tool.
- At ≤1000px the inspector yields to the work surface. At ≤760px navigation becomes an icon rail. Main region scrolls independently. Toolbars/category strips scroll where needed. Tables preserve name/location and hide secondary columns.
- Minimum reviewed width: 320px. Compact views are resizing fallbacks for a Windows app, not a promise of a mobile product.

## Component contracts

| Component | States / behavior |
|---|---|
| Buttons | Rest, hover, pressed, keyboard focus, disabled, primary/secondary/destructive |
| File row/card | Unselected, selected, multiple selected, focused, context menu, unavailable |
| Folder object | Rest, paper lift/front tilt on hover, press feedback, category color |
| Tab | Active/inactive, close, add, native drag reorder; location per tab |
| Pane | 1–4, active frame, independent path, selection context, cross-pane copy sample |
| Inspector | File metadata, preview, tags, availability, activity, close/open |
| Modal | Native dialog, labeled title, safe destructive autofocus, scrollable body/fixed actions, Escape, unsaved-edits guard |
| Command palette | Search, filtered/no-results list, arrow navigation, Enter action, Escape |
| Job | Queued/preparing/running/paused/attention/retrying/completed/failed/canceled/interrupted design model |
| Feedback | Inline validation, status banner, actionable error, persistent modal, dismissible toast/live announcement |
| Form surfaces | Native inputs/selects/checkboxes/radios/ranges, switch, file input, focus, validity, error message |
| Storage | Proportional sample treemap, text/table alternative, unknown/skipped data, exact cleanup paths |

Every icon-only control has an accessible name. Selected rows expose checkbox/pressed state. Color is supplemented by labels, borders, icons, and selection marks. Context actions also exist through visible toolbar/palette controls.

### Built-in surfaces

Match the design: selection, caret, placeholder, fields, file-button, progress bars, switches, checkbox/radio accent, scrollbar thumb/track, dialog backdrop, tooltip appearance, range track/thumb, autofill. OS select picker behavior is deliberately retained with color-scheme and themed field surfaces for keyboard/IME reliability. Scrollbar width remains auto. Touch rail buttons are 44px; compact desktop pointer controls are at least 24px where applicable.

## Interaction and safety

- Selection reconciles to the active folder/filter/pane. Empty views disable file actions. Ctrl/Shift/check boxes and Ctrl+A support multi-selection. Batch preview and apply use the same selected set.
- New folder/rename validate Windows names and sample collisions. Recycle is the default; Undo/Recycle Bin restore are exposed. Permanent deletion lists exact paths and consequences.
- Conflict: keep both recommended; replace/skip available; apply only to matching conflicts. Cross-volume work stages/validates before source removal in the native implementation.
- Archive dialogs expose supported settings without claiming unsupported encryption/RAR writing. Safety errors include traversal, missing volumes, wrong password, and expansion/resource limits.
- Downloads show unknown size/ETA honestly. Authentication-sensitive transfers remain browser-managed. Changed validators restart safely. Never auto-run content.
- Sync: dry-run review, keep-both conflict resolution, deletion propagation off, empty/disconnected-source guard. Sync is not described as backup.
- Rules are deterministic and saved disabled; previews/logs are visible. No shell execution by default.
- Remote providers opt in; key verification and OAuth boundaries are explicit. Credentials belong in native Windows security storage.
- Plugins show origin/capability/compatibility and revoke/safe-mode paths. Previewers are read-only, resource-bounded, no remote resources/scripts/macros.
- Default-manager routing is opt-in with documented limits and rollback. Desktop, taskbar, logon shell, and unrelated registry values remain Windows-owned.

## Native implementation handoff

Keep the SPEC.md architecture: Rust + Win32/Direct2D/DirectWrite/DirectComposition. This browser code is a design reference only. Translate semantic token roles rather than copying CSS mechanics into Rust.

| Browser reference | Native implementation requirement |
|---|---|
| CSS folder art/icons | Cache vector geometry or rasterize at target DPI; native file icons for actual types |
| DOM tables/sample list | Virtualized visible rows; stable item IDs; incremental metadata; no I/O on UI thread |
| CSS transitions | Compositor-only transforms/opacity; scale to refresh rate; no blocking operations |
| Native HTML dialog | Owned native modal window/UIA dialog; correct focus return and Narrator announcement |
| File selection | Windows keyboard/clipboard/drag-drop semantics; Shell capabilities and raw UTF-16 fidelity |
| Theme preference | System/high-contrast/text-scaling notifications, Windows 10 fallback for Mica |
| State fixtures | Persisted job state machine and real journal reconciliation; never fake progress |
| Preview hosts | Audited restricted/isolated process; enforce memory/CPU limits and handler compatibility |

Do not port the browser renderer as the primary app UI. Native performance, filesystem correctness, APIs, Shell extensions, codec capability and release guarantees are not proven by this prototype.

## Motion

See MOTION.md. Motion accentuates object continuity and action feedback. Hover/tap, pane/view changes, dialogs, command search, selection, inspector, progress, tab drag, and completion each have distinct treatment. No autoplay sound; no decorative indefinite animation.

## Web platform

MWG offline snapshot consulted before implementation: `dialog`, `motion`, `responsive-design`, `browser-ui-theming`, `validate-input-after-interaction`, `animate-to-from-top-layer`, `same-document-transitions`.

Review target: current Microsoft Edge/Chromium. Native dialog/showModal handles focus/inert/Escape. Newer transitions are progressive enhancements; browsers without View Transitions update immediately. Where overlay exit transitions are unsupported, close waits for finite element animations. Reduced motion uses per-effect opt-in, not a global reset. No runtime dependencies or remote resources.

## Decision log

| Decision | Choice | Reason | Source |
|---|---|---|---|
| Scope | Interactive prototype + native handoff | User requested final design in separate folder | User |
| Direction | Industrial Studio | Bold tool, tactile file objects, quiet working plane | User + agent judgment |
| Signature | Soft sculpted folder papers + lime index marks | Distinctive without disrupting familiar file workflows | Agent judgment / DENT creative direction |
| Palette | Graphite/lime/lavender with accessible light actions | Material-library concept; checked contrast | DENT palette tool + refinement |
| Type | Satoshi Variable with Windows fallback | Owner direction; local loading; retain glyph coverage | User + official Fontshare license |
| Dialogs | Native dialog and guarded forms | Focus, keyboard, Escape, recovery | MWG dialog / forms |
| Animation | CSS/compositor + progressive view transitions | Small bundle, predictable motion | DENT motion + MWG motion |
| Data | Explicit sample fixtures | Design review never implies real file work | DENT honesty + user scope |
| Native APIs | Reference surfaces and explicit fallbacks | Browser design cannot prove native integration | SPEC.md + agent judgment |
| Media | Original code artwork; no sound | Offline, coherent, no licensing ambiguity | User + DENT assets |

## All-out capability closeout

| Capability | Final disposition |
|---|---|
| Creative directions | Included: three rendered tiles; studio selected by owner |
| Expressive typography | Included: workspace titles and poster artwork |
| Copy | Included: concrete actions, exact recovery consequences |
| Surfaces | Included: shared theme tokens and native controls; OS picker exception documented |
| Motion | Included: M01–M13 in MOTION.md |
| Motion-graphics marketing moment | N/A: desktop utility, no marketing hero |
| Assets | Included: original app icon, folders, poster, document, media/model samples |
| 3D real-time | N/A: no 3D product experience requested; static preview renderer specimen included |
| Sound / narration / launch video | Declined by owner: app focus, no sound |
| Brand | Included: configurable Rivet working-name system and original symbol |
| Responsive / themes | Included: 320–1920 layouts, light/dark/OLED/contrast |
| Accessibility | Included: automated checks, keyboard recovery, contrast, reduced motion; native AT verification pending implementation |
| Independent review | Included: fresh-context visual, UX, engineering reviews; see REVIEW.md |
| Score / improvement | Included: two rounds of review fixes; see SCORECARD.md |
| Handoff | Included: source, screenshots, screen map, motion, reviews, licenses |
| Social/OG marketing set | N/A: local desktop app design, no public landing page |

## Changelog

2026-12-04: Built full suite and revised as Rivet: local Satoshi, softer surfaces, detailed Explorer actions, editable bindings, shared block layout previews, plugin customization and GitHub updater design. Independent rechecks and browser matrix pass; no backend started.


## Owner revision — Rivet interaction system (2026-12-04)

This section supersedes the original keyboard/layout/typography limitations in the first draft. The name is Rivet, Satoshi is loaded locally, and softer 18/12px panel/control radii apply across menus, folders and dialogs. Customization previews radius, accent, icon size and activation policy.

The prototype now has 20 screens and 75 dialogs. File/folder/drive/background/tab/navigation-node menus include nested Open with/New/Send to and terminal profiles, plus supported font/package Install review. Mouse selection does not destroy double-click targets. Enter and keyboard context menus respect focused controls rather than stale file selection. No installer, shell, service or updater executes.

Keybindings share a stable-ID registry, can be typed/recorded/cleared/reset/imported/exported, reject conflicts, persist, update dispatch/hints, and work for global commands from inputs. Open with carries the chosen app. Terminal profiles retain directory and profile choices. Plugin settings, enabled flags and permission selections are independently persisted per plugin; disabled panels retain layout coordinates.

Layout editor uses named Explorer/Focus/Dual/Studio/Developer presets, a block library, pointer movement/resizing, keyboard numeric/arrow controls, snapping/overlap recovery, undo/cancel/save/import/export/reset. Files and Inspector preview/apply use shared renderers; desktop grid rows are 70px plus 10px gaps. Compact previews/applied layouts stack at usable container thresholds without changing saved grid positions. Imported layouts validate known IDs, bounds, non-overlap and one minimum-size Files block.

Updater design source: jeelnadaa/rivet, configured from the owner's repository URL. Settings distinguish automatic metadata checks from download/install/restart approval. Never/checking/current/available/no-release/offline/rate-limit/error/verifying/blocked/restart states are explicit design fixtures. API trust, signature/rollback, job persistence and real scheduling remain native implementation requirements in SPEC UPD-01–05. No backend or GitHub polling was added.

Source: REVISION-PLAN.md, root SPEC.md EXP-07–09/UX-04–09/PL-01/UPD-01–05. Verification: qa/rivet-revision-report.json and independent revision review below. Satoshi provenance/license: assets/fonts/FFL.txt and LICENSES.md.


## Minimal shell refinement

The shell uses only the rivet wordmark: no R badge or Studio suffix. The persistent bottom status strip, top sample-data banner and duplicate action row are removed. A single navigation row provides Back/Forward/Up, clickable breadcrumbs, Search and More. Nested menus retain New, file actions, View/Sort, terminals, workspace/layout tools, bindings, plugins, state examples and help. Navigation history stores folder/path/view snapshots, so Back works between folders on the same screen.

The public repository carries Satoshi's license, provenance and `npm run fonts` setup. The original font binary stays local rather than being independently redistributed through GitHub. Run setup once after cloning, then open index.html offline. No backend is required or started.


## Customizable file action bar and switch refinement

File browsing surfaces have a compact action row below the navigation controls. The default Explorer preset keeps New, clipboard, Rename, Recycle, Sort and View near the files. **More → Customize toolbar** and **Settings → Customization → Top file actions** open the same editor. Choose a preset, pin or unpin actions, drag or use the move buttons, choose labels, and save either to the current workspace or as the default. Import/export carries the toolbar configuration. A workspace can return to the inherited default. A hidden bar remains recoverable from More.

The toolbar grows into available space and places excess pins into More file actions in their saved order. Unpinned actions remain available from **More → File actions**. The row shares file actions and modal handlers with the rest of the preview. Operations still use the sample workspace. Native-only profile extensions and plugin contributions are defined in SPEC.md UX-12.

Switches use a 38 × 22px track and a centered 14px thumb. The label provides a minimum 44px target. The fix applies to Settings, plugins, preferences, the toolbar editor, and other controls using the shared switch component. Motion moves the thumb only where the user has enabled motion.

## Pane placement and Explorer interactions

Drag a block handle in the layout editor or applied workspace to see its landing position. Over a compatible block, a second outline shows where that block will move. The preview and drop use the same footprints. An invalid drop or Escape leaves the original layout in place. Compact layouts stack the blocks and show both names during a swap. In the editor, choose **Swap with** for the same preview using the keyboard.

The layout toolbar’s Import action uses the same 40px button sizing as its neighbors. A native button opens the file picker by pointer or keyboard.

Standard split panes have move and collapse controls on their headers. Drag between headers to preview and swap. The move menu provides the same swap by keyboard. Sidebar and Inspector splitters resize in place. The sidebar workspace pill is 44px high, with a one-line name and the full label available on hover and to assistive technology.

File views retain selection and focus per tab, pane and location. Ctrl, Shift, Ctrl+Shift, keyboard ranges, checkboxes and blank-area marquee use the same selection state. Refresh patches the affected sample rows in place and defers changes while a file drag or modal is active.

**More → Workspace → File interactions** exposes default drop policy, incoming file updates, a second sample window and recoverable transfer failures. Copy and cut accept multiple selected items. Paste and drag share the same destination and conflict handling. Matching collisions support Replace, Skip, Keep Both and Rename. The recovery dialog reports completed and remaining work and offers Retry, Skip and Cancel. These interactions use sample files and the browser’s internal workspace channel. The native Shell, provider and device acceptance cases are tracked in the root Explorer parity audit.

## Final Explorer shell pass (2026-12-05)

This pass makes the prototype the final shell for the native app. The code is in `explorer-shell.js` and `explorer-shell.css`, and SPEC UX-17 to UX-24 describe the behavior.

- **Navigation pane.** Home, All files, Collections and Search come first. They are followed by collapsible Quick access, This PC (drives with capacity tooltips and an offline state), Recycle Bin with its count, Tools and Connected. Section state persists. Arrow keys move through the tree. Below 760px the pane becomes an icon rail.
- **Address bar.** Click empty breadcrumb space, or press Alt+D, Ctrl+L or F4, to edit the full path. Environment variables, `shell:` names, UNC paths and tool names resolve as you type, with a keyboard-driven suggestion list. Unknown paths shake the field and leave the location unchanged. Each breadcrumb chevron opens that folder's children.
- **Status bar.** Shows the item count, selection count and size, and the current view on the left. On the right, a progress ring for running operations and an attention badge open the operation flyout (Ctrl+J). It replaces the old dock.
- **Views.** Eight view modes: extra large, large, medium, small, list, details, tiles and content. Switch with Ctrl+Shift+1–8 or Ctrl+wheel; each folder remembers its mode. Sort and group menus use radio items. Details headers are sortable buttons with `aria-sort`. Grouping by name, type, size or modified date uses Explorer-style buckets. Thumbnails are drawn in CSS from sample metadata.
- **Inline rename.** F2 with one item selected edits in place and selects the base name. Changing the extension needs a second Enter. Invalid names show inline errors. Ctrl+Z and Ctrl+Y undo and redo, and the toast offers Undo.
- **Search.** Supports AND, OR, NOT, `-term`, quoted phrases, wildcards, `/regex/` and size and date terms. Parsed terms appear as removable chips. Matches are highlighted, and invalid terms explain themselves instead of silently matching nothing.
- **Command palette.** Opens with Recent, Go to and Commands groups. Search is fuzzy with highlighted matches and shows each shortcut.
- **Notifications.** At most three toasts at once. Hover or focus pauses dismissal. A toast can carry several actions: completed downloads offer Open, Show in folder and Copy path.
- **Tabs.** Middle-click closes a tab. Double-clicking empty tab-strip space opens a new tab. Ctrl+Tab and Ctrl+1–9 switch tabs, and the tab menu has Close other tabs. Opening and closing tabs is animated.
- **Layout fixes.** The page no longer overflows by a pixel. The breadcrumb no longer grows the nav row. Entrance animation now plays only on route changes, so selection and refresh no longer replay it (UX-16).

## Explorer input and drag parity (SPEC v1.3)

`explorer-input.js` covers the mouse, keyboard and drag habits people bring from File Explorer. SPEC EXP-12, EXP-13 and TR-08 describe them.

- **Selection rectangle.** Starts from any empty space in the file view, not only below the list. It stays attached to the content while the view auto-scrolls near the edges. Shift adds, Ctrl toggles and Escape restores.
- **Mouse.** Clicking the name of the only selected item a second time renames it. Alt+double-click opens Properties. Middle-click on a folder opens a background tab. Mouse buttons 4 and 5 go Back and Forward. Right-click on empty space clears the selection. Right-click Back or Forward for a history list, or a column header for columns, sort and group.
- **Keyboard.** Type to select, with a small prefix pill. Space selects first, then opens Quick Look. Backspace goes back, F6 cycles regions, and Ctrl+N, Ctrl+E/F3, Ctrl+D and Ctrl+Shift+C work as in Explorer. Tab and Shift+Tab move an inline rename to the next or previous item.
- **Hover.** Infotips show type, size and date after a short pause. Item check boxes can be hidden from the View menu.
- **Drag.**
  - Drop targets include panes, tabs, breadcrumb segments, tree drives, Quick access and the Recycle Bin.
  - Hovering a tab switches to it. Hovering a folder or drive opens it after a second, with a fill that shows the timer.
  - The drag image stacks badges and shows a count.
  - Right-drag ends in a Copy / Move / Create shortcuts / Cancel menu, with the default in bold.
  - Drags between Rivet windows carry the source volume, so the Copy or Move cue is right before the drop.
  - Files dragged in from other apps, and links dragged in from a browser, show their destination and never write or fetch anything.
- **Settings.** Navigation & panes has switches for slow-click rename and opening folders while dragging.

Surface cleanup:
- Reassurance badges and footnotes are gone from working screens: Offline by design, Local & private, No account needed, All optional, Read-only scan, Studio selected by owner, and the design-preview notes.
- Help moved from a lone "?" into the sidebar nav. The offline drive shows a small ring instead of truncated text.
- Device and other non-path status uses Satoshi in a `.status-box`. Note icons hang so wrapped lines align with the text.

Menu placement (SPEC UX-25): every menu opens next to what opened it. A right-click menu opens at the pointer, a keyboard menu at the focused item, and a toolbar or More menu under its button. A submenu appears level with the item that opened it, and Back returns to the parent's spot. Menus flip or shift to stay on screen and grow from the anchor side. Before this fix, a submenu read its anchor after the parent menu was removed and jumped to the top-left corner. Dialogs stay centered on the window.

Opening and folders (SPEC EXP-14):
- **Opening.** Double-click or Enter opens folders in every view, and opens files directly in the sample viewer (standing in for the default app). Open with is only in the context menu.
- **Sample folders.** Design projects now has Client work (with an empty Archive folder) and Exports, so you can try opening folders from the first screen.
- **Ordering and names.** Folders sort first. Tabs, titles and breadcrumbs use the folder's own name, and the header shows its full path.
- **Empty folders.** Show a centered "This folder is empty." state with New folder, plus Paste when the clipboard has items.
- **Address bar.** The suggestion list is solid and sits above the page, and the field uses the UI font.
- **Long menus.** Long context menus slide up just enough and scroll inside when the window is shorter than the menu.
