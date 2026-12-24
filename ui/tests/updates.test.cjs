const {test}=require("node:test");
const assert=require("node:assert/strict");
const fs=require("node:fs"),vm=require("node:vm");
async function page(role="admin",repository="Cormier-Solutions-LLC/pbsgui"){
 const elements=new Map(),events={},calls=[],notices=[];
 const element=()=>({value:"",checked:false,disabled:false,textContent:"",innerHTML:"",children:[],classList:{toggle(){},remove(){},contains(){return false;}},replaceChildren(...values){this.children=values;},append(...values){this.children.push(...values);}});
 const el=id=>{if(!elements.has(id))elements.set(id,element());return elements.get(id);};
 const view={repository:"https://github.com/"+repository,current_version:"core.19",server_time:"2026-12-17T03:00:00-06:00[America/Chicago]",checked_at:0,can_install:true,downloaded:true,installing:false,available:{tag:"v0.4.0-cs.rc.20"},message:"Ready",settings:{repository,enabled:true,check_interval_minutes:360,include_prereleases:true,auto_download:false,auto_install:false,install_window_minutes:120,schedule:{type:"daily",hour:3,minute:0}}};
 const context=vm.createContext({console,Date,URL,document:{hidden:false,getElementById:el,createElement:element,createTextNode:text=>({textContent:text})},window:{SettingsEditors:{update:value=>notices.push(value),loaded(){},saved(){}},confirm:()=>true,addEventListener:(name,handler)=>events[name]=handler,pbsgui:{user:{role},ready:Promise.resolve(),invoke:async(name,args)=>{calls.push({name,args:structuredClone(args)});return name==="list_sql_pending"?[{database:"ARGOSY_SITE",completed:false,bytes:0,operation:"fixture-operation"}]:structuredClone(view);}}},setInterval:handler=>events.poll=handler});
 vm.runInContext(fs.readFileSync(require.resolve("../updates.js"),"utf8"),context);events.DOMContentLoaded();await new Promise(done=>setImmediate(done));
 return {el,calls,events,view,notices,context,panel:el("settings-view").children.find(x=>x.id==="updates-panel"),flush:()=>new Promise(done=>setImmediate(done))};
}
test("update settings save selected weekdays and automatically include download prerequisites",async()=>{
 const app=await page();app.el("updates-schedule").value="weekly";app.el("updates-day-1").checked=true;app.el("updates-day-3").checked=true;
 app.el("updates-install").checked=true;app.el("updates-install").onchange();assert.equal(app.el("updates-download").checked,true);
 app.el("updates-form").onsubmit({preventDefault(){}});await app.flush();const call=app.calls.at(-1);
 assert.equal(call.name,"save_update_settings");assert.deepEqual(call.args.settings.schedule,{type:"weekly",days:[1,3],hour:3,minute:0});assert.equal(call.args.settings.auto_install,true);assert.equal(call.args.settings.auto_download,true);
});
test("monthly ordinal schedules retain last Monday and server-local time",async()=>{
 const app=await page();app.el("updates-schedule").value="monthly_weekday";app.el("updates-week").value="-1";app.el("updates-weekday").value="1";app.el("updates-time").value="02:45";
 app.el("updates-form").onsubmit({preventDefault(){}});await app.flush();assert.deepEqual(app.calls.at(-1).args.settings.schedule,{type:"monthly_weekday",week:-1,weekday:1,hour:2,minute:45});assert.match(app.el("updates-local-time").textContent,/America\/Chicago/);
});
test("manual update controls call typed requests and status polling preserves edited settings",async()=>{
 const app=await page();app.el("updates-interval").value="15";app.events.poll();await app.flush();assert.equal(app.el("updates-interval").value,"15");
 await app.el("updates-check").onclick();assert.equal(app.calls.at(-1).name,"check_updates");await app.el("updates-download-now").onclick();assert.equal(app.calls.at(-1).name,"download_update");await app.el("updates-install-now").onclick();assert.equal(app.calls.at(-1).name,"install_update");
 app.view.can_install=false;app.events.poll();await app.flush();assert.equal(app.el("updates-install-now").disabled,true);
});
test("non-admins receive the update notice while administration stays unloaded",async()=>{
 for(const role of ["config","read_only"]){const app=await page(role);assert.equal(app.calls.length,1);assert.equal(app.calls[0].name,"get_updates");assert.equal(app.notices.length,1);assert.equal(app.notices[0].available.tag,"v0.4.0-cs.rc.20");assert.equal(app.el("updates-repository").value,"");}
});

