const {test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
async function page(role='admin',protocol='https:'){
 const nodes=new Map(),events={},calls=[],storage=new Map();let poll,opened=false,onClose,loads=0;
 class Element{
  constructor(tag='div'){this.tagName=tag;this.children=[];this.value='';this.checked=false;this.hidden=false;this.flags=new Set();this.classList={add:n=>this.flags.add(n),remove:n=>this.flags.delete(n),contains:n=>this.flags.has(n),toggle:(n,on)=>on?this.flags.add(n):this.flags.delete(n)};}
  set innerHTML(html){for(const match of html.matchAll(/<(\w+)[^>]*\bid="([^"]+)"[^>]*>/g)){const node=new Element(match[1]),value=match[0].match(/value="([^"]*)"/);if(value)node.value=value[1];nodes.set(match[2],node);}}
  setAttribute(name,value){this[name]=value;}
  append(...items){this.children.push(...items);}replaceChildren(...items){this.children=items;this.textContent='';}
 }
 const el=id=>{if(!nodes.has(id))nodes.set(id,new Element());return nodes.get(id);};
 const context={sessionStorage:{getItem:k=>storage.get(k),setItem:(k,v)=>storage.set(k,v)},localStorage:{setItem:(k,v)=>storage.set(k,v)},setInterval:fn=>{poll=fn;return 1;},clearInterval(){poll=null;},location:{protocol},document:{getElementById:el,createElement:t=>new Element(t)},window:{addEventListener:(e,fn)=>events[e]=fn,FormDialogs:{register:(_f,opts)=>{onClose=opts.onClose;return{dialog:new Element()};},open:()=>opened=true,close:()=>{opened=false;onClose();}},BackupServices:{load(){loads++;}},pbsgui:{web:true,user:{role},invoke:async(command,args)=>{calls.push({command,args});return response(command,args);}}}};
 let response=(command,args)=>command==='preview_remote_service'?{preview_token:args.target.upgrade_agent,options:{name:args.target.upgrade_agent,staging_directory:'D:\\Existing',controller:'',writer_identities:[],add_to_path:false,install_directory:'C:\\Program Files\\PBSGui'},version:'0.4.0-cs.rc.34',inspection:{computer_name:args.target.upgrade_agent,identity:'DOMAIN\\admin'}}:{id:'batch',done:false,message:'Queued',agents:[]};
 vm.runInNewContext(fs.readFileSync(require.resolve('../relay-upgrades.js'),'utf8'),context);events.DOMContentLoaded();el('relay-batch-transport').value='https';el('relay-batch-port').value='5986';
 return{el,calls,storage,context,events,opened:()=>opened,poll:()=>poll?.(),loads:()=>loads,respond:fn=>response=fn,open:(agents)=>context.window.RelayUpgradeBatch.open(agents,'0.4.0-cs.rc.34')};
}
const agent=(name,changes={})=>({name,host:name+'.example.test',managed:true,connected:true,version:'0.4.0-cs.rc.31',update_capable:false,...changes});
function credentials(p){p.el('relay-batch-user').value='DOMAIN\\admin';p.el('relay-batch-password').value='temporary-fixture';}
test('batch reviews every selected older relay and submits one confirmed server-side queue',async()=>{
 const p=await page();p.open([agent('DB01'),agent('DB02')]);credentials(p);
 await p.el('relay-batch-verify').onclick();assert.equal(p.calls.length,2);assert.equal(p.el('relay-batch-start').disabled,true);
 assert.deepEqual(p.calls.map(c=>c.args.target.upgrade_agent),['DB01','DB02']);
 await p.el('relay-batch-start').onclick();assert.equal(p.calls.length,2);
 p.el('relay-batch-confirm').checked=true;await p.el('relay-batch-start').onclick();
 const sent=p.calls.at(-1);assert.equal(sent.command,'install_remote_service_upgrades');assert.equal(sent.args.upgrades.length,2);assert.equal(sent.args.confirmed,true);assert.equal(p.el('relay-batch-password').value,'');assert.equal(p.storage.size,0);
 p.el('relay-batch-close').onclick();p.open([agent('DB03')]);assert.equal(p.el('relay-batch-start').hidden,true);await new Promise(setImmediate);
 p.respond(()=>({id:'batch',done:true,message:'1/2 upgraded',agents:[{name:'DB01',phase:'finished',message:'Upgraded'},{name:'DB02',phase:'needs_attention',message:'Access changed'}]}));
 await p.poll();assert.equal(p.loads(),1);assert.match(p.el('relay-batch-rows').children[1].children[3].textContent,/needs_attention.*Access changed/);
});
test('offline, unmanaged, unknown, current and newer relays are skipped; versions compare numerically',async()=>{
 const p=await page();p.open([agent('old',{version:'0.4.0-cs.rc.9'}),agent('current',{version:'0.4.0-cs.rc.34'}),agent('newer',{version:'0.4.0-cs.rc.100'}),agent('offline',{connected:false}),agent('legacy',{managed:false}),agent('unknown',{version:'unknown'})]);
 const rows=p.el('relay-batch-rows').children;assert.equal(rows[0].children[0].children[0].checked,true);
 for(const row of rows.slice(1)){assert.equal(row.children[0].children[0].disabled,true);assert.match(row.children[3].textContent,/Skipped/);}
 credentials(p);await p.el('relay-batch-verify').onclick();assert.equal(p.calls.length,1);assert.equal(p.calls[0].args.target.upgrade_agent,'old');
});
test('failed access checks are excluded from the confirmed batch without blocking other relays',async()=>{
 const p=await page();p.open([agent('DB01'),agent('DB02')]);credentials(p);
 p.respond((command,args)=>{if(command==='preview_remote_service'){if(args.target.upgrade_agent==='DB01')throw new Error('Access denied');return{preview_token:'DB02',options:{name:'DB02'},version:'0.4.0-cs.rc.34',inspection:{computer_name:'DB02',identity:'DOMAIN\\admin'}};}return{id:'batch',done:false};});
 await p.el('relay-batch-verify').onclick();assert.match(p.el('relay-batch-status').textContent,/1\/2 relays ready/);assert.match(p.el('relay-batch-rows').children[0].children[3].textContent,/Access denied/);
 p.el('relay-batch-confirm').checked=true;await p.el('relay-batch-start').onclick();assert.equal(p.calls.at(-1).args.upgrades.length,1);assert.equal(p.calls.at(-1).args.upgrades[0].target.upgrade_agent,'DB02');
});
test('batch credentials require Admin and HTTPS and are cleared on close',async()=>{
 for(const[role,protocol]of[['config','https:'],['read_only','https:'],['admin','http:']]){const p=await page(role,protocol);p.open([agent('DB01')]);assert.equal(p.opened(),false);assert.equal(p.calls.length,0);}
 const p=await page();p.open([agent('DB01')]);credentials(p);p.el('relay-batch-close').onclick();assert.equal(p.el('relay-batch-password').value,'');assert.equal(p.storage.size,0);
});
test('a late access review after close cannot enable an upgrade or retain its password',async()=>{
 const p=await page();p.open([agent('DB01')]);credentials(p);let finish;p.respond(()=>new Promise(resolve=>finish=resolve));const pending=p.el('relay-batch-verify').onclick();
 p.el('relay-batch-close').onclick();finish({preview_token:'late',inspection:{},options:{}});await pending;
 assert.equal(p.el('relay-batch-password').value,'');assert.equal(p.el('relay-batch-start').disabled,true);assert.equal(p.calls.length,1);
});
test('changing shared credentials invalidates access reviews and requires another verification',async()=>{
 const p=await page();p.open([agent('DB01')]);credentials(p);await p.el('relay-batch-verify').onclick();p.el('relay-batch-back').onclick();p.el('relay-batch-user').value='DOMAIN\\other';p.el('relay-batch-user').oninput();
 await p.el('relay-batch-verify').onclick();assert.equal(p.calls[1].args.previousPreview,null);
});
