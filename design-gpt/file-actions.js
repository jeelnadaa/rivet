/* The top bar uses Rivet's existing command handlers and sample file selection. */
const FILE_ACTIONS = {
  new: ['New', 'plus', 'shell-menu:new'],
  cut: ['Cut', 'cut', 'cut', 'selected'],
  copy: ['Copy', 'copy', 'copy', 'selected'],
  paste: ['Paste', 'paste', 'paste', 'clipboard'],
  rename: ['Rename', 'rename', 'modal:rename', 'single'],
  recycle: ['Recycle', 'trash', 'modal:delete', 'selection'],
  open: ['Open', 'external', 'open-selected', 'single'],
  openWith: ['Open with', 'external', 'modal:open-with', 'single'],
  preview: ['Quick Look', 'eye', 'modal:preview', 'single'],
  path: ['Copy path', 'copy', 'copy-path', 'single'],
  batch: ['Batch rename', 'rename', 'modal:batch-rename', 'selection'],
  compress: ['Compress', 'archive', 'modal:compress', 'selection'],
  share: ['Share', 'external', 'modal:share-file', 'selection'],
  properties: ['Properties', 'info', 'modal:properties', 'single'],
  terminal: ['Terminal', 'terminal', 'shell-menu:terminal'],
  sort: ['Sort', 'list', 'shell-menu:sort'],
  view: ['View', 'grid', 'shell-menu:view'],
  refresh: ['Refresh', 'refresh', 'refresh-view'],
  undo: ['Undo recycle', 'back', 'undo', 'undo']
};

const ACTION_PRESETS = {
  Explorer: ['new', 'cut', 'copy', 'paste', 'rename', 'recycle', 'sort', 'view'],
  Minimal: ['new', 'view'],
  Organize: ['new', 'batch', 'compress', 'path', 'preview', 'properties'],
  Developer: ['terminal', 'path', 'copy', 'paste', 'openWith', 'refresh', 'view']
};

const supportsToolbarFocusGroup = 'focusGroup' in HTMLElement.prototype;
let actionBarDraft;
let actionBarKey;
let actionBarObserver;
let draggedAction;

function actionBarDefaults() {
  return {pins: [...ACTION_PRESETS.Explorer], labels: 'smart', visible: true};
}

function validateActionBar(config) {
  return config && Array.isArray(config.pins) && config.pins.length <= Object.keys(FILE_ACTIONS).length &&
    config.pins.every(id => typeof id === 'string' && Object.hasOwn(FILE_ACTIONS, id)) &&
    new Set(config.pins).size === config.pins.length &&
    ['smart', 'text', 'icons'].includes(config.labels) && typeof config.visible === 'boolean';
}

function actionBarPreferences() {
  const installed = prefs.fileActionBars;
  const workspaces = installed?.workspaces;
  const workspace = workspaces && Object.hasOwn(workspaces, currentWorkspace) ? workspaces[currentWorkspace] : null;
  if (validateActionBar(workspace)) return workspace;
  return validateActionBar(installed?.default) ? installed.default : actionBarDefaults();
}

function fileActionsVisibleHere() {
  return ['home', 'files', 'search'].includes(route) && stateMode === 'normal';
}

function fileActionAvailability(id) {
  switch (FILE_ACTIONS[id]?.[3]) {
    case 'single': return selectedIds.size === 1 ? '' : 'Select one file or folder';
    case 'selected': return selectedIds.size === 1 ? '' : 'Select one item for this sample action';
    case 'selection': return selectedIds.size ? '' : 'Select files or folders';
    case 'clipboard': return clipboard?.name ? '' : 'Copy or cut an item first';
    case 'undo': return deleted.length ? '' : 'No recycled sample items to restore';
    default: return '';
  }
}

