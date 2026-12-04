"""Fetch Rivet's UI font from its official source. No installation, server or backend."""
from pathlib import Path
from urllib.request import Request, urlopen
from zipfile import ZipFile
from io import BytesIO
import hashlib,json

root=Path(__file__).resolve().parents[1]
target=root/'assets/fonts'
provenance=json.loads((target/'provenance.json').read_text(encoding='utf-8'))
font=target/'Satoshi-Variable.woff2'
if font.exists() and hashlib.sha256(font.read_bytes()).hexdigest()==provenance['sha256']:
 print('The original Satoshi UI font is already available locally.')
else:
 request=Request(provenance['source'],headers={'User-Agent':'Rivet-design-font-setup/1.0'})
 with urlopen(request,timeout=30) as response:
  package=response.read(20*1024*1024+1)
 if len(package)>20*1024*1024:raise SystemExit('Official font package exceeds the expected bound.')
 with ZipFile(BytesIO(package)) as archive:
  content=archive.read('Satoshi_Complete/Fonts/WEB/fonts/Satoshi-Variable.woff2')
 if hashlib.sha256(content).hexdigest()!=provenance['sha256']:
  raise SystemExit('The official package changed. Review its current license and provenance before updating the pinned font.')
 target.mkdir(exist_ok=True,parents=True)
 font.write_bytes(content)
 print('Fetched the original Satoshi UI font directly from Fontshare. No system font was installed.')
