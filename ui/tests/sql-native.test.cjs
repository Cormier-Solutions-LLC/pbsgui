const {test}=require("node:test");
const assert=require("node:assert/strict");
const fs=require("node:fs"),vm=require("node:vm");
function page(handler=async()=>({}),https=true,native=false,acceptReplica=false){
 const elements=new Map(),calls=[],prompts=[];
 function element(){
  const classes=new Set();
  return {value:"",checked:false,disabled:false,children:[],listeners:{},style:{},classList:{toggle(name,enabled){enabled?classes.add(name):classes.delete(name);},add(name){classes.add(name);},remove(name){classes.delete(name);},contains(name){return classes.has(name);}},append(...children){this.children.push(...children);},prepend(child){this.children.unshift(child);},replaceChildren(...children){this.children=children;},insertBefore(child){this.children.push(child);},addEventListener(type,handler){(this.listeners[type]??=[]).push(handler);},dispatchEvent(event){for(const handler of this.listeners[event.type]||[])handler(event);}};
 }
 const el=id=>{if(!elements.has(id))elements.set(id,element());return elements.get(id);};
 const context=vm.createContext({console,structuredClone,crypto:require("node:crypto").webcrypto,location:{protocol:https?"https:":"http:"},Option:function(text,value){return {text,value};},window:{...(native?{__TAURI__:{core:{}}}:{}),confirm:message=>{prompts.push(message);return acceptReplica;},pbsgui:{invoke:async(name,args)=>{calls.push({name,args:structuredClone(args)});return handler(name,args);}}},document:{getElementById:el,createElement:element,createTextNode:text=>({text})},gatherSqlConnForm:()=>({connection:{id:"single-profile",name:"SQL",server:"DB01",port:1433,auth:{kind:"integrated"},...context.window.SqlNative.fields()}}),openSqlConnForm:connection=>context.window.SqlNative.open(connection),loadSqlConnections:async()=>{}});
 vm.runInContext(fs.readFileSync(require.resolve("../sql-setup-guide.js"),"utf8"),context);
 vm.runInContext(fs.readFileSync(require.resolve("../sql-native.js"),"utf8"),context);
 const connection={id:"single-profile",server:"DB01",replicas:[],staging:{sql_path:"\\\\DB01\\PBSGuiSqlStaging$",read_path:"C:\\PBSGuiSqlStaging",databases:["Orders"],writer_identities:["DOMAIN\\DB02$"],log_backups:true,follow_primary:true}};
 context.window.SqlNative.open(connection);
 el("sqln-login").value="pbsBackupUser";el("sqln-runtime").value="sql_login";el("sqln-admin-kind").value=native?"integrated":"sql_login";el("sqln-admin-user").value="temporary-admin";el("sqln-admin-pass").value="temporary-credential";
 return {el,calls,prompts,context,connection,output:()=>el("sqln-output").textContent};
}
test("browser provisioning refuses HTTP before sending temporary credentials",async()=>{
 const app=page(undefined,false);await app.el("sqln-preview").onclick();assert.equal(app.calls.length,0);assert.match(app.output(),/Enable TLS/);
});

test("credential fields follow the runtime choice and stay hidden during metadata repair",async()=>{
 const app=page();
 const content=app.el("sqlc-form").children[0].innerHTML;
 assert.match(content,/id="sqln-runtime"[\s\S]*id="sqln-login"/);
 assert.equal(app.el("sqln-login-label").classList.contains("hidden"),false);
 assert.equal(app.el("sqln-runtime-label").classList.contains("hidden"),true);
 app.el("sqln-runtime").value="windows_account";
 app.el("sqln-runtime").onchange();
 assert.equal(app.el("sqln-login-label").classList.contains("hidden"),true);
 assert.equal(app.el("sqln-runtime-label").classList.contains("hidden"),false);
 app.el("sqln-runtime-pass").value="unsaved-runtime-password";
 app.el("sqln-repair").checked=true;
 app.el("sqln-repair").onchange();
 assert.equal(app.el("sqln-account-creation").classList.contains("hidden"),true);
 await app.el("sqln-preview").onclick();
 assert.equal(app.calls[0].args.plan.windows_password,null);
 app.el("sqln-repair").checked=false;
 app.el("sqln-repair").onchange();
 assert.equal(app.el("sqln-account-creation").classList.contains("hidden"),false);
 assert.equal(app.el("sqln-runtime-label").classList.contains("hidden"),false);
});

