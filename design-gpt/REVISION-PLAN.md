# Rivet owner revision — 2026-12-04

Scope: update root SPEC.md and the existing browser design only. No backend/service/native integration implementation, no shell launches, no installers or actual update/network checks. Owner supplied GitHub source: jeelnadaa/rivet.

| ID | Requested behavior | Design acceptance |
|---|---|---|
| RV01 | Rivet name, Satoshi, softer shape | No visible former name; actual local Satoshi loads; rounded panels/controls |
| RV02 | Explorer migration | Single click selects; double click/Enter opens drives/folders; navigation and familiar context menus |
| RV03 | Detailed context actions | File/folder/drive/background menus; Open with, New, Send to, terminal and type-specific Install review |
| RV04 | Search and shell profiles | Search suggestions for CMD/PowerShell; explicit terminal profile/directory preview |
| RV05 | Editable keybinds | Record/edit/reset, conflicts/reserved keys, persistence, updated dispatch; old remapped key stops triggering |
| RV06 | Movable blocks | 12-column editor, drag/resize, keyboard movement/size controls, snap/overlap recovery, presets, preview/apply/save/reset |
| RV07 | Customization and plugins | Appearance controls, layout controls, plugin enable/disable/scope/block settings |
| RV08 | Window resizing | Full layouts at 320/390/768/1024/1440/1920 and compact height; preserved saved layout with narrow stacked fallback |
| RV09 | GitHub updater | Configured repository, auto-check preference, release states/notes/verification/restart design; no actual update client |
| RV10 | Spec and handoff | Explicit numbered requirements, acceptance matrix, updated DESIGN/README/SCREEN-MAP/MOTION/review |

Implementation: retain existing tokens, shell, screen functions and native dialogs; add a focused UI extension module. Local font assets from official Fontshare unmodified, license retained. Native font/codec/Shell/update implementation remains in SPEC.md only.

MWG consulted: drag-and-drop (real DOM reading order and keyboard alternatives), responsive-design (container-aware sizing/dvh), motion (compositor effects/reduced motion). DENT Extend/Motion/Responsive workflow reused; owner's precise directions supersede further aesthetic questions. Three fresh-context reviews after browser verification.

Plan audit: all owner requests map to tests; no backend files introduced; irreversible operations represented by review dialogs; no new runtime dependencies; layout keeps file block recoverable and supplies keyboard alternatives. GitHub latest-release metadata is not a signed trust root. Font embedding permitted by official FFL v2.0 §01; no font modifications or independent font distribution.


## Final audit

Implementation remains design-only. All owner requirements have UI/spec coverage and targeted browser checks. Context actions preserve selected item/app/profile/directory; keybind conflicts and actual dispatch are tested; preview/apply share renderers and row units; imported layouts reject invalid geometry. Independent engineering, UX and visual rechecks pass. Verification details live in qa/rivet-revision-report.json and REVIEW.md. GitHub updater/source requirements are explicit native-phase contracts, not backend code.


## Minimal shell refinement

The shell uses only the rivet wordmark: no R badge or Studio suffix. The persistent bottom status strip, top sample-data banner and duplicate action row are removed. A single navigation row provides Back/Forward/Up, clickable breadcrumbs, Search and More. Nested menus retain New, file actions, View/Sort, terminals, workspace/layout tools, bindings, plugins, state examples and help. Navigation history stores folder/path/view snapshots, so Back works between folders on the same screen.

The public repository carries Satoshi's license, provenance and `npm run fonts` setup. The original font binary stays local rather than being independently redistributed through GitHub. Run setup once after cloning, then open index.html offline. No backend is required or started.
