# Rivet screen and requirement map

The app contains 20 screens and 80 dialog patterns. IDs are stable hash routes (`#home`, `#files`, etc.). Example dialogs are available from **Design system → Every dialog, one place**. Transfer decisions open during sample transfers. Universal states are available from More → Workspace → Design states.

## Spec coverage

| SPEC domain | Design surfaces | Implementation-stage boundary |
|---|---|---|
| EXP-01 navigation | Home, All files, This PC, tabs/history/breadcrumbs, Go to location, command palette | UNC/environment/known-folder resolution, Shell identity, raw UTF-16 |
| EXP-02 views/selection | Details/grid, sort, file filters, column editor, density, checkboxes, range/multiple/all selection, inspector/status | Natural/multicolumn sorting, millions of rows, native metadata virtualization |
| EXP-03 operations | New folder, rename/batch, copy/cut/paste sample, context actions, properties, recycle/undo/restore | IFileOperation, clipboard formats, Shell interop, actual disk changes |
| EXP-04 namespace | This PC, drives, Desktop, Libraries, Recycle Bin, cloud metadata, native fallback | PIDL/provider host integration, MTP/WPD/third-party namespace testing |
| EXP-05 details | Properties tabs, cloud availability, link creation, previous versions, native device options | ACL/ADS/EFS/security/share/format/eject use supported native interfaces |
| EXP-06 accessibility | Semantic controls, labels, focus recovery, keyboard, four themes, reduced motion, responsive type | UIA/Narrator, RTL/IME, mixed-DPI and Windows compatibility matrix |
| EXP-10–11 selection and parity | Modifier selection, keyboard focus separate from selection, per-pane state, range checkbox and blank-area marquee | Windows build and filesystem verification in the root parity audit |
| UX-01 workspaces | Tabs/add/close/reorder, per-tab location, workspaces/save, independent 1–4 panes, linked toggle | Tab grouping/pinning/tear-out/suspension, cross-window restore and persisted native sessions |
| UX-02 visual system | Industrial Studio tokens, four themes/system mode, density, inspector, folder/artwork system | Mica/Acrylic fallbacks and native rendering performance |
| UX-03 command system | Palette, settings, shortcuts/conflicts, quick location, operation center, logs, export | Full native registry of commands and persisted settings |
| UX-14–16 direct layout and refresh | Sidebar and inspector splitters, split-pane controls, live block and two-place swap previews, keyed sample file refresh | Native docking, window session restoration, watcher reconciliation and focus during provider updates |
| TR-01–04 transfer | Queue/control/limits/schedule/conflicts, exact targets, permission/locked/disk-full/disconnected/recovery dialogs | Safe engine, staging, journal, hashing, fidelity and fault-injection tests |
| TR-05–07 transfer context and recovery | Repeatable multi-item clipboard, tab/pane/window sample transfers, modifier drop feedback and policy, destination choice, duplicates and retry | Windows clipboard, OS drag and drop, per-provider capability negotiation, durable partial recovery |
| SR-01–03 search | Filename/extension/size/date/tag sample filters, scope, saved query, health, opt-in content settings | Complete bounded grammar, index implementation, ACL-safe updates/OCR/parser workers |
| AR-01–07 archives | Browser, recent/format table, create/extract, advanced settings, password, integrity test, blocked/missing parts | Audited codec capability/version/licenses, safe extraction, interoperability/fuzzing/benchmarks |
| DL-01–05 downloads | Add URL/destination/category/hash/connections, queue, later/schedule, browser handoff, restart changed representation | Native HTTP state machine, segments/validators, extensions, real browser handoff/security |
| PV universal preview | Inspector/Quick Look, 12-format renderer gallery, controls/metadata/fallback | WIC/Media Foundation/codecs/native handlers, isolated resource-bound parsers |
| ST storage | Proportional treemap, capacities, duplicate candidates, exact cleanup review, coverage/snapshot/export controls | Read-only scanning, hardlink accounting, cryptographic duplicate verification/SMART |
| ORG organization | Collections/tags/notes/folder color, batch rename/collision preview, folder template | Stable identity reconciliation, metadata persistence and missing references |
| ORG sync | Pair setup/direction/compare policy, comparison, review, conflict, deletion-off safety | Sync engine, version journal, disconnected-source guards, backup retention/restore testing |
| ORG automation | Rule list/builder/manual/watch/download/schedule conditions/actions, preview/logs, disable/safe defaults | Trigger scheduling, permission/loop/rate enforcement and recovery |
| DEV developer | Terminal surface, Git/status/diff, hashes, paths/links, properties/tree export/editor fallback | ConPTY, installed Git/editor interoperability, encoding fidelity, ADS/lock owners/CLI |
| NET providers | Profiles/provider cards, protocol/auth setup, host verification, OAuth/FTP risk/offline states | Protocol/cloud APIs, secure storage, capability semantics/costs and provider compatibility |
| PL plugins | Installed list, scoped permissions/revoke, package review, incompatible package, safe mode | WASM host, SDK versions/signatures/resource limits and legacy COM compatibility |
| WIN integration | Settings/opt-in verbs/associations/routing, rollback, native fallback | Owned-key tracking, supported entry-point matrix, VM tests; never replace Windows shell |
| SEC privacy/reliability | No telemetry, local history/index/cache controls, explicit diagnostics/export, visible workers, all safety confirmations | Threat model, IPC/ACL/process sandboxing, security audits, signed supply chain |
| PERF / QA | Sample states, honest unknown sizes/ETAs, browser matrix, screenshots, independent reviews | Native budgets, real 1M-row benchmarks, fault injection, hardware/OS/security matrix |
| REL | Onboarding/about/manual/offline updates, portable/integration settings, export | Installer/signing/SBOM/extensions/build/release documentation and qualification |

