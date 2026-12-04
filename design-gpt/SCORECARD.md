# Rivet design scorecard

Date: 2026-12-04. Round: improve-2. This is a design evaluation of the browser prototype. It is not a benchmark or native release certification.

## Open blockers

None for the interactive design scope. Native implementation requirements remain unimplemented and are explicitly separated in SCREEN-MAP.md.

## Independent reviewers

| Reviewer | Fresh context? | Final outcome |
|---|---|---|
| Visual | Yes | Accept after responsive/modal/data-visualization fixes |
| UX | Yes | Accept for design prototype; 8.5/10 independent usability |
| Engineering | Yes | Accept after one display-path correction; behavioral recheck passed |

## User requirements (double weight)

| Requirement | Score | Evidence |
|---|---|---|
| Read and translate SPEC.md | 9 | Domain-by-domain map and explicit native boundaries in SCREEN-MAP.md |
| All major screens, modals, components | 9.5 | 19 routes, 68 discoverable dialogs, 12-format preview gallery, universal state lab |
| Rich smooth motion | 9 | Native dialogs, folder object motion, press, palette, view transitions, pane/inspector/state/success motion; live motion report |
| Final coherent app design | 9 | Shared visual tokens, four themes, real interactions, three independent review cycles |
| Save in design-gpt | 10 | All artifacts and runtime isolated in requested directory |

## Quality

| Line | Score | Evidence / limit |
|---|---|---|
| Hierarchy / visual craft | 9 | Desktop screenshots; independent visual acceptance |
| Distinctiveness | 9 | Sculpted folders, graphite work plane, original poster/doc/icon artwork |
| UX task completion | 8.5 | Independent reviewer score; sample workflows exercised |
| States / recovery | 9 | Nine common states plus specific recovery dialogs; dirty edit guards |
| Consistency | 9 | One token/component system across every tool |
| Responsiveness | 9 | 320–1920 matrix, internal overflow fixes, modal-size checks |
| Accessibility in browser scope | 8.5 | Labels, focus recovery, keyboard, sampled contrast, reduced motion; no native AT certification claimed |
| Content honesty | 9.5 | Sample labeling, unknown values, no native execution or speed claims |
| Engineering / platform | 8.5 | Escaped input, correct target context, native dialog, dependency-free code; reviewer checks |
| Motion | 9 | Live transform/animation inspection and reduced-motion check |

**Weighted overall: 9.1/10.** Lowest lines: usability, browser accessibility breadth, engineering maintainability at 8.5. Scores are judgments anchored to the listed evidence, not externally standardized ratings.

## Improvement rounds

1. Corrected unsafe input rendering, target selection, job cancellation, recycle confirmations, tab/pane paths, empty folders, dirty shortcuts, date filtering, batch consistency, and focus return.
2. Corrected modal scrolling, treemap areas, compact search/dock, four-theme contrast, internal overflow, active-pane create/paste destination, and component disabled state.

## Remaining implementation work

Translate this design into the spec's native Rust stack, validate UI Automation/Narrator/IME/DPI/RTL, implement real services and state machines, profile native frame/listing budgets, and qualify Windows integrations/codecs/security/installers. These are implementation-stage gates, not hidden prototype features.

## Attribution

- User: complete final design, all-out motion, bold studio direction, no sound, design-gpt destination.
- DENT: direction process, scope/state sweep, safety/recovery patterns, token/component method, motion inventory, independent reviews.
- MWG: native dialogs, progressive view transitions, per-effect reduced motion, native surfaces/validation.
- Agent judgment: Industrial Studio identity, original CSS/SVG artwork, composition and product copy.
- Override: Windows system typography instead of a downloaded fresh web font, for native fidelity and offline operation.


## Rivet owner revision

Final design revision: 20 screens, 75 dialogs, Satoshi/softer surfaces, detailed Explorer menus, editable command registry, accurate shared block preview/apply, plugin customization and GitHub updater UI/spec. Three independent focused rechecks pass after fixes. Evidence: qa/rivet-revision-report.json, qa/rivet-final-polish.json, REVISION-PLAN.md and REVIEW.md. Current design self-score: 9.0/10; native behavior is deliberately unimplemented in this design-only request. No native updater/service performance or release certification is implied.
