/* In-memory file operations shared by the design's panes and demo windows. */
const FILE_DRAG_TYPE = 'application/x-rivet-items';
const sampleLocations = ['Design projects', 'Development', 'Photography', 'Documents', 'Studio backup', 'Downloads', 'C:\\', 'D:\\'];
const transferDialogs = ['transfer-destination','transfer-conflict','transfer-error'];
const writeIssues = {
  locked: ['File in use', 'Close the app using this file, then retry. Retrying releases the sample lock.'],
  permission: ['Access denied', 'The sample destination rejected the write. Choose Skip or Cancel, or retry the permission check.'],
  offline: ['Location unavailable', 'Reconnect the destination before retrying. Retrying reconnects the sample device.'],
  space: ['Not enough space', 'Free space in the destination, then retry. The sample capacity remains unchanged.']
};
let transferJob = null;
let transferChannel;
let transferDrag = null;
let dragCue = null;

function writableFixture(path) {
  return Boolean(path && !['All files','E:\\'].includes(path));
}

function moveClipboard(effect) {
  const chosen = selectionFiles();
  if (!chosen.length || route === 'recycle') return;
  clipboard = {ids: chosen.map(file => file.id), effect, name: chosen[0].name};
  broadcastTransfer({clipboard});
  updateClipboardView();
  toast(`${chosen.length} ${chosen.length === 1 ? 'item' : 'items'} ${effect === 'move' ? 'ready to move' : 'copied'}.`);
}

function updateClipboardView() {
  syncFileActionAvailability();
  const ghosts = new Set(clipboard?.effect === 'move' ? clipboard.ids : []);
  $$('.workspace [data-file],.workspace .file-card[data-preview]').forEach(row => {
    row.classList.toggle('clipboard-cut', ghosts.has(Number(row.dataset.file || row.dataset.preview)));
  });
}

function pasteFixture(path = explorerPath()) {
  if (!clipboard?.ids?.length) { toast('Copy or cut an item first.'); return; }
  beginFixtureTransfer(clipboard.ids, path, clipboard.effect, true);
}

function beginFixtureTransfer(ids, path, effect, usesClipboard = false) {
  if (!ids.length || transferJob) return;
  transferJob = {remaining:[...new Set(ids)], path, effect, usesClipboard, completed:0, skipped:0, moved:[], duplicateRules:null, copyOfClipboard:clipboard};
  transferJob.failure = prefs.fixtureFailure;
  transferJob.failureAfter = ids.length > 1 ? 1 : 0;
  if (transferJob.failure && transferJob.failure !== 'none') {
    prefs.fixtureFailure = 'none';
    savePrefs();
  }
  if (!writableFixture(path) || effect === 'ask') {
    openModal('transfer-destination');
    return;
  }
  nextFixtureItem();
}

function fixtureName(path, name) {
  return files.find(file => file.location === path && file.name.toLowerCase() === name.toLowerCase());
}

function availableFixtureName(path, name) {
  const dot = name.lastIndexOf('.');
  const stem = dot > 0 ? name.slice(0, dot) : name;
  const extension = dot > 0 ? name.slice(dot) : '';
  let number = 2;
  while (fixtureName(path, `${stem} (${number})${extension}`)) number++;
  return `${stem} (${number})${extension}`;
}

function newFixtureId() {
  const [high, low] = crypto.getRandomValues(new Uint32Array(2));
  return (high % 524288 + 524288) * 4294967296 + low;
}

