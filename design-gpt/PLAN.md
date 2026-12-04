# Rivet final design plan

Scope: complete interactive design prototype and implementation handoff, isolated in design-gpt. The owner's request is visual design, not execution of SPEC.md's complete Rust product implementation. Sample data and jobs never access the user's filesystem. Product working name Rivet remains configurable.

Confirmed: SPEC.md, Windows 10/11 native target, offline-first, no AI/account/telemetry, full tool suite, all-out motion, bold studio direction, app focus and no sound.
Assumed: browser-rendered prototype is the most reviewable deliverable; native implementation remains Rust/Win32. System Segoe UI Variable/Segoe UI provides native fidelity without bundling fonts. Original SVG/CSS artwork needs no remote assets.

## Direction
An architect's material library: graphite shelves, tactile folder objects, luminous indexing tabs. Mood: capable, tactile, composed. Anti: corporate, chaotic. Off-catalogue Industrial Studio style. Signature: dimensional folders and bracketed lime selection. Alternate rendered directions live in the Design system screen (Drafting room, Paper archive, Studio). Owner selected Bold studio before construction.

## Requirements and acceptance
| ID | Requirement | Implementation / acceptance | Verification |
|---|---|---|---|
| R01 | Explorer | Home, folder views, tabs, breadcrumbs, selection, sorting, grid/details, inspector, preview, recycle/undo | Browser journey |
| R02 | Workspaces | Workspace manager, 1–4 independent panes, session layout, linked browsing control | Browser journey |
| R03 | Search | Editable query, filters, saved query, index health | Search sample fixtures |
| R04 | Archive | Archive browser, create/extract, password, format limits, safe processing policy | Dialog inventory |
| R05 | Download | Queue, add URL, scheduling, verification, browser handoff/settings | Form and pause journey |
| R06 | Operations | Queue, states, pause/retry/cancel, conflict/permission/recovery/log dialogs | Browser journey |
| R07 | Preview/storage | Artwork/media/code/document representations, treemap, duplicates, cleanup preview | Screens and dialogs |
| R08 | Organization/sync | Tags/collections, batch rename, comparison, dry run and conflict review | Screens/dialogs |
| R09 | Automation/developer | Rule builder, preview/logs, terminal, Git, hashes, links | Screens/dialogs |
| R10 | Remote/plugins | Connection setup, host key trust, scope permissions, install/revoke, offline state | Screens/dialogs |
| R11 | Settings/integration | Searchable categories, privacy, theme/density, keyboard, integration rollback, onboarding | Theme and settings journey |
| R12 | Complete component/state lab | All dialogs discoverable, surfaces, loading/empty/error/permission/offline/partial states | Inventory traversal |
| R13 | Motion | M01–M12, reduced motion, immediate response | Browser CSS/interaction checks |
| R14 | Responsive/a11y | 320–1920 widths, visible focus, native semantics, keyboard, contrast | Automated checks + screenshot inspection |
| R15 | Handoff | DESIGN.md, SCREEN-MAP.md, MOTION.md, REVIEW.md, SCORECARD.md, LICENSES.md, runnable README | File audit |

## Phases
1. Tokens, shell, original vector artwork. 2. Primary explorer and inspector. 3. Tool screens and shared dialogs. 4. State lab and settings. 5. Real browser verification and three fresh-context reviews. 6. Improve, document, deliver.

## Plan audit
Coverage: all spec domains map to screens/dialogs; platform integrations are represented as design only. Product: shell stays task-focused; no performance marketing or fabricated operational measurements. Safety: preview before consequential action, recycle default, no deletion propagation, network opt-in, credentials never retained. Engineering: dependency-free client, native dialog, local server bound to loopback, escaped sample/input rendering. Browser policy: current Edge/Chrome review target; other modern browsers retain functionality with instant top-layer exits where discrete transitions unsupported. MWG offline snapshot consulted: dialog, motion, responsive-design, browser-ui-theming, validate-input-after-interaction, animate-to-from-top-layer. Accessibility: keyboard/focus, labels, reduced motion, high contrast, responsive navigation. Verification: Playwright if discoverable/installable; browser screenshots and user journeys. No unresolved blocker in plan.

## Completion status

R01–R15: implemented and verified within the interactive design scope. Evidence: qa/report.json, qa/supplemental-audit.json, qa/final-fixes.json, qa/motion-report.json, npm test, and three fresh-context review reports summarized in REVIEW.md. The final inventory expanded to 19 screens, 68 dialogs, and 13 motion patterns. Native execution and native accessibility/security/performance remain outside the prototype and are itemized in SCREEN-MAP.md.
