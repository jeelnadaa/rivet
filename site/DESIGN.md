# Rivet website and launch film: design notes

Status: draft until the owner approves. Date: 2026-12-05. Builds on the app's own system in `design-gpt/DESIGN.md`, with the same tokens, Satoshi, folder art and lime-on-graphite. No second design system.

## Concept

**A rivet fastens loose plates into one structure.** Rivet the app fastens scattered file tools into one window, so the page and the film literally rivet things together. The custom RIVET lettering is built from stroked plates joined by lime rivets. Every transition in the film is a rivet being driven in.

Mood: forceful, precise, tactile. Anti-words: glossy, corporate.
Category cliché: the blue gradient "productivity app" hero with a floating laptop screenshot. Rivet diverges on type (custom plate lettering and variable-weight kinetic type), colour (graphite and lime) and motion (impact physics rather than fades).

## Decision log

| Decision | Choice | Why | Source |
|---|---|---|---|
| Signature | Plate-and-rivet RIVET lettering, drawn then riveted | A brand mark only this product can own; ties to the name | Agent judgment |
| Type | Satoshi Variable 300–900, weight driven by pointer, scroll and time | One family already licensed for the app; the weight axis is the kinetic device | User (Satoshi), DENT `motion-graphics.md` |
| Colour | App tokens, four themes (Graphite, Daylight, OLED, High contrast) | Same product, same palette; the theme switcher is itself a demo | `design-gpt/DESIGN.md` |
| Primary action | Download for Windows: GitHub latest release | Owner request | User |
| Scroll story | Pinned window splits 1 → 2 → 4 panes, selection rectangle, drag, transfer | Shows the product's core idea instead of claiming it | DENT `recipes/landing-page.md` |
| Proof | Only product facts from SPEC.md; no numbers, logos or quotes | Nothing to prove yet beyond what the product does | DENT §3 non-negotiable 2 |
| Film transition grammar | Rivet drop, sink and double shockwave ring; circle reveal of the next scene | One grammar, from the concept | DENT `video-creative-direction.md` |
| Film product truth | Real captures of the design prototype in ≥ 60 % of screen time from 10 s onward | No mock UI | DENT `video-types-and-craft.md` §2b |
| Score | Own stereo engine in `score_rivet.py`: D minor at 120 bpm, tuned anvil hits on the chord, rivet pings that play the arpeggio, folder thuds timed by the picture's own physics, key clacks, stamps, sidechained rolling bass, lead hook, D major sonic logo | First pass sounded generic; every sound now comes from the film's world | User feedback + Agent judgment |
| Hosting | Static Cloudflare Pages via Wrangler, no build step | Owner request | User |
| Implementation | CSS scroll-driven animations (`view()`, `scroll()`), `@property`, popover, view transitions, `@starting-style`, `linear()` springs | Native platform first; progressive enhancement | MWG `scroll-entry-exit-effects`, `parallax-scroll-effects`, `scroll-progress-indicator` |

## Motion inventory (page)

| ID | Motion | Trigger | Reduced motion / Motion off |
|---|---|---|---|
| M1 | Wordmark plates draw, 18 rivets punch with shockwaves and a thud; click replays | Load, click | Static, fully drawn |
| M2 | 3D folder field with pointer and scroll parallax and a slow bob | Pointer, scroll, time | Static |
| M3 | Per-letter weight field following the pointer; idle weight wave | Pointer, time | Fixed weight |
| M4 | Wordmark tilts toward the pointer | Pointer | None |
| M5 | Shortcut belts loop in opposite directions and skew with scroll speed; pause on hover or focus | Time, scroll | Stopped |
| M6 | "Your hands already know Rivet." words gain weight as they scroll in | Scroll (`view()`) | Final weight |
| M7 | Habit cards reveal with staggered ranges; each card's art loops | Scroll, time | Static |
| M8 | Pinned scroll story: window untilts, panes split to 2 then 4, selection rectangle, 3-item drag, transfer bar | Scroll (scrubbed) | Scrubbed, without the smoothing lag |
| M9 | Headline letters rise with a spring stagger | In view | Visible |
| M10 | Eight module cards with their own motion graphics, 3D tilt and spotlight | Time, pointer | Static |
| M11 | Drag-and-drop playground with spring-open folders, tilt by drag speed and drop bursts | Pointer, keyboard | Works, no bursts |
| M12 | "No" stamps and strike-throughs drawn by scroll | Scroll (`view()`) | Final state |
| M13 | Theme change as a circular view transition from the click point | Click | Instant |
| M14 | Film frame straightens and scales as it scrolls in; finale letter-spacing pull-in | Scroll | Final state |
| M15 | Magnetic buttons and a lime cursor ring (fine pointers only) | Pointer | None |
| M16 | Header condenses; scroll progress bar; scrollspy underline | Scroll | Same (not animation) |

A **Motion** button in the header pauses every looping animation (WCAG 2.2.2) and is remembered.

## Film: "Fastened" (40 s, 16:9)

| Time | Scene | Kinetic device |
|---|---|---|
| 0–4 | Every file. Every folder. Every drive. | Words slam on the beat with squash and stretch; lines stack and shrink; at 3 s every letter falls apart with gravity and spin |
| 4–8 | Folders rain, bounce and pile up. A rivet drives in and pins them into a grid; RIVET draws plate by plate and rivets pop on 16ths | Physics, spring ordering, lettering |
| 8–10 | Every file. Fastened in one place. | Weight axis sweeps 900 → 380 and 300 → 880 |
| 10–16 | Real Files view flies in from a 3D tilt. Explorer keys slam onto it. A selection rectangle draws over real rows | 3D camera, key presses |
| 16–20 | One window, two panes, four: lime split lines cut the frame; a 3-item drag crosses panes | Wipes as panes |
| 20–28 | Archives, Downloads, Search, Transfers, Storage, Sync, Settings, then all of them, one per beat bar | Door-swing cards over scrolling giant words, colour per tool |
| 28–33 | No AI. No telemetry. No accounts. No ads. Works offline. | Stamps and strikes; background alternates once per second, never more than 3 flashes per second |
| 33–35 | Fasten everything. | Travelling weight wave |
| 35–40 | End card: RIVET, "A file manager for Windows.", "Download · github.com/jeelnadaa/rivet" | Lettering and rivets; held 3.7 s |

Captions: `film/rivet-launch.vtt` and `.srt` describe every on-screen line, as a description track. No narration.

## Licences

| Asset | Source | Licence |
|---|---|---|
| Satoshi Variable | Fontshare, Indian Type Foundry | ITF FFL (in `public/assets/fonts/FFL.txt`); file not committed |
| RIVET lettering, folder art, icons, page code | Original to this project | Project |
| Film product shots | Captures of this project's design prototype | Project |
| Film score and sound effects | Synthesised by `score.py` / `score_rivet.py` (DENT video kit, Apache-2.0 tooling) | Project; no samples |
| Consolas / Segoe UI | Installed system fonts, referenced only | Not redistributed |

## Changelog

- 2026-12-05: Score rebuilt after owner feedback ("bad and generic"); 16:9 only.
- 2026-12-05: First version. Landing page, launch film in two ratios, Cloudflare Pages setup, Download → latest GitHub release.
