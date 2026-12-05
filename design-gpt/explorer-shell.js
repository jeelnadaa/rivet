/* Rivet Explorer shell, final pass.
   Navigation tree, editable address bar, status bar with operation center,
   Explorer view modes with sort/group, inline rename, search grammar and motion.
   Everything here works on the sample fixtures only. Nothing touches real files. */

const SAMPLE_PROFILE = 'C:\\Users\\Studio';
const KNOWN_FOLDERS = {
  'Design projects': SAMPLE_PROFILE + '\\Design projects',
  'Development': SAMPLE_PROFILE + '\\Development',
  'Photography': SAMPLE_PROFILE + '\\Pictures\\Photography',
  'Documents': SAMPLE_PROFILE + '\\Documents',
  'Downloads': SAMPLE_PROFILE + '\\Downloads',
  'Desktop': SAMPLE_PROFILE + '\\Desktop',
  'Studio backup': 'D:\\Studio backup'
};
const QUICK_ACCESS_DEFAULT = ['Design projects','Development','Photography','Documents','Downloads'];
const QUICK_SWATCHES = {'Design projects':'var(--purple)','Development':'var(--blue)','Photography':'#a9c98a','Documents':'var(--orange)','Downloads':'var(--accent)'};
function quickAccess() { return (Array.isArray(prefs.quickAccess) ? prefs.quickAccess : QUICK_ACCESS_DEFAULT).map(name => [name, QUICK_SWATCHES[name] || 'var(--faint)']); }
const SAMPLE_DRIVES = [['C:\\','Local Disk (C:)',68],['D:\\','Studio backup (D:)',38],['E:\\','Field drive (E:)',0]];
const VIEW_MODES = [
  ['xl','Extra large icons','grid','viewXL'],['large','Large icons','grid','viewLarge'],['grid','Medium icons','grid','viewMedium'],
  ['small','Small icons','grid','viewSmall'],['listing','List','list','viewList'],['list','Details','list','viewDetails'],
  ['tiles','Tiles','grid','viewTiles'],['content','Content','list','viewContent']
];
const ZOOM_ORDER = ['list','listing','small','grid','large','xl'];
const SORT_KEYS = [['name','Name'],['modified','Date modified'],['type','Type'],['size','Size']];
const GROUP_KEYS = [['none','None'],['type','Type'],['modified','Date modified'],['size','Size'],['location','Location']];
const SAMPLE_TODAY = new Date(2026, 11, 5, 18, 0);

let opsOpen = false;
let addressEditing = false;
let renameSession = null;
let lastRecycleAt = 0;
const editHistory = {undo: [], redo: []};

/* ---------- small helpers ---------- */
function motionAllowed() {
  return !prefs.reducedMotion && !matchMedia('(prefers-reduced-motion: reduce)').matches;
}
function fullPath(name) {
  if (!name) return '';
  if (KNOWN_FOLDERS[name]) return KNOWN_FOLDERS[name];
  // Subfolders resolve through their known folder: Design projects\Client work → C:\Users\Studio\Design projects\Client work.
  const root = Object.keys(KNOWN_FOLDERS).find(known => name.startsWith(known + '\\'));
  if (root) return KNOWN_FOLDERS[root] + name.slice(root.length);
  return name;
}
/* What Explorer shows as a location's name: the last path segment, or the drive's label for a root. */
function locationName(path) {
  const clean = String(path || '').replace(/\\+$/, '');
  if (/^[A-Za-z]:$/.test(clean)) return SAMPLE_DRIVES.find(([drive]) => drive.startsWith(clean.toUpperCase()))?.[1] || `Local Disk (${clean.toUpperCase()})`;
  return clean.split('\\').pop() || path;
}
function fileTypeName(f) {
  const names = {DIR:'File folder',FIG:'Figma design',PDF:'PDF document',JPG:'JPEG image',PNG:'PNG image',SVG:'SVG image',ZIP:'Compressed (zipped) folder','7Z':'7-Zip archive',MP4:'MP4 video',MD:'Markdown document',TXT:'Text document',TTF:'TrueType font',OTF:'OpenType font',MSI:'Windows Installer package',RS:'Rust source',TS:'TypeScript source'};
  return names[f.ext] || `${f.ext} file`;
}
function parseSize(text) {
  const m = /([\d.]+)\s*(B|KB|MB|GB|TB)/i.exec(String(text || ''));
  if (!m) return -1;
  return parseFloat(m[1]) * 1024 ** ['B','KB','MB','GB','TB'].indexOf(m[2].toUpperCase());
}
function formatBytes(bytes) {
  if (bytes <= 0) return '';
  const units = ['bytes','KB','MB','GB','TB'];
  let i = 0;
  while (bytes >= 1024 && i < units.length - 1) { bytes /= 1024; i++; }
  return `${i ? bytes.toFixed(bytes < 10 ? 1 : 0) : bytes} ${units[i]}`;
}
function parseModified(text) {
  const t = String(text || '');
  const time = /(\d{1,2}):(\d{2})/.exec(t);
  const at = (d, h = 12, m = 0) => new Date(d.getFullYear(), d.getMonth(), d.getDate(), h, m).getTime();
  if (/^Today/i.test(t)) return at(SAMPLE_TODAY, time ? +time[1] : 12, time ? +time[2] : 0);
  if (/^Yesterday/i.test(t)) return at(new Date(SAMPLE_TODAY.getTime() - 864e5), time ? +time[1] : 12, time ? +time[2] : 0);
  const parsed = Date.parse(/\d{4}/.test(t) ? t : `${t}, 2026`);
  return Number.isNaN(parsed) ? 0 : parsed;
}
function dateBucket(f) {
  const stamp = parseModified(f.modified);
  if (!stamp) return [9, 'Date unknown'];
  const day = d => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const today = day(SAMPLE_TODAY);
  const weekStart = today - ((SAMPLE_TODAY.getDay() + 6) % 7) * 864e5;
  if (stamp >= today) return [0, 'Today'];
  if (stamp >= today - 864e5) return [1, 'Yesterday'];
  if (stamp >= weekStart) return [2, 'Earlier this week'];
  if (stamp >= weekStart - 7 * 864e5) return [3, 'Last week'];
  if (new Date(stamp).getMonth() === SAMPLE_TODAY.getMonth()) return [4, 'Earlier this month'];
  return [5, 'A while ago'];
}
function sizeBucket(f) {
  const s = parseSize(f.size);
  if (f.ext === 'DIR' || s < 0) return [0, 'Folders and unknown size'];
  if (s < 16 * 1024) return [1, 'Tiny (0 – 16 KB)'];
  if (s < 1024 ** 2) return [2, 'Small (16 KB – 1 MB)'];
  if (s < 128 * 1024 ** 2) return [3, 'Medium (1 – 128 MB)'];
  if (s < 1024 ** 3) return [4, 'Large (128 MB – 1 GB)'];
  return [5, 'Huge (over 1 GB)'];
}
function groupKey() {
  const g = prefs.groupBy;
  return g && g !== 'none' && explorerFileRoute() && route !== 'home' ? g : '';
}
function groupOf(f, key = groupKey()) {
  if (key === 'type') return f.ext === 'DIR' ? [0, 'File folder'] : [1, fileTypeName(f)];
  if (key === 'modified') return dateBucket(f);
  if (key === 'size') return sizeBucket(f);
  if (key === 'location') return [0, f.location || 'Unknown'];
  return [0, ''];
}
function compareFiles(key, a, b) {
  if (key === 'size') return parseSize(a.size) - parseSize(b.size);
  if (key === 'modified') return parseModified(a.modified) - parseModified(b.modified);
  if (key === 'type') return explorerNameOrder.compare(fileTypeName(a), fileTypeName(b));
  if (key === 'location') return explorerNameOrder.compare(a.location || '', b.location || '');
  return explorerNameOrder.compare(a.name, b.name);
}
function viewLabel(mode = view) { return VIEW_MODES.find(v => v[0] === mode)?.[1] || 'Details'; }
function locationExists(path) {
  if (!path) return false;
  const lower = path.toLowerCase();
  if (Object.keys(KNOWN_FOLDERS).some(name => name.toLowerCase() === lower)) return true;
  if (SAMPLE_DRIVES.some(([drive]) => drive.toLowerCase() === lower)) return true;
  return files.some(f => (f.location || '').toLowerCase() === lower || (f.ext === 'DIR' && (f.target || '').toLowerCase() === lower));
}
function canonicalLocation(path) {
  const lower = path.toLowerCase();
  const named = Object.keys(KNOWN_FOLDERS).find(name => name.toLowerCase() === lower || KNOWN_FOLDERS[name].toLowerCase() === lower);
  if (named) return named;
  const drive = SAMPLE_DRIVES.find(([d]) => d.toLowerCase() === lower);
  if (drive) return drive[0];
  const known = files.find(f => (f.location || '').toLowerCase() === lower) || files.find(f => f.ext === 'DIR' && (f.target || '').toLowerCase() === lower);
  if (!known) return null;
  return (known.location || '').toLowerCase() === lower ? known.location : known.target;
}
function childFolders(path) {
  if (path === '#home') return quickAccess().map(([name]) => ({label:name, path:name}));
  if (path === '#devices') return SAMPLE_DRIVES.map(([drive,label]) => ({label, path:drive}));
  return files.filter(f => f.ext === 'DIR' && f.location === path).map(f => ({label:f.name, path:f.target || f.name}));
}

