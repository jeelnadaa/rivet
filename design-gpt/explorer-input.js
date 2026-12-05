/* Explorer mouse, keyboard and drag habits so people moving from Windows File Explorer
   do not have to relearn anything. Design fixtures only: nothing touches real files. */
const TYPEAHEAD_RESET_MS = 1000;
const SLOW_RENAME_MS = 600;
const SPRING_TAB_MS = 550;
const RIVET_SOURCE_VOLUME = 'application/x-rivet-source-volume-';
let typeahead = {text:'', timer:0};
let slowRename = null;
let rightDrag = null;
let suppressNextContextMenu = false;
let spring = null;

function explorerEditingTarget(target) {
  return !!target?.closest?.('input,textarea,select,[contenteditable]:not([contenteditable=false])');
}
function explorerInputBlocked() {
  return $('#modal').open || !!$('.context-menu') || !!renameSession;
}
function explorerItemButton(id, pane = activePane) {
  return $$('.workspace [data-explorer-list] [data-preview]').find(el => Number(el.dataset.preview) === id && explorerTargetPane(el) === pane);
}
function focusExplorerItem(id) {
  const button = explorerItemButton(id);
  button?.focus({preventScroll:true});
  button?.scrollIntoView({block:'nearest', inline:'nearest'});
}
function folderLabel(path) {
  const clean = String(path).replace(/\\+$/, '');
  if (/^[A-Za-z]:$/.test(clean)) return SAMPLE_DRIVES.find(([drive]) => drive.startsWith(clean))?.[1] || `Local Disk (${clean})`;
  return clean.split('\\').pop() || path;
}

/* ---------- type to select ---------- */
function showTypeahead(text) {
  let pill = $('.typeahead-pill');
  const main = $('#main');
  if (!main) return;
  if (!pill) {
    pill = document.createElement('div');
    pill.className = 'typeahead-pill';
    pill.setAttribute('aria-hidden', 'true');
    document.body.append(pill);
  }
  const r = main.getBoundingClientRect();
  pill.style.left = `${r.left + 16}px`;
  pill.style.top = `${r.bottom - 48}px`;
  pill.innerHTML = `${icon('search')}<span>${esc(text)}</span>`;
  pill.classList.remove('leaving');
}
function hideTypeahead() {
  const pill = $('.typeahead-pill');
  if (!pill) return;
  pill.classList.add('leaving');
  setTimeout(() => { if (pill.classList.contains('leaving')) pill.remove(); }, 160);
}
function typeaheadKey(event) {
  const items = explorerItems();
  if (!items.length) return false;
  clearTimeout(typeahead.timer);
  const repeat = typeahead.text.length === 1 && typeahead.text === event.key.toLowerCase();
  if (!repeat) typeahead.text += event.key.toLowerCase();
  typeahead.timer = setTimeout(() => { typeahead.text = ''; hideTypeahead(); }, TYPEAHEAD_RESET_MS);
  const names = items.map(f => f.name.toLowerCase());
  const from = Math.max(0, items.findIndex(f => f.id === explorerFocus));
  // A repeated single letter cycles through items that start with it, as in Explorer.
  const offset = repeat ? 1 : 0;
  let hit = -1;
  for (let step = 0; step < items.length; step++) {
    const i = (from + offset + step) % items.length;
    if (names[i].startsWith(typeahead.text)) { hit = i; break; }
  }
  showTypeahead(typeahead.text);
  $('.typeahead-pill')?.classList.toggle('no-match', hit < 0);
  if (hit < 0) return true;
  selectExplorerItem(items[hit].id);
  focusExplorerItem(items[hit].id);
  $('#announcer').textContent = items[hit].name;
  return true;
}

/* ---------- background tabs ---------- */
function openInBackgroundTab(path) {
  tabs.push({name:folderLabel(path), route:'files', folder:path});
  const index = tabs.length - 1;
  render();
  $$('.titlebar [data-tab]').at(-1)?.classList.add('tab-new');
  toast(`Opened ${folderLabel(path)} in a new tab.`, 'plus', 'Switch', {action:'tab-go:' + index});
}
function folderPathFrom(element) {
  if (!element?.closest) return null;
  const crumb = element.closest('[data-shell-path]');
  if (crumb) return crumb.dataset.shellPath;
  const nav = element.closest('.nav-item[data-action^="folder:"],.folder-card[data-action^="folder:"],.block-places [data-action^="folder:"]');
  if (nav) return nav.dataset.action.slice(7);
  const drive = element.closest('[data-tree-drive],[data-drive]');
  if (drive) return drive.dataset.treeDrive || drive.dataset.drive;
  const row = element.closest('.workspace [data-file],.workspace [data-preview]');
  const item = row && files.find(f => f.id === Number(row.dataset.file || row.dataset.preview));
  if (item?.ext === 'DIR') return item.target || item.name;
  return null;
}