test("credential setup can execute before the staging paths are entered", async () => {
  const app = page(async name => name === "sql_provision_preview"
    ? {can_apply:true,preview_token:"reviewed",login_name:"pbsBackupUser",databases:["Orders"]}
    : {connection:{...app.connection,auth:{kind:"sql_login",username:"pbsBackupUser"}},runtime_secret:"backup-password",message:"prepared"});
  app.context.window.SqlNative.open(null);
  app.el("sqln-admin-pass").value = "temporary-credential";
  app.el("sqln-databases").value = "Orders";
  await app.el("sqln-preview").onclick();
  assert.equal(app.calls[0].args.plan.connection.staging, null);
  assert.deepEqual(app.calls[0].args.plan.databases, ["Orders"]);
  assert.match(app.el("sqln-status").textContent, /Confirm setup of pbsBackupUser/);
  app.el("sqln-confirm").checked = true;
  app.el("sqln-confirm").onchange();
  await app.el("sqln-apply").onclick();
  assert.equal(app.calls[1].args.plan.wizard_setup,true);
  assert.equal(app.context.window.SqlNative.prepared().username,"pbsBackupUser");
});

test("new connections default to VDI and opt-in fallback retains staging scope",()=>{
 const app=page();app.context.window.SqlNative.open(null);
 let value=app.context.window.SqlNative.fields();assert.equal(value.backup_method,'vdi');assert.equal(value.fallback_to_staging,false);assert.equal(value.staging,null);
 app.el('sqln-fallback').checked=true;app.el('sqln-fallback').onchange();app.el('sqln-sqlpath').value='C:\\SQLStaging';app.el('sqln-readpath').value='C:\\SQLStaging';app.el('sqln-databases').value='Orders';
 value=app.context.window.SqlNative.fields();assert.equal(value.backup_method,'vdi');assert.equal(value.fallback_to_staging,true);assert.equal(value.staging.databases[0],'Orders');
 app.context.window.SqlNative.open({...app.connection,backup_method:'vdi',fallback_to_staging:true});assert.equal(app.el('sqln-vdi').checked,true);assert.equal(app.el('sqln-fallback').checked,true);
 app.context.window.SqlNative.open(app.connection);assert.equal(app.context.window.SqlNative.fields().backup_method,'staging');
});

