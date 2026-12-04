/* Shared constraints/rendering for the layout editor and applied workspace. */
function validBlockLayout(blocks){return Array.isArray(blocks)&&blocks.length>0&&blocks.length<=9&&blocks.filter(b=>b.id==='files').length===1&&new Set(blocks.map(b=>b.id)).size===blocks.length&&blocks.every(b=>Object.hasOwn(RIVET_BLOCKS,b.id)&&['x','y','w','h'].every(k=>Number.isInteger(b[k]))&&b.x>=0&&b.y>=0&&b.w>=2&&b.h>=(b.id==='files'?3:1)&&b.h<=10&&b.x+b.w<=12&&b.y+b.h<=120)&&blocks.every((b,i)=>blocks.slice(i+1).every(other=>!overlaps(b,other)))}

function overlaps(a,b){return a.x<b.x+b.w&&a.x+a.w>b.x&&a.y<b.y+b.h&&a.y+a.h>b.y}
function layoutFileItems(index=0){const path=index===1?(paneLocations[1]||'Studio backup'):(paneLocations[0]||folder);return files.filter(f=>path==='All files'||f.location===path)}
function fileBlockContents(index=0){const path=index===1?(paneLocations[1]||'Studio backup'):(paneLocations[0]||folder),items=sortExplorerItems(layoutFileItems(index));return `<section class="layout-file-surface" data-pane="${index}"><div class="row spread wrap"><h3>${esc(path)}</h3>${chip(items.length+' items')}</div><p class="block-file-hint">Single click selects · Double click opens</p>${table(items,true,route!=='layouts')}<div class="block-file-actions">${btn('Open','open-selected','folder','small')}${btn('View options','view-menu','more','small')}</div></section>`}
function constrainBlock(block,all){block.w=Math.max(2,Math.min(12,Number(block.w)||2));block.h=Math.max(block.id==='files'?3:1,Math.min(10,Number(block.h)||1));block.x=Math.max(0,Math.min(12-block.w,Number(block.x)||0));block.y=Math.max(0,Math.min(45,Number(block.y)||0));let attempts=0;while(all.some(b=>b.id!==block.id&&overlaps(b,block))&&attempts++<50)block.y++;return block}
function stashLayoutUndo(){blockUndo.push(copyBlocks(blockDraft));if(blockUndo.length>20)blockUndo.shift()}
function orderedBlocks(blocks){return [...blocks].sort((a,b)=>a.y-b.y||a.x-b.x)}
function blockStyle(block){return `grid-column:${block.x+1}/span ${block.w};grid-row:${block.y+1}/span ${block.h}`}
function blockContents(id,preview=false){switch(id){
case 'places':return `<div class="block-places">${['Home','This PC',...folders,'Downloads'].map(n=>`<button type="button" data-action="${n==='Home'?'route:home':n==='This PC'?'route:devices':'folder:'+n}">${icon(n==='This PC'?'storage':'folder')}${n}</button>`).join('')}</div>`;
case 'files':return fileBlockContents(0);
case 'files-secondary':return fileBlockContents(1);
case 'inspector':return inspector(files.find(f=>f.id===selected)||initialFiles[0]);
case 'operations':return `<div class="block-operation-preview"><div class="row"><span class="transfer-symbol">${icon('transfer')}</span><div class="grow"><h3>Brand assets → Studio backup</h3><p>Sample transfer · 68%</p></div></div><div class="bar"><span style="width:68%"></span></div>${btn('View queue','route:operations','chevron','small')}</div>`;
case 'terminal':return `<div class="terminal"><b>${esc(terminalProfile)}</b>\n${esc(currentLocation())}\n\n<span>Terminal block · Design only</span></div>${btn('Choose profile','modal:terminal-profile','down','small')}`;
case 'search':return `<div class="block-search-preview">${icon('search')}<span class="grow">Search files, locations, or commands</span><kbd>${esc(bindingFor('palette'))}</kbd></div>`;
case 'toolbar':return `<div class="row wrap">${btn('New','modal:new-folder','plus','primary')}${ib('copy','copy','Copy')}${ib('paste','paste','Paste')}${ib('archive','modal:compress','Compress')}${ib('more','file-menu','More file actions')}</div>`;
case 'plugin':return `<div class="plugin-block-preview"><span class="tool-icon">${icon('plugin')}</span><h3>${pluginEnabled.markdown?'Markdown inspector':'Plugin disabled'}</h3><p>${pluginEnabled.markdown?'A scoped, read-only plugin panel.':'Your block position is preserved. Re-enable or replace this panel.'}</p>${btn(pluginEnabled.markdown?'Plugin settings':'Manage plugins',pluginEnabled.markdown?'plugin-options:markdown':'route:plugins','settings','small')}</div>`;
default:return ''}}
function blockCard(block,editing=false){return `<article class="rivet-block ${block.id===activeBlock&&editing?'active-block':''}" style="${blockStyle(block)}" data-block="${block.id}"><header class="block-header"><button type="button" class="block-handle" data-block-drag="${block.id}" data-rivet="select-block:${block.id}" aria-label="Move ${RIVET_BLOCKS[block.id][0]} block" title="Drag to move or select for position controls">${icon(RIVET_BLOCKS[block.id][1])}<span>${RIVET_BLOCKS[block.id][0]}</span><span class="handle-dots" aria-hidden="true">⠿</span></button>${editing&&block.id!=='files'?`<button type="button" class="icon-button" data-rivet="remove-block:${block.id}" aria-label="Remove ${RIVET_BLOCKS[block.id][0]} block">${icon('close')}</button>`:''}</header><div class="block-content">${blockContents(block.id,editing)}</div>${editing?`<button class="block-resize" type="button" data-block-resize="${block.id}" data-rivet="select-block:${block.id}" aria-label="Resize ${RIVET_BLOCKS[block.id][0]} block; size fields are available below">↘</button>`:''}</article>`}
function layoutsScreen(){const b=blockDraft.find(b=>b.id===activeBlock)||blockDraft[0];activeBlock=b.id;const rows=Math.max(...blockDraft.map(b=>b.y+b.h),8);return `${heading('A workspace that fits you.','Move the blocks. Keep your flow. Preview and apply the same layout.',`<div class="row wrap">${btn('Undo','layout-undo','back')}${btn('Apply layout','layout-apply','check','primary')}</div>`,'LAYOUT EDITOR')}<div class="layout-toolbar"><div class="layout-preset-group"><span class="eyebrow">START WITH</span>${Object.keys(RIVET_PRESETS).map(p=>`<button class="chip" data-rivet="layout-preset:${p}">${p[0].toUpperCase()+p.slice(1)}</button>`).join('')}</div><div class="row wrap">${btn('Add block','block-library','plus','small')}${btn('Save as…','layout-save','','small')}${btn('Export','layout-export','external','small')}<button class="btn small" type="button" data-action="layout-import">${icon('folder')}<span>Import</span></button><input id="layout-import" type="file" accept=".json,application/json" hidden>${btn('Reset','layout-reset','refresh','small')}</div></div><div class="layout-explanation">${icon('info')} Drag a block to an open spot or over another block to swap. Both landing positions appear before you let go.</div><div class="layout-preview-controls"><div class="row wrap"><span class="eyebrow">PREVIEW WIDTH</span>${['wide','tablet','compact'].map(n=>`<button class="chip ${layoutPreviewWidth===n?'lime':''}" data-rivet="layout-preview:${n}">${n}</button>`).join('')}</div>${chip('12 columns · Live content preview','purple')}</div><div class="layout-preview-scroll"><div class="layout-canvas preview-${layoutPreviewWidth}" style="--layout-rows:${rows}" aria-label="Layout preview with movable blocks">${orderedBlocks(blockDraft).map(b=>blockCard(b,true)).join('')}</div></div><div class="block-edit-panel panel"><div class="row spread wrap"><div><h2>${RIVET_BLOCKS[b.id][0]} block</h2><p class="muted">Position and size are saved in the desktop grid.</p></div><div class="row">${[['left','back'],['up','up'],['down','down'],['right','chevron']].map(([direction,ic])=>`<button type="button" class="icon-button" data-rivet="move-block:${direction}" aria-label="Move ${RIVET_BLOCKS[b.id][0]} ${direction}">${icon(ic)}</button>`).join('')}</div></div><div class="block-swap-controls"><label for="block-swap-target">Swap with</label><select id="block-swap-target"><option value="">Choose a block</option>${orderedBlocks(blockDraft).filter(other=>other.id!==b.id).map(other=>`<option value="${other.id}">${RIVET_BLOCKS[other.id][0]}</option>`).join('')}</select><button class="btn small" type="button" data-rivet="swap-block" disabled>Swap blocks</button><span id="block-swap-summary" class="muted" role="status"></span></div><div class="block-dimensions">${[['Column','x',b.x+1,1,12],['Row','y',b.y+1,1,46],['Width','w',b.w,2,12],['Height','h',b.h,b.id==='files'?3:1,10]].map(([label,k,value,min,max])=>`<label class="field"><span>${label}</span><input type="number" data-block-dimension="${k}" aria-label="Block ${label.toLowerCase()}" value="${value}" min="${min}" max="${max}"></label>`).join('')}</div><div class="row spread wrap"><small class="muted">${layoutSaved?'Saved: '+esc(layoutSaved.name):'Your draft is not applied yet.'}</small><div class="row wrap">${btn('Cancel draft changes','layout-cancel','','small')}${btn('Apply & open workspace','layout-open','external','primary small')}</div></div></div><div class="note safe" style="margin-top:18px">${icon('shield')} Window controls stay in place. Files remain recoverable. Compact windows stack blocks without changing saved desktop positions.</div>`}
function applyLayout(name){if(!validBlockLayout(blockDraft)){toast('This layout needs a valid Files block and grid dimensions.','warning');return}paneLocations[0]=folder;paneCount=blockDraft.some(b=>b.id==='files-secondary')?2:1;activePane=0;layoutSaved={version:1,name:name||layoutSaved?.name||'My Rivet workspace',blocks:copyBlocks(blockDraft),enabled:true};persistRivetLocal('rivet-block-layout',layoutSaved);blockSnapshot=copyBlocks(blockDraft);toast('Layout saved and applied. Resize the window to preview its reflow.');render()}
function resetLayout(){blockUndo=[];blockDraft=copyBlocks(RIVET_PRESETS.explorer);blockSnapshot=copyBlocks(blockDraft);layoutSaved=null;persistRivetLocal('rivet-block-layout',null);render();toast('Explorer layout restored.')}
function decorateRivetShell(){
  const root=document.documentElement;root.style.setProperty('--radius',(prefs.radius||18)+'px');root.style.setProperty('--control-radius',Math.max(9,(prefs.radius||18)-6)+'px');root.style.setProperty('--file-icon-size',(prefs.iconSize||32)+'px');
  const colors={lime:'#d5f28a',lavender:'#c6b9ec',sky:'#add7e4',apricot:'#edc299'};if(root.dataset.theme!=='light'&&root.dataset.theme!=='contrast')root.style.setProperty('--accent',colors[prefs.accent]||colors.lime);else root.style.removeProperty('--accent');
  $$('[data-tip]').forEach(el=>{const action=el.dataset.action;const c=RIVET_COMMANDS.find(c=>c[3]===action);if(c)el.dataset.tip=c[1]+(bindingFor(c[0])?' · '+bindingFor(c[0]):'')});
  $$('[data-tab]').forEach(el=>{const t=tabs[Number(el.dataset.tab)];if(t?.pinned)el.classList.add('pinned-tab');if(t?.group){el.dataset.group=t.group;el.classList.add('grouped-tab')}});
  if(route==='plugins')$$('.panel.flush .list-row').slice(0,3).forEach((row,i)=>{const control=$('[data-action="modal:plugin-permissions"]',row);if(control)control.dataset.action='plugin-access:'+['markdown','metadata','images'][i]});
  const searchHint=$('.search-box kbd');if(searchHint)searchHint.textContent=bindingFor('palette')||'Commands';
  const body=$('.main-body');if(body&&layoutSaved?.enabled&&!['layouts','settings','system','onboarding'].includes(route))applyLiveBlocks(body);
  if(route==='devices')decorateDriveCards();if(route==='developer')renderTerminalProfile();
  if(route==='layouts')requestAnimationFrame(()=>{const card=$(`[data-block="${activeBlock}"]`);if(card)$('.block-handle',card)?.setAttribute('aria-pressed','true')});
}
function applyLiveBlocks(body){const main=$('#main',body),inspector=$('.inspector',body);if(!main)return;const grid=document.createElement('div');grid.className='live-layout';grid.setAttribute('aria-label','Custom workspace layout');const blocks=orderedBlocks(layoutSaved.blocks);grid.style.setProperty('--layout-rows',Math.max(...blocks.map(b=>b.y+b.h),7));grid.innerHTML=blocks.map(b=>blockCard(b)).join('');const fileTarget=$('[data-block="files"] .block-content',grid);main.innerHTML=fileBlockContents(0);fileTarget.replaceChildren(main);main.classList.add('live-file-content');if(inspector){const target=$('[data-block="inspector"] .block-content',grid);if(target){target.replaceChildren(inspector);inspector.classList.add('live-inspector')}}const recovery=document.createElement('div');recovery.className='layout-recovery';recovery.innerHTML=`<span>${esc(layoutSaved.name)}</span>${btn('Edit blocks','route:layouts','pane','small')}${btn('Explorer default','layout-reset','refresh','small')}`;body.replaceChildren(recovery,grid);body.classList.add('custom-workspace');}
function decorateDriveCards(){const cards=$$('.main-content .three-col>.panel');cards.forEach((card,i)=>{const drives=['C:\\','D:\\','E:\\'];card.dataset.drive=drives[i];card.setAttribute('tabindex','0');card.setAttribute('role','button');card.setAttribute('aria-label',`Select drive ${drives[i]}; double click or Enter to open`);const browse=$('[data-action^="folder:"]',card);if(browse)browse.dataset.action='folder:'+drives[i];});}
let layoutRefreshFrame=0;
function refreshLayoutEditor(focusSelector){if(layoutRefreshFrame)cancelAnimationFrame(layoutRefreshFrame);layoutRefreshFrame=requestAnimationFrame(()=>{layoutRefreshFrame=0;render();if(focusSelector)$(focusSelector)?.focus({preventScroll:true})});}
function updateBlockDimension(key,value){const b=blockDraft.find(b=>b.id===activeBlock);if(!b)return;const next=Math.round(Number(value))-(key==='x'||key==='y'?1:0);if(next===b[key])return;stashLayoutUndo();b[key]=next;constrainBlock(b,blockDraft);refreshLayoutEditor(`[data-block-dimension="${key}"]`);announceBlock(b)}
function announceBlock(b){$('#announcer').textContent=`${RIVET_BLOCKS[b.id][0]}: column ${b.x+1}, row ${b.y+1}, width ${b.w}, height ${b.h}.`;}
function blockPlacement(blocks, id, geometry, targetId) {
  const original = blocks.find(block => block.id === id);
  const target = blocks.find(block => block.id === targetId && block.id !== id);
  const move = target ? {...target, id} : {...original, ...geometry};
  const displaced = target ? {...original, id: target.id} : null;
  if (!target) {
    move.w = Math.max(2, Math.min(12, move.w));
    move.h = Math.max(id === 'files' ? 3 : 1, Math.min(10, move.h));
    move.x = Math.max(0, Math.min(12 - move.w, move.x));
    move.y = Math.max(0, Math.min(120 - move.h, move.y));
  }
  const next = blocks.map(block => block === original ? move : block === target ? displaced : block);
  return {next, move, displaced, valid: validBlockLayout(next)};
}