/* ---------- right-drag ---------- */
function rightDragMenu(event) {
  const element = document.elementFromPoint(event.clientX, event.clientY);
  const target = element && fixtureDropTarget(element);
  const ids = rightDrag.ids;
  hideDragCue();
  rightDrag = null;
  explorerDragActive = false;
  if (!target?.path) { toast('Drop on a folder, pane, tab or drive to choose an action.', 'info'); return; }
  const sources = files.filter(f => ids.includes(f.id));
  const preferred = fixtureDropEffect({}, target.path, sources);
  const blocked = target.path === 'E:\\';
  pendingRightDrop = {ids, path:target.path};
  menu([
    ['Copy here', 'rdrop:copy', 'copy'],
    ['Move here', 'rdrop:move', 'cut'],
    ['Create shortcuts here', 'rdrop:link', 'external'],
    ['-'],
    ['Cancel', 'rdrop:cancel', 'close']
  ], {getBoundingClientRect:() => ({left:event.clientX, bottom:event.clientY, top:event.clientY, right:event.clientX, width:0, height:0})});
  const popup = $('.context-menu');
  popup?.classList.add('right-drop-menu');
  popup?.setAttribute('aria-label', `Drop ${ids.length} ${ids.length === 1 ? 'item' : 'items'} on ${folderLabel(target.path)}`);
  $$('[data-action^="rdrop:"]', popup).forEach(button => {
    const effect = button.dataset.action.slice(6);
    if (effect === preferred || (preferred === 'ask' && effect === 'copy')) button.classList.add('is-default');
    if (blocked && effect !== 'cancel') { button.disabled = true; button.title = 'This drive is offline.'; }
  });
  ($('.is-default', popup) || $('button', popup))?.focus();
}
let pendingRightDrop = null;
function showRightDragCue(event) {
  const element = document.elementFromPoint(event.clientX, event.clientY);
  const target = element && fixtureDropTarget(element);
  if (!$('.fixture-drop-target')?.isSameNode(target?.node)) {
    $('.fixture-drop-target')?.classList.remove('fixture-drop-target');
    target?.node.classList.add('fixture-drop-target');
  }
  if (!dragCue) {
    dragCue = document.createElement('div');
    dragCue.className = 'fixture-drag-cue';
    dragCue.setAttribute('role', 'status');
    document.body.append(dragCue);
  }
  const n = rightDrag.ids.length;
  dragCue.textContent = target?.path ? `${n} ${n === 1 ? 'item' : 'items'} → ${folderLabel(target.path)} · release to choose` : `${n} ${n === 1 ? 'item' : 'items'}`;
}

/* ---------- drag image, spring-loading, outside drops ---------- */
function dragGhost(items) {
  const ghost = document.createElement('div');
  ghost.className = 'drag-ghost';
  const first = items[0];
  ghost.innerHTML = `<span class="drag-ghost-stack">${items.slice(0, 3).map((f, i) => `<span class="file-badge ${f.cls}" style="--i:${i}">${esc(f.ext === 'DIR' ? '' : f.ext)}</span>`).join('')}</span><span class="drag-ghost-name">${esc(first?.name || '')}</span>${items.length > 1 ? `<b class="drag-ghost-count">${items.length}</b>` : ''}`;
  document.body.append(ghost);
  return ghost;
}
function clearSpring() {
  if (!spring) return;
  clearTimeout(spring.timer);
  spring.node.classList.remove('spring-loading');
  spring = null;
}
function springTargetFor(element) {
  const tab = element.closest('.titlebar [data-tab]');
  if (tab && Number(tab.dataset.tab) !== activeTab) return {node:tab, delay:SPRING_TAB_MS, run:() => shellSelectTab(Number(tab.dataset.tab))};
  const section = element.closest('.nav-section.collapsed [data-nav-toggle]');
  if (section) return {node:section, delay:500, run:() => section.click()};
  const delay = prefs.springOpen === false ? 0 : Number(prefs.springDelay ?? 1000);
  if (!delay) return null;
  const path = folderPathFrom(element);
  if (path && !element.closest('[data-shell-path]') && path !== currentLocation() && path !== 'E:\\') return {node:element.closest('[data-tree-drive],[data-drive],.nav-item,.folder-card,[data-file],[data-preview]'), delay, run:() => openLocation(path)};
  return null;
}
function trackSpring(event) {
  const next = springTargetFor(event.target);
  if (next?.node && spring?.node === next.node) return;
  clearSpring();
  if (!next?.node) return;
  next.node.style.setProperty('--spring', next.delay + 'ms');
  next.node.classList.add('spring-loading');
  next.timer = setTimeout(() => { const run = next.run; clearSpring(); run(); }, next.delay);
  spring = next;
}

/* Registered when the script loads so it runs before every other context-menu listener:
   releasing a right-drag must not also open the menu of whatever is under the pointer. */
window.addEventListener('contextmenu', event => {
  if (suppressNextContextMenu) { suppressNextContextMenu = false; event.preventDefault(); event.stopImmediatePropagation(); return; }
  // Right-click on empty space clears the selection before the background menu opens.
  if (typeof explorerBlankSurface === 'function' && explorerBlankSurface(event.target) && selectedIds.size) clearExplorerSelection();
}, true);

/* Menu placement, as in Windows: a context menu opens at the pointer, a button's menu under
   the button, a submenu in place of its parent; any menu flips up or left instead of leaving
   the window. The base menu() closes the old menu first, so read every rectangle before it runs. */