test("numbered setup guide is shown by default and raw preview requires See JSON",async()=>{
 const app=page(async()=>({can_apply:false,databases:[],targets:[{server:'DB01',login_exists:true}]}));
 const guide=app.el('sqln-guide');assert.equal(guide.children[0].children.length,5);
 await app.el('sqln-preview').onclick();
 assert.match(guide.children[0].children[1].children[1].textContent,/Awaiting verification/);
 assert.notEqual(app.el('sqln-json-toggle').ariaExpanded,'true');
 app.el('sqln-json-toggle').onclick();assert.equal(app.el('sqln-json-toggle').ariaExpanded,'true');assert.equal(app.el('sqln-json-toggle').textContent,'Hide JSON');
 app.el('sqln-json-toggle').onclick();assert.equal(app.el('sqln-json-toggle').ariaExpanded,'false');assert.equal(app.el('sqln-json-toggle').textContent,'See JSON');
 const serialized=JSON.stringify(guide.children);assert.doesNotMatch(serialized,/temporary-credential/);
});
test("invoking desktop identity is distinct from engine integrated backup identity",async()=>{
 const app=page(async()=>({can_apply:false,unreviewed_replicas:[],available_databases:["Orders"],identity:"DOMAIN\\InvokingUser"}),true,true);
 await app.el("sqln-load").onclick();assert.equal(app.calls[0].args.provision.auth.kind,"integrated");assert.equal(app.calls[0].args.provision.password,null);assert.match(app.output(),/InvokingUser/);
});
test("approved credentials remain temporary through verification and replace setup credentials only on save",async()=>{
  let applied;
  const app=page(async(name,args)=>{
    if(name==="sql_provision_preview")return {can_apply:true,preview_token:"reviewed",unreviewed_replicas:[]};
    if(name==="sql_provision_apply"){
      applied=args;
      return {connection:{...app.connection,auth:{kind:"sql_login",username:"backup-user"}},runtime_secret:"backup-secret",message:"created"};
    }
    if(name==="verify_sql_setup")return {checks:[{section:"login",host:"DB01",status:"ok",detail:"Verified"}]};
  });
  await app.el("sqln-apply").onclick();
  assert.equal(applied,undefined);
  await app.el("sqln-preview").onclick();
  assert.equal(app.el("sqln-apply").disabled,true);
  assert.equal(app.el("sqln-confirm").disabled,false);
  app.el("sqln-confirm").checked=true;
  app.el("sqln-confirm").onchange();
  assert.equal(app.el("sqln-apply").disabled,false);
  await app.el("sqln-apply").onclick();
  assert.equal(applied.confirmed,true);
  assert.equal(applied.previewToken,"reviewed");
  assert.equal(applied.plan.connection.id,"single-profile");
  assert.equal(app.el("sqln-admin-pass").value,"temporary-credential");
  assert.equal(app.context.window.SqlNative.verified(),false);
  assert.equal(app.calls.some(call=>call.name==="save_sql_connection"),false);
  await app.el("sqln-final-preview").onclick();
  assert.equal(app.calls.at(-1).args.secret,"backup-secret");
  assert.equal(app.context.window.SqlNative.verified(),true);
  const form=app.context.window.SqlNative.preparedForm({connection:{id:"single-profile",auth:{kind:"sql_login",username:"setup"}},secret:"temporary-credential"});
  assert.equal(form.connection.auth.username,"backup-user");
  assert.equal(form.secret,"backup-secret");
  app.context.window.SqlNative.clear();
  assert.equal(app.context.window.SqlNative.prepared(),undefined);
});
const replicaCertificate={sha256:"b".repeat(64),subject:"CN=DB02",issuer:"CN=SQL CA",not_before:"2026-01-01",not_after:"2027-01-01"};
test("declining a discovered replica leaves it untrusted and blocks apply",async()=>{
 const app=page(async name=>name==="preview_sql_certificate"?replicaCertificate:{can_apply:false,unreviewed_replicas:[{server:"DB02",port:1433,trust_server_certificate:null}]});
 await app.el("sqln-preview").onclick();assert.equal(app.context.window.SqlNative.fields().replicas.length,0);
 assert.equal(app.prompts.length,1);assert.match(app.prompts[0],/DB02:1433/);assert.match(app.prompts[0],new RegExp(replicaCertificate.sha256));
 assert.equal(app.el("sqln-confirm").disabled,true);assert.match(app.el("sqln-status").textContent,/replica endpoints.*DB02/,app.output());
 app.el("sqln-confirm").checked=true;app.el("sqln-confirm").onchange();assert.equal(app.el("sqln-apply").disabled,true);await app.el("sqln-apply").onclick();assert.equal(app.calls.filter(c=>c.name==="sql_provision_apply").length,0);
});
test("failed credential creation preserves temporary credentials for correction",async()=>{
 const app=page(async(name)=>{if(name==="sql_provision_preview")return {can_apply:true,preview_token:"review",unreviewed_replicas:[]};throw new Error("Partial result; inspect newly created users");});
 await app.el("sqln-preview").onclick();app.el("sqln-confirm").checked=true;await app.el("sqln-apply").onclick();assert.equal(app.el("sqln-admin-pass").value,"temporary-credential");assert.match(app.output(),/Partial result/);
});
test("saved staging and pending-upload checks retain exact IDs and database scope",async()=>{
 const app=page(async()=>[]);await app.el("sqln-readiness").onclick();await app.el("sqln-pending").onclick();assert.equal(app.calls[0].args.connectionId,"single-profile");assert.deepEqual(Array.from(app.calls[0].args.databases),["Orders"]);assert.equal(app.calls[1].name,"list_sql_pending");
});
test("blocked preview explains existing login and permission failures without enabling creation",async()=>{
 const app=page(async()=>({can_apply:false,login_name:"pbsBackupUser",databases:["ARGOSY_SITE"],targets:[{server:"AUSDBPROD02",login_exists:true,can_provision:false,mixed_mode:false,databases:[{database:"ARGOSY_SITE",can_grant:false}]}]}));
 await app.el("sqln-preview").onclick();
 const status=app.el("sqln-status").textContent;
 for(const reason of [/AUSDBPROD02: login pbsBackupUser already exists/,/Use its password/,/needs CONTROL SERVER/,/Windows-only mode/,/CONTROL on it/])assert.match(status,reason);
 assert.equal(app.el("sqln-confirm").disabled,true);assert.equal(app.el("sqln-apply").disabled,true);
 app.el("sqln-confirm").checked=true;app.el("sqln-confirm").onchange();await app.el("sqln-apply").onclick();assert.equal(app.calls.filter(c=>c.name==="sql_provision_apply").length,0);
});
test("database discovery and empty selection explain the next preview step",async()=>{
 const app=page(async()=>({can_apply:false,databases:[],available_databases:["Orders"]}));
 await app.el("sqln-load").onclick();assert.match(app.el("sqln-status").textContent,/Select databases and then review the login and grants/);assert.equal(app.el("sqln-confirm").disabled,true);
 await app.el("sqln-preview").onclick();assert.match(app.el("sqln-status").textContent,/Select at least one writable database/);
});
test("Windows account setup does not suggest changing Windows-only mode",async()=>{
 const app=page(async()=>({can_apply:false,databases:["Orders"],targets:[{server:"DB01",can_provision:true,login_exists:true,mixed_mode:false,databases:[{database:"Orders",can_grant:true}]}]}));
 app.el("sqln-runtime").value="windows_account";
 await app.el("sqln-preview").onclick();assert.doesNotMatch(app.el("sqln-status").textContent,/Windows-only mode/);
});
test("editing the setup invalidates confirmation and discards an in-flight preview",async()=>{
 let resolve;
 const app=page(()=>new Promise(done=>{resolve=done;}));
 const request=app.el("sqln-preview").onclick();
 app.el("sqln-databases").value="Changed";
 const section=app.el("sqlc-form").children[0];
 section.dispatchEvent({type:"input",target:{id:"sqln-databases"}});
 resolve({can_apply:true,preview_token:"stale",databases:["Orders"]});await request;
 assert.equal(app.el("sqln-confirm").disabled,true);assert.equal(app.el("sqln-apply").disabled,true);assert.match(app.el("sqln-status").textContent,/review the backup login and grants/);
});
test("preview failures display a reason beside the disabled button",async()=>{
 const app=page(async()=>{throw new Error("SQL login failed");});
 await app.el("sqln-preview").onclick();assert.match(app.el("sqln-status").textContent,/Preview failed/);assert.match(app.output(),/SQL login failed/);assert.equal(app.el("sqln-confirm").disabled,true);
});
test("repreviewing reviewed replicas enables creation only after a fresh confirmation",async()=>{
 let previews=0,applied;
 const app=page(async(name,args)=>{
  if(name==="sql_provision_apply"){applied=args;return {connection:{...app.connection,auth:{kind:"sql_login",username:"backup-user"}},runtime_secret:"backup-secret",message:"created"};}
  if(name==="preview_sql_certificate")return replicaCertificate;
  previews++;
  return {can_apply:previews>1,preview_token:`review-${previews}`,databases:["Orders"],targets:[{server:"DB02",identity:"sa",can_provision:previews>1,login_exists:false,mixed_mode:true,databases:[{database:"Orders",can_grant:true}]}],unreviewed_replicas:previews===1?[{server:"DB01",port:1433,trust_server_certificate:null}]:[]};
 },true,false,true);
 await app.el("sqln-preview").onclick();assert.equal(previews,2);assert.equal(app.prompts.length,1);assert.equal(app.el("sqln-confirm").disabled,false);assert.equal(app.el("sqln-confirm").checked,false);assert.equal(app.el("sqln-apply").disabled,true);
 app.el("sqln-confirm").checked=true;
 app.el("sqlc-form").children[0].dispatchEvent({type:"input",target:{id:"sqln-confirm"}});
 app.el("sqln-confirm").onchange();assert.equal(app.el("sqln-apply").disabled,false);
 await app.el("sqln-apply").onclick();assert.equal(applied.previewToken,"review-2");assert.equal(applied.plan.connection.replicas[0].server,"DB01");assert.equal(applied.plan.connection.replicas[0].trust_server_certificate.sha256,replicaCertificate.sha256);
});
test("failed certificate preview does not add or trust the discovered endpoint",async()=>{
 const app=page(async name=>{if(name==="preview_sql_certificate")throw new Error("Certificate preview timed out");return {can_apply:false,unreviewed_replicas:[{server:"DB02",port:1444}]};},true,false,true);
 await app.el("sqln-preview").onclick();assert.equal(app.prompts.length,0);assert.equal(app.context.window.SqlNative.fields().replicas.length,0);assert.match(app.el("sqln-status").textContent,/Could not read the certificate for DB02:1444/);assert.equal(app.el("sqln-apply").disabled,true);
});
test("editing the connection during certificate preview prevents a trust prompt",async()=>{
 let resolve;
 const app=page(async name=>name==="preview_sql_certificate"?new Promise(done=>{resolve=done;}):{can_apply:false,unreviewed_replicas:[{server:"DB02",port:1433}]},true,false,true);
 const request=app.el("sqln-preview").onclick();
 while(!resolve)await new Promise(done=>setImmediate(done));
 app.el("sqlc-server").dispatchEvent({type:"input"});resolve(replicaCertificate);await request;
 assert.equal(app.prompts.length,0);assert.equal(app.context.window.SqlNative.fields().replicas.length,0);assert.equal(app.el("sqln-apply").disabled,true);
});