/* ---------- navigation tree ---------- */
function navSectionState(id) {
  prefs.navSections ??= {quick:true, pc:true, tools:true, connected:false};
  return prefs.navSections[id] !== false;
}
function navLeaf({id, label, iconName, action, routeId, count, active, extra = '', swatch}) {
  const attrs = routeId ? `data-route="${routeId}"` : `data-action="${esc(action)}"`;
  const glyph = swatch ? `<span class="nav-folder-glyph" style="--swatch:${swatch}" aria-hidden="true">${icon('folder')}</span>` : icon(iconName);
  return `<button class="nav-item ${active ? 'active' : ''}" ${attrs} ${active ? 'aria-current="location"' : ''} aria-label="${esc(label)}" ${id ? `data-nav-id="${esc(id)}"` : ''} ${extra}>${glyph}<span>${esc(label)}</span>${count ? `<span class="count">${count}</span>` : ''}</button>`;
}
function navSection(id, label, body, {headRoute, headIcon, headActive} = {}) {
  const open = navSectionState(id);
  const head = headRoute
    ? `<div class="nav-section-row"><button class="nav-twisty" data-nav-toggle="${id}" aria-expanded="${open}" aria-controls="nav-sec-${id}" aria-label="${open ? 'Collapse' : 'Expand'} ${esc(label)}">${icon('chevron')}</button>${navLeaf({label, iconName:headIcon, routeId:headRoute, active:headActive})}</div>`
    : `<button class="nav-section-head" data-nav-toggle="${id}" aria-expanded="${open}" aria-controls="nav-sec-${id}">${icon('chevron')}<span>${esc(label)}</span></button>`;
  const containsActive = /aria-current="location"/.test(body);
  return `<div class="nav-section ${open ? '' : 'collapsed'} ${containsActive ? 'has-active' : ''}" data-section="${id}">${head}<div class="nav-section-body" id="nav-sec-${id}" ${open ? '' : 'inert'}><div class="nav-section-inner">${body}</div></div></div>`;
}
function explorerNavMarkup() {
  const here = route === 'files' ? currentLocation() : null;
  const running = jobs.filter(j => ['Running','Needs attention','Queued'].includes(j.state)).length;
  const downloads = jobs.filter(j => j.kind === 'Downloading' && j.state !== 'Canceled').length;
  const top = [
    navLeaf({label:'Home', iconName:'home', routeId:'home', active:route === 'home'}),
    navLeaf({label:'All files', iconName:'folder', action:'folder:All files', active:here === 'All files'}),
    navLeaf({label:'Collections', iconName:'collection', routeId:'collections', active:route === 'collections'}),
    navLeaf({label:'Search', iconName:'search', routeId:'search', active:route === 'search'})
  ].join('');
  const quick = quickAccess().map(([name, swatch]) => navLeaf({label:name, action:'folder:' + name, swatch, active:here === name, extra:'data-quick-access'})).join('');
  const pc = SAMPLE_DRIVES.map(([drive, label, used]) => navLeaf({label, iconName:'storage', count:used ? '' : '<span class="offline-mark" aria-hidden="true"></span>', action:used ? 'folder:' + drive : 'modal:device-disconnected', active:here === drive || (here && here.startsWith(drive) && here.length > 3 && /^[A-Z]:\\/.test(here) && drive === here.slice(0,3)), extra:`data-tree-drive="${esc(drive)}" ${used ? '' : 'data-offline title="Disconnected" aria-description="Disconnected"'}`})).join('');
  const tools = [['operations','Operations','transfer',running || ''],['archives','Archives','archive'],['downloads','Downloads','download',downloads || ''],['storage','Storage analyzer','storage'],['sync','Compare & sync','sync'],['automation','Automation','automation']]
    .map(([id,label,n,count]) => navLeaf({label, iconName:n, routeId:id, count, active:route === id})).join('');
  const connected = [['connections','Connections','connection'],['plugins','Plugins','plugin'],['developer','Developer tools','terminal']]
    .map(([id,label,n]) => navLeaf({label, iconName:n, routeId:id, active:route === id})).join('');
  const recycle = navLeaf({label:'Recycle Bin', iconName:'trash', routeId:'recycle', active:route === 'recycle', count:deleted.length || ''});
  return `<div class="nav-tree">${top}${navSection('quick','Quick access',quick)}${navSection('pc','This PC',pc,{headRoute:'devices', headIcon:'storage', headActive:route === 'devices'})}${recycle}${navSection('tools','Tools',tools)}${navSection('connected','Connected',connected)}</div>`;
}
function toggleNavSection(id, force) {
  const section = $(`.nav-section[data-section="${id}"]`);
  if (!section) return;
  const open = force ?? section.classList.contains('collapsed');
  prefs.navSections[id] = open;
  savePrefs();
  section.classList.toggle('collapsed', !open);
  const body = $('.nav-section-body', section);
  if (open) body.removeAttribute('inert'); else body.setAttribute('inert', '');
  $$('[data-nav-toggle]', section).forEach(b => {
    b.setAttribute('aria-expanded', String(open));
    if (b.classList.contains('nav-twisty')) b.setAttribute('aria-label', `${open ? 'Collapse' : 'Expand'} ${section.dataset.section === 'pc' ? 'This PC' : ''}`.trim());
  });
}
function sidebarFocusables() {
  return $$('.sidebar .nav-tree button, .sidebar .sidebar-bottom .nav-item').filter(b => !b.closest('[inert]') && b.offsetParent !== null);
}

function pinTarget() {
  if (typeof nativeContextTarget === 'string') return canonicalLocation(nativeContextTarget) || nativeContextTarget;
  const f = files.find(item => item.id === selected);
  if (f?.ext === 'DIR') return canonicalLocation(f.target || f.name) || f.target || f.name;
  return null;
}
function togglePin(target) {
  if (!target) return;
  const list = quickAccess().map(([n]) => n);
  const at = list.indexOf(target);
  if (at >= 0) list.splice(at, 1); else list.push(target);
  prefs.quickAccess = list;
  prefs.navSections ??= {}; prefs.navSections.quick = true;
  savePrefs();
  render();
  const label = target;
  toast(at >= 0 ? `${label} unpinned from Quick access.` : `${label} pinned to Quick access.`, 'pin');
  if (at < 0) requestAnimationFrame(() => $(`.sidebar [data-quick-access][data-action="folder:${CSS.escape(target)}"]`)?.classList.add('just-pinned'));
}

