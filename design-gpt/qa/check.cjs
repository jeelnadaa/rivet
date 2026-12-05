const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm'),assert=require('node:assert/strict');
const root=path.resolve(__dirname,'..');
for(const file of ['app.js','catalog.js','rivet-ui.js','rivet-layout.js','rivet-interactions.js','shell.js','file-actions.js','explorer-selection.js','explorer-transfers.js','explorer-layout.js','explorer-shell.js','explorer-input.js','server.cjs']){new vm.Script(fs.readFileSync(path.join(root,file),'utf8'),{filename:file});console.log('PASS syntax:',file)}
const html=fs.readFileSync(path.join(root,'index.html'),'utf8');
for(const asset of ['styles.css','rivet.css','catalog.js','rivet-ui.js','rivet-layout.js','rivet-interactions.js','shell.js','file-actions.js','app.js','assets/icon.svg','assets/fonts/FFL.txt','assets/fonts/provenance.json','tools/fetch_satoshi.py'])assert(fs.existsSync(path.join(root,asset)),asset);
assert(html.includes('lang="en"'));assert(html.includes('<dialog'));assert(!/<script[^>]+https?:/.test(html));
console.log('PASS local assets, document language, native dialog, no remote runtime scripts');

const layout = vm.createContext({RIVET_BLOCKS:{files:[],inspector:[],search:[]}});
vm.runInContext(fs.readFileSync(path.join(root,'rivet-layout.js'),'utf8'), layout);
const placement = vm.runInContext(`
  const blocks = [
    {id:'files',x:0,y:1,w:8,h:4},
    {id:'inspector',x:8,y:1,w:4,h:4},
    {id:'search',x:0,y:0,w:12,h:1},
  ];
  const swap = blockPlacement(blocks, 'files', {}, 'inspector');
  ({
    valid: swap.valid,
    destination: swap.move.x,
    displaced: swap.displaced.x,
    original: blocks[0].x,
    tooShort: blockPlacement(blocks, 'files', {}, 'search').valid,
    collision: blockPlacement(blocks, 'files', {x:4}).valid,
  });
`, layout);
assert.equal(placement.valid,true);
assert.equal(placement.destination,8);
assert.equal(placement.displaced,0);
assert.equal(placement.original,0);
assert.equal(placement.tooShort,false);
assert.equal(placement.collision,false);
console.log('PASS layout preview matches committed swap geometry and rejects invalid footprints');
