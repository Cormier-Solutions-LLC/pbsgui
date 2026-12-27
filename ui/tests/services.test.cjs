const {test}=require("node:test"),assert=require("node:assert/strict"),fs=require("node:fs"),vm=require("node:vm");
function fixture(role="admin",protocol="https:",responses={}){
 class Element{
  constructor(tag="div"){this.tagName=tag;this.children=[];this.value="";this.checked=false;this.textContent="";this.hidden=new Set();this.classList={add:v=>this.hidden.add(v),remove:v=>this.hidden.delete(v),toggle:(v,on)=>on?this.hidden.add(v):this.hidden.delete(v)};}
  append(...items){this.children.push(...items);} replaceChildren(...items){this.children=items;this.textContent="";} focus(){} remove(){}
  cloneNode(){return Object.assign(new Element(this.tagName),this);}
  removeAttribute(name){delete this[name];}
  querySelectorAll(){return this.children.flatMap(c=>c.children||[]).filter(c=>c.tagName==="input"&&c.checked);}
 }
 const elements=new Map(),events={},calls=[],blobs=[];
 const el=id=>{if(!elements.has(id))elements.set(id,new Element());return elements.get(id);};
 const setup={bind:"0.0.0.0",port:8317,listening:true,build:"0.4.0-cs.rc.12 (fixture)",agents:[{name:"db01",host:"DB01",version:"fixture",connected:true,managed:true}]};
 const config={staging_root:"C:\\PBSGuiSqlStaging",sql_services:[{name:"MSSQLSERVER",account:"DOMAIN\\sqlsvc"}],writer_identities:[]};
 const context={setInterval(){},Blob,URL:{createObjectURL:b=>{blobs.push(b);return "blob:private-fixture";},revokeObjectURL(){}},location:{protocol,hostname:"manager"},document:{getElementById:el,createElement:t=>new Element(t),createTextNode:text=>({textContent:text}),body:new Element()},window:{addEventListener:(e,h)=>events[e]=h,confirm:()=>true,pbsgui:{web:true,user:{username:"fixture",role},invoke:async(command,args)=>{calls.push({command,args});return responses[command]?responses[command](args):command==="get_backup_service_setup"?setup:["get_backup_service_config","configure_backup_service"].includes(command)?config:{enrollment:{agent_name:"db01",token:"PRIVATE-FIXTURE-TOKEN"},setup};}}}};
 vm.runInNewContext(fs.readFileSync(require.resolve("../services.js"),"utf8"),context);
 return {context,el,calls,blobs,setup,config,events};
}
test("service enrollment requires Admin, HTTPS and explicit confirmation before requesting credentials",async()=>{
 for(const [role,protocol,confirmed] of [["config","https:",true],["admin","http:",true],["admin","https:",false]]){
  const f=fixture(role,protocol);f.el("services-confirm").checked=confirmed;
  await f.el("services-enroll").onsubmit({preventDefault(){}});
  assert.equal(f.calls.length,0);assert.equal(f.blobs.length,0);assert.ok(f.el("services-status").textContent);
 }
});
test("enrollment produces a private download without exposing the credential in status or registration rows",async()=>{
 const f=fixture();f.el("services-confirm").checked=true;f.el("services-name").value="db01";f.el("services-address").value="manager:8317";
 await f.el("services-enroll").onsubmit({preventDefault(){}});
 assert.equal(f.calls[0].command,"enroll_backup_service");assert.equal(f.calls[0].args.confirmed,true);
 assert.equal(f.blobs.length,1);assert.match(await f.blobs[0].text(),/PRIVATE-FIXTURE-TOKEN/);
 assert.doesNotMatch(f.el("services-status").textContent,/PRIVATE-FIXTURE-TOKEN/);
 assert.equal(f.el("services-download").children[0].download,"db01-enrollment.json");
 assert.match(f.el("services-installer").href,/pbsgui-service_0\.4\.0-cs.rc\.12_x64-setup\.exe$/);
});
test("enrollment requests a firewall rule for the SQL host rather than the controller",async()=>{
 const f=fixture("admin","https:",{enroll_backup_service:()=>({
  enrollment:{agent_name:"db01",token:"PRIVATE-FIXTURE-TOKEN"},setup:f.setup,firewall_address:"192.0.2.5"
 })});
 f.setup.controller_firewall=true;
 await f.context.window.BackupServices.load();
 assert.equal(f.el("services-sql-host").required,true);
 f.el("services-confirm").checked=true;
 f.el("services-name").value="db01";
 f.el("services-address").value="manager:8317";
 f.el("services-sql-host").value="192.0.2.5";
 await f.el("services-enroll").onsubmit({preventDefault(){}});
 assert.equal(f.calls.at(-1).args.sqlHost,"192.0.2.5");
 assert.equal(f.calls.at(-1).args.controller,"manager:8317");
 assert.ok(f.el("services-status").textContent.includes("controller firewall now allows the relay port from 192.0.2.5"));
});

