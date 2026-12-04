/* Minimal Explorer shell. Each tab keeps its own location and view history. */
function shellSnapshot() {
  return {route, folder, activePane, paneCount, paneLocations:[...paneLocations], view, fileFilter};
}

function shellHistory() {
  return tabs[activeTab].shellHistory ??= {back:[], forward:[], current:null};
}

function shellKey(location) {
  return JSON.stringify([location.route, location.folder, location.paneLocations]);
}

function shellRemember() {
  const next = shellSnapshot();
  const tabHistory = shellHistory();
  if (tabHistory.current && shellKey(next) !== shellKey(tabHistory.current)) {
    tabHistory.back.push(tabHistory.current);
    tabHistory.forward = [];
  }
  tabHistory.current = next;
}

function shellRestore(snapshot) {
  ({route, folder, activePane, paneCount, view, fileFilter} = snapshot);
  paneLocations = [...snapshot.paneLocations];
  selectionNeedsReset = true;
  stateMode = 'normal';
  location.hash = route;
  const tab = tabs[activeTab];
  Object.assign(tab, {name:route === 'files' ? folder : routeTitles[route], route, folder});
  shellHistory().current = shellSnapshot();
  closeMenu();
  render();
  $('#main')?.focus({preventScroll:true});
}

function shellBack() {
  const tabHistory = shellHistory();
  if (!tabHistory.back.length) return;
  tabHistory.forward.push(shellSnapshot());
  shellRestore(tabHistory.back.pop());
}

function shellForward() {
  const tabHistory = shellHistory();
  if (!tabHistory.forward.length) return;
  tabHistory.back.push(shellSnapshot());
  shellRestore(tabHistory.forward.pop());
}

function shellSelectTab(index) {
  const tab = tabs[index];
  if (!tab) return;
  activeTab = index;
  if (tab.shellHistory?.current) {
    shellRestore(tab.shellHistory.current);
    return;
  }
  folder = tab.folder || (tab.route === 'files' ? tab.name : 'Design projects');
  activePane = 0;
  paneLocations = [folder, 'Studio backup', 'Downloads', 'Documents'];
  fileFilter = 'All files';
  navigate(tab.route);
}

