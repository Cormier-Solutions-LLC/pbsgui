// Shared one-time credentials, individual access reviews, engine-owned batch execution.
(()=>{
 "use strict";
 const $=id=>document.getElementById(id),invoke=(...args)=>window.pbsgui.invoke(...args);
 const admin=()=>window.pbsgui.user?.role==='admin';
 let rows=[],step=0,busy=false,operation=null,epoch=0,timer=null,polling=false;
 function version(value){
  const match=String(value||'').split(' ')[0].replace(/^v/,'').match(/^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?$/);
  return match?{core:match.slice(1,4).map(Number),pre:match[4]?.split('.')||[]}:null;
 }
 function older(value,current){
  const a=version(value),b=version(current);if(!a||!b)return null;
  for(let i=0;i<3;i++)if(a.core[i]!==b.core[i])return a.core[i]<b.core[i];
  if(!a.pre.length||!b.pre.length)return !!a.pre.length&&!b.pre.length;
  for(let i=0;i<Math.max(a.pre.length,b.pre.length);i++){
   const x=a.pre[i],y=b.pre[i];if(x===y)continue;if(x===undefined||y===undefined)return x===undefined;
   const xn=/^\d+$/.test(x),yn=/^\d+$/.test(y);
   return xn&&yn?Number(x)<Number(y):xn!==yn?xn:x<y;
  }
  return false;
 }
 window.addEventListener('DOMContentLoaded',()=>{
  const form=document.createElement('form');form.id='relay-batch-form';form.noValidate=true;form.className='hidden';
  form.innerHTML=`<nav class="pbsgui-wizard-progress" aria-label="Push upgrade all steps"><button type="button" id="relay-batch-tab-0">1. Relays and credentials</button><button type="button" id="relay-batch-tab-1">2. Access review</button><button type="button" id="relay-batch-tab-2">3. Upgrade progress</button></nav>
   <section id="relay-batch-credentials"><p>Upgrade selected relays to this controller's published version. Enter one Windows administrator account that can access the selected servers. Credentials are used only for this batch and are never saved. WinRM must already work.</p>
    <label>Connection<select id="relay-batch-transport"><option value="https">WinRM HTTPS — validate certificate</option><option value="kerberos">Domain Kerberos — encrypted WinRM</option></select></label>
    <label>WinRM port<input id="relay-batch-port" type="number" min="1" max="65535" value="5986"></label>
    <label>Windows username<input id="relay-batch-user" autocomplete="off" placeholder="DOMAIN\\Administrator"></label>
    <label>Password<input id="relay-batch-password" type="password" autocomplete="off"></label>
    <p class="muted">You can edit each server's DNS name, including its full domain name for Kerberos. Relays needing different credentials can be upgraded in a separate batch. HTTPS certificate validation and existing trust policies remain enabled.</p></section>
   <p id="relay-batch-description"></p><div class="table-wrap"><table><thead><tr><th>Include</th><th>Relay</th><th>Server DNS name</th><th>Status</th></tr></thead><tbody id="relay-batch-rows"></tbody></table></div>
   <label id="relay-batch-confirm-label" class="check"><input id="relay-batch-confirm" type="checkbox"> Upgrade the reviewed relays one at a time. Existing configuration, enrollment, keys and staged backups are preserved.</label>
   <p id="relay-batch-status" role="status" aria-live="polite"></p><p id="relay-batch-error" role="alert"></p>`;
  $('services-view').append(form);
  const record=window.FormDialogs.register(form,{title:'Push upgrade all relay agents',onClose:()=>{epoch++;$('relay-batch-password').value='';if(!operation){for(const row of rows)row.review=null;step=0;}}});
  record.dialog.classList.add('settings-editor');
  const footer=document.createElement('footer');footer.className='settings-editor-footer';footer.innerHTML='<button id="relay-batch-back" type="button">Back</button><button id="relay-batch-close" type="button">Cancel</button><button id="relay-batch-verify" type="button" class="primary">Verify access</button><button id="relay-batch-start" type="button" class="primary">Push upgrades</button>';
  record.dialog.append(footer);
  function error(text){$('relay-batch-error').textContent=text||'';}
  function state(){
   for(let i=0;i<3;i++){const tab=$('relay-batch-tab-'+i);tab.disabled=busy||!!operation||i>step;tab.setAttribute('aria-current',i===step?'step':'false');}
   $('relay-batch-credentials').classList.toggle('hidden',step!==0);
   $('relay-batch-confirm-label').classList.toggle('hidden',step!==1);
   $('relay-batch-back').hidden=step!==1;$('relay-batch-back').disabled=busy;
   $('relay-batch-verify').hidden=step!==0;$('relay-batch-verify').disabled=busy;
   $('relay-batch-start').hidden=step!==1;$('relay-batch-start').disabled=busy||!$('relay-batch-confirm').checked||!rows.some(r=>r.review&&r.selected);
   $('relay-batch-close').textContent=operation?'Close':'Cancel';
   for(const id of ['relay-batch-transport','relay-batch-port','relay-batch-user','relay-batch-password'])$(id).disabled=busy||!!operation;
   $('relay-batch-description').textContent=step===0?'Select the relays to review. Offline, unmanaged, current or newer relays are skipped.':step===1?'Confirm the relays whose access checks passed. Failed checks are excluded. Jobs, restores and transfers must be idle before starting.':'The controller owns this queue, so it continues if this dialog or browser closes. Open Tasks after a reload for durable results. Failed installations are not automatically retried.';
   for(const row of rows){if(row.check)row.check.disabled=busy||!!operation||!row.eligible||(step===1&&!row.review);if(row.host)row.host.disabled=busy||step!==0||!row.eligible;}
  }
  function renderRows(){
   const body=$('relay-batch-rows');body.replaceChildren();
   for(const row of rows){
    const tr=document.createElement('tr'),include=document.createElement('td'),name=document.createElement('td'),server=document.createElement('td'),status=document.createElement('td');
    const check=document.createElement('input');check.type='checkbox';check.checked=row.selected;check.setAttribute('aria-label',`Include ${row.agent.name}`);check.onchange=()=>{row.selected=check.checked;$('relay-batch-confirm').checked=false;state();};row.check=check;include.append(check);
    name.textContent=`${row.agent.name} (${row.agent.version||'unknown version'})`;
    const host=document.createElement('input');host.value=row.server;host.autocomplete='off';host.setAttribute('aria-label',`Server DNS name for ${row.agent.name}`);host.oninput=()=>{row.server=host.value.trim();row.review=null;};row.host=host;server.append(host);
    status.textContent=row.message;row.status=status;tr.append(include,name,server,status);body.append(tr);
   }
   state();
  }
  function target(row){return {upgrade_agent:row.agent.name,server:row.server,port:Number($('relay-batch-port').value),kerberos:$('relay-batch-transport').value==='kerberos',credentials:{username:$('relay-batch-user').value.trim(),password:$('relay-batch-password').value}};}
  async function verify(){
   if(busy||operation||!admin())return;error('');const selected=rows.filter(r=>r.selected&&r.eligible);
   if(!selected.length||selected.length>64){error('Select 1–64 relays for this batch.');return;}
   if(!$('relay-batch-user').value.trim()||!$('relay-batch-password').value){error('Enter one-time Windows administrator credentials.');return;}
   const revision=epoch;busy=true;state();
   try{
    for(const row of selected){
     if(revision!==epoch||!admin())return;
     const previous=row.review?.preview_token||null;row.review=null;row.status.textContent='Checking access…';
     try{const result=await invoke('preview_remote_service',{target:target(row),options:null,previousPreview:previous});if(revision!==epoch||!admin())return;row.review=result;row.message=`Ready: ${result.inspection.computer_name} — ${result.inspection.identity}; install ${result.version}`;}
     catch(e){if(revision!==epoch||!admin())return;row.selected=false;row.check.checked=false;row.message=`Access check failed: ${String(e)}`;}
     row.status.textContent=row.message;
    }
    if(revision===epoch){step=1;$('relay-batch-confirm').checked=false;$('relay-batch-status').textContent=`${selected.filter(r=>r.review).length}/${selected.length} relays ready. No installations have started.`;}
   }finally{busy=false;state();}
  }
  function showProgress(value){
   $('relay-batch-status').textContent=value.message;
   for(const result of value.agents||[]){const row=rows.find(r=>r.agent.name===result.name);if(row){row.message=`${result.phase}: ${result.message}`;row.status.textContent=row.message;}}
  }
  async function poll(){
   if(polling||!operation||operation.done||!admin())return;polling=true;const id=operation.id,revision=epoch;
   try{const value=await invoke('get_remote_service_install',{id});if(operation?.id!==id||revision!==epoch||!admin())return;operation=value;showProgress(value);if(value.done){clearInterval(timer);timer=null;window.BackupServices.load();}state();}
   catch(e){if(revision===epoch&&admin())error(`Status unavailable: ${String(e)}. The queue continues in the engine; review Tasks before retrying.`);}finally{polling=false;}
  }
  async function start(){
   if(busy||operation||!admin()||!$('relay-batch-confirm').checked)return;
   const selected=rows.filter(r=>r.selected&&r.review);if(!selected.length)return;
   const upgrades=selected.map(row=>({target:target(row),options:row.review.options,preview_token:row.review.preview_token}));
   busy=true;state();error('');const revision=epoch;
   try{const value=await invoke('install_remote_service_upgrades',{upgrades,confirmed:true});operation=value;for(const row of rows)row.review=null;if(revision===epoch&&admin()){step=2;showProgress(value);}if(!timer)timer=setInterval(poll,2000);}
   catch(e){if(revision===epoch&&admin())error(`${String(e)}. Check Tasks and the relays before retrying.`);for(const row of rows)row.review=null;}
   finally{$('relay-batch-password').value='';busy=false;state();}
  }
  function open(agents,current){
   if(!admin())return;
   if(window.pbsgui.web&&location.protocol!=='https:'){$('services-status').textContent='Enable HTTPS or use the local desktop before entering remote Windows credentials.';return;}
   epoch++;error('');
   if(operation&&!operation.done){step=2;poll();}
   else{
    operation=null;step=0;$('relay-batch-password').value='';$('relay-batch-confirm').checked=false;$('relay-batch-status').textContent='';
    rows=agents.map(agent=>{const old=older(agent.version,current),eligible=agent.connected&&agent.managed&&old===true;return {agent,server:agent.host||'',eligible,selected:eligible,review:null,message:!agent.connected?'Skipped: offline':!agent.managed?'Skipped: unmanaged relay':old===null?'Skipped: unknown version':!old?'Skipped: current or newer version':'Ready for access check'};});
    renderRows();
   }
   state();window.FormDialogs.open(form.id);
  }
  $('relay-batch-verify').onclick=verify;$('relay-batch-start').onclick=start;$('relay-batch-close').onclick=()=>window.FormDialogs.close(form.id);
  $('relay-batch-back').onclick=()=>{if(!busy){step=0;$('relay-batch-confirm').checked=false;state();}};$('relay-batch-confirm').onchange=state;
  for(let i=0;i<3;i++)$('relay-batch-tab-'+i).onclick=()=>{if(!busy&&!operation&&i<=step){step=i;$('relay-batch-confirm').checked=false;state();}};
  const invalidate=()=>{for(const row of rows)row.review=null;$('relay-batch-confirm').checked=false;state();};
  $('relay-batch-transport').onchange=()=>{$('relay-batch-port').value=$('relay-batch-transport').value==='kerberos'?'5985':'5986';invalidate();};
  for(const id of ['relay-batch-user','relay-batch-password','relay-batch-port'])$(id).oninput=invalidate;
  form.onsubmit=e=>{e.preventDefault();if(step===0)verify();else if(step===1)start();};
  window.addEventListener('pbsgui-signed-in',()=>{epoch++;$('relay-batch-password').value='';for(const row of rows)row.review=null;if(!admin()){operation=null;rows=[];renderRows();if(timer)clearInterval(timer);timer=null;window.FormDialogs.close(form.id);}});
  window.RelayUpgradeBatch={open,older};state();
 });
})();
