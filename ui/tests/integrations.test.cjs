const {test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
function page(items=[]){
 const handlers={},calls=[],nodes=[];
 class Node{
  constructor(tag){this.tag=tag;this.children=[];this.id='';this.value='';this.checked=false;this.type='';this.open=false;this.parent=null;this.events={};this.firstChild={textContent:''};const classes=new Set();this.classList={add:v=>classes.add(v),toggle:(v,on)=>on?classes.add(v):classes.delete(v),contains:v=>classes.has(v)};nodes.push(this);}
  append(...children){for(const n of children){if(n.parent)n.parent.children=n.parent.children.filter(c=>c!==n);n.parent=this;this.children.push(n);}}
  prepend(...children){this.children.unshift(...children);for(const n of children)n.parent=this;}
  replaceChildren(...children){this.children=[];this.append(...children);}
  setAttribute(){} addEventListener(name,fn){this.events[name]=fn;} focus(){}
  querySelectorAll(selector){const all=this.children.flatMap(n=>[n,...n.querySelectorAll('*')]);return selector==='input:checked'?all.filter(n=>n.tag==='input'&&n.checked):all;}
  querySelector(selector){return this.querySelectorAll('*').find(n=>n.tag===selector)||null;}
  showModal(){this.open=true;}close(){const was=this.open;this.open=false;if(was)this.events.close?.();}
 }
 const document={createElement:tag=>new Node(tag),getElementById:id=>nodes.find(n=>n.id===id),body:new Node('body')};
 function el(id,tag='div'){const n=new Node(tag);n.id=id;document.body.append(n);return n;}
 const grid=el('grid');el('settings-view').querySelector=()=>grid;el('n-manage-integrations','button');
 const ready=Promise.resolve();const context={document,console,structuredClone,createId:()=> 'e1e1227c-d39e-48da-956e-c4b77839f3ce',MutationObserver:class{observe(){}},confirm:()=>true,window:{addEventListener:(n,f)=>handlers[n]=f,FormDialogs:{close(){},open(){}},pbsgui:{ready,user:{role:'admin'},invoke:async(command,args)=>{calls.push({command,args});if(command==='get_integrations')return {items};if(command==='discover_integration')return {channels:[{kind:'email',readable:true,status:'200'}],message:'checked'};if(command==='test_integration')return {message:'accepted'};return {items:[]};}}}};
 vm.runInNewContext(fs.readFileSync(require.resolve('../integrations.js'),'utf8'),context);handlers.DOMContentLoaded();
 return {el:id=>document.getElementById(id),nodes,calls,async settle(){await new Promise(r=>setImmediate(r));},async open(){grid.children[0].children.at(-1).onclick();await this.settle();},button:text=>nodes.find(n=>n.tag==='button'&&n.textContent===text)};
}
test('empty integration settings open the provider wizard and Bird discovery sends no test message',async()=>{
 const p=page();await p.settle();await p.open();assert.equal(p.el('integration-wizard').open,true);assert.equal(p.el('integrations-dialog').open,false);
 p.el('integration-provider').value='bird';p.el('integration-name').value='Bird alerts';p.el('integration-region').value='eu';p.el('integration-next').onclick();await p.settle();assert.equal(p.el('integration-back').disabled,false);
 p.el('integration-secret').value='bk_eu1_fixture';p.el('integration-type-email').checked=true;p.button('Check available access').onclick();await p.settle();
 const check=p.calls.find(c=>c.command==='discover_integration');assert.equal(check.args.integration.region,'eu');assert.equal(check.args.secret,'bk_eu1_fixture');assert.equal(p.calls.some(c=>c.command==='test_integration'),false);
 p.el('integration-next').onclick();await p.settle();p.el('integration-from').value='sender@example.com';p.el('integration-to').value='recipient@example.com';p.button('Send Email test').onclick();await p.settle();
 const sent=p.calls.find(c=>c.command==='test_integration');assert.equal(sent.args.confirmed,true);assert.equal(sent.args.channel,'email');assert.equal(sent.args.integration.channels[0].to[0],'recipient@example.com');assert.equal(p.calls.some(c=>c.command==='save_integration'),false);p.button('Cancel').onclick();assert.equal(p.el('integration-secret').value,'');
});
test('existing integrations open the grouped list and expose edit and disable actions',async()=>{
 const p=page([{has_secret:true,integration:{id:'one',name:'Slack alerts',provider:'slack',region:'us',enabled:true,channels:[{kind:'chat',enabled:true}]}}]);await p.settle();await p.open();assert.equal(p.el('integrations-dialog').open,true);assert.equal(p.el('integration-wizard').open,false);assert.ok(p.button('Edit'));assert.ok(p.button('Disable'));
});