function nextFixtureItem(decision) {
  const job = transferJob;
  if (!job) return;
  while (job.remaining.length) {
    const file = files.find(item => item.id === job.remaining[0]);
    job.current = file;
    if (!file) { job.issue = 'The source is no longer available.'; openModal('transfer-error'); return; }
    if (job.effect === 'move' && file.location === job.path) {
      job.skipped++;
      job.remaining.shift();
      continue;
    }
    if (job.effect === 'move' && file.ext === 'DIR' && (file.target || file.name) === job.path) {
      job.issue = 'A folder cannot be moved into itself.';
      openModal('transfer-error');
      return;
    }
    const issue = job.completed >= job.failureAfter && writeIssues[job.failure];
    if (issue) { job.issue = issue[1]; openModal('transfer-error'); return; }
    const name = job.effect === 'link' ? file.name + ' - Shortcut.lnk' : file.name;
    const match = fixtureName(job.path, name);
    if (match) {
      job.conflict = match;
      const type = fixtureConflictType(file,match);
      decision ||= job.duplicateRules?.type === type && match.id !== file.id ? job.duplicateRules.decision : null;
      if (!decision) { openModal('transfer-conflict'); return; }
    }
    if (match && decision?.choice === 'skip') {
      job.skipped++;
    } else {
      const choice = match ? decision?.choice : null;
      const result = {
        ...file, location:job.path, id:job.effect === 'move' ? file.id : newFixtureId(),
        name:choice === 'rename' ? decision.name : choice === 'both' ? availableFixtureName(job.path, name) : name
      };
      if (job.effect === 'link') Object.assign(result, {ext:'LNK', cls:'code', size:'1 KB', target:file.name});
      const removed = choice === 'replace' && match.id !== file.id ? [match.id] : [];
      applyFixtureChanges([result], removed);
      broadcastTransfer({upsert:[result], remove:removed});
      job.completed++;
      if (job.effect === 'move') job.moved.push(file.id);
    }
    job.remaining.shift();
    decision = null;
  }
  finishFixtureTransfer();
}

function fixtureConflictType(incoming, existing) {
  const incomingType = incoming.ext === 'DIR' ? 'folder' : 'file';
  const existingType = existing.ext === 'DIR' ? 'folder' : 'file';
  return incomingType + '/' + existingType;
}

function applyFixtureChanges(updated, removed = []) {
  const removedIds = new Set(removed);
  files = files.filter(file => !removedIds.has(file.id));
  updated.forEach(file => {
    const index = files.findIndex(item => item.id === file.id);
    if (index < 0) files.unshift(file);
    else files[index] = file;
  });
  queueExplorerRefresh();
}

function finishFixtureTransfer(cancelled = false) {
  const job = transferJob;
  if (!job) return;
  if (job.usesClipboard && job.moved.length && clipboard === job.copyOfClipboard) {
    const ids = clipboard.ids.filter(id => !job.moved.includes(id));
    clipboard = ids.length ? {...clipboard, ids} : null;
    broadcastTransfer({clipboard});
  }
  transferJob = null;
  updateClipboardView();
  toast(`${job.completed} completed · ${job.skipped} skipped${cancelled ? ' · remaining items cancelled' : ''}`, cancelled ? 'info' : 'success');
}

