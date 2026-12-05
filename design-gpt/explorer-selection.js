/* File-view state and incremental updates for the design fixtures. */
let explorerScope;
let explorerFocus = null;
let explorerRangeBase = null;
let explorerDragActive = false;
let explorerRefreshPending = false;
let explorerSortByName = false;
let explorerMarquee = null;
let suppressMarqueeClick = false;

function explorerFileRoute() { return ['home', 'files', 'search', 'recycle'].includes(route); }
function explorerPath(index = activePane) {
  if (layoutSaved?.enabled && ['home', 'files'].includes(route)) return paneLocations[index] || folder;
  if (route === 'files' && (paneCount > 1 || layoutSaved?.enabled)) return paneLocations[index] || folder;
  return route === 'files' ? folder : null;
}
function explorerItems(index = activePane) {
  if (layoutSaved?.enabled && ['home', 'files'].includes(route)) return sortExplorerItems(layoutFileItems(index));
  if (route !== 'files') return sortExplorerItems(visibleFiles());
  const path = explorerPath(index);
  return sortExplorerItems(filterFiles(files.filter(file => path === 'All files' || file.location === path)));
}
const explorerNameOrder = new Intl.Collator(undefined, {numeric:true, sensitivity:'base'});
function sortExplorerItems(items) {
  if (!explorerSortByName) return items;
  return [...items].sort((a,b) => explorerNameOrder.compare(a.name,b.name) * (sortAsc ? 1 : -1));
}
function selectionScope(index = activePane) {
  const tab = tabs[activeTab];
  if (!tab) return null;
  tab.fileViews ??= new Map();
  const key = JSON.stringify([route, index, explorerPath(index), route === 'search' ? query : null]);
  return {states: tab.fileViews, key, index};
}
function saveExplorerSelection() {
  explorerScope?.states.set(explorerScope.key, {
    ids: [...selectedIds], selected, anchor: selectionAnchor, focus: explorerFocus,
    top: explorerScroller(explorerScope.index)?.scrollTop || 0
  });
}
function restoreExplorerSelection(index = activePane, {scroll = false} = {}) {
  if (!explorerFileRoute()) { explorerScope = null; return; }
  const scope = selectionScope(index);
  if (!scope) return;
  if (explorerScope?.states === scope.states && explorerScope?.key === scope.key) return;
  explorerScope = scope;
  const saved = scope.states.get(scope.key);
  selectedIds = new Set(saved?.ids || []);
  selected = saved?.selected ?? null;
  selectionAnchor = saved?.anchor ?? null;
  explorerFocus = saved?.focus ?? null;
  explorerRangeBase = null;
  selectionNeedsReset = false;
  if (scroll && saved) explorerScroller(index)?.scrollTo({top: saved.top, behavior: 'instant'});
}
function explorerScroller(index) {
  const standard = $(`.pane[data-pane="${index}"] .pane-files`);
  if (standard) return standard;
  const block = $(`.layout-file-surface[data-pane="${index}"]`);
  return block?.closest('#main') || block?.closest('.block-content') || $('#main');
}
function explorerTargetPane(el) {
  const key = el?.closest('[data-pane]')?.dataset.pane;
  return key == null ? activePane : Number(key);
}
function activateExplorerPane(index) {
  if (index === activePane) return;
  saveExplorerSelection();
  activePane = index;
  restoreExplorerSelection(index);
  if (route === 'files') {
    shellHistory().current = shellSnapshot();
    updateExplorerBreadcrumbs();
  }
  updateExplorerSelection();
}
function updateExplorerBreadcrumbs() {
  const current = $('.folder-breadcrumb');
  if (!current) return;
  const template = document.createElement('template');
  template.innerHTML = shellNavigation();
  current.replaceChildren(...$('.folder-breadcrumb',template.content).childNodes);
}
function reconcileExplorerSelection() {
  if (!explorerFileRoute()) return;
  restoreExplorerSelection();
  const available = new Set(explorerItems().map(file => file.id));
  selectedIds = new Set([...selectedIds].filter(id => available.has(id)));
  selected = selectedIds.has(selected) ? selected : [...selectedIds][0] ?? null;
  if (!available.has(selectionAnchor)) selectionAnchor = null;
  if (!available.has(explorerFocus)) explorerFocus = null;
}

