"""Reproducible browser checks for the isolated design prototype; no real file operations."""
from pathlib import Path
import importlib.util,json,time
from playwright.sync_api import sync_playwright
ROOT=Path(__file__).resolve().parents[1]
skill=Path(r'C:\Users\solarquack\.codex\plugins\cache\dent\dent\2.6.0\skills\dent\scripts\verify_page.py')
spec=importlib.util.spec_from_file_location('dent_verify',skill)
dent=importlib.util.module_from_spec(spec);spec.loader.exec_module(dent)
report={'screens':[],'dialogs':[],'journeys':[],'errors':[]}
with sync_playwright() as p:
 b=p.chromium.launch(channel='msedge',headless=True)
 page=b.new_page(viewport={'width':1440,'height':1000},reduced_motion='reduce')
 page.on('pageerror',lambda e:report['errors'].append(str(e)))
 page.goto(ROOT.joinpath('index.html').as_uri())
 page.wait_for_function('window.RivetDesign')
 routes=page.evaluate('RivetDesign.routes')
 for theme in ['dark','light']:
  page.evaluate('(t)=>{prefs.theme=t;savePrefs();render()}',theme)
  for width in [320,390,768,1024,1440,1920]:
   page.set_viewport_size({'width':width,'height':1000 if width>768 else 844})
   for route in routes:
    page.evaluate('(r)=>RivetDesign.navigate(r)',route)
    overflow=page.evaluate(dent.OVERFLOW_JS)
    a11y=page.evaluate(dent.A11Y_JS)
    report['screens'].append({'theme':theme,'width':width,'route':route,'overflow':overflow,'a11y':a11y})
    if route=='home' or (width==1440 and theme=='dark'):
     page.screenshot(path=str(ROOT/'qa'/f'{route}-{theme}-{width}.png'))
 page.set_viewport_size({'width':1440,'height':1000})
 page.evaluate("prefs.theme='dark';savePrefs();RivetDesign.navigate('system')")
 for width in [320,768,1440]:
  page.set_viewport_size({'width':width,'height':1000})
  for name in page.evaluate('RivetDesign.modalNames'):
   page.evaluate('(n)=>RivetDesign.openModal(n)',name)
   overflow=page.evaluate('''()=>{const d=document.querySelector('dialog');return {viewport:innerWidth,width:d.getBoundingClientRect().width,scroll:d.scrollWidth,client:d.clientWidth,bodyScroll:document.documentElement.scrollWidth}}''')
   a11y=page.evaluate(dent.A11Y_JS)
   report['dialogs'].append({'width':width,'name':name,'overflow':overflow,'a11y':a11y})
   if width==1440 and name in ['compress','preview','conflict','sync-review','add-download','new-connection']:
    page.screenshot(path=str(ROOT/'qa'/f'modal-{name}.png'))
   page.evaluate('modalDirty=false;document.querySelector("dialog").close()')
 page.set_viewport_size({'width':1440,'height':1000})
 def journey(name,fn):
  try:fn();report['journeys'].append({'name':name,'passed':True})
  except Exception as e:report['journeys'].append({'name':name,'passed':False,'error':str(e)})
 def create_rename_recycle():
  page.evaluate("RivetDesign.navigate('files');RivetDesign.openModal('new-folder')")
  page.locator('#f-name').fill('QA fixture folder');page.locator('#modal-form').evaluate('(f)=>f.requestSubmit()')
  assert page.evaluate("RivetDesign.getFiles().some(f=>f.name==='QA fixture folder')")
  fid=page.evaluate("RivetDesign.getFiles().find(f=>f.name==='QA fixture folder').id")
  page.evaluate('(id)=>{selected=id;RivetDesign.openModal("rename")}',fid)
  page.locator('#f-name').fill('QA renamed folder');page.locator('#modal-form').evaluate('(f)=>f.requestSubmit()')
  assert page.evaluate("RivetDesign.getFiles().some(f=>f.name==='QA renamed folder')")
  page.evaluate("RivetDesign.openModal('delete')");page.locator('#modal-form').evaluate('(f)=>f.requestSubmit()')
  assert not page.evaluate("RivetDesign.getFiles().some(f=>f.name==='QA renamed folder')")
  page.evaluate("handleAction('undo')")
  assert page.evaluate("RivetDesign.getFiles().some(f=>f.name==='QA renamed folder')")
 journey('Create → rename → recycle → undo sample item',create_rename_recycle)
 def search():
  page.evaluate("RivetDesign.navigate('search')");page.locator('#page-query').fill('ext:pdf');page.locator('#page-search').evaluate('(f)=>f.requestSubmit()')
  assert page.locator('.file-table tbody tr').count()==1
 journey('Search by extension',search)
 def palette():
  page.keyboard.press('Control+k');page.locator('#command-query').fill('storage')
  page.locator('#command-query').fill('settings');page.keyboard.press('Enter')
  assert page.locator('h1').inner_text()=='Feels like your workspace.'
 journey('Keyboard command palette → settings',palette)
 def download():
  n=len(page.evaluate('RivetDesign.getJobs()'));page.evaluate("RivetDesign.openModal('add-download')")
  page.locator('#f-url').fill('https://example.com/sample.zip');page.locator('#f-name').fill('Sample.zip')
  page.locator('#modal-form').evaluate('(f)=>f.requestSubmit()')
  assert len(page.evaluate('RivetDesign.getJobs()'))==n+1
 journey('Validated download → sample queue',download)
 def dirty():
  page.evaluate("RivetDesign.openModal('new-folder')");page.locator('#f-name').fill('Unsaved edits');page.keyboard.press('Escape')
  assert page.locator('#modal').evaluate('(d)=>d.open')
  assert page.locator('#dirty-guard').is_visible()
  page.locator('[data-action="discard-modal"]').click()
  assert not page.locator('#modal').evaluate('(d)=>d.open')
 journey('Unsaved dialog edits → Escape guard → discard',dirty)
 def pause():
  page.evaluate("RivetDesign.navigate('operations')");page.locator('[data-action="pause:1"]').click()
  assert page.evaluate('RivetDesign.getJobs()[0].state')=='Paused'
  page.locator('[data-action="pause:1"]').click()
  assert page.evaluate('RivetDesign.getJobs()[0].state')=='Running'
 journey('Pause and resume operation',pause)
 def panes():
  for n in [2,3,4,1]:
   page.evaluate('(n)=>handleAction("panes:"+n)',n)
   assert page.locator('.pane').count()==(n if n>1 else 0)
 journey('Single / dual / triple / quad pane layouts',panes)
 def reduced():
  page.evaluate("RivetDesign.navigate('home')")
  page.wait_for_timeout(350)
  assert page.evaluate('document.getAnimations().filter(a=>a.playState==="running").length')==0
 journey('Reduced motion: no running animations',reduced)
 page.evaluate("RivetDesign.navigate('home')")
 report['contrastDark']=page.evaluate(dent.CONTRAST_JS)
 page.evaluate("prefs.theme='light';savePrefs();render()")
 report['contrastLight']=page.evaluate(dent.CONTRAST_JS)
 report['motion']=page.evaluate('''()=>({cssAnimations:document.getAnimations().length,reduced:matchMedia('(prefers-reduced-motion:reduce)').matches})''')
 b.close()
ROOT.joinpath('qa/report.json').write_text(json.dumps(report,indent=2),encoding='utf-8')
failures=[r for r in report['screens'] if r['overflow']['overflow']]
print('Screens:',len(report['screens']),'page overflows:',len(failures),flush=True)
print('Dialogs:',len(report['dialogs']),'content overflows:',len([r for r in report['dialogs'] if r['overflow']['scroll']>r['overflow']['client']+1]),flush=True)
print('Journeys:',json.dumps(report['journeys']),flush=True)
print('Runtime errors:',report['errors'],flush=True)
print('Page overflow cases:',[(r['theme'],r['width'],r['route']) for r in failures],flush=True)
