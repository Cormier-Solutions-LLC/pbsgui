// Application updates are owned by the engine and continue while the UI is closed.
(()=>{
  "use strict";
  const el=id=>document.getElementById(id),invoke=(...args)=>window.pbsgui.invoke(...args);
  const defaultRepository="https://github.com/sol1/pbsgui";
  const releaseSources=["sol1/pbsgui","Cormier-Solutions-LLC/pbsgui"];
  function repositoryUrl(value){
    try{const url=new URL(value);if(url.protocol==="https:"&&url.hostname==="github.com"&&!url.port&&!url.username&&!url.password&&/^\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+\/?$/.test(url.pathname))return url.origin+url.pathname.replace(/\/$/,"");}catch{}
    return defaultRepository;
  }
  function releaseUrl(value,base){
    const fallback=base+"/releases";
    try{const url=new URL(value),expected=new URL(base);if(url.protocol==="https:"&&url.origin===expected.origin&&!url.username&&!url.password&&(url.pathname===expected.pathname+"/releases"||url.pathname.startsWith(expected.pathname+"/releases/")))return url.href;}catch{}
    return fallback;
  }
  let view=null,busy=false;
  window.addEventListener("DOMContentLoaded",()=>{
    const panel=document.createElement("div");panel.id="updates-panel";panel.className="settings-panel hidden";
    const weekdays=[[1,"Monday"],[2,"Tuesday"],[3,"Wednesday"],[4,"Thursday"],[5,"Friday"],[6,"Saturday"],[0,"Sunday"]];
    panel.innerHTML=`<h2>Application updates</h2>
      <p>Source: <a id="updates-repository-link" href="https://github.com/sol1/pbsgui/releases" target="_blank" rel="noopener">sol1/pbsgui releases</a></p>
      <p id="updates-version"></p><p id="updates-local-time"></p>
      <form id="updates-form">
        <h3 id="updates-general-heading">Update checks</h3><label>Release channel<select id="updates-repository" required><option value="">Choose a release channel</option><option value="sol1/pbsgui">Original - sol1/pbsgui</option><option value="Cormier-Solutions-LLC/pbsgui">CS - Cormier-Solutions-LLC/pbsgui</option></select></label><p id="updates-source-warning" role="status"></p>
        <p>The original source is the default. CS builds retain the 0.4.0 base and include cs in their release names. Changing channels clears cached selections and pauses automatic installation until a manual switch is completed.</p>
        <label><input id="updates-enabled" type="checkbox"> Check for updates automatically</label>
        <label>Check every (minutes)<input id="updates-interval" type="number" min="15" max="10080" value="360" required></label>
        <label>Release type<select id="updates-channel"><option value="all">Stable and release candidates</option><option value="stable">Stable releases only</option></select></label>
        <h3 id="updates-installation-heading">Installation policy</h3><label><input id="updates-download" type="checkbox"> Download updates automatically</label>
        <label><input id="updates-install" type="checkbox"> Install updates automatically during the schedule below</label>
        <label><input id="updates-when-idle" type="checkbox"> Install as soon as running jobs finish (outside the schedule)</label>
        <p>Waits for active jobs and restores. Pending SQL uploads are preserved and can resume after the update. Leave off to use the scheduled installation window.</p>
        <label class="check"><input id="updates-relays-asap" type="checkbox" checked> Update relay agents as soon as possible</label><p>Updates idle agents to the controller version. Disable this to update agents manually. Older compatible agents continue working without newer features.</p>
        <label>Install on<select id="updates-schedule"><option value="daily">Every day</option><option value="weekly">Selected weekdays</option><option value="monthly">Day of the month</option><option value="monthly_weekday">A weekday of the month</option></select></label>
        <div id="updates-days">${weekdays.map(([day,name])=>`<label><input id="updates-day-${day}" type="checkbox" value="${day}"> ${name}</label>`).join("")}</div>
        <label id="updates-month-day-label">Day of month<input id="updates-month-day" type="number" min="1" max="31" value="1"></label>
        <div id="updates-month-weekday"><label>Occurrence<select id="updates-week"><option value="1">First</option><option value="2">Second</option><option value="3">Third</option><option value="4">Fourth</option><option value="-1">Last</option></select></label><label>Weekday<select id="updates-weekday">${weekdays.map(([day,name])=>`<option value="${day}">${name}</option>`).join("")}</select></label></div>
        <label>Installation time (server local time)<input id="updates-time" type="time" value="03:00" required></label>
        <label>Installation window (minutes)<input id="updates-window" type="number" min="15" max="1440" value="120" required></label>
        <p>Installation waits for running backups and restores. Pending SQL staging files and recovery records are retained for job resumption after the update. Close desktop and console windows; the web interface reconnects after services restart. The existing interfaces and configuration are retained. A day beyond the end of a month uses that month's last day.</p>
        <button id="updates-save" type="submit">Save update settings</button>
      </form>
      <h3 id="updates-actions-heading">Available update</h3><p id="updates-support"></p>
      <div class="actions"><button id="updates-check" type="button">Check now</button><button id="updates-download-now" type="button">Download update</button><button id="updates-download-install" type="button">Download &amp; Install update</button><button id="updates-install-now" type="button">Install now (restart services)</button></div>
      <button id="updates-pending" type="button">Show pending SQL uploads</button><pre id="updates-pending-output" class="hidden"></pre><p id="updates-status" role="status" aria-live="polite"></p><div id="updates-blockers" role="status" aria-live="polite"></div><div id="updates-recovery-notes" role="status" aria-live="polite"></div>`;
    el("settings-view").append(panel);
    function scheduleFields(){const kind=el("updates-schedule").value;el("updates-days").classList.toggle("hidden",kind!=="weekly");el("updates-month-day-label").classList.toggle("hidden",kind!=="monthly");el("updates-month-weekday").classList.toggle("hidden",kind!=="monthly_weekday");}
    function sourceDirty(){return !!view && el("updates-repository").value!==(view.settings.repository||"sol1/pbsgui");}
    function buttons(){el("updates-save").disabled=busy||!!view?.installing;el("updates-check").disabled=busy||!!view?.installing||sourceDirty();el("updates-download-now").disabled=sourceDirty()||busy||!view?.available||!!view?.installing;el("updates-install-now").disabled=sourceDirty()||busy||!view?.downloaded||!view?.can_install||!!view?.installing;el("updates-install").disabled=!view?.can_install||!!view?.source_switch||sourceDirty();el("updates-when-idle").disabled=!view?.can_install||!el("updates-install").checked;el("updates-download-install").disabled=sourceDirty()||busy||!view?.available||!view?.can_install||!!view?.installing;}
    function display(value,fill){view=value;const summary=el("updates-version"),base=repositoryUrl(value.repository); summary.replaceChildren();
      function versionLink(label,text,url,source=base){const span=document.createElement("span"),link=document.createElement("a");span.textContent=label+": ";link.textContent=text;link.href=releaseUrl(url,source);link.target="_blank";link.rel="noopener";span.append(link);summary.append(span,document.createTextNode(". "));}
      const currentBase=repositoryUrl(value.current_repository||value.repository);versionLink("Current version",value.current_version,value.current_changelog||`${currentBase}/releases`,currentBase);
      if(value.available)versionLink("New version",value.available.tag,`${base}/releases/tag/${encodeURIComponent(value.available.tag)}`);
      else summary.append(document.createTextNode("New version: none found. "));
      summary.append(document.createTextNode(`Last checked: ${value.checked_at?new Date(value.checked_at*1000).toLocaleString():"never"}.`));
      el("updates-repository-link").href=releaseUrl(`${base}/releases`,base);el("updates-repository-link").textContent=`${value.settings.repository||"sol1/pbsgui"} releases`;
      window.UpgradeStatus?.observe(value);el("updates-local-time").textContent=`Server clock: ${value.server_time}`;el("updates-support").textContent=value.installation_note||"";el("updates-status").textContent=value.message||"Automatic checks run in the background while the engine service is running.";
      const blockers=el("updates-blockers");blockers.replaceChildren();if(value.installation_blockers?.length){const heading=document.createElement("p"),list=document.createElement("ul");heading.textContent="Installation is waiting for:";for(const reason of value.installation_blockers){const item=document.createElement("li");item.textContent=reason;list.append(item);}blockers.append(heading,list);}
      const recovery=el("updates-recovery-notes");recovery.replaceChildren();if(value.recovery_notes?.length){const heading=document.createElement("p"),list=document.createElement("ul");heading.textContent="Pending SQL recovery — retained across updates (does not block installation):";for(const reason of value.recovery_notes){const item=document.createElement("li");item.textContent=reason;list.append(item);}recovery.append(heading,list);}
      if(fill){const s=value.settings;el("updates-repository").value=releaseSources.includes(s.repository||"sol1/pbsgui")?(s.repository||"sol1/pbsgui"):"";el("updates-source-warning").textContent=!releaseSources.includes(s.repository||"sol1/pbsgui")?"A legacy custom source is configured. Choose a release channel before saving or updating.":value.source_switch?"The selected channel differs from this installation. Switching requires a reviewed manual installation and may offer an older or equivalent version.":"";el("updates-enabled").checked=s.enabled;el("updates-interval").value=s.check_interval_minutes;el("updates-channel").value=s.include_prereleases?"all":"stable";el("updates-download").checked=s.auto_download;el("updates-install").checked=s.auto_install;el("updates-when-idle").checked=!!s.auto_install_when_idle;el("updates-relays-asap").checked=s.update_relay_agents_asap!==false;el("updates-window").value=s.install_window_minutes;el("updates-schedule").value=s.schedule.type;el("updates-time").value=`${String(s.schedule.hour).padStart(2,"0")}:${String(s.schedule.minute).padStart(2,"0")}`;for(const [day]of weekdays)el(`updates-day-${day}`).checked=(s.schedule.days||[]).includes(day);el("updates-month-day").value=s.schedule.day||1;el("updates-week").value=s.schedule.week||1;el("updates-weekday").value=s.schedule.weekday??1;scheduleFields();}window.SettingsEditors?.update(value);if(fill)window.SettingsEditors?.loaded("updates-panel");buttons();}
    async function load(fill=true){
      const user=window.pbsgui.user,admin=user?.role==="admin";panel.classList.toggle("hidden",!admin);
      if(!user||document.body?.classList.contains("app-locked"))return;
      try{const value=await invoke("get_updates");if(window.pbsgui.user!==user||document.body?.classList.contains("app-locked"))return;if(admin)display(value,fill);else window.SettingsEditors?.update(value);}
      catch(error){if(admin)el("updates-status").textContent=String(error);}
    }
    async function work(command,args){busy=true;buttons();const installing=["install_update","download_and_install_update"].includes(command);if(installing)window.UpgradeStatus?.start(view);try{display(await invoke(command,args),false);if(command==="save_update_settings")window.SettingsEditors?.saved("updates-panel");}catch(error){el("updates-status").textContent=String(error);if(installing)window.UpgradeStatus?.failed(error);}finally{busy=false;buttons();}}
    el("updates-repository").onchange=()=>{
      if(sourceDirty()){el("updates-install").checked=false;el("updates-when-idle").checked=false;el("updates-source-warning").textContent="Save this channel before checking or downloading. Automatic installation is paused for the switch.";}else el("updates-source-warning").textContent=view?.source_switch?"This channel requires a manual switch before automatic installation can resume.":"";
      buttons();
    };
    el("updates-schedule").onchange=scheduleFields;
    el("updates-install").onchange=()=>{if(!el("updates-install").checked)el("updates-when-idle").checked=false;if(el("updates-install").checked){el("updates-enabled").checked=true;el("updates-download").checked=true;}buttons();};
    el("updates-form").onsubmit=event=>{event.preventDefault();if(!releaseSources.includes(el("updates-repository").value)){el("updates-status").textContent="Choose the Original or CS release channel.";return;}const [hour,minute]=el("updates-time").value.split(":").map(Number);const schedule={type:el("updates-schedule").value,hour,minute};if(schedule.type==="weekly")schedule.days=weekdays.filter(([day])=>el(`updates-day-${day}`).checked).map(([day])=>day);if(schedule.type==="monthly")schedule.day=Number(el("updates-month-day").value);if(schedule.type==="monthly_weekday"){schedule.week=Number(el("updates-week").value);schedule.weekday=Number(el("updates-weekday").value);}work("save_update_settings",{settings:{repository:el("updates-repository").value.trim(),enabled:el("updates-enabled").checked,check_interval_minutes:Number(el("updates-interval").value),include_prereleases:el("updates-channel").value==="all",auto_download:el("updates-download").checked,auto_install:!sourceDirty()&&el("updates-install").checked,auto_install_when_idle:!sourceDirty()&&el("updates-when-idle").checked,update_relay_agents_asap:el("updates-relays-asap").checked,schedule,install_window_minutes:Number(el("updates-window").value)}});};
    el("updates-download-install").onclick=()=>{if(window.confirm(view?.source_switch?"Switch to this release channel? The target may be older or equivalent and features may differ. Existing components must be compatible. Download, verify and install manually?":"Download, verify and install this update? Services will restart when installation begins. Active jobs must finish first."))return work("download_and_install_update");};
    el("updates-pending").onclick=async()=>{const output=el("updates-pending-output");output.classList.remove("hidden");try{const pending=await invoke("list_sql_pending");output.textContent=pending.length?JSON.stringify(pending,null,2):"No pending SQL uploads.";}catch(error){output.textContent=String(error);}};
    el("updates-check").onclick=()=>work("check_updates");el("updates-download-now").onclick=()=>work("download_update");el("updates-install-now").onclick=()=>{if(!view?.source_switch||window.confirm("Switch release channels and install this version? It may be older or equivalent and features may differ."))return work("install_update");};
    window.pbsgui.ready.then(()=>load());window.addEventListener("pbsgui-signed-in",()=>load());
    setInterval(()=>{if(!document.hidden)load(false);},15000);
    scheduleFields();
  });
})();
