// Admin-only portable recovery, shared by browser and desktop.
(()=>{
  "use strict";
  const el=id=>document.getElementById(id),invoke=(...args)=>window.pbsgui.invoke(...args);
  let reviewed=null,download=null,scheduleView=null;
  const panel=document.createElement("div");panel.id="configuration-panel";panel.className="settings-panel hidden";
  panel.innerHTML=`<h2>Application configuration backup</h2>
    <p id="configuration-protection" role="status">Checking configuration encryption…</p>
    <p>Download settings, jobs, connections, saved certificate trust, credentials, the machine configuration key and backup encryption keys in an encrypted recovery file. Schedule encrypted copies to a folder or a PBS server below.</p>
    <p id="configuration-auto-summary">Automatic backup: loading…</p>
    <h3>Automatic configuration backups</h3>
    <form id="configuration-schedule-form">
      <label><input id="configuration-auto-enabled" type="checkbox"> Enable automatic configuration backups</label>
      <label>Destination<select id="configuration-auto-destination"><option value="folder">Folder on the engine host</option><option value="pbs">PBS server</option></select></label>
      <label id="configuration-auto-folder-label">Backup folder<input id="configuration-auto-folder" type="text" placeholder="Absolute folder outside application configuration"></label>
      <div id="configuration-auto-pbs-fields" class="hidden"><label>PBS server<select id="configuration-auto-server"></select></label><label>PBS backup group<input id="configuration-auto-group" type="text" value="pbsgui-configuration"></label></div>
      <label>Schedule<select id="configuration-auto-kind"><option value="daily">Every day</option><option value="weekly">Selected weekdays</option><option value="monthly">Day of the month</option><option value="interval">Every N minutes</option></select></label>
      <div id="configuration-auto-days">${[[1,"Monday"],[2,"Tuesday"],[3,"Wednesday"],[4,"Thursday"],[5,"Friday"],[6,"Saturday"],[0,"Sunday"]].map(([d,n])=>`<label><input id="configuration-auto-day-${d}" type="checkbox"> ${n}</label>`).join("")}</div>
      <label id="configuration-auto-month-label">Day of month<input id="configuration-auto-month" type="number" min="1" max="31" value="1"></label>
      <label id="configuration-auto-interval-label">Interval (minutes)<input id="configuration-auto-interval" type="number" min="1" max="4294967295" value="1440"></label>
      <label id="configuration-auto-time-label">Time (engine local time)<input id="configuration-auto-time" type="time" value="02:00"></label>
      <label>Keep newest backups (local folder)<input id="configuration-auto-keep" type="number" min="1" max="10000" value="14" required></label>
      <label>Delete local backups older than (days; 0 disables age cleanup)<input id="configuration-auto-age" type="number" min="0" max="36500" value="30" required></label>
      <p>Cleanup runs after successful backups. It only removes this automatic job's recovery files and always keeps the newest completed copy. PBS retention is controlled by the PBS server's pruning policy.</p>
      <label>Recovery password (blank keeps the saved password)<input id="configuration-auto-password" type="password" minlength="12" maxlength="256" autocomplete="new-password"></label>
      <label>Confirm new recovery password<input id="configuration-auto-confirm" type="password" autocomplete="new-password"></label>
      <button type="submit">Save automatic backup settings</button><p id="configuration-auto-status" role="status"></p>
    </form>
    <h3>Download a backup now</h3>
    <form id="configuration-export"><label>Recovery password<input id="configuration-password" type="password" minlength="12" maxlength="256" required autocomplete="new-password"></label><label>Confirm recovery password<input id="configuration-confirm" type="password" required autocomplete="new-password"></label><button type="submit">Download encrypted configuration backup</button></form>
    <p id="configuration-download"></p>
    <p>Keep the recovery password outside PBSGui. This file includes the machine configuration key and can recover settings and credentials on another installation. Restored settings are encrypted with the destination machine’s key. Pending SQL operations and one-use admin tokens are excluded.</p>
    <details><summary>Back up or recover just the machine configuration key</summary>
      <p>Normal upgrades, uninstalls and reinstalls preserve the machine key in its separate protected directory. Do not delete that directory. Windows reinstallation or moving encrypted configuration to another machine requires recovery.</p>
      <p>Run locally in an elevated console. Passwords are prompted and never placed in command arguments.</p>
      <pre>pbsgui-config.exe configuration-key backup --file D:/Recovery/pbsgui-key.pbsgui</pre>
      <p>To recover a lost key, close PBSGui applications and stop the engine and web services first. Use the key backup or a configuration backup created with this version.</p>
      <pre>pbsgui-config.exe configuration-key restore --file D:/Recovery/pbsgui-key.pbsgui --confirmation RESTORE</pre>
      <p>Keep the recovery file and password separately, outside this server. Recovering only the key does not restore Windows Credential Manager entries; use configuration restore to recover credentials on a replacement machine.</p>
    </details>
    <h3>Restore application configuration</h3>
    <form id="configuration-import"><label>Encrypted recovery file<input id="configuration-file" type="file" accept=".pbsgui" required></label><label>Recovery password<input id="configuration-restore-password" type="password" required autocomplete="off"></label><button type="submit">Preview configuration restore</button></form>
    <pre id="configuration-preview" style="white-space:pre-wrap"></pre>
    <label><input id="configuration-resume" type="checkbox"> Resume the backup's original schedules. Leave unchecked to restore jobs as manual restore points.</label>
    <label><input id="configuration-restore-confirm" type="checkbox"> Replace this installation's configuration and credentials when the engine restarts.</label>
    <button id="configuration-restore" type="button" disabled>Stage configuration restore</button>
    <p id="configuration-status" role="status"></p>`;
  function admin(){if(window.pbsgui.user?.role!=="admin")throw new Error("Admin role required for application configuration backups.");}
  function clearReview(){reviewed=null;el("configuration-restore").disabled=true;el("configuration-restore-confirm").checked=false;}
  window.addEventListener("DOMContentLoaded",()=>{
    el("settings-view").append(panel);
    panel.addEventListener("pbsgui-form-closed",clearReview);
    function scheduleFields(){const kind=el("configuration-auto-kind").value;el("configuration-auto-days").classList.toggle("hidden",kind!=="weekly");el("configuration-auto-month-label").classList.toggle("hidden",kind!=="monthly");el("configuration-auto-interval-label").classList.toggle("hidden",kind!=="interval");el("configuration-auto-time-label").classList.toggle("hidden",kind==="interval");const folder=el("configuration-auto-destination").value==="folder";el("configuration-auto-folder-label").classList.toggle("hidden",!folder);el("configuration-auto-pbs-fields").classList.toggle("hidden",folder);}
    function scheduleText(s){const time=`${String(s.hour||0).padStart(2,"0")}:${String(s.minute||0).padStart(2,"0")}`;switch(s.kind){case "daily":return `Daily at ${time}`;case "weekly":return `${(s.days||[]).map(d=>["Sunday","Monday","Tuesday","Wednesday","Thursday","Friday","Saturday"][d]).join(", ")} at ${time}`;case "monthly":return `Day ${s.day} each month at ${time}`;case "interval":return `Every ${s.minutes} minutes`;default:return "Manual";}}
    function displaySchedule(value,fill){scheduleView=value;const protection=value.protection;el("configuration-protection").textContent=protection?.enabled?`Configuration encrypted at rest. ${protection.machine_bound?"Windows machine-protected key":"Owner-only key storage"}. Key ID: ${protection.key_id}. Key is included in encrypted configuration backups.`:"Configuration encryption status unavailable; check the engine startup log.";el("configuration-auto-summary").textContent=`Auto backup: ${value.enabled?"On":"Off"}. Last backup: ${value.last_backup?new Date(value.last_backup*1000).toLocaleString():"never"}. Schedule: ${scheduleText(value.job.schedule)} (engine local time).`;if(!fill)return;const j=value.job,s=j.schedule,d=j.destination;el("configuration-auto-enabled").checked=value.enabled;el("configuration-auto-destination").value=d.type;el("configuration-auto-folder").value=d.path||"";el("configuration-auto-server").value=d.server_id||"";el("configuration-auto-group").value=d.backup_id||"pbsgui-configuration";el("configuration-auto-kind").value=s.kind==="manual"?"daily":s.kind;el("configuration-auto-time").value=`${String(s.hour??2).padStart(2,"0")}:${String(s.minute||0).padStart(2,"0")}`;for(let d=0;d<7;d++)el(`configuration-auto-day-${d}`).checked=(s.days||[1]).includes(d);el("configuration-auto-month").value=s.day||1;el("configuration-auto-interval").value=s.minutes||1440;el("configuration-auto-keep").value=value.keep_last;el("configuration-auto-age").value=value.retention_days;scheduleFields();}
    async function loadSchedule(fill=true){if(window.pbsgui.user?.role!=="admin")return;try{if(fill){const servers=await invoke("list_pbs_servers");el("configuration-auto-server").replaceChildren(...servers.map(s=>{const option=document.createElement("option");option.value=s.id;option.textContent=s.name;return option;}));}displaySchedule(await invoke("get_configuration_schedule"),fill);}catch(e){el("configuration-auto-status").textContent=String(e);}}
    el("configuration-auto-kind").onchange=scheduleFields;el("configuration-auto-destination").onchange=scheduleFields;
    el("configuration-schedule-form").onsubmit=async event=>{event.preventDefault();try{admin();if(!scheduleView)throw new Error("Load the configuration schedule first.");const password=el("configuration-auto-password").value;if(password!==el("configuration-auto-confirm").value)throw new Error("Recovery passwords do not match.");const kind=el("configuration-auto-kind").value,[hour,minute]=el("configuration-auto-time").value.split(":").map(Number);let schedule={kind,hour,minute};if(kind==="weekly")schedule.days=Array.from({length:7},(_,i)=>i).filter(d=>el(`configuration-auto-day-${d}`).checked);if(kind==="monthly")schedule.day=Number(el("configuration-auto-month").value);if(kind==="interval")schedule={kind,minutes:Number(el("configuration-auto-interval").value)};if(!el("configuration-auto-enabled").checked)schedule={kind:"manual"};const destination=el("configuration-auto-destination").value==="folder"?{type:"folder",path:el("configuration-auto-folder").value.trim()}:{type:"pbs",server_id:el("configuration-auto-server").value,backup_id:el("configuration-auto-group").value.trim()};const value=await invoke("save_configuration_schedule",{job:{...scheduleView.job,schedule,destination},password:password||null,keepLast:Number(el("configuration-auto-keep").value),retentionDays:Number(el("configuration-auto-age").value)});displaySchedule(value,true);el("configuration-auto-status").textContent="Automatic backup settings saved. Keep the recovery password separately.";window.SettingsEditors?.saved("configuration-panel");}catch(e){el("configuration-auto-status").textContent=String(e);}finally{el("configuration-auto-password").value="";el("configuration-auto-confirm").value="";}};
    window.pbsgui.ready.then(()=>loadSchedule());window.addEventListener("pbsgui-signed-in",()=>loadSchedule());setInterval(()=>{if(!document.hidden&&!el("settings-view").classList.contains("hidden"))loadSchedule(false);},15000);scheduleFields();
    const permissions=()=>panel.classList.toggle("hidden",window.pbsgui.user?.role!=="admin");
    window.pbsgui.ready.then(permissions);window.addEventListener("pbsgui-signed-in",()=>{clearReview();if(download){URL.revokeObjectURL(download);download=null;}el("configuration-download").replaceChildren();permissions();});
    el("configuration-export").onsubmit=async event=>{
      event.preventDefault();
      try{
        admin();const user=window.pbsgui.user,password=el("configuration-password").value;
        if(password!==el("configuration-confirm").value)throw new Error("Recovery passwords do not match.");
        el("configuration-status").textContent="Encrypting configuration backup…";
        const result=await invoke("backup_configuration",{password});
        if(window.pbsgui.user!==user)throw new Error("Sign-in changed; request a new backup.");
        if(download)URL.revokeObjectURL(download);
        download=URL.createObjectURL(new Blob([result.data],{type:"application/octet-stream"}));
        const link=document.createElement("a");link.href=download;link.download=result.filename;link.textContent="Download encrypted configuration backup";el("configuration-download").replaceChildren(link);link.click();
        el("configuration-status").textContent="Encrypted configuration backup downloaded. Keep its recovery password separately.";window.SettingsEditors?.saved("configuration-panel");
      }catch(error){el("configuration-status").textContent=String(error);}
      finally{el("configuration-password").value="";el("configuration-confirm").value="";}
    };
    el("configuration-import").onsubmit=async event=>{
      event.preventDefault();clearReview();
      try{
        admin();const user=window.pbsgui.user,file=el("configuration-file").files?.[0];
        if(!file||file.size>24*1024*1024)throw new Error("Choose an encrypted configuration file no larger than 24 MiB.");
        const data=await file.text(),password=el("configuration-restore-password").value;
        const view=await invoke("inspect_configuration_backup",{data,password});
        if(window.pbsgui.user!==user)throw new Error("Sign-in changed; preview again.");
        reviewed={data,user};el("configuration-preview").textContent=JSON.stringify(view,null,2);
        el("configuration-status").textContent="Review the backup, select whether to resume schedules, then confirm restoration.";
      }catch(error){el("configuration-status").textContent=String(error);el("configuration-restore-password").value="";}
    };
    for(const id of ["configuration-file","configuration-restore-password"])el(id).addEventListener("input",clearReview);
    el("configuration-restore-confirm").onchange=()=>el("configuration-restore").disabled=!reviewed||!el("configuration-restore-confirm").checked;
    el("configuration-restore").onclick=async()=>{
      try{
        admin();if(!reviewed||reviewed.user!==window.pbsgui.user||!el("configuration-restore-confirm").checked)throw new Error("Preview and confirm restoration first.");
        el("configuration-restore").disabled=true;
        const message=await invoke("restore_configuration",{data:reviewed.data,password:el("configuration-restore-password").value,confirmed:true,resumeSchedules:el("configuration-resume").checked});
        window.SettingsEditors?.saved("configuration-panel");el("configuration-status").textContent=message+" Run in elevated PowerShell: Restart-Service pbsgui-engine; Restart-Service pbsgui-web. Sign in using the restored credentials.";
      }catch(error){el("configuration-status").textContent=String(error);}
      finally{clearReview();el("configuration-restore-password").value="";el("configuration-file").value="";}
    };
  });
})();
