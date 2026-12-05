# Rivet website

The landing page for Rivet: a static site deployed to Cloudflare Pages with Wrangler. It has no build step and no runtime dependencies. Every Download button links to the latest GitHub release: <https://github.com/jeelnadaa/rivet/releases/latest>.

```
site/
  wrangler.toml       Cloudflare Pages project ("rivet"), output dir ./public
  package.json        dev / deploy scripts (Wrangler 4)
  tools/copy_font.py  puts the pinned Satoshi font into public/ before dev and deploy
  public/             everything that is deployed
    index.html  launch.css  launch.js  _headers  og.png
    assets/     icon.svg, fonts/ (Satoshi + its licence)
    film/       rivet-launch-16x9.mp4, poster.jpg, captions (.vtt, .srt)
  film-src/           source of the launch film (not deployed)
```

## Run locally

```powershell
cd site
npm install
npm run dev
```

`npm run dev` serves `public/` through `wrangler pages dev`, so `_headers` applies as it will in production. Without Node, `python -m http.server 4180 --directory site/public` works too, but it ignores `_headers`.

## Deploy to Cloudflare Pages

```powershell
cd site
npx wrangler login
npm run deploy
```

The first deploy creates the `rivet` Pages project. Later deploys publish a new version. To deploy from Git instead, connect the repository in the Cloudflare dashboard and set the root directory to `site` and the output directory to `public`, with no build command. The Satoshi font file is not committed (see the font note), so a Git-connected build needs the font step: use `python tools/copy_font.py` as the build command.

After the first deploy, set absolute URLs for `og:image` in `index.html` once the final domain is known; some social crawlers ignore relative image URLs.

## Font licence

Satoshi (Indian Type Foundry) is used under the ITF Free Font Licence, which is kept next to the file in `public/assets/fonts/FFL.txt`. As in `design-gpt`, the raw font is not committed. `tools/copy_font.py` copies it from `design-gpt/assets/fonts`, fetching it from Fontshare first if needed, and checks the pinned SHA-256. Review the FFL's web-use terms before the site goes public.

## The launch film

`film-src/` builds the 40-second launch film "Fastened" from code: `composition.html` renders every frame from a time value, `timeline.json` drives both picture and sound, and `score_rivet.py` writes an original score with no samples. Product shots in `film-src/shots/` are real captures of the design prototype (`capture.py`, with `npm start` running in `design-gpt`).

```powershell
cd site/film-src
python capture.py
python score_rivet.py
python render.py stills --every 1
python render.py video --ratio 16x9
```

Then put the score on the picture and encode for the web (Cloudflare Pages accepts files up to 25 MiB):

```powershell
ffmpeg -i out/film-16x9.mp4 -i out/score.wav -map 0:v -map 1:a -c:v libx264 -preset slow -crf 21 -maxrate 6M -bufsize 12M -pix_fmt yuv420p -color_range tv -colorspace bt709 -color_primaries bt709 -color_trc bt709 -c:a aac -b:a 256k -movflags +faststart ../public/film/rivet-launch-16x9.mp4
```
