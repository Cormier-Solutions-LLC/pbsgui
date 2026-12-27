const {test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
function page(){
 const elements=new Map(),ready=[];
 function element(id=''){const classes=new Set();return {id,value:'',checked:false,disabled:false,children:[],attributes:{},events:{},selectedOptions:[{textContent:'Service account'}],classList:{toggle(name,on){on?classes.add(name):classes.delete(name);},contains(name){return classes.has(name);}},append(...nodes){this.children.push(...nodes);},replaceChildren(...nodes){this.children=nodes;},setAttribute(name,value){this.attributes[name]=value;},checkValidity(){return true;},reportValidity(){},focus(){},addEventListener(name,handler){this.events[name]=handler;},contains(target){return ['sqlc-name','sqlc-server','sqlc-port'].includes(target.id);}};}
 const el=id=>{if(!elements.has(id))elements.set(id,element(id));return elements.get(id);};
 const context={window:{addEventListener(name,handler){if(name==='DOMContentLoaded')ready.push(handler);},SqlNative:{fields:()=>({staging:(el('sqln-enabled').checked||el('sqln-fallback').checked)?{sql_path:el('sqln-sqlpath').value,read_path:el('sqln-readpath').value,databases:el('sqln-databases').value.split('\n').filter(Boolean),writer_identities:[],log_backups:false}:null,replicas:[]})}},document:{getElementById:el,createElement:()=>element()}};
 el('sqln-vdi').checked=true;el('sqlc-name').value='Production';el('sqlc-server').value='DB01';
 vm.runInNewContext(fs.readFileSync(require.resolve('../sql-connection-wizard.js'),'utf8'),context);ready.forEach(fn=>fn());
 return {el,wizard:context.window.SqlConnectionWizard,next:()=>el('sqlw-next').onclick(),back:()=>el('sqlw-back').onclick(),step:()=>el('sqlw-progress').children.findIndex(button=>button.attributes['aria-current']==='step')};
}
test('connection validation prevents advancing, without sending any server requests',()=>{
 const p=page();p.el('sqlc-server').value='';p.next();assert.equal(p.step(),0);assert.match(p.el('sqlw-error').textContent,/connection name and SQL server/);
 p.el('sqlc-server').value='DB01';p.next();assert.equal(p.step(),1);
});
test('VDI defaults to three steps and skips staging credentials and retain values when going back',()=>{
 const p=page();p.next();p.next();assert.equal(p.step(),2);assert.equal(p.el('sqlc-save').disabled,false);
 p.back();assert.equal(p.step(),1);p.back();assert.equal(p.step(),0);assert.equal(p.el('sqlc-server').value,'DB01');
});
test('Backup Options inserts Staging before replica settings and validates its paths when leaving Staging',()=>{
 const p=page();p.next();assert.equal(p.el('sqlw-progress').children[1].textContent,'2. Backup Options');
 p.el('sqln-vdi').checked=false;p.el('sqln-enabled').checked=true;p.wizard.optionsChanged();
 assert.deepEqual(p.el('sqlw-progress').children.map(b=>b.textContent),['1. Connection','2. Backup Options','3. Staging','4. Replicas & readiness','5. Review & save']);
 assert.equal(p.el('sqln-fields').classList.contains('hidden'),true);
 p.next();assert.equal(p.step(),2);assert.equal(p.el('sqlw-staging').classList.contains('hidden'),false);
 p.next();assert.equal(p.step(),2);assert.match(p.el('sqlw-error').textContent,/staging paths/);
 p.el('sqln-sqlpath').value='\\DB01\Backups$';p.el('sqln-readpath').value='D:\Backups';p.next();assert.equal(p.step(),3);assert.equal(p.el('sqlw-replicas').classList.contains('hidden'),false);
 p.next();assert.equal(p.step(),4);assert.equal(p.el('sqlc-save').disabled,true);assert.match(p.el('sqlw-error').textContent,/at least one backup database/);
 p.back();p.el('sqln-databases').value='Orders';p.next();assert.equal(p.el('sqlc-save').disabled,false);
 assert.ok(p.el('sqlw-summary').children.some(node=>node.textContent==='Orders'));
});

test('excessive privileges insert Credential Setup directly after Connection before choosing a backup method',()=>{
 const p=page();
 p.wizard.connectionTesting(true);p.next();assert.equal(p.step(),0);assert.equal(p.el('sqlw-next').disabled,true);
 p.wizard.connectionChecks([{name:'Excessive SQL privileges',status:'warn'}]);
 p.wizard.connectionTesting(false);
 assert.deepEqual(p.el('sqlw-progress').children.map(b=>b.textContent),['1. Connection','2. Credential Setup','3. Backup Options','4. Review & save']);
 p.next();assert.equal(p.el('sqlw-credential-setup').classList.contains('hidden'),false);
 assert.equal(p.el('sqln-fields').classList.contains('hidden'),true);
 p.el('sqln-databases').value='Orders';p.next();assert.equal(p.step(),2);
 p.el('sqln-enabled').checked=true;p.wizard.optionsChanged();p.next();
 assert.equal(p.step(),3);assert.equal(p.el('sqlw-staging-scope').classList.contains('hidden'),true);
 assert.equal(p.el('sqln-databases').value,'Orders');
 p.back();p.back();p.back();
 p.wizard.connectionChecks([{name:'Runtime SQL privileges',status:'ok'}]);
 assert.equal(p.el('sqlw-progress').children[1].textContent,'2. Backup Options');
});

test('VIEW SERVER STATE alone leaves the extra step off while manual setup stays available',()=>{
 const p=page();
 p.wizard.connectionChecks([{name:'Runtime SQL privileges',status:'ok',detail:'VIEW SERVER STATE granted'}]);
 assert.equal(p.el('sqlw-progress').children[1].textContent,'2. Backup Options');
 p.el('sqlw-setup-credentials').onclick();
 assert.equal(p.el('sqlw-progress').children[p.step()].textContent,'2. Credential Setup');
 p.wizard.reset();
 assert.equal(p.el('sqlw-progress').children[1].textContent,'2. Backup Options');
});

test('VDI fallback adds Staging, preserves values across toggles and invalidates downstream progress',()=>{
 const p=page();p.next();p.el('sqln-fallback').checked=true;p.wizard.optionsChanged();
 assert.equal(p.el('sqln-vdi').checked,true);assert.equal(p.el('sqlw-progress').children.length,5);
 assert.equal(p.el('sqln-fields').classList.contains('hidden'),true);
 p.next();p.el('sqln-sqlpath').value='C:\Staging';p.el('sqln-readpath').value='C:\Staging';p.el('sqln-databases').value='Orders';
 p.next();p.next();assert.equal(p.step(),4);
 assert.ok(p.el('sqlw-summary').children.some(node=>node.textContent==='VDI'));
 p.el('sqlw-progress').children[1].onclick();p.el('sqln-fallback').checked=false;p.wizard.optionsChanged();
 assert.equal(p.el('sqlw-progress').children.length,3);assert.equal(p.el('sqlw-progress').children[2].textContent,'3. Review & save');
 assert.equal(p.el('sqlw-progress').children[2].disabled,true);p.next();assert.equal(p.step(),2);assert.equal(p.el('sqlc-save').disabled,false);
 p.back();p.el('sqln-fallback').checked=true;p.wizard.optionsChanged();p.next();
 assert.equal(p.step(),2);assert.equal(p.el('sqln-sqlpath').value,'C:\Staging');assert.equal(p.el('sqln-databases').value,'Orders');
 assert.equal(p.el('sqlw-progress').children[4].disabled,true);
});

test('Enter advances the wizard instead of submitting a connection before review',()=>{
 const p=page();let prevented=false,stopped=false;
 p.el('sqlc-form').events.submit({preventDefault(){prevented=true;},stopImmediatePropagation(){stopped=true;}});
 assert.equal(p.step(),1);assert.equal(prevented,true);assert.equal(stopped,true);
 p.next();prevented=stopped=false;p.el('sqlc-form').events.submit({preventDefault(){prevented=true;},stopImmediatePropagation(){stopped=true;}});
 assert.equal(prevented,false);assert.equal(stopped,false);
});
test('returning to a prior step never resets entered staging data, while a new editor resets progress',()=>{
 const p=page();p.next();p.el('sqln-enabled').checked=true;p.wizard.optionsChanged();p.el('sqln-sqlpath').value='C:\\Staging';p.el('sqln-readpath').value='C:\\Staging';p.next();p.back();
 assert.equal(p.el('sqln-sqlpath').value,'C:\\Staging');p.wizard.reset();assert.equal(p.step(),0);assert.equal(p.el('sqlw-progress').children[3].disabled,true);
});
