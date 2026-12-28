// Application updates are owned by the engine and continue while the UI is closed.
(()=>{
  "use strict";
  const el=id=>document.getElementById(id),invoke=(...args)=>window.pbsgui.invoke(...args);
  const upstream="sol1/pbsgui",experimental="Cormier-Solutions-LLC/pbsgui";
  const defaultRepository=`https://github.com/${upstream}`,addRepository="add-repository";
  function repositoryUrl(value,fallback=defaultRepository){
    try{const url=new URL(value);if(url.protocol==="https:"&&url.hostname==="github.com"&&!url.port&&!url.username&&!url.password&&/^\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+\/?$/.test(url.pathname))return url.origin+url.pathname.replace(/\/$/,"");}catch{}
    return fallback;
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
      <p>Source: <a id="updates-repository-link" href="${defaultRepository}/releases" target="_blank" rel="noopener">${upstream} releases</a></p>
      <p id="updates-version"></p><p id="updates-local-time"></p>
      <form id="updates-form">
        <h3 id="updates-general-heading">Update checks</h3>
        <label>GitHub repository source<select id="updates-repository">
          <option value="${upstream}">${upstream} (Default)</option>
          <option value="${experimental}">${experimental} (Experimental)</option>
          <option id="updates-repository-saved" hidden disabled></option>
          <option value="${addRepository}">Add a repo…</option>
        </select></label>
        <label id="updates-repository-custom-label" class="hidden">GitHub repository<input id="updates-repository-custom" type="text" required disabled placeholder="owner/repository or https://github.com/owner/repository"></label>
        <p>Changing the source clears the available and downloaded update selection. Packages must provide the PBSGui release assets and checksums.</p>
        <label><input id="updates-enabled" type="checkbox"> Check for updates automatically</label>
        <label>Check every (minutes)<input id="updates-interval" type="number" min="15" max="10080" value="360" required></label>
        <label>Release channel<select id="updates-channel"><option value="all">Stable and release candidates</option><option value="stable">Stable releases only</option></select></label>
        <div id="updates-release-picker" class="hidden">
          <label>Version to use<select id="updates-source-release" required disabled></select></label>
          <button id="updates-load-releases" type="button">Load versions</button>
          <p id="updates-release-picker-status" role="status"></p>
          <p>After saving, open Available update to install the selected version or download its manual installer.</p>
        </div>
        <section id="updates-compatibility" class="restore-warning hidden" aria-labelledby="updates-compatibility-heading">
          <h3 id="updates-compatibility-heading">Review release compatibility</h3>
          <div id="updates-compatibility-impact"></div>
          <div class="actions"><button id="updates-compatibility-cancel" type="button">Cancel</button><button id="updates-compatibility-continue" class="primary" type="button">Continue</button></div>
        </section>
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
        <button id="updates-save" type="submit" disabled>Save update settings</button>
      </form>
      <h3 id="updates-actions-heading">Available update</h3><p id="updates-support"></p>
      <p id="updates-manual-install" class="hidden">This release requires manual installation. <a id="updates-manual-download" target="_blank" rel="noopener">Download the selected package from GitHub</a>.</p>
      <div class="actions"><button id="updates-check" type="button">Check now</button><button id="updates-download-now" type="button">Download update</button><button id="updates-download-install" type="button">Download &amp; Install update</button><button id="updates-install-now" type="button">Install now (restart services)</button></div>
      <button id="updates-pending" type="button">Show pending SQL uploads</button><pre id="updates-pending-output" class="hidden"></pre><p id="updates-status" role="status" aria-live="polite"></p><div id="updates-blockers" role="status" aria-live="polite"></div><div id="updates-recovery-notes" role="status" aria-live="polite"></div>`;
    el("settings-view").append(panel);
    let versionRequest=0, pendingReview=null;
    function repositoryFields(focus=false){
      const adding=el("updates-repository").value===addRepository;
      const input=el("updates-repository-custom");
      el("updates-repository-custom-label").classList.toggle("hidden",!adding);
      input.disabled=!adding;
      if(adding&&focus)input.focus();
    }
    function fillRepository(repository){
      const source=repository||upstream;
      const preset=[upstream,experimental].find(name=>name.toLowerCase()===source.toLowerCase());
      const saved=el("updates-repository-saved");
      saved.hidden=saved.disabled=!!preset;
      saved.value=saved.textContent=preset?"":source;
      el("updates-repository").value=preset||source;
      el("updates-repository-custom").value="";
      repositoryFields();
    }
    function selectedRepository(){
      const chosen=el("updates-repository").value;
      return (chosen===addRepository?el("updates-repository-custom").value:chosen)
        .trim().replace(/\/+$/,"").replace(/^https:\/\/github\.com\//,"").replace(/\.git$/,"");
    }
    function sourceChanged(){
      return selectedRepository().toLowerCase()!==(view?.settings.repository||upstream).toLowerCase();
    }
    function channelChanged(){
      return !!view&&(el("updates-channel").value==="all")!==view.settings.include_prereleases;
    }
    function releaseFields(useSaved=false){
      versionRequest++;
      const changed=sourceChanged()||channelChanged();
      const pending=!changed&&view?.selected_release;
      const show=!!view&&(changed||!!pending);
      const select=el("updates-source-release");
      select.replaceChildren(new Option("Select a version",""));
      if(useSaved&&pending)select.append(new Option(pending,pending));
      select.value=useSaved&&pending?pending:"";
      select.disabled=!show;
      el("updates-release-picker").classList.toggle("hidden",!show);
      el("updates-release-picker-status").textContent="";
      el("updates-load-releases").disabled=false;
    }
    async function loadVersions(){
      const source=selectedRepository(),channel=el("updates-channel").value;
      const status=el("updates-release-picker-status"),select=el("updates-source-release");
      if(!source){status.textContent="Enter a GitHub repository first.";return;}
      const request=++versionRequest,previous=select.value;
      select.replaceChildren(new Option("Select a version",""));
      select.value="";
      el("updates-load-releases").disabled=true;
      status.textContent="Loading versions…";
      try{
        const {releases}=await invoke("list_update_releases",{repository:source,includePrereleases:channel==="all"});
        if(request!==versionRequest)return;
        for(const release of releases)select.append(new Option(release.tag+(release.prerelease?" (prerelease)":""),release.tag));
        select.value=releases.some(release=>release.tag===previous)?previous:"";
        status.textContent=releases.length?"":"No installable releases were found in this channel.";
      }catch(error){if(request===versionRequest)status.textContent=String(error);}
      finally{if(request===versionRequest)el("updates-load-releases").disabled=false;}
    }
    function scheduleFields(){const kind=el("updates-schedule").value;el("updates-days").classList.toggle("hidden",kind!=="weekly");el("updates-month-day-label").classList.toggle("hidden",kind!=="monthly");el("updates-month-weekday").classList.toggle("hidden",kind!=="monthly_weekday");}
    function buttons(){for(const id of ["updates-save","updates-check"])el(id).disabled=!view||busy||!!view?.installing;el("updates-download-now").disabled=busy||!view?.available||!!view?.installing;el("updates-install-now").disabled=busy||!view?.downloaded||!view?.can_install||!!view?.installing||!!view?.manual_install;el("updates-install").disabled=!view?.can_install;el("updates-when-idle").disabled=!view?.can_install||!el("updates-install").checked;el("updates-download-install").disabled=busy||!view?.available||!view?.can_install||!!view?.installing||!!view?.manual_install;}
    function display(value,fill){view=value;const summary=el("updates-version"),base=repositoryUrl(value.repository); summary.replaceChildren();
      const updateLabel=value.available?`Application update ${value.available.tag} is available`:"";
      window.HeaderStatus?.mirror("settings", "updates", el("updates-panel-pane-2-tab"));
      window.HeaderStatus?.section("settings","updates",value.available?"error":null,updateLabel);
      function versionLink(label,text,url,source=base){const span=document.createElement("span"),link=document.createElement("a");span.textContent=label+": ";link.textContent=text;link.href=releaseUrl(url,source);link.target="_blank";link.rel="noopener";span.append(link);summary.append(span,document.createTextNode(". "));}
      const currentSource=repositoryUrl(value.current_repository,base);
      versionLink("Current version",value.current_version,value.current_changelog||`${currentSource}/releases`,currentSource);
      if(value.available)versionLink(value.selected_release?"Selected version":"New version",value.available.tag,`${base}/releases/tag/${encodeURIComponent(value.available.tag)}`);
      else summary.append(document.createTextNode("New version: none found. "));
      summary.append(document.createTextNode(`Last checked: ${value.checked_at?new Date(value.checked_at*1000).toLocaleString():"never"}.`));
      el("updates-repository-link").href=releaseUrl(`${base}/releases`,base);el("updates-repository-link").textContent=`${value.settings.repository||upstream} releases`;
      const manual=!!(value.manual_install&&value.available?.asset);
      el("updates-manual-install").classList.toggle("hidden",!manual);
      if(manual)el("updates-manual-download").href=releaseUrl(`${base}/releases/download/${encodeURIComponent(value.available.tag)}/${encodeURIComponent(value.available.asset)}`,base);
      window.UpgradeStatus?.observe(value);el("updates-local-time").textContent=`Server clock: ${value.server_time}`;el("updates-support").textContent=value.installation_note||"";el("updates-status").textContent=value.message||"Automatic checks run in the background while the engine service is running.";
      const blockers=el("updates-blockers");blockers.replaceChildren();if(value.installation_blockers?.length){const heading=document.createElement("p"),list=document.createElement("ul");heading.textContent="Installation is waiting for:";for(const reason of value.installation_blockers){const item=document.createElement("li");item.textContent=reason;list.append(item);}blockers.append(heading,list);}
      const recovery=el("updates-recovery-notes");recovery.replaceChildren();if(value.recovery_notes?.length){const heading=document.createElement("p"),list=document.createElement("ul");heading.textContent="Pending SQL recovery — retained across updates (does not block installation):";for(const reason of value.recovery_notes){const item=document.createElement("li");item.textContent=reason;list.append(item);}recovery.append(heading,list);}
      if(fill){const s=value.settings;fillRepository(s.repository);el("updates-enabled").checked=s.enabled;el("updates-interval").value=s.check_interval_minutes;el("updates-channel").value=s.include_prereleases?"all":"stable";el("updates-download").checked=s.auto_download;el("updates-install").checked=s.auto_install;el("updates-when-idle").checked=!!s.auto_install_when_idle;el("updates-relays-asap").checked=s.update_relay_agents_asap!==false;el("updates-window").value=s.install_window_minutes;el("updates-schedule").value=s.schedule.type;el("updates-time").value=`${String(s.schedule.hour).padStart(2,"0")}:${String(s.schedule.minute).padStart(2,"0")}`;for(const [day]of weekdays)el(`updates-day-${day}`).checked=(s.schedule.days||[]).includes(day);el("updates-month-day").value=s.schedule.day||1;el("updates-week").value=s.schedule.week||1;el("updates-weekday").value=s.schedule.weekday??1;scheduleFields();releaseFields(true);}window.SettingsEditors?.update(value);if(fill)window.SettingsEditors?.loaded("updates-panel");buttons();}
    async function load(fill=true){
      const user=window.pbsgui.user,admin=user?.role==="admin";panel.classList.toggle("hidden",!admin);
      if(!user||document.body?.classList.contains("app-locked"))return;
      try{const value=await invoke("get_updates");if(window.pbsgui.user!==user||document.body?.classList.contains("app-locked"))return;if(admin)display(value,fill);else window.SettingsEditors?.update(value);}
      catch(error){if(admin){el("updates-status").textContent=String(error);window.HeaderStatus?.section("settings","updates","error","Update status could not be loaded",String(error));}}
    }
    function cancelReview(){
      pendingReview=null;el("updates-compatibility").classList.add("hidden");
      window.HeaderStatus?.mark(el("updates-panel-pane-0-tab"),null);
    }
    function renderReview(review,args){
      pendingReview={...args,compatibilityReview:review.token};
      el("updates-panel-pane-0-tab")?.click?.();
      window.HeaderStatus?.mark(el("updates-panel-pane-0-tab"),"warning",`Review release compatibility for ${review.release}`);
      const area=el("updates-compatibility-impact");area.replaceChildren();
      const message=document.createElement("p");
      message.textContent=review.configuration_verified
        ? `${review.release} can read the saved configuration. The listed relay paths, connections and dependent jobs will be disabled on those paths until the relays reconnect with a compatible version.`
        : `${review.release} does not declare support for the saved configuration. The listed connections and jobs may be unavailable until you restore a compatible controller or repair the affected configuration. This release requires manual installation.`;
      area.append(message);
      for(const [label,rows] of [["Relay agents",review.relays],["SQL connections",review.connections],["Jobs",review.jobs]]){
        if(!rows.length)continue;
        const heading=document.createElement("h4"),list=document.createElement("ul");heading.textContent=label;
        for(const row of rows){const item=document.createElement("li"),detail=row.reason||row.relays?.join(", ")||row.connection;item.textContent=detail?`${row.name} (${detail})`:row.name;list.append(item);}
        area.append(heading,list);
      }
      const warning=el("updates-compatibility");warning.classList.remove("hidden");warning.scrollIntoView?.({block:"nearest"});el("updates-compatibility-cancel").focus?.();
    }
    async function work(command,args){
      busy=true;buttons();const installing=["install_update","download_and_install_update"].includes(command),saving=command==="save_update_settings";
      if(installing)window.UpgradeStatus?.start(view);
      try{
        const result=await invoke(command,args);
        window.HeaderStatus?.section("settings","update-action",null);
        if(result.compatibility_review){renderReview(result.compatibility_review,args);return;}
        display(result,saving);
        if(saving){cancelReview();window.SettingsEditors?.saved("updates-panel");}
      }catch(error){
        el("updates-status").textContent=String(error);
        if(saving&&!el("updates-source-release").disabled){el("updates-release-picker-status").textContent=String(error);el("updates-panel-pane-0-tab")?.click?.();}
        window.HeaderStatus?.section("settings","update-action","error","An update operation failed",String(error));
        if(installing)window.UpgradeStatus?.failed(error);
      }
      finally{busy=false;buttons();}
    }
    el("updates-compatibility-cancel").onclick=cancelReview;
    el("updates-compatibility-continue").onclick=()=>{if(!busy&&pendingReview)return work("save_update_settings",pendingReview);};
    el("updates-form").oninput=el("updates-form").onchange=cancelReview;
    el("updates-repository").onchange=()=>{
      repositoryFields(true);
      releaseFields(true);
      if((sourceChanged()||channelChanged())&&el("updates-repository").value!==addRepository)return loadVersions();
    };
    el("updates-repository-custom").oninput=()=>releaseFields();
    el("updates-channel").onchange=()=>{
      releaseFields();
      if(!el("updates-source-release").disabled&&selectedRepository())return loadVersions();
    };
    el("updates-load-releases").onclick=loadVersions;
    el("updates-schedule").onchange=scheduleFields;
    el("updates-install").onchange=()=>{if(!el("updates-install").checked)el("updates-when-idle").checked=false;if(el("updates-install").checked){el("updates-enabled").checked=true;el("updates-download").checked=true;}buttons();};
    el("updates-form").onsubmit=event=>{
      event.preventDefault();
      if(!view||busy)return;
      const repository=selectedRepository(),select=el("updates-source-release");
      if(!repository){el("updates-release-picker-status").textContent="Enter a GitHub repository.";return;}
      if(!select.disabled&&!select.value){el("updates-release-picker-status").textContent="Select the version to use with this repository.";return;}
      const [hour,minute]=el("updates-time").value.split(":").map(Number);
      const schedule={type:el("updates-schedule").value,hour,minute};
      if(schedule.type==="weekly")schedule.days=weekdays.filter(([day])=>el(`updates-day-${day}`).checked).map(([day])=>day);
      if(schedule.type==="monthly")schedule.day=Number(el("updates-month-day").value);
      if(schedule.type==="monthly_weekday"){schedule.week=Number(el("updates-week").value);schedule.weekday=Number(el("updates-weekday").value);}
      const channel=el("updates-channel").value==="all";
      const selectedRelease=select.disabled?undefined:select.value;
      return work("save_update_settings",{settings:{repository,enabled:el("updates-enabled").checked,check_interval_minutes:Number(el("updates-interval").value),include_prereleases:channel,auto_download:el("updates-download").checked,auto_install:el("updates-install").checked,auto_install_when_idle:el("updates-when-idle").checked,update_relay_agents_asap:el("updates-relays-asap").checked,schedule,install_window_minutes:Number(el("updates-window").value)},selectedRelease});
    };
    el("updates-download-install").onclick=()=>{if(window.confirm(`Download, verify and install ${view?.selected_release||"this update"}? Services will restart when installation begins. Active jobs must finish first.`))return work("download_and_install_update");};
    el("updates-pending").onclick=async()=>{const output=el("updates-pending-output");output.classList.remove("hidden");try{const pending=await invoke("list_sql_pending");output.textContent=pending.length?JSON.stringify(pending,null,2):"No pending SQL uploads.";}catch(error){output.textContent=String(error);}};
    el("updates-check").onclick=()=>work("check_updates");el("updates-download-now").onclick=()=>work("download_update");el("updates-install-now").onclick=()=>{
      if(!view?.selected_release||window.confirm(`Install ${view.selected_release} from the selected repository? PBSGui services will restart.`))return work("install_update");
    };
    window.pbsgui.ready.then(()=>load());window.addEventListener("pbsgui-signed-in",()=>load());
    setInterval(()=>{if(!document.hidden)load(false);},15000);
    scheduleFields();
  });
})();
