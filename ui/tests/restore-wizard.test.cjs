const {test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
function page(handler,role='admin',protocol='https:',connections=[],relays=[]){
 const nodes=new Map(),events={},calls=[];let opened=false;
 class Element {
  constructor(tag='div'){this.tagName=tag;this.children=[];this.value='';this.checked=false;this.listeners={};}
  set innerHTML(html){for(const m of html.matchAll(/<(\w+)[^>]*\bid="([^"]+)"[^>]*>/g))nodes.set(m[2],new Element(m[1]));}
  setAttribute(name,value){this[name]=value;}
  addEventListener(event,fn){this.listeners[event]=fn;}
  append(...items){for(const item of items){if(!this.children.length&&this.tagName==='select')this.value=item.value;this.children.push(item);}}
  prepend(...items){this.children.unshift(...items);}replaceChildren(...items){this.children=[];this.append(...items);this.textContent='';}
  querySelector(selector){const value=selector.match(/value=(\w+)/)?.[1];if(value)return this.radios.find(r=>r.value===value);return this.radios.find(r=>r.checked);}
 }
 const el=id=>{if(!nodes.has(id))nodes.set(id,new Element());return nodes.get(id);};
 el('rtarget-modal');el('rtarget-actions');el('rtarget-ok');el('rtarget-cancel');
 const context={setInterval(){},location:{protocol},document:{getElementById:el,createElement:tag=>new Element(tag)},window:{addEventListener:(e,fn)=>events[e]=fn,FormDialogs:{open:()=>{opened=true;return true;},close:()=>{opened=false;}},pbsgui:{web:true,user:{role},invoke:async(command,args)=>{calls.push({command,args:JSON.parse(JSON.stringify(args||{}))});if(command==='list_sql_connections')return connections;if(command==='list_relay_agents')return relays;return handler(args);}}}};
 vm.runInNewContext(fs.readFileSync(require.resolve('../services.js'),'utf8'),context);
 vm.runInNewContext(fs.readFileSync(require.resolve('../restore-wizard.js'),'utf8'),context);events.DOMContentLoaded();
 for(const[id,values]of [['rw-recovery',['full','simple']],['rw-failure',['revert','offline','ignore']]]){
  const group=el(id);group.radios=values.map(value=>{let checked=false;return{value,get checked(){return checked;},set checked(on){if(on)for(const r of group.radios)r.checked=false;checked=on;}};});
 }
 el('rw-auth').value='sql_login';
 return{el,calls,context,events,opened:()=>opened,open:()=>context.window.SqlRestoreWizard.open('source-job','Orders',{kind:'full',backup_time:1}),next:()=>el('rtarget-ok').onclick(),change:id=>el('rtarget-modal').listeners.change({target:{id}})};
}
const metadata={server:'SQL01',drives:['D:\\'],instance:{identity:'fixture-admin',data_directory:'D:\\Data',log_directory:'L:\\Logs',backup_directory:'B:\\Safety'},databases:[{id:1,name:'master',state:'ONLINE',files:[]},{id:7,name:'Orders',state:'ONLINE',ag:false,files:[{logical:'data',physical:'D:\\Data\\Orders.mdf',is_log:false}]},{id:8,name:'Admin',state:'ONLINE',ag:false,files:[]}]};
function api({action}){if(action.kind==='inspect')return metadata;if(action.kind==='procedures')return{procedures:[{schema:'dbo',name:'Check',parameters:[{name:'@name',type:'nvarchar'}]}]};if(action.kind==='browse')return{path:action.path,directories:[]};return{preview_token:'reviewed-on-server',server:'SQL01',plan:action.plan,files:[]};}
async function credentials(p,saved=false){p.el('rw-credentials').value=saved?'saved':'temporary';p.el('rw-user').value='fixture-admin';p.el('rw-pass').value='fixture-one-time';await p.next();}
test('five-step restore requires server review and explicit confirmation; credentials clear after submission',async()=>{
 const p=page(api),result=p.open();await credentials(p);p.el('rw-destination').value='existing';p.change('rw-destination');p.el('rw-existing').value='Orders';await p.next();await p.next();assert.equal(p.el('rw-safety').value,'B:\\Safety');await p.next();
 assert.equal(p.calls.filter(c=>c.args.action?.kind==='preview').length,0);await p.next();assert.equal(p.el('rtarget-ok').disabled,true);
 p.el('rw-confirm').checked=true;await p.next();const value=await result;assert.equal(value.previewToken,'reviewed-on-server');assert.equal(value.context.credentials.password,'fixture-one-time');assert.equal(p.el('rw-pass').value,'');assert.equal(p.opened(),false);
 const plan=p.calls.find(c=>c.args.action?.kind==='preview').args.action.plan;assert.equal(plan.overwrite,true);assert.equal(plan.failure,'revert');assert.equal(plan.placement.kind,'existing');
 assert.equal(p.calls.some(c=>c.command==='run_sql_restore_wizard'),false);
});
test('saved credentials omit temporary secrets and cancelling clears fields',async()=>{
 const p=page(api),result=p.open();await credentials(p,true);const inspect=p.calls.find(c=>c.args.action?.kind==='inspect');assert.equal(inspect.args.context.use_saved_credentials,true);assert.equal(inspect.args.context.credentials,null);p.el('rtarget-cancel').onclick();assert.equal(await result,null);assert.equal(p.el('rw-pass').value,'');
});
test('changing a reviewed failure policy invalidates its token and requires a new review',async()=>{
 const p=page(api),result=p.open();await credentials(p);await p.next();await p.next();await p.next();await p.next();assert.equal(p.el('rtarget-ok').textContent,'Run restore');p.el('rw-failure').querySelector('input[value=offline]').checked=true;p.change('rw-failure');assert.equal(p.el('rtarget-ok').textContent,'Review restore');await p.next();assert.equal(p.calls.filter(c=>c.args.action?.kind==='preview').length,2);p.el('rtarget-cancel').onclick();await result;
});
test('procedure choices exclude the target and default to master; parameter values are reviewed as literals',async()=>{
 const p=page(api),result=p.open();await credentials(p);p.el('rw-destination').value='existing';p.el('rw-existing').value='Orders';p.change('rw-destination');await p.next();await p.next();await p.next();assert.equal(p.el('rw-procedure-db').value,'master');assert.equal(p.el('rw-procedure-db').children.some(c=>c.value==='Orders'),false);p.el('rw-post').value='procedure';await p.el('rw-load-procedures').onclick();p.el('rw-param-value-0').value="O'Reilly";await p.next();const plan=p.calls.find(c=>c.args.action?.kind==='preview').args.action.plan;assert.equal(plan.post_action.arguments[0].value,"O'Reilly");p.el('rtarget-cancel').onclick();await result;
});
test('cancel during inspection prevents a late response from reopening or advancing the wizard',async()=>{
 let complete;const p=page(()=>new Promise(resolve=>complete=resolve)),result=p.open();const request=credentials(p);assert.equal(p.el('rtarget-modal').inert,true);p.el('rtarget-cancel').onclick();complete(metadata);await request;assert.equal(await result,null);assert.equal(p.opened(),false);assert.equal(p.el('rw-pass').value,'');
});
test('HTTP browser sessions and non-administrators cannot enter the restore wizard',async()=>{
 for(const [role,protocol]of [['admin','http:'],['config','https:'],['read_only','https:']]){const p=page(api,role,protocol);await assert.rejects(p.open());assert.equal(p.calls.length,0);assert.equal(p.opened(),false);}
});

test('relay hosts appear in the restore target list without enabling unconfigured targets',async()=>{
 const p=page(api,'admin','https:',
  [{id:'existing',name:'Development SQL',server:'DB01',relay_agent:'linked'}],
  [{name:'linked',host:'DB01',connected:true},{name:'unlinked',host:'DB02',connected:true}]
 );
 const result=p.open();
 await new Promise(resolve=>setImmediate(resolve));
 const rows=p.el('rw-server').children;
 assert.equal(rows.length,3);
 assert.match(rows[1].textContent,/Development SQL.*relay linked/);
 assert.equal(rows[1].value,'existing');
 assert.match(rows[2].textContent,/DB02.*SQL connection needed/);
 assert.equal(rows[2].disabled,true);
 assert.equal(p.el('rw-relay-setup').hidden,false);
 p.el('rtarget-cancel').onclick();
 assert.equal(await result,null);
});