function explorerSelectionFor(index) {
  if (index === activePane) return selectedIds;
  const scope = selectionScope(index);
  return new Set(scope?.states.get(scope.key)?.ids || []);
}
function updateExplorerSelection() {
  const main = $('#main');
  if (!main) return;
  $$('.workspace [data-explorer-list] [data-preview]').forEach(button => {
    const pane = explorerTargetPane(button);
    const id = Number(button.dataset.preview);
    const checked = explorerSelectionFor(pane).has(id);
    button.setAttribute('aria-pressed', String(checked));
    button.classList.toggle('selected', checked);
    const row = button.closest('[data-file]');
    row?.classList.toggle('selected', checked);
    const checkbox = row?.querySelector('[data-select-file]');
    if (checkbox) checkbox.checked = checked;
  });
  $$('.pane[data-pane],.layout-file-surface[data-pane]').forEach(pane => {
    pane.classList.toggle('active', Number(pane.dataset.pane) === activePane);
  });
  const count = $('.table-footer > span', main);
  if (count && route === 'files') count.textContent = `${explorerItems().length} items · ${selectedIds.size} selected`;
  $$('.pane-blank', main).forEach(blank => {
    const empty = !explorerItems(explorerTargetPane(blank)).length;
    // Rewrite only when the state changes, so selection updates never replace the buttons under focus.
    const state = !empty ? '' : fileFilter === 'All files' ? 'empty' : 'filtered';
    if (blank.dataset.state !== state) {
      blank.dataset.state = state;
      blank.innerHTML = state === 'empty'
        ? `<div class="empty-folder" role="status">${icon('folder')}<strong>This folder is empty.</strong><span>Drag files here, paste, or create something new.</span><div class="row gap-sm">${btn('New folder','modal:new-folder','plus','small')}${clipboard?.ids?.length ? btn('Paste','paste','paste','ghost small') : ''}</div></div>`
        : state === 'filtered'
          ? `<div class="empty-folder" role="status">${icon('search')}<strong>No items match “${esc(fileFilter)}”.</strong>${btn('Show all files','file-filter:All files','list','ghost small')}</div>`
          : '';
    }
    blank.classList.toggle('empty-pane', empty);
  });
  updateClipboardView();
}
function fileVersion(file) {
  return esc(JSON.stringify([file.name,file.ext,file.cls,file.size,file.modified,file.location,file.tag]));
}
function emptyExplorerInspector() {
  return `<aside class="inspector" aria-label="File inspector"><div class="row spread"><h2>Inspector</h2>${ib('close','toggle-inspector','Close inspector')}</div><p class="muted" style="margin-top:20px">Select a file to see its details.</p></aside>`;
}
function selectExplorerItem(id, {shiftKey = false, ctrlKey = false, metaKey = false} = {}) {
  const additive = ctrlKey || metaKey;
  const order = explorerItems().map(file => file.id);
  const index = order.indexOf(id);
  if (index < 0) return;
  if (shiftKey) {
    if (!order.includes(selectionAnchor)) selectionAnchor = order.includes(explorerFocus) ? explorerFocus : id;
    const start = order.indexOf(selectionAnchor);
    if (additive) explorerRangeBase ??= new Set(selectedIds);
    selectedIds = new Set([...(additive ? explorerRangeBase : []), ...order.slice(Math.min(start, index), Math.max(start, index) + 1)]);
  } else {
    explorerRangeBase = null;
    selectionAnchor = id;
    if (additive) {
      if (selectedIds.has(id)) selectedIds.delete(id);
      else selectedIds.add(id);
    } else selectedIds = new Set([id]);
  }
  explorerFocus = id;
  selected = selectedIds.has(id) ? id : [...selectedIds][0] ?? null;
  updateExplorerSelection();
  saveExplorerSelection();
  refreshExplorerInspector();
}
function clearExplorerSelection() {
  selectedIds.clear();
  selected = null;
  selectionAnchor = null;
  explorerFocus = null;
  explorerRangeBase = null;
  updateExplorerSelection();
  saveExplorerSelection();
  refreshExplorerInspector();
}
function refreshExplorerInspector() {
  const panel = $('.inspector');
  if (!panel) return;
  const file = files.find(item => item.id === selected);
  const key = file ? JSON.stringify([file.id, file.name, file.modified, file.tag]) : '';
  if (panel.dataset.explorerFile === key) return;
  const view = document.createElement('template');
  view.innerHTML = file ? inspector(file) : emptyExplorerInspector();
  panel.replaceChildren(...view.content.firstElementChild.childNodes);
  panel.dataset.explorerFile = key;
}

