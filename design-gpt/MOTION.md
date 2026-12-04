# Rivet motion system

Character: precise, tactile, responsive. No animation delays access to file data or operation controls. Static sample progress never pretends to be a running benchmark.

Tokens: fast 140ms, normal 240ms, slow 420ms; primary easing `cubic-bezier(.2,.8,.2,1)`. Native port should use equivalent compositor curves and refresh-rate-aware timing.

| ID | Element / trigger | Effect | Timing | Reduced motion |
|---|---|---|---|---|
| M01 | Hover folder | Paper lifts; front tilts/opening depth | 380ms ease | Immediate color/border only |
| M02 | Press button/card | Scale to .97, release to rest | 140ms | No scale |
| M03 | Enter workspace | Content settles upward with fade | 380ms | Immediate |
| M04 | Folder set entry | Small stagger, 55ms per card | 460ms | Immediate |
| M05 | Inspector selection | Panel settles from side | 400ms | Immediate |
| M06 | Modal open/close | Fade + 12px/3% scale; backdrop | 240ms | 100ms opacity only |
| M07 | Palette open/search | Modal transition; command row stagger | 240ms + 20ms rows | Immediate rows; short fade |
| M08 | View/pane layout | View Transition snapshot continuity; pane settle | 280–400ms | Direct update |
| M09 | Switch | Thumb traverses track | 180ms | Direct checked state |
| M10 | Progress update | Width interpolation from prior real state | 500ms | Direct width |
| M11 | Success / Undo toast | Settles upward; check resolves | 350–450ms | Immediate static toast |
| M12 | Preview/model controls | Zoom or wireframe orbit sample | 300–700ms | Direct state |
| M13 | Tab drag | Native drag image/reorder and immediate drop | Pointer-driven | Immediate layout |

Loading skeleton shimmer is finite (three 1.5s cycles), cancelable from state preview, and off under reduced motion. No flashing or sound. Tooltips are accessible-name supplements, not required instructions. Hover artwork is optional on touch.

Preference precedence: OS reduced-motion or app reduced-motion disables spatial choreography. The app toggle is reachable in Appearance. State changes remain visible and complete; nothing depends on animationend.

Implementation: CSS transforms/opacity, progressive same-document View Transitions; native dialog uses display/overlay discrete transitions. Unsupported view transitions fall back to immediate layout. Header/toolbars remain outside the named workspace view. Shared names are unique.

Verification evidence: `qa/report.json` reduced-motion journey, `qa/motion-report.json` interaction snapshots, viewed screenshots, independent visual review. Smoothness was observed through browser interactions; no claim of native 60/120Hz frame budgets is made.


## Rivet revision motion

M14 — Context/submenu and shell-suggestion entry: 180ms opacity + 5px/1.5% settle; immediate static state under reduced motion. Menu focus/activation never waits for this transition.

M15 — Block drag/resize: direct pointer-captured feedback while moving; snap to constrained grid on release, no rotation; keyboard position/size controls announce new coordinates and retain focus. Compact layouts use explicit controls. Preview and applied rows share 70px + 10px gap. User-driven movement remains under pointer control with no decorative continuation.

M16 — Customization: corner/accent/icon changes preview immediately. App and OS reduced motion suppress spatial animation. No updater loops/progress are presented as real activity; every update state is a labeled fixture.
