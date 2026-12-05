"""Capture real screens of the Rivet design prototype (served on 127.0.0.1:4173) for the launch film."""
from pathlib import Path
from playwright.sync_api import sync_playwright
OUT = Path(__file__).parent / 'shots'
BASE = 'http://127.0.0.1:4173/'
SHOTS = [
  ('home', 'home', None),
  ('files', 'files', None),
  ('panes2', 'files', "handleAction('panes:2')"),
  ('panes4', 'files', "handleAction('panes:4')"),
  ('grid', 'files', "handleAction('view:grid')"),
  ('archives', 'archives', None),
  ('downloads', 'downloads', None),
  ('storage', 'storage', None),
  ('search', 'search', None),
  ('operations', 'operations', None),
  ('sync', 'sync', None),
  ('settings', 'settings', None),
]
with sync_playwright() as p:
    b = p.chromium.launch()
    for theme in ('dark', 'light'):
        ctx = b.new_context(viewport={'width': 1600, 'height': 1000}, device_scale_factor=1.2, reduced_motion='reduce', color_scheme=theme)
        pg = ctx.new_page()
        for name, route, js in SHOTS if theme == 'dark' else SHOTS[:2]:
            pg.goto(BASE + '#' + route); pg.wait_for_timeout(700)
            pg.evaluate("document.fonts.ready")
            if js: pg.evaluate(js); pg.wait_for_timeout(400)
            pg.screenshot(path=str(OUT / f'{name}-{theme}.png'))
            print('shot', name, theme)
        ctx.close()
    b.close()