test("read-only can view service identities while Config saves only selected discovered writers",async()=>{
 for(const role of ["read_only","config"]){
  const f=fixture(role);await f.context.window.BackupServices.load();
  await f.el("services-list").children[0].children[1].onclick();
  const check=f.el("service-config-writers").children[0].children[0];check.checked=true;
  assert.equal(check.disabled,role==="read_only");
  assert.equal(f.el("service-config-root").readOnly,true);
  await f.el("service-config").onsubmit({preventDefault(){}});
  const sent=f.calls.filter(c=>c.command==="configure_backup_service");
  assert.equal(sent.length,role==="config"?1:0);
  if(sent.length)assert.equal(JSON.stringify(sent[0].args),JSON.stringify({name:"db01",writerIdentities:["DOMAIN\\sqlsvc"]}));
 }
});
test("a changed sign-in cannot receive a late enrollment download",async()=>{
 let finish;const f=fixture("admin","https:",{enroll_backup_service:()=>new Promise(resolve=>finish=resolve)});
 f.el("services-confirm").checked=true;
 const pending=f.el("services-enroll").onsubmit({preventDefault(){}});
 f.context.window.pbsgui.user={role:"read_only"};f.events["pbsgui-signed-in"]();
 finish({enrollment:{agent_name:"db01",token:"PRIVATE-FIXTURE-TOKEN"},setup:f.setup});await pending;
 assert.equal(f.blobs.length,0);
});

test("relay updates are admin actions gated by advertised support",async()=>{
 const f=fixture();f.setup.agents[0].update_capable=true;f.setup.agents[0].version="0.4.0-cs.rc.1";
 await f.context.window.BackupServices.load();
 const update=f.el("services-list").children[0].children.find(b=>b.textContent==="Update relay");assert.equal(update.disabled,false);
 f.context.window.pbsgui.invoke=async(command,args)=>{f.calls.push({command,args});return {setup:f.setup,message:"Queued"};};
 await update.onclick();assert.equal(f.calls.at(-1).command,"update_relay_agent");assert.equal(f.calls.at(-1).args.name,"db01");
 for(const role of ["config","read_only"]){const limited=fixture(role);await limited.context.window.BackupServices.load();assert.equal(limited.el("services-list").children[0].children.some(b=>b.textContent==="Update relay"),false);}
 const legacy=fixture();await legacy.context.window.BackupServices.load();assert.equal(legacy.el("services-list").children[0].children.find(b=>b.textContent==="Update relay").disabled,true);
});

test("legacy enrolled relays offer controller push upgrade without agent updater support",async()=>{
 const f=fixture();let selected;f.context.window.RemoteServiceWizard={upgrade:agent=>selected=agent};
 f.setup.agents[0].managed=true;f.setup.agents[0].connected=true;f.setup.agents[0].update_capable=false;
 await f.context.window.BackupServices.load();const push=f.el("services-list").children[0].children.find(b=>b.textContent==="Push upgrade");assert.equal(push.disabled,false);push.onclick();assert.equal(selected.name,"db01");
 for(const role of ["config","read_only"]){const limited=fixture(role);await limited.context.window.BackupServices.load();assert.equal(limited.el("services-list").children[0].children.some(b=>b.textContent==="Push upgrade"),false);}
});