function actionBarButton(id, preview = false) {
  const [label, glyph, action] = FILE_ACTIONS[id];
  const submenu = action.startsWith('shell-menu:');
  return `<button type="button" class="file-action" aria-label="${label}" title="${label}" ${preview ? 'disabled' : `data-file-action="${id}"${submenu ? ' aria-haspopup="menu" aria-expanded="false"' : ''}`}>
    ${icon(glyph)}<span class="file-action-label">${label}</span>${submenu ? '<span class="file-action-caret" aria-hidden="true">⌄</span>' : ''}
  </button>`;
}

function fileActionBar() {
  const config = actionBarPreferences();
  if (!fileActionsVisibleHere() || !config.visible || !config.pins.length) return '';
  return `<div class="file-action-bar" data-action-labels="${config.labels}">
    <div role="toolbar" aria-label="File actions" focusgroup="toolbar wrap" class="file-action-track">
      ${config.pins.map(id => actionBarButton(id)).join('')}
      <button type="button" class="file-action file-action-overflow" data-file-action-overflow aria-label="More file actions" aria-haspopup="menu" aria-expanded="false" title="More file actions" hidden>${icon('more')}</button>
    </div>
  </div>`;
}

function syncFileActionAvailability() {
  $$('[data-file-action]').forEach(button => {
    const id = button.dataset.fileAction;
    const [label,,action] = FILE_ACTIONS[id];
    const binding = RIVET_COMMANDS.find(command => command[3] === action);
    const hint = binding ? bindingFor(binding[0]) : '';
    const unavailable = fileActionAvailability(id);
    button.setAttribute('aria-disabled', String(Boolean(unavailable)));
    button.title = [label, hint, unavailable].filter(Boolean).join(' · ');
  });
}

function toolbarFocusItems(toolbar) {
  return $$('button:not([hidden])', toolbar);
}

function setToolbarTabStop(toolbar, preferred) {
  if (supportsToolbarFocusGroup) return;
  const buttons = toolbarFocusItems(toolbar);
  const active = buttons.includes(preferred) ? preferred : buttons[0];
  $$('button', toolbar).forEach(button => { button.tabIndex = button === active ? 0 : -1; });
}

function fitFileActionBar(toolbar) {
  const overflow = $('[data-file-action-overflow]', toolbar);
  const buttons = $$('[data-file-action]', toolbar);
  const focused = document.activeElement;
  const available = toolbar.clientWidth;
  const gap = parseFloat(getComputedStyle(toolbar).columnGap) || 0;
  // Hidden controls leave the layout and tab order. Reveal briefly to measure the chosen label style.
  buttons.forEach(button => { button.hidden = false; });
  overflow.hidden = false;
  const widths = buttons.map(button => button.getBoundingClientRect().width);
  const total = widths.reduce((sum, width) => sum + width, 0) + gap * Math.max(0, buttons.length - 1);
  overflow.hidden = total <= available;
  if (!overflow.hidden) {
    let remaining = available - overflow.getBoundingClientRect().width;
    buttons.forEach((button, i) => {
      remaining -= widths[i] + gap;
      button.hidden = remaining < -0.5;
    });
  }
  const lostFocus = toolbar.contains(focused) && focused.hidden;
  const replacement = overflow.hidden ? buttons.at(-1) : overflow;
  setToolbarTabStop(toolbar, lostFocus ? replacement : focused);
  if (overflow.hidden && menuInvoker === overflow) {
    closeMenu();
    replacement?.focus({preventScroll:true});
  }
  if (lostFocus) replacement?.focus({preventScroll:true});
}

function bindFileActionBar() {
  actionBarObserver?.disconnect();
  const toolbar = $('.file-action-track');
  if (!toolbar) return;
  syncFileActionAvailability();
  fitFileActionBar(toolbar);
  actionBarObserver = new ResizeObserver(() => fitFileActionBar(toolbar));
  actionBarObserver.observe(toolbar);
  document.fonts?.ready.then(() => { if (toolbar.isConnected) fitFileActionBar(toolbar); });
  if (supportsToolbarFocusGroup) return;
  toolbar.addEventListener('focusin', event => setToolbarTabStop(toolbar, event.target));
  toolbar.addEventListener('keydown', event => {
    const buttons = toolbarFocusItems(toolbar);
    const origin = buttons.indexOf(event.target);
    if (origin < 0) return;
    const forward = getComputedStyle(toolbar).direction === 'rtl' ? -1 : 1;
    const destinations = {ArrowRight: origin + forward, ArrowLeft: origin - forward, Home: 0, End: buttons.length - 1};
    if (!Object.hasOwn(destinations, event.key)) return;
    event.preventDefault();
    buttons[(destinations[event.key] + buttons.length) % buttons.length]?.focus();
  });
}

