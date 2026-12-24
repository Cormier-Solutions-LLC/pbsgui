const{test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
async function page(role='admin',protocol='https:'){
 const nodes=new Map(),events={},calls=[],storage=new Map();let poll,opened=false,closed;
 class Element{
  constructor(tag='div'){this.tagName=tag;this.children=[];this.value='';this.checked=false;this.hidden=false;this.flags=new Set();this.classList={add:n=>this.flags.add(n),remove:n=>this.flags.delete(n),contains:n=>this.flags.has(n),toggle:(n,on)=>on?this.flags.add(n):this.flags.delete(n)};}
  set innerHTML(html){for(const match of html.matchAll(/<(\w+)[^>]*\bid="([^"]+)"[^>]*>/g)){const node=new Element(match[1]);const value=match[0].match(/value="([^"]*)"/);if(value)node.value=value[1];nodes.set(match[2],node);}}
  setAttribute(name,value){this[name]=value;}
  append(...items){this.children.push(...items);}replaceChildren(...items){this.children=items;this.textContent='';}
  querySelectorAll(){return this.children.flatMap(c=>c.children||[]).filter(e=>e.tagName==='input'&&e.checked);}
 }
 const el=id=>{if(!nodes.has(id))nodes.set(id,new Element());return nodes.get(id);};
 const options={name:'DB01',controller:'',install_directory:'C:\\Program Files\\PBSGui',staging_directory:'D:\\PBSGuiSqlStaging',add_to_path:false,writer_identities:[]};
 const context={sessionStorage:{getItem:k=>storage.get(k),setItem:(k,v)=>storage.set(k,v),removeItem:k=>storage.delete(k)},setInterval:fn=>{poll=fn;return 1;},clearInterval(){},location:{protocol,hostname:'manager'},document:{getElementById:el,createElement:t=>new Element(t),createTextNode:text=>({textContent:text})},window:{addEventListener:(e,fn)=>events[e]=fn,FormDialogs:{register:(_f,opts)=>{closed=opts.onClose;return{dialog:new Element()};},open:()=>opened=true,close:()=>{opened=false;closed();}},BackupServices:{load(){}},pbsgui:{web:true,user:{role},ready:Promise.resolve(),invoke:async(command,args)=>{calls.push({command,args});if(command==='preview_remote_service')return {preview_token:'review-'+calls.length,options:args.options||options,version:'0.4.0-cs.rc.30',inspection:{computer_name:'DB01',identity:'DOMAIN\\admin',administrator:true,installation_type:'Server Core',powershell:'5.1',sql_services:[{name:'MSSQLSERVER',account:'DOMAIN\\sql'}]}};return{id:'attempt',done:false,phase:'installing',message:'Installing fixture only'};}}}};
 vm.runInNewContext(fs.readFileSync(require.resolve('../remote-service.js'),'utf8'),context);events.DOMContentLoaded();await Promise.resolve();el('remote-transport').value='https';el('remote-port').value='5986';
 return{el,calls,context,storage,poll:()=>poll?.(),opened:()=>opened,open:()=>el('services-remote').onclick()};
}
function credentials(p){p.el('remote-server').value='db01.example.test';p.el('remote-user').value='DOMAIN\\admin';p.el('remote-password').value='fixture-password';}
test('remote wizard verifies access and reviews options before explicit install',async()=>{
 const p=await page();p.open();credentials(p);
 await p.el('remote-next').onclick();assert.equal(p.calls[0].command,'preview_remote_service');assert.equal(p.calls[0].args.options,null);assert.equal(p.el('remote-controller').value,'manager:8317');assert.equal(p.el('remote-step-1').classList.contains('hidden'),false);
 p.el('remote-name').value='DB01';await p.el('remote-next').onclick();assert.equal(p.calls[1].command,'preview_remote_service');assert.equal(p.calls[1].args.previousPreview,'review-1');assert.equal(p.el('remote-step-2').classList.contains('hidden'),false);
 await p.el('remote-install').onclick();assert.equal(p.calls.length,2);
 p.el('remote-confirm').checked=true;await p.el('remote-install').onclick();assert.equal(p.calls.at(-1).command,'install_remote_service');assert.equal(p.calls.at(-1).args.confirmed,true);assert.equal(p.calls.at(-1).args.previewToken,'review-2');assert.equal(p.el('remote-password').value,'');assert.equal(p.storage.size,0);await p.poll();assert.equal(p.calls.at(-1).command,'get_remote_service_install');assert.equal(p.calls.at(-1).args.id,'attempt');
});
test('remote credentials cannot be submitted by non-admins or through HTTP',async()=>{
 for(const[role,protocol]of [['config','https:'],['read_only','https:'],['admin','http:']]){const p=await page(role,protocol);p.open();assert.equal(p.opened(),false);assert.equal(p.calls.length,0);}
});
test('closing an unsubmitted wizard clears its temporary password',async()=>{
 const p=await page();p.open();credentials(p);p.el('remote-close').onclick();assert.equal(p.el('remote-password').value,'');assert.equal(p.calls.length,0);
});

test('push upgrade reviews an existing relay without changing its enrollment or staging options',async()=>{
 const p=await page();p.context.window.RemoteServiceWizard.upgrade({name:'DB01',host:'db01.example.test',managed:true,connected:true,version:'0.4.0-cs.rc.31'});credentials(p);
 await p.el('remote-next').onclick();assert.equal(p.calls[0].args.target.upgrade_agent,'DB01');assert.equal(p.el('remote-staging').readOnly,true);assert.equal(p.el('remote-controller').readOnly,true);assert.equal(p.el('remote-staging-access').classList.contains('hidden'),true);
 p.el('remote-staging').value='D:\\NeverUseThis';p.el('remote-controller').value='do-not-reenroll:8317';
 await p.el('remote-next').onclick();assert.equal(p.calls[1].args.options.staging_directory,'D:\\PBSGuiSqlStaging');assert.equal(p.calls[1].args.options.controller,'');assert.equal(p.el('remote-install').textContent,'Push upgrade');
 p.el('remote-confirm').checked=true;await p.el('remote-install').onclick();assert.equal(p.calls.at(-1).args.target.upgrade_agent,'DB01');assert.equal(p.calls.at(-1).args.options.controller,'');assert.deepEqual(Array.from(p.calls.at(-1).args.options.writer_identities),[]);assert.equal(p.el('remote-password').value,'');assert.equal(p.storage.size,0);
});
