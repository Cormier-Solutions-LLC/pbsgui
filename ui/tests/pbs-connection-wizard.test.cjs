const {test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
function page(){
 const nodes=new Map(),ready=[];
 function node(){const classes=new Set();return {value:'',disabled:false,children:[],attrs:{},handlers:{},classList:{toggle(key,on){on?classes.add(key):classes.delete(key);},contains:key=>classes.has(key)},setAttribute(key,value){this.attrs[key]=value;},append(...items){this.children.push(...items);},replaceChildren(...items){this.children=items;},focus(){},addEventListener(name,handler){this.handlers[name]=handler;},contains(){return true;}};}
 const el=id=>{if(!nodes.has(id))nodes.set(id,node());return nodes.get(id);};
 const context={window:{addEventListener(name,fn){if(name==='DOMContentLoaded')ready.push(fn);}},document:{getElementById:el,createElement:node}};
 vm.runInNewContext(fs.readFileSync(require.resolve('../pbs-connection-wizard.js'),'utf8'),context);ready.forEach(fn=>fn());
 const state={advanced:false,busy:false,accepted:false,credential:true,setup:{host:'pbs.example.test',port:8007},destination:null};
 el('pbs-name').value='PBS';const refresh=()=>context.window.PbsConnectionWizard.refresh(state);refresh();
 return {el,state,refresh,next:()=>el('pbsw-next').onclick(),back:()=>el('pbsw-back').onclick(),step:()=>el('pbsw-progress').children.findIndex(button=>button.attrs['aria-current']==='step')};
}
test('PBS setup requires connection information and credentials before moving on',()=>{
 const p=page();p.state.credential=false;p.refresh();p.next();assert.equal(p.step(),0);assert.match(p.el('pbsw-error').textContent,/token secret/);p.state.credential=true;p.refresh();p.next();assert.equal(p.step(),1);
});
test('certificate acceptance and a destination are required at their own steps',()=>{
 const p=page();p.next();p.next();assert.equal(p.step(),1);assert.match(p.el('pbsw-error').textContent,/accept this exact certificate/);
 p.state.accepted=true;p.refresh();p.next();assert.equal(p.step(),2);p.next();assert.equal(p.step(),2);assert.match(p.el('pbsw-error').textContent,/Choose a datastore/);
 p.state.destination={datastore:'backups',namespace:''};p.refresh();p.next();assert.equal(p.step(),3);assert.ok(p.el('pbsw-summary').children.some(node=>node.textContent==='backups / root namespace'));
});
test('manual setup skips certificate and destination stages without changing stored fields',()=>{
 const p=page();p.state.advanced=true;p.el('pbs-repository').value='backup@pbs!token@host:8007:store';p.el('pbs-fingerprint').value='fingerprint';p.refresh();p.next();assert.equal(p.step(),3);p.back();assert.equal(p.step(),0);assert.equal(p.el('pbs-repository').value,'backup@pbs!token@host:8007:store');
});
test('the review never includes the token secret and Enter does not save an earlier step',()=>{
 const p=page();p.el('pbs-secret').value='fixture-secret';let stopped=false;
 p.el('pbs-form').handlers.submit({preventDefault(){},stopImmediatePropagation(){stopped=true;}});assert.equal(stopped,true);assert.equal(p.step(),1);
 p.state.accepted=true;p.state.destination={datastore:'store',namespace:'team'};p.refresh();p.next();p.next();assert.equal(p.step(),3);assert.doesNotMatch(p.el('pbsw-summary').children.map(node=>node.textContent).join(' '),/fixture-secret/);
});