function fileActionMenuItems(ids) {
  return ids.map(id => {
    const [label, glyph] = FILE_ACTIONS[id];
    return [label, `run-file-action:${id}`, glyph];
  });
}

function runFileAction(id, button) {
  if (!Object.hasOwn(FILE_ACTIONS, id) || !fileActionsVisibleHere()) return;
  const reason = fileActionAvailability(id);
  if (reason) { toast(reason, 'info'); return; }
  const action = FILE_ACTIONS[id][2];
  if (action.startsWith('shell-menu:')) {
    shellMenu(action.slice('shell-menu:'.length), button);
    return;
  }
  closeMenu(true);
  if (!handleRivetAction(action, button)) handleAction(action, button);
  syncFileActionAvailability();
}

function actionEditorParts() {
  const draft = actionBarDraft;
  const pinned = draft.pins.map((id, index) => {
    const [label, glyph] = FILE_ACTIONS[id];
    return `<li data-pinned-action="${id}">
      <span class="action-grip" draggable="true" data-drag-action="${id}" title="Drag to reorder" aria-hidden="true">⠿</span>
      ${icon(glyph)}<span class="action-caption">${label}</span>
      <button class="icon-button" type="button" data-action-editor="up:${id}" aria-label="Move ${label} earlier" ${index === 0 ? 'disabled' : ''}>${icon('up')}</button>
      <button class="icon-button" type="button" data-action-editor="down:${id}" aria-label="Move ${label} later" ${index === draft.pins.length - 1 ? 'disabled' : ''}>${icon('down')}</button>
      <button class="icon-button" type="button" data-action-editor="remove:${id}" aria-label="Unpin ${label}">${icon('close')}</button>
    </li>`;
  }).join('');
  const available = Object.keys(FILE_ACTIONS).filter(id => !draft.pins.includes(id));
  return `<div class="action-editor-preview" data-action-labels="${draft.labels}" aria-label="Toolbar preview">
    ${draft.visible && draft.pins.length ? draft.pins.map(id => actionBarButton(id, true)).join('') : '<span class="muted">The top action bar is hidden.</span>'}
  </div>
  <div class="action-editor-columns">
    <section><h3>Pinned <small>${draft.pins.length}</small></h3>
      <ol class="action-editor-list" aria-label="Pinned actions">${pinned || '<li class="muted">Pin an action to start.</li>'}</ol>
    </section>
    <section><h3>Available in More</h3>
      <ul class="action-editor-list" aria-label="Available actions">${available.map(id => {
        const [label, glyph] = FILE_ACTIONS[id];
        return `<li>${icon(glyph)}<span class="action-caption">${label}</span><button class="icon-button" type="button" data-action-editor="add:${id}" aria-label="Pin ${label}">${icon('plus')}</button></li>`;
      }).join('') || '<li class="muted">Every action is pinned.</li>'}</ul>
    </section>
  </div>`;
}