The browser prototype illustrates design behavior. Rows in the right column are explicitly unimplemented native requirements, not completed product claims. Supported modes represented by shared patterns should be expanded using the same component contracts during Rust implementation.

## Shared screen states

Normal, empty, no results, loading/cancel, recoverable error/retry, permission denied, offline, partial/skipped coverage, success. State previews preserve the current screen title and provide a visible recovery action. Tool-specific recovery dialogs carry exact consequences.

## Owner revision coverage

EXP-07–09: Explorer single/double activation, detailed type-aware menus, Open with and font/package install review. UX-04–09: local Satoshi, softer surfaces, adaptive block layouts, editable command registry, profile/directory suggestions, customization and per-plugin state. PL-01: independent plugin configuration and scope controls. UPD-01–05: jeelnadaa/rivet release-check/install/recovery design states with no backend execution.

Design-only source modules: rivet-ui.js (registry/settings/dialogs), rivet-layout.js (shared block renderers and constraints), rivet-interactions.js (selection/context/keyboard/drag events), rivet.css (Satoshi/soft surfaces/responsive blocks). All files remain in design-gpt. Root SPEC.md is updated for native implementation.

## Screen inventory

| Route | Screen |
|---|---|
| `#home` | Home |
| `#files` | All files |
| `#collections` | Collections |
| `#search` | Search |
| `#operations` | Operations |
| `#archives` | Archives |
| `#downloads` | Downloads |
| `#storage` | Storage analyzer |
| `#sync` | Compare & sync |
| `#automation` | Automation |
| `#connections` | Connections |
| `#plugins` | Plugins |
| `#developer` | Developer tools |
| `#settings` | Settings |
| `#system` | Design system |
| `#recycle` | Recycle Bin |
| `#onboarding` | Welcome |
| `#devices` | This PC |
| `#previewers` | Preview formats |
| `#layouts` | Layout studio |

## Dialog inventory