function explorerRowKey(node) { return node.dataset.file || node.dataset.preview; }
function updateListing(container, nextContainer, scroller) {
  const old = new Map([...container.children].filter(node => explorerRowKey(node)).map(node => [explorerRowKey(node), node]));
  const bounds = scroller.getBoundingClientRect();
  const anchor = [...old.values()].find(node => node.getBoundingClientRect().bottom > bounds.top);
  const anchorOffset = anchor?.getBoundingClientRect().top;
  const focused = document.activeElement;
  const focusedItem = focused?.closest('[data-file],[data-preview]');
  const focusedKey = focusedItem && explorerRowKey(focusedItem);
  const priorIndex = [...old.keys()].indexOf(focusedKey);
  const focusWasInList = container.contains(focused);
  const newNodes = [...nextContainer.children].filter(node => explorerRowKey(node));
  newNodes.forEach((next, index) => {
    const key = explorerRowKey(next);
    const existing = old.get(key);
    const node = existing || next;
    if (existing && existing.dataset.fileVersion !== next.dataset.fileVersion) {
      if (existing.contains(focused) && (focused.matches('input:not([type=checkbox])') || focused.isContentEditable)) return;
      const currentCells = [...existing.children];
      const nextCells = [...next.children];
      currentCells.forEach((cell, cellIndex) => {
        if (!nextCells[cellIndex] || cell.textContent === nextCells[cellIndex].textContent) return;
        const label = cell.querySelector('[data-preview]');
        const nextLabel = nextCells[cellIndex].querySelector('[data-preview]');
        if (label && nextLabel) {
          label.textContent = nextLabel.textContent;
          label.setAttribute('aria-label', nextLabel.getAttribute('aria-label'));
          cell.querySelector('[data-select-file]')?.setAttribute('aria-label', nextLabel.getAttribute('aria-label'));
          const tag = cell.querySelector('.tag');
          const nextTag = nextCells[cellIndex].querySelector('.tag');
          if (tag && nextTag) tag.textContent = nextTag.textContent;
          else if (tag) tag.remove();
          else if (nextTag) label.parentElement.append(nextTag);
        } else cell.textContent = nextCells[cellIndex].textContent;
      });
      existing.dataset.fileVersion = next.dataset.fileVersion;
    }
    const position = container.children[index] || null;
    if (position !== node) {
      if (node.parentNode === container && typeof container.moveBefore === 'function') container.moveBefore(node, position);
      else container.insertBefore(node, position);
    }
    old.delete(key);
  });
  old.forEach(node => node.remove());
  if (anchor?.isConnected && scroller.scrollTop > 0) scroller.scrollTop += anchor.getBoundingClientRect().top - anchorOffset;
  if (focusWasInList && !focused.isConnected) {
    const replacement = container.children[Math.min(priorIndex, container.children.length - 1)];
    const nextFocus = replacement?.querySelector('[data-preview]') || replacement?.closest('[data-preview]');
    (nextFocus || $('#main'))?.focus({preventScroll: true});
    if (explorerTargetPane(container) === activePane) explorerFocus = nextFocus ? Number(nextFocus.dataset.preview) : null;
  } else if (focusWasInList && document.activeElement !== focused) focused.focus({preventScroll:true});
}

function refreshExplorerViews() {
  if (explorerDragActive || $('#modal').open || $('.context-menu')) { explorerRefreshPending = true; return; }
  explorerRefreshPending = false;
  if (!explorerFileRoute()) return;
  reconcileExplorerSelection();
  $$('[data-explorer-list]').forEach(list => {
    const index = explorerTargetPane(list);
    const scroller = explorerScroller(index);
    if (!scroller) return;
    const items = explorerItems(index);
    const html = list.classList.contains('file-grid') ? fileView(items, true) : table(items, list.dataset.compact === 'true', true);
    const template = document.createElement('template');
    template.innerHTML = html.trim();
    const grid = list.classList.contains('file-grid');
    const header = $('[data-action="sort"]',list);
    if (header) header.textContent = 'Name ' + (sortAsc ? '↓' : '↑');
    updateListing(grid ? list : $('tbody', list), grid ? template.content.firstElementChild : $('tbody', template.content), scroller);
  });
  updateExplorerSelection();
  refreshExplorerInspector();
  saveExplorerSelection();
}
function queueExplorerRefresh() {
  if (explorerRefreshPending) return;
  explorerRefreshPending = true;
  requestAnimationFrame(refreshExplorerViews);
}