test("push upgrade all passes the relay inventory to one administrator-only batch wizard",async()=>{
 const f=fixture();let selected;f.context.window.RelayUpgradeBatch={open:(agents,current)=>selected={agents,current}};
 await f.context.window.BackupServices.load();assert.equal(f.el('services-push-all').disabled,false);f.el('services-push-all').onclick();assert.equal(selected.agents,f.setup.agents);assert.equal(selected.current,'0.4.0-cs.rc.12');
 for(const role of ['config','read_only']){const limited=fixture(role);await limited.context.window.BackupServices.load();assert.equal(limited.el('services-push-all').hidden.has('hidden'),true);}
 f.setup.agents[0].version='0.4.0-cs.rc.12';await f.context.window.BackupServices.load();assert.equal(f.el('services-push-all').disabled,true);
});

test("an unreadable registry still leaves a matching installer link available",async()=>{
 const f=fixture("admin","https:",{
  get_backup_service_setup:()=>{throw Error("Invalid controller service registry");},
  get_component_versions:()=>({engine_version:"0.4.0-cs.rc.37"})
 });
 await f.context.window.BackupServices.load();
 assert.match(f.el("services-status").textContent,/Invalid controller service registry/);
 assert.match(f.el("services-installer").href,/pbsgui-service_0\.4\.0-cs\.rc\.37_x64-setup\.exe$/);
});

test("an admin can delete an offline registration after confirmation",async()=>{
 const f=fixture();
 f.setup.agents[0].connected=false;
 await f.context.window.BackupServices.load();
 const remove=f.el("services-list").children[0].children.find(b=>b.textContent==="Delete registration");
 f.context.window.confirm=()=>false;
 await remove.onclick();
 assert.equal(f.calls.length,1);
 f.context.window.confirm=()=>true;
 f.context.window.pbsgui.invoke=async(command,args)=>{
  f.calls.push({command,args});
  return {setup:{...f.setup,agents:[]},message:"Service registration revoked."};
 };
 await remove.onclick();
 assert.equal(f.calls.at(-1).command,"remove_backup_service");
 assert.equal(f.calls.at(-1).args.name,"db01");
 assert.match(f.el("services-list").textContent,/No SQL-host services/);
});

test("an admin can change staging on a supported relay using the originally displayed path",async()=>{
 const f=fixture("admin","https:",{
  configure_backup_service:args=>({...f.config,staging_root:args.staging.directory,writer_identities:args.writerIdentities})
 });
 f.config.staging_change_capable=true;
 await f.context.window.BackupServices.load();
 await f.el("services-list").children[0].children[1].onclick();
 const directory=f.el("service-config-root");
 assert.equal(directory.value,f.config.staging_root);
 assert.equal(directory.readOnly,false);
 f.el("service-config-writers").children[0].children[0].checked=true;
 directory.value="D:\\Dedicated staging";
 await f.el("service-config").onsubmit({preventDefault(){}});
 const sent=f.calls.at(-1);
 assert.equal(sent.command,"configure_backup_service");
 assert.equal(sent.args.staging.expected_directory,f.config.staging_root);
 assert.equal(sent.args.staging.directory,"D:\\Dedicated staging");
 assert.equal(directory.value,"D:\\Dedicated staging");
 assert.match(f.el("services-status").textContent,/Dedicated staging/);
});

test("an older relay still supports saving writers with its staging path unchanged",async()=>{
 const f=fixture();
 await f.context.window.BackupServices.load();
 await f.el("services-list").children[0].children[1].onclick();
 const directory=f.el("service-config-root");
 assert.equal(directory.readOnly,true);
 f.el("service-config-writers").children[0].children[0].checked=true;
 directory.value="D:\\Ignored";
 await f.el("service-config").onsubmit({preventDefault(){}});
 const sent=f.calls.at(-1);
 assert.equal(sent.command,"configure_backup_service");
 assert.equal(sent.args.staging,undefined);
 assert.equal(directory.value,f.config.staging_root);
});