function showBlockPlacement(canvas, placement) {
  $$('.block-placement,.stacked-placement-summary', canvas).forEach(marker => marker.remove());
  if (!placement) return;
  const {move, displaced, valid} = placement;
  const stacked = getComputedStyle(canvas).gridTemplateColumns.split(' ').length === 1;
  for (const [block, isDisplaced] of [[move, false], [displaced, true]]) {
    if (!block) continue;
    const marker = document.createElement('div');
    marker.className = 'block-placement' + (isDisplaced ? ' displaced' : '') + (valid ? '' : ' unavailable');
    marker.setAttribute('aria-hidden', 'true');
    if (stacked) {
      const tile = $(`[data-block="${isDisplaced ? move.id : displaced?.id || move.id}"]`, canvas);
      marker.style.cssText = `left:${tile.offsetLeft}px;top:${tile.offsetTop}px;width:${tile.offsetWidth}px;height:${tile.offsetHeight}px`;
    } else marker.style.cssText = blockStyle(block) + ';inset:0';
    const label = document.createElement('span');
    label.textContent = RIVET_BLOCKS[block.id][0] + (valid ? isDisplaced ? ' · moves here' : ' · lands here' : ' · cannot fit here');
    marker.append(label);
    canvas.append(marker);
  }
  if (stacked && displaced) {
    const summary = document.createElement('div');
    summary.className = 'stacked-placement-summary';
    summary.setAttribute('aria-hidden', 'true');
    summary.textContent = valid
      ? `${RIVET_BLOCKS[move.id][0]} and ${RIVET_BLOCKS[displaced.id][0]} swap positions`
      : 'These blocks cannot fit in each other’s positions';
    canvas.append(summary);
  }
}