function toolbarEditorBody() {
  const config = actionBarPreferences();
  actionBarDraft = { ...config, pins: [...config.pins] };
  actionBarKey = currentWorkspace;
  return `<div class="action-editor">
    <div class="row wrap action-presets"><span class="muted">Presets</span>${Object.keys(ACTION_PRESETS).map(name => `<button type="button" class="chip" data-action-editor="preset:${name}">${name}</button>`).join('')}</div>
    <div class="action-editor-settings">
      <label class="field"><span>Labels</span><select id="action-label-style"><option value="smart">Automatic</option><option value="text">Icon and text</option><option value="icons">Icons only</option></select></label>
      <label class="field"><span>Apply to</span><select id="action-bar-scope"><option value="workspace">${esc(actionBarKey)}</option><option value="default">Default for all workspaces</option></select></label>
      <label class="switch"><span>Show top actions</span><input type="checkbox" id="action-bar-visible" switch ${config.visible ? 'checked' : ''}></label>
    </div>
    <div id="action-editor-parts">${actionEditorParts()}</div>
    <div class="row wrap action-editor-footer">
      <button class="btn small" type="button" data-action-editor="inherit">Use workspace default</button>
      <button class="btn small" type="button" data-action-editor="export">Export</button>
      <label class="field"><span>Import profile</span><input type="file" id="action-bar-import" accept=".json,application/json"></label>
    </div>
    <p class="muted"><small>Unpinning keeps actions in More. Changing the default leaves existing workspace overrides in place.</small></p>
    <p id="action-editor-feedback" role="status" class="muted"></p>
  </div>`;
}

function updateActionEditor(focusTarget, message) {
  $('#action-editor-parts').innerHTML = actionEditorParts();
  modalDirty = true;
  $('#action-editor-feedback').textContent = message || '';
  if (focusTarget) {
    const next = $(`[data-action-editor="${focusTarget}"]`);
    const fallback = $(`[data-action-editor="remove:${focusTarget.split(':')[1]}"]`);
    const target = next && !next.disabled ? next : fallback;
    target?.focus({preventScroll:true});
    target?.scrollIntoView({block:'nearest',inline:'nearest'});
  }
}

function movePinnedAction(id, index, focusTarget) {
  const pins = actionBarDraft.pins;
  const oldIndex = pins.indexOf(id);
  if (oldIndex < 0 || index < 0 || index >= pins.length || oldIndex === index) return;
  pins.splice(oldIndex, 1);
  pins.splice(index, 0, id);
  updateActionEditor(focusTarget, `${FILE_ACTIONS[id][0]} moved to position ${index + 1}.`);
}