/* Blank space that starts a selection rectangle or clears the selection on click,
   as in Explorer: below the list, between grid items and around the file view. */
const EXPLORER_NOT_BLANK = '[data-preview],[data-file],input,textarea,select,button,a,label,summary,thead,.inline-rename,.inspector,.context-menu,.folder-head,.page-heading,.statusbar,.query-chips,.syntax-help,.file-group-head,.tabs-line,.filter-row';
function explorerBlankSurface(target) {
  if (!explorerFileRoute() || !target?.closest || target.closest(EXPLORER_NOT_BLANK)) return null;
  const surface = target.closest('.pane-files,.single-file-pane,.layout-file-surface,[data-explorer-list]');
  if (surface) return surface;
  if (target.matches('#main,.main-body') && $('#main [data-explorer-list]')) return $('#main');
  return null;
}

function startExplorerMarquee(event) {
  if (event.button !== 0 || event.pointerType === 'touch') return;
  const surface = explorerBlankSurface(event.target);
  if (!surface) return;
  const index = explorerTargetPane(surface);
  activateExplorerPane(index);
  const scroller = explorerScroller(index) || $('#main');
  const rect = scroller.getBoundingClientRect();
  explorerMarquee = {
    pointer:event.pointerId, surface, scroller,
    x:event.clientX - rect.left + scroller.scrollLeft, y:event.clientY - rect.top + scroller.scrollTop,
    clientX:event.clientX, clientY:event.clientY,
    base:new Set(selectedIds), selected, anchor:selectionAnchor, focus:explorerFocus,
    mode:event.shiftKey?'add':event.ctrlKey||event.metaKey?'toggle':'replace'
  };
  event.preventDefault();
  surface.setPointerCapture(event.pointerId);
}

function paintExplorerMarquee() {
  const drag = explorerMarquee;
  if (!drag?.box) return;
  const {scroller} = drag;
  const rect = scroller.getBoundingClientRect();
  const cx = Math.max(rect.left, Math.min(drag.clientX, rect.right)) - rect.left + scroller.scrollLeft;
  const cy = Math.max(rect.top, Math.min(drag.clientY, rect.bottom)) - rect.top + scroller.scrollTop;
  const x = Math.min(drag.x, cx), y = Math.min(drag.y, cy);
  const w = Math.abs(cx - drag.x), h = Math.abs(cy - drag.y);
  // Drawn in viewport space and clipped to the scroller, so the rectangle stays attached to the content while it scrolls.
  const left = Math.max(rect.left, rect.left + x - scroller.scrollLeft);
  const top = Math.max(rect.top, rect.top + y - scroller.scrollTop);
  const right = Math.min(rect.right, rect.left + x + w - scroller.scrollLeft);
  const bottom = Math.min(rect.bottom, rect.top + y + h - scroller.scrollTop);
  drag.box.style.cssText = `left:${left}px;top:${top}px;width:${Math.max(0, right - left)}px;height:${Math.max(0, bottom - top)}px`;
  const ids = drag.mode === 'replace' ? new Set() : new Set(drag.base);
  $$('.workspace [data-explorer-list] [data-preview]').forEach(button => {
    if (explorerTargetPane(button) !== activePane) return;
    const target = button.closest('[data-file]') || button;
    const r = target.getBoundingClientRect();
    const ix = r.left - rect.left + scroller.scrollLeft, iy = r.top - rect.top + scroller.scrollTop;
    if (iy + r.height <= y || iy >= y + h || ix + r.width <= x || ix >= x + w) return;
    const id = Number(button.dataset.preview);
    if (drag.mode === 'toggle' && drag.base.has(id)) ids.delete(id);
    else ids.add(id);
  });
  selectedIds = ids;
  selected = ids.has(drag.selected) ? drag.selected : [...ids][0] ?? null;
  updateExplorerSelection();
}