function layoutPointerStart(e) {
  const handle = e.target.closest('[data-block-drag],[data-block-resize]');
  const canvas = handle?.closest('.layout-canvas,.live-layout');
  if (!canvas || e.button !== 0 || layoutDrag) return;
  const id = handle.dataset.blockDrag || handle.dataset.blockResize;
  const live = canvas.classList.contains('live-layout');
  const blocks = live ? layoutSaved.blocks : blockDraft;
  const original = blocks.find(block => block.id === id);
  if (!original) return;
  const tile = handle.closest('[data-block]');
  layoutDrag = {id, blocks, original, canvas, live, tile, handle, pointer: e.pointerId,
    startX: e.clientX, startY: e.clientY, resize: Boolean(handle.dataset.blockResize)};
  handle.setPointerCapture(e.pointerId);
}

function layoutPointerMove(e) {
  const drag = layoutDrag;
  if (!drag || e.pointerId !== drag.pointer) return;
  const {canvas, original, tile} = drag;
  const style = getComputedStyle(canvas);
  const stacked = style.gridTemplateColumns.split(' ').length === 1;
  const dx = e.clientX - drag.startX;
  const dy = e.clientY - drag.startY;
  if (!drag.placement && Math.hypot(dx, dy) < 5) return;
  const target = document.elementFromPoint(e.clientX, e.clientY)?.closest('[data-block]');
  const swap = !drag.resize && target?.parentElement === canvas && target !== tile ? target.dataset.block : null;
  const gap = parseFloat(style.columnGap);
  const cell = (canvas.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight) + gap) / 12;
  const row = parseFloat(style.gridAutoRows) + parseFloat(style.rowGap);
  const x = Math.round(dx / cell);
  const y = stacked ? 0 : Math.round(dy / row);
  const geometry = drag.resize ? {w: original.w + x, h: original.h + y} : {x: original.x + (stacked ? 0 : x), y: original.y + y};
  const placement = blockPlacement(drag.blocks, drag.id, geometry, swap);
  if (!swap && !drag.resize && placement.move.x === original.x && placement.move.y === original.y) placement.valid = false;
  const signature = JSON.stringify([placement.move, placement.displaced, placement.valid]);
  if (signature === drag.signature) return;
  drag.signature = signature;
  drag.placement = placement;
  tile.classList.add('block-drag-source');
  showBlockPlacement(canvas, placement);
  $('#announcer').textContent = placement.valid
    ? `${RIVET_BLOCKS[drag.id][0]} to column ${placement.move.x + 1}, row ${placement.move.y + 1}.${placement.displaced ? ' ' + RIVET_BLOCKS[placement.displaced.id][0] + ' moves to the original position.' : ''}`
    : 'This block cannot fit in that position.';
}