function bindActionEditor() {
  const form = $('#modal-form');
  let inheritDefault = false;
  $('#action-label-style').value = actionBarDraft.labels;
  function draftChanged() { inheritDefault = false; }
  $('#action-label-style').addEventListener('change', event => {
    draftChanged(); actionBarDraft.labels = event.target.value; updateActionEditor();
  });
  $('#action-bar-visible').addEventListener('change', event => {
    draftChanged(); actionBarDraft.visible = event.target.checked; updateActionEditor();
  });
  $('#action-bar-scope').addEventListener('change', draftChanged);
  form.addEventListener('click', event => {
    const button = event.target.closest('[data-action-editor]');
    if (!button || button.disabled) return;
    const [operation, id] = button.dataset.actionEditor.split(':');
    const pins = actionBarDraft.pins;
    if (operation === 'export') {
      downloadDesignJSON('rivet-file-actions.json', {version:1, ...actionBarDraft});
      return;
    }
    draftChanged();
    if (operation === 'preset') {
      actionBarDraft.pins = [...ACTION_PRESETS[id]];
      actionBarDraft.visible = true;
      $('#action-bar-visible').checked = true;
      updateActionEditor(null, `${id} preset loaded.`);
    } else if (operation === 'inherit') {
      const fallback = prefs.fileActionBars?.default;
      const config = validateActionBar(fallback) ? fallback : actionBarDefaults();
      actionBarDraft = {...config, pins:[...config.pins]};
      $('#action-label-style').value = config.labels;
      $('#action-bar-visible').checked = config.visible;
      $('#action-bar-scope').value = 'workspace';
      inheritDefault = true;
      updateActionEditor(null, 'This workspace will follow the default when saved.');
    } else if (operation === 'add') {
      pins.push(id);
      updateActionEditor(`remove:${id}`, `${FILE_ACTIONS[id][0]} pinned.`);
    } else if (operation === 'remove') {
      pins.splice(pins.indexOf(id), 1);
      updateActionEditor(`add:${id}`, `${FILE_ACTIONS[id][0]} moved to More.`);
    } else if (operation === 'up' || operation === 'down') {
      movePinnedAction(id, pins.indexOf(id) + (operation === 'up' ? -1 : 1), button.dataset.actionEditor);
    }
  });
  form.addEventListener('dragstart', event => {
    draggedAction = event.target.closest('[data-drag-action]')?.dataset.dragAction;
    if (draggedAction) event.dataTransfer.setData('text/plain', draggedAction);
  });
  form.addEventListener('dragover', event => {
    if (draggedAction && event.target.closest('[data-pinned-action]')) event.preventDefault();
  });
  form.addEventListener('drop', event => {
    const target = event.target.closest('[data-pinned-action]')?.dataset.pinnedAction;
    if (!target || !draggedAction) return;
    event.preventDefault();
    draftChanged();
    movePinnedAction(draggedAction, actionBarDraft.pins.indexOf(target), `remove:${draggedAction}`);
    draggedAction = null;
  });
  form.addEventListener('dragend', () => { draggedAction = null; });
  $('#action-bar-import').addEventListener('change', async event => {
    const file = event.target.files[0];
    if (!file) return;
    try {
      if (file.size > 100_000) throw new Error();
      const config = JSON.parse(await file.text());
      if (!form.isConnected) return;
      if (config.version !== 1 || !validateActionBar(config)) throw new Error();
      draftChanged();
      actionBarDraft = {pins: config.pins, labels: config.labels, visible: config.visible};
      $('#action-label-style').value = config.labels;
      $('#action-bar-visible').checked = config.visible;
      updateActionEditor(null, 'Profile loaded. Review it and save to apply.');
    } catch {
      if (form.isConnected) $('#action-editor-feedback').textContent = 'Choose a valid Rivet file actions profile.';
    }
  });
  form.saveToolbarProfile = () => {
    prefs.fileActionBars ??= {workspaces:{}};
    prefs.fileActionBars.workspaces ??= {};
    if ($('#action-bar-scope').value === 'default') prefs.fileActionBars.default = actionBarDraft;
    else if (inheritDefault) delete prefs.fileActionBars.workspaces[actionBarKey];
    else Object.defineProperty(prefs.fileActionBars.workspaces, actionBarKey, {value:actionBarDraft, enumerable:true, configurable:true, writable:true});
    savePrefs();
  };
}

function initFileActions() {
  modalDefinitions['customize-toolbar'] = ['Customize file actions', 'Choose what stays in reach on the top bar.', 'settings', 'Save toolbar'];
  const previousRender = render;
  render = function () { previousRender(); bindFileActionBar(); };
  const previousBody = modalBody;
  modalBody = name => name === 'customize-toolbar' ? toolbarEditorBody() : previousBody(name);
  const previousBind = bindModal;
  bindModal = function () { previousBind(); if (currentModal === 'customize-toolbar') bindActionEditor(); };
  const previousSubmit = submitModal;
  submitModal = function (data) {
    if (currentModal !== 'customize-toolbar') return previousSubmit(data);
    $('#modal-form').saveToolbarProfile();
    closeModal(true);
    render();
    $('.shell-more')?.focus({preventScroll:true});
    toast('File actions saved.');
  };
  const previousSettings = settingsContent;
  settingsContent = function () {
    const body = previousSettings();
    return settingSection === 'Customization' ? body + settingRow('Top file actions', 'Choose which commands to pin and how to display them.', btn('Customize toolbar', 'modal:customize-toolbar', 'settings', 'small')) : body;
  };
  document.addEventListener('click', event => {
    const button = event.target.closest('[data-file-action],[data-file-action-overflow]');
    if (!button) return;
    if (button.hasAttribute('data-file-action-overflow')) shellMenu('overflow', button);
    else runFileAction(button.dataset.fileAction, button);
  });
}
