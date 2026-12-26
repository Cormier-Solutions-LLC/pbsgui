const{test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
async function page(role='admin',protocol='https:',controllerFirewall=false){
 const nodes=new Map(),events={},calls=[],storage=new Map(),blobs=[];let poll,opened=false,closed,rejection=null,registryError=null,clipboard='';
 class Element{
  constructor(tag='div'){this.tagName=tag;this.children=[];this.value='';this.checked=false;this.hidden=false;this.flags=new Set();this.classList={add:n=>this.flags.add(n),remove:n=>this.flags.delete(n),contains:n=>this.flags.has(n),toggle:(n,on)=>on?this.flags.add(n):this.flags.delete(n)};}
  set innerHTML(html){for(const match of html.matchAll(/<(\w+)[^>]*\bid="([^"]+)"[^>]*>/g)){const node=new Element(match[1]);const value=match[0].match(/value="([^"]*)"/);if(value)node.value=value[1];nodes.set(match[2],node);}}
  setAttribute(name,value){this[name]=value;}
  removeAttribute(name){delete this[name];}
  append(...items){this.children.push(...items);}replaceChildren(...items){this.children=items;this.textContent='';}
  cloneNode(){return Object.assign(new Element(this.tagName),this);}
  reportValidity(){return !!this.value;}
  querySelectorAll(){return this.children.flatMap(c=>c.children||[]).filter(e=>e.tagName==='input'&&e.checked);}
 }
 const el=id=>{if(!nodes.has(id))nodes.set(id,new Element());return nodes.get(id);};
 const options={name:'DB01',controller:'',install_directory:'C:\\Program Files\\PBSGui',staging_directory:'D:\\PBSGuiSqlStaging',add_to_path:false,writer_identities:[]};
 const setup={build:'0.4.0-cs.rc.37 (fixture)',port:8431,agents:[],controller_firewall:controllerFirewall};
 const context={Blob,URL:{createObjectURL:blob=>{blobs.push(blob);return 'blob:private';},revokeObjectURL(){}},navigator:{clipboard:{writeText:async value=>{clipboard=value;}}},sessionStorage:{getItem:k=>storage.get(k),setItem:(k,v)=>storage.set(k,v),removeItem:k=>storage.delete(k)},setInterval:fn=>{poll=fn;return 1;},clearInterval(){},location:{protocol,hostname:'manager'},document:{getElementById:el,createElement:t=>new Element(t),createTextNode:text=>({textContent:text})},window:{addEventListener:(e,fn)=>(events[e]??=[]).push(fn),FormDialogs:{register:(f,opts)=>{nodes.set(f.id,f);closed=opts.onClose;return{dialog:new Element()};},open:()=>opened=true,close:()=>{opened=false;closed();}},pbsgui:{web:true,user:{role},ready:Promise.resolve(),invoke:async(command,args)=>{
  calls.push({command,args});
  if(command==='get_backup_service_setup'){
   if(registryError)throw Error(registryError);
   return setup;
  }
  if(command==='get_component_versions')return {engine_version:'0.4.0-cs.rc.37'};
  if(command==='enroll_backup_service')return {enrollment:{agent_name:args.name,token:'PRIVATE-FIXTURE'},setup};
  if(command==='preview_remote_service'&&rejection){const err=rejection;rejection=null;throw Error(err);}
  if(command==='preview_remote_service')return {preview_token:'review-'+calls.length,options:args.options||options,version:'0.4.0-cs.rc.30',inspection:{computer_name:'DB01',identity:'DOMAIN\\admin',administrator:true,installation_type:'Server Core',powershell:'5.1',sql_services:[{name:'MSSQLSERVER',account:'DOMAIN\\sql'}]}};
  return{id:'attempt',done:false,phase:'installing',message:'Installing fixture only'};
 }}}};
 vm.runInNewContext(fs.readFileSync(require.resolve('../services.js'),'utf8'),context);
 vm.runInNewContext(fs.readFileSync(require.resolve('../remote-service.js'),'utf8'),context);events.DOMContentLoaded[0]();await Promise.resolve();el('remote-transport').value='https';el('remote-port').value='5986';
 return{el,calls,context,storage,blobs,rejectNext:message=>{rejection=message;},registryError:message=>{registryError=message;},clipboard:()=>clipboard,poll:()=>poll?.(),opened:()=>opened,open:()=>el('services-remote').onclick()};
}
function credentials(p){p.el('remote-server').value='db01.example.test';p.el('remote-user').value='DOMAIN\\admin';p.el('remote-password').value='fixture-password';}
test('remote wizard verifies access and reviews options before explicit install',async()=>{
 const p=await page();p.open();credentials(p);
 await p.el('remote-next').onclick();assert.equal(p.calls[0].command,'preview_remote_service');assert.equal(p.calls[0].args.options,null);assert.equal(p.el('remote-controller').value,'manager:8317');assert.equal(p.el('remote-step-1').classList.contains('hidden'),false);
 p.el('remote-name').value='DB01';await p.el('remote-next').onclick();assert.equal(p.calls[1].command,'preview_remote_service');assert.equal(p.calls[1].args.previousPreview,'review-1');assert.equal(p.el('remote-step-2').classList.contains('hidden'),false);
 await p.el('remote-install').onclick();assert.equal(p.calls.length,2);
 p.el('remote-confirm').checked=true;await p.el('remote-install').onclick();assert.equal(p.calls.at(-1).command,'install_remote_service');assert.equal(p.calls.at(-1).args.confirmed,true);assert.equal(p.calls.at(-1).args.previewToken,'review-2');assert.equal(p.el('remote-password').value,'');assert.equal(p.storage.size,0);await p.poll();assert.equal(p.calls.at(-1).command,'get_remote_service_install');assert.equal(p.calls.at(-1).args.id,'attempt');
});
test('remote credentials cannot be submitted by non-admins or through HTTP',async()=>{
 for(const[role,protocol]of [['config','https:'],['read_only','https:'],['admin','http:']]){const p=await page(role,protocol);p.open();assert.equal(p.opened(),false);assert.equal(p.calls.length,0);}
});
test('closing an unsubmitted wizard clears its temporary password',async()=>{
 const p=await page();p.open();credentials(p);p.el('remote-close').onclick();assert.equal(p.el('remote-password').value,'');assert.equal(p.calls.length,0);
});

test('push upgrade reviews an existing relay without changing its enrollment or staging options',async()=>{
 const p=await page();p.context.window.RemoteServiceWizard.upgrade({name:'DB01',host:'db01.example.test',managed:true,connected:true,version:'0.4.0-cs.rc.31'});credentials(p);
 await p.el('remote-next').onclick();assert.equal(p.calls[0].args.target.upgrade_agent,'DB01');assert.equal(p.el('remote-staging').readOnly,true);assert.equal(p.el('remote-controller').readOnly,true);assert.equal(p.el('remote-staging-access').classList.contains('hidden'),true);
 p.el('remote-staging').value='D:\\NeverUseThis';p.el('remote-controller').value='do-not-reenroll:8317';
 await p.el('remote-next').onclick();assert.equal(p.calls[1].args.options.staging_directory,'D:\\PBSGuiSqlStaging');assert.equal(p.calls[1].args.options.controller,'');assert.equal(p.el('remote-install').textContent,'Push upgrade');
 p.el('remote-confirm').checked=true;await p.el('remote-install').onclick();assert.equal(p.calls.at(-1).args.target.upgrade_agent,'DB01');assert.equal(p.calls.at(-1).args.options.controller,'');assert.deepEqual(Array.from(p.calls.at(-1).args.options.writer_identities),[]);assert.equal(p.el('remote-password').value,'');assert.equal(p.storage.size,0);
});

test('Program Files diagnostic is conditional, redacts secrets, copies a static script and retries preview only',async()=>{
 const p=await page();p.open();credentials(p);
 p.rejectNext('Program Files has untrusted write access; fix its policy locally before remote deployment. fixture-password');
 await p.el('remote-next').onclick();
 assert.equal(p.el('remote-step-3').classList.contains('hidden'),false);
 assert.equal(p.el('remote-diagnostic-code').textContent,'DEPLOY_UNSAFE_DIRECTORY_ACL');
 assert.match(p.el('remote-diagnostic-original').textContent,/\[redacted\]/);
 assert.doesNotMatch(p.el('remote-diagnostic-original').textContent,/fixture-password/);
 assert.match(p.el('remote-diagnostic-script').value,/Get-Acl/);
 assert.doesNotMatch(p.el('remote-diagnostic-script').value,/fixture-password|Set-Acl|\/reset/i);
 await p.el('remote-copy-script').onclick();assert.equal(p.clipboard(),p.el('remote-diagnostic-script').value);
 await p.el('remote-install').onclick();assert.equal(p.calls.length,1);
 await p.el('remote-next').onclick();
 assert.equal(p.calls[1].command,'preview_remote_service');
 assert.equal(p.el('remote-step-1').classList.contains('hidden'),false);
 assert.equal(p.el('remote-indicator-3').classList.contains('hidden'),true);
});
test('manual installation offers the matching installer and explicitly confirmed enrollment without WinRM',async()=>{
 const p=await page();p.open();credentials(p);
 p.rejectNext('Connecting to remote server failed: The client cannot connect to the destination specified in the request. WS-Management service (WinRM).');
 await p.el('remote-next').onclick();
 assert.equal(p.el('remote-diagnostic-code').textContent,'CONNECTION_WINRM_UNREACHABLE');
 assert.match(p.el('remote-diagnostic-script').value,/Get-Service -Name WinRM/);
 p.el('remote-change-method').onclick();
 p.el('remote-transport').value='manual';p.el('remote-transport').onchange();
 assert.equal(p.el('remote-password').value,'');
 assert.equal(p.el('remote-winrm-fields').classList.contains('hidden'),true);
 await p.el('remote-next').onclick();
 assert.deepEqual(p.calls.map(c=>c.command),['preview_remote_service','get_backup_service_setup']);
 assert.equal(p.el('remote-diagnostic-code').textContent,'LOCAL_INSTALLATION');
 assert.match(p.el('remote-diagnostic-guide').textContent,/fingerprint/);
 assert.equal(p.el('remote-install').hidden,true);
 assert.match(p.el('remote-service-installer').href,/pbsgui-service_0\.4\.0-cs\.rc\.37_x64-setup\.exe$/);
 assert.equal(p.el('remote-handoff-name').value,'db01');
 assert.equal(p.el('remote-handoff-controller').value,'manager:8431');
 const submit=()=>p.el('remote-service-form').onsubmit({preventDefault(){}});
 await submit();
 assert.equal(p.calls.length,2);
 p.el('remote-handoff-confirm').checked=true;
 await submit();
 assert.equal(p.calls.at(-1).command,'enroll_backup_service');
 assert.equal(JSON.stringify(p.calls.at(-1).args),JSON.stringify({name:'db01',controller:'manager:8431',confirmed:true}));
 assert.equal(p.el('remote-handoff-download').children[0].download,'db01-enrollment.json');
 assert.match(await p.blobs[0].text(),/PRIVATE-FIXTURE/);
 assert.doesNotMatch(p.el('remote-handoff-status').textContent,/PRIVATE-FIXTURE/);
 await submit();
 assert.equal(p.calls.length,3);
 p.el('remote-close').onclick();
 assert.equal(p.el('remote-handoff-download').children.length,0);
 assert.equal(p.el('services-download').children[0].download,'db01-enrollment.json');
});
test('manual setup offers the installer and retry when the registry cannot be read',async()=>{
 const p=await page();p.open();credentials(p);
 p.registryError('Invalid controller service registry');
 p.el('remote-transport').value='manual';p.el('remote-transport').onchange();await p.el('remote-next').onclick();
 assert.equal(p.el('remote-handoff-enrollment').disabled,true);
 assert.match(p.el('remote-handoff-status').textContent,/Invalid controller service registry/);
 assert.match(p.el('remote-service-installer').href,/pbsgui-service_0\.4\.0-cs\.rc\.37_x64-setup\.exe$/);
 p.registryError(null);
 await p.el('remote-handoff-retry').onclick();
 assert.equal(p.el('remote-handoff-enrollment').disabled,false);
});
test('manual enrollment defaults the controller firewall source to the reviewed SQL host',async()=>{
 const p=await page('admin','https:',true);p.open();credentials(p);
 p.el('remote-transport').value='manual';p.el('remote-transport').onchange();await p.el('remote-next').onclick();
 assert.equal(p.el('remote-handoff-sql-host').value,'db01.example.test');
 assert.equal(p.el('remote-handoff-sql-host').required,true);
 p.el('remote-handoff-sql-host').value='192.0.2.5';
 p.el('remote-handoff-confirm').checked=true;
 await p.el('remote-service-form').onsubmit({preventDefault(){}});
 assert.equal(p.calls.at(-1).args.sqlHost,'192.0.2.5');
 assert.equal(p.calls.at(-1).args.controller,'manager:8431');
});
test('options verification error preserves selected options and requires confirmation again',async()=>{
 const p=await page();p.open();credentials(p);await p.el('remote-next').onclick();
 p.el('remote-staging').value='E:\\Dedicated';
 p.rejectNext('At least 512 MiB free is required on each selected volume.');
 await p.el('remote-next').onclick();assert.equal(p.el('remote-diagnostic-code').textContent,'DEPLOY_DISK_SPACE');
 await p.el('remote-next').onclick();
 assert.equal(p.calls.at(-1).args.options.staging_directory,'E:\\Dedicated');
 assert.equal(p.calls.at(-1).args.previousPreview,'review-1');
 assert.equal(p.el('remote-step-2').classList.contains('hidden'),false);
 assert.equal(p.el('remote-confirm').checked,false);
});
test('certificate errors retain secure transport; rejected credentials must be reentered',async()=>{
 const p=await page();p.open();credentials(p);p.rejectNext('Server certificate is invalid');
 await p.el('remote-next').onclick();assert.equal(p.el('remote-diagnostic-code').textContent,'CONNECTION_CERTIFICATE');
 assert.equal(p.calls[0].args.target.kerberos,false);
 p.rejectNext('Access is denied');await p.el('remote-next').onclick();
 assert.equal(p.el('remote-diagnostic-code').textContent,'CONNECTION_AUTHENTICATION');assert.equal(p.el('remote-password').value,'');
 await p.el('remote-next').onclick();assert.equal(p.calls.length,2);
});
test('manual and managed upgrade guidance preserves enrollment',async()=>{
 const p=await page();p.context.window.RemoteServiceWizard.upgrade({name:'DB01',host:'db01.example.test'});
 p.el('remote-transport').value='managed';p.el('remote-transport').onchange();await p.el('remote-next').onclick();
 assert.deepEqual(p.calls.map(c=>c.command),['get_backup_service_setup']);
 assert.equal(p.el('remote-handoff-enrollment').classList.contains('hidden'),true);
 assert.match(p.el('remote-service-installer').href,/pbsgui-service_0\.4\.0-cs\.rc\.37_x64-setup\.exe$/);
 assert.match(p.el('remote-diagnostic-guide').textContent,/Do not create a new enrollment/);
});
test('Windows PowerShell 5.1 parser validates complete diagnostic scripts and modified helpers',{skip:process.platform!=='win32'},async()=>{
 const os=require('node:os'),path=require('node:path'),{spawnSync}=require('node:child_process');
 const folder=fs.mkdtempSync(path.join(os.tmpdir(),'pbsgui-diagnostics-'));
 try{
  const messages=['untrusted write access','certificate invalid','access is denied','DNS resolution failed','WinRM cannot connect','free is required','already installed','execution policy','controller relay port'];
  for(const [i,message] of messages.entries()){
   const p=await page();p.open();credentials(p);p.rejectNext(message);await p.el('remote-next').onclick();
   const file=path.join(folder,'diagnostic-'+i+'.ps1');fs.writeFileSync(file,p.el('remote-diagnostic-script').value);
  }
  const root=path.resolve(__dirname,'../..');
  for(const file of ['Remote-PBSGuiService.ps1','Test-RemoteService.ps1'])fs.copyFileSync(path.join(root,'scripts',file),path.join(folder,file));
  const script='$failed = $false; Get-ChildItem -LiteralPath $env:PBSGUI_PARSE_ROOT -Filter *.ps1 | ForEach-Object { $tokens = $null; $errors = $null; [System.Management.Automation.Language.Parser]::ParseFile($_.FullName, [ref]$tokens, [ref]$errors) | Out-Null; if ($errors.Count) { $errors | Out-String | Write-Error; $failed = $true } }; if ($failed) { exit 1 }';
  const checked=spawnSync('powershell.exe',['-NoProfile','-NonInteractive','-Command',script],{encoding:'utf8',env:{...process.env,PBSGUI_PARSE_ROOT:folder}});
  assert.equal(checked.status,0,checked.stderr||String(checked.error||''));
  const regression=spawnSync('pwsh',['-NoProfile','-NonInteractive','-File',path.join(root,'scripts','Test-RemoteService.ps1')],{encoding:'utf8'});
  assert.equal(regression.status,0,regression.stderr||String(regression.error||''));
  assert.match(regression.stdout,/Passed read-only versus mutation ACL mask checks/);
 }finally{fs.rmSync(folder,{recursive:true,force:true});}
});
