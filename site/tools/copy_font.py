"""Put the original Satoshi WOFF2 in public/ before dev or deploy.
The font binary is not committed (see the root .gitignore); it is fetched from Fontshare by design-gpt/tools/fetch_satoshi.py."""
import hashlib, json, shutil, subprocess, sys
from pathlib import Path

site = Path(__file__).resolve().parents[1]
design = site.parent / 'design-gpt'
src = design / 'assets/fonts/Satoshi-Variable.woff2'
dst = site / 'public/assets/fonts/Satoshi-Variable.woff2'
want = json.loads((design / 'assets/fonts/provenance.json').read_text(encoding='utf-8'))['sha256']
if not src.exists():
    subprocess.run([sys.executable, str(design / 'tools/fetch_satoshi.py')], check=True)
if hashlib.sha256(src.read_bytes()).hexdigest() != want:
    raise SystemExit('Satoshi does not match the pinned checksum; not copying it.')
dst.parent.mkdir(parents=True, exist_ok=True)
if not dst.exists() or dst.read_bytes() != src.read_bytes():
    shutil.copyfile(src, dst)
shutil.copyfile(design / 'assets/fonts/FFL.txt', dst.parent / 'FFL.txt')
print('Satoshi ready in public/assets/fonts')