function explorerMarqueeAutoScroll() {
  const drag = explorerMarquee;
  if (!drag?.box) return;
  const rect = drag.scroller.getBoundingClientRect();
  const edge = 36;
  const speed = d => Math.ceil(Math.min(1, d / edge) * 18);
  let dy = 0;
  if (drag.clientY < rect.top + edge) dy = -speed(rect.top + edge - drag.clientY);
  else if (drag.clientY > rect.bottom - edge) dy = speed(drag.clientY - (rect.bottom - edge));
  if (dy) {
    const before = drag.scroller.scrollTop;
    drag.scroller.scrollTop += dy;
    if (drag.scroller.scrollTop !== before) paintExplorerMarquee();
  }
  drag.frame = requestAnimationFrame(explorerMarqueeAutoScroll);
}

function moveExplorerMarquee(event) {
  const drag = explorerMarquee;
  if (!drag || drag.pointer !== event.pointerId) return;
  drag.clientX = event.clientX;
  drag.clientY = event.clientY;
  if (!drag.box) {
    const rect = drag.scroller.getBoundingClientRect();
    const sx = rect.left + drag.x - drag.scroller.scrollLeft, sy = rect.top + drag.y - drag.scroller.scrollTop;
    if (Math.max(Math.abs(event.clientX - sx), Math.abs(event.clientY - sy)) < 5) return;
    drag.box = document.createElement('div');
    drag.box.className = 'explorer-marquee';
    drag.box.setAttribute('aria-hidden','true');
    document.body.append(drag.box);
    explorerDragActive = true;
    document.documentElement.classList.add('is-marquee');
    drag.frame = requestAnimationFrame(explorerMarqueeAutoScroll);
  }
  paintExplorerMarquee();
}

function endExplorerMarquee(event, cancel = false) {
  const drag = explorerMarquee;
  if (!drag || drag.pointer !== event.pointerId) return;
  explorerMarquee = null;
  cancelAnimationFrame(drag.frame);
  if (drag.surface.hasPointerCapture?.(drag.pointer)) drag.surface.releasePointerCapture(drag.pointer);
  if (!drag.box) return;
  drag.box.remove();
  document.documentElement.classList.remove('is-marquee');
  explorerDragActive = false;
  suppressMarqueeClick = true;
  setTimeout(() => suppressMarqueeClick = false,0);
  if (cancel) {
    selectedIds = drag.base;
    selected = drag.selected;
    selectionAnchor = drag.anchor;
    explorerFocus = drag.focus;
  } else {
    selectionAnchor = selected;
    explorerFocus = selected;
    explorerRangeBase = null;
  }
  updateExplorerSelection();
  saveExplorerSelection();
  refreshExplorerInspector();
  if (!cancel && selected != null) $$(`.workspace [data-explorer-list] [data-preview="${selected}"]`).find(el => explorerTargetPane(el) === activePane)?.focus({preventScroll:true});
  if (explorerRefreshPending) requestAnimationFrame(refreshExplorerViews);
}

