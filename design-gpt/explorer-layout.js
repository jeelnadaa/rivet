/* Direct controls for the standard Explorer layout. Block layouts use the grid editor. */
let explorerResize = null;
let movingPane = null;

function decorateExplorerLayout() {
  const shell = $('.app-shell');
  if (!shell) return;
  shell.classList.toggle('sidebar-collapsed', Boolean(prefs.sidebarCollapsed));
  if (prefs.sidebarWidth) shell.style.setProperty('--sidebar-width', prefs.sidebarWidth + 'px');
  if (prefs.inspectorWidth) shell.style.setProperty('--inspector-width', prefs.inspectorWidth + 'px');
  const sidebar = $('.sidebar', shell);
  const expanded = !prefs.sidebarCollapsed;
  const navToggle = ib('pane', 'sidebar-collapse', expanded ? 'Collapse sidebar' : 'Expand sidebar');
  $('.navigation-buttons', shell).insertAdjacentHTML('beforeend', navToggle);
  const toggle = $('[data-action="sidebar-collapse"]', shell);
  toggle.setAttribute('aria-expanded', String(expanded));
  toggle.setAttribute('aria-controls', 'rivet-sidebar');
  sidebar.id = 'rivet-sidebar';
  if (expanded) addLayoutSplitter(sidebar, 'Sidebar', 'sidebarWidth', '--sidebar-width', 148, 340);
  const inspectorPanel = $('.main-body > .inspector', shell);
  if (inspectorPanel) addLayoutSplitter(inspectorPanel, 'Inspector', 'inspectorWidth', '--inspector-width', 200, 420);
  const grid = $('.pane-grid', shell);
  if (!grid) return;
  if (tabs[activeTab].paneWidth) grid.style.setProperty('--first-pane-width', tabs[activeTab].paneWidth + '%');
  if (paneCount === 2) addLayoutSplitter($('.pane', grid), 'First pane', 'paneWidth', '--first-pane-width', 28, 72, grid);
  const collapsed = tabs[activeTab].collapsedPanes ??= new Set();
  $$('[data-pane]', grid).forEach(pane => {
    const index = Number(pane.dataset.pane);
    const hidden = collapsed.has(index);
    pane.classList.toggle('collapsed-pane', hidden);
    $('.pane-files', pane).hidden = hidden;
    const controls = `<div class="row pane-controls"><button type="button" class="icon-button pane-move" data-move-pane="${index}" draggable="true" data-action="pane-reorder:${index}" aria-label="Move pane ${index + 1}" title="Drag to swap panes or open move options">⠿</button>${ib(hidden?'down':'up',`pane-collapse:${index}`,hidden?'Expand pane':'Collapse pane')}</div>`;
    $('.pane-head', pane).insertAdjacentHTML('beforeend', controls);
    const collapse = $(`[data-action="pane-collapse:${index}"]`,pane);
    collapse.disabled = !hidden && [...collapsed].filter(i=>i<paneCount).length >= paneCount-1;
    collapse.setAttribute('aria-expanded', String(!hidden));
  });
}

function addLayoutSplitter(panel, label, key, property, min, max, grid) {
  const splitter = document.createElement('div');
  splitter.className = 'region-splitter';
  splitter.tabIndex = 0;
  splitter.setAttribute('role', 'separator');
  splitter.setAttribute('aria-orientation', 'vertical');
  splitter.setAttribute('aria-label', `Resize ${label}`);
  splitter.setAttribute('aria-valuemin', min);
  splitter.setAttribute('aria-valuemax', max);
  panel.append(splitter);
  const owner = grid ? tabs[activeTab] : prefs;
  const surface = grid || $('.app-shell');
  const measure = () => grid ? (panel.offsetWidth / grid.offsetWidth) * 100 : panel.offsetWidth;
  const initial = () => owner[key] ?? measure();
  const paint = value => {
    surface.style.setProperty(property, value + (grid ? '%' : 'px'));
    splitter.setAttribute('aria-valuenow', Math.round(value));
  };
  const clamp = value => Math.max(min, Math.min(max, value));
  const persist = value => { owner[key] = value; if (!grid) savePrefs(); };
  splitter.setAttribute('aria-valuenow', Math.round(initial()));
  const direction = key === 'inspectorWidth' ? -1 : 1;
  splitter.onpointerdown = event => {
    if (event.button || explorerResize) return;
    event.preventDefault();
    const start = initial();
    const scale = grid ? 100 / grid.offsetWidth : 1;
    splitter.focus({preventScroll:true});
    splitter.setPointerCapture(event.pointerId);
    explorerResize = {id:event.pointerId, start, value:start, offset:event.clientX, scale:scale*direction, paint, persist};
  };
  splitter.onpointermove = event => {
    if (explorerResize?.id !== event.pointerId) return;
    explorerResize.value = clamp(explorerResize.start + (event.clientX - explorerResize.offset) * explorerResize.scale);
    paint(explorerResize.value);
  };
  const finish = (event, cancel) => {
    if (explorerResize?.id !== event.pointerId) return;
    finishExplorerResize(cancel);
  };
  splitter.onpointerup = event => finish(event, false);
  splitter.onpointercancel = event => finish(event, true);
  splitter.onlostpointercapture = event => finish(event, true);
  splitter.onkeydown = event => {
    const step = grid ? 3 : 12;
    const change = {ArrowLeft:-step*direction,ArrowRight:step*direction,Home:min-initial(),End:max-initial()}[event.key];
    if (change === undefined) return;
    event.preventDefault();
    const value = clamp(initial()+change);
    paint(value);
    persist(value);
  };
}

