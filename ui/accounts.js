// Local account controls shared by the browser and desktop transports.
(function(){
 "use strict";
 const el=id=>document.getElementById(id);
 let proxmox=false,pin=null,joinChallenge=null;
 function permissions(){
  const user=window.pbsgui.user;if(!user)return;
  const admin=user.role==="admin",config=admin||user.role==="config";
  el("app-user").textContent=`${user.username} (${user.role.replace("_"," ")})`;
  el("app-users-modal").classList.toggle("hidden",!admin);el("account-name").textContent=user.username;el("app-password").disabled=user.username.includes("@");el("app-password").title=user.username.includes("@")?"Change this password in Proxmox":"Change your application password";
  for(const button of document.querySelectorAll("[data-job-run], #restore-all, #restore-selected"))button.disabled=!admin;
  for(const button of document.querySelectorAll(".job-actions button"))button.disabled=button.dataset.jobRun?!admin&&!button.classList.contains("running"):button.dataset.jobCancel?!admin||button.dataset.cancelPending==="true":button.classList.contains("sql-metadata-repair-action")?!admin:!config;
  el("new-job").disabled=!config;
  for(const selector of ["#pbs-form","#sqlc-form","#notify-form","#metrics-form","#settings-form","#settings-cert-form"]){
   for(const control of document.querySelectorAll(`${selector} input, ${selector} select, ${selector} textarea, ${selector} button`))if(!config)control.disabled=true;
  }
  for(const id of ["settings-machine","settings-restart","settings-firewall-enable"])if(!config)el(id).disabled=true;
 }
 let editingSource="local";
 function editor(user=null){
  editingSource=user?.source||(proxmox?"proxmox":"local");
  el("app-user-source").value=editingSource;el("app-user-source").disabled=!!user;el("app-user-source-label").classList.toggle("hidden",!proxmox);
  el("app-edit-title").textContent=user?`Edit ${user.username}`:"Add user";
  el("app-edit-user").value=user?.username||"";el("app-edit-user").readOnly=!!user;
  el("app-edit-email").value=user?.email||"";
  el("app-edit-role").value=user?.role||(proxmox?"read_only":"read_only");el("app-edit-enabled").checked=user?.enabled!==false;el("app-edit-password").value="";el("app-edit-status").textContent="";
  sourceFields();window.FormDialogs?.open("app-users-form");
 }
 function sourceFields(){
  editingSource=el("app-user-source").value;const external=editingSource==="proxmox";
  el("app-edit-password").closest("label").classList.toggle("hidden",external);
  el("app-edit-email-label").classList.toggle("hidden",external);
  el("app-edit-help").textContent=external?"Use an existing user@realm in PBS-SQL-Backup or PBS-SQL-Backup-Admin. Enable/disable controls PBSGui access only. Manage identity passwords and group membership in Proxmox.":proxmox?"Local recovery accounts must be Admin while Proxmox sign-in is configured. The master administrator cannot be disabled.":"Create an application account, select a role and set a password. Disable keeps the account and prevents sign-in.";
  el("app-edit-role").disabled=proxmox&&!external;if(proxmox&&!external)el("app-edit-role").value="admin";
 }
 async function users(){
  let rows= (await window.pbsgui.invoke("list_users")).map(u=>({...u,source:"local"}));proxmox=!!window.pbsgui.provider?.enabled;
  if(proxmox){const view=await window.pbsgui.invoke("get_proxmox_auth");rows.push(...view.members.map(username=>({username,role:view.roles[username]||"read_only",enabled:!(view.disabled_users||[]).includes(username),master:username==="root@pam",source:"proxmox"})));el("proxmox-endpoint").value=view.endpoint;pin={endpoint:view.endpoint,sha256:view.sha256};el("proxmox-trust").checked=true;el("proxmox-certificate").textContent=`Saved certificate SHA-256: ${view.sha256}`;el("proxmox-save-trust").disabled=false;el("app-users-status").textContent=view.membership_error||`Access groups: ${view.group}, ${view.admin_group}. Proxmox passwords remain managed in Proxmox.`;}
  const table=document.createElement("table");table.className="data-grid";const head=document.createElement("thead"),hr=document.createElement("tr");for(const label of ["User","Source","Role","Status","Actions"]){const th=document.createElement("th");th.scope="col";th.textContent=label;hr.append(th);}head.append(hr);table.append(head);const body=document.createElement("tbody");
  for(const user of rows){const row=document.createElement("tr");for(const text of [user.username+(user.master?" (recovery administrator)":""),user.source==="local"?"Local":"Proxmox",user.role.replace("_"," "),user.enabled?"Enabled":"Disabled"]){const cell=document.createElement("td");cell.textContent=text;row.append(cell);}const actions=document.createElement("td"),edit=document.createElement("button"),toggle=document.createElement("button");edit.type=toggle.type="button";edit.textContent="Edit";edit.onclick=()=>editor(user);toggle.textContent=user.enabled?"Disable":"Enable";toggle.disabled=user.master;toggle.onclick=async()=>{if(!confirm(`${user.enabled?"Disable":"Enable"} PBSGui access for ${user.username}?`))return;try{await window.pbsgui.invoke(user.source==="proxmox"?"set_proxmox_access":"save_user",{username:user.username,role:user.role,enabled:!user.enabled,password:null});if(user.source==="proxmox"||user.username===window.pbsgui.user?.username){await window.pbsgui.signOut();return;}await users();}catch(error){el("app-users-status").textContent=String(error);}};actions.append(edit,toggle);row.append(actions);body.append(row);}table.append(body);el("app-users-list").replaceChildren(table);
 }
 window.addEventListener("DOMContentLoaded",()=>{
  el("settings-view").append(el("app-users-modal"));
  el("app-users-modal").addEventListener("pbsgui-form-opened",async()=>{try{await users();}catch(error){el("app-users-status").textContent=String(error);}});
  el("app-users-close").onclick=()=>window.FormDialogs?.close("app-users-modal");
  el("app-users-add").onclick=()=>editor();el("app-user-source").onchange=sourceFields;el("app-edit-cancel").onclick=()=>window.FormDialogs.close("app-users-form");
  el("app-users-form").onsubmit=async event=>{event.preventDefault();try{const external=editingSource==="proxmox";await window.pbsgui.invoke(external?"set_proxmox_access":"save_user",{username:el("app-edit-user").value,role:el("app-edit-role").value,enabled:el("app-edit-enabled").checked,password:el("app-edit-password").value||null,...(external?{}:{email:el("app-edit-email").value.trim()})});el("app-edit-password").value="";window.FormDialogs.close("app-users-form");if(external){await window.pbsgui.signOut();return;}await users();window.FormDialogs.open("app-users-modal");el("app-users-status").textContent="User saved. Existing sessions for that user were revoked.";}catch(error){el("app-edit-password").value="";el("app-edit-status").textContent=String(error);}};
  el("proxmox-endpoint").oninput=()=>{pin=null;joinChallenge=null;el("proxmox-trust").checked=false;el("proxmox-root-password").value="";el("proxmox-certificate").textContent="";};
  el("proxmox-preview").onclick=async()=>{try{pin=null;el("proxmox-trust").checked=false;const endpoint=el("proxmox-endpoint").value.trim();const certificate=await window.pbsgui.invoke("preview_proxmox_certificate",{endpoint});pin={endpoint,sha256:certificate.sha256};el("proxmox-certificate").textContent=JSON.stringify(certificate,null,2);}catch(error){el("proxmox-join-status").textContent=String(error);}};
  el("proxmox-save-trust").onclick=async()=>{try{if(!window.pbsgui.ignoreCertificateErrors&&(!pin||pin.endpoint!==el("proxmox-endpoint").value.trim()||!el("proxmox-trust").checked))throw new Error("Preview, verify and accept the Proxmox certificate first.");el("proxmox-join-status").textContent=await window.pbsgui.invoke("trust_proxmox_certificate",{endpoint:el("proxmox-endpoint").value.trim(),sha256:pin?.sha256||"",confirmed:true});window.SettingsEditors?.saved("app-users-modal");}catch(error){el("proxmox-join-status").textContent=String(error);}};
  el("proxmox-join-form").onsubmit=async event=>{event.preventDefault();const secret=el("proxmox-root-password");const password=secret.value;secret.value="";try{if(!window.pbsgui.ignoreCertificateErrors&&(!pin||pin.endpoint!==el("proxmox-endpoint").value.trim()||!el("proxmox-trust").checked))throw new Error("Preview, verify and accept the Proxmox certificate first.");const result=await window.pbsgui.invoke("join_proxmox",{endpoint:el("proxmox-endpoint").value.trim(),sha256:pin?.sha256||"",password,challenge:joinChallenge});if(result.mfa_required){joinChallenge=result.challenge;el("proxmox-root-label").textContent="Root MFA response (totp:123456 or recovery:CODE)";el("proxmox-join-status").textContent="Complete root MFA to finish setup.";secret.focus();return;}joinChallenge=null;el("proxmox-join-status").textContent="Connected. Sign in through Proxmox as root@pam, then add users to PBS-SQL-Backup or PBS-SQL-Backup-Admin. Admin-group members have full PBSGui Admin rights.";await window.pbsgui.signOut();}catch(error){el("proxmox-join-status").textContent=String(error);}};
  el("app-password").onclick=()=>{el("account-menu").open=false;for(const id of ["app-current-password","app-new-password","app-new-password-confirm"])el(id).value="";el("app-password-modal").classList.remove("hidden");};
  el("app-password-close").onclick=()=>el("app-password-modal").classList.add("hidden");
  el("app-password-form").onsubmit=async event=>{event.preventDefault();try{if(el("app-new-password").value!==el("app-new-password-confirm").value)throw new Error("Passwords do not match.");await window.pbsgui.invoke("change_password",{current:el("app-current-password").value,password:el("app-new-password").value});await window.pbsgui.signOut();}catch(error){el("app-password-status").textContent=String(error);}};
  document.addEventListener("click",event=>{if(!el("account-menu").contains(event.target))el("account-menu").open=false;});
  document.addEventListener("keydown",event=>{if(event.key==="Escape")el("account-menu").open=false;});
  window.pbsgui.ready.then(permissions);window.addEventListener("pbsgui-signed-in",permissions);
  new MutationObserver(permissions).observe(document.querySelector("main"),{childList:true,subtree:true});
 });
})();
