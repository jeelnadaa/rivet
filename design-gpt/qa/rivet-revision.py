"""Rivet design revision checks. Opens only local HTML. No server, backend or native operations."""
from pathlib import Path
from playwright.sync_api import sync_playwright
import json,importlib.util
ROOT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('dent',r'C:\Users\solarquack\.codex\plugins\cache\dent\dent\2.6.0\skills\dent\scripts\verify_page.py')
dent=importlib.util.module_from_spec(spec);spec.loader.exec_module(dent)
result={'journeys':[],'errors':[],'screens':[],'dialogs':[],'contrast':[]}
with sync_playwright() as p:
 b=p.chromium.launch(channel='msedge',headless=True)
 page=b.new_page(viewport={'width':1440,'height':1000},reduced_motion='reduce')
 page.on('pageerror',lambda e:result['errors'].append(str(e)))
 page.goto(ROOT.joinpath('index.html').as_uri());page.evaluate("document.fonts.load('16px Satoshi')")
 def run(name,fn):
  try:fn();result['journeys'].append({'name':name,'passed':True})
  except Exception as e:result['journeys'].append({'name':name,'passed':False,'error':str(e)});page.evaluate('modalDirty=false;document.querySelector("dialog").close()')
 def font():
  assert page.evaluate("document.fonts.check('16px Satoshi')")
  assert 'Rivet' in page.title()
  assert page.locator('.wordmark').inner_text()=='rivet'
  assert 'kern' not in page.locator('body').inner_text().lower()
 run('Rivet branding and locally loaded Satoshi',font)
 def drive():
  page.evaluate("RivetDesign.navigate('devices')")
  card=page.locator('[data-drive]').first;card.click(position={'x':60,'y':65})
  assert page.evaluate('route')=='devices'
  card.dblclick(position={'x':60,'y':65})
  assert page.evaluate('folder')=='C:\\'
  assert page.locator('.file-table').inner_text().find('Users')>=0
 run('Drive: single click selects, double click opens C root',drive)
 def folder():
  page.evaluate("RivetDesign.navigate('home')")
  card=page.locator('.folder-card').first;card.click();assert page.evaluate('route')=='home'
  card.focus();page.keyboard.press('Enter');assert page.evaluate('route')=='files'
 run('Folder: single click selects, Enter opens focused folder',folder)
 def open_with():
  page.evaluate("folder='Documents';RivetDesign.navigate('files')")
  page.locator('[data-preview]').first.click(button='right')
  assert page.locator('[data-action="modal:install"]').count()==1
  page.locator('[data-action="ctx-branch:open-with"]').click()
  page.locator('[data-action="open-app:Windows Notepad"]').click()
  assert page.locator('input[name=app]:checked').input_value()=='Windows Notepad'
  page.evaluate('modalDirty=false;document.querySelector("dialog").close()')
 run('Font install action and chosen Open with app survives submenu',open_with)
 def menu_keyboard():
  page.locator('[data-preview]').first.click(button='right')
  page.locator('[data-action="modal:properties"]').focus();page.keyboard.press('Enter')
  assert page.locator('#modal-title').inner_text()=='File properties'
  page.keyboard.press('Escape')
  page.evaluate("RivetDesign.navigate('home')");page.locator('.folder-card').first.focus();page.keyboard.press('Shift+F10')
  assert page.locator('[data-action="open-context-folder"]').count()==1
  page.keyboard.press('Escape')
 run('Context Enter activates focused action; keyboard folder menu matches mouse',menu_keyboard)
 def keybinds():
  page.evaluate("RivetDesign.openModal('shortcuts')")
  page.locator('#key-palette').fill('Ctrl+Shift+P')
  assert page.evaluate('keybindDraft.palette')=='Ctrl+Shift+P'
  page.locator('#key-rename').fill('Ctrl+Shift+P')
  assert page.locator('#modal-form button[type=submit]').is_disabled()
  page.locator('#key-rename').fill('F2');page.locator('#modal-form').evaluate('(f)=>f.requestSubmit()')
  page.keyboard.press('Control+k');assert not page.locator('#modal').evaluate('(d)=>d.open')
  page.keyboard.press('Control+Shift+p');assert page.locator('#command-query').count()==1
  page.keyboard.press('Escape')
  page.locator('#global-query').focus();page.keyboard.press('Control+Shift+p');assert page.locator('#command-query').count()==1
  page.keyboard.press('Escape');page.reload();assert page.evaluate("RivetUI.bindingFor('palette')")=='Ctrl+Shift+P'
  page.evaluate("prefs.keybinds={};savePrefs();render()")
 run('Typed remap, conflict, new/old dispatch, input scope and reload persistence',keybinds)
 def terminal():
  page.evaluate("RivetDesign.navigate('devices')")
  page.locator('[data-drive]').nth(1).click(button='right')
  page.locator('[data-action="ctx-branch:terminal"]').click()
  page.locator('[data-action="choose-terminal:Command Prompt (cmd.exe)"]').click()
  assert 'D:\\' in page.locator('#terminal-output').inner_text()
  page.evaluate("RivetDesign.openModal('terminal-profile')");page.locator('#f-directory').fill('D:\\Custom')
  page.locator('#modal-form').evaluate('(f)=>f.requestSubmit()')
  assert 'D:\\Custom' in page.locator('#terminal-output').inner_text()
 run('CMD context profile and edited working directory are preserved',terminal)
 def layout():
  page.evaluate("RivetDesign.navigate('layouts')")
  assert page.locator('[data-rivet="layout-preset:dual"]').count()==1
  page.locator('[data-rivet="layout-preset:focus"]').click()
  preview=page.locator('.layout-canvas [data-block=files] .block-content').inner_text()
  page.locator('[data-action="layout-open"]').click()
  applied=page.locator('.live-layout [data-block=files] .block-content').inner_text()
  assert preview==applied,(preview,applied)
  page.reload();assert page.locator('.live-layout').count()==1
  page.set_viewport_size({'width':390,'height':720})
  assert page.locator('.live-layout [data-block=files]').evaluate('(e)=>e.getBoundingClientRect().width')>220
  page.set_viewport_size({'width':1440,'height':1000});page.evaluate('RivetUI.resetLayout()')
 run('Dual preset, faithful shared block preview/apply, reload, compact reflow and reset',layout)
 def layout_controls():
  page.evaluate("RivetDesign.navigate('layouts')")
  page.locator('[data-block-dimension=w]').fill('6');page.locator('[data-block-dimension=w]').dispatch_event('change');page.wait_for_timeout(80)
  assert page.evaluate("RivetUI.getLayout().find(b=>b.id==='files').w")==6
  assert page.evaluate('validBlockLayout(RivetUI.getLayout())')
  page.locator('[data-action="layout-undo"]').click();page.wait_for_timeout(80)
  assert page.evaluate("RivetUI.getLayout().find(b=>b.id==='files').w")==7
 run('Block keyboard size control, collision constraints and undo',layout_controls)
 def plugins():
  page.evaluate("RivetDesign.navigate('plugins')")
  page.locator('[data-action="plugin-options:metadata"]').click()
  assert 'Code metadata' in page.locator('#modal').inner_text()
  page.locator('#f-renderer').select_option('Plain text fallback');page.locator('#modal-form').evaluate('(f)=>f.requestSubmit()')
  page.locator('[data-action="plugin-options:metadata"]').click()
  assert page.locator('#f-renderer').input_value()=='Plain text fallback'
  page.evaluate('modalDirty=false;document.querySelector("dialog").close()')
 run('Per-plugin settings retain the correct plugin identity and values',plugins)
 def updater():
  page.evaluate("RivetDesign.openModal('update')")
  assert 'jeelnadaa/rivet' in page.locator('#modal').inner_text()
  for state in ['available','none','offline','limited','blocked','restart']:
   page.evaluate('(s)=>RivetUI.setUpdateState(s)',state)
   assert page.locator('#modal').evaluate('(d)=>d.open')
  page.evaluate('document.querySelector("dialog").close()')
 run('Configured GitHub source and complete updater fixture states',updater)
 routes=page.evaluate('RivetDesign.routes');modals=page.evaluate('RivetDesign.modalNames')
 manifest=page.evaluate('({screens:Object.entries(routeTitles).map(([id,title])=>({id,title})),dialogs:Object.entries(modalDefinitions).map(([id,d])=>({id,title:d[0],action:d[3]}))})')
 ROOT.joinpath('manifest.json').write_text(json.dumps(manifest,indent=2),encoding='utf-8')
 for theme in ['dark','light']:
  page.evaluate('(t)=>{prefs.theme=t;savePrefs();render()}',theme)
  for width,height in [(320,600),(390,720),(768,720),(1024,800),(1440,1000),(1920,1080)]:
   page.set_viewport_size({'width':width,'height':height})
   for r in routes:
    page.evaluate('(r)=>RivetDesign.navigate(r)',r)
    ov=page.evaluate(dent.OVERFLOW_JS);internal=page.locator('#main').evaluate('(e)=>e.scrollWidth>e.clientWidth+1')
    result['screens'].append({'theme':theme,'width':width,'height':height,'route':r,'overflow':ov['overflow'],'internalOverflow':internal})
    if (theme=='dark' and width==1440) or (r in ['home','layouts'] and width in [320,768]):page.screenshot(path=str(ROOT/'qa'/f'rivet-{r}-{theme}-{width}.png'))
  page.set_viewport_size({'width':1440,'height':1000})
  for r in routes:
   page.evaluate('(r)=>RivetDesign.navigate(r)',r)
   problems=page.evaluate(dent.CONTRAST_JS)
   if problems:result['contrast'].append({'theme':theme,'route':r,'issues':problems})
 page.evaluate("prefs.theme='dark';savePrefs();RivetDesign.navigate('system')")
 for width in [320,768,1440]:
  page.set_viewport_size({'width':width,'height':720 if width==320 else 1000})
  for name in modals:
   page.evaluate('(n)=>{modalDirty=false;RivetDesign.openModal(n)}',name)
   ov=page.locator('#modal').evaluate('(e)=>({overflow:e.scrollWidth>e.clientWidth+1,left:e.getBoundingClientRect().left,right:e.getBoundingClientRect().right})')
   result['dialogs'].append({'width':width,'name':name,**ov,'a11y':page.evaluate(dent.A11Y_JS)})
   page.evaluate('modalDirty=false;document.querySelector("dialog").close()')
 page.set_viewport_size({'width':320,'height':600});page.evaluate("RivetDesign.navigate('home');RivetUI.openContext('file')")
 result['menu320']=page.locator('.context-menu').evaluate('(e)=>({left:e.getBoundingClientRect().left,right:e.getBoundingClientRect().right,bottom:e.getBoundingClientRect().bottom})')
 page.screenshot(path=str(ROOT/'qa'/'rivet-context-320.png'))
 b.close()
ROOT.joinpath('qa/rivet-revision-report.json').write_text(json.dumps(result,indent=2),encoding='utf-8')
print('Journeys',json.dumps(result['journeys']))
print('Screen cases',len(result['screens']),'overflow',[r for r in result['screens'] if r['overflow'] or r['internalOverflow']])
print('Dialog cases',len(result['dialogs']),'overflow',[r for r in result['dialogs'] if r['overflow']])
print('Contrast',result['contrast']);print('Errors',result['errors']);print('Menu320',result['menu320'])
