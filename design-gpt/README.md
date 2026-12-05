# Rivet — final app design

The complete interactive design for the Windows File Management Suite in [SPEC.md](../SPEC.md). The product name is Rivet.

This revision changes the design and specification only. **Open index.html directly in Edge/Chrome; no backend is needed.** The existing optional static preview command is retained for convenience:

```powershell
cd D:\Working-Projects\Rivet-explorer\design-gpt
npm start
```

Then open **http://127.0.0.1:4173**. No install, build step, remote assets, account, or network connection is required. If the preview is already running, open the URL directly.

## Explore

- **Home**: sculpted folder shortcuts, recent files, inspector, live sample transfer controls.
- **All files** gives you details and grid views, filters, Explorer-style modifier selection, right-click actions, and up to four independent panes.
- **This PC**: drives, devices, Shell locations, Recycle Bin, explicit cloud availability.
- **Search**: sample filename/extension/date/size/tag queries, filter menus, saved queries, local index health.
- **Tools**: operations, archive browser/format support, downloads, storage/duplicates/cleanup, compare/sync, rules, connections, plugins, terminal/Git.
- **Settings**: 16 categories, four themes, system theme, density, reduced motion, shortcuts, privacy, Windows integration/rollback.
- **Design system** includes component and dialog previews, nine screen states, direction tiles, and motion specimens.
- **Preview formats**: 12 renderer designs. Reach via file actions → Preview formats, or `#previewers`.
- **Onboarding**: three-step optional setup. Reach from Design system or `#onboarding`.

## Rivet interaction revision

- **Explorer activation**: single-click selects; double-click or Enter opens drives, folders and files. Space is Quick Look. Files open through a review of their associated app; font/package fixtures expose Install review without executing it.
- **Context menus**: file/multiple selection, folder, drive, tab, navigation node and folder background. Open with, New, Send to, terminal profiles, Properties and native fallbacks; Shift+F10/Menu key and submenu arrows work.
- **Layout editor (`#layouts`)** shows both landing positions before a swap. Drag a block handle or choose **Swap with** for a keyboard preview. Applied workspaces support direct block moves. Standard split panes have their own move, collapse and resize controls.
- **More → Workspace → File interactions** offers a sample window, live file arrivals, copy/move settings, and transfer-failure scenarios. The [Explorer parity audit](../EXPLORER-PARITY.md) defines the native verification matrix.
- **Settings → Keyboard shortcuts**: edit or record bindings; conflicts block Save; new keys dispatch immediately, old keys stop; reset/clear/import/export and reload persistence.
- **Settings → Customization**: Satoshi, softer corners, accent, icon size, activation behavior and context options. Local font/license are in assets/fonts.
- **Plugins**: per-plugin enable/settings/permissions and optional layout panel, independently persisted.
- **CMD/PowerShell**: type cmd/powershell/pwsh into Search for profile suggestions; context menus and terminal dialogs preserve the chosen working directory. No shell runs.
- **Settings → About & updates**: jeelnadaa/rivet, automatic-check preference/channel/metered controls and all updater fixture states. No GitHub requests, downloads or installation occur.

## Useful interactions

| Action | Shortcut / gesture |
|---|---|
| Command palette | Ctrl+K |
| Go to location | Ctrl+L |
| Quick Look | Space on a selected file |
| Select multiple | Checkboxes or Ctrl-click |
| Select range / all | Shift-click / Ctrl+A |
| Add a range / toggle focused file | Ctrl+Shift-click / Ctrl+Space |
| Rename in place / Undo, redo rename | F2 / Ctrl+Z, Ctrl+Y |
| Edit address | Alt+D, F4 or click empty breadcrumb space |
| New folder / Properties | Ctrl+Shift+N / Alt+Enter |
| Operations flyout | Ctrl+J or the status-bar progress ring |
| View modes | Ctrl+Shift+1–8 or Ctrl+mouse wheel |
| Invert selection / Inspector | Ctrl+I / Alt+P |
| Delete permanently | Shift+Delete (asks first) |
| Switch tab / Close tab | Ctrl+Tab, Ctrl+1–9 / middle-click |
| Select by drawing a box | Drag from any empty space (Shift adds, Ctrl toggles) |
| Jump to a file by name | Type its first letters |
| Rename by clicking | Click the name of the selected item again |
| Open folder in background tab | Middle-click it |
| Back / Forward | Backspace, Alt+Left/Right or mouse buttons 4/5; right-click Back for history |
| Properties | Alt+Enter or Alt+double-click |
| Move between regions | F6 / Shift+F6 |
| New window / Copy as path | Ctrl+N / Ctrl+Shift+C |
| Choose what a drop does | Drag with the right mouse button |
| Drop into another tab or folder | Hover over it while dragging until it opens |
| Recycle / Undo | Delete / Ctrl+Z |
| Copy / cut / paste | Ctrl+C / X / V |
| New / close tab | Ctrl+T / Ctrl+W |
| Search / Settings | Ctrl+F / Ctrl+, |
| Reorder tabs | Drag the tab |
| Dismiss modal/menu | Escape; dirty forms ask before discarding |
| State previews | More → Workspace → Design states or Design system |

## Files for handoff

| File | Purpose |
|---|---|
| DESIGN.md | Visual system, native translation, conventions, decisions |
| SCREEN-MAP.md | Every screen and dialog, mapped to spec domains |
| MOTION.md | Motion inventory, durations, easing, reduced-motion behavior |
| PLAN.md | Scope, acceptance criteria, plan audit |
| REVIEW.md | Three independent review passes and fixes |
| SCORECARD.md | Evidence-based design score and limits |
| LICENSES.md | Original assets, system fonts, verification tooling |
| qa/report.json | Screen/dialog matrix and workflow check results |
| qa/*.png | Desktop, compact, light/dark, modal screenshots |

`npm test` runs source/asset checks. `python qa/verify.py` runs the browser matrix when Python Playwright and Microsoft Edge are installed; the DENT script path in that helper is specific to this workspace environment.

## Scope

This is a design prototype and handoff for the **native Rust/Win32 application**. All file records, capacities, job progress, rates, dates, and logs are sample fixtures. Actions mutate session sample data. Only visual preferences use localStorage; configuration export is an explicit JSON download. Passwords and connection credentials are never persisted.

No real filesystem operations, downloads, terminal execution, indexing, archive codecs, registry changes, OAuth, device changes, plugin execution, or network connections occur. The browser implementation is a review surface, not a replacement for the spec's native architecture. Native UI Automation, Narrator, IME, mixed-DPI, Shell interoperability, codecs, isolation, installer and Windows 10/11 effects require implementation-stage verification.


## Minimal shell refinement

The shell uses only the rivet wordmark: no R badge or Studio suffix. The persistent bottom status strip, top sample-data banner and duplicate action row are removed. A single navigation row provides Back/Forward/Up, clickable breadcrumbs, Search and More. Nested menus retain New, file actions, View/Sort, terminals, workspace/layout tools, bindings, plugins, state examples and help. Navigation history stores folder/path/view snapshots, so Back works between folders on the same screen.

The public repository carries Satoshi's license, provenance and `npm run fonts` setup. The original font binary stays local rather than being independently redistributed through GitHub. Run setup once after cloning, then open index.html offline. No backend is required or started.


### Customize the top action bar

From a file view, open **More → Customize toolbar**. Pin and reorder commands, choose a preset and label style, then save to your workspace or all workspaces that use the default. The toolbar can also be hidden. **More → File actions** remains available, and smaller windows put extra pinned actions in **More file actions**.