function placePopup(el, rect, {point = false, context = false, gap = 6} = {}) {
  // A popup is never taller or wider than the window (CSS caps it and it scrolls inside), so it can always fit.
  const w = Math.min(el.offsetWidth, innerWidth - 16), h = Math.min(el.offsetHeight, innerHeight - 16);
  const top0 = rect.top ?? rect.bottom, right0 = rect.right ?? rect.left;
  let left = rect.left, top = rect.bottom + (point ? 2 : gap), originX = 'left', originY = 'top';
  if (left + w > innerWidth - 8) {
    // Context menus slide left just enough; button menus align their right edge with the button when that fits.
    const flipped = right0 - w;
    left = !context && flipped >= 8 ? flipped : innerWidth - w - 8;
    originX = 'right';
  }
  if (top + h > innerHeight - 8) {
    // Context menus (pointer, Menu key, Shift+F10) move up only as far as needed, staying next to where they
    // were opened. A toolbar menu opens above its button when it fits there, so it never covers the button.
    const above = top0 - h - gap;
    if (!context && above >= 8) { top = above; originY = 'bottom'; }
    else top = innerHeight - h - 8;
  }
  el.style.left = Math.max(8, left) + 'px';
  el.style.top = Math.max(8, top) + 'px';
  el.style.transformOrigin = `${originY} ${originX}`;
}
/* Final clamp with the untransformed size. getBoundingClientRect() during the entrance animation
   reports a slightly scaled-down box, which let older clamps leave the bottom edge off-screen. */
function fitPopup(el) {
  if (!el) return;
  const w = el.offsetWidth, h = el.offsetHeight;
  const left = parseFloat(el.style.left) || 8, top = parseFloat(el.style.top) || 8;
  el.style.left = Math.max(8, Math.min(left, innerWidth - w - 8)) + 'px';
  el.style.top = Math.max(8, Math.min(top, innerHeight - h - 8)) + 'px';
}
function anchoredMenus() {
  const baseOptionMenu = optionMenu;
  optionMenu = function (...args) { baseOptionMenu(...args); fitPopup($('.context-menu')); };
  const baseMenu = menu;
  menu = function (items, anchor) {
    const old = $('.context-menu');
    const oldRect = old?.getBoundingClientRect();
    const oldInvoker = menuInvoker;
    const fromOld = !!old && (anchor === old || (anchor instanceof Element && (old.contains(anchor) || !anchor.isConnected)));
    let rect = null;
    if (anchor?.getBoundingClientRect && anchor !== old) { try { rect = anchor.getBoundingClientRect(); } catch {} }
    const live = rect && (rect.width || rect.height || rect.left || rect.bottom);
    // ArrowLeft in a submenu reopens the parent with the old menu itself as the anchor.
    const goingBack = fromOld && anchor === old || fromOld && /^(ctx-back|shell-menu:root)$/.test(anchor?.dataset?.action || anchor?.dataset?.rivet || '');
    const parentPos = old && {left:Number(old.dataset.parentLeft), top:Number(old.dataset.parentTop)};
    baseMenu(items, fromOld ? null : anchor);
    const el = $('.context-menu');
    if (!el) return;
    if (fromOld && oldRect) {
      // A submenu opens beside its parent's position, level with the item that opened it;
      // Back returns to where the parent stood. Focus still returns to the original opener.
      menuInvoker = oldInvoker;
      let left = oldRect.left, top;
      if (goingBack && Number.isFinite(parentPos?.top)) ({left, top} = parentPos);
      else {
        top = live ? rect.top - 6 : oldRect.top;
        el.dataset.parentLeft = old.dataset.parentLeft || oldRect.left;
        el.dataset.parentTop = old.dataset.parentTop || oldRect.top;
      }
      el.style.left = Math.max(8, Math.min(left, innerWidth - el.offsetWidth - 8)) + 'px';
      el.style.top = Math.max(8, Math.min(top, innerHeight - el.offsetHeight - 8)) + 'px';
      el.style.transformOrigin = 'top left';
    } else if (live) {
      const point = !(anchor instanceof Element) && !rect.width && !rect.height;
      const context = point || (anchor instanceof Element && !!anchor.closest('[data-preview],[data-file],.folder-card,[data-drive],[data-tree-drive],[data-tab],.nav-item,#main,.pane'));
      placePopup(el, rect, {point, context});
    }
    // Items are often added after the menu is placed (type-specific actions, submenu arrows). Re-fit on every
    // size change so a growing menu slides up instead of running off the bottom of the window.
    if ('ResizeObserver' in window) new ResizeObserver(() => { if (el.isConnected) fitPopup(el); }).observe(el);
  };
}