function attachFixtureTransferDialogs() {
  Object.assign(modalDefinitions, {
    'transfer-destination':['Choose a destination','Pick the folder and operation for these sample items.','folder','Continue'],
    'transfer-conflict':['A file with this name already exists','Review the incoming and existing items.','copy','Continue'],
    'transfer-error':['The operation couldn’t finish','Completed items stay in place.','warning','Continue'],
    'file-interactions':['File interactions','Try selection, transfers, and background updates on the sample workspace.','file','Done']
  });
  const previousBody = modalBody;
  modalBody = function (name) {
    const options = (values, selected) => values.map(value => `<option${value===selected?' selected':''}>${esc(value)}</option>`).join('');
    if (name === 'file-interactions') return `<div class="stack interaction-demo">
      <label for="drag-policy">Default file drop</label><select id="drag-policy" data-select-pref="dragPolicy">${options(['Windows default','Always copy','Always move','Ask'],prefs.dragPolicy||'Windows default')}</select>
      <p class="muted">Ctrl copies, Shift moves, and Alt or Ctrl+Shift creates a shortcut.</p>
      <p class="muted">Ctrl-click toggles items. Shift selects a range. Ctrl+Shift adds a range to your selection.</p>
      <div class="row wrap">${btn('Add incoming sample file','fixture-incoming','refresh')}${btn('Open sample window','fixture-window','external')}</div>
      <label for="fixture-error">Next transfer failure</label><select id="fixture-error" data-select-pref="fixtureFailure">${options(['none',...Object.keys(writeIssues)],prefs.fixtureFailure||'none')}</select></div>`;
    if (!transferDialogs.includes(name)) return previousBody(name);
    const sample = initialFiles[0];
    const job = transferJob || {
      path:'Studio backup', effect:'copy', completed:1, skipped:0, remaining:[sample.id],
      current:sample, conflict:{...sample,id:-1,modified:'Yesterday'},
      failure:'locked', issue:writeIssues.locked[1]
    };
    const progress = `<p class="muted transfer-count">${job.completed} completed · ${job.skipped} skipped · ${job.remaining.length} remaining</p>`;
    if (name === 'transfer-destination') return `<div class="stack"><label class="field">Destination<select name="target">${options([...new Set([...(writableFixture(job.path)?[job.path]:[]),...sampleLocations])],job.path)}</select></label><label class="field">Action<select name="effect">${options(['copy','move','link'],job.effect === 'ask' ? 'copy' : job.effect)}</select></label></div>`;
    if (name === 'transfer-error') return `<div class="stack"><h3>${esc(writeIssues[job.failure]?.[0] || 'Item unavailable')}</h3><p>${esc(job.current?.name || 'Missing source item')} → ${esc(job.path)}</p><p class="muted">${esc(job.issue)}</p>${progress}<label class="field">Recovery<select name="decision">${options(['Retry','Skip','Cancel'],'Retry')}</select></label></div>`;
    const replacement = job.current.id !== job.conflict.id && fixtureConflictType(job.current,job.conflict) === 'file/file';
    return `<div class="stack"><div class="path-box">${esc(job.path)}</div><div class="conflict-files"><div><small class="muted">Incoming</small><strong>${esc(job.current.name)}</strong><small>${esc(job.current.size)} · ${esc(job.current.modified)}</small></div><div><small class="muted">Existing</small><strong>${esc(job.conflict.name)}</strong><small>${esc(job.conflict.size)} · ${esc(job.conflict.modified)}</small></div></div>
      <label class="field">Resolution<select name="decision">${options(['Keep Both',...(replacement?['Replace']:[]),'Skip','Rename'],'Keep Both')}</select></label>
      <label class="field" id="conflict-name-field" hidden>New name<input name="newName" maxlength="255" value="${esc(availableFixtureName(job.path,job.current.name))}"></label>
      <label class="row"><input type="checkbox" name="applyAll"> Apply to matching conflicts</label>${progress}</div>`;
  };
  const previousSubmit = submitModal;
  submitModal = async function (data) {
    const name = currentModal;
    const job = transferJob;
    if (!job || !transferDialogs.includes(name)) {
      if (name === 'file-interactions' || transferDialogs.includes(name)) return closeModal(true);
      if (!['new-folder','new-file','rename','batch-rename','delete','permanent-delete'].includes(name)) return previousSubmit(data);
      const before = new Map(files.map(file => [file.id,fileVersion(file)]));
      await previousSubmit(data);
      const present = new Set(files.map(file => file.id));
      const upsert = files.filter(file => before.get(file.id) !== fileVersion(file));
      const remove = [...before.keys()].filter(id => !present.has(id));
      if (upsert.length || remove.length) broadcastTransfer({upsert,remove});
      return;
    }
    if (name === 'transfer-destination') {
      job.path = data.get('target');
      job.effect = data.get('effect');
      await closeModal(true);
      nextFixtureItem();
      return;
    }
    const choice = data.get('decision');
    if (name === 'transfer-error') {
      await closeModal(true);
      if (choice === 'Cancel') return finishFixtureTransfer(true);
      if (choice === 'Skip') { job.skipped++; job.remaining.shift(); job.failure = null; }
      if (choice === 'Retry' && ['locked','offline'].includes(job.failure)) job.failure = null;
      nextFixtureItem();
      return;
    }
    const decision = {choice:{'Keep Both':'both',Replace:'replace',Skip:'skip',Rename:'rename'}[choice]};
    if (choice === 'Rename') {
      const input = $('#conflict-name-field input');
      decision.name = input.value.trim();
      if (!decision.name || /[<>:"/\\|?*\u0000-\u001f]|[. ]$|^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:\.|$)/i.test(decision.name) || fixtureName(job.path, decision.name)) {
        input.setCustomValidity('Choose a valid name that is available in the destination.');
        input.reportValidity();
        return;
      }
    }
    if (data.get('applyAll') && choice !== 'Rename') {
      job.duplicateRules = {type:fixtureConflictType(job.current,job.conflict), decision};
    }
    await closeModal(true);
    nextFixtureItem(decision);
  };
  document.addEventListener('change', event => {
    if (currentModal !== 'transfer-conflict' || event.target.name !== 'decision') return;
    $('#conflict-name-field').hidden = event.target.value !== 'Rename';
    const apply = $('#modal [name="applyAll"]');
    apply.disabled = event.target.value === 'Rename';
  });
  document.addEventListener('input', event => {
    if (event.target.name === 'newName') event.target.setCustomValidity('');
  });
  const previousClose = closeModal;
  closeModal = async function (force) {
    const userClosedJob = transferJob && transferDialogs.includes(currentModal) && !force;
    if (userClosedJob) modalDirty = false;
    await previousClose(force);
    if (userClosedJob && !$('#modal').open) finishFixtureTransfer(true);
  };
}

function openFixtureWindow() {
  const url = new URL(location.href);
  url.searchParams.set('workspace-window', String(newFixtureId()));
  url.hash = 'home';
  const child = window.open(url, '_blank');
  if (!child) toast('Allow pop-ups to open a sample Rivet window.', 'info');
}

function broadcastTransfer(message) {
  transferChannel?.postMessage(message);
}

function bindFixtureWindowSync() {
  if (!('BroadcastChannel' in window)) return;
  transferChannel = new BroadcastChannel('rivet-design-files');
  transferChannel.onmessage = ({data}) => {
    if (!data || typeof data !== 'object') return;
    if (data.join) {
      broadcastTransfer({to:data.join, upsert:files, remove:initialFiles.filter(file => !files.some(current => current.id===file.id)).map(file=>file.id), clipboard});
      return;
    }
    if (data.to && data.to !== new URL(location.href).searchParams.get('workspace-window')) return;
    if (data.upsert || data.remove) applyFixtureChanges(data.upsert || [], data.remove);
    if (Object.hasOwn(data, 'clipboard')) { clipboard = data.clipboard; updateClipboardView(); }
  };
  const id = new URL(location.href).searchParams.get('workspace-window');
  if (id) broadcastTransfer({join:id});
}

function fixtureDropTarget(element) {
  const downloads = element.closest('.sidebar [data-route="downloads"]');
  if (downloads) return {node:downloads, path:'Downloads'};
  const folder = element.closest('.folder-card,.nav-item[data-action^="folder:"],.block-places [data-action^="folder:"]');
  if (folder) return {node:folder, path:folder.dataset.action.slice(7)};
  const drive = element.closest('[data-drive]');
  if (drive) return {node:drive, path:drive.dataset.drive};
  const tab = element.closest('[data-tab]');
  if (tab) {
    const target = tabs[Number(tab.dataset.tab)];
    return {node:tab, path:target?.route === 'files' ? target.folder || target.name : null};
  }
  const row = element.closest('[data-file],[data-preview]');
  const item = row && files.find(file => file.id === Number(row.dataset.file || row.dataset.preview));
  if (item?.ext === 'DIR') return {node:row, path:item.target || item.name};
  const pane = element.closest('.pane,.layout-file-surface,.single-file-pane,#main');
  if (!pane || !explorerFileRoute() || route === 'recycle') return null;
  return {node:pane, path:explorerPath(explorerTargetPane(pane))};
}

function fixtureDropEffect(event, path, sources) {
  if (path === 'E:\\') return 'none';
  if (event.altKey || (event.ctrlKey && event.shiftKey)) return 'link';
  if (event.ctrlKey || event.metaKey) return 'copy';
  if (event.shiftKey) return 'move';
  if (prefs.dragPolicy === 'Always copy') return 'copy';
  if (prefs.dragPolicy === 'Always move') return 'move';
  if (prefs.dragPolicy === 'Ask' || !writableFixture(path)) return 'ask';
  const volume = location => /^[a-z]:/i.exec(location)?.[0].toUpperCase() || 'C:';
  return sources.length && sources.every(source => volume(source.location) === volume(path)) ? 'move' : 'copy';
}

function hideDragCue() {
  $('.fixture-drop-target')?.classList.remove('fixture-drop-target');
  dragCue?.remove();
  dragCue = null;
}

function bindFixtureFileDrag() {
  document.addEventListener('dragstart', event => {
    const button = event.target.closest('.workspace [data-explorer-list] [data-preview]');
    if (route === 'recycle' || !button) return;
    const id = Number(button.dataset.preview);
    activateExplorerPane(explorerTargetPane(button));
    if (!selectedIds.has(id)) selectExplorerItem(id);
    transferDrag = selectionFiles();
    event.dataTransfer.setData(FILE_DRAG_TYPE, JSON.stringify(transferDrag.map(file => file.id)));
    event.dataTransfer.effectAllowed = 'all';
    explorerDragActive = true;
  });
  document.addEventListener('dragover', event => {
    if (!event.dataTransfer.types.includes(FILE_DRAG_TYPE)) return;
    const target = fixtureDropTarget(event.target);
    if (!target) { hideDragCue(); return; }
    event.preventDefault();
    const effect = fixtureDropEffect(event, target.path, transferDrag || []);
    event.dataTransfer.dropEffect = effect === 'ask' ? 'copy' : effect;
    if (!$('.fixture-drop-target')?.isSameNode(target.node)) {
      hideDragCue();
      target.node.classList.add('fixture-drop-target');
    }
    if (!dragCue) {
      dragCue = document.createElement('div');
      dragCue.className = 'fixture-drag-cue';
      dragCue.setAttribute('role','status');
      document.body.append(dragCue);
    }
    const label = {copy:'Copy',move:'Move',link:'Create shortcut',ask:'Choose destination or action',none:'Unavailable'}[effect];
    const text = target.path ? `${label} → ${target.path}` : label;
    if (dragCue.textContent !== text) dragCue.textContent = text;
    const scroll = event.target.closest('.pane-files,.block-content,#main');
    if (scroll) {
      const rect = scroll.getBoundingClientRect();
      if (event.clientY < rect.top + 26) scroll.scrollTop -= 12;
      if (event.clientY > rect.bottom - 26) scroll.scrollTop += 12;
    }
  }, true);
  document.addEventListener('drop', event => {
    if (!event.dataTransfer.types.includes(FILE_DRAG_TYPE)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    const target = fixtureDropTarget(event.target);
    const data = event.dataTransfer.getData(FILE_DRAG_TYPE);
    let ids;
    try { ids = JSON.parse(data); } catch { ids = []; }
    if (!Array.isArray(ids) || !ids.every(Number.isSafeInteger)) ids = [];
    const effect = target ? fixtureDropEffect(event, target.path, files.filter(file => ids.includes(file.id))) : 'none';
    endFixtureDrag();
    if (effect !== 'none') beginFixtureTransfer(ids, target.path, effect);
  }, true);
  document.addEventListener('dragend', endFixtureDrag);
  document.addEventListener('dragleave', event => { if (!event.relatedTarget) hideDragCue(); });
}

function endFixtureDrag() {
  transferDrag = null;
  explorerDragActive = false;
  hideDragCue();
  if (explorerRefreshPending) requestAnimationFrame(refreshExplorerViews);
}

function addIncomingFixture() {
  const path = writableFixture(explorerPath()) ? explorerPath() : 'Design projects';
  const name = fixtureName(path, 'Incoming proof.pdf') ? availableFixtureName(path, 'Incoming proof.pdf') : 'Incoming proof.pdf';
  const file = {id:newFixtureId(),name,ext:'PDF',cls:'pdf',location:path,size:'96 KB',modified:'Just now',tag:''};
  applyFixtureChanges([file]);
  broadcastTransfer({upsert:[file]});
  toast(`Sample file arrived in ${path}.`);
}

function initFixtureTransfers() {
  attachFixtureTransferDialogs();
  bindFixtureWindowSync();
  bindFixtureFileDrag();
}
