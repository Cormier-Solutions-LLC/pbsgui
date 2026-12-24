const{test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
async function page(records){
 const nodes=new Map(),events={},calls=[],reads=[],views=[];let loader;
 class Element {
  constructor(){this.children=[];this.value='';this.dataset={};this.listeners={};this.classList={add(){},contains(){return false;}};}
  set innerHTML(html){for(const m of html.matchAll(/<\w+[^>]*\bid="([^"]+)"[^>]*>/g))nodes.set(m[1],new Element());}
  append(...items){this.children.push(...items);}replaceChildren(...items){this.children=items;}setAttribute(k,v){this[k]=v;}addEventListener(e,fn){this.listeners[e]=fn;}click(){this.onclick?.();}
 }
 const el=id=>{if(!nodes.has(id))nodes.set(id,new Element());return nodes.get(id);};
 const context={console,Date,location:{hash:'#tasks'},Blob,URL:{createObjectURL:()=>'/fixture',revokeObjectURL(){}},setTimeout:fn=>{fn();return 1;},clearTimeout(){},setInterval:fn=>{loader=fn;},showView:()=>{},viewRun:(...args)=>views.push(args),document:{hidden:false,body:new Element(),getElementById:el,createElement:()=>new Element(),createTextNode:text=>({textContent:text})},window:{addEventListener:(e,fn)=>events[e]=fn,JobTiming:{duration:()=> '0h 02m 00s'},FormDialogs:{register:()=>({dialog:new Element()}),open(){},close(){}},JobRunLogs:{create:(...args)=>{reads.push(args);return{text:'fixture logs',state:{has_more:false},read:async()=>{}};}},pbsgui:{user:{role:'admin'},invoke:async(command,args)=>{calls.push({command,args});return{rows:records,total:61,page:args.query.page,page_size:25};}}}};
 vm.runInNewContext(fs.readFileSync(require.resolve('../tasks.js'),'utf8'),context);events.DOMContentLoaded();await new Promise(resolve=>setImmediate(resolve));return{el,reads,views,calls,poll:()=>loader(),flush:()=>new Promise(resolve=>setImmediate(resolve))};
}
const record={id:'actual-run',group:'task:actual-run',kind:'sql_restore',name:'Restore Orders',started:1,finished:121,outcome:'success',message:'Restored and retained safety copy',timing:{duration_seconds:120}};
test('task filters and pagination send one bounded server query and reset the page on filtering',async()=>{
 const p=await page([record]);assert.equal(p.calls[0].args.query.page_size,25);p.el('tasks-next').onclick();await p.flush();assert.equal(p.calls.at(-1).args.query.page,1);p.el('tasks-outcome').value='failed';p.el('tasks-outcome').listeners.change();await p.flush();assert.equal(p.calls.at(-1).args.query.page,0);assert.equal(p.calls.at(-1).args.query.outcome,'failed');assert.equal(p.el('tasks-page').textContent,'Page 1 of 3 · 61 tasks');
});
test('task history uses explicit run IDs for both viewing and downloading',async()=>{
 const p=await page([record]);const actions=p.el('tasks-rows').children[0].children.at(-1);actions.children[0].onclick();p.el('task-details-log').onclick();assert.deepEqual(p.views,[['task:actual-run','actual-run']]);await actions.children[1].onclick();assert.equal(p.reads[0][0],'task:actual-run');assert.equal(p.reads[0][1],'actual-run');assert.equal(p.reads[0][2].all,true);
});
test('legacy summaries cannot accidentally download or view another run latest log',async()=>{
 const p=await page([{...record,id:'legacy:old'}]);const actions=p.el('tasks-rows').children[0].children.at(-1);assert.equal(actions.children[1].disabled,true);actions.children[0].onclick();assert.equal(p.el('task-details-log').disabled,true);assert.equal(p.el('task-details-download').disabled,true);await actions.children[1].onclick();assert.equal(p.reads.length,0);
});