/* Sample subfolders so double-clicking into a folder works on the default screen too. */
function addSubfolderFixtures() {
  if (files.some(f => f.id === 930)) return;
  const sub = (id, name, parent, modified) => ({id, name, ext:'DIR', cls:'zip', location:parent, target:`${parent}\\${name}`, size:'—', modified, tag:''});
  files.push(
    sub(930, 'Client work', 'Design projects', 'Today, 09:40'),
    sub(931, 'Exports', 'Design projects', 'Yesterday'),
    {id:932, name:'Northwind — pitch deck.fig', ext:'FIG', cls:'fig', location:'Design projects\\Client work', size:'31.2 MB', modified:'Today, 09:38', tag:'In progress'},
    {id:933, name:'Northwind — brief.pdf', ext:'PDF', cls:'', location:'Design projects\\Client work', size:'1.4 MB', modified:'Nov 28, 2026', tag:''},
    sub(934, 'Archive', 'Design projects\\Client work', 'Nov 12, 2026'),
    {id:935, name:'Forma — hero 2x.png', ext:'PNG', cls:'img', location:'Design projects\\Exports', size:'4.6 MB', modified:'Yesterday', tag:''},
    {id:936, name:'Forma — social set.zip', ext:'ZIP', cls:'zip', location:'Design projects\\Exports', size:'18.9 MB', modified:'Yesterday', tag:''}
  );
}