test("creation reuses the entered administrator and carries only the selected optional server grant",async()=>{
 const app=page(async name=>name==="sql_provision_preview"
  ? {can_apply:true,preview_token:"approved",databases:["Orders"]}
  : {message:"created"});
 app.el("sqlc-auth").value="windows_account";
 app.el("sqlc-user").value="DOMAIN\\Admin";
 app.el("sqlc-pass").value="first-step-password";
 app.el("sqlc-pass").dispatchEvent({type:"input"});
 assert.equal(app.el("sqln-use-connection-credentials").checked,true);
 assert.equal(app.el("sqln-admin-pass").value,"");
 await app.el("sqln-preview").onclick();
 assert.equal(app.calls[0].args.provision.auth.username,"DOMAIN\\Admin");
 assert.equal(app.calls[0].args.plan.view_server_state,undefined);
 assert.equal(app.calls[0].args.plan.connection.auth.kind,"integrated");
 app.el("sqln-view-server-state").checked=true;
 await app.el("sqln-preview").onclick();
 app.el("sqln-confirm").checked=true;
 app.el("sqln-confirm").onchange();
 await app.el("sqln-apply").onclick();
 assert.equal(app.calls[2].args.plan.view_server_state,true);
 assert.equal(app.calls[2].args.provision.password,"first-step-password");
 assert.equal(app.calls[2].args.plan.windows_password,null);
 assert.equal(app.calls[2].args.plan.wizard_setup,true);
});