function layoutPointerEnd(e, cancel = false) {
  const drag = layoutDrag;
  if (!drag || e.pointerId !== drag.pointer) return;
  layoutDrag = null;
  drag.tile.classList.remove('block-drag-source');
  showBlockPlacement(drag.canvas, null);
  if (drag.handle.hasPointerCapture(drag.pointer)) drag.handle.releasePointerCapture(drag.pointer);
  if (!drag.placement) return;
  suppressLayoutHandleClick = true;
  setTimeout(() => suppressLayoutHandleClick = false, 0);
  const rect = drag.canvas.getBoundingClientRect();
  if (cancel || !drag.placement.valid || e.clientX < rect.left || e.clientX > rect.right || e.clientY < rect.top || e.clientY > rect.bottom) {
    drag.handle.focus({preventScroll: true});
    $('#announcer').textContent = 'Layout unchanged.';
    return;
  }
  commitBlockPlacement(drag.placement, drag.live);
}

let suppressLayoutHandleClick = false;
function commitBlockPlacement(placement, live = false) {
  activeBlock = placement.move.id;
  if (live) {
    layoutSaved.blocks = copyBlocks(placement.next);
    blockSnapshot = copyBlocks(placement.next);
    blockDraft = copyBlocks(placement.next);
    persistRivetLocal('rivet-block-layout', layoutSaved);
    const grid = $('.live-layout');
    orderedBlocks(placement.next).forEach((block, index) => {
      const tile = $(`[data-block="${block.id}"]`, grid);
      tile.style.cssText = blockStyle(block);
      const before = grid.children[index];
      if (tile !== before) {
        if (typeof grid.moveBefore === 'function') grid.moveBefore(tile, before || null);
        else grid.insertBefore(tile, before || null);
      }
    });
    $(`.live-layout [data-block="${activeBlock}"] .block-handle`)?.focus({preventScroll: true});
  } else {
    stashLayoutUndo();
    blockDraft = placement.next;
    refreshLayoutEditor(`.layout-canvas [data-block="${activeBlock}"] .block-handle`);
  }
  announceBlock(placement.move);
}
