const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs');
const vm=require('node:vm');

async function load(role){
  const elements=new Map(),events={},calls=[];
  const el=id=>{
    if(!elements.has(id))elements.set(id,{value:'',classList:{toggle(){}}});
    return elements.get(id);
  };
  const window={addEventListener:(name,handler)=>events[name]=handler,pbsgui:{user:{role},ready:Promise.resolve(),async invoke(name,args){
    calls.push({name,args:args?structuredClone(args):undefined});
    return {proxy_url:args?.proxyUrl||null,bypass:args?.bypass||''};
  }}};
  vm.runInNewContext(fs.readFileSync(require.resolve('../proxy-settings.js'),'utf8'),{window,document:{getElementById:el}});
  events.DOMContentLoaded();
  await new Promise(resolve=>setImmediate(resolve));
  return {el,calls};
}

test('system mode is the default and saving a global proxy sends its URL and bypass list',async()=>{
  const {el,calls}=await load('admin');
  assert.equal(el('proxy-mode').value,'system');
  assert.equal(el('proxy-url').disabled,true);
  el('proxy-mode').value='global';el('proxy-mode').onchange();
  el('proxy-url').value=' http://proxy.example:3128 ';
  el('proxy-bypass').value='.example.test, 10.0.0.0/8';
  await el('proxy-settings').onsubmit({preventDefault(){}});
  assert.deepEqual(calls.at(-1),{name:'save_proxy_settings',args:{proxyUrl:'http://proxy.example:3128',bypass:'.example.test, 10.0.0.0/8'}});
  el('proxy-mode').value='system';
  await el('proxy-settings').onsubmit({preventDefault(){}});
  assert.equal(calls.at(-1).args.proxyUrl,null);
});

test('non-administrators cannot read or save the proxy configuration',async()=>{
  const {el,calls}=await load('config');
  await el('proxy-settings').onsubmit({preventDefault(){}});
  assert.equal(calls.length,0);
});
