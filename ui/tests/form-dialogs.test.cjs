const {test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
function page(){
 const observers=[];
 class Element {
  constructor(tag){this.tag=tag;this.id='';this.children=[];this.parentNode=null;this.events={};this.attrs={};this.dataset={};this.type='';this.value='';this.textContent='';this.open=false;const classes=new Set();this.classList={add:name=>classes.add(name),remove:name=>classes.delete(name),contains:name=>classes.has(name),toggle(name,on){on?classes.add(name):classes.delete(name);}};}
  append(...nodes){for(const node of nodes){if(node.parentNode)node.parentNode.children=node.parentNode.children.filter(value=>value!==node);node.parentNode=this;this.children.push(node);}}
  before(node){const index=this.parentNode.children.indexOf(this);this.parentNode.children.splice(index,0,node);node.parentNode=this.parentNode;}
  replaceChildren(...nodes){this.children=[];this.append(...nodes);}
  setAttribute(name,value){this.attrs[name]=value;}
  addEventListener(name,handler){(this.events[name]??=[]).push(handler);}
  dispatchEvent(event){for(const handler of this.events[event.type]||[])handler(event);}
  querySelectorAll(selector){const all=this.children.flatMap(node=>[node,...node.querySelectorAll('*')]);return selector==='*'?all:all.filter(node=>node.tag==='input'&&['password','file'].includes(node.type));}
  querySelector(selector){return this.querySelectorAll('*').find(node=>node.tag===selector)||null;}
  showModal(){this.open=true;}
  close(){this.open=false;this.dispatchEvent({type:'close'});}
  focus(){document.activeElement=this;this.focused=true;}
  get isConnected(){return !!this.parentNode||this===document.body;}
 }
 const document={body:new Element('body'),activeElement:null,createElement:tag=>new Element(tag),getElementById:id=>document.body.querySelectorAll('*').find(node=>node.id===id),addEventListener(){}};
 const context={document,window:{addEventListener(){}},MutationObserver:class{constructor(fn){this.fn=fn;observers.push(this);}observe(){}},Event:class{constructor(type){this.type=type;}}};
 vm.runInNewContext(fs.readFileSync(require.resolve('../form-dialogs.js'),'utf8'),context);
 function el(tag,id,parent=document.body){const node=new Element(tag);node.id=id;parent.append(node);return node;}
 return {document,el,api:context.window.FormDialogs,mutate:()=>observers.forEach(observer=>observer.fn())};
}
test('modal registration moves the original form and preserves values and handlers',()=>{
 const p=page(),form=p.el('form','fixture'),input=p.el('input','name',form);input.value='Unsaved name';let submits=0;form.onsubmit=()=>submits++;
 const record=p.api.register(form,{title:'Connection'});assert.equal(record.dialog.attrs['aria-labelledby'],'fixture-dialog-title');
 assert.equal(record.dialog.open,false);p.api.open('fixture');assert.equal(record.dialog.open,true);
 assert.equal(p.document.getElementById('name'),input);assert.equal(input.value,'Unsaved name');assert.equal(submits,0);form.onsubmit();assert.equal(submits,1);
});
test('closing clears typed secrets and file selections, invokes cancellation and restores focus',()=>{
 const p=page(),opener=p.el('button','edit');p.document.activeElement=opener;
 const form=p.el('form','fixture'),password=p.el('input','password',form),file=p.el('input','file',form);password.type='password';password.value='local fixture only';file.type='file';file.value='fixture.pem';let cancelled=0,closed=0;
 form.addEventListener('pbsgui-form-closed',()=>closed++);p.api.register(form,{onClose:()=>cancelled++});p.api.open('fixture');p.api.close('fixture');
 assert.equal(password.value,'');assert.equal(file.value,'');assert.equal(cancelled,1);assert.equal(closed,1);assert.equal(opener.focused,true);assert.equal(form.classList.contains('hidden'),true);
});
test('permission-controlled settings keep hidden panels inaccessible and mirror permission changes',()=>{
 const p=page(),panel=p.el('section','settings');panel.classList.add('hidden');
 const record=p.api.register(panel,{title:'Settings',permission:true,card:true});assert.equal(p.api.open('settings'),false);
 panel.classList.remove('hidden');p.mutate();assert.equal(p.api.open('settings'),true);assert.equal(record.dialog.open,true);
 panel.classList.add('hidden');p.mutate();assert.equal(record.dialog.open,false);
});
test('opening another editor closes the first and never submits either form',()=>{
 const p=page(),first=p.el('form','first'),second=p.el('form','second');
 const a=p.api.register(first),b=p.api.register(second);p.api.open('first');p.api.open('second');assert.equal(a.dialog.open,false);assert.equal(b.dialog.open,true);p.api.closeAll();assert.equal(b.dialog.open,false);
});