function shellUp(){if(route!=='files'){navigate('home');return}const path=currentLocation();if(/^[A-Za-z]:\\/.test(path)){const clean=path.replace(/\\+$/,'');const at=clean.lastIndexOf('\\');if(at<2){navigate('devices');return}openLocation(at===2?clean.slice(0,3):clean.slice(0,at));return}navigate('home')}
function shellTrail(){if(route!=='files')return [{label:'Home',route:'home'},...(route==='home'?[]:[{label:routeTitles[route],route}])];const path=currentLocation();if(/^[A-Za-z]:\\/.test(path)){const drive=path.slice(0,2),parts=path.slice(3).split('\\').filter(Boolean);let prefix=drive+'\\';return [{label:'This PC',route:'devices'},{label:`Local Disk (${drive})`,path:prefix},...parts.map(name=>{prefix=prefix.replace(/\\$/,'')+'\\'+name;return {label:name,path:prefix}})]}return [{label:'Home',route:'home'},{label:path,path}]}
function shellNavigation(){const crumbs=shellTrail();return `<div class="navigation explorer-navigation"><div class="navigation-buttons">${shellNavButton('back','back','Back',!shellHistory().back.length)}${shellNavButton('chevron','forward','Forward',!shellHistory().forward.length)}${shellNavButton('up','up','Up one level',route==='home')}</div><nav class="folder-breadcrumb" aria-label="Breadcrumbs"><ol>${crumbs.map((c,i)=>`<li><a href="#${c.route||'files'}" ${c.path?`data-shell-path="${esc(c.path)}"`:`data-shell-route="${c.route}"`} ${i===crumbs.length-1?'aria-current="page"':''}>${esc(c.label)}</a></li>`).join('')}</ol></nav><form class="search-box" id="global-search"><button type="button" class="search-trigger" data-shell="focus-search" aria-label="Search files">${icon('search')}</button><input id="global-query" type="search" aria-label="Search files" placeholder="Search" value="${esc(route==='search'?query:'')}"></form><button class="icon-button shell-more" data-shell="menu:root" aria-label="More options" aria-haspopup="menu" data-tip="More options">${icon('more')}</button></div>`}
function shellNavButton(n,action,label,disabled){return `<button class="icon-button" data-shell="${action}" aria-label="${label}" data-tip="${label}" ${disabled?'disabled':''}>${icon(n)}</button>`}
function shellMenu(branch='root',anchor){const back=['Back to options','shell-menu:root','back'];const fileViewOpen=['home','files','search'].includes(route);const groups={
  root:[...(fileViewOpen?[['New','shell-menu:new','plus']]:[]),...(fileViewOpen&&selectedIds.size?[['File actions','shell-menu:selection','file']]:[]),...(fileViewOpen?[['View','shell-menu:view','grid'],['Sort by','shell-menu:sort','list']]:[]),...(fileViewOpen&&clipboard?.name?[['Paste','paste','paste']]:[]),['Open terminal','shell-menu:terminal','terminal'],['Workspace','shell-menu:workspace','pane'],['Settings','route:settings','settings']],
  new:[back,['Folder','modal:new-folder','folder'],['Text document','modal:new-file','file'],['Folder template','modal:folder-template','collection'],['Archive','modal:compress','archive']],
  selection:[back,['Open','open-selected','external'],['Open with','modal:open-with','external'],['Quick Look','modal:preview','eye'],['Cut','cut','cut'],['Copy','copy','copy'],['Compress','modal:compress','archive'],['Share','modal:share-file','external'],['Rename','modal:rename','rename'],['Recycle','modal:delete','trash'],['Properties','modal:properties','info']],
  view:[back,['Details','view:list','list'],['Icon grid','view:grid','grid'],['Columns','modal:column-editor','list'],['Show / hide inspector','toggle-inspector','pane'],['Split panes','pane-menu','split']],
  sort:[back,['Name','sort','list'],['Grouping options','group-design','collection']],
  terminal:[back,...['Windows PowerShell','Command Prompt (cmd.exe)','PowerShell 7 (pwsh)','WSL','Git Bash'].map(name=>[name,'choose-terminal:'+name,'terminal'])],
  workspace:[back,['Workspaces','modal:workspaces','pane'],['Layout editor','route:layouts','pane'],['Command palette','palette','search'],['Keyboard shortcuts','modal:shortcuts','keyboard'],['Plugins','route:plugins','plugin'],['Design states','shell-menu:states','collection'],['Help','modal:help','info']],
  states:[back,...['normal','empty','no-results','loading','error','permission','offline','partial','success'].map(state=>[state,'state:'+state,'info'])]
};menu(groups[branch]||groups.root,anchor||$('.shell-more'));const panel=$('.context-menu');panel.classList.add('explorer-context','shell-options');panel.dataset.shellBranch=branch;$$('[data-action^="shell-menu:"]',panel).filter(el=>el.dataset.action!=='shell-menu:root').forEach(el=>{el.setAttribute('aria-haspopup','menu');el.innerHTML+='<span class="submenu-arrow" aria-hidden="true">›</span>'});const r=panel.getBoundingClientRect();panel.style.left=Math.max(12,Math.min(parseFloat(panel.style.left),innerWidth-r.width-12))+'px';panel.style.top=Math.max(12,Math.min(parseFloat(panel.style.top),innerHeight-r.height-12))+'px';menuInvoker=$('.shell-more')}
function initMinimalShell(){routeTitles.layouts='Layout editor';const previous=render;render=function(){shellRemember();previous()};document.addEventListener('click',e=>{const ancestor=e.target.closest('[data-shell-path],[data-shell-route]');if(ancestor){e.preventDefault();e.stopImmediatePropagation();closeMenu();if(ancestor.dataset.shellPath)openLocation(ancestor.dataset.shellPath);else navigate(ancestor.dataset.shellRoute);return}const button=e.target.closest('[data-shell]');if(!button)return;e.preventDefault();e.stopImmediatePropagation();const action=button.dataset.shell;if(action==='back')shellBack();else if(action==='forward')shellForward();else if(action==='up')shellUp();else if(action==='focus-search')$('#global-query').focus();else if(action.startsWith('menu:'))shellMenu(action.slice(5),button)},true);document.addEventListener('keydown',e=>{if($('#modal').open||e.isComposing)return;const panel=$('.shell-options');if(panel){if(e.key==='ArrowRight'&&document.activeElement.dataset.action?.startsWith('shell-menu:')){e.preventDefault();e.stopImmediatePropagation();shellMenu(document.activeElement.dataset.action.slice(11),document.activeElement)}else if(e.key==='ArrowLeft'&&panel.dataset.shellBranch!=='root'){e.preventDefault();e.stopImmediatePropagation();shellMenu('root')}return}if(e.altKey&&e.key==='ArrowLeft'){e.preventDefault();e.stopImmediatePropagation();shellBack()}else if(e.altKey&&e.key==='ArrowRight'){e.preventDefault();e.stopImmediatePropagation();shellForward()}else if(e.altKey&&e.key==='ArrowUp'){e.preventDefault();e.stopImmediatePropagation();shellUp()}},true)}
