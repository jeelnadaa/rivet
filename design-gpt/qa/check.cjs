const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm'),assert=require('node:assert/strict');
const root=path.resolve(__dirname,'..');
for(const file of ['app.js','catalog.js','rivet-ui.js','rivet-layout.js','rivet-interactions.js','shell.js','file-actions.js','server.cjs']){new vm.Script(fs.readFileSync(path.join(root,file),'utf8'),{filename:file});console.log('PASS syntax:',file)}
const html=fs.readFileSync(path.join(root,'index.html'),'utf8');
for(const asset of ['styles.css','rivet.css','catalog.js','rivet-ui.js','rivet-layout.js','rivet-interactions.js','shell.js','file-actions.js','app.js','assets/icon.svg','assets/fonts/FFL.txt','assets/fonts/provenance.json','tools/fetch_satoshi.py'])assert(fs.existsSync(path.join(root,asset)),asset);
assert(html.includes('lang="en"'));assert(html.includes('<dialog'));assert(!/<script[^>]+https?:/.test(html));
console.log('PASS local assets, document language, native dialog, no remote runtime scripts');
