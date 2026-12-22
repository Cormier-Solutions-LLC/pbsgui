const {test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
async function page({email=true,hash='',protocol='https:',native=false}={}){
 const elements=new Map(),events={},calls=[],historyCalls=[];let reloaded=0;
 function el(id){if(!elements.has(id)){const classes=new Set(),handlers={};elements.set(id,{value:'',disabled:false,textContent:'',open:false,events:handlers,classList:{add:n=>classes.add(n),remove:n=>classes.delete(n),toggle(n,on){on?classes.add(n):classes.delete(n);},contains:n=>classes.has(n)},focus(){},addEventListener:(n,fn)=>handlers[n]=fn,showModal(){this.open=true;},close(){this.open=false;handlers.close?.();},replaceChildren(){},append(){}});}return elements.get(id);}
 const result=action=>action==='email_start'||action==='auth_email_start'?{authenticated:false,message:'If an eligible local account has a saved recovery email, a link will arrive shortly.'}:action==='email_finish'||action==='auth_email_finish'?{authenticated:true,user:{username:'fixture',role:'read_only'}}:{authenticated:false,initialized:true,provider:{email_recovery:email}};
 const context={Response,URLSearchParams,TextDecoder,Date,Event,console,location:{protocol,origin:'https://app.example',pathname:'/',search:'',hash,reload(){reloaded++;}},history:{replaceState(...args){historyCalls.push(args);}},window:{addEventListener:(n,fn)=>events[n]=fn,dispatchEvent(){}},document:{getElementById:el,body:{classList:{add(){},remove(){}}}},fetch:async(url,options={})=>{calls.push({url,options});if(options.method==='DELETE')return new Response(null,{status:204});return new Response(JSON.stringify(result(options.body?JSON.parse(options.body).action:'')));}};
 if(native)context.window.__TAURI__={core:{invoke:async(name,{request})=>{calls.push({name,request});return result(request.request);}}};
 for(const file of ['transport.js','login-recovery.js'])vm.runInNewContext(fs.readFileSync(require.resolve('../'+file),'utf8'),context);
 await events.DOMContentLoaded();
 return {context,el,calls,historyCalls,reloaded:()=>reloaded,submit:()=>el('signin-recovery-form').onsubmit({preventDefault(){}})};
}
test('recovery links follow email availability while local admin help is always available',async()=>{
 const p=await page({email:false});assert.equal(p.el('email-signin-links').classList.contains('hidden'),true);
 p.el('forgot-password').onclick();assert.equal(p.el('signin-recovery').open,false);
 p.el('admin-token-help-open').onclick();assert.equal(p.el('admin-token-help').open,true);p.el('admin-token-help-close').onclick();assert.equal(p.el('admin-token-help').open,false);
 const enabled=await page();assert.equal(enabled.el('email-signin-links').classList.contains('hidden'),false);
});
test('forgot password and magic login send only the identifier and show a generic acknowledgement',async()=>{
 for(const reset of [true,false]){const p=await page();p.el('app-username').value='fixture';p.el(reset?'forgot-password':'magic-login').onclick();await p.submit();
 const sent=JSON.parse(p.calls[1].options.body);assert.equal(sent.action,'email_start');assert.equal(sent.reset_password,reset);assert.equal(sent.username,'fixture');assert.equal('password' in sent,false);assert.match(p.el('signin-recovery-status').textContent,/If an eligible local account/);assert.equal(p.el('signin-recovery-submit').classList.contains('hidden'),true);}
});
test('magic callback removes the token from history and requires explicit sign in before redemption',async()=>{
 const token='a'.repeat(64),p=await page({hash:'#pbsgui-recovery=login.'+token});
 assert.equal(p.historyCalls[0][2],'/');assert.equal(p.calls.length,1);assert.equal(p.el('signin-recovery').open,true);
 await p.submit();const sent=JSON.parse(p.calls[1].options.body);assert.equal(sent.action,'email_finish');assert.equal(sent.token,token);assert.equal(sent.reset_password,false);assert.equal(p.reloaded(),1);
});
test('password reset checks confirmation, clears secrets and signs out after completion',async()=>{
 const p=await page({hash:'#pbsgui-recovery=reset.'+'b'.repeat(64)});
 p.el('signin-recovery-password').value='replacement fixture password';p.el('signin-recovery-confirm').value='wrong';await p.submit();assert.equal(p.calls.length,1);assert.match(p.el('signin-recovery-status').textContent,/do not match/);assert.equal(p.el('signin-recovery-password').value,'');
 p.el('signin-recovery-password').value=p.el('signin-recovery-confirm').value='replacement fixture password';await p.submit();const sent=JSON.parse(p.calls[1].options.body);assert.equal(sent.reset_password,true);assert.equal(sent.password,'replacement fixture password');assert.equal(p.calls[2].options.method,'DELETE');assert.equal(p.reloaded(),1);
});
test('invalid or plaintext callbacks never redeem and closing drops the stored capability',async()=>{
 const invalid=await page({hash:'#pbsgui-recovery=login.bad'});assert.equal(invalid.calls.length,1);assert.equal(invalid.el('signin-recovery-submit').disabled,true);invalid.el('signin-recovery-cancel').onclick();invalid.el('forgot-password').onclick();assert.equal(invalid.el('signin-recovery-submit').disabled,false);
 const http=await page({hash:'#pbsgui-recovery=login.'+'a'.repeat(64),protocol:'http:'});assert.equal(http.calls.length,1);assert.equal(http.el('signin-recovery-submit').disabled,true);await assert.rejects(http.context.window.pbsgui.emailAuth('email_start',{username:'fixture'}),/require HTTPS/);assert.equal(http.calls.length,1);
 const closed=await page({hash:'#pbsgui-recovery=login.'+'a'.repeat(64)});closed.el('signin-recovery-cancel').onclick();closed.context.window.LoginRecovery.callback();assert.equal(closed.el('signin-recovery').open,false);assert.equal(closed.calls.length,1);
});
test('desktop uses typed unauthenticated email requests without waiting for application sign in',async()=>{
 const p=await page({native:true});p.el('magic-login').onclick();p.el('signin-recovery-identifier').value='fixture';await p.submit();const call=p.calls.at(-1);assert.equal(call.name,'app_auth');assert.equal(call.request.request,'auth_email_start');assert.equal(call.request.username,'fixture');assert.equal(call.request.reset_password,false);
});
