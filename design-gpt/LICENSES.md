# Assets and licenses

| Asset / technology | Source | Distribution |
|---|---|---|
| Rivet symbol / app icon | Original SVG made for this project | Included in assets/icon.svg |
| Sculpted folders | Original CSS geometry made for this project | Included in styles.css |
| Forma poster / document / media / cube samples | Original CSS/HTML artwork and fictional file fixtures | Included in source; not third-party brand artwork |
| Interface line icons | Original SVG path set authored for this project | Embedded in app.js |
| Satoshi Variable | Official Fontshare download, Indian Type Foundry | Unmodified application UI embedding; ITF FFL v2.0 (17 Aug 2026), retained in assets/fonts/FFL.txt |
| Segoe UI Variable / Segoe UI | Windows installed system fonts, Microsoft | Referenced via CSS only; no font files bundled |
| Arial, Consolas, Courier New, Georgia | Installed system fonts | Referenced fallbacks/direction tiles only; not redistributed |
| Runtime | Browser platform + Node standard library for optional preview server | No third-party runtime packages bundled |
| DENT skill / scripts | Installed dent plugin, Apache-2.0 metadata | Consulted/run as tooling; not copied into runtime |
| MWG guidance | DENT offline snapshot; Google/Chrome guidance | Consulted as implementation guidance; no runtime copy |
| Playwright | Local verification environment | Verification tooling only; not bundled in app |

No external imagery, paid fonts, copyrighted product screenshots, customer logos, cloud assets, or audio are used. All fixture values are sample data. Rivet is the owner-selected product name; Studio/Forma are sample design names; trademark clearance remains an owner decision before product release.


Satoshi was obtained directly from https://api.fontshare.com/v2/fonts/download/satoshi (official family page: https://www.fontshare.com/fonts/satoshi). Section 01 of the retained official license permits own-application self-hosting and desktop embedding. The original WOFF2 is not modified, subset, converted or provided as a font library. Independent font redistribution/service-provider transfer and third-party font-editor use are restricted; this inclusion is for Rivet's own interface only.


Public source distribution: the raw font binary is excluded by .gitignore. `tools/fetch_satoshi.py` retrieves the exact unmodified font directly from Fontshare and verifies the recorded SHA-256. This preserves local application UI embedding without independently distributing the font through a public source repository. The license/provenance remain included. After first setup, the design needs no font network requests.
