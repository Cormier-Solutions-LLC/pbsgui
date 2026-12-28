// Administrator-only service bootstrap and manual enrollment.
(()=>{
 "use strict";
 const $=id=>document.getElementById(id),invoke=(...args)=>window.pbsgui.invoke(...args);
 // Static local commands only: do not interpolate exception text, credentials or target input into scripts.
 const diagnostics=[
  {code:'DEPLOY_UNSAFE_DIRECTORY_ACL',match:/untrusted write access|trusted (?:administrator or system )?owner|trusted ownership|reparse point/i,title:'Unsafe installation path permissions',guide:'On the affected Windows host, inspect Program Files owner and access rules. Compare them with your approved Windows baseline; have the administrator correct only the noncompliant entries. Never reset permissions recursively or grant Users write access. Retry only after the policy is corrected.',commands:['Get-Acl -LiteralPath $env:ProgramFiles | Format-List Owner, AccessToString','icacls.exe "$env:ProgramFiles"']},
  {code:'CONNECTION_CERTIFICATE',match:/certificate|ssl|tls|0x80090325/i,title:'Certificate validation failed',guide:'Verify the server DNS name, certificate validity, listener certificate and trust chain. Use the approved CA and a valid server-authentication certificate. For a service-only host without WinRM trust, choose Manual installation or an approved management channel and verify the controller fingerprint during enrollment.',commands:['winrm enumerate winrm/config/listener','Get-ChildItem Cert:\\LocalMachine\\My | Select-Object Subject, Thumbprint, NotBefore, NotAfter']},
  {code:'CONNECTION_AUTHENTICATION',match:/access is denied|logon failure|credentials|elevated administrator|authorization|unauthorized|authentication failed/i,title:'Authentication or administrator access failed',guide:'Confirm the Windows account is authorized for the selected server and has an elevated administrator token. Return to Server and credentials to enter a corrected credential. Do not change UAC policy or repeatedly retry rejected credentials.',commands:['whoami.exe /user','whoami.exe /groups']},
  {code:'CONNECTION_DNS',match:/dns|name resolution|no such host|host is unknown|cannot resolve/i,title:'Server name could not be resolved',guide:'On the PBSGui controller, verify DNS resolution for the specified server and use the correct DNS name; Kerberos requires a domain-trusted FQDN.',commands:['Get-DnsClientServerAddress | Select-Object InterfaceAlias, AddressFamily, ServerAddresses']},
  {code:'CONNECTION_WINRM_UNREACHABLE',match:/winrm|ws-management|cannot connect|timed? out|timeout|unreachable|connection refused|destination specified/i,title:'WinRM destination unavailable',guide:'On the target, inspect the WinRM service, configured listeners and firewall policy. Confirm the selected transport and port match your organization’s approved configuration; involve the server administrator if no listener is configured. From the controller verify DNS and route/firewall reachability for that port. Alternatively select a manual or managed installation.',commands:['Get-Service -Name WinRM','winrm enumerate winrm/config/listener','Get-NetConnectionProfile','Get-NetFirewallRule -DisplayGroup "Windows Remote Management" | Select-Object DisplayName, Enabled, Profile, Direction, Action']},
  {code:'DEPLOY_DISK_SPACE',match:/free is required|disk space|insufficient space/i,title:'Insufficient disk space',guide:'Check the installation and staging volumes. Free space according to the change plan or choose another dedicated staging volume; confirm at least 512 MiB on each required volume.',commands:['Get-PSDrive -PSProvider FileSystem | Select-Object Name, Root, Used, Free']},
  {code:'DEPLOY_EXISTING_SERVICE',match:/already installed|existing (?:applications|pbsgui configuration)|requires new folders|existing services/i,title:'Existing installation or staging data',guide:'Inspect the existing service and data. If this is an enrolled relay, use its supported upgrade path. Do not delete its installation or staging folders to make this check pass.',commands:['Get-Service -Name pbsgui-engine,pbsgui-web -ErrorAction Continue']},
  {code:'DEPLOY_POLICY',match:/execution policy|powershell policy|group policy|running scripts is disabled/i,title:'Local execution policy blocked verification',guide:'Review effective PowerShell policies with the controller administrator. Use an approved, signed installation method; do not weaken machine execution policy.',commands:['Get-ExecutionPolicy -List']},
  {code:'DEPLOY_CONTROLLER_REACHABILITY',match:/controller relay port|relay listener unavailable/i,title:'Relay controller not reachable',guide:'Verify the controller relay listener is configured and the SQL host has approved outbound reachability to its relay port. Confirm the address in the installation options.',commands:['Get-NetConnectionProfile','Get-NetIPConfiguration']},
  {code:'DEPLOY_REVIEW_EXPIRED',match:/review (?:expired|has expired)|changed or expired|start again|start a new access review/i,title:'Access review expired or changed',guide:'Return to Server and credentials and run a fresh verification. The previous review cannot authorize an installation.',commands:[]},
 ];
 const fallback={code:'DEPLOY_PREFLIGHT_FAILED',title:'Access verification failed',guide:'Review the reported error and target configuration. Correct the issue using your approved local administration process, then retry the read-only access check. Installation has not started.',commands:[]};
 const alternate=(method,isUpgrade)=>({
  code:'LOCAL_INSTALLATION',
  title:method==='managed'?'Install through your approved management platform':'Install locally or through an existing administrator session',
  guide:isUpgrade
   ?'Wait for jobs and transfers to finish, then run the service installer on the existing relay. Refresh Relay agents and verify it reconnects at the expected version. Do not create a new enrollment.'
   :'Run the service installer as an administrator on the SQL host and select the enrollment JSON. Compare the displayed fingerprint with the controller before accepting it. Refresh Relay agents to verify the connection, then delete the downloaded JSON.',
  commands:[]
 });
 function diagnosticScript(d){
  if(!d?.commands.length)return '';
  return ['# PBSGui local read-only diagnostics','# Version: 1.0.0 (RC36) | Updated: 2026-12-25','# Windows PowerShell 5.1+; run on the indicated authorized host.','# Output: console; no credentials, persistent files, policy or service changes.','[CmdletBinding()]','param()','Set-StrictMode -Version Latest',"$ErrorActionPreference = 'Stop'",'try {',...d.commands.flatMap(c=>['    '+c,...(/^(?:icacls\.exe|winrm |whoami\.exe)/.test(c)?["    if ($LASTEXITCODE -ne 0) { throw ('Native diagnostic failed (exit {0}).' -f $LASTEXITCODE) }"]:[])]),"    Write-Output '[INFO] Diagnostic collection completed. Review the output before making any changes.'",'    exit 0','} catch {','    Write-Error -ErrorAction Continue $_.Exception.Message','    exit 1','}'].join('\r\n')+'\r\n';
 }
 let step=0,review=null,busy=false,operation=null,timer=null,epoch=0,polling=false,upgradeAgent=null,diagnostic=null,failedStep=0;
 let handoffReady=false, handoffCreated=false;
 let handoffFirewall=false;
 window.addEventListener('DOMContentLoaded',()=>{
  const form=document.createElement('form');form.id='remote-service-form';form.noValidate=true;form.className='hidden';
  form.innerHTML=`<h2 id="remote-heading">Install a remote backup service</h2>
   <p id="remote-step-title" class="muted"></p><nav class="pbsgui-wizard-progress" aria-label="Remote installation steps"><button id="remote-indicator-0" type="button">1. Server and credentials</button><button id="remote-indicator-3" type="button" class="hidden">2. Diagnostics and remediation</button><button id="remote-indicator-1" type="button">2. Access and options</button><button id="remote-indicator-2" type="button">3. Confirm and install</button></nav>
   <section id="remote-step-0"><h3>1. Server and credentials</h3>
    <p>Choose how to install the backup service. Automated installation requires approved existing WinRM access; other methods guide local installation and enrollment.</p>
    <label>Installation<select id="remote-existing"><option value="">Enroll a new relay</option></select></label>
    <label>Server DNS name<input id="remote-server" autocomplete="off" placeholder="db01.example.com"></label>
    <label>Connection<select id="remote-transport"><option value="https">WinRM HTTPS — validate certificate</option><option value="kerberos">Domain Kerberos — encrypted WinRM</option><option value="manual">Manual — local console, RDP or existing SSH session</option><option value="managed">Existing authorized management platform</option></select></label>
    <div id="remote-winrm-fields"><label>WinRM port<input id="remote-port" type="number" min="1" max="65535" value="5986"></label>
    <label>Windows username<input id="remote-user" autocomplete="off" placeholder="DOMAIN\\Administrator"></label>
    <label>Password<input id="remote-password" type="password" autocomplete="off"></label>
    <p class="help muted">HTTPS validates the server certificate. Kerberos requires the DNS name and domain trust. For self-signed certificates, use a trusted CA or the manual enrollment path with fingerprint verification. PBSGui does not change TrustedHosts, UAC, remoting or firewall policies.</p></div>
   </section>
   <section id="remote-step-3" class="hidden"><h3 id="remote-diagnostic-heading">2. Diagnostics and remediation</h3>
    <p id="remote-diagnostic-target" class="muted"></p><h4 id="remote-diagnostic-title"></h4><p id="remote-diagnostic-code" class="muted"></p>
    <p id="remote-diagnostic-guide"></p><p id="remote-diagnostic-original" role="alert"></p>
    <div id="remote-script-tools" class="hidden"><label>Local diagnostic script<textarea id="remote-diagnostic-script" readonly rows="10"></textarea></label>
    <button id="remote-copy-script" type="button">Copy script</button> <button id="remote-download-script" type="button">Download script</button><p id="remote-script-status" role="status"></p></div>
    <div id="remote-handoff" class="hidden">
     <p><a id="remote-service-installer" class="hidden" target="_blank" rel="noopener">Download service-only installer</a></p>
     <p id="remote-handoff-status" role="status"></p>
     <button id="remote-handoff-retry" class="hidden" type="button">Retry loading setup</button>
     <fieldset id="remote-handoff-enrollment">
      <legend>Private service enrollment</legend>
      <label>Service name<input id="remote-handoff-name" required maxlength="64" pattern="[A-Za-z0-9-]+"></label>
      <label>Controller address reachable from the SQL host<input id="remote-handoff-controller" required placeholder="backup-manager:8317"></label>
      <div id="remote-handoff-firewall" class="hidden">
       <label>SQL host address for controller firewall<input id="remote-handoff-sql-host" maxlength="253" placeholder="db01.example.com"></label>
       <p>Use the source IP the controller sees, or a hostname that resolves to one IP. Enrollment allows that address to reach the relay port.</p>
      </div>
      <label class="check"><input id="remote-handoff-confirm" type="checkbox" role="switch"> Create a private enrollment for this service.</label>
      <button id="remote-handoff-create" class="primary" type="submit">Create enrollment JSON</button>
     </fieldset>
     <p id="remote-handoff-download"></p>
    </div>
    <button id="remote-change-method" type="button">Change connection method</button>
   </section>
   <section id="remote-step-1" class="hidden"><h3 id="remote-options-heading">2. Verify access and select options</h3><div id="remote-access"></div>
    <label>Relay name<input id="remote-name" maxlength="64"></label>
    <label>Controller address reachable from the SQL host<input id="remote-controller" placeholder="backup-manager:8317"></label>
   <label id="remote-firewall-source-field">SQL host address for controller firewall<input id="remote-firewall-source" maxlength="253" placeholder="db01.example.com"></label>
    <label>Installation folder<input id="remote-directory" readonly></label>
    <label>Dedicated SQL staging folder<input id="remote-staging"></label>
    <label class="check"><input id="remote-path" type="checkbox"> Add the service installation folder to PATH</label>
    <fieldset id="remote-staging-access"><legend>SQL staging write access (optional)</legend><div id="remote-writers"></div><p>Select only the SQL Database Engine service accounts that should write to this new staging folder. You can configure these later in Relay agents.</p></fieldset>
    <p id="remote-mode-description"></p>
   </section>
   <section id="remote-step-2" class="hidden"><h3 id="remote-confirm-heading">3. Confirm and install</h3><div id="remote-summary"></div>
    <label id="remote-confirm-label" class="check"><input id="remote-confirm" type="checkbox"><span id="remote-confirm-text"> Install the reviewed backup service and configure only the selected staging accounts.</span></label>
    <p id="remote-progress" role="status" aria-live="polite"></p><p id="remote-process-description">The installer transfers a checksum-verified package matching this controller, enrolls the service, then checks its connection. No SQL login, backup job, certificate trust or firewall setting is changed. Installation continues if this dialog is closed. After reloading the page, open Tasks to review its progress.</p>
   </section><p id="remote-error" role="alert"></p>`;
  $('services-view').append(form);
  const record=window.FormDialogs.register(form,{title:'Remote backup service',onClose:()=>{$('remote-password').value='';resetHandoff();if(!operation){review=null;diagnostic=null;step=0;}epoch++;}});
  record.dialog.classList.add('settings-editor');
  const footer=document.createElement('footer');footer.className='settings-editor-footer';
  footer.innerHTML='<button id="remote-back" type="button">Back</button><button id="remote-close" type="button">Cancel</button><button id="remote-next" type="button" class="primary">Verify access</button><button id="remote-install" type="button" class="primary">Install service</button><button id="remote-another" type="button">Install on another server</button>';
  record.dialog.append(footer);
  const role=()=>window.pbsgui.user?.role==='admin';
  function error(text){$('remote-error').textContent=text||'';}
  const method=()=>$('remote-transport').value;
  const handoff=()=>['manual','managed'].includes(method());
  const onHandoff=()=>step===3&&diagnostic?.code==='LOCAL_INSTALLATION';
  function resetHandoff() {
   handoffReady=false;
   handoffCreated=false;
   handoffFirewall=false;
   $('remote-handoff-confirm').checked=false;
   $('remote-handoff-download').replaceChildren();
  }
  async function loadHandoff() {
   busy=true;
   handoffReady=false;
   const generation=epoch;
   const status=$('remote-handoff-status'),retry=$('remote-handoff-retry');
   status.textContent='Loading controller setup…';
   retry.classList.add('hidden');
   state();
   try {
    const setup=await invoke('get_backup_service_setup');
    if(generation!==epoch||!role())return;
    const hasInstaller=window.BackupServices.showInstaller($('remote-service-installer'), setup.build);
    const controller=$('remote-handoff-controller');
    if(!controller.value)controller.value=window.BackupServices.controllerAddress(setup.port);
    handoffFirewall=!!setup.controller_firewall&&!upgradeAgent;
    handoffReady=true;
    status.textContent=hasInstaller?'':'A service installer is unavailable for this controller build.';
   } catch(e) {
    if(generation!==epoch||!role())return;
    status.textContent=e?.message||String(e);
    retry.classList.remove('hidden');
    await window.BackupServices.showControllerInstaller($('remote-service-installer'));
   } finally {
    busy=false;
    state();
   }
  }
  async function createHandoffEnrollment() {
   if(!onHandoff()||busy||!role()||upgradeAgent||!handoffReady||handoffCreated)return;
   const name=$('remote-handoff-name'),controller=$('remote-handoff-controller'),sqlHost=$('remote-handoff-sql-host');
   if(!name.reportValidity()||!controller.reportValidity()||(handoffFirewall&&!sqlHost.reportValidity()))return;
   const generation=epoch;
   busy=true;
   const status=$('remote-handoff-status');
   status.textContent='Creating enrollment…';
   state();
   try {
    const enrollment=await window.BackupServices.enroll({
     name:name.value.trim(), controller:controller.value.trim(), confirmed:$('remote-handoff-confirm').checked,
     sqlHost:handoffFirewall?sqlHost.value.trim():undefined
    });
    if(generation!==epoch||!role())return;
    if(!enrollment){status.textContent='An enrollment is already in progress.';return;}
    $('remote-handoff-download').replaceChildren(enrollment.link);
    $('remote-handoff-confirm').checked=false;
    handoffCreated=true;
    status.textContent=enrollment.firewallAddress
     ? `Enrollment created. The controller firewall allows ${enrollment.firewallAddress} to reach the relay port. Keep the JSON private.`
     : 'Enrollment created. Keep the JSON private.';
   } catch(e) {
    if(generation===epoch)status.textContent=e?.message||String(e);
   } finally {
    busy=false;
    state();
   }
  }
  function showDiagnostic(d,message=''){
   diagnostic=d;step=3;
   $('remote-diagnostic-target').textContent='Target: '+$('remote-server').value.trim();
   $('remote-diagnostic-title').textContent=d.title;
   $('remote-diagnostic-code').textContent=d.code;
   $('remote-diagnostic-guide').textContent=d.guide;
   $('remote-diagnostic-original').textContent=message;
   $('remote-diagnostic-script').value=diagnosticScript(d);
   $('remote-script-tools').classList.toggle('hidden',!$('remote-diagnostic-script').value);
   $('remote-script-status').textContent='';
  }
  function state(){
   $('remote-heading').textContent=upgradeAgent?`Push upgrade: ${upgradeAgent.name}`:'Install a remote backup service';
   $('remote-install').textContent=upgradeAgent?'Push upgrade':'Install service';
   $('remote-process-description').textContent=upgradeAgent?'Transfers checksum-verified components from this controller and verifies the upgraded relay reconnects at the controller version. No new enrollment, staging cleanup, key reset or firewall change is performed. Progress is retained in Tasks.':'Transfers the matching verified service package, enrolls the new service and checks its connection. Progress is retained in Tasks.';
   $('remote-mode-description').textContent=upgradeAgent?'Requires idle jobs and transfers and a verified existing enrollment. Configuration, encryption keys, staging files and access permissions are preserved.':'Installs and enrolls a new backup service.';
   $('remote-confirm-text').textContent=upgradeAgent?' I confirm the push upgrade of this existing relay after its identity and installation have been reviewed.':' Install the reviewed backup service and configure only the selected staging accounts.';
   for(const id of ['remote-name','remote-controller','remote-staging'])$(id).readOnly=!!upgradeAgent;
   $('remote-path').disabled=!!upgradeAgent;$('remote-staging-access').classList.toggle('hidden',!!upgradeAgent);
   $('remote-firewall-source-field').classList.toggle('hidden',!!upgradeAgent);
   $('remote-firewall-source').disabled=!!upgradeAgent;

   $('remote-winrm-fields').classList.toggle('hidden',handoff());
   const local=onHandoff();
   $('remote-handoff').classList.toggle('hidden',!local);
   $('remote-diagnostic-code').classList.toggle('hidden',local);
   $('remote-diagnostic-heading').textContent=local?'2. Manual installation':'2. Diagnostics and remediation';
   $('remote-indicator-3').textContent=$('remote-diagnostic-heading').textContent;
   $('remote-handoff-enrollment').classList.toggle('hidden',!!upgradeAgent);
   $('remote-handoff-enrollment').disabled=busy||!handoffReady||handoffCreated||!!upgradeAgent;
   $('remote-handoff-firewall').classList.toggle('hidden',!handoffFirewall);
   $('remote-handoff-sql-host').required=handoffFirewall;
   $('remote-handoff-sql-host').disabled=!handoffFirewall;
   for(let i=0;i<4;i++)$('remote-step-'+i).classList.toggle('hidden',step!==i);
   $('remote-indicator-3').classList.toggle('hidden',!diagnostic);
   const offset=diagnostic?1:0;
   $('remote-indicator-1').textContent=(2+offset)+'. Access and options';$('remote-options-heading').textContent=(2+offset)+'. Verify access and select options';
   $('remote-indicator-2').textContent=(3+offset)+'. Confirm and install';$('remote-confirm-heading').textContent=(3+offset)+'. Confirm and install';
   for(let i=0;i<4;i++){const tab=$('remote-indicator-'+i);tab.disabled=busy||!!operation||(i===3?!diagnostic||step!==3:step===3?i!==0&&i!==failedStep:i>step);tab.setAttribute('aria-current',i===step?'step':'false');}
   $('remote-step-title').textContent=['Server and credentials','Access and options','Confirm and install',local?'Manual installation':'Diagnostics and remediation'][step];
   $('remote-back').hidden=step===0||!!operation;$('remote-back').disabled=busy;
   $('remote-next').hidden=step===2||(step===3&&handoff());$('remote-next').textContent=step===0?(handoff()?'Open manual installation':'Verify access'):step===3?'Retry verification':'Review installation';$('remote-next').disabled=busy;
   $('remote-install').hidden=step!==2||!!operation;$('remote-install').disabled=busy||!$('remote-confirm').checked||!review;
   $('remote-confirm-label').classList.toggle('hidden',!!operation);$('remote-another').hidden=!operation||!operation.done;
   $('remote-close').textContent=operation?'Close':'Cancel';
  }
  function target(){return {upgrade_agent:upgradeAgent?.name||null,server:$('remote-server').value.trim(),port:Number($('remote-port').value),kerberos:$('remote-transport').value==='kerberos',credentials:{username:$('remote-user').value.trim(),password:$('remote-password').value}};}
  function options(){if(upgradeAgent&&review)return {...review.options};return {name:$('remote-name').value.trim(),controller:$('remote-controller').value.trim(),sql_host:$('remote-firewall-source').value.trim()||null,install_directory:$('remote-directory').value.trim(),staging_directory:$('remote-staging').value.trim(),add_to_path:$('remote-path').checked,writer_identities:Array.from($('remote-writers').querySelectorAll('input:checked'),e=>e.value)};}
  function showInspection(value){
   const i=value.inspection;$('remote-access').textContent=`${i.computer_name} — ${i.identity}; administrator verified; ${i.installation_type}; PowerShell ${i.powershell}.`;
   $('remote-path').checked=value.options.add_to_path;$('remote-name').value=value.options.name;$('remote-directory').value=value.options.install_directory;$('remote-staging').value=value.options.staging_directory;
   if(upgradeAgent){$('remote-controller').value='Existing enrollment (preserved)';return;}
   $('remote-firewall-source').value=value.options.sql_host||$('remote-server').value.trim();
   const host=String(location.hostname||'').replace(/^\[|\]$/g,'');$('remote-controller').value=value.options.controller||(!['localhost','127.0.0.1','tauri.localhost',''].includes(host)?`${host}:8317`:'');
   const writers=$('remote-writers');writers.replaceChildren();const seen=new Set();
   for(const service of i.sql_services||[]){if(seen.has(service.account.toLowerCase()))continue;seen.add(service.account.toLowerCase());const label=document.createElement('label'),input=document.createElement('input');input.type='checkbox';input.value=service.account;label.append(input,document.createTextNode(` ${service.account} (${service.name})`));writers.append(label);}
   if(!seen.size)writers.textContent='No SQL Database Engine services discovered. Staging access can be configured later.';
  }
  function summary(value){const o=value.options,i=value.inspection;const box=$('remote-summary');box.replaceChildren();for(const text of [`Target: ${i.computer_name} (${$('remote-server').value})`,`One-time identity: ${i.identity}`,`Service: ${o.name}; version ${value.version}`,`Controller: ${upgradeAgent?'existing enrollment preserved':o.controller}`,`Install: ${o.install_directory}`,`Staging: ${o.staging_directory}`,`Mode: ${upgradeAgent?'Upgrade existing enrolled relay; preserve configuration, keys, enrollment and staged backups':'New installation'}`,`PATH: ${o.add_to_path?'add installation folder':'unchanged'}`,`Staging writers: ${o.writer_identities.join(', ')||'configure later'}`,...(!upgradeAgent&&value.firewall_address?[`Controller firewall: allow ${value.firewall_address} to reach the relay port. The SQL host checks reachability before any installer files are copied.`]:[])]){const p=document.createElement('p');p.textContent=text;box.append(p);}}
  async function next(){
   if(busy||!role())return;const generation=epoch;error('');
   if(step===3&&handoff())return;
   if(step===0&&handoff()){
    if(!$('remote-server').value.trim()){error('Enter the designated server DNS name.');return;}
    $('remote-password').value='';review=null;failedStep=0;
    resetHandoff();
    const targetName=$('remote-server').value.trim().split('.')[0];
    $('remote-handoff-name').value=/^[A-Za-z0-9-]{1,64}$/.test(targetName)?targetName:'';
    $('remote-handoff-controller').value='';
    $('remote-handoff-sql-host').value=$('remote-server').value.trim();
    showDiagnostic(alternate(method(),!!upgradeAgent));
    await loadHandoff();
    return;
   }
   const attempt=step===3?failedStep:step;
   const t=target();if(!t.server||!t.credentials.username||!t.credentials.password){step=0;error('Enter the server and one-time Windows credentials.');state();return;}
   busy=true;state();try{
    const value=await invoke('preview_remote_service',{target:t,options:attempt===0?null:options(),previousPreview:attempt===0?null:review?.preview_token||null});if(generation!==epoch)return;
    diagnostic=null;
    if(attempt===0){showInspection(value);step=1;}else{summary(value);step=2;}$('remote-confirm').checked=false;review=value;
   }catch(e){if(generation===epoch){
    const message=String(e).split(t.credentials.password).join('[redacted]').slice(0,4000);
    const d=diagnostics.find(item=>item.match.test(message))||fallback;
    failedStep=attempt;
    if(d.code==='DEPLOY_REVIEW_EXPIRED'||d.code==='CONNECTION_AUTHENTICATION'){review=null;failedStep=0;}
    if(d.code==='CONNECTION_AUTHENTICATION')$('remote-password').value='';
    $('remote-confirm').checked=false;showDiagnostic(d,message);
   }}finally{busy=false;state();}
  }
  async function poll(){
   if(polling||!operation||operation.done||!role())return;polling=true;const id=operation.id;
   try{const value=await invoke('get_remote_service_install',{id});if(operation?.id!==id)return;operation=value;$('remote-progress').textContent=`${value.phase}: ${value.message}`;if(value.done){clearInterval(timer);timer=null;window.BackupServices.load();}state();}
   catch(e){error(`Status unavailable: ${String(e)}. Do not retry installation blindly; check Relay agents and the target first.`);}finally{polling=false;}
  }
  async function install(){
   if(busy||!role()||step!==2||handoff()||!review||!$('remote-confirm').checked)return;busy=true;state();error('');const generation=epoch,t=target();
   try{
    const value=await invoke('install_remote_service',{target:t,options:options(),previewToken:review.preview_token,confirmed:true});
    // Keep the response in memory only; durable progress remains available in Tasks.
    operation=value;review=null;
    $('remote-progress').textContent=value.message;if(!timer)timer=setInterval(poll,2000);if(generation===epoch)state();
   }catch(e){if(generation===epoch)error(`${t.credentials.password?String(e).split(t.credentials.password).join('[redacted]'):String(e)}. Recheck target status before retrying; the installation is never replayed automatically.`);review=null;}
   finally{$('remote-password').value='';busy=false;state();}
  }
  function open(agent=null){
   if(!role())return;
   if(window.pbsgui.web&&location.protocol!=='https:'){$('services-status').textContent='Enable HTTPS or use the local desktop before entering remote Windows credentials.';return;}
   if(agent&&operation&&!operation.done&&upgradeAgent?.name!==agent.name){error('Wait for the current service operation to finish.');return;}
   if(agent&&(!operation||operation.done)){operation=null;review=null;upgradeAgent=agent;$('remote-server').value=agent.host||'';step=0;}
   else if(!agent&&!operation){upgradeAgent=null;}
   epoch++;error('');if(operation){step=2;$('remote-progress').textContent=operation.message||'Checking installation status…';poll();}else{step=0;review=null;diagnostic=null;$('remote-password').value='';}
   state();window.FormDialogs.open(form.id);
   if(!operation)loadExistingRelays();
  }
  let existingRelays=[];
  function loadExistingRelays(){
   const select=$('remote-existing');
   const createOption=(label,value)=>{const option=document.createElement('option');option.textContent=label;option.value=value;return option;};
   select.replaceChildren(createOption('Enroll a new relay',''));
   existingRelays=[...(window.BackupServices.registeredAgents?.()||[])];
   if(upgradeAgent&&!existingRelays.some(agent=>agent.name===upgradeAgent.name))existingRelays.push(upgradeAgent);
   for(const agent of existingRelays){
    const option=createOption(`Replace or update ${agent.name}${agent.connected?'':' (offline)'}`,agent.name);
    option.disabled=!agent.connected||!agent.managed;
    select.append(option);
   }
   select.value=upgradeAgent?.name||'';
  }
  $('remote-existing').onchange=()=>{
   upgradeAgent=existingRelays.find(agent=>agent.name===$('remote-existing').value)||null;
   $('remote-server').value=upgradeAgent?.host||'';review=null;diagnostic=null;$('remote-confirm').checked=false;state();
  };
  window.RemoteServiceWizard={upgrade:agent=>open(agent)};
  $('services-remote').onclick=()=>open();$('remote-next').onclick=next;$('remote-install').onclick=install;$('remote-back').onclick=()=>{step=step===3?failedStep:Math.max(0,step-1);$('remote-confirm').checked=false;state();};$('remote-confirm').onchange=state;
  for(let i=0;i<4;i++)$('remote-indicator-'+i).onclick=()=>{if(!busy&&!operation&&!$('remote-indicator-'+i).disabled){step=i;$('remote-confirm').checked=false;state();}};
  $('remote-close').onclick=()=>window.FormDialogs.close(form.id);$('remote-transport').onchange=()=>{$('remote-port').value=method()==='kerberos'?'5985':'5986';review=null;diagnostic=null;$('remote-confirm').checked=false;if(handoff())$('remote-password').value='';state();};
  $('remote-change-method').onclick=()=>{if(busy||operation)return;step=0;review=null;diagnostic=null;$('remote-confirm').checked=false;state();};
  $('remote-handoff-retry').onclick=()=>{if(onHandoff()&&!busy&&role())return loadHandoff();};
  $('remote-copy-script').onclick=async()=>{const script=$('remote-diagnostic-script').value;if(!script)return;try{await navigator.clipboard.writeText(script);$('remote-script-status').textContent='Copied.';}catch{ $('remote-diagnostic-script').select();$('remote-script-status').textContent='Select and copy the script manually.';}};
  $('remote-download-script').onclick=()=>{const script=$('remote-diagnostic-script').value;if(!script||!diagnostic)return;const href=URL.createObjectURL(new Blob([script],{type:'text/plain;charset=utf-8'}));const a=document.createElement('a');a.href=href;a.download='PBSGui-'+diagnostic.code+'.ps1';document.body.append(a);a.click();a.remove();setTimeout(()=>URL.revokeObjectURL(href),1000);};

  for(const id of ['remote-server','remote-user','remote-password','remote-port'])$(id).oninput=()=>{review=null;diagnostic=null;$('remote-confirm').checked=false;state();};
  $('remote-another').onclick=()=>{operation=null;review=null;diagnostic=null;upgradeAgent=null;step=0;$('remote-password').value='';$('remote-confirm').checked=false;state();loadExistingRelays();};
  form.onsubmit=e=>{e.preventDefault();if(onHandoff())return createHandoffEnrollment();if(step!==2)return next();return install();};
  const permission=()=>{$('services-remote').classList.toggle('hidden',!role());};
  window.pbsgui.ready.then(()=>{permission();});
  window.addEventListener('pbsgui-signed-in',()=>{epoch++;$('remote-password').value='';resetHandoff();review=null;diagnostic=null;permission();if(!role())window.FormDialogs.close(form.id);else if(!operation){step=0;state();}});
  state();
 });
})();