function initExplorerInput() {
  anchoredMenus();
  addSubfolderFixtures();

  /* Breadcrumbs and tab titles use location names: Home › Design projects › Client work, drives by label. */
  const baseTrail = shellTrail;
  shellTrail = function () {
    const trail = baseTrail();
    if (route !== 'files') return trail;
    const path = currentLocation();
    if (/^[A-Za-z]:\\/.test(path)) return trail.map(step => step.path && /^[A-Za-z]:\\$/.test(step.path) ? {...step, label:locationName(step.path)} : step);
    if (!path.includes('\\')) return trail;
    let prefix = '';
    return [{label:'Home', route:'home'}, ...path.split('\\').filter(Boolean).map(part => { prefix = prefix ? `${prefix}\\${part}` : part; return {label:part, path:prefix}; })];
  };
  const baseRenderForTabs = render;
  render = function () {
    const tab = tabs[activeTab];
    if (tab && route === 'files' && folder && folder !== 'All files') tab.name = locationName(folder);
    baseRenderForTabs();
  };

  /* Opening a file, as in Windows: double-click or Enter opens it in its default app (shown here as the
     sample viewer). The "Open with" chooser stays in the context menu and appears only when asked for. */
  const baseOpenSelected = openSelected;
  openSelected = function () {
    const f = files.find(item => item.id === selected);
    if (!f || f.ext === 'DIR' || ['MSI','MSIX','TTF','OTF','EXE'].includes(f.ext) || f.cls === 'zip') return baseOpenSelected();
    openModal('preview');
    const title = $('#modal h2');
    if (title) title.textContent = f.name;
    const sub = title?.parentElement?.querySelector('p');
    if (sub) sub.textContent = `${fileTypeName(f)} · opens in its default app. Shown here in the sample viewer.`;
  };

  /* Folders come before files, as in Explorer: first when ascending, last when descending. */
  const baseSort = sortExplorerItems;
  sortExplorerItems = function (items) {
    const sorted = baseSort(items);
    const sorting = explorerSortByName || prefs.sortKey;
    const dirsFirst = !sorting || sortAsc;
    const dirs = sorted.filter(f => f.ext === 'DIR'), rest = sorted.filter(f => f.ext !== 'DIR');
    return dirsFirst ? [...dirs, ...rest] : [...rest, ...dirs];
  };
  // As in Windows, a resize or a wheel outside an open menu dismisses it rather than leaving it misplaced.
  window.addEventListener('resize', () => { if ($('.context-menu')) closeMenu(); });
  window.addEventListener('wheel', event => { if ($('.context-menu') && !event.target.closest?.('.context-menu')) closeMenu(); }, {passive:true, capture:true});
  RIVET_COMMANDS.push(['back', 'Back', 'Backspace', 'nav-back', 'Global']);

  const baseDropTarget = fixtureDropTarget;
  fixtureDropTarget = function (element) {
    // Explorer accepts drops on address-bar segments and on the navigation tree.
    const crumb = element.closest?.('.folder-breadcrumb [data-shell-path]');
    if (crumb) return {node:crumb, path:crumb.dataset.shellPath};
    const treeDrive = element.closest?.('.sidebar [data-tree-drive]');
    if (treeDrive) return {node:treeDrive, path:treeDrive.dataset.treeDrive};
    return baseDropTarget(element);
  };
  const baseDropEffect = fixtureDropEffect;
  fixtureDropEffect = function (event, path, sources) {
    if (!sources.length && event.dataTransfer) {
      // A drag from another Rivet window: its items are not known here until drop, so the
      // source volume travels in the drag type name, which dragover is allowed to read.
      const volume = [...event.dataTransfer.types].find(type => type.startsWith(RIVET_SOURCE_VOLUME));
      if (volume) sources = [{location:volume.slice(RIVET_SOURCE_VOLUME.length).toUpperCase() + ':'}];
    }
    return baseDropEffect(event, path, sources);
  };

  const baseHandle = handleAction;
  handleAction = function (action, trigger, event) {
    const [kind, ...rest] = String(action).split(':');
    const value = rest.join(':');
    if (kind === 'nav-back') { shellBack(); return; }
    if (kind === 'tab-go') { shellSelectTab(Number(value)); return; }
    if (kind === 'select-none') { closeMenu(); clearExplorerSelection(); return; }
    if (kind === 'select-same-type') {
      closeMenu();
      const ext = files.find(f => f.id === selected)?.ext;
      const same = explorerItems().filter(f => f.ext === ext).map(f => f.id);
      selectedIds = new Set(same); updateExplorerSelection(); saveExplorerSelection(); refreshExplorerInspector();
      toast(`${same.length} ${ext === 'DIR' ? 'folders' : '.' + String(ext).toLowerCase() + ' files'} selected.`, 'check');
      return;
    }
    if (kind === 'rdrop') {
      closeMenu();
      const drop = pendingRightDrop;
      pendingRightDrop = null;
      if (drop && value !== 'cancel') beginFixtureTransfer(drop.ids, drop.path, value);
      return;
    }
    return baseHandle(action, trigger, event);
  };

  const baseExplorerMenu = showExplorerMenu;
  showExplorerMenu = function (type, anchor, branch = 'root') {
    baseExplorerMenu(type, anchor, branch);
    const popup = $('.context-menu');
    fitPopup(popup);
    if (!popup || branch !== 'root' || !explorerFileRoute()) return;
    // Fit again once the extra items below are in, so the final height is what decides the position.
    queueMicrotask(() => fitPopup(popup));
    if (type === 'background' && selectedIds.size) {
      const invert = $('[data-action="invert-selection"]', popup);
      invert?.insertAdjacentHTML('afterend', `<button data-action="select-none">${icon('close')}<span>Select none</span></button>`);
    }
    if (type !== 'background' && type !== 'tab' && type !== 'drive' && selectedIds.size) {
      const rename = $('[data-action="modal:rename"]', popup);
      rename?.insertAdjacentHTML('beforebegin', `<button data-action="select-same-type">${icon('check')}<span>Select all of this type</span></button>`);
    }
  };

  /* Keyboard: type to select, Space selects first, Backspace goes back. */
  window.addEventListener('keydown', event => {
    if (event.isComposing || !explorerFileRoute() || explorerInputBlocked() || explorerEditingTarget(event.target)) return;
    if (event.target.closest?.('.sidebar,.titlebar,.navigation,.statusbar,.ops-flyout,.file-action-bar')) return;
    const plain = !event.ctrlKey && !event.altKey && !event.metaKey;
    if (plain && event.key === ' ' && !typeahead.text && explorerFocus != null && !selectedIds.has(explorerFocus)) {
      // Explorer: Space selects the focused item. Once it is selected, Space opens Quick Look.
      event.preventDefault(); event.stopImmediatePropagation();
      selectExplorerItem(explorerFocus);
      return;
    }
    if (plain && event.key.length === 1 && (event.key !== ' ' || typeahead.text)) {
      if (typeaheadKey(event)) { event.preventDefault(); event.stopImmediatePropagation(); }
    }
  }, true);

  /* Mouse back and forward buttons. */
  window.addEventListener('mousedown', event => { if (event.button === 3 || event.button === 4) event.preventDefault(); }, true);
  window.addEventListener('mouseup', event => {
    if (event.button !== 3 && event.button !== 4) return;
    event.preventDefault();
    if (explorerInputBlocked()) return;
    if (event.button === 3) shellBack(); else shellForward();
  }, true);

  /* Middle-click a folder: open it in a new background tab. */
  window.addEventListener('mousedown', event => { if (event.button === 1 && folderPathFrom(event.target)) event.preventDefault(); }, true);
  window.addEventListener('auxclick', event => {
    if (event.button !== 1) return;
    const path = folderPathFrom(event.target);
    if (!path) return;
    event.preventDefault(); event.stopImmediatePropagation();
    if (path === 'E:\\') { openModal('device-disconnected'); return; }
    openInBackgroundTab(path);
  }, true);

  /* Alt+double-click opens Properties; a double-click cancels a pending slow-click rename. */
  window.addEventListener('dblclick', event => {
    if (slowRename) { clearTimeout(slowRename.timer); slowRename = null; }
    const item = event.target.closest?.('.workspace [data-explorer-list] [data-preview],.workspace [data-file]');
    if (!item || !event.altKey) return;
    event.preventDefault(); event.stopImmediatePropagation();
    const id = Number(item.dataset.preview || item.dataset.file);
    selectExplorerItem(id);
    handleAction('modal:properties', item, event);
  }, true);

  /* Slow click on the name of the only selected item starts rename, as in Explorer. */
  window.addEventListener('pointerdown', event => {
    if (slowRename) { clearTimeout(slowRename.timer); slowRename = null; }
    const item = event.target.closest?.('.workspace [data-explorer-list] [data-preview]');
    if (!item || event.button !== 0 || event.shiftKey || event.ctrlKey || event.metaKey || event.altKey || prefs.activation === 'single' || prefs.slowRename === false) return;
    const id = Number(item.dataset.preview);
    const onName = item.matches('.file-card') ? event.target.closest('.card-name') : true;
    if (onName && selectedIds.size === 1 && selected === id && explorerFocus === id && route !== 'recycle') slowRename = {id, armed:true};
  }, true);
  window.addEventListener('click', event => {
    if (!slowRename?.armed || event.detail !== 1) { slowRename = null; return; }
    const {id} = slowRename;
    slowRename.timer = setTimeout(() => {
      slowRename = null;
      if (selectedIds.size === 1 && selected === id && !explorerInputBlocked()) startInlineRename(id);
    }, SLOW_RENAME_MS);
  }, true);
  window.addEventListener('keydown', () => { if (slowRename) { clearTimeout(slowRename.timer); slowRename = null; } }, true);


  /* Right-drag: choose Copy, Move or Create shortcuts on release. */
  window.addEventListener('pointerdown', event => {
    const item = event.target.closest?.('.workspace [data-explorer-list] [data-preview]');
    if (event.button !== 2 || !item || event.pointerType === 'touch' || route === 'recycle') { rightDrag = null; return; }
    rightDrag = {pointer:event.pointerId, x:event.clientX, y:event.clientY, id:Number(item.dataset.preview), pane:explorerTargetPane(item), started:false};
  }, true);
  window.addEventListener('pointermove', event => {
    if (!rightDrag || rightDrag.pointer !== event.pointerId) return;
    if (!(event.buttons & 2)) { rightDrag = null; hideDragCue(); return; }
    if (!rightDrag.started) {
      if (Math.hypot(event.clientX - rightDrag.x, event.clientY - rightDrag.y) < 6) return;
      rightDrag.started = true;
      activateExplorerPane(rightDrag.pane);
      if (!selectedIds.has(rightDrag.id)) selectExplorerItem(rightDrag.id);
      rightDrag.ids = [...selectedIds];
      explorerDragActive = true;
    }
    showRightDragCue(event);
  }, true);
  window.addEventListener('pointerup', event => {
    if (!rightDrag || rightDrag.pointer !== event.pointerId || event.button !== 2) return;
    if (!rightDrag.started) { rightDrag = null; return; }
    event.preventDefault();
    suppressNextContextMenu = true;
    setTimeout(() => { suppressNextContextMenu = false; }, 400);
    rightDragMenu(event);
  }, true);
  window.addEventListener('keydown', event => {
    if (event.key !== 'Escape' || !rightDrag?.started) return;
    event.preventDefault(); event.stopImmediatePropagation();
    rightDrag = null; explorerDragActive = false; hideDragCue();
    suppressNextContextMenu = true;
    toast('Drag canceled.', 'close');
  }, true);

  /* Left-drag: a stacked drag image with a count, paths for other apps, source volume for other Rivet windows. */
  document.addEventListener('dragstart', event => {
    if (!transferDrag?.length || !event.dataTransfer) return;
    const paths = transferDrag.map(f => `${SAMPLE_PROFILE}\\${f.location}\\${f.name}`);
    event.dataTransfer.setData('text/plain', paths.join('\r\n'));
    const volume = /^[a-z]:/i.exec(transferDrag[0].location)?.[0][0] || 'c';
    event.dataTransfer.setData(RIVET_SOURCE_VOLUME + volume.toLowerCase(), '1');
    const ghost = dragGhost(transferDrag);
    event.dataTransfer.setDragImage(ghost, 18, 18);
    setTimeout(() => ghost.remove(), 0);
  });

  /* Hover during a drag: tabs switch, collapsed sections expand and folders spring open. */
  document.addEventListener('dragover', event => {
    const types = [...(event.dataTransfer?.types || [])];
    if (!types.includes(FILE_DRAG_TYPE) && !types.includes('Files')) return;
    trackSpring(event);
  }, true);
  ['drop', 'dragend'].forEach(type => document.addEventListener(type, clearSpring, true));
  document.addEventListener('dragleave', event => { if (!event.relatedTarget) clearSpring(); }, true);

  /* Recycle Bin is a drop target, as in Explorer. */
  window.addEventListener('dragover', event => {
    const bin = event.target.closest?.('.sidebar [data-route="recycle"]');
    if (!bin || !event.dataTransfer?.types.includes(FILE_DRAG_TYPE)) return;
    event.preventDefault(); event.stopImmediatePropagation();
    event.dataTransfer.dropEffect = 'move';
    if (!$('.fixture-drop-target')?.isSameNode(bin)) { $('.fixture-drop-target')?.classList.remove('fixture-drop-target'); bin.classList.add('fixture-drop-target'); }
    if (!dragCue) { dragCue = document.createElement('div'); dragCue.className = 'fixture-drag-cue'; dragCue.setAttribute('role', 'status'); document.body.append(dragCue); }
    dragCue.textContent = 'Move to Recycle Bin';
  }, true);
  window.addEventListener('drop', event => {
    const bin = event.target.closest?.('.sidebar [data-route="recycle"]');
    if (!bin || !event.dataTransfer?.types.includes(FILE_DRAG_TYPE)) return;
    event.preventDefault(); event.stopImmediatePropagation();
    let ids = [];
    try { ids = JSON.parse(event.dataTransfer.getData(FILE_DRAG_TYPE)); } catch {}
    endFixtureDrag();
    ids = Array.isArray(ids) ? ids.filter(id => files.some(f => f.id === id)) : [];
    if (!ids.length) return;
    selectedIds = new Set(ids); selected = ids[0];
    updateExplorerSelection();
    openModal('delete');
  }, true);

  /* Files dragged in from another app: show the destination and explain what would happen. */
  window.addEventListener('dragover', event => {
    const types = [...(event.dataTransfer?.types || [])];
    if (!types.includes('Files') || types.includes(FILE_DRAG_TYPE)) return;
    event.preventDefault();
    const target = fixtureDropTarget(event.target);
    event.dataTransfer.dropEffect = target?.path && writableFixture(target.path) ? 'copy' : 'none';
    if (!$('.fixture-drop-target')?.isSameNode(target?.node)) { $('.fixture-drop-target')?.classList.remove('fixture-drop-target'); target?.node.classList.add('fixture-drop-target'); }
    if (!dragCue) { dragCue = document.createElement('div'); dragCue.className = 'fixture-drag-cue'; dragCue.setAttribute('role', 'status'); document.body.append(dragCue); }
    dragCue.textContent = target?.path ? (writableFixture(target.path) ? `Copy → ${folderLabel(target.path)}` : 'Unavailable here') : 'Drop on a folder, pane or tab';
  }, true);
  window.addEventListener('drop', event => {
    const types = [...(event.dataTransfer?.types || [])];
    if (!types.includes('Files') || types.includes(FILE_DRAG_TYPE)) return;
    event.preventDefault(); event.stopImmediatePropagation();
    const target = fixtureDropTarget(event.target);
    const count = event.dataTransfer.files.length;
    endFixtureDrag();
    if (!target?.path || !writableFixture(target.path)) return;
    toast(`${count} ${count === 1 ? 'item' : 'items'} from another app would be copied to ${folderLabel(target.path)}. Nothing was copied in this design.`, 'copy');
  }, true);
  window.addEventListener('dragleave', event => { if (!event.relatedTarget) hideDragCue(); }, true);

  initExplorerExtras();
}