function explorerMovement(event, items) {
  const focus = items.findIndex(file => file.id === explorerFocus);
  const start = Math.max(0, focus);
  if (event.key === 'Home') return 0;
  if (event.key === 'End') return items.length - 1;
  const grid = $('#main .file-grid');
  const columns = grid ? getComputedStyle(grid).gridTemplateColumns.split(' ').length : 1;
  if (!grid && ['ArrowLeft','ArrowRight'].includes(event.key)) return null;
  const steps = {ArrowLeft:-1, ArrowRight:1, ArrowUp:-columns, ArrowDown:columns, PageUp:-10*columns, PageDown:10*columns};
  return Math.min(items.length - 1, Math.max(0, focus < 0 ? 0 : start + steps[event.key]));
}
function bindExplorerSelection() {
  document.addEventListener('keydown', event => {
    if (!explorerFileRoute() || event.isComposing || $('#modal').open || $('.context-menu')) return;
    if (event.key === 'Escape' && explorerMarquee) {
      event.preventDefault(); event.stopImmediatePropagation();
      endExplorerMarquee({pointerId:explorerMarquee.pointer},true);
      return;
    }
    const target = event.target;
    if (!target.closest('#main,.layout-file-surface') || target.closest('input,textarea,select,[contenteditable],button:not([data-preview])')) return;
    activateExplorerPane(explorerTargetPane(target));
    const additive = event.ctrlKey || event.metaKey;
    const items = explorerItems();
    if (event.key === ' ' && additive && explorerFocus !== null) {
      event.preventDefault(); event.stopImmediatePropagation();
      const anchor = selectionAnchor;
      selectExplorerItem(explorerFocus, {ctrlKey:true});
      if (anchor !== null) { selectionAnchor = anchor; saveExplorerSelection(); }
      return;
    }
    if (event.altKey || !items.length || !['Home','End','ArrowLeft','ArrowRight','ArrowUp','ArrowDown','PageUp','PageDown'].includes(event.key)) return;
    const index = explorerMovement(event, items);
    if (index === null) return;
    event.preventDefault(); event.stopImmediatePropagation();
    const id = items[index].id;
    if (additive && !event.shiftKey) explorerFocus = id;
    else selectExplorerItem(id, event);
    const button = $$(`.workspace [data-explorer-list] [data-preview="${id}"]`).find(el => explorerTargetPane(el) === activePane);
    button?.focus({preventScroll:true});
    button?.scrollIntoView({block:'nearest',inline:'nearest'});
    saveExplorerSelection();
  }, true);
  document.addEventListener('focusin', event => {
    const button = event.target.closest('.workspace [data-explorer-list] [data-preview]');
    if (!button || !explorerFileRoute()) return;
    activateExplorerPane(explorerTargetPane(button));
    explorerFocus = Number(button.dataset.preview);
    saveExplorerSelection();
  });
  document.addEventListener('click', event => {
    const checkbox = event.target.closest('.workspace [data-select-file]');
    if (!checkbox || !event.shiftKey || !explorerFileRoute()) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    activateExplorerPane(explorerTargetPane(checkbox));
    selectExplorerItem(Number(checkbox.dataset.selectFile), event);
    queueMicrotask(updateExplorerSelection);
  }, true);
  document.addEventListener('pointerdown', event => {
    const pane = event.target.closest('[data-pane]');
    if (pane && explorerFileRoute() && !event.target.closest('.layout-canvas')) activateExplorerPane(Number(pane.dataset.pane));
    startExplorerMarquee(event);
  });
  document.addEventListener('pointermove', moveExplorerMarquee);
  document.addEventListener('pointerup', endExplorerMarquee);
  document.addEventListener('pointercancel', event => endExplorerMarquee(event,true));
  document.addEventListener('lostpointercapture', event => endExplorerMarquee(event,true));
  document.addEventListener('click', event => {
    if (explorerBlankSurface(event.target) && !suppressMarqueeClick && !event.shiftKey && !event.ctrlKey && !event.metaKey) clearExplorerSelection();
    if (explorerRefreshPending && !explorerDragActive) requestAnimationFrame(refreshExplorerViews);
  });
  document.addEventListener('scroll', event => {
    if (!explorerFileRoute() || !event.target.matches?.('#main,.pane-files,.block-content')) return;
    const scope = selectionScope(explorerTargetPane(event.target));
    if (!scope) return;
    if (scope.states === explorerScope?.states && scope.key === explorerScope?.key) saveExplorerSelection();
    else scope.states.set(scope.key, {...scope.states.get(scope.key), top: event.target.scrollTop});
  }, true);
  $('#modal').addEventListener('close', () => { if (explorerRefreshPending) requestAnimationFrame(refreshExplorerViews); });
}

function initExplorerView() {
  const previousRender = render;
  let lastScreen;
  render = function () {
    previousRender();
    const shell = $('.app-shell');
    if (shell && lastScreen !== route) shell.dataset.pageMotion = '';
    lastScreen = route;
    decorateExplorerLayout();
    if (!explorerFileRoute()) return;
    updateExplorerSelection();
    const paneIndices = new Set($$('.workspace [data-explorer-list]').map(explorerTargetPane));
    paneIndices.forEach(index => {
      const scope = selectionScope(index);
      const top = scope?.states.get(scope.key)?.top;
      if (top) explorerScroller(index)?.scrollTo({top, behavior:'instant'});
    });
  };
}