/* ---------- breadcrumbs and editable address ---------- */
function decorateBreadcrumbs() {
  const crumbs = $('.folder-breadcrumb');
  if (!crumbs) return;
  crumbs.setAttribute('title', 'Click empty space, or press Ctrl+L, to type a location');
  $$('li', crumbs).forEach((li, index) => {
    const link = $('a', li);
    if (!link) return;
    const path = link.dataset.shellPath || (link.dataset.shellRoute === 'home' ? '#home' : link.dataset.shellRoute === 'devices' ? '#devices' : null);
    if (!path) return;
    const kids = childFolders(path);
    if (!kids.length) return;
    li.insertAdjacentHTML('beforeend', `<button type="button" class="crumb-chevron" data-crumb-menu="${esc(path)}" aria-haspopup="menu" aria-expanded="false" aria-label="Folders in ${esc(link.textContent)}">${icon('chevron')}</button>`);
  });
}
function addressText() {
  if (route === 'files') return fullPath(currentLocation());
  if (route === 'devices') return 'This PC';
  if (route === 'recycle') return 'Recycle Bin';
  return routeTitles[route] || 'Home';
}
function addressCatalog() {
  const entries = [
    {label:'Home', detail:'Rivet start page', route:'home', kind:'home'},
    {label:'This PC', detail:'Drives and devices', route:'devices', kind:'storage'},
    {label:'Recycle Bin', detail:'Restore removed items', route:'recycle', kind:'trash'},
    ...Object.entries(KNOWN_FOLDERS).map(([name, path]) => ({label:name, detail:path, open:name, kind:'folder', path})),
    ...SAMPLE_DRIVES.filter(d => d[2]).map(([drive, label]) => ({label, detail:drive, open:drive, kind:'storage', path:drive})),
    ...files.filter(f => f.ext === 'DIR' && /^[A-Z]:\\/i.test(f.target || '')).map(f => ({label:f.name, detail:f.target, open:f.target, kind:'folder', path:f.target}))
  ];
  const seen = new Set();
  return entries.filter(e => { const key = (e.path || e.label).toLowerCase(); if (seen.has(key)) return false; seen.add(key); return true; });
}
function expandEnvironment(text) {
  const env = {USERPROFILE:SAMPLE_PROFILE, HOMEPATH:'\\Users\\Studio', HOMEDRIVE:'C:', SYSTEMDRIVE:'C:', WINDIR:'C:\\Windows', SYSTEMROOT:'C:\\Windows', PROGRAMFILES:'C:\\Program Files', USERNAME:'Studio'};
  return text.replace(/%([A-Z_]+)%/gi, (whole, name) => env[name.toUpperCase()] ?? whole);
}
function resolveAddress(raw) {
  let text = raw.trim().replace(/^"(.*)"$/, '$1');
  if (!text) return {error:'Type a folder path, a known folder or a drive.'};
  if (/^(cmd(\.exe)?|powershell(\.exe)?|pwsh(\.exe)?|wt(\.exe)?|wsl(\.exe)?)$/i.test(text)) return {terminal:true};
  const shellNames = {'shell:downloads':'Downloads','shell:personal':'Documents','shell:desktop':'Desktop','shell:mycomputerfolder':'#devices','shell:recyclebinfolder':'#recycle','shell:profile':SAMPLE_PROFILE};
  if (shellNames[text.toLowerCase()]) text = shellNames[text.toLowerCase()];
  if (text === '#devices' || /^this pc$/i.test(text)) return {route:'devices'};
  if (text === '#recycle' || /^recycle bin$/i.test(text)) return {route:'recycle'};
  if (/^home$/i.test(text)) return {route:'home'};
  if (/^all files$/i.test(text)) return {open:'All files'};
  text = expandEnvironment(text);
  if (/%[A-Z_]+%/i.test(text)) return {error:`Rivet can’t expand ${/%[A-Z_]+%/i.exec(text)[0]} in this design. Check the variable name.`};
  if (/^\\\\[^\\]+\\?/.test(text)) return {network:text};
  text = text.replace(/\//g, '\\');
  if (/^[A-Z]:$/i.test(text)) text += '\\';
  if (/^[A-Z]:\\.+\\$/i.test(text)) text = text.replace(/\\+$/, '');
  if (/^[A-Z]:/i.test(text)) text = text[0].toUpperCase() + text.slice(1);
  if (/^E:\\/i.test(text)) return {offline:true};
  const location = canonicalLocation(text);
  if (location) return {open:location};
  const tool = Object.entries(routeTitles).find(([, title]) => title.toLowerCase() === text.toLowerCase());
  if (tool) return {route:tool[0]};
  return {error:`Rivet can’t find ‘${raw.trim()}’. Check the spelling and try again.`};
}
function addressSuggestions(text) {
  const q = text.trim().toLowerCase();
  const out = [];
  if (/^(cmd|powershell|pwsh|wsl|terminal|wt)/i.test(q)) {
    const profiles = [['cmd','Command Prompt (cmd.exe)'],['powershell','Windows PowerShell'],['pwsh','PowerShell 7 (pwsh)'],['wsl','WSL'],['terminal','Windows PowerShell']];
    const match = profiles.find(([key]) => key.startsWith(q.replace(/\.exe$/, '')) || q.startsWith(key));
    if (match) out.push({terminal:match[1], label:`Open ${match[1]} here`, detail:`Working directory: ${fullPath(currentLocation() || 'Design projects')}`, kind:'terminal'});
  }
  const expanded = expandEnvironment(q).replace(/\//g, '\\').toLowerCase();
  addressCatalog().forEach(entry => {
    const hay = `${entry.label} ${entry.detail}`.toLowerCase();
    if (!q || hay.includes(q) || (entry.path && entry.path.toLowerCase().startsWith(expanded))) out.push(entry);
  });
  return out.slice(0, 8);
}
function enterAddressEdit({select = true} = {}) {
  const crumbs = $('.folder-breadcrumb');
  if (!crumbs || addressEditing) { $('#address-input')?.select(); return; }
  addressEditing = true;
  closeMenu();
  const value = addressText();
  crumbs.classList.add('is-editing');
  crumbs.insertAdjacentHTML('afterend', `<div class="address-edit" role="combobox" aria-expanded="false" aria-haspopup="listbox" aria-owns="address-list"><input id="address-input" type="text" spellcheck="false" autocomplete="off" aria-label="Address" aria-autocomplete="list" aria-controls="address-list" value="${esc(value)}"><ul id="address-list" role="listbox" aria-label="Location suggestions" hidden></ul><p class="address-error" role="alert" hidden></p></div>`);
  const input = $('#address-input');
  input.dataset.original = value;
  input.focus({preventScroll:true});
  if (select) input.select();
}
function exitAddressEdit({restoreFocus = false} = {}) {
  if (!addressEditing) return;
  addressEditing = false;
  $('.address-edit')?.remove();
  $('.folder-breadcrumb')?.classList.remove('is-editing');
  if (restoreFocus) ($('.folder-breadcrumb a[aria-current]') || $('#main'))?.focus({preventScroll:true});
}
function renderAddressList(input) {
  const list = $('#address-list');
  const box = $('.address-edit');
  if (!list) return;
  const typed = input.value !== input.dataset.original;
  const items = addressSuggestions(typed ? input.value : '');
  list.innerHTML = items.map((item, i) => `<li role="option" id="address-opt-${i}" aria-selected="false" data-address-index="${i}">${icon(item.kind || 'folder')}<span class="grow"><b>${esc(item.label)}</b><small>${esc(item.detail || '')}</small></span></li>`).join('');
  list._items = items;
  list.hidden = !items.length;
  box.setAttribute('aria-expanded', String(!!items.length));
  input.removeAttribute('aria-activedescendant');
}
function moveAddressOption(delta) {
  const list = $('#address-list');
  if (!list || list.hidden) return;
  const options = $$('[role=option]', list);
  const current = options.findIndex(o => o.getAttribute('aria-selected') === 'true');
  const next = (current + delta + options.length) % options.length;
  options.forEach((o, i) => o.setAttribute('aria-selected', String(i === next)));
  options[next].scrollIntoView({block:'nearest'});
  $('#address-input').setAttribute('aria-activedescendant', options[next].id);
}
function activateAddressItem(item) {
  exitAddressEdit();
  if (item.terminal) { launchProfile(item.terminal); return; }
  if (item.route) { navigate(item.route); return; }
  if (item.open) openLocation(item.open);
}
function showAddressError(message) {
  const box = $('.address-edit');
  const el = $('.address-error', box);
  if (!el) return;
  el.textContent = message;
  el.hidden = false;
  $('#address-list').hidden = true;
  box.classList.remove('shake');
  void box.offsetWidth;
  box.classList.add('shake');
}
function submitAddress() {
  const input = $('#address-input');
  const list = $('#address-list');
  const chosen = list && !list.hidden && $$('[role=option]', list).findIndex(o => o.getAttribute('aria-selected') === 'true');
  if (chosen != null && chosen >= 0) { activateAddressItem(list._items[chosen]); return; }
  if (input.value === input.dataset.original) { exitAddressEdit({restoreFocus:true}); return; }
  const result = resolveAddress(input.value);
  if (result.terminal) { showAddressError('Rivet never runs address text. Choose the terminal profile below to open it here.'); renderAddressList(input); $('#address-list').hidden = false; return; }
  if (result.network) { exitAddressEdit(); openModal('native-fallback'); toast(`${result.network} opens through the native SMB provider in the Windows build.`, 'network'); return; }
  if (result.offline) { exitAddressEdit(); openModal('device-disconnected'); return; }
  if (result.error) { showAddressError(result.error); return; }
  exitAddressEdit();
  if (result.route) navigate(result.route);
  else openLocation(result.open);
}

/* ---------- status bar and operation center ---------- */
function activeJobs() { return jobs.filter(j => !['Completed','Canceled'].includes(j.state)); }
function statusSummary() {
  const live = activeJobs();
  const running = live.filter(j => j.state === 'Running');
  const attention = live.filter(j => /attention|failed|interrupted/i.test(j.state)).length;
  const progress = running.length ? Math.round(running.reduce((sum, j) => sum + j.progress, 0) / running.length) : 0;
  return {live, running, attention, progress};
}
function statusBarMarkup() {
  const {live, running, attention, progress} = statusSummary();
  const fileRoute = explorerFileRoute();
  const opsLabel = running.length ? `${running.length} running` : live.length ? `${live.length} queued` : 'No operations';
  const views = fileRoute && route !== 'recycle' ? `<div class="sb-views" role="group" aria-label="Layout">${[['list','Details','list'],['large','Large icons','grid']].map(([id,label,n]) => `<button type="button" data-action="view:${id}" aria-pressed="${view === id}" aria-label="${label}" data-tip="${label}">${icon(n)}</button>`).join('')}</div>` : '';
  return `<footer class="statusbar" aria-label="Status bar"><div class="sb-left"><span class="sb-count"></span><span class="sb-selection" hidden></span><span class="sb-clip" hidden></span><span class="sb-view" hidden></span></div><div class="sb-right"><button type="button" class="sb-ops ${attention ? 'has-attention' : ''} ${running.length ? 'is-running' : ''}" data-action="toggle-operations" aria-expanded="${opsOpen}" aria-controls="ops-flyout" aria-label="Operation center: ${esc(opsLabel)}${attention ? `, ${attention} need${attention === 1 ? 's' : ''} attention` : ''}"><span class="sb-ring" style="--p:${progress}" aria-hidden="true"></span><span class="sb-ops-label">${esc(opsLabel)}</span>${attention ? `<span class="sb-attn" aria-hidden="true">${attention}</span>` : ''}</button>${views}</div></footer>`;
}
function updateStatusBar() {
  const bar = $('.statusbar');
  if (!bar) return;
  const count = $('.sb-count', bar), sel = $('.sb-selection', bar), clip = $('.sb-clip', bar), mode = $('.sb-view', bar);
  if (explorerFileRoute()) {
    const items = explorerItems();
    const noun = route === 'home' ? 'recent item' : route === 'search' ? 'result' : 'item';
    count.textContent = `${items.length} ${noun}${items.length === 1 ? '' : 's'}`;
    const chosen = selectionFiles().filter(f => items.some(i => i.id === f.id));
    sel.hidden = !chosen.length;
    if (chosen.length) {
      const bytes = chosen.reduce((sum, f) => sum + Math.max(0, parseSize(f.size)), 0);
      sel.textContent = `${chosen.length} selected${bytes ? ' · ' + formatBytes(bytes) : ''}`;
    }
    mode.hidden = false;
    mode.textContent = viewLabel() + (groupKey() ? ` · grouped by ${GROUP_KEYS.find(g => g[0] === groupKey())[1].toLowerCase()}` : '');
  } else {
    count.textContent = routeTitles[route] || '';
    sel.hidden = true;
    mode.hidden = true;
  }
  if (clipboard?.ids?.length) {
    clip.hidden = false;
    clip.innerHTML = `${icon(clipboard.effect === 'move' ? 'cut' : 'copy')}<span>${clipboard.ids.length} ${clipboard.ids.length === 1 ? 'item' : 'items'} ${clipboard.effect === 'move' ? 'cut' : 'copied'}</span>`;
  } else clip.hidden = true;
  $$('.sb-views [data-action]', bar).forEach(b => b.setAttribute('aria-pressed', String(b.dataset.action === 'view:' + view)));
}
function opsFlyoutMarkup() {
  const {live, attention} = statusSummary();
  const finished = jobs.filter(j => ['Completed','Canceled'].includes(j.state));
  const row = j => {
    const paused = j.state === 'Paused';
    const needs = /attention|failed|interrupted/i.test(j.state);
    const meta = needs ? j.detail : j.state === 'Running' ? `${j.progress}% · ${j.rate} · ${j.eta}` : `${j.state} · ${j.detail}`;
    return `<li class="ops-job ${needs ? 'needs' : ''} ${paused ? 'paused' : ''}"><span class="file-badge ${j.cls || ''}" aria-hidden="true">${esc(j.ext || 'JOB')}</span><div class="grow"><div class="ops-title"><b>${esc(j.kind)} ${esc(j.name)}</b></div><small class="ops-path">${esc(j.path)}</small><div class="bar ${needs ? 'warn' : ''}" role="progressbar" aria-label="${esc(j.name)} progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${j.progress}"><span style="width:${j.progress}%"></span></div><small class="ops-meta">${esc(meta)}</small></div><div class="ops-actions">${needs ? btn('Review','modal:password','warning','small') : ['Running','Paused'].includes(j.state) ? ib(paused ? 'play' : 'pause', 'pause:' + j.id, paused ? `Resume ${j.name}` : `Pause ${j.name}`) : ''}${ib('more','job-menu:' + j.id,`More actions for ${j.name}`)}</div></li>`;
  };
  return `<div class="ops-head"><div><h2 id="ops-title">Operations</h2><p>${live.length ? `${live.length} active${attention ? ` · ${attention} need${attention === 1 ? 's' : ''} you` : ''}` : 'Nothing running right now'}</p></div>${ib('close','toggle-operations','Close operation center')}</div>${live.length ? `<ul class="ops-list">${live.map(row).join('')}</ul>` : `<p class="ops-empty">${icon('check')} Every copy, download, archive and sync is finished.</p>`}${finished.length ? `<p class="ops-finished">${finished.length} finished or canceled</p>` : ''}<div class="ops-foot">${live.some(j => ['Running','Paused'].includes(j.state)) ? btn(live.some(j => j.state === 'Running') ? 'Pause all' : 'Resume all','pause-all','pause','ghost small') : ''}<span class="grow"></span>${btn('Open Operations','route:operations','external','small')}</div>`;
}
function openOpsFlyout(focus = true) {
  opsOpen = true;
  let panel = $('#ops-flyout');
  if (!panel) {
    panel = document.createElement('section');
    panel.id = 'ops-flyout';
    panel.className = 'ops-flyout';
    panel.setAttribute('role', 'dialog');
    panel.setAttribute('aria-labelledby', 'ops-title');
    document.body.append(panel);
  }
  panel.innerHTML = opsFlyoutMarkup();
  $('.sb-ops')?.setAttribute('aria-expanded', 'true');
  if (focus) ($('.ops-list button', panel) || $('button', panel))?.focus({preventScroll:true});
}
function closeOpsFlyout(restore = false) {
  if (!opsOpen) return;
  opsOpen = false;
  const panel = $('#ops-flyout');
  $('.sb-ops')?.setAttribute('aria-expanded', 'false');
  if (panel) {
    if (motionAllowed()) { panel.classList.add('closing'); setTimeout(() => panel.remove(), 150); }
    else panel.remove();
  }
  if (restore) $('.sb-ops')?.focus({preventScroll:true});
}

/* ---------- view modes, sorting, grouping ---------- */
function thumbArt(f) {
  if (f.ext === 'DIR') return `<span class="thumb thumb-folder">${folderArt()}</span>`;
  const kind = {JPG:'photo',PNG:'photo',FIG:'fig',SVG:'svg',MP4:'video',PDF:'doc',MD:'doc',TXT:'doc',ZIP:'archive','7Z':'archive',TTF:'font',OTF:'font'}[f.ext];
  if (!kind) return `<span class="thumb thumb-badge">${badge(f)}</span>`;
  const inner = {
    photo:'<i class="sun"></i><i class="ridge far"></i><i class="ridge near"></i>',
    fig:'<i class="orb"></i><b>form</b>',
    svg:'<i class="shape a"></i><i class="shape b"></i><i class="shape c"></i>',
    video:'<i class="play"></i><b>0:42</b>',
    doc:'<i class="line w1"></i><i class="line w2"></i><i class="line w3"></i><i class="line w2"></i><b>' + esc(f.ext) + '</b>',
    archive:'<i class="zipper"></i><b>' + esc(f.ext) + '</b>',
    font:'<b class="glyph">Aa</b>'
  }[kind];
  return `<span class="thumb thumb-${kind}" aria-hidden="true">${inner}</span>`;
}
function folderBadge(f) {
  return f.ext === 'DIR' ? `<span class="file-badge folder-badge" aria-hidden="true">${icon('folder')}</span>` : badge(f);
}
function groupHead(label, count, colspan) {
  return colspan
    ? `<tr class="group-row" aria-hidden="true"><td colspan="${colspan}"><span>${esc(label)}</span><small>${count}</small></td></tr>`
    : `<div class="file-group-head" role="presentation"><span>${esc(label)}</span><small>${count}</small></div>`;
}
function groupCounts(items) {
  const counts = new Map();
  items.forEach(f => { const label = groupOf(f)[1]; counts.set(label, (counts.get(label) || 0) + 1); });
  return counts;
}
function cardMarkup(f, mode, live) {
  const selectedNow = selectedIds.has(f.id);
  const drag = live && route !== 'recycle' ? 'draggable="true"' : '';
  const large = ['large','xl'].includes(mode);
  const visual = large ? thumbArt(f) : folderBadge(f);
  const name = `<span class="card-name">${esc(f.name)}</span>`;
  let meta = '';
  if (mode === 'tiles') meta = `<small class="muted">${esc(fileTypeName(f))}</small><small class="muted num">${esc(f.size === '—' ? '' : f.size)}</small>`;
  else if (mode === 'content') meta = `<small class="muted">${esc(fileTypeName(f))}${f.tag ? ' · ' + esc(f.tag) : ''}</small></span><span class="content-meta"><small><span>Date modified</span> ${esc(f.modified)}</small><small><span>Size</span> ${esc(f.size)}</small>`;
  else if (mode === 'grid' || large) meta = `<small class="muted num">${esc(f.ext === 'DIR' ? 'Folder' : f.size)}</small>`;
  const body = mode === 'content' ? `<span class="card-text">${name}${meta}</span>` : ['tiles'].includes(mode) ? `<span class="card-text">${name}${meta}</span>` : `${name}${meta}`;
  return `<button class="file-card view-${mode} ${selectedNow ? 'selected' : ''}" data-action="select:${f.id}" data-preview="${f.id}" data-file-version="${fileVersion(f)}" aria-pressed="${selectedNow}" aria-label="${esc(f.name)}, ${esc(fileTypeName(f))}" ${drag}><span class="card-check" aria-hidden="true">${icon('check')}</span>${visual}${body}</button>`;
}
function decorateTableHead(html, compact) {
  const cols = compact ? [['name','Name'],['size','Size']] : [['name','Name'],['location', route === 'archives' ? 'Type' : 'Location'],['size','Size'],['modified', route === 'recycle' ? 'Date deleted' : 'Date modified']];
  const active = explorerSortByName || prefs.sortKey ? (prefs.sortKey || 'name') : '';
  const head = `<thead><tr>${cols.map(([key,label]) => {
    const on = key === active;
    return `<th scope="col" ${on ? `aria-sort="${sortAsc ? 'ascending' : 'descending'}"` : ''}><button type="button" class="col-sort ${on ? 'active' : ''}" data-action="sort-by:${key}">${label}<span class="sort-caret" aria-hidden="true">${icon('down')}</span></button></th>`;
  }).join('')}</tr></thead>`;
  return html.replace(/<thead>[\s\S]*?<\/thead>/, head);
}
function decorateTableRows(html, items, compact) {
  html = html.replace(/<span class="file-badge zip" aria-hidden="true">DIR<\/span>/g, `<span class="file-badge folder-badge" aria-hidden="true">${icon('folder')}</span>`);
  const key = groupKey();
  if (!key || compact) return html;
  const counts = groupCounts(items);
  const byId = new Map(items.map(f => [f.id, f]));
  let last = null;
  return html.replace(/<tr class="([^"]*)" data-file="(\d+)"/g, (whole, cls, id) => {
    const f = byId.get(Number(id));
    const label = f ? groupOf(f, key)[1] : '';
    const head = label !== last ? groupHead(label, counts.get(label), 4) : '';
    last = label;
    return head + whole;
  });
}
function cycleZoom(direction) {
  const at = Math.max(0, ZOOM_ORDER.indexOf(view));
  const next = ZOOM_ORDER[Math.max(0, Math.min(ZOOM_ORDER.length - 1, at + direction))];
  if (next !== view) setViewMode(next);
}
function setViewMode(mode) {
  if (!VIEW_MODES.some(v => v[0] === mode)) return;
  view = mode;
  if (route === 'files') { prefs.folderViews ??= {}; prefs.folderViews[currentLocation()] = mode; savePrefs(); }
  animateLayout(() => render());
  $('#announcer').textContent = `${viewLabel(mode)} view`;
}
function sortBy(key) {
  const current = explorerSortByName || prefs.sortKey ? (prefs.sortKey || 'name') : '';
  if (current === key) sortAsc = !sortAsc;
  else { prefs.sortKey = key; sortAsc = key === 'name' || key === 'type' || key === 'location'; }
  prefs.sortKey = key;
  prefs.sortAsc = sortAsc;
  explorerSortByName = true;
  savePrefs();
  animateLayout(() => render());
  $('#announcer').textContent = `Sorted by ${SORT_KEYS.find(s => s[0] === key)?.[1] || key}, ${sortAsc ? 'ascending' : 'descending'}.`;
}
function groupBy(key) {
  prefs.groupBy = key;
  savePrefs();
  animateLayout(() => render());
  $('#announcer').textContent = key === 'none' ? 'Grouping off.' : `Grouped by ${GROUP_KEYS.find(g => g[0] === key)[1]}.`;
}
function optionMenu(branch, items, anchor) {
  const fromMore = !!$('.shell-options') && menuInvoker?.classList?.contains('shell-more');
  const opener = (fromMore ? menuInvoker : anchor) || $('.shell-more');
  menu(fromMore ? [['Back to options','shell-menu:root','back'], ...items] : items, opener);
  const panel = $('.context-menu');
  panel.classList.add('explorer-context', 'shell-options');
  panel.dataset.shellBranch = branch;
  decorateOptionButtons(panel, items);
  const bounds = panel.getBoundingClientRect();
  panel.style.left = Math.max(12, Math.min(parseFloat(panel.style.left), innerWidth - bounds.width - 12)) + 'px';
  panel.style.top = Math.max(12, Math.min(parseFloat(panel.style.top), innerHeight - bounds.height - 12)) + 'px';
  menuInvoker = opener;
  opener?.setAttribute('aria-expanded', 'true');
}
function decorateOptionButtons(panel, items) {
  $$('button', panel).forEach(button => {
    const action = button.dataset.action || '';
    if (/^(shell-menu|ctx-branch):/.test(action) && !/:root$/.test(action) && !$('.submenu-arrow', button)) {
      button.setAttribute('aria-haspopup', 'menu');
      button.insertAdjacentHTML('beforeend', '<span class="submenu-arrow" aria-hidden="true">›</span>');
    }
    const item = items.find(i => i[1] === action);
    if (item && item[4] !== undefined) {
      button.setAttribute('role', 'menuitemradio');
      button.setAttribute('aria-checked', String(!!item[4]));
      button.classList.toggle('is-checked', !!item[4]);
    }
  });
}
function viewMenuItems() {
  return [
    ...VIEW_MODES.map(([id,label,n,command]) => [label, 'view:' + id, view === id ? 'check' : n, bindingFor(command), view === id]),
    ['-'],
    ['Sort by','shell-menu:sort','list'],
    ['Group by','shell-menu:group','collection'],
    ['-'],
    ['Inspector pane','toggle-inspector','pane',bindingFor('inspector')],
    ['Split panes','pane-menu','split'],
    ['Columns…','modal:column-editor','list'],
    [prefs.density === 'Compact' ? 'Comfortable spacing' : 'Compact spacing','density-toggle','list'],
    ['-'],
    ['Item check boxes','toggle-checkboxes', prefs.hideChecks ? 'list' : 'check', '', !prefs.hideChecks]
  ];
}
function sortMenuItems() {
  const key = explorerSortByName || prefs.sortKey ? (prefs.sortKey || 'name') : '';
  return [
    ...SORT_KEYS.map(([id,label]) => [label, 'sort-by:' + id, key === id ? 'check' : 'list', '', key === id]),
    ['-'],
    ['Ascending','sort-dir:asc', sortAsc ? 'check' : 'up', '', !!key && sortAsc],
    ['Descending','sort-dir:desc', !sortAsc ? 'check' : 'down', '', !!key && !sortAsc],
    ['-'],
    ['Group by','shell-menu:group','collection']
  ];
}
function groupMenuItems() {
  const key = prefs.groupBy || 'none';
  return GROUP_KEYS.map(([id,label]) => [label, 'group-by:' + id, key === id ? 'check' : 'collection', '', key === id]);
}

