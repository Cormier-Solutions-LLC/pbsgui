// Native backup staging and scoped credential setup, shared by web and desktop.
(() => {
  "use strict";
  const $ = id => document.getElementById(id);
  const invoke = (...args) => window.pbsgui.invoke(...args);
  const native = !!window.__TAURI__?.core;
  let replicas = [], preview = null, revision = 0, savedId = null;
  let connectionCredentialsAvailable = false;
  let prepared = null, verification = null, verificationRevision = -1, verificationBusy = false, applying = false;
  let linkedRelay = null, provisioningChanged = false;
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
          <p>Create or update a dedicated database-scoped backup login. This verifies an existing login and adds the selected grants while preserving its password. Executing setup changes SQL Server immediately. Save on the final page to use the backup login in PBSGui.</p>
          <label>Runtime account type<select id="sqln-runtime"><option value="sql_login">SQL Server backup login (mixed mode)</option><option value="windows_account">Map an existing dedicated Windows account</option></select></label>
          <label id="sqln-login-label">Backup login<input id="sqln-login" value="pbsBackupUser"></label>
          <label id="sqln-existing-password">Backup login password (leave blank to generate for a new login)<input id="sqln-sql-pass" type="password" autocomplete="new-password"></label>
          <div id="sqln-runtime-label" class="hidden"><label>Existing Windows account<input id="sqln-windows" placeholder="DOMAIN\\pbsBackupUser"></label><label>Runtime password<input id="sqln-runtime-pass" type="password" autocomplete="off"></label></div>
          <label class="check"><input id="sqln-view-server-state" type="checkbox"> Grant VIEW SERVER STATE to the backup login</label>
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
        <button id="sqln-preview" type="button">Review login and grants</button>
        <label><input id="sqln-confirm" type="checkbox"> I confirm the setup identity, backup login, and SQL grants shown below.</label>
        <button id="sqln-apply" type="button" disabled>Execute credential setup</button>
        <p>Discovered replicas prompt you to add the endpoint and trust its displayed certificate. Accepting reruns the preview automatically.</p>
        <button id="sqln-clear" type="button">Clear temporary credentials</button>
      </div>
      <div id="sqln-credential-result"></div>
    </section>
    <section id="sqlw-instructions" class="hidden" aria-label="Review credential setup">
      <h3>Backup verification</h3>
      <button id="sqln-final-preview" type="button">Verify backup setup</button>
      <div id="sqln-review-result"></div>
      <div id="sqln-guide" aria-label="SQL setup instructions"></div>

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
    window.SqlSetupGuide.render($("sqln-guide"), {
      view: verification, staging: fields().staging || {},
      ready: !!prepared, relay: linkedRelay, remote: repairRelay,
      verifying: verificationBusy,
    });
  }
  function invalidateVerification() {
    revision++;
    verification = null;
    verificationRevision = -1;
    verificationBusy = false;
  }
  const output = value => {
    const detailed = value && typeof value === "object";
    $("sqln-output").textContent = detailed ? JSON.stringify(value, null, 2) : value;
    $("sqln-message").textContent = detailed ? "" : value;
    $("sqln-json-toggle").classList.toggle("hidden", !detailed);
    $("sqln-output").classList.toggle("hidden", !detailed || $("sqln-json-toggle").ariaExpanded !== "true");
    guide();
  };
  $("sqln-json-toggle").onclick=()=>{const show=$("sqln-json-toggle").ariaExpanded!=="true";$("sqln-json-toggle").ariaExpanded=String(show);$("sqln-json-toggle").textContent=show?"Hide JSON":"See JSON";$("sqln-output").classList.toggle("hidden",!show);};
  function invalidate(clearPrepared = true) {
    invalidateVerification();
    if (clearPrepared && prepared) {
      prepared = null;
      provisioningChanged = true;
    }
    preview = null;
    $("sqln-confirm").checked = false;
    $("sqln-confirm").disabled = true;
    $("sqln-apply").disabled = true;
    $("sqln-status").textContent = "Read the setup identity and databases, then review the backup login and grants.";
    guide();
  }
  function previewStatus(view, discover) {
    const targets = (view.targets || []).map(target => `${target.server}:${target.port || 1433}${target.identity ? " as " + target.identity : ""}`);
    const identity = targets.length ? `Setup credentials confirmed on ${targets.join(", ")}.` : "Setup credentials confirmed.";
    const reasons = [];
    for (const target of view.targets || []) {
      if (!target.can_provision) reasons.push(`${target.server}: the setup identity needs CONTROL SERVER.`);
      if (!$("sqln-repair").checked && target.login_exists && !target.can_reuse_login) {
        reasons.push(`${target.server}: login ${view.login_name} already exists. Use its password and a dedicated, enabled account of the selected type.`);
      }
      if (!$("sqln-repair").checked && !target.mixed_mode && $("sqln-runtime").value === "sql_login") reasons.push(`${target.server}: SQL logins are unavailable in Windows-only mode.`);
      for (const db of target.databases || []) {
        if (!$("sqln-repair").checked && db.present !== false && !db.is_secondary && !(db.writable && db.can_grant)) reasons.push(`${target.server}: check that ${db.database} is writable and the setup identity has CONTROL on it.`);
      }
    }
    if (view.conflicting_sids) reasons.push("The backup login has different identities on its replicas. Review the login mapping on those servers.");
    if (view.databases_without_writable_primary?.length) reasons.push(`Review the writable primary for ${view.databases_without_writable_primary.join(", ")}.`);
    if (view.unreviewed_replicas?.length) reasons.push(`Review these replica endpoints on this connection before executing: ${view.unreviewed_replicas.map(r => r.server).join(", ")}.`);
    if (discover) return `${identity} ${reasons.join(" ")} Select databases and then review the login and grants.`;
    if (view.can_apply === true) {
      const repair = $("sqln-repair").checked;
      const actions = (view.targets || []).map(target => `${target.server}: ${target.login_exists ? "verify and update grants" : "create login and grant access"}`);
      const summary = repair ? "Confirm metadata helper repair" :
        `Confirm setup of ${view.login_name} for ${view.databases?.join(", ") || "the selected databases"}. ${actions.join(". ")}`;
      return `${identity} ${summary.trim().replace(/\.$/, "")}. Then click Execute credential setup.`;
    }
    return `${identity} ${reasons.join(" ") || "Select at least one writable database and review the login and grants again."}`;
  }
  function enteredConnectionCredentials() {
    const kind = $("sqlc-auth").value, username = $("sqlc-user").value.trim(), password = $("sqlc-pass").value;
    if ((kind === "sql_login" || kind === "windows_account") && username && password) return {auth:{kind,username},password};
    return null;
  }
  function updateProvisioner(reset = false) {
    const available = !!enteredConnectionCredentials();
    const useConnection = $("sqln-use-connection-credentials");
    if ((reset || available !== connectionCredentialsAvailable) && available) $("sqln-admin-pass").value = "";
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
  function plan(discover) {
    const connection = gatherSqlConnForm(true).connection;
    const repair = $("sqln-repair").checked;
    const windows = !repair && $("sqln-runtime").value === "windows_account";
    if (!discover && windows && (!$("sqln-windows").value.trim() || !$("sqln-runtime-pass").value)) throw new Error("Enter the dedicated Windows backup account and its password.");
    return {connection, wizard_setup:true, repair_metadata:repair, login_name:$("sqln-login").value.trim() || "pbsBackupUser",
      databases:discover ? [] : lines("sqln-databases"), log_backups:$("sqln-log").checked,
      windows_account:windows ? $("sqln-windows").value.trim() : null, windows_password:windows ? $("sqln-runtime-pass").value : null,
      sql_password:!windows && !repair ? $("sqln-sql-pass").value || null : null,
      windows_integrated:false, ...(!repair && $("sqln-view-server-state").checked ? {view_server_state:true} : {})};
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
        const route = replica.relay_agent && !$("sqlc-relay-direct").checked
          ? {relayRoute:{relay_agent:replica.relay_agent,fallback_direct:$("sqlc-relay-fallback").checked}} : {};
        const value=await invoke("preview_sql_certificate",{server,port,...route});
        if(server!==replica.server||port!==replica.port)return;
        cert.textContent=JSON.stringify(value,null,2);
        const accept=document.createElement("button");accept.type="button";accept.textContent="Accept this exact certificate";
        accept.onclick=()=>{if(server!==replica.server||port!==replica.port)return;replica.trust_server_certificate={sha256:value.sha256};invalidate();renderReplicas();};panel.append(accept);
      }catch(e){cert.textContent=String(e);}};
      const remove=document.createElement("button");remove.type="button";remove.textContent="Remove endpoint";remove.onclick=()=>{replicas.splice(index,1);invalidate();renderReplicas();};panel.append(button,remove,cert);list.append(panel);
    });
  }
  async function work(task) { try {await task();} catch(e) {output(String(e));} }
  async function review(discover, prompted = new Set()) {
    invalidate(false); const generation=revision;
    $("sqln-status").textContent="Checking provisioning requirements…";
    output("Reading SQL identity and effective provisioning permissions…");
    let view,reviewedPlan;
    try { reviewedPlan=plan(discover); view=await invoke("sql_provision_preview",{plan:reviewedPlan,provision:temporary()}); }
    catch(e) { if(generation!==revision)return; $("sqln-status").textContent="Preview failed. Resolve the error below, then preview again."; throw e; }
    if(generation!==revision)return;
    for(const found of view.unreviewed_replicas||[]) {
      const server=found.server,port=found.port??1433,key=`${server.toLowerCase()}:${port}`;
      if(prompted.has(key)||replicas.some(r=>r.server.toLowerCase()===server.toLowerCase()))continue;
      prompted.add(key);
      if(window.pbsgui.ignoreCertificateErrors) {
        if(window.confirm(`Discovered SQL replica ${server}:${port}. Add this endpoint to the connection? Global certificate verification is disabled.`)) {
          replicas.push({...found,port,trust_server_certificate:null});invalidate();renderReplicas();return review(discover,prompted);
        }
        continue;
      }
      let certificate;
      $("sqln-status").textContent=`Reading the certificate for discovered replica ${server}:${port}…`;
      const route = found.relay_agent && !$("sqlc-relay-direct").checked
        ? {relayRoute:{relay_agent:found.relay_agent,fallback_direct:$("sqlc-relay-fallback").checked}} : {};
      try { certificate=await invoke("preview_sql_certificate",{server,port,...route}); }
      catch(e) { if(generation!==revision)return; $("sqln-status").textContent=`Could not read the certificate for ${server}:${port}. Check its port and connectivity, or add the endpoint manually, then preview again.`; throw e; }
      if(generation!==revision)return;
      if(!/^[a-f0-9]{64}$/i.test(certificate.sha256))throw new Error(`No valid certificate fingerprint was returned for ${server}:${port}.`);
      if(window.confirm(`Discovered SQL replica ${server}:${port}.\n\nSubject: ${certificate.subject}\nIssuer: ${certificate.issuer}\nValid from: ${certificate.not_before}\nValid until: ${certificate.not_after}\nSHA-256: ${certificate.sha256}\n\nAdd this replica to this connection and trust this exact certificate?`)) {
        replicas.push({...found,port,trust_server_certificate:{sha256:certificate.sha256}});
        invalidate();renderReplicas();
        return review(discover,prompted);
      }
    }
    renderReplicas();
    if(discover){
      const selected=new Set(lines("sqln-databases")); const area=$("sqln-dbchoices");area.replaceChildren();
      for(const db of view.available_databases||[]){const label=document.createElement("label"),input=document.createElement("input");input.type="checkbox";input.checked=selected.has(db);input.onchange=()=>{const values=new Set(lines("sqln-databases"));input.checked?values.add(db):values.delete(db);$("sqln-databases").value=[...values].join("\n");invalidate();};label.append(input,document.createTextNode(db));area.append(label);}
    }
    output(view); preview=view.can_apply===true&&!discover?{token:view.preview_token,plan:reviewedPlan,revision}:null;
    $("sqln-confirm").disabled=!preview;
    $("sqln-status").textContent=previewStatus(view,discover);
  }
  section.addEventListener("input", event => {
    const id = event.target.id;
    if (id === "sqln-confirm") return;
    if (["sqln-sqlpath", "sqln-readpath", "sqln-writers", "sqln-follow", "sqln-vdi", "sqln-enabled", "sqln-fallback"].includes(id) || id?.startsWith("sqln-cleanup") || id === "sqln-retry-full") {
      invalidateVerification();
      guide();
    } else invalidate();
  });
  for (const id of ["sqlc-server","sqlc-port","sqlc-auth","sqlc-user","sqlc-pass","sqlc-trust","sqlc-relay-direct","sqlc-relay-fallback"]) $(id).addEventListener("input",()=>{invalidate();updateProvisioner();});
  const methodChanged=()=>{if($("sqln-enabled").checked)$("sqln-fallback").checked=false;$("sqln-fallback-panel").classList.toggle("hidden",!$("sqln-vdi").checked);$("sqln-fields").classList.toggle("hidden",!needsStaging());invalidateVerification();loadRelayStaging();window.SqlConnectionWizard?.optionsChanged();};
  $("sqln-enabled").onchange=methodChanged;$("sqln-vdi").onchange=methodChanged;$("sqln-fallback").onchange=methodChanged;
  function updateRuntimeFields() {
    const repair = $("sqln-repair").checked;
    const windows = $("sqln-runtime").value === "windows_account";
    $("sqln-account-creation").classList.toggle("hidden", repair);
    $("sqln-login-label").classList.toggle("hidden", windows);
    $("sqln-existing-password").classList.toggle("hidden", windows);
    $("sqln-runtime-label").classList.toggle("hidden", !windows);
    $("sqln-view-server-state").disabled = repair;
  }
  $("sqln-runtime").onchange=updateRuntimeFields;
  $("sqln-admin-kind").onchange=()=>$("sqln-admin-label").classList.toggle("hidden",$("sqln-admin-kind").value==="integrated");
  $("sqln-admin-kind").onchange();
  $("sqln-use-connection-credentials").onchange=()=>updateProvisioner();
  $("sqln-add-replica").onclick=()=>{replicas.push({server:"",port:1433,trust_server_certificate:null});invalidate();renderReplicas();};
  $("sqln-load").onclick=()=>work(()=>review(true));
  $("sqln-preview").onclick=()=>work(()=>review(false));
  $("sqln-final-preview").onclick=()=>work(()=>verify(true));
  $("sqln-repair").onchange=()=>{updateRuntimeFields();invalidate();};
  $("sqln-confirm").onchange=()=>{
    $("sqln-apply").disabled=applying||!$("sqln-confirm").checked||!preview;
  };
  function clear() {
    invalidate();
    for (const id of ["sqln-admin-pass","sqln-runtime-pass","sqln-sql-pass"]) $(id).value="";
  }
  $("sqln-clear").onclick=()=>{
    clear();
    $("sqlc-pass").value = "";
    $("sqln-use-connection-credentials").checked = false;
    updateProvisioner();
    output(provisioningChanged
      ? "Setup credentials cleared. Execute credential setup again before saving this change."
      : "Setup credentials cleared.");
  };
  $("sqln-apply").onclick=()=>work(async()=>{
    if (applying || !preview || preview.revision!==revision || !$("sqln-confirm").checked) throw new Error("Review and confirm the SQL changes first.");
    applying = true;
    $("sqln-apply").disabled = true;
    const generation = revision;
    const reviewed = preview;
    window.SqlConnectionWizard?.setupRunning(true);
    try {
      const plan = {...reviewed.plan};
      if (!plan.repair_metadata && !plan.windows_account && !plan.sql_password) {
        const bytes = crypto.getRandomValues(new Uint8Array(24));
        plan.sql_password = "Pg!" + Array.from(bytes, byte => byte.toString(16).padStart(2, "0")).join("");
        // Retain a generated password if setup completed on only some replicas.
        $("sqln-sql-pass").value = plan.sql_password;
      }
      const result = await invoke("sql_provision_apply", {plan,provision:temporary(),previewToken:reviewed.token,confirmed:true});
      if (generation !== revision) return;
      if (result.connection) {
        const secret = plan.windows_account ? plan.windows_password : plan.sql_password;
        prepared = {auth:result.connection.auth, secret};
        provisioningChanged = false;
        if (prepared.auth.kind === "sql_login") $("sqln-sql-pass").value = prepared.secret;
        $("sqln-enabled").checked = true;
        $("sqln-vdi").checked = false;
        methodChanged();
        $("sqln-status").textContent = "The backup login passed its credential and grant checks. Continue to verify backup options and save.";
      }
      preview = null;
      $("sqln-confirm").checked = false;
      $("sqln-confirm").disabled = true;
      output(typeof result==="string" ? result : result.message);
    } catch (error) {
      if (generation === revision) {
        $("sqln-status").textContent = "Credential execution failed. Review the server and error below, then review the grants again.";
        preview = null;
        $("sqln-confirm").checked = false;
        $("sqln-confirm").disabled = true;
        throw error;
      }
    } finally {
      applying = false;
      window.SqlConnectionWizard?.setupRunning(false);
    }
  });

  function preparedForm(form) {
    if (!prepared) return form;
    return {connection:{...form.connection,auth:prepared.auth,credential_warning:false},secret:prepared.secret};
  }
  async function verify(force = false) {
    if (!prepared || verificationBusy || (!force && verificationRevision === revision)) return;
    const generation = revision;
    verification = null;
    verificationRevision = generation;
    verificationBusy = true;
    window.SqlConnectionWizard?.refresh();
    guide();
    try {
      const form = preparedForm(gatherSqlConnForm(true));
      verification = await invoke("verify_sql_setup", {
        ...form,databases:lines("sqln-databases"),logBackups:$("sqln-log").checked,
      }).then(result => generation === revision ? result : verification);
    } catch (error) {
      if (generation === revision) verification = {checks:[{section:"endpoints",status:"fail",host:$("sqlc-server").value,detail:String(error)}]};
    } finally {
      if (generation === revision) {
        verificationBusy = false;
        guide();
        window.SqlConnectionWizard?.refresh();
      }
    }
  }
  async function repairRelay(agent) {
    const stage = fields().staging;
    const config = await invoke("get_backup_service_config", {name:agent});
    const writers = stage?.writer_identities.length ? stage.writer_identities : config.writer_identities;
    if (!writers?.length) throw new Error("Select the SQL Database Engine service accounts allowed to write in Relay agents → Configure.");
    await invoke("configure_backup_service", {name:agent,writerIdentities:writers});
    // Verify through the relay again and keep the exact error in the current row.
    const form = preparedForm(gatherSqlConnForm(true));
    const result = await invoke("verify_sql_setup", {
      ...form,databases:lines("sqln-databases"),logBackups:$("sqln-log").checked,
    });
    const check = result.checks?.find(check => check.section === "staging" && check.relay_agent === agent);
    if (!check || check.status !== "ok") throw new Error(check?.detail || "Relay staging verification did not complete.");
    return "Remote staging repair passed verification. Click Verify backup setup to refresh the checklist.";
  }
  function loadRelayStaging() {
    if (!linkedRelay || !needsStaging() || $("sqlc-relay-direct").checked || $("sqlc-relay-fallback").checked) return;
    if ($("sqln-sqlpath").value || $("sqln-readpath").value) return;
    const generation = revision;
    invoke("get_backup_service_config",{name:linkedRelay}).then(setup=>{
      if (revision!==generation || $("sqln-sqlpath").value || $("sqln-readpath").value) return;
      $("sqln-sqlpath").value = setup.staging_root;
      $("sqln-readpath").value = setup.staging_root;
      $("sqln-writers").value = (setup.writer_identities||[]).join("\n");
      window.SqlConnectionWizard?.refresh();
    }).catch(()=>{});
  }
  $("sqln-readiness").onclick=()=>work(async()=>{if(!savedId)throw new Error("Save this connection first.");output(await invoke("check_sql_backup",{connectionId:savedId,databases:lines("sqln-databases")}));});
  $("sqln-pending").onclick=()=>work(async()=>output(await invoke("list_sql_pending")));
  window.SqlNative={fields,clear,verify,preparedForm,
    prepared: () => prepared?.auth,
    provisioningChanged: () => provisioningChanged,
    verified: () => !prepared || (verification?.checks?.length > 0 && !verification.checks.some(check => check.status === "fail")),
    open(connection){clear();provisioningChanged=false;updateProvisioner(true);savedId=connection?.id||null;linkedRelay=connection?.relay_agent||null;const stage=connection?.staging;
    $("sqln-repair").checked=false;$("sqln-view-server-state").checked=false;updateRuntimeFields();$("sqln-sql-pass").value="";
    const policy=connection?.recovery_policy||{};for(const[id,key]of[["retry-full","retry_full_after_failure"],["cleanup-full","cleanup_after_full"],["cleanup-retained","cleanup_retained"],["cleanup-failed","cleanup_failed"],["cleanup-cancelled","cleanup_cancelled"]])$("sqln-"+id).checked=policy[key]??(id.startsWith("cleanup-")&&id!=="cleanup-full");
    const useStaging=!!connection&&connection.backup_method!=="vdi";$("sqln-enabled").checked=useStaging;$("sqln-vdi").checked=!useStaging;$("sqln-fallback").checked=!!connection?.fallback_to_staging;$("sqln-fallback-panel").classList.toggle("hidden",useStaging);$("sqln-fields").classList.toggle("hidden",!needsStaging());
    for(const [id,key] of [["sqln-sqlpath","sql_path"],["sqln-readpath","read_path"]])$(id).value=stage?.[key]||"";
    $("sqln-writers").value=(stage?.writer_identities||[]).join("\n");$("sqln-databases").value=(stage?.databases||[]).join("\n");
    $("sqln-log").checked=!!stage?.log_backups;$("sqln-follow").checked=stage?.follow_primary??true;
    replicas=structuredClone(connection?.replicas||[]);$("sqln-json-toggle").ariaExpanded="false";$("sqln-json-toggle").textContent="See JSON";$("sqln-output").classList.add("hidden");renderReplicas();output("");$("sqln-dbchoices").replaceChildren();
    loadRelayStaging();
  }};
})();
