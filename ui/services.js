(() => {
  "use strict";
  const $=id=>document.getElementById(id);
  const invoke=(...args)=>window.pbsgui.invoke(...args);
  let selected=null, stagingRoot="", busy=false, download=null, generation=0, session=0, enrolling=false;
  let registeredAgents=[];
  const role=()=>window.pbsgui.user?.role;
  const canEdit=()=>["admin","config"].includes(role());
  const message=text=>$("services-status").textContent=text;
  function button(text,action){const b=document.createElement("button");b.type="button";b.textContent=text;b.onclick=()=>work(action);return b;}
  async function work(action){
    if(busy)return;
    busy=true;message("");
    for(const id of ["services-refresh","services-enroll-submit","service-config-save"])$(id).disabled=true;
    try{await action();}catch(e){message(e?.message||String(e));}
    finally{busy=false;for(const id of ["services-refresh","services-enroll-submit","service-config-save"])$(id).disabled=false;}
  }
  function controllerAddress(port) {
    const hostname = String(location.hostname || "").replace(/^\[|\]$/g, "");
    if (!window.pbsgui.web || ["", "localhost", "127.0.0.1", "::1"].includes(hostname)) return "";
    return `${hostname.includes(":") ? `[${hostname}]` : hostname}:${port}`;
  }
  function showInstaller(link, build) {
    const version = String(build || "").split(" ")[0];
    const published = /^\d+\.\d+\.\d+-cs\.rc\.\d+$/.test(version);
    if (published) {
      link.href = `https://github.com/Cormier-Solutions-LLC/pbsgui/releases/download/v${version}/pbsgui-service_${version}_x64-setup.exe`;
    } else {
      link.removeAttribute("href");
    }
    link.classList.toggle("hidden", !published);
    return published;
  }
  async function showControllerInstaller(link) {
    try {
      const {engine_version} = await invoke("get_component_versions");
      return showInstaller(link, engine_version);
    } catch {
      return showInstaller(link);
    }
  }
  function clearEnrollmentDownload() {
    if (download) URL.revokeObjectURL(download.href);
    download = null;
    $("services-download").replaceChildren();
  }
  async function enroll({name, controller, confirmed, sqlHost}) {
    if (role() !== "admin") throw new Error("Admin credentials are required to enroll a service.");
    if (window.pbsgui.web && location.protocol !== "https:") throw new Error("Enable TLS in Settings and open PBSGui over HTTPS before creating a service enrollment.");
    if (!confirmed) throw new Error("Confirm this service enrollment first.");
    if (enrolling) return;
    const enrollmentSession = session;
    enrolling = true;
    try {
      const args = sqlHost === undefined ? {name, controller, confirmed} : {name, controller, confirmed, sqlHost};
      const result = await invoke("enroll_backup_service", args);
      if (enrollmentSession !== session || role() !== "admin") return;
      clearEnrollmentDownload();
      download = {
        name: result.enrollment.agent_name,
        href: URL.createObjectURL(new Blob([JSON.stringify(result.enrollment, null, 2)], {type: "application/json"}))
      };
      const link = document.createElement("a");
      link.href = download.href;
      link.download = `${download.name}-enrollment.json`;
      link.textContent = "Download private enrollment JSON";
      $("services-download").replaceChildren(link);
      render(result.setup);
      const access = result.firewall_address
        ? `The controller firewall now allows the relay port from ${result.firewall_address}.`
        : "Allow the relay port inbound on the controller from this SQL host.";
      message(`Install the service-only package on the SQL host and select this enrollment file. Keep it private and delete the downloaded file after successful pairing. ${access}`);
      return {link:link.cloneNode(true),firewallAddress:result.firewall_address};
    } finally {
      enrolling = false;
    }
  }
  function render(view){
    updateHeader(view.agents,false,view.build);
    $("services-controller").textContent=`Controller relay: ${view.bind}:${view.port} — ${view.listening?"listening":"starts when the first service is enrolled"}. SQL hosts connect outbound using pinned TLS.`;
    if (!$("services-address").value) $("services-address").value = controllerAddress(view.port);
    $("services-firewall").classList.toggle("hidden", !view.controller_firewall);
    $("services-sql-host").disabled = !view.controller_firewall;
    $("services-sql-host").required = !!view.controller_firewall;
    const version=String(view.build||"").split(" ")[0];
    const pushAll=$("services-push-all");
    pushAll.classList.toggle("hidden",role()!=="admin");
    pushAll.disabled=!view.agents.some(a=>a.connected&&a.managed&&String(a.version||"").split(" ")[0]!==version);
    pushAll.onclick=()=>window.RelayUpgradeBatch?.open(view.agents,version);
    showInstaller($("services-installer"), version);
    $("services-enroll").classList.toggle("hidden",role()!=="admin");
    const list=$("services-list");list.replaceChildren();
    if(!view.agents.length){list.textContent="No SQL-host services enrolled yet.";return;}
    for(const agent of view.agents){
      const row=document.createElement("div");row.className="job-row";
      const title=document.createElement("div");title.className="job-main";
      title.textContent=`${agent.name} — ${agent.connected?"Connected":"Offline"}${agent.host?` · ${agent.host}`:""}${agent.version?` · ${agent.version}`:""}${agent.connected&&!agent.managed?" · legacy relay":""}`;
      row.append(title);
      if(agent.incompatible){const warning=document.createElement("p");warning.className="warning";warning.textContent="Disabled: breaking relay protocol change. Update this relay to resume backups and restores.";title.append(warning);}
      else if(!agent.connected){const warning=document.createElement("p");warning.className="job-error";warning.textContent="Relay work is disabled until the service reconnects with valid enrollment.";title.append(warning);}
      else if(agent.version&&String(agent.version).split(" ")[0]!==version){const warning=document.createElement("p");warning.className="muted";warning.textContent="Version differs from the controller. Existing compatible features continue working; newer features need an update.";title.append(warning);}
      if(agent.update_status){const status=document.createElement("p");status.textContent=agent.update_status;title.append(status);}
      const configure=button(canEdit()?"Configure":"View setup",()=>open(agent.name));
      configure.disabled=!agent.connected||!agent.managed||agent.incompatible;row.append(configure);
      if(role()==="admin"){
        const update=button("Update relay",async()=>{
          const result=await invoke("update_relay_agent",{name:agent.name});render(result.setup);message(result.message);
        });
        update.disabled=!agent.connected||!agent.update_capable||String(agent.version||"").split(" ")[0]===version;
        update.title=agent.update_capable?"Update to the controller version when idle":"Install the current service-only package locally once to enable remote updates";
        row.append(update);
        const push=button(String(agent.version||"").split(" ")[0]===version?"Replace relay":"Push upgrade",()=>window.RemoteServiceWizard?.upgrade(agent));
        push.disabled=!agent.connected||!agent.managed;
        push.title="Install the controller's relay version over WinRM and preserve the verified enrollment";
        row.append(push);
      }
      if(role()==="admin")row.append(button(agent.connected ? "Unlink" : "Delete registration",async()=>{
        if(!window.confirm(`Delete the registration for ${agent.name} and revoke its controller access? Remote software and staged backups are retained.`))return;
        const result=await invoke("remove_backup_service",{name:agent.name});
        if (download?.name === agent.name) clearEnrollmentDownload();
        render(result.setup);message(result.message);
      }));
      list.append(row);
    }
  }
  async function open(name){
    const revision=++generation;
    const setup=await invoke("get_backup_service_config",{name});
    if(revision!==generation)return;
    renderConfig(name,setup);
  }
  function renderConfig(name,setup){
    selected=name;
    stagingRoot=setup.staging_root;
    $("service-config-title").textContent=`SQL-host configuration: ${name}`;
    const directory=$("service-config-root");
    directory.value=stagingRoot;
    directory.readOnly=role()!=="admin"||setup.staging_change_capable!==true;
    $("service-config-root-help").textContent=role()!=="admin"
      ? "An Admin can change this folder."
      : directory.readOnly
        ? "Update this relay to change the staging folder from PBSGui."
        : "Enter a new folder on a local drive. PBSGui creates it under an existing parent and keeps files in the previous folder.";
    const writers=$("service-config-writers");writers.replaceChildren();
    const seen=new Set();
    for(const service of setup.sql_services){
      const normalized=service.account.toLowerCase();if(seen.has(normalized))continue;seen.add(normalized);
      const label=document.createElement("label"),input=document.createElement("input");
      input.type="checkbox";input.value=service.account;input.name="service-writer";input.disabled=!canEdit();
      input.checked=setup.writer_identities.some(w=>w.toLowerCase()===normalized);
      label.append(input,document.createTextNode(` ${service.account} (${service.name})`));writers.append(label);
    }
    if(!seen.size)writers.textContent="No SQL Database Engine services were detected on this host.";
    $("service-config-save").classList.toggle("hidden",!canEdit());
    $("service-config").classList.remove("hidden");
  }
  async function load() {
    await work(async () => {
      try {
        render(await invoke("get_backup_service_setup"));
      } catch (e) {
        updateHeader([],true);
        message(e?.message || String(e));
        await showControllerInstaller($("services-installer"));
      }
    });
  }
  $("services-refresh").onclick=load;
  $("services-enroll").onsubmit=event=>{
    event.preventDefault();return work(async()=>{
      const enrollment = await enroll({
        name: $("services-name").value.trim(),
        controller: $("services-address").value.trim(),
        confirmed: $("services-confirm").checked,
        sqlHost: $("services-sql-host").disabled ? undefined : $("services-sql-host").value.trim()
      });
      if (enrollment) $("services-confirm").checked = false;
    });
  };
  $("service-config").onsubmit=event=>{
    event.preventDefault();return work(async()=>{
      if(!selected||!canEdit())throw new Error("Config or Admin credentials are required.");
      const writerIdentities=Array.from($("service-config-writers").querySelectorAll("input:checked")).map(i=>i.value);
      if(!writerIdentities.length)throw new Error("Select the SQL service identities allowed to write.");
      const name=selected, savingGeneration=generation;
      const args={name,writerIdentities};
      const input=$("service-config-root");
      if (role()==="admin"&&!input.readOnly) {
        const directory=input.value.trim();
        if (!directory) throw new Error("Enter a staging folder on the SQL host.");
        if (directory!==stagingRoot) args.staging={expected_directory:stagingRoot,directory};
      }
      const setup=await invoke("configure_backup_service",args);
      if(savingGeneration!==generation||selected!==name)return;
      renderConfig(name,setup);
      message(`Staging configured on the SQL host at ${setup.staging_root}.`);
    });
  };
  $("service-config-close").onclick=()=>{$("service-config").classList.add("hidden");selected=null;generation++;};
  window.addEventListener("pbsgui-signed-in",()=>{session++;generation++;selected=null;registeredAgents=[];$("service-config").classList.add("hidden");clearEnrollmentDownload();});
  async function choose(current){
    const setup=await invoke("get_backup_service_setup");
    return new Promise(resolve=>{
      const overlay=document.createElement("div");overlay.className="modal-overlay";
      const form=document.createElement("form");form.className="modal";
      const title=document.createElement("h2");title.textContent="Backup service for this SQL connection";
      const label=document.createElement("label");label.textContent="SQL-host service";
      const select=document.createElement("select");
      const direct=document.createElement("option");direct.value="";direct.textContent="No service — direct / agent-free connection";select.append(direct);
      for(const agent of setup.agents){const opt=document.createElement("option");opt.value=agent.name;opt.textContent=`${agent.name} — ${agent.connected?"connected":"offline"}${agent.host?` (${agent.host})`:""}`;select.append(opt);}
      select.value=current||"";label.append(select);
      const help=document.createElement("p");help.textContent="Enroll SQL-host services in Relay agents. SQL credentials stay on this management host. Existing agent-free staging settings are preserved.";
      const accept=document.createElement("button");accept.type="submit";accept.className="primary";accept.textContent="Use selected service";
      const cancel=document.createElement("button");cancel.type="button";cancel.textContent="Cancel";
      const close=value=>{overlay.remove();resolve(value);};
      cancel.onclick=()=>close(undefined);form.onsubmit=e=>{e.preventDefault();close(select.value||null);};
      form.append(title,label,help,accept,cancel);overlay.append(form);document.body.append(overlay);select.focus();
    });
  }
  async function sqlInventory() {
    const [connections, relays] = await Promise.allSettled([
      invoke("list_sql_connections"),
      invoke("list_relay_agents")
    ]);
    if (connections.status === "rejected") throw connections.reason;
    return {
      connections: connections.value,
      agents: relays.status === "fulfilled" ? relays.value : [],
      relaysUnavailable: relays.status === "rejected"
    };
  }
  function unlinkedSqlRelays(connections, agents) {
    const linked = new Set(connections.map(connection => connection.relay_agent).filter(Boolean));
    return agents.filter(agent => !linked.has(agent.name));
  }
  function relayIssue(connection, agents) {
    if (!connection.relay_agent || connection.relay_direct || connection.relay_fallback_direct) return "";
    const agent=agents.find(relay=>relay.name===connection.relay_agent);
    if (!agent?.connected) return `Relay ${connection.relay_agent} is offline or unenrolled`;
    if (agent.incompatible) return `Relay ${connection.relay_agent} requires an update`;
    return "";
  }
  function updateHeader(agents, unavailable, build) {
    registeredAgents=agents;
    const current=build||document.querySelector?.('meta[name="pbsgui-ui-version"]')?.content;
    window.HeaderStatus?.section("services", "inventory", unavailable ? "error" : null, "Relay status could not be loaded");
    if (unavailable) return;
    window.HeaderStatus?.replace("services", "agents", agents.flatMap(agent => {
      const title = agent.host && agent.host !== agent.name ? `${agent.name} (${agent.host})` : agent.name;
      const issue = (severity, detail) => ({id: agent.name, severity, title, detail});
      if (!agent.connected) return [issue("error", "The relay is offline. Backup and restore paths that use it are unavailable.")];
      if (/^Relay (update failed|did not reconnect)/i.test(agent.update_status || "")) return [issue("error", agent.update_status)];
      if (agent.incompatible) return [issue("error", "The relay protocol requires an update before backup and restore work can resume.")];
      if (agent.managed && window.RelayUpgradeBatch?.older?.(agent.version, current)) {
        return [issue("error", `Relay ${agent.version} can be updated to the controller version ${current}.`)];
      }
      return agent.managed ? [] : [issue("warning", "A legacy relay is connected. Install the current service-only package to manage its configuration and updates.")];
    }));
  }
  function restoreTargets(connections, agents, originalLabel) {
    const saved = connections.map(connection => {
      let label = `${connection.name} (${connection.server})`;
      const issue = relayIssue(connection, agents);
      if (connection.relay_agent) {
        label += ` · relay ${connection.relay_agent}`;
      }
      return {id: connection.id, label: issue ? `${label} · ${issue}` : label, disabled: !!issue};
    });
    const unlinked = unlinkedSqlRelays(connections, agents).map(agent => ({
      id: `unlinked:${agent.name}`,
      label: `${agent.host || agent.name} · relay ${agent.name} · SQL connection needed`,
      disabled: true
    }));
    return [{id: "", label: originalLabel}, ...saved, ...unlinked];
  }
  window.BackupServices={
    load,choose,enroll,controllerAddress,showInstaller,showControllerInstaller,
    sqlInventory,unlinkedSqlRelays,restoreTargets,relayIssue,updateHeader,registeredAgents:()=>registeredAgents
  };
  setInterval(()=>{if(!document.hidden&&!$("services-view").classList.contains("hidden"))load();},15000);
})();
