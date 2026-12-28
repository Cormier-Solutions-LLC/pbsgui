const {test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
function fixture(){
 const elements=[],stored=new Map(),events={},redirects=[],responses=[];let poll;
 class Element{
  constructor(){this.children=[];this.parts={};this.hidden=false;this.open=false;elements.push(this);}
  append(...nodes){this.children.push(...nodes);}setAttribute(){}addEventListener(){}showModal(){this.open=true;}close(){this.open=false;}
  set innerHTML(value){for(const name of ['upgrade-target','upgrade-message','upgrade-return','upgrade-reconnect']){this.parts['.'+name]=new Element();this.parts['.'+name].hidden=name==='upgrade-return';}}
  querySelector(name){return this.parts[name]||this.children.map(n=>n.querySelector(name)).find(Boolean);}
 }
 const body=new Element();
 const context={URL,AbortSignal,module:{exports:{}},Date,sessionStorage:{setItem:(k,v)=>stored.set(k,v),getItem:k=>stored.get(k)||null,removeItem:k=>stored.delete(k)},setInterval:fn=>{poll=fn;return 1;},clearInterval(){},window:{addEventListener:(name,fn)=>events[name]=fn,FormDialogs:{closeAll(){}}},document:{body,createElement:()=>new Element(),getElementById:id=>elements.find(e=>e.id===id),querySelector:name=>body.querySelector(name),querySelectorAll:()=>elements.filter(e=>e.open)},location:{href:'https://host:8079/?ui=old#settings',replace:url=>redirects.push(url)},fetch:async()=>{const next=responses.shift();if(next instanceof Error)throw next;return next;}};
 vm.runInNewContext(fs.readFileSync(require.resolve('../upgrade-status.js'),'utf8'),context);
 return {api:context.window.UpgradeStatus,context,stored,events,redirects,responses,poll:()=>poll(),screen:()=>context.document.getElementById('upgrade-status')};
}
const view={available:{tag:'v0.4.0-cs.rc.29'},installing:false};
test('install intent displays and persists before the request can restart services',()=>{
 const f=fixture();f.api.start(view);assert.equal(f.screen().open,true);assert.ok(f.stored.size);assert.match(f.screen().querySelector('.upgrade-message').textContent,/Preparing/);
 f.api.observe(view);assert.equal(f.screen().querySelector('.upgrade-return').hidden,true);
 f.api.failed(Error('Failed to fetch'));assert.equal(f.api.active(),true);assert.equal(f.screen().querySelector('.upgrade-return').hidden,true);
});
test('handoff waits for new version and readiness then redirects to fresh sign-in',async()=>{
 const f=fixture();f.api.start(view);
 f.responses.push({ok:true,json:async()=>({version:'0.4.0-cs.rc.28'})});await f.poll();assert.equal(f.redirects.length,0);
 f.responses.push({ok:true,json:async()=>({version:'0.4.0-cs.rc.29',engine_ready:false})});await f.poll();assert.equal(f.redirects.length,0);
 f.responses.push({ok:true,json:async()=>({version:'0.4.0-cs.rc.29',engine_ready:true})});await f.poll();
 const url=new URL(f.redirects[0]);assert.equal(url.searchParams.get('ui'),'0.4.0-cs.rc.29');assert.equal(url.searchParams.get('signin'),'1');assert.equal(url.hash,'');assert.equal(f.stored.size,0);
 await f.poll();assert.equal(f.redirects.length,1);
});
test('an explicit failed install can return without a later navigation',async()=>{
 const f=fixture();f.api.start(view);f.api.failed(Error('Admin role required'));assert.equal(f.screen().querySelector('.upgrade-return').hidden,false);
 f.screen().querySelector('.upgrade-return').onclick();assert.equal(f.api.active(),false);await f.poll();assert.equal(f.redirects.length,0);
});

test('a reconnect action always escapes the saved handoff and reloads sign-in',()=>{
 const f=fixture();f.api.start(view);f.screen().querySelector('.upgrade-reconnect').onclick();
 assert.equal(f.api.active(),false);assert.equal(f.stored.size,0);assert.equal(new URL(f.redirects[0]).searchParams.get('signin'),'1');
});
test('same-version source switches wait for the selected release to finish installing',async()=>{
 const f=fixture();
 let selected=view.available.tag;
 f.context.window.pbsgui={invoke:async()=>({installing:false,selected_release:selected})};
 f.api.start({...view,current_version:"0.4.0-cs.rc.29 (old-build)",selected_release:selected});
 const ready={ok:true,json:async()=>({version:"0.4.0-cs.rc.29",engine_ready:true})};
 f.responses.push(ready);await f.poll();assert.equal(f.redirects.length,0);
 selected=null;
 f.responses.push(ready);await f.poll();assert.equal(f.redirects.length,1);
});
test('reloading during an update restores the target from the engine and only stores a timestamp',async()=>{
 const initial=fixture();initial.api.start(view);
 const saved=Array.from(initial.stored.entries());
 assert.equal(saved.length,1);assert.match(saved[0][1],/^\d+$/);
 const reloaded=fixture();reloaded.stored.set(...saved[0]);
 reloaded.context.window.pbsgui={invoke:async()=>({...view,installing:true,current_version:'0.4.0-cs.rc.28'})};
 reloaded.events.DOMContentLoaded();await new Promise(resolve=>setImmediate(resolve));
 assert.equal(reloaded.api.active(),true);assert.equal(reloaded.redirects.length,0);
 assert.match(reloaded.screen().querySelector('.upgrade-target').textContent,/v0\.4\.0-cs\.rc\.29/);
});