test("release channel changes are saved and version numbers link to their source",async()=>{
 const app=await page();app.el("updates-repository").value="sol1/pbsgui";app.el("updates-repository").onchange();
 app.el("updates-form").onsubmit({preventDefault(){}});await app.flush();assert.equal(app.calls.at(-1).args.settings.repository,"sol1/pbsgui");
 const versions=app.el("updates-version").children.filter(x=>x.children?.length);
 assert.equal(versions.length,2);assert.equal(versions[0].children[0].href,"https://github.com/Cormier-Solutions-LLC/pbsgui/releases");assert.equal(versions[1].children[0].href,"https://github.com/Cormier-Solutions-LLC/pbsgui/releases/tag/v0.4.0-cs.rc.20");
});

test("idle installation is an explicit option and one-click update uses a single ordered engine request",async()=>{
 const app=await page();app.el("updates-install").checked=true;app.el("updates-install").onchange();app.el("updates-when-idle").checked=true;
 app.el("updates-form").onsubmit({preventDefault(){}});await app.flush();assert.equal(app.calls.at(-1).args.settings.auto_install_when_idle,true);
 await app.el("updates-download-install").onclick();assert.equal(app.calls.at(-1).name,"download_and_install_update");
 app.el("updates-install").checked=false;app.el("updates-install").onchange();assert.equal(app.el("updates-when-idle").checked,false);assert.equal(app.el("updates-when-idle").disabled,true);
});


test("pending SQL recovery is visible without blocking idle installation",async()=>{
 const app=await page();app.view.installation_blockers=[];app.view.recovery_notes=["SQL backup ARGOSY_SITE (job nightly, operation fixture-operation) awaits completion verification. Staged files and recovery records are preserved across updates; resume the job afterward."];
 app.events.poll();await app.flush();assert.equal(app.el("updates-blockers").children.length,0);
 const list=app.el("updates-recovery-notes").children[1];assert.match(list.children[0].textContent,/ARGOSY_SITE.*fixture-operation.*preserved/);
 assert.equal(app.el("updates-install-now").disabled,false);await app.el("updates-install-now").onclick();assert.equal(app.calls.at(-1).name,"install_update");
 await app.el("updates-pending").onclick();assert.equal(app.calls.at(-1).name,"list_sql_pending");assert.match(app.el("updates-pending-output").textContent,/ARGOSY_SITE/);
 assert.equal(app.calls.some(call=>/delete|discard|cancel/.test(call.name)),false);
 app.view.installation_blockers=["backup job nightly is running: uploading"];app.events.poll();await app.flush();assert.match(app.el("updates-blockers").children[1].children[0].textContent,/nightly.*running/);
 app.view.recovery_notes=[];app.events.poll();await app.flush();assert.equal(app.el("updates-recovery-notes").children.length,0);
});

test("relay auto-updates default on and can be saved off independently",async()=>{
 const app=await page();assert.equal(app.el("updates-relays-asap").checked,true);
 app.el("updates-relays-asap").checked=false;
 app.el("updates-form").onsubmit({preventDefault(){}});await app.flush();
 assert.equal(app.calls.at(-1).args.settings.update_relay_agents_asap,false);
});