/* ---------- inline rename ---------- */
function renameProblem(name, file) {
  if (!name.trim()) return 'A file name can’t be empty.';
  if (/[<>:"/\\|?*]/.test(name)) return 'A file name can’t contain any of these characters: \\ / : * ? " < > |';
  if (/[. ]$/.test(name)) return 'Windows names can’t end with a space or a period.';
  if (/^(con|prn|aux|nul|com[1-9]|lpt[1-9])(\.|$)/i.test(name)) return `“${name.split('.')[0]}” is reserved by Windows. Choose another name.`;
  if (name.length > 240) return 'This name is too long for most Windows paths.';
  if (files.some(f => f.id !== file.id && f.location === file.location && f.name.toLowerCase() === name.toLowerCase())) return 'There’s already an item with this name in this folder.';
  return '';
}
function extensionOf(name) { const at = name.lastIndexOf('.'); return at > 0 ? name.slice(at + 1).toLowerCase() : ''; }
function startInlineRename(id) {
  const file = files.find(f => f.id === id);
  const host = $$('.workspace [data-explorer-list] [data-preview]').find(el => Number(el.dataset.preview) === id && explorerTargetPane(el) === activePane);
  if (!file || !host) return false;
  cancelInlineRename();
  host.scrollIntoView({block:'nearest'});
  const label = host.matches('.file-card') ? $('.card-name', host) : host;
  const box = document.createElement('div');
  box.className = 'inline-rename';
  box.innerHTML = `<input type="text" spellcheck="false" autocomplete="off" aria-label="Rename ${esc(file.name)}" value="${esc(file.name)}"><p class="inline-rename-note" role="alert" hidden></p>`;
  document.body.append(box);
  const input = $('input', box);
  renameSession = {id, file, host, label, box, input, confirmExt:false};
  host.classList.add('is-renaming');
  positionInlineRename();
  input.focus({preventScroll:true});
  const ext = extensionOf(file.name);
  input.setSelectionRange(0, ext && file.ext !== 'DIR' ? file.name.length - ext.length - 1 : file.name.length);
  input.addEventListener('input', () => {
    renameSession.confirmExt = false;
    const problem = renameProblem(input.value, file);
    noteInlineRename(problem && input.value.trim() ? problem : '', !!problem);
  });
  input.addEventListener('keydown', event => {
    if (event.isComposing) return;
    event.stopPropagation();
    if (event.key === 'Enter') { event.preventDefault(); commitInlineRename(); }
    else if (event.key === 'Escape') { event.preventDefault(); cancelInlineRename(true); }
    else if (event.key === 'Tab') {
      // Explorer: Tab saves and moves the rename box to the next item, Shift+Tab to the previous one.
      event.preventDefault();
      const order = explorerItems().map(f => f.id);
      const next = order[order.indexOf(id) + (event.shiftKey ? -1 : 1)];
      commitInlineRename();
      if (!renameSession && next != null) {
        requestAnimationFrame(() => {
          selectedIds = new Set([next]); selected = next; selectionAnchor = next; explorerFocus = next;
          updateExplorerSelection(); saveExplorerSelection(); refreshExplorerInspector();
          startInlineRename(next);
        });
      }
    }
  });
  input.addEventListener('blur', () => setTimeout(() => { if (renameSession?.input === input && document.activeElement !== input) commitInlineRename({fromBlur:true}); }, 0));
  $('#announcer').textContent = `Renaming ${file.name}. Enter to save, Escape to cancel.`;
  return true;
}
function positionInlineRename() {
  if (!renameSession) return;
  const {label, box, host} = renameSession;
  if (!host.isConnected) { cancelInlineRename(); return; }
  const r = label.getBoundingClientRect();
  const card = host.matches('.file-card') && !host.matches('.view-tiles,.view-content,.view-listing,.view-small');
  const width = card ? Math.max(r.width, host.getBoundingClientRect().width - 12) : Math.max(220, Math.min(420, r.width + 80));
  box.style.left = Math.max(8, Math.min((card ? host.getBoundingClientRect().left + 6 : r.left - 6), innerWidth - width - 8)) + 'px';
  box.style.top = Math.max(8, r.top - 5) + 'px';
  box.style.width = width + 'px';
}
function noteInlineRename(message, invalid = false) {
  if (!renameSession) return;
  const note = $('.inline-rename-note', renameSession.box);
  note.hidden = !message;
  note.textContent = message;
  renameSession.box.classList.toggle('invalid', invalid && !!message);
  renameSession.input.setAttribute('aria-invalid', String(invalid && !!message));
}
function commitInlineRename({fromBlur = false} = {}) {
  if (!renameSession) return;
  const {file, input} = renameSession;
  const next = input.value.trim();
  if (next === file.name) { cancelInlineRename(!fromBlur); return; }
  const problem = renameProblem(next, file);
  if (problem) {
    if (fromBlur) { cancelInlineRename(); toast(problem + ' The original name was kept.', 'warning'); return; }
    noteInlineRename(problem, true);
    renameSession.box.classList.remove('shake'); void renameSession.box.offsetWidth; renameSession.box.classList.add('shake');
    return;
  }
  if (file.ext !== 'DIR' && extensionOf(next) !== extensionOf(file.name) && !renameSession.confirmExt && !fromBlur) {
    renameSession.confirmExt = true;
    noteInlineRename(`Changing “.${extensionOf(file.name) || 'none'}” to “.${extensionOf(next) || 'none'}” might make the file unusable. Press Enter again to change it, or Escape to cancel.`);
    return;
  }
  if (file.ext !== 'DIR' && extensionOf(next) !== extensionOf(file.name) && fromBlur) { cancelInlineRename(); toast('Extension change not confirmed. The original name was kept.', 'info'); return; }
  const from = file.name;
  applyRename(file, next);
  editHistory.undo.push({type:'rename', id:file.id, from, to:next, at:Date.now()});
  editHistory.redo = [];
  cancelInlineRename(!fromBlur);
  toast(`Renamed to “${next}”.`, 'rename', 'Undo', {action:'undo-rename'});
}
function applyRename(file, name) {
  file.name = name;
  const ext = extensionOf(name);
  if (file.ext !== 'DIR' && ext) file.ext = ext.toUpperCase().slice(0, 4);
  if (groupKey() || prefs.sortKey) render(); else refreshExplorerViews();
  updateStatusBar();
}
function cancelInlineRename(restoreFocus = false) {
  if (!renameSession) return;
  const {box, host, id} = renameSession;
  renameSession = null;
  box.remove();
  host.classList.remove('is-renaming');
  if (restoreFocus) {
    const fresh = $$('.workspace [data-explorer-list] [data-preview]').find(el => Number(el.dataset.preview) === id && explorerTargetPane(el) === activePane);
    fresh?.focus({preventScroll:true});
  }
}
function undoEdit() {
  const step = editHistory.undo.pop();
  if (!step) return false;
  const file = files.find(f => f.id === step.id);
  if (!file) return false;
  applyRename(file, step.from);
  editHistory.redo.push(step);
  toast(`Rename undone. “${step.from}” is back.`, 'back');
  return true;
}
function redoEdit() {
  const step = editHistory.redo.pop();
  if (!step) { toast('Nothing to redo.', 'info'); return; }
  const file = files.find(f => f.id === step.id);
  if (!file) return;
  applyRename(file, step.to);
  editHistory.undo.push(step);
  toast(`Renamed to “${step.to}” again.`, 'rename');
}

/* ---------- search grammar (SR-02 sample subset) ---------- */
function tokenizeQuery(q) {
  const tokens = [];
  const re = /(-?)((?:[a-z]+:)?(?:"[^"]*"|\/(?:\\.|[^/])+\/|[^\s]+))/gi;
  let m;
  while ((m = re.exec(q))) tokens.push({neg:!!m[1], raw:m[0], text:m[2]});
  return tokens;
}
function parseSearch(q) {
  const tokens = tokenizeQuery(q || '');
  const clauses = [[]];
  const errors = [];
  let negateNext = false;
  tokens.forEach(t => {
    if (/^or$/i.test(t.text) && !t.neg) { if (clauses.at(-1).length) clauses.push([]); return; }
    if (/^and$/i.test(t.text) && !t.neg) return;
    if (/^not$/i.test(t.text) && !t.neg) { negateNext = true; return; }
    const m = /^([a-z]+):(.*)$/i.exec(t.text);
    let field = m ? m[1].toLowerCase() : 'text';
    let value = (m ? m[2] : t.text).replace(/^"(.*)"$/, '$1');
    if (!['ext','type','size','modified','date','tag','in','path','name','content','text'].includes(field)) { field = 'text'; value = t.text.replace(/^"(.*)"$/, '$1'); }
    const term = {field, value, neg:t.neg || negateNext, raw:t.raw};
    negateNext = false;
    if (field === 'text' && /^\/.+\/$/.test(value)) {
      try { if (value.length > 200) throw Error('long'); term.regex = new RegExp(value.slice(1, -1), 'i'); }
      catch { errors.push(`The pattern ${value} isn’t a valid bounded regular expression.`); return; }
    } else if (/[*?]/.test(value) && ['text','name'].includes(field)) {
      term.regex = new RegExp('^' + value.replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.') + '$', 'i');
    }
    if (field === 'size' && !/^(>=?|<=?|=)?\s*[\d.]+\s*(b|kb|mb|gb|tb)?$/i.test(value)) errors.push(`Size filters look like size:>10MB or size:<1GB.`);
    clauses.at(-1).push(term);
  });
  return {clauses:clauses.filter(c => c.length), tokens, errors};
}
function termMatches(term, f) {
  const v = term.value.toLowerCase();
  let hit;
  switch (term.field) {
    case 'ext': hit = v.split(',').some(x => f.ext.toLowerCase() === x.replace(/^\./, '')); break;
    case 'type': {
      const map = {image:['JPG','PNG','SVG','FIG'], picture:['JPG','PNG','SVG'], document:['PDF','MD','TXT'], doc:['PDF','MD','TXT'], code:['MD','RS','TS'], archive:['ZIP','7Z'], video:['MP4'], folder:['DIR'], font:['TTF','OTF'], installer:['MSI','MSIX']};
      hit = (map[v] || []).includes(f.ext); break;
    }
    case 'size': {
      const m = /^(>=?|<=?|=)?\s*([\d.]+)\s*(b|kb|mb|gb|tb)?$/i.exec(v);
      if (!m) { hit = false; break; }
      const limit = parseFloat(m[2]) * 1024 ** ['b','kb','mb','gb','tb'].indexOf((m[3] || 'mb').toLowerCase());
      const s = parseSize(f.size);
      const op = m[1] || '>';
      hit = s >= 0 && (op === '>' ? s > limit : op === '>=' ? s >= limit : op === '<' ? s < limit : op === '<=' ? s <= limit : Math.abs(s - limit) < limit * .05);
      break;
    }
    case 'modified': case 'date': {
      const bucket = dateBucket(f)[0];
      if (v === 'today') hit = bucket === 0;
      else if (v === 'yesterday') hit = bucket === 1;
      else if (v === 'week' || v === 'thisweek') hit = bucket <= 2;
      else if (v === 'month' || v === 'thismonth') hit = bucket <= 4;
      else { const m = /^(>=?|<=?)?(\d{4}-\d{2}-\d{2})$/.exec(v); if (m) { const at = Date.parse(m[2] + 'T00:00'); const s = parseModified(f.modified); hit = (m[1] || '>=').startsWith('>') ? s >= at : s < at + 864e5; } else hit = false; }
      break;
    }
    case 'tag': hit = (f.tag || '').toLowerCase().includes(v); break;
    case 'in': case 'path': hit = `${fullPath(f.location)} ${f.location}`.toLowerCase().includes(v); break;
    case 'name': hit = term.regex ? term.regex.test(f.name) : f.name.toLowerCase().includes(v); break;
    case 'content': hit = `${f.name} ${f.tag}`.toLowerCase().includes(v); break;
    default: hit = term.regex ? term.regex.test(f.name) || term.regex.test(f.name.replace(/\.[^.]+$/, '')) : `${f.name} ${f.location} ${f.tag}`.toLowerCase().includes(v);
  }
  return term.neg ? !hit : hit;
}
function explorerMatchesSearch(f) {
  const parsed = parseSearch(query);
  if (!parsed.clauses.length) return true;
  return parsed.clauses.some(clause => clause.every(term => termMatches(term, f)));
}
function queryChipsMarkup() {
  const parsed = parseSearch(query);
  if (!parsed.tokens.length) return '';
  const labels = {ext:'Type',type:'Kind',size:'Size',modified:'Modified',date:'Modified',tag:'Tag',in:'In',path:'In',name:'Name',content:'Contains',text:'Text'};
  const chips = parsed.tokens.map((t, i) => {
    if (/^(and|or|not)$/i.test(t.text)) return `<span class="query-op">${esc(t.text.toUpperCase())}</span>`;
    const m = /^([a-z]+):(.*)$/i.exec(t.text);
    const field = m && labels[m[1].toLowerCase()] ? labels[m[1].toLowerCase()] : 'Text';
    const value = (m && labels[m[1].toLowerCase()] ? m[2] : t.text).replace(/^"(.*)"$/, '$1');
    return `<span class="query-chip ${t.neg ? 'neg' : ''}"><small>${t.neg ? 'Not ' : ''}${esc(field)}</small>${esc(value)}<button type="button" data-action="query-remove:${i}" aria-label="Remove ${esc(t.raw)} from the search">${icon('close')}</button></span>`;
  }).join('');
  const contentNote = parsed.clauses.flat().some(t => t.field === 'content') ? `<p class="query-note">${icon('info')} Content search needs the opt-in content index. The sample matches names and tags only.</p>` : '';
  const errors = parsed.errors.map(e => `<p class="query-note warn" role="alert">${icon('warning')} ${esc(e)}</p>`).join('');
  return `<div class="query-chips" aria-label="Active search terms">${chips}<button type="button" class="query-clear" data-action="clear-search">Clear all</button></div>${errors}${contentNote}`;
}
function searchSyntaxHelp() {
  const rows = [['report','Name, location or tag contains “report”'],['"brand guide"','Exact phrase'],['*.fig  /v0\\d/','Wildcards or a bounded regular expression'],['ext:pdf,md','File extension, comma for several'],['type:image','image, document, code, archive, video, folder, font'],['size:>10MB  size:<=1GB','Size in B, KB, MB, GB or TB (1 KB = 1024 bytes)'],['modified:today  modified:>=2026-12-01','today, yesterday, week, month or a local date'],['tag:review  in:Development','Tag or location'],['A OR B  -draft  NOT draft','Either term, or exclude a term. Terms are AND by default.']];
  return `<details class="syntax-help"><summary>${icon('info')} Search syntax</summary><dl>${rows.map(([k,v]) => `<dt><code>${esc(k)}</code></dt><dd>${esc(v)}</dd>`).join('')}</dl><p class="muted">Dates use this device’s time zone. Content terms require the opt-in local content index.</p></details>`;
}
function highlightSearchResults() {
  const terms = parseSearch(query).clauses.flat().filter(t => !t.neg && ['text','name'].includes(t.field) && !t.regex && t.value.length > 1).map(t => t.value.toLowerCase());
  if (!terms.length) return;
  $$('.workspace [data-explorer-list] [data-preview]').forEach(el => {
    const target = el.matches('.file-card') ? $('.card-name', el) : el;
    if (!target || target.querySelector('mark')) return;
    const text = target.textContent;
    const lower = text.toLowerCase();
    const ranges = [];
    terms.forEach(term => { let at = lower.indexOf(term); while (at >= 0) { ranges.push([at, at + term.length]); at = lower.indexOf(term, at + term.length); } });
    if (!ranges.length) return;
    ranges.sort((a, b) => a[0] - b[0]);
    let out = '', pos = 0;
    ranges.forEach(([a, b]) => { if (a < pos) return; out += esc(text.slice(pos, a)) + `<mark>${esc(text.slice(a, b))}</mark>`; pos = b; });
    target.innerHTML = out + esc(text.slice(pos));
  });
}


/* ---------- command palette: recent actions, quick folder switcher, fuzzy match ---------- */
function fuzzyScore(text, q) {
  if (!q) return {score:1, marks:[]};
  const t = text.toLowerCase(), needle = q.toLowerCase().trim();
  const direct = t.indexOf(needle);
  if (direct >= 0) return {score:100 - direct + (direct === 0 ? 50 : 0), marks:[...Array(needle.length).keys()].map(i => i + direct)};
  const marks = [];
  let at = 0;
  for (const ch of needle.replace(/\s+/g, '')) { at = t.indexOf(ch, at); if (at < 0) return null; marks.push(at++); }
  const spread = marks.at(-1) - marks[0];
  return {score:Math.max(1, 40 - spread), marks};
}
function markText(text, marks) {
  const set = new Set(marks);
  return [...text].map((ch, i) => set.has(i) ? `<mark>${esc(ch)}</mark>` : esc(ch)).join('');
}
function paletteEntries() {
  const views = VIEW_MODES.map(([id,label,n]) => [`View: ${label}`, 'view:' + id, n]);
  const extra = [['Edit address bar','edit-address','folder'],['Show operation center','toggle-operations','transfer'],['Invert selection','invert-selection','refresh'],['Group by type','group-by:type','collection'],['Group by date modified','group-by:modified','clock'],['Turn off grouping','group-by:none','list'],['Sort by date modified','sort-by:modified','clock'],['Sort by size','sort-by:size','list'],['Sort by name','sort-by:name','list'],['Keyboard shortcuts','modal:shortcuts','keyboard'],['Customize file actions','modal:customize-toolbar','settings'],['Layout studio','route:layouts','pane'],['Check for updates','modal:update','refresh'],['Reopen closed tab','tab-reopen','refresh'],['New tab','add-tab','plus'],['Show or hide inspector','toggle-inspector','pane'],['Collapse or expand sidebar','sidebar-collapse','pane']];
  const routes = navGroups.flatMap(g => g[1]).map(([id,label,n]) => [`Open ${label}`, 'route:' + id, n]);
  const seen = new Set();
  return [...commands, ...extra, ...routes, ...views].filter(c => { if (seen.has(c[1])) return false; seen.add(c[1]); return true; });
}
function paletteHint(action) {
  const command = RIVET_COMMANDS.find(c => c[3] === action);
  return command ? bindingFor(command[0]) : '';
}
function explorerRenderCommands(q) {
  const results = $('#command-results');
  if (!results) return;
  const query = q.trim();
  const row = (label, action, n, marks, i, detail = '') => `<button class="command-item" data-action="${esc(action)}" data-label="${esc(label)}" data-icon="${esc(n)}" style="--i:${i}">${icon(n)}<span class="grow"><span class="cmd-label">${marks ? markText(label, marks) : esc(label)}</span>${detail ? `<small>${esc(detail)}</small>` : ''}</span>${paletteHint(action) ? `<kbd>${esc(paletteHint(action))}</kbd>` : ''}</button>`;
  let html = '', i = 0;
  if (!query) {
    const recent = (prefs.recentCommands || []).slice(0, 5);
    if (recent.length) html += `<div class="palette-group">Recent</div>` + recent.map(r => row(r.label, r.action, r.icon, null, i++)).join('');
    html += `<div class="palette-group">Go to</div>` + quickAccess().slice(0, 4).map(([name]) => row(name, 'folder:' + name, 'folder', null, i++, fullPath(name))).join('');
    html += `<div class="palette-group">Commands</div>` + paletteEntries().slice(0, 10).map(c => row(c[0], c[1], c[2], null, i++)).join('');
  } else {
    const places = addressCatalog().map(e => ({e, m:fuzzyScore(e.label, query) || fuzzyScore(e.detail || '', query)})).filter(x => x.m).sort((a, b) => b.m.score - a.m.score).slice(0, 5);
    const actions = paletteEntries().map(c => ({c, m:fuzzyScore(c[0], query)})).filter(x => x.m).sort((a, b) => b.m.score - a.m.score).slice(0, 12);
    if (actions.length) html += `<div class="palette-group">Commands</div>` + actions.map(({c, m}) => row(c[0], c[1], c[2], m.marks, i++)).join('');
    if (places.length) html += `<div class="palette-group">Locations</div>` + places.map(({e}) => row(e.label, e.route ? 'route:' + e.route : 'folder:' + e.open, e.kind || 'folder', fuzzyScore(e.label, query)?.marks, i++, e.detail)).join('');
    if (!html) html = '<div class="empty-state" style="min-height:120px"><h3>No matching command or place</h3><p>Try a tool, an action or a folder name.</p></div>';
  }
  results.innerHTML = html;
}
function rememberCommand(button) {
  const entry = {label:button.dataset.label, action:button.dataset.action, icon:button.dataset.icon || 'chevron'};
  if (!entry.label || !entry.action) return;
  prefs.recentCommands = [entry, ...(prefs.recentCommands || []).filter(r => r.action !== entry.action)].slice(0, 5);
  try { localStorage.setItem('rivet-design-preferences', JSON.stringify(prefs)); } catch {}
}

/* ---------- toasts ---------- */
function explorerToast(message, n = 'check', action = null, options = {}) {
  const host = $('#toasts');
  const el = document.createElement('div');
  el.className = 'toast';
  el.setAttribute('role', options.urgent ? 'alert' : 'status');
  const actions = [...(action ? [[action, options.action || 'undo']] : []), ...(options.actions || [])];
  el.innerHTML = `${icon(n)}<span class="toast-text">${esc(message)}</span>${actions.map(([label, act]) => `<button class="btn small" data-action="${esc(act)}">${esc(label)}</button>`).join('')}<button class="icon-button" aria-label="Dismiss notification" data-dismiss-toast>${icon('close')}</button>`;
  host.append(el);
  while (host.children.length > 3) host.firstElementChild.remove();
  $('#announcer').textContent = message;
  const dismiss = () => {
    if (!el.isConnected || el.classList.contains('leaving')) return;
    if (motionAllowed()) { el.classList.add('leaving'); setTimeout(() => el.remove(), 220); }
    else el.remove();
  };
  el.querySelector('[data-dismiss-toast]').onclick = dismiss;
  $$('[data-action]', el).forEach(b => b.addEventListener('click', () => setTimeout(dismiss, 0)));
  let timer;
  const arm = () => { clearTimeout(timer); timer = setTimeout(() => { if (!el.matches(':hover') && !el.contains(document.activeElement)) dismiss(); else arm(); }, options.duration || 6500); };
  el.addEventListener('pointerleave', arm);
  el.addEventListener('focusout', arm);
  arm();
  return el;
}

/* ---------- render decoration ---------- */
function decorateExplorerShell() {
  $('.sidebar .pin-group')?.remove();
  $('.sidebar .disk-mini')?.remove();
  const workspace = $('.workspace');
  if (workspace && !$('.statusbar', workspace)) workspace.insertAdjacentHTML('beforeend', statusBarMarkup());
  decorateBreadcrumbs();
  const header = $('.file-action-bar');
  if (header) header.dataset.view = view;
  if (route === 'search') highlightSearchResults();
  updateStatusBar();
  if (opsOpen) openOpsFlyout(false);
  if (renameSession && !renameSession.host.isConnected) cancelInlineRename();
  addressEditing = false;
}
function syncTabWithRoute() {
  const tab = tabs[activeTab];
  if (!tab || route === 'layouts') return;
  const name = route === 'files' ? folder : routeTitles[route];
  if (tab.route !== route || (route === 'files' && tab.folder !== folder)) Object.assign(tab, {route, name, folder});
}

/* ---------- init ---------- */
function initExplorerShell() {
  Object.assign(routeTitles, {devices:'This PC'});
  RIVET_COMMANDS.find(c => c[0] === 'location')[3] = 'edit-address';
  RIVET_COMMANDS.push(
    ['address','Edit address (alternate)','Alt+D','edit-address','Global'],
    ['newFolder','New folder','Ctrl+Shift+N','modal:new-folder','Files'],
    ['redo','Redo','Ctrl+Y','redo','Files'],
    ['permanentDelete','Delete permanently','Shift+Delete','modal:permanent-delete','Files'],
    ['properties','Properties','Alt+Enter','modal:properties','Files'],
    ['invert','Invert selection','Ctrl+I','invert-selection','Files'],
    ['inspector','Show or hide inspector','Alt+P','toggle-inspector','Files'],
    ['operations','Operation center','Ctrl+J','toggle-operations','Global'],
    ...VIEW_MODES.map(([id,label,,command], i) => [command, `${label} view`, `Ctrl+Shift+${[1,2,3,4,5,6,7,8][i]}`, 'view:' + id, 'Files'])
  );
  if (prefs.sortKey) { explorerSortByName = true; sortAsc = prefs.sortAsc !== false; }

  const baseEventBinding = eventBinding;
  eventBinding = function (e) {
    const digit = /^Digit(\d)$/.exec(e.code || '');
    if (digit && e.shiftKey && (e.ctrlKey || e.altKey)) {
      const parts = [];
      if (e.ctrlKey) parts.push('Ctrl'); if (e.altKey) parts.push('Alt'); parts.push('Shift'); if (e.metaKey) parts.push('Meta');
      parts.push(digit[1]);
      return parts.join('+');
    }
    return baseEventBinding(e);
  };

  navMarkup = explorerNavMarkup;
  renderCommands = explorerRenderCommands;
  dock = () => '';
  toast = explorerToast;
  matchesSearch = explorerMatchesSearch;

  const baseSort = sortExplorerItems;
  sortExplorerItems = function (items) {
    const key = groupKey();
    const sortKey = explorerSortByName || prefs.sortKey ? (prefs.sortKey || 'name') : '';
    if (!key && !sortKey) return baseSort(items);
    const dir = sortAsc ? 1 : -1;
    return [...items].sort((a, b) => {
      if (key) { const ga = groupOf(a, key), gb = groupOf(b, key); const g = ga[0] - gb[0] || explorerNameOrder.compare(ga[1], gb[1]); if (g) return g; }
      const folders = (b.ext === 'DIR') - (a.ext === 'DIR');
      if (folders) return folders;
      return (sortKey ? compareFiles(sortKey, a, b) * dir : 0) || explorerNameOrder.compare(a.name, b.name);
    });
  };

  const baseJobCard = jobCard;
  jobCard = function (job) {
    const html = baseJobCard(job);
    if (job.state !== 'Completed') return html;
    return html
      .replace(`<p class="source">${esc(job.kind)} · `, `<p class="source">${job.kind === 'Downloading' ? 'Downloaded' : 'Finished'} · `)
      .replace(/<button[^>]*data-action="pause:\d+"[\s\S]*?<\/button>/, ib('folder', 'folder:Downloads', 'Show in folder'));
  };

  const baseTable = table;
  table = function (items, compact = false, live = explorerFileRoute()) {
    let html = baseTable(items, compact, live);
    if (!live) return html;
    html = decorateTableHead(html, compact);
    return decorateTableRows(html, items, compact);
  };
  const baseFileView = fileView;
  fileView = function (items, live = explorerFileRoute()) {
    if (view === 'list' || !VIEW_MODES.some(v => v[0] === view)) return table(items, false, live);
    if (!live) return baseFileView(items, live);
    const key = groupKey();
    const counts = key ? groupCounts(items) : null;
    let last = null;
    const cards = items.map(f => {
      let head = '';
      if (key) { const label = groupOf(f, key)[1]; if (label !== last) head = groupHead(label, counts.get(label)); last = label; }
      return head + cardMarkup(f, view, live);
    }).join('');
    return `<div class="file-grid view-${view} ${key ? 'grouped' : ''}" data-explorer-list data-view="${view}" role="group" aria-label="${esc(viewLabel())}">${cards}</div>`;
  };

  const baseRefresh = refreshExplorerViews;
  refreshExplorerViews = function () {
    if (groupKey() && !(explorerDragActive || $('#modal').open || $('.context-menu') || renameSession)) {
      explorerRefreshPending = false;
      saveExplorerSelection();
      render();
      return;
    }
    baseRefresh();
    updateStatusBar();
  };
  const baseSelectionUpdate = updateExplorerSelection;
  updateExplorerSelection = function () { baseSelectionUpdate(); updateStatusBar(); };
  const baseClipboardView = updateClipboardView;
  updateClipboardView = function () { baseClipboardView(); updateStatusBar(); };

  let compactHeading = false;
  const baseHeading = heading;
  heading = function (title, sub, actions = '', eyebrow = '') {
    if (!compactHeading) return baseHeading(title, sub, actions, eyebrow);
    const here = currentLocation();
    const crumb = fullPath(here);
    // The title is the folder's own name; the line under it is always the real full path, never a slogan.
    const name = here === 'All files' ? title : esc(locationName(here));
    const detail = here === 'All files' ? sub : crumb;
    return `<div class="folder-head"><div class="folder-head-title"><span class="folder-head-glyph" aria-hidden="true">${icon(/^[A-Z]:\\$/.test(here) ? 'storage' : 'folder')}</span><div class="grow"><h1>${name}</h1><p title="${esc(detail)}">${esc(detail)}</p></div></div><div class="heading-actions">${actions}</div></div>`;
  };
  const baseFiles = filesScreen;
  filesScreen = function () {
    compactHeading = true;
    let html;
    try { html = baseFiles(); } finally { compactHeading = false; }
    return html.replace(/<div class="explorer-note">[\s\S]*?<\/div>/, '').replace(/<div class="table-footer">[\s\S]*?<\/div>/, '');
  };
  const baseHome = homeScreen;
  homeScreen = function () { return baseHome().replace(/<div class="table-footer">[\s\S]*?<\/div>/, ''); };
  const baseSearch = searchScreen;
  searchScreen = function () {
    const count = files.filter(explorerMatchesSearch).length;
    return baseSearch()
      .replace('placeholder="Try ext:pdf, size:>1GB, or a filename"', 'placeholder="Try ext:pdf modified:week, size:>10MB, or tag:review OR -draft"')
      .replace(/(<\/form>)/, `$1${queryChipsMarkup()}`)
      .replace(/<h2>\d+ results/, `<h2>${count} ${count === 1 ? 'result' : 'results'}`)
      .replace(/(<div class="note safe"[^>]*>)/, `${searchSyntaxHelp()}$1`);
  };

  const baseShellMenu = shellMenu;
  shellMenu = function (branch = 'root', anchor) {
    if (branch === 'view') { optionMenu('view', viewMenuItems(), anchor); return; }
    if (branch === 'sort') { optionMenu('sort', sortMenuItems(), anchor); return; }
    if (branch === 'group') { optionMenu('group', groupMenuItems(), anchor); return; }
    baseShellMenu(branch, anchor);
  };
  const baseContext = showExplorerMenu;
  showExplorerMenu = function (type, anchor, branch = 'root') {
    const sub = {view:viewMenuItems().filter(i => !/^shell-menu:/.test(i[1] || '')), sort:sortMenuItems().map(i => i[1] === 'shell-menu:group' ? ['Group by','ctx-branch:group','collection'] : i), group:groupMenuItems()}[branch];
    if (sub) {
      contextBranch = branch;
      const items = [['Back','ctx-back','back'], ...sub.filter((item, i, all) => !(item[0] === '-' && (i === 0 || all[i - 1][0] === '-' || i === all.length - 1)))];
      const keepInvoker = menuInvoker;
      menu(items, anchor || $('.context-menu') || $('#main'));
      const panel = $('.context-menu');
      panel.classList.add('explorer-context');
      decorateOptionButtons(panel, items);
      const bounds = panel.getBoundingClientRect();
      panel.style.left = Math.max(12, Math.min(parseFloat(panel.style.left), innerWidth - bounds.width - 12)) + 'px';
      panel.style.top = Math.max(12, Math.min(parseFloat(panel.style.top), innerHeight - bounds.height - 12)) + 'px';
      if (keepInvoker) menuInvoker = keepInvoker;
      return;
    }
    baseContext(type, anchor, branch);
    if (type === 'background' && branch === 'root') {
      const panel = $('.context-menu');
      const sortButton = $('[data-action="sort"]', panel);
      if (sortButton) { sortButton.dataset.action = 'ctx-branch:sort'; $('span', sortButton).textContent = 'Sort by'; }
      const groupButton = $('[data-action="group-design"]', panel);
      if (groupButton) { groupButton.dataset.action = 'ctx-branch:group'; $('span', groupButton).textContent = 'Group by'; }
      const refresh = $('[data-action="refresh-view"]', panel);
      refresh?.insertAdjacentHTML('afterend', `<button data-action="select-all">${icon('check')}<span>Select all</span><kbd>${esc(bindingFor('selectAll'))}</kbd></button><button data-action="invert-selection">${icon('refresh')}<span>Invert selection</span><kbd>${esc(bindingFor('invert'))}</kbd></button>`);
      decorateOptionButtons(panel, []);
    }
    if ((type === 'folder' || files.find(f => f.id === selected)?.ext === 'DIR') && branch === 'root') {
      const panel = $('.context-menu');
      const pin = $('[data-action="pin-design"]', panel);
      const target = pinTarget();
      if (pin && target && quickAccess().some(([n]) => n === target)) $('span', pin).textContent = 'Unpin from Quick access';
    }
    if (type === 'tab' && branch === 'root') {
      const panel = $('.context-menu');
      $('[data-action="tab-close-context"]', panel)?.insertAdjacentHTML('afterend', `<button data-action="tab-close-others">${icon('close')}<span>Close other tabs</span></button>`);
    }
  };

  const baseHandle = handleAction;
  handleAction = function (action, trigger, event = {}) {
    const [kind, ...rest] = String(action).split(':');
    const value = rest.join(':');
    switch (kind) {
      case 'edit-address': enterAddressEdit(); return;
      case 'toggle-operations': if (opsOpen) closeOpsFlyout(true); else openOpsFlyout(); return;
      case 'view': if (VIEW_MODES.some(v => v[0] === value)) { closeMenu(); setViewMode(value); return; } break;
      case 'sort-by': closeMenu(); sortBy(value); return;
      case 'sort-dir': closeMenu(); prefs.sortKey ??= 'name'; explorerSortByName = true; sortAsc = value === 'asc'; prefs.sortAsc = sortAsc; savePrefs(); animateLayout(() => render()); return;
      case 'sort': if (trigger?.closest?.('.file-action-bar')) { shellMenu('sort', trigger); return; } closeMenu(); sortBy('name'); return;
      case 'group-by': closeMenu(); groupBy(value); return;
      case 'group-design': closeMenu(); groupBy(prefs.groupBy === 'type' ? 'none' : 'type'); return;
      case 'query-remove': {
        const tokens = tokenizeQuery(query);
        tokens.splice(Number(value), 1);
        query = tokens.map(t => t.raw).join(' ').replace(/^\s*(and|or)\s+|\s+(and|or|not)\s*$/gi, '').trim();
        render();
        $('#page-query')?.focus({preventScroll:true});
        return;
      }
      case 'invert-selection': {
        if (!explorerFileRoute()) return;
        closeMenu();
        const ids = explorerItems().map(f => f.id).filter(id => !selectedIds.has(id));
        selectedIds = new Set(ids);
        selected = ids[0] ?? null;
        selectionAnchor = selected;
        updateExplorerSelection();
        refreshExplorerInspector();
        saveExplorerSelection();
        $('#announcer').textContent = `${ids.length} selected.`;
        return;
      }
      case 'modal':
        if (value === 'rename' && explorerFileRoute() && route !== 'recycle' && selectedIds.size === 1 && !$('#modal').open) {
          closeMenu();
          if (startInlineRename([...selectedIds][0])) return;
        }
        break;
      case 'undo': if (editHistory.undo.length && editHistory.undo.at(-1).at > lastRecycleAt) { undoEdit(); return; } break;
      case 'undo-rename': undoEdit(); return;
      case 'redo': redoEdit(); return;
      case 'folder': {
        const saved = prefs.folderViews?.[value];
        if (saved && VIEW_MODES.some(v => v[0] === saved)) view = saved;
        break;
      }
      case 'close-tab': {
        const node = $(`[data-tab="${value}"]`);
        if (node && motionAllowed() && tabs.length > 1 && !node.classList.contains('tab-closing')) {
          node.classList.add('tab-closing');
          setTimeout(() => baseHandle(action, trigger, event), 150);
          return;
        }
        break;
      }
      case 'sidebar-collapse': {
        const before = $('.sidebar')?.getBoundingClientRect().width;
        baseHandle(action, trigger, event);
        const shell = $('.app-shell');
        if (!shell || !before || !motionAllowed() || innerWidth <= 760) return;
        shell.style.gridTemplateColumns = `${before}px minmax(0,1fr)`;
        void shell.offsetWidth;
        shell.classList.add('sidebar-animating');
        shell.style.gridTemplateColumns = '';
        setTimeout(() => shell.classList.remove('sidebar-animating'), 360);
        return;
      }
      case 'add-tab': baseHandle(action, trigger, event); $$('.titlebar [data-tab]').at(-1)?.classList.add('tab-new'); return;
    }
    if (kind === 'job-menu') {
      baseHandle(action, trigger, event);
      const job = jobs.find(j => j.id === Number(value));
      const panel = $('.context-menu');
      if (job && panel && job.kind === 'Downloading' && !['Completed','Canceled'].includes(job.state)) {
        panel.insertAdjacentHTML('beforeend', `<div class="rule"></div><button data-action="download-complete:${job.id}">${icon('check')}<span>Show completed state</span></button>`);
      }
      return;
    }
    if (kind === 'download-complete') {
      closeMenu();
      const job = jobs.find(j => j.id === Number(value));
      if (!job) return;
      Object.assign(job, {state:'Completed', progress:100, eta:'Just now', rate:'Saved to Downloads', detail:job.detail.replace(/^[\d.]+ \w+ of /, '')});
      render();
      const path = `${SAMPLE_PROFILE}\\Downloads\\${job.name}`;
      toast(`${job.name} finished downloading. Sample state; nothing was saved.`, 'download', null, {actions:[['Open','modal:open-with'],['Show in folder','folder:Downloads'],['Copy path','copy-text:' + path]], duration:9000});
      return;
    }
    if (kind === 'copy-text') {
      navigator.clipboard?.writeText(value).catch(() => {});
      toast('Path copied.', 'copy');
      return;
    }
    if (action === 'tab-close-others') {
      closeMenu();
      const keep = typeof nativeContextTarget === 'object' && nativeContextTarget ? nativeContextTarget.tabIndex : activeTab;
      const kept = tabs[keep];
      tabs.splice(0, tabs.length, kept);
      activeTab = 0;
      shellSelectTab(0);
      toast('Other tabs closed. Reopen them with ' + (bindingFor('reopenTab') || 'the tab menu') + '.', 'close');
      return;
    }
    return baseHandle(action, trigger, event);
  };

  const baseSubmit = submitModal;
  submitModal = function (data) { if (currentModal === 'delete') lastRecycleAt = Date.now(); return baseSubmit(data); };

  const baseRender = render;
  render = function () {
    syncTabWithRoute();
    if (renameSession) cancelInlineRename();
    const hadInspector = !!$('.main-body > .inspector');
    baseRender();
    decorateExplorerShell();
    if (!hadInspector) $('.main-body > .inspector')?.classList.add('inspector-enter');
  };

  bindExplorerShellEvents();
}

function bindExplorerShellEvents() {
  /* Window capture runs before the document-level handlers, so these gestures win. */
  window.addEventListener('click', event => {
    const commandItem = event.target.closest('#command-results .command-item');
    if (commandItem) rememberCommand(commandItem);
    const pin = event.target.closest('.context-menu [data-action="pin-design"]');
    if (pin) { event.preventDefault(); event.stopImmediatePropagation(); const target = pinTarget(); closeMenu(); togglePin(target); return; }
    const toggle = event.target.closest('[data-nav-toggle]');
    if (toggle) { event.preventDefault(); event.stopImmediatePropagation(); toggleNavSection(toggle.dataset.navToggle); return; }
    const check = event.target.closest('.file-card .card-check');
    if (check) {
      event.preventDefault(); event.stopImmediatePropagation();
      const card = check.closest('[data-preview]');
      activateExplorerPane(explorerTargetPane(card));
      selectExplorerItem(Number(card.dataset.preview), {ctrlKey:true, shiftKey:event.shiftKey});
      updateExplorerSelection(); refreshExplorerInspector(); saveExplorerSelection();
      return;
    }
    const chevron = event.target.closest('[data-crumb-menu]');
    if (chevron) {
      event.preventDefault(); event.stopImmediatePropagation();
      if (menuInvoker === chevron && $('.context-menu')) { closeMenu(true); return; }
      const kids = childFolders(chevron.dataset.crumbMenu);
      const here = route === 'files' ? currentLocation() : null;
      menu(kids.map(k => [k.label, 'folder:' + k.path, k.path === here ? 'check' : /^[A-Z]:\\$/.test(k.path) ? 'storage' : 'folder']), chevron);
      $('.context-menu')?.classList.add('explorer-context', 'crumb-menu');
      chevron.setAttribute('aria-expanded', 'true');
      menuInvoker = chevron;
      return;
    }
    const crumbs = event.target.closest('.folder-breadcrumb');
    if (crumbs && !event.target.closest('a,button')) { event.preventDefault(); event.stopImmediatePropagation(); enterAddressEdit(); return; }
    const option = event.target.closest('#address-list [role=option]');
    if (option) { event.preventDefault(); event.stopImmediatePropagation(); activateAddressItem($('#address-list')._items[Number(option.dataset.addressIndex)]); return; }
    if (opsOpen && !event.target.closest('#ops-flyout,.sb-ops,.context-menu')) closeOpsFlyout();
  }, true);
  window.addEventListener('pointerdown', event => {
    if (addressEditing && !event.target.closest('.address-edit')) exitAddressEdit();
    if (renameSession && !event.target.closest('.inline-rename')) renameSession.input.blur();
  }, true);
  window.addEventListener('contextmenu', event => {
    const drive = event.target.closest('.sidebar [data-tree-drive]');
    if (!drive) return;
    event.preventDefault(); event.stopImmediatePropagation();
    nativeContextTarget = drive.dataset.treeDrive;
    showExplorerMenu('drive', {getBoundingClientRect:() => ({left:event.clientX, bottom:event.clientY})});
    menuInvoker = drive;
  }, true);
  window.addEventListener('auxclick', event => {
    const tab = event.target.closest('.titlebar [data-tab]');
    if (event.button !== 1 || !tab) return;
    event.preventDefault();
    handleAction('close-tab:' + tab.dataset.tab, tab, event);
  });
  window.addEventListener('mousedown', event => { if (event.button === 1 && event.target.closest('.titlebar [data-tab]')) event.preventDefault(); });
  document.addEventListener('dblclick', event => {
    if (event.target.matches('.titlebar')) { event.preventDefault(); handleAction('add-tab', event.target, event); }
  });
  window.addEventListener('wheel', event => {
    if (!(event.ctrlKey || event.metaKey) || !event.target.closest('#main') || !explorerFileRoute() || route === 'recycle') return;
    event.preventDefault();
    const now = performance.now();
    if (now - (window.__rivetZoomAt || 0) < 140) return;
    window.__rivetZoomAt = now;
    cycleZoom(event.deltaY < 0 ? 1 : -1);
  }, {passive:false, capture:true});
  window.addEventListener('scroll', () => { if (renameSession) requestAnimationFrame(positionInlineRename); }, true);
  window.addEventListener('resize', () => { if (renameSession) positionInlineRename(); });

  window.addEventListener('input', event => {
    if (event.target.id === 'address-input') { $('.address-error').hidden = true; renderAddressList(event.target); }
  }, true);
  window.addEventListener('focusin', event => {
    if (event.target.id === 'address-input' && !$('#address-list')._items) renderAddressList(event.target);
  });
  window.addEventListener('focusout', event => {
    if (event.target.id !== 'address-input') return;
    setTimeout(() => { if (addressEditing && !document.activeElement?.closest('.address-edit')) exitAddressEdit(); }, 0);
  });

  window.addEventListener('keydown', event => {
    if (event.isComposing) return;
    if (event.target.id === 'address-input') {
      event.stopImmediatePropagation();
      if (event.key === 'Escape') { event.preventDefault(); exitAddressEdit({restoreFocus:true}); }
      else if (event.key === 'Enter') { event.preventDefault(); submitAddress(); }
      else if (event.key === 'ArrowDown') { event.preventDefault(); if ($('#address-list').hidden) renderAddressList(event.target); moveAddressOption(1); }
      else if (event.key === 'ArrowUp') { event.preventDefault(); moveAddressOption(-1); }
      else if (event.key === 'Tab' && !event.shiftKey && !$('#address-list').hidden) {
        const first = $('#address-list')._items?.[0];
        if (first?.path) { event.preventDefault(); event.target.value = first.path; renderAddressList(event.target); }
      } else if ((event.ctrlKey && event.key.toLowerCase() === 'l') || (event.altKey && event.key.toLowerCase() === 'd')) { event.preventDefault(); event.target.select(); }
      return;
    }
    if (event.key === 'Escape' && opsOpen && !$('.context-menu') && !$('#modal').open) {
      event.preventDefault(); event.stopImmediatePropagation(); closeOpsFlyout(true); return;
    }
    if (event.key === 'F4' && !event.target.matches('input,textarea,select') && !$('#modal').open) {
      event.preventDefault(); event.stopImmediatePropagation(); enterAddressEdit(); return;
    }
    const sidebarItem = event.target.closest('.sidebar .nav-tree button, .sidebar .sidebar-bottom .nav-item');
    if (sidebarItem && ['ArrowDown','ArrowUp','ArrowLeft','ArrowRight','Home','End'].includes(event.key) && !event.altKey && !event.ctrlKey) {
      const list = sidebarFocusables();
      const index = list.indexOf(sidebarItem);
      const section = sidebarItem.closest('.nav-section');
      const toggle = sidebarItem.matches('[data-nav-toggle]') ? sidebarItem : sidebarItem.closest('.nav-section-row')?.querySelector('[data-nav-toggle]');
      if (event.key === 'ArrowDown') list[Math.min(list.length - 1, index + 1)]?.focus();
      else if (event.key === 'ArrowUp') list[Math.max(0, index - 1)]?.focus();
      else if (event.key === 'Home') list[0]?.focus();
      else if (event.key === 'End') list.at(-1)?.focus();
      else if (event.key === 'ArrowRight' && toggle) { if (toggle.getAttribute('aria-expanded') === 'false') toggleNavSection(toggle.dataset.navToggle, true); else list[index + 1]?.focus(); }
      else if (event.key === 'ArrowLeft') {
        if (toggle && toggle.getAttribute('aria-expanded') === 'true') toggleNavSection(toggle.dataset.navToggle, false);
        else if (section && sidebarItem.closest('.nav-section-body')) (section.querySelector('.nav-section-row .nav-item') || section.querySelector('[data-nav-toggle]'))?.focus();
      } else return;
      event.preventDefault(); event.stopImmediatePropagation();
      return;
    }
    if (event.ctrlKey && !event.altKey && !event.target.matches('input,textarea,select') && !$('#modal').open) {
      if (event.key === 'Tab') {
        event.preventDefault(); event.stopImmediatePropagation();
        shellSelectTab((activeTab + (event.shiftKey ? -1 : 1) + tabs.length) % tabs.length);
        return;
      }
      const digit = /^Digit([1-9])$/.exec(event.code || '');
      if (digit && !event.shiftKey) {
        event.preventDefault(); event.stopImmediatePropagation();
        const n = Number(digit[1]);
        shellSelectTab(n === 9 ? tabs.length - 1 : Math.min(n - 1, tabs.length - 1));
        return;
      }
    }
  }, true);

  /* Commands that need no selection on file views. The shared dispatcher skips these. */
  const noSelection = new Set(['newFolder','redo','invert','inspector','operations', ...VIEW_MODES.map(v => v[3])]);
  document.addEventListener('keydown', event => {
    if (event.defaultPrevented || event.isComposing || $('#modal').open || $('.context-menu')) return;
    if (event.target.matches('input,textarea,select,[contenteditable]')) return;
    const binding = normalizeBinding(eventBinding(event));
    if (!binding) return;
    const command = RIVET_COMMANDS.find(c => noSelection.has(c[0]) && bindingFor(c[0]) === binding);
    if (!command || (command[4] === 'Files' && !explorerFileRoute())) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    handleAction(command[3], event.target, event);
  }, true);

  window.addEventListener('hashchange', () => { if (tabs[activeTab] && tabs[activeTab].route !== route) render(); });
}
