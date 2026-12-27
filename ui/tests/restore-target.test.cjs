const {test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
function page(handler=async()=>[{id:'other',name:'Other SQL',server:'DB02'}]){
 const elements=new Map(),calls=[];let open=false;
 const node=()=>({value:'',textContent:'',children:[],classList:{add(){},remove(){},contains(){return false;}},replaceChildren(){this.children=[];},appendChild(child){this.children.push(child);},reportValidity(){this.reported=true;}});
 const el=id=>{if(!elements.has(id))elements.set(id,node());return elements.get(id);};
 const context=vm.createContext({console,setInterval(){},window:{addEventListener(){},pbsgui:{user:{username:'admin',role:'admin'},invoke:async(name,args)=>{calls.push({name,args});return name==='list_relay_agents'?[]:handler(name,args);}},FormDialogs:{open(){open=true;return true;},close(){if(open){open=false;context.cancelRestoreTarget();}}}},document:{getElementById:el,createElement:node}});
 vm.runInContext(fs.readFileSync(require.resolve('../services.js'),'utf8'),context);
 vm.runInContext(fs.readFileSync(require.resolve('../main.js'),'utf8'),context);
 el('rtarget-auth').value='sql_login';
 return {el,context,calls,isOpen:()=>open,flush:()=>new Promise(done=>setImmediate(done))};
}
test('SQL restore submits the chosen destination and one-time credentials then clears fields',async()=>{
 const p=page(),result=p.context.promptRestoreTarget('Orders','Orders_copy');await p.flush();
 assert.equal(p.isOpen(),true);assert.equal(p.el('rtarget-server').children.length,2);
 p.el('rtarget-server').value='other';p.el('rtarget-user').value=' restore-admin ';p.el('rtarget-pass').value='one-time fixture';
 let prevented=false;p.el('rtarget-modal').onsubmit({preventDefault(){prevented=true;}});
 assert.equal(prevented,true);assert.deepEqual(JSON.parse(JSON.stringify(await result)),{targetDatabase:'Orders_copy',targetConnectionId:'other',restoreCredentials:{auth:{kind:'sql_login',username:'restore-admin'},password:'one-time fixture'}});
 assert.equal(p.isOpen(),false);assert.equal(p.el('rtarget-user').value,'');assert.equal(p.el('rtarget-pass').value,'');assert.deepEqual(p.calls.map(call=>call.name),['list_sql_connections','list_relay_agents']);
});
test('blank restore fields stay open with inline validation and cancellation clears secrets',async()=>{
 const p=page(),result=p.context.promptRestoreTarget('Orders','Orders');await p.flush();
 p.el('rtarget-modal').onsubmit({preventDefault(){}});assert.equal(p.isOpen(),true);assert.equal(p.el('rtarget-modal').reported,true);
 assert.match(p.el('rtarget-status').textContent,/temporary restore administrator/);
 p.el('rtarget-pass').value='cancelled fixture';p.el('rtarget-cancel').onclick();assert.equal(await result,null);assert.equal(p.el('rtarget-pass').value,'');
});
test('dialog Close or Escape resolves cancellation instead of leaving a pending restore',async()=>{
 const p=page(),result=p.context.promptRestoreTarget('Orders','Orders');await p.flush();p.el('rtarget-pass').value='closed fixture';
 p.context.window.FormDialogs.close();assert.equal(await result,null);assert.equal(p.el('rtarget-pass').value,'');
});
test('late connection discovery cannot reopen a restore after identity changes or cancellation',async()=>{
 for(const cancel of [p=>p.context.cancelRestoreTarget(),p=>p.context.window.pbsgui.user={username:'other'}]){
  let complete;const p=page(()=>new Promise(resolve=>complete=resolve)),result=p.context.promptRestoreTarget('Orders','Orders');cancel(p);complete([]);
  assert.equal(await result,null);assert.equal(p.isOpen(),false);
 }
});
test('failed connection discovery preserves the original job instance as a destination',async()=>{
 const p=page(async()=>{throw Error('offline fixture');}),result=p.context.promptRestoreTarget('Orders','Orders');await p.flush();assert.equal(p.isOpen(),true);assert.equal(p.el('rtarget-server').children[0].value,'');p.context.cancelRestoreTarget();assert.equal(await result,null);
});