/* ---------- smaller Explorer details ---------- */
let infotip = null;
function hideInfotip() {
  clearTimeout(infotip?.timer);
  infotip?.el?.remove();
  infotip = null;
}
function showInfotip(item, x, y) {
  const file = files.find(f => f.id === Number(item.dataset.preview || item.dataset.file));
  if (!file || !item.isConnected) return;
  const el = document.createElement('div');
  el.className = 'infotip';
  el.setAttribute('role', 'tooltip');
  const type = file.ext === 'DIR' ? 'File folder' : `${file.ext} file`;
  el.innerHTML = `<b>${esc(file.name)}</b><dl><dt>Type</dt><dd>${esc(type)}</dd>${file.ext === 'DIR' ? '' : `<dt>Size</dt><dd>${esc(file.size || 'Unknown')}</dd>`}<dt>Date modified</dt><dd>${esc(file.modified)}</dd>${file.tag ? `<dt>Tag</dt><dd>${esc(file.tag)}</dd>` : ''}</dl>`;
  document.body.append(el);
  const r = el.getBoundingClientRect();
  el.style.left = Math.min(x + 14, innerWidth - r.width - 8) + 'px';
  el.style.top = (y + 22 + r.height > innerHeight ? y - r.height - 10 : y + 22) + 'px';
  infotip.el = el;
}
function historyMenu(direction, anchor) {
  const tabHistory = shellHistory();
  const list = direction === 'back' ? [...tabHistory.back].reverse() : [...tabHistory.forward].reverse();
  if (!list.length) return;
  const label = snap => snap.route === 'files' ? folderLabel(snap.folder) : routeTitles[snap.route] || snap.route;
  menu(list.slice(0, 10).map((snap, i) => [label(snap), `history-${direction}:${i + 1}`, snap.route === 'files' ? 'folder' : 'home']), anchor);
  $('.context-menu')?.setAttribute('aria-label', direction === 'back' ? 'Recent locations' : 'Forward locations');
}
function focusRegions() {
  return [
    $('.sidebar .nav-item.active') || $('.sidebar .nav-item'),
    $('.explorer-navigation .folder-breadcrumb button:last-of-type') || $('.explorer-navigation button'),
    explorerItemButton(explorerFocus ?? selected) || $('.workspace [data-explorer-list] [data-preview]') || $('#main'),
    $('.inspector button, .inspector [tabindex]'),
    $('.statusbar button')
  ].filter(el => el && el.offsetParent !== null);
}