| ID | Dialog | Primary action |
|---|---|---|
| `new-folder` | New folder | Create folder |
| `rename` | Rename item | Rename |
| `batch-rename` | Batch rename | Apply to sample files |
| `delete` | Move to Recycle Bin? | Move to Recycle Bin |
| `permanent-delete` | Permanently delete? | Delete permanently |
| `properties` | File properties | Done |
| `preview` | Quick Look | Done |
| `compress` | Create archive | Create archive |
| `extract` | Extract archive | Extract files |
| `password` | Unlock archive | Unlock |
| `archive-test` | Test archive integrity | Start test |
| `conflict` | A file already exists | Continue |
| `permission` | Permission required | Use another folder |
| `recovery` | Pick up where you left off | Resume verified items |
| `job-detail` | Operation details | Done |
| `cancel-job` | Cancel operation? | Cancel operation |
| `speed-limit` | Transfer limits | Save limits |
| `add-download` | Add a download | Add to queue |
| `schedule` | Schedule operation | Save schedule |
| `checksum` | Verify checksum | Compare sample hash |
| `browser-handoff` | Browser handoff | Use browser-managed mode |
| `index-health` | Search index | Done |
| `save-search` | Save this search | Save search |
| `tags` | Edit tags | Save tags |
| `new-collection` | New collection | Create collection |
| `scan-options` | Scan storage | Scan sample drive |
| `duplicates` | Review duplicates | Review selected files |
| `cleanup` | Review cleanup | Recycle selected sample files |
| `sync-new` | New sync pair | Compare folders |
| `sync-review` | Review sync plan | Queue sample sync |
| `sync-conflict` | Resolve sync conflict | Save resolution |
| `rule-builder` | Create a rule | Save disabled rule |
| `rule-preview` | Preview rule | Done |
| `logs` | Activity log | Done |
| `new-connection` | New connection | Save connection profile |
| `host-key` | Verify server identity | Trust for this profile |
| `plugin-install` | Install local plugin | Review package |
| `plugin-permissions` | Plugin permissions | Save permissions |
| `native-fallback` | Open in Windows Explorer | Close preview |
| `link-create` | Create a link | Create sample link |
| `git-diff` | Read-only diff | Done |
| `workspace-save` | Save workspace | Save workspace |
| `workspaces` | Your workspaces | Done |
| `shortcuts` | Keyboard shortcuts | Save keybindings |
| `integration` | Windows integration | Save prototype preference |
| `restore-defaults` | Restore Windows defaults | Restore prototype defaults |
| `export` | Export configuration | Download sample JSON |
| `update` | Check for updates | Done |
| `about` | A place for everything. | Done |
| `help` | A little help, right here | Done |
| `open-with` | Open with | Open sample preview |
| `install` | Review installation | Review native install |
| `terminal-profile` | Open terminal here | Open terminal design |
| `new-file` | New text document | Create sample file |
| `share-file` | Share selected items | Review sharing action |
| `location-properties` | Location properties | Done |
| `plugin-settings` | Plugin settings | Save plugin settings |
| `customize-toolbar` | Customize file actions | Save toolbar |
| `go-location` | Go to a location | Open sample location |
| `file-locked` | This file is in use | Keep queued |
| `disk-full` | There isn’t enough space | Choose another destination |
| `device-disconnected` | A device was disconnected | Retry after reconnecting |
| `cloud-availability` | Download this cloud-only file? | Review availability choice |
| `archive-blocked` | Extraction blocked | Keep archive unchanged |
| `missing-volume` | One part is missing | Locate sample volume |
| `download-restart` | The remote file changed | Restart sample download |
| `unsupported-preview` | A preview isn’t available | Keep file unchanged |
| `preview-format` | A closer look | Done |
| `plugin-incompatible` | This package can’t be loaded | Keep disabled |
| `oauth-consent` | Connect a cloud provider | Close connection preview |
| `native-device` | Windows device options | Close preview |
| `version-restore` | Previous versions | Review restore plan |
| `network-risk` | Plaintext FTP is not enabled | Keep secure protocol |
| `column-editor` | Customize columns | Save columns |
| `folder-template` | New from template | Create sample structure |
| `history-clear` | Clear local history | Clear selected sample history |

## Final shell coverage (SPEC v1.2)

| SPEC | Design surface | Where to try it |
|---|---|---|
| UX-17 status bar and operation center | Item, selection and view summary; progress ring; attention badge; operation flyout with pause, resume and details | Any file view; Ctrl+J |
| UX-18 navigation pane | Collapsible Quick access, This PC and drives, offline drive, Recycle Bin count, Tools, Connected; rail mode | Sidebar; resize below 760px |
| UX-19 address bar editing | Edit mode, environment and shell: resolution, suggestions, Tab completion, error shake, chevron menus | Alt+D, F4 or click empty breadcrumb space |
| UX-20 views, sort and group | 8 view modes, per-folder memory, sortable headers, group buckets, background menu Sort by and Group by | View, Sort and Group toolbar menus; Ctrl+Shift+1–8; Ctrl+wheel |
| UX-21 inline rename | In-place editor, base-name selection, extension confirmation, validation, undo and redo | F2 on one item |
| UX-22 motion system | MOTION.md M17–M26 and entrance gating | Appearance → Reduced motion |
| UX-23 command palette | Recent, Go to, Commands; fuzzy match highlight | Ctrl+K |
| UX-24 notifications | Stack of 3, pause on hover, multi-action completion toast | Operations → download job menu → Show completed state |
| SR-02 search grammar | Query chips, precedence, units, dates, highlighting, syntax help | Search screen |

## Explorer input and drag parity (SPEC v1.3)

| SPEC | Design behavior | Where to try it |
|---|---|---|
| EXP-12 pointer parity | Selection rectangle from any empty space with auto-scroll, slow-click rename, Alt+double-click Properties, middle-click background tab, mouse Back/Forward, infotips, history and column-header menus, item check box toggle | Any file view; View → Item check boxes |
| EXP-13 keyboard parity | Type to select, Space select-then-preview, Backspace, F6 regions, Ctrl+N/E/D, F3, Ctrl+Shift+C, Tab during rename | File list focus |
| TR-08 drag everywhere | Pane, tab (hover switches), breadcrumb, tree drive, Quick access and Recycle Bin targets; spring-loading; stacked drag image; right-drag menu; other windows; files and links from other apps | Drag a file; More → Workspace → open a second window |
| UX-10 surface rule | No reassurance badges; Satoshi for non-path status; aligned note icons | Home, Settings, device-disconnected dialog |
