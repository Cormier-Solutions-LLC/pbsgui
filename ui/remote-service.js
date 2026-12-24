// Three-step, administrator-only service bootstrap; passwords stay in this attempt.
(()=>{
 "use strict";
 const $=id=>document.getElementById(id),invoke=(...args)=>window.pbsgui.invoke(...args);
 let step=0,review=null,busy=false,operation=null,timer=null,epoch=0,polling=false,upgradeAgent=null;
 window.addEventListener('DOMContentLoaded',()=>{
  const form=document.createElement('form');form.id='remote-service-form';form.noValidate=true;form.className='hidden';
  form.innerHTML=`<h2 id="remote-heading">Install a remote backup service</h2>
   <p id="remote-step-title" class="muted"></p><nav class="cui-wizard-progress" aria-label="Remote installation steps"><button id="remote-indicator-0" type="button">1. Server and credentials</button><button id="remote-indicator-1" type="button">2. Access and options</button><button id="remote-indicator-2" type="button">3. Confirm and install</button></nav>
   <section id="remote-step-0"><h3>1. Server and credentials</h3>
    <p>Use a Windows administrator on the SQL host. Credentials are used for this attempt only and are never saved. WinRM must already be enabled on the server.</p>
    <label>Server DNS name<input id="remote-server" autocomplete="off" placeholder="db01.example.com"></label>
    <label>Connection<select id="remote-transport"><option value="https">WinRM HTTPS — validate certificate</option><option value="kerberos">Domain Kerberos — encrypted WinRM</option></select></label>
    <label>WinRM port<input id="remote-port" type="number" min="1" max="65535" value="5986"></label>
    <label>Windows username<input id="remote-user" autocomplete="off" placeholder="DOMAIN\\Administrator"></label>
    <label>Password<input id="remote-password" type="password" autocomplete="off"></label>
    <p class="help muted">HTTPS validates the server certificate. Kerberos requires the DNS name and domain trust. PBSGui does not disable verification or change TrustedHosts, UAC, remoting or firewall policies.</p>
   </section>
   <section id="remote-step-1" class="hidden"><h3>2. Verify access and select options</h3><div id="remote-access"></div>
    <label>Relay name<input id="remote-name" maxlength="64"></label>
    <label>Controller address reachable from the SQL host<input id="remote-controller" placeholder="backup-manager:8317"></label>
    <label>Installation folder<input id="remote-directory" readonly></label>
    <label>Dedicated SQL staging folder<input id="remote-staging"></label>
    <label class="check"><input id="remote-path" type="checkbox"> Add the service installation folder to PATH</label>
    <fieldset id="remote-staging-access"><legend>SQL staging write access (optional)</legend><div id="remote-writers"></div><p>Select only the SQL Database Engine service accounts that should write to this new staging folder. You can configure these later in Relay agents.</p></fieldset>
    <p id="remote-mode-description"></p>
   </section>
   <section id="remote-step-2" class="hidden"><h3>3. Confirm and install</h3><div id="remote-summary"></div>
    <label id="remote-confirm-label" class="check"><input id="remote-confirm" type="checkbox"><span id="remote-confirm-text"> Install the reviewed backup service and configure only the selected staging accounts.</span></label>
    <p id="remote-progress" role="status" aria-live="polite"></p><p id="remote-process-description">The installer transfers a checksum-verified package matching this controller, enrolls the service, then checks its connection. No SQL login, backup job, certificate trust or firewall setting is changed. Installation continues if this dialog is closed. After reloading the page, open Tasks to review its progress.</p>
   </section><p id="remote-error" role="alert"></p>`;
  $('services-view').append(form);
  const record=window.FormDialogs.register(form,{title:'Remote backup service',onClose:()=>{$('remote-password').value='';if(!operation){review=null;step=0;}epoch++;}});
  record.dialog.classList.add('settings-editor');
  const footer=document.createElement('footer');footer.className='settings-editor-footer';
  footer.innerHTML='<button id="remote-back" type="button">Back</button><button id="remote-close" type="button">Cancel</button><button id="remote-next" type="button" class="primary">Verify access</button><button id="remote-install" type="button" class="primary">Install service</button><button id="remote-another" type="button">Install on another server</button>';
  record.dialog.append(footer);
  const role=()=>window.pbsgui.user?.role==='admin';
  function error(text){$('remote-error').textContent=text||'';}
  function state(){
   $('remote-heading').textContent=upgradeAgent?`Push upgrade: ${upgradeAgent.name}`:'Install a remote backup service';
   $('remote-install').textContent=upgradeAgent?'Push upgrade':'Install service';
   $('remote-process-description').textContent=upgradeAgent?'Transfers checksum-verified components from this controller and verifies the upgraded relay reconnects at the controller version. No new enrollment, staging cleanup, key reset or firewall change is performed. Progress is retained in Tasks.':'Transfers the matching verified service package, enrolls the new service and checks its connection. Progress is retained in Tasks.';
   $('remote-mode-description').textContent=upgradeAgent?'Requires idle jobs and transfers. Replaces service binaries using one-time Windows administrator credentials. Existing configuration, encryption keys, enrollment, staging files and access permissions are preserved.':'Installs the backup service only. Existing installations are not replaced by the new-install flow.';
   $('remote-confirm-text').textContent=upgradeAgent?' I confirm the push upgrade of this existing relay after its identity and installation have been reviewed.':' Install the reviewed backup service and configure only the selected staging accounts.';
   for(const id of ['remote-name','remote-controller','remote-staging'])$(id).readOnly=!!upgradeAgent;
   $('remote-path').disabled=!!upgradeAgent;$('remote-staging-access').classList.toggle('hidden',!!upgradeAgent);

   for(let i=0;i<3;i++)$('remote-step-'+i).classList.toggle('hidden',step!==i);
   for(let i=0;i<3;i++){const tab=$('remote-indicator-'+i);tab.disabled=busy||!!operation||i>step;tab.setAttribute('aria-current',i===step?'step':'false');}
   $('remote-step-title').textContent=['Server and credentials','Access and options','Confirm and install'][step];
   $('remote-back').hidden=step===0||!!operation;$('remote-back').disabled=busy;
   $('remote-next').hidden=step===2;$('remote-next').textContent=step===0?'Verify access':'Review installation';$('remote-next').disabled=busy;
   $('remote-install').hidden=step!==2||!!operation;$('remote-install').disabled=busy||!$('remote-confirm').checked||!review;
   $('remote-confirm-label').classList.toggle('hidden',!!operation);$('remote-another').hidden=!operation||!operation.done;
   $('remote-close').textContent=operation?'Close':'Cancel';
  }
  function target(){return {upgrade_agent:upgradeAgent?.name||null,server:$('remote-server').value.trim(),port:Number($('remote-port').value),kerberos:$('remote-transport').value==='kerberos',credentials:{username:$('remote-user').value.trim(),password:$('remote-password').value}};}
  function options(){if(upgradeAgent&&review)return {...review.options};return {name:$('remote-name').value.trim(),controller:$('remote-controller').value.trim(),install_directory:$('remote-directory').value.trim(),staging_directory:$('remote-staging').value.trim(),add_to_path:$('remote-path').checked,writer_identities:Array.from($('remote-writers').querySelectorAll('input:checked'),e=>e.value)};}
  function showInspection(value){
   const i=value.inspection;$('remote-access').textContent=`${i.computer_name} — ${i.identity}; administrator verified; ${i.installation_type}; PowerShell ${i.powershell}.`;
   $('remote-path').checked=value.options.add_to_path;$('remote-name').value=value.options.name;$('remote-directory').value=value.options.install_directory;$('remote-staging').value=value.options.staging_directory;
   if(upgradeAgent){$('remote-controller').value='Existing enrollment (preserved)';return;}
   const host=String(location.hostname||'').replace(/^\[|\]$/g,'');$('remote-controller').value=value.options.controller||(!['localhost','127.0.0.1','tauri.localhost',''].includes(host)?`${host}:8317`:'');
   const writers=$('remote-writers');writers.replaceChildren();const seen=new Set();
   for(const service of i.sql_services||[]){if(seen.has(service.account.toLowerCase()))continue;seen.add(service.account.toLowerCase());const label=document.createElement('label'),input=document.createElement('input');input.type='checkbox';input.value=service.account;label.append(input,document.createTextNode(` ${service.account} (${service.name})`));writers.append(label);}
   if(!seen.size)writers.textContent='No SQL Database Engine services discovered. Staging access can be configured later.';
  }
  function summary(value){const o=value.options,i=value.inspection;const box=$('remote-summary');box.replaceChildren();for(const text of [`Target: ${i.computer_name} (${$('remote-server').value})`,`One-time identity: ${i.identity}`,`Service: ${o.name}; version ${value.version}`,`Controller: ${upgradeAgent?'existing enrollment preserved':o.controller}`,`Install: ${o.install_directory}`,`Staging: ${o.staging_directory}`,`Mode: ${upgradeAgent?'Upgrade existing enrolled relay; preserve configuration, keys, enrollment and staged backups':'New installation'}`,`PATH: ${o.add_to_path?'add installation folder':'unchanged'}`,`Staging writers: ${o.writer_identities.join(', ')||'configure later'}`,i.controller_checked?'Controller TCP reachability verified.':'The controller relay listener will start on confirmation; remote reachability is rechecked before copying any installation files.']){const p=document.createElement('p');p.textContent=text;box.append(p);}}
  async function next(){
   if(busy||!role())return;const generation=epoch;error('');
   const t=target();if(!t.server||!t.credentials.username||!t.credentials.password){error('Enter the server and one-time Windows credentials.');return;}
   busy=true;state();try{
    const value=await invoke('preview_remote_service',{target:t,options:step===0?null:options(),previousPreview:review?.preview_token||null});if(generation!==epoch)return;
    if(step===0){showInspection(value);step=1;}else{summary(value);step=2;}$('remote-confirm').checked=false;review=value;
   }catch(e){if(generation===epoch)error(String(e));}finally{busy=false;state();}
  }
  async function poll(){
   if(polling||!operation||operation.done||!role())return;polling=true;const id=operation.id;
   try{const value=await invoke('get_remote_service_install',{id});if(operation?.id!==id)return;operation=value;$('remote-progress').textContent=`${value.phase}: ${value.message}`;if(value.done){clearInterval(timer);timer=null;window.BackupServices.load();}state();}
   catch(e){error(`Status unavailable: ${String(e)}. Do not retry installation blindly; check Relay agents and the target first.`);}finally{polling=false;}
  }
  async function install(){
   if(busy||!role()||!review||!$('remote-confirm').checked)return;busy=true;state();error('');const generation=epoch;
   try{
    const value=await invoke('install_remote_service',{target:target(),options:options(),previewToken:review.preview_token,confirmed:true});
    // Keep the response in memory only; durable progress remains available in Tasks.
    operation=value;review=null;
    $('remote-progress').textContent=value.message;if(!timer)timer=setInterval(poll,2000);if(generation===epoch)state();
   }catch(e){if(generation===epoch)error(`${String(e)}. Recheck target status before retrying; the installation is never replayed automatically.`);review=null;}
   finally{$('remote-password').value='';busy=false;state();}
  }
  function open(agent=null){
   if(!role())return;
   if(window.pbsgui.web&&location.protocol!=='https:'){$('services-status').textContent='Enable HTTPS or use the local desktop before entering remote Windows credentials.';return;}
   if(agent&&operation&&!operation.done&&upgradeAgent?.name!==agent.name){error('Wait for the current service operation to finish.');return;}
   if(agent&&(!operation||operation.done)){operation=null;review=null;upgradeAgent=agent;$('remote-server').value=agent.host||'';step=0;}
   else if(!agent&&!operation){upgradeAgent=null;}
   epoch++;error('');if(operation){step=2;$('remote-progress').textContent=operation.message||'Checking installation status…';poll();}else{step=0;review=null;$('remote-password').value='';}
   state();window.FormDialogs.open(form.id);
  }
  window.RemoteServiceWizard={upgrade:agent=>open(agent)};
  $('services-remote').onclick=()=>open();$('remote-next').onclick=next;$('remote-install').onclick=install;$('remote-back').onclick=()=>{step=Math.max(0,step-1);$('remote-confirm').checked=false;state();};$('remote-confirm').onchange=state;
  for(let i=0;i<3;i++)$('remote-indicator-'+i).onclick=()=>{if(!busy&&!operation&&i<=step){step=i;$('remote-confirm').checked=false;state();}};
  $('remote-close').onclick=()=>window.FormDialogs.close(form.id);$('remote-transport').onchange=()=>{$('remote-port').value=$('remote-transport').value==='kerberos'?'5985':'5986';review=null;};
  for(const id of ['remote-server','remote-user','remote-password','remote-port'])$(id).oninput=()=>{review=null;};
  $('remote-another').onclick=()=>{operation=null;review=null;upgradeAgent=null;step=0;$('remote-password').value='';$('remote-confirm').checked=false;state();};
  form.onsubmit=e=>{e.preventDefault();if(step<2)next();else install();};
  const permission=()=>{$('services-remote').classList.toggle('hidden',!role());};
  window.pbsgui.ready.then(()=>{permission();});
  window.addEventListener('pbsgui-signed-in',()=>{epoch++;$('remote-password').value='';review=null;permission();if(!role())window.FormDialogs.close(form.id);});
  state();
 });
})();
