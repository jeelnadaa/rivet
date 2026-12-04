# Rivet revision — independent review

Date: 2026-12-04. Scope: update SPEC.md and design-gpt only. No backend, native shell/installer or updater was started. The optional static preview server from the initial delivery was not started in this revision; reviewers used file URLs.

## Final independent verdicts

| Reviewer | Fresh context | Outcome | Evidence |
|---|---|---|---|
| Engineering | Yes | Pass for focused fixes, no critical issue | Shortcut initialization/conflicts, focused Enter, directory/app identity, per-plugin persistence, layout overlap/minimum-size validation; no runtime errors |
| UX | Yes | Pass, all six original findings resolved | Typed/recorded remaps, old/new keys, input scope, menu keyboard activation, Open with app, terminal directory, shared preview/apply, compact reflow and desktop coordinate recovery |
| Visual | Yes | Pass for reviewed revision scope | 320×600 menu right edge 308px; shortcut footer reachable; 768/1024 stacked preview readable; same file content and 70px rows; Dual preset present |

Reviewers received the request, REVISION-PLAN.md, SPEC.md, code and screenshots without the builder's self-score. Their screenshots are retained as qa/independent-recheck-*.png.

## Resolved findings

- Guarded an obsolete shortcut listener so the new editor initializes, validates and saves correctly.
- Gave focused menus/buttons priority over file Enter/Space; keyboard folder context menus establish the correct target.
- Preserved terminal profile and explicit working directory, including drive context and directory edits.
- Preserved the selected Open with app, and per-plugin settings/permission identity.
- Measured menu dimensions after styling before clamping to the viewport.
- Reused file/inspector renderers and 70px grid rows for editor and applied layout; added Dual and readable container-based stacking.
- Validated imported block IDs, non-overlap, bounds and minimum Files dimensions.
- Deferred layout field rendering and ignored unchanged values to avoid blur/change reentrancy.
- Kept disabled plugin coordinates and provided layout reset/recovery.
- Removed duplicate Inspector heading in custom blocks; retained the selected terminal profile when reopening settings (minor reviewer polish findings).

## Verification

Primary evidence: qa/rivet-revision-report.json. Checks include branding/Satoshi, drive/folder single vs double click, Open with/Install context, keyboard menus, typed key remaps/conflicts/persistence/input scope, terminal directory, shared layout preview/apply/reload/reflow/reset, block keyboard size/undo, per-plugin persistence and updater states. Screen/dialog matrices cover compact and short windows plus light/dark. Current results and exact case counts are in that JSON.

Additional focused evidence: qa/rivet-final-polish.json for pointer drag/resize, tab menu, profile retention, reduced motion and final font loading. Syntax/local asset checks: npm test. Older qa/report.json and the original DENT report remain initial-delivery history; the DENT surface parser did not recurse cascade layers, so computed/live checks supplement it.

No verdict certifies native UIA/Narrator/DPI/IME, filesystems, codecs, security isolation, installers or updater authenticity. These remain explicit native implementation requirements in SPEC.md.

## Explorer toolbar refinement

The local Edge preview passed 11 interaction checks and 120 screen and window size checks with no overflow or runtime errors. The checks covered the wordmark, removal of the status strip, navigation between folders in the same view, independent tab history, search, and keyboard navigation in More. See `qa/shell-report.json` and `qa/final-rivet-home.png`.