test("update links reject executable schemes, spoofed hosts and cross-repository release paths",async()=>{
 for(const source of ["javascript:alert(1)","https://github.com.attacker.invalid/owner/repo","https://user:pass@github.com/owner/repo","http://github.com/owner/repo","https://github.com/owner/repo/extra"]){
  const app=await page();app.view.repository=source;app.view.current_changelog="javascript:alert(1)";app.events.poll();await app.flush();
  assert.equal(app.el("updates-repository-link").href,"https://github.com/sol1/pbsgui/releases");
  assert.equal(app.el("updates-version").children[0].children[0].href,"https://github.com/sol1/pbsgui/releases");
 }
 for(const url of ["data:text/html,unsafe","https://github.com.attacker.invalid/owner/repo/releases","https://github.com/elsewhere/repo/releases","https://github.com/owner/repo/releases-malicious","https://user:pass@github.com/owner/repo/releases"]){
  const app=await page();app.view.repository="https://github.com/owner/repo";app.view.current_changelog=url;app.events.poll();await app.flush();
  assert.equal(app.el("updates-version").children[0].children[0].href,"https://github.com/owner/repo/releases");
 }
 const app=await page();app.view.repository="https://github.com/owner/repo";app.view.current_changelog="https://github.com/owner/repo/releases/tag/v1.2.3";app.events.poll();await app.flush();assert.equal(app.el("updates-version").children[0].children[0].href,app.view.current_changelog);
});

test("original is the default selectable source and free-form repositories are not submitted",async()=>{
 const app=await page("admin","sol1/pbsgui");
 assert.equal(app.el("updates-repository").value,"sol1/pbsgui");
 assert.match(app.panel.innerHTML,/<select id="updates-repository"/);
 assert.match(app.panel.innerHTML,/CS - Cormier-Solutions-LLC\/pbsgui/);
 assert.doesNotMatch(app.panel.innerHTML,/<input id="updates-repository"/);
 const before=app.calls.length;app.el("updates-repository").value="another-owner/pbsgui";
 app.el("updates-form").onsubmit({preventDefault(){}});await app.flush();
 assert.equal(app.calls.length,before);assert.match(app.el("updates-status").textContent,/Choose the Original or CS/);
});

test("changing sources pauses automatic installation and prevents actions on unsaved selections",async()=>{
 const app=await page();app.el("updates-install").checked=true;app.el("updates-when-idle").checked=true;
 app.el("updates-repository").value="sol1/pbsgui";app.el("updates-repository").onchange();
 assert.equal(app.el("updates-install").checked,false);assert.equal(app.el("updates-when-idle").checked,false);
 assert.equal(app.el("updates-check").disabled,true);assert.equal(app.el("updates-install-now").disabled,true);
 app.el("updates-form").onsubmit({preventDefault(){}});await app.flush();
 const saved=app.calls.at(-1).args.settings;assert.equal(saved.repository,"sol1/pbsgui");assert.equal(saved.auto_install,false);assert.equal(saved.auto_install_when_idle,false);
});

test("cross-channel versions retain separate changelog links and require manual confirmation",async()=>{
 const app=await page();app.view.repository="https://github.com/sol1/pbsgui";app.view.current_repository="https://github.com/Cormier-Solutions-LLC/pbsgui";
 app.view.settings.repository="sol1/pbsgui";app.view.source_switch=true;app.view.current_version="0.4.0-cs.rc.35";
 app.view.current_changelog="https://github.com/Cormier-Solutions-LLC/pbsgui/releases/tag/v0.4.0-cs.rc.35";app.view.available.tag="v0.4.0-rc.8";
 app.events["pbsgui-signed-in"]();await app.flush();
 const links=app.el("updates-version").children.filter(x=>x.children?.length);
 assert.equal(links[0].children[0].href,app.view.current_changelog);assert.equal(links[1].children[0].href,"https://github.com/sol1/pbsgui/releases/tag/v0.4.0-rc.8");
 assert.equal(app.el("updates-install").disabled,true);assert.match(app.el("updates-source-warning").textContent,/manual/);
 const before=app.calls.length;app.context.window.confirm=()=>false;await app.el("updates-install-now").onclick();assert.equal(app.calls.length,before);
 app.context.window.confirm=()=>true;await app.el("updates-install-now").onclick();assert.equal(app.calls.at(-1).name,"install_update");
});

test("legacy custom settings remain visible but require an explicit preset selection",async()=>{
 const app=await page("admin","legacy-owner/pbsgui");assert.equal(app.el("updates-repository").value,"");
 assert.match(app.el("updates-source-warning").textContent,/legacy custom source/i);assert.equal(app.el("updates-check").disabled,true);
 assert.equal(app.calls.length,1);
});