function initExplorerExtras() {
  RIVET_COMMANDS.push(
    ['newWindow', 'New window', 'Ctrl+N', 'new-window', 'Global'],
    ['searchAlt', 'Search (alternate)', 'Ctrl+E', 'route:search', 'Global'],
    ['searchF3', 'Search (F3)', 'F3', 'route:search', 'Global'],
    ['copyPath', 'Copy as path', 'Ctrl+Shift+C', 'copy-path', 'Files'],
    ['recycleAlt', 'Move to Recycle Bin (alternate)', 'Ctrl+D', 'modal:delete', 'Files']
  );
  document.documentElement.classList.toggle('hide-item-checks', !!prefs.hideChecks);

  const baseHandle = handleAction;
  handleAction = function (action, trigger, event) {
    const [kind, ...rest] = String(action).split(':');
    const steps = Number(rest.join(':')) || 1;
    if (kind === 'history-back' || kind === 'history-forward') {
      closeMenu();
      // Jump several entries at once; the skipped entries move to the opposite list in order.
      const tabHistory = shellHistory();
      const [from, to] = kind === 'history-back' ? [tabHistory.back, tabHistory.forward] : [tabHistory.forward, tabHistory.back];
      if (!from.length) return;
      const count = Math.min(steps, from.length);
      const skipped = from.splice(from.length - count + 1, count - 1);
      const target = from.pop();
      to.push(shellSnapshot(), ...skipped.reverse());
      shellRestore(target);
      return;
    }
    if (kind === 'new-window') {
      // Explorer opens the new window at the current location.
      const url = new URL(location.href);
      url.searchParams.set('workspace-window', String(newFixtureId()));
      if (!window.open(url, '_blank')) toast('Allow pop-ups to open another Rivet window.', 'info');
      return;
    }
    if (kind === 'toggle-checkboxes') {
      closeMenu();
      prefs.hideChecks = !prefs.hideChecks; savePrefs();
      document.documentElement.classList.toggle('hide-item-checks', prefs.hideChecks);
      toast(prefs.hideChecks ? 'Item check boxes hidden.' : 'Item check boxes shown.', 'check');
      return;
    }
    return baseHandle(action, trigger, event);
  };

  /* Infotips: hovering an item for a moment shows its type, size and date, as in Explorer. */
  window.addEventListener('pointerover', event => {
    const item = event.target.closest?.('.workspace [data-explorer-list] [data-preview],.workspace [data-explorer-list] [data-file]');
    if (!item || event.pointerType === 'touch') { if (!event.target.closest?.('.infotip')) hideInfotip(); return; }
    if (infotip?.item === item) return;
    hideInfotip();
    infotip = {item, timer:setTimeout(() => showInfotip(item, event.clientX, event.clientY), 900)};
  }, true);
  ['pointerdown', 'wheel', 'keydown', 'dragstart'].forEach(type => window.addEventListener(type, hideInfotip, true));
  window.addEventListener('pointerout', event => {
    if (infotip && !infotip.item.contains(event.relatedTarget)) hideInfotip();
  }, true);

  /* Right-click Back or Forward lists recent locations. */
  window.addEventListener('contextmenu', event => {
    const nav = event.target.closest?.('.explorer-navigation [data-shell="back"],.explorer-navigation [data-shell="forward"]');
    if (!nav) return;
    event.preventDefault(); event.stopImmediatePropagation();
    historyMenu(nav.dataset.shell, nav);
  }, true);

  /* Right-click a column header: columns, sort and group. */
  window.addEventListener('contextmenu', event => {
    const head = event.target.closest?.('.workspace [data-explorer-list] thead');
    if (!head) return;
    event.preventDefault(); event.stopImmediatePropagation();
    menu([
      ['Choose columns…', 'modal:column-editor', 'list'],
      ['-'],
      ['Sort by', 'shell-menu:sort', 'list'],
      ['Group by', 'shell-menu:group', 'collection']
    ], {getBoundingClientRect:() => ({left:event.clientX, bottom:event.clientY, top:event.clientY, right:event.clientX, width:0, height:0})});
  }, true);

  /* F6 and Shift+F6 move between the navigation pane, address bar, file list, inspector and status bar. */
  window.addEventListener('keydown', event => {
    if (event.key !== 'F6' || event.ctrlKey || event.altKey || event.metaKey || $('#modal').open) return;
    const regions = focusRegions();
    if (!regions.length) return;
    event.preventDefault(); event.stopImmediatePropagation();
    const current = regions.findIndex(el => el.contains(document.activeElement) || el === document.activeElement || el.closest('.sidebar,.explorer-navigation,.inspector,.statusbar,#main')?.contains(document.activeElement));
    const next = regions[(current + (event.shiftKey ? -1 : 1) + regions.length) % regions.length];
    next.focus();
  }, true);

  /* A link dragged in from a browser can become a download into the folder under the pointer. */
  window.addEventListener('dragover', event => {
    const types = [...(event.dataTransfer?.types || [])];
    if (!types.includes('text/uri-list') || types.includes('Files') || types.includes(FILE_DRAG_TYPE)) return;
    const target = fixtureDropTarget(event.target);
    if (!target?.path || !writableFixture(target.path)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = 'copy';
    if (!$('.fixture-drop-target')?.isSameNode(target.node)) { $('.fixture-drop-target')?.classList.remove('fixture-drop-target'); target.node.classList.add('fixture-drop-target'); }
    if (!dragCue) { dragCue = document.createElement('div'); dragCue.className = 'fixture-drag-cue'; dragCue.setAttribute('role', 'status'); document.body.append(dragCue); }
    dragCue.textContent = `Download → ${folderLabel(target.path)}`;
  }, true);
  window.addEventListener('drop', event => {
    const types = [...(event.dataTransfer?.types || [])];
    if (!types.includes('text/uri-list') || types.includes('Files') || types.includes(FILE_DRAG_TYPE)) return;
    event.preventDefault(); event.stopImmediatePropagation();
    const target = fixtureDropTarget(event.target);
    const url = event.dataTransfer.getData('text/uri-list').split(/\r?\n/).find(line => line && !line.startsWith('#'));
    endFixtureDrag();
    if (!target?.path || !url) return;
    let host = '';
    try { host = new URL(url).host; } catch { return; }
    toast(`Link from ${host} ready to download into ${folderLabel(target.path)}. Nothing was downloaded.`, 'download', 'Review download', {action:'modal:add-download'});
  }, true);
}
