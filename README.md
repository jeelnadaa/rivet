# Rivet

Windows file management suite specification and interactive design.

- [Product specification](SPEC.md)
- [Windows Explorer parity audit](EXPLORER-PARITY.md)
- [Interactive design and setup](design-gpt/README.md)
- [Design handoff](design-gpt/DESIGN.md)
- [Screen and dialog map](design-gpt/SCREEN-MAP.md)
- [Website and launch film (Cloudflare Pages)](site/README.md)

Open `design-gpt/index.html` in a browser. This repository currently contains a design prototype and specification, with sample file data and no native backend implementation.

For the Satoshi typeface, run `npm run fonts --prefix design-gpt` once. The setup retrieves the pinned, unmodified font from its official Fontshare source; the raw licensed font is intentionally not redistributed through this public source repository. Afterwards the design loads the font locally and works offline.
