// Native backup staging and scoped credential setup, shared by web and desktop.
(() => {
  "use strict";
  const $ = id => document.getElementById(id);
  const invoke = (...args) => window.pbsgui.invoke(...args);
  const native = !!window.__TAURI__?.core;
  let replicas = [], preview = null, revision = 0, savedId = null, lastView = {}, stale = false;
  let connectionCredentialsAvailable = false;
  const section = document.createElement("fieldset");
  section.id = "sql-native";
  section.innerHTML = `<legend>SQL backup method and setup</legend>
    <section id="sqlw-options">
    <div id="sqlw-native-intro"><p>Choose how SQL Server sends backup data to PBSGui.</p><dl><dt>VDI — default</dt><dd>Streams SQL Server backup data through PBSGui or a selected Windows SQL-host service to PBS or a folder. No SQL staging file is needed. Requires Windows VDI on the SQL host and an existing SQL sysadmin connection; PBSGui never grants sysadmin.</dd><dt>SQL staging</dt><dd>SQL Server writes .bak/.trn files to a protected folder. PBSGui uploads or copies them, keeping completed files until the destination confirms success. Supports scoped backup permissions and remote UNC access, or local staging through a SQL-host service. Requires backup disk space.</dd></dl></div>
    <fieldset id="sqlw-enabled"><legend>Backup method</legend><label class="check"><input id="sqln-vdi" name="sql-backup-method" type="radio" value="vdi" checked> VDI (default)</label><div id="sqln-fallback-panel"><label class="check"><input id="sqln-fallback" type="checkbox"> Use SQL Staging if VDI fails</label><p>Configure SQL staging in the next step. If VDI fails, PBSGui retries that database using SQL staging. Cancellation stops the job. After a failed VDI log stream, staging takes a new full backup to establish a recoverable chain.</p></div><label class="check"><input id="sqln-enabled" name="sql-backup-method" type="radio" value="staging"> SQL Staging</label></fieldset>
    <fieldset class="sql-recovery-options"><legend>Recovery and staged-data cleanup</legend><label class="check"><input id="sqln-retry-full" type="checkbox"> Retry with a fresh full backup after failure</label><p class="muted">Uses the saved backup account. An interrupted SQL staging operation must first be confirmed inactive with no completed backup awaiting upload. Its recovery record and payload are retained before starting a new full backup. Existing destination backups and failure history stay intact. Permission or activity uncertainty stops recovery.</p><label class="check"><input id="sqln-cleanup-full" type="checkbox"> Clean up obsolete staging after a successful full backup</label><div id="sqln-cleanup-kinds"><label class="check"><input id="sqln-cleanup-retained" type="checkbox" checked> Retained</label><label class="check"><input id="sqln-cleanup-failed" type="checkbox" checked> Failed</label><label class="check"><input id="sqln-cleanup-cancelled" type="checkbox" checked> Cancelled</label></div><p class="muted">Removes only exact, inactive staged payloads for the same job, database and destination, after the new full backup is verified at its destination. Recovery records, run history and destination backups remain. Cleanup is off by default.</p></fieldset>
    </section>
    <div id="sqln-fields" class="hidden">
      <section id="sqlw-staging"><h3>Staging</h3>
      <label>SQL-visible staging folder<input id="sqln-sqlpath" placeholder="\\\\DB01\\PBSGuiSqlStaging$"></label>
      <label>Engine-readable local folder<input id="sqln-readpath" placeholder="C:\\PBSGuiSqlStaging"></label>
      <label>Windows accounts allowed to write staging files (one per line)<textarea id="sqln-writers" placeholder="DOMAIN\\SqlServiceAccount"></textarea></label>
      <p>Use the Windows account running the SQL Database Engine service, not the SQL backup login. For remote UNC access, virtual service accounts use DOMAIN\\HOSTNAME$. Managed service accounts can be selected in Relay agents.</p>
      <p>Remote virtual service accounts use the SQL host computer account on the share. Use the actual domain SQL service account when one is configured.</p>
      <div id="sqlw-staging-scope">
        <div id="sqln-database-scope">
          <label>Backup databases (one per line)<textarea id="sqln-databases"></textarea></label>
          <label><input id="sqln-log" type="checkbox"> Include transaction-log backups</label>
        </div>
      </div>
      <label><input id="sqln-follow" type="checkbox" checked> Follow the current Always On primary / eligible backup replica</label>
      </section>
      <section id="sqlw-replicas" class="hidden" aria-label="Replicas and readiness">
      <div id="sqln-replicas"></div>
      <button id="sqln-add-replica" type="button">Add replica endpoint</button>
      <button id="sqln-readiness" type="button">Check saved backup readiness</button>
      <button id="sqln-pending" type="button">Show pending uploads</button>
      <div id="sqln-readiness-result"></div>
      </section>
    </div>
    <section id="sqlw-credential-setup" class="hidden" aria-labelledby="sqlw-credential-title">
      <h3 id="sqlw-credential-title">Credential Setup</h3>
      <p id="sqlw-excessive-credentials" class="hidden">The tested account has server-wide SQL privileges. Set up a backup login with grants for the selected databases.</p>
      <p>Restricted accounts use SQL Staging. VDI streaming requires an existing sysadmin account. You can continue to Backup Options with your current account.</p>
      <div>
        <label><input id="sqln-repair" type="checkbox"> Repair metadata helpers for existing backup accounts (preserve logins and passwords)</label>
        <div id="sqln-account-creation">
          <p>Create a new database-scoped backup account. Existing accounts are never overwritten or adopted. Provisioning credentials are temporary.</p>
          <label>Runtime account type<select id="sqln-runtime"><option value="sql_login">Generate a SQL login and password (mixed mode)</option><option value="windows_account">Map an existing dedicated Windows account</option></select></label>
          <label id="sqln-login-label">New backup login<input id="sqln-login" value="pbsBackupUser"></label>
          <div id="sqln-runtime-label" class="hidden"><label>Existing Windows account<input id="sqln-windows" placeholder="DOMAIN\\pbsBackupUser"></label><label>Runtime password<input id="sqln-runtime-pass" type="password" autocomplete="off"></label></div>
          <label class="check"><input id="sqln-view-server-state" type="checkbox"> Grant VIEW SERVER STATE to the new login</label>
          <p class="muted">Optional. Allows the login to read server-wide status and diagnostic information.</p>
        </div>
        <label id="sqln-connection-credentials-label" class="check hidden"><input id="sqln-use-connection-credentials" type="checkbox"> Use the credentials entered in Connection</label>
        <div id="sqln-other-provisioner">
        <label>Provision as<select id="sqln-admin-kind"><option value="sql_login">Temporary SQL administrator</option><option value="windows_account">Temporary Windows administrator</option></select></label>
        <div id="sqln-admin-label"><label>Temporary administrator username<input id="sqln-admin-user" autocomplete="off"></label><label>Temporary administrator password<input id="sqln-admin-pass" type="password" autocomplete="off"></label></div>
        </div>
        <div id="sqlw-credential-scope"></div>
        <button id="sqln-load" type="button">Read identity and databases</button>
        <div id="sqln-dbchoices"></div>
        <button id="sqln-preview" type="button">Preview credential creation and grants</button>
        <p>Discovered replicas prompt you to add the endpoint and trust its displayed certificate. Accepting reruns the preview automatically.</p>
        <button id="sqln-clear" type="button">Clear temporary credentials</button>
      </div>
      <div id="sqln-credential-result"></div>
    </section>
    <section id="sqlw-instructions" class="hidden" aria-label="Review credential setup">
      <h3>Review credential setup</h3>
      <p>Preview the final configuration and confirm before applying SQL changes.</p>
      <button id="sqln-final-preview" type="button">Preview final credential setup</button>
      <div id="sqln-review-result"></div>
      <div id="sqln-guide" aria-label="SQL setup instructions"></div>
      <label><input id="sqln-confirm" type="checkbox"> I reviewed the SQL grants, replica endpoints and staging permissions. Apply these changes.</label>
      <button id="sqln-apply" type="button" disabled>Create required credentials</button>
    </section>
    <div id="sqln-result">
      <p id="sqln-status" role="status" aria-live="polite"></p>
      <p id="sqln-message" role="status" aria-live="polite"></p>
      <button id="sqln-json-toggle" class="hidden" type="button" aria-expanded="false" aria-controls="sqln-output">See JSON</button>
      <pre id="sqln-output" class="hidden" style="white-space:pre-wrap"></pre>
    </div>`;
  $("sqlc-form").insertBefore(section, $("sqlc-checks"));
  if (native) {
    const opt = new Option("Current Windows user (invoking desktop user)", "integrated");
    $("sqln-admin-kind").prepend(opt); $("sqln-admin-kind").value = "integrated";
  }
  const lines = id => $(id).value.split(/\r?\n/).map(s => s.trim()).filter(Boolean);
  function guide() {
    window.SqlSetupGuide.render($("sqln-guide"), {view:lastView,staging:fields().staging || {},replicas,server:$("sqlc-server").value.trim(),port:Number($("sqlc-port").value)||null,login:$("sqln-login").value.trim(),windowsAccount:$("sqln-windows").value.trim(),windowsMode:$("sqln-runtime").value==="windows_account",repair:$("sqln-repair").checked,viewServerState:$("sqln-view-server-state").checked,savedId,stale});
  }
  const output = value => {
    const detailed = value && typeof value === "object";
    $("sqln-output").textContent = detailed ? JSON.stringify(value, null, 2) : value;
    $("sqln-message").textContent = detailed ? "" : value;
    $("sqln-json-toggle").classList.toggle("hidden", !detailed);
    $("sqln-output").classList.toggle("hidden", !detailed || $("sqln-json-toggle").ariaExpanded !== "true");
    if(detailed && "can_apply" in value) { lastView=value;stale=false; }
    guide();
  };
  $("sqln-json-toggle").onclick=()=>{const show=$("sqln-json-toggle").ariaExpanded!=="true";$("sqln-json-toggle").ariaExpanded=String(show);$("sqln-json-toggle").textContent=show?"Hide JSON":"See JSON";$("sqln-output").classList.toggle("hidden",!show);};
  function invalidate() { revision++; preview = null; stale=true; $("sqln-confirm").checked = false; $("sqln-confirm").disabled = true; $("sqln-apply").disabled = true; $("sqln-status").textContent = "Preview credential creation and grants before confirming this account."; guide(); }
  function previewStatus(view, discover, final) {
    const reasons = [];
    const repair = $("sqln-repair").checked;
    if (discover) reasons.push("Choose the backup databases, then click Preview credential creation and grants.");
    else if (!view.databases?.length) reasons.push("Select at least one backup database, then preview again.");
    for (const target of view.targets || []) {
      const server = target.server;
      if (!repair && target.login_exists) reasons.push(`${server}: login ${view.login_name || "with this name"} already exists. Choose a new, unused backup login name; existing accounts are never overwritten.`);
      if (!target.can_provision) reasons.push(`${server}: the temporary provisioning identity lacks CONTROL SERVER. Use a temporary administrator with the required provisioning permissions.`);
      if (!repair && !target.mixed_mode && $("sqln-runtime").value === "sql_login") reasons.push(`${server}: SQL logins are unavailable in Windows-only mode. Select an existing dedicated Windows account.`);
      for (const db of target.databases || []) {
        if (repair) continue;
        if (db.is_secondary === true) continue;
        if (db.writable === false) reasons.push(`${server}: ${db.database} is unavailable or read-only. Database grants require its writable primary.`);
        else if (!db.can_grant) reasons.push(`${server}: the temporary provisioning identity lacks CONTROL on ${db.database}. Use an administrator with permission on that database.`);
      }
    }
    if (!repair && view.databases_without_writable_primary?.length) reasons.push(`No approved writable primary was found for ${view.databases_without_writable_primary.join(", ")}. Add and review the current primary endpoint, then preview again.`);
    if (view.unreviewed_replicas?.length) reasons.push(`Discovered replicas (${view.unreviewed_replicas.map(r => r.server).join(", ")}) still need approval. Preview again to add and trust them when prompted.`);
    if (!discover && !final && (view.credentials_ready === true || view.can_apply === true)) return "Credential checks passed. Continue to Backup Options, then preview and confirm in Review & save.";
    if (view.can_apply === true && !discover) return repair ? "Preview passed. Confirm the reviewed metadata repair; existing backup accounts and passwords will be preserved." : "Preview passed. Tick the review confirmation to enable Create required credentials.";
    return `Creation is blocked. ${reasons.join(" ") || "The preview did not approve creation. Review the preview details below and preview again after resolving the reported requirements."}`;
  }
  function enteredConnectionCredentials() {
    const kind = $("sqlc-auth").value, username = $("sqlc-user").value.trim(), password = $("sqlc-pass").value;
    if ((kind === "sql_login" || kind === "windows_account") && username && password) return {auth:{kind,username},password};
    return null;
  }
  function updateProvisioner(reset = false) {
    const available = !!enteredConnectionCredentials();
    const useConnection = $("sqln-use-connection-credentials");
    if (reset || available !== connectionCredentialsAvailable) useConnection.checked = available;
    connectionCredentialsAvailable = available;
    $("sqln-connection-credentials-label").classList.toggle("hidden", !available);
    $("sqln-other-provisioner").classList.toggle("hidden", useConnection.checked);
  }
  function temporary() {
    if (!native && location.protocol !== "https:") throw new Error("Enable TLS in Settings before sending SQL provisioning credentials from the browser.");
    if ($("sqln-use-connection-credentials").checked) {
      const provisioner = enteredConnectionCredentials();
      if (!provisioner) throw new Error("Enter credentials in Connection or choose a different provisioning administrator.");
      return provisioner;
    }
    const kind = $("sqln-admin-kind").value;
    if (kind === "integrated") return {auth:{kind},password:null};
    const username = $("sqln-admin-user").value.trim(), password = $("sqln-admin-pass").value;
    if (!username || !password) throw new Error("Enter temporary provisioning credentials. They will not be saved.");
    return {auth:{kind,username},password};
  }
  function needsStaging(){return $("sqln-enabled").checked||$("sqln-fallback").checked;}
  function fields() {
    const staging = needsStaging() ? {
      sql_path:$("sqln-sqlpath").value.trim(), read_path:$("sqln-readpath").value.trim(),
      databases:lines("sqln-databases"), log_backups:$("sqln-log").checked,
      follow_primary:$("sqln-follow").checked, writer_identities:lines("sqln-writers"),
    } : null;
    return {recovery_policy:{retry_full_after_failure:$("sqln-retry-full").checked,cleanup_after_full:$("sqln-cleanup-full").checked,cleanup_retained:$("sqln-cleanup-retained").checked,cleanup_failed:$("sqln-cleanup-failed").checked,cleanup_cancelled:$("sqln-cleanup-cancelled").checked},backup_method:$("sqln-vdi").checked?"vdi":"staging",fallback_to_staging:$("sqln-vdi").checked&&$("sqln-fallback").checked,staging,replicas:replicas.map(({server,port,trust_server_certificate,relay_agent}) => ({server,port,trust_server_certificate,relay_agent:relay_agent||null}))};
  }
  function plan(discover, final) {
    const connection = gatherSqlConnForm(true).connection;
    const repair = $("sqln-repair").checked;
    if (final && !repair && (!connection.staging?.sql_path || !connection.staging?.read_path)) {
      throw new Error("Select SQL Staging in Backup Options and enter both staging paths before applying credentials.");
    }
    const windows = !repair && $("sqln-runtime").value === "windows_account";
    return {connection,repair_metadata:repair,login_name:$("sqln-login").value.trim() || "pbsBackupUser",databases:discover?[]:lines("sqln-databases"),
      log_backups:$("sqln-log").checked,windows_account:windows?$("sqln-windows").value.trim():null,
      windows_password:windows?$("sqln-runtime-pass").value:null,windows_integrated:false,
      ...(!repair && $("sqln-view-server-state").checked ? {view_server_state:true} : {})};
  }
  function renderReplicas() {
    const list = $("sqln-replicas"); list.replaceChildren();
    replicas.forEach((replica,index) => {
      const panel = document.createElement("fieldset");
      const legend = document.createElement("legend"); legend.textContent = `Replica ${index+1}`; panel.append(legend);
      for (const [name,key,type] of [["Server","server","text"],["Port","port","number"],["Relay agent (optional; blank for UNC)","relay_agent","text"]]) {
        const label=document.createElement("label"),input=document.createElement("input");label.textContent=name;input.type=type;input.value=replica[key]??"";
        if(type==="number"){input.min="1";input.max="65535";}
        input.oninput=()=>{replica[key]=type==="number"?(input.value?Number(input.value):null):input.value.trim();replica.trust_server_certificate=null;invalidate();};label.append(input);panel.append(label);
      }
      const cert=document.createElement("pre");cert.style.whiteSpace="pre-wrap";cert.textContent=replica.trust_server_certificate?`Accepted SHA-256: ${replica.trust_server_certificate.sha256}`:"Using normal certificate validation. Preview to accept a self-signed/invalid certificate.";
      const button=document.createElement("button");button.type="button";button.textContent="Preview certificate";
      button.onclick=async()=>{const server=replica.server,port=replica.port;try{
        const value=await invoke("preview_sql_certificate",{server,port});
        if(server!==replica.server||port!==replica.port)return;
        cert.textContent=JSON.stringify(value,null,2);
        const accept=document.createElement("button");accept.type="button";accept.textContent="Accept this exact certificate";
        accept.onclick=()=>{if(server!==replica.server||port!==replica.port)return;replica.trust_server_certificate={sha256:value.sha256};invalidate();renderReplicas();};panel.append(accept);
      }catch(e){cert.textContent=String(e);}};
      const remove=document.createElement("button");remove.type="button";remove.textContent="Remove endpoint";remove.onclick=()=>{replicas.splice(index,1);invalidate();renderReplicas();};panel.append(button,remove,cert);list.append(panel);
    });
  }
  async function work(task) { try {await task();} catch(e) {output(String(e));} }
  async function review(discover, final, prompted = new Set()) {
    invalidate(); const generation=revision;
    $("sqln-status").textContent="Checking provisioning requirements…";
    output("Reading SQL identity and effective provisioning permissions…");
    let view,reviewedPlan;
    try { reviewedPlan=plan(discover, final); view=await invoke("sql_provision_preview",{plan:reviewedPlan,provision:temporary()}); }
    catch(e) { if(generation!==revision)return; $("sqln-status").textContent="Preview failed. Resolve the error below, then preview again."; throw e; }
    if(generation!==revision)return;
    for(const found of view.unreviewed_replicas||[]) {
      const server=found.server,port=found.port??1433,key=`${server.toLowerCase()}:${port}`;
      if(prompted.has(key)||replicas.some(r=>r.server.toLowerCase()===server.toLowerCase()))continue;
      prompted.add(key);
      if(window.pbsgui.ignoreCertificateErrors) {
        if(window.confirm(`Discovered SQL replica ${server}:${port}. Add this endpoint to the connection? Global certificate verification is disabled.`)) {
          replicas.push({...found,port,trust_server_certificate:null});invalidate();renderReplicas();return review(discover,final,prompted);
        }
        continue;
      }
      let certificate;
      $("sqln-status").textContent=`Reading the certificate for discovered replica ${server}:${port}…`;
      try { certificate=await invoke("preview_sql_certificate",{server,port}); }
      catch(e) { if(generation!==revision)return; $("sqln-status").textContent=`Could not read the certificate for ${server}:${port}. Check its port and connectivity, or add the endpoint manually, then preview again.`; throw e; }
      if(generation!==revision)return;
      if(!/^[a-f0-9]{64}$/i.test(certificate.sha256))throw new Error(`No valid certificate fingerprint was returned for ${server}:${port}.`);
      if(window.confirm(`Discovered SQL replica ${server}:${port}.\n\nSubject: ${certificate.subject}\nIssuer: ${certificate.issuer}\nValid from: ${certificate.not_before}\nValid until: ${certificate.not_after}\nSHA-256: ${certificate.sha256}\n\nAdd this replica to this connection and trust this exact certificate?`)) {
        replicas.push({...found,port,trust_server_certificate:{sha256:certificate.sha256}});
        invalidate();renderReplicas();
        return review(discover,final,prompted);
      }
    }
    renderReplicas();
    if(discover){
      const selected=new Set(lines("sqln-databases")); const area=$("sqln-dbchoices");area.replaceChildren();
      for(const db of view.available_databases||[]){const label=document.createElement("label"),input=document.createElement("input");input.type="checkbox";input.checked=selected.has(db);input.onchange=()=>{const values=new Set(lines("sqln-databases"));input.checked?values.add(db):values.delete(db);$("sqln-databases").value=[...values].join("\n");invalidate();};label.append(input,document.createTextNode(db));area.append(label);}
    }
    output(view); preview=view.can_apply===true&&final?{token:view.preview_token,plan:reviewedPlan,revision}:null;
    $("sqln-confirm").disabled=!preview;
    $("sqln-status").textContent=previewStatus(view,discover,final);
  }
  section.addEventListener("input", event=>{if(event.target.id!=="sqln-confirm")invalidate();});
  for(const id of ["sqlc-name","sqlc-backup-timeout","sqlc-fci"])$(id).addEventListener("input",invalidate);
  for(const id of ["sqlc-server","sqlc-port","sqlc-auth","sqlc-user","sqlc-pass","sqlc-trust"])$(id).addEventListener("input",()=>{clear();updateProvisioner();});
  const methodChanged=()=>{if($("sqln-enabled").checked)$("sqln-fallback").checked=false;$("sqln-fallback-panel").classList.toggle("hidden",!$("sqln-vdi").checked);$("sqln-fields").classList.toggle("hidden",!needsStaging());invalidate();window.SqlConnectionWizard?.optionsChanged();};
  $("sqln-enabled").onchange=methodChanged;$("sqln-vdi").onchange=methodChanged;$("sqln-fallback").onchange=methodChanged;
  function updateRuntimeFields() {
    const repair = $("sqln-repair").checked;
    const windows = $("sqln-runtime").value === "windows_account";
    $("sqln-account-creation").classList.toggle("hidden", repair);
    $("sqln-login-label").classList.toggle("hidden", windows);
    $("sqln-runtime-label").classList.toggle("hidden", !windows);
    $("sqln-view-server-state").disabled = repair;
  }
  $("sqln-runtime").onchange=updateRuntimeFields;
  $("sqln-admin-kind").onchange=()=>$("sqln-admin-label").classList.toggle("hidden",$("sqln-admin-kind").value==="integrated");
  $("sqln-admin-kind").onchange();
  $("sqln-use-connection-credentials").onchange=()=>updateProvisioner();
  $("sqln-add-replica").onclick=()=>{replicas.push({server:"",port:1433,trust_server_certificate:null});invalidate();renderReplicas();};
  $("sqln-load").onclick=()=>work(()=>review(true,false));
  $("sqln-preview").onclick=()=>work(()=>review(false,false));
  $("sqln-final-preview").onclick=()=>work(()=>review(false,true));
  $("sqln-repair").onchange=()=>{
    const repair = $("sqln-repair").checked;
    updateRuntimeFields();
    invalidate();
    $("sqln-apply").textContent = repair ? "Repair metadata helpers" : "Create required credentials";
  };
  $("sqln-confirm").onchange=()=>{
    $("sqln-apply").disabled=!$("sqln-confirm").checked||!preview;
    if(preview)$("sqln-status").textContent=$("sqln-repair").checked?"Ready to repair the reviewed metadata helpers. Existing backup accounts and passwords will be preserved.":$("sqln-confirm").checked?"Ready to create the reviewed account. Click Create required credentials.":"Preview passed. Tick the review confirmation above to enable Create required credentials.";
  };
  function clear(){invalidate();for(const id of ["sqln-admin-pass","sqln-runtime-pass"])$(id).value="";}
  $("sqln-clear").onclick=()=>{
    clear();
    $("sqln-use-connection-credentials").checked = false;
    updateProvisioner();
    output("Temporary credentials cleared.");
  };
  $("sqln-apply").onclick=()=>work(async()=>{
    if(!preview||preview.revision!==revision||!$("sqln-confirm").checked)throw new Error("Preview again and confirm the changes.");
    $("sqln-apply").disabled=true;
    const generation = revision;
    try{
      const result=await invoke("sql_provision_apply",{plan:preview.plan,provision:temporary(),previewToken:preview.token,confirmed:true});
      if(generation!==revision){if(result.connection)await loadSqlConnections();return;}
      if(result.connection){
        openSqlConnForm(result.connection);
        window.SqlConnectionWizard?.provisioned(result.message);
        await loadSqlConnections();
      }
      output(typeof result==="string"?result:result.message);
    }catch(error){if(generation===revision)throw error;}
    finally{if(generation===revision)clear();}
  });
  $("sqln-readiness").onclick=()=>work(async()=>{if(!savedId)throw new Error("Save this connection first.");output(await invoke("check_sql_backup",{connectionId:savedId,databases:lines("sqln-databases")}));});
  $("sqln-pending").onclick=()=>work(async()=>output(await invoke("list_sql_pending")));
  window.SqlNative={fields,clear,open(connection){clear();updateProvisioner(true);savedId=connection?.id||null;const stage=connection?.staging;
    $("sqln-repair").checked=false;$("sqln-view-server-state").checked=false;updateRuntimeFields();$("sqln-apply").textContent="Create required credentials";
    const policy=connection?.recovery_policy||{};for(const[id,key]of[["retry-full","retry_full_after_failure"],["cleanup-full","cleanup_after_full"],["cleanup-retained","cleanup_retained"],["cleanup-failed","cleanup_failed"],["cleanup-cancelled","cleanup_cancelled"]])$("sqln-"+id).checked=policy[key]??(id.startsWith("cleanup-")&&id!=="cleanup-full");
    const useStaging=!!connection&&connection.backup_method!=="vdi";$("sqln-enabled").checked=useStaging;$("sqln-vdi").checked=!useStaging;$("sqln-fallback").checked=!!connection?.fallback_to_staging;$("sqln-fallback-panel").classList.toggle("hidden",useStaging);$("sqln-fields").classList.toggle("hidden",!needsStaging());
    for(const [id,key] of [["sqln-sqlpath","sql_path"],["sqln-readpath","read_path"]])$(id).value=stage?.[key]||"";
    $("sqln-writers").value=(stage?.writer_identities||[]).join("\n");$("sqln-databases").value=(stage?.databases||[]).join("\n");
    $("sqln-log").checked=!!stage?.log_backups;$("sqln-follow").checked=stage?.follow_primary??true;
    replicas=structuredClone(connection?.replicas||[]);lastView={};stale=false;$("sqln-json-toggle").ariaExpanded="false";$("sqln-json-toggle").textContent="See JSON";$("sqln-output").classList.add("hidden");renderReplicas();output("");$("sqln-dbchoices").replaceChildren();
    if(!stage&&connection?.relay_agent&&needsStaging()){const opened=revision;
      invoke("get_backup_service_config",{name:connection.relay_agent}).then(setup=>{
        if(revision!==opened||$("sqln-sqlpath").value||$("sqln-readpath").value)return;
        if(!window.SqlConnectionWizard)$("sqln-fields").classList.remove("hidden");
        $("sqln-sqlpath").value=setup.staging_root;$("sqln-readpath").value=setup.staging_root;
        $("sqln-writers").value=(setup.writer_identities||[]).join("\n");
        output("Using the approved SQL-host service staging folder. Select databases below. Existing agent-free/UNC settings are never overwritten.");window.SqlConnectionWizard?.refresh();
      }).catch(()=>{});
    }
  }};
})();