function finishExplorerResize(cancel) {
  const resize = explorerResize;
  explorerResize = null;
  if (cancel) resize.paint(resize.start);
  else resize.persist(resize.value);
}

function swapExplorerPanes(source, destination) {
  if (source === destination || !paneLocations[source] || !paneLocations[destination]) return;
  const tab = tabs[activeTab];
  saveExplorerSelection();
  const states = tab.fileViews;
  if (states) {
    tab.fileViews = new Map([...states].map(([key,value]) => {
      const coordinates = JSON.parse(key);
      if (coordinates[1] === source) coordinates[1] = destination;
      else if (coordinates[1] === destination) coordinates[1] = source;
      return [JSON.stringify(coordinates),value];
    }));
  }
  [paneLocations[source],paneLocations[destination]] = [paneLocations[destination],paneLocations[source]];
  if (activePane === source) activePane = destination;
  else if (activePane === destination) activePane = source;
  folder = paneLocations[0];
  shellHistory().current = shellSnapshot();
  explorerScope = null;
  render();
  $(`[data-move-pane="${destination}"]`)?.focus({preventScroll:true});
  $('#announcer').textContent = `Swapped pane ${source+1} and pane ${destination+1}.`;
}

function clearPanePreview() {
  $$('.pane-layout-preview').forEach(label => label.remove());
}

function bindExplorerLayout() {
  const type = 'application/x-rivet-pane';
  document.addEventListener('dragstart', event => {
    const handle = event.target.closest('[data-move-pane]');
    if (!handle) return;
    movingPane = Number(handle.dataset.movePane);
    event.dataTransfer.setData(type, String(movingPane));
    event.dataTransfer.effectAllowed = 'move';
  });
  document.addEventListener('dragover', event => {
    if (movingPane === null || !event.dataTransfer.types.includes(type)) return;
    const target = event.target.closest('.pane-grid > [data-pane]');
    const destination = target ? Number(target.dataset.pane) : null;
    if (destination === movingPane || destination === null) { clearPanePreview(); return; }
    event.preventDefault();
    event.dataTransfer.dropEffect = 'move';
    if ($('.pane-layout-preview',target)) return;
    clearPanePreview();
    for (const [place, content, displaced] of [[destination,movingPane,false],[movingPane,destination,true]]) {
      const label = document.createElement('div');
      label.className = 'pane-layout-preview block-placement' + (displaced ? ' displaced' : '');
      label.setAttribute('aria-hidden','true');
      const text = document.createElement('span');
      text.textContent = `${paneLocations[content]} · ${displaced ? 'moves here' : 'lands here'}`;
      label.append(text);
      $(`.pane-grid > [data-pane="${place}"]`).append(label);
    }
    $('#announcer').textContent = `${paneLocations[movingPane]} moves to pane ${destination+1}. ${paneLocations[destination]} moves to pane ${movingPane+1}.`;
  });
  document.addEventListener('drop', event => {
    if (movingPane === null || !event.dataTransfer.types.includes(type)) return;
    const target = event.target.closest('.pane-grid > [data-pane]');
    const source = movingPane;
    movingPane = null;
    clearPanePreview();
    if (!target) return;
    event.preventDefault();
    swapExplorerPanes(source, Number(target.dataset.pane));
  });
  document.addEventListener('dragend', () => { movingPane = null; clearPanePreview(); });
  document.addEventListener('keydown', event => {
    if (event.key === 'Escape' && explorerResize) { event.preventDefault(); finishExplorerResize(true); }
  }, true);
}
