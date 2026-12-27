// Reviewable setup instructions. Scripts are displayed/copied, never executed here.
(() => {
  "use strict";
  const quote = value => "'" + String(value).replace(/'/g, "''") + "'";
  const array = values => "@(" + values.map(quote).join(", ") + ")";
  const input = (name, value, prompt) => `$${name} = ${value ? quote(value) : `Read-Host ${quote(prompt)}`}`;
  function build({view = {}, staging = {}, replicas = [], server = "", port, login = "", windowsAccount = "", windowsMode = false, repair = false, viewServerState = false, savedId = "", stale = false} = {}) {
    if (stale) view = {};
    const steps = [];
    const targets = [...(view.targets || []), ...replicas, {server, port}].filter(t => t.server);
    const endpoints = new Map();
    for (const target of targets) {
      const key = target.server.toLowerCase() + ":" + (target.port || 1433);
      if (!endpoints.has(key) || target.port) endpoints.set(key, target);
    }
    const unique = [...endpoints.values()];
    const databases = staging.databases || [];
    const existing = (view.targets || []).filter(t => t.login_exists).map(t => t.server);
    steps.push({title: "Review the databases and replica endpoints", text: `${stale ? "The form changed; preview again before applying. " : ""}${databases.length ? "Selected databases: " + databases.join(", ") + "." : "No databases are selected. Choose them above, then click Preview credential creation and grants."} Review every discovered endpoint and its certificate in this connection. This script checks TCP reachability only; it does not approve a certificate or prove SQL permissions.`, code: [
      "$ErrorActionPreference = 'Stop'",
      ...(unique.length ? unique.flatMap(t => [input("server", t.server, "SQL host"), t.port ? `$port = ${Number(t.port)}` : "$port = [int](Read-Host 'SQL TCP port for this host')", "Test-NetConnection -ComputerName $server -Port $port"]) : [input("server", "", "SQL host"), "$port = [int](Read-Host 'SQL TCP port')", "Test-NetConnection -ComputerName $server -Port $port"])
    ].join("\n")});
    steps.push({title: "Choose creation or metadata repair", text: existing.length
      ? `Login ${login || view.login_name || "with this name"} already exists on ${existing.join(", ")}. If this is your existing PBSGui backup account, tick Repair metadata helpers, preview again, review and confirm, then click Repair metadata helpers. This preserves logins, users and passwords; it does not add missing database grants or adopt the account. Save its existing credentials and database scope separately. For a new account, enter a new unused login name instead.`
      : repair ? "Metadata repair preserves existing logins, users and passwords. Preview using a temporary administrator with CONTROL SERVER on every reviewed instance, then confirm the repair. It does not create accounts or add database grants."
      : `Use ${login || "a new unused login name"} for a new account. The temporary administrator needs CONTROL SERVER on each reviewed instance and CONTROL on selected databases at their writable primaries. AG secondaries receive database users and grants through replication. Do not grant sysadmin to the backup login.${viewServerState ? " VIEW SERVER STATE is selected and will let the backup login read server-wide status and diagnostics." : ""}`});
    const unc = /^\\\\([^\\]+)\\([^\\]+)(?:\\(.*))?$/.exec(staging.sql_path || "");
    const writers = staging.writer_identities || [];
    const stagingCode = [
      "$ErrorActionPreference = 'Stop'",
      "# Run PowerShell as Administrator on the staging host, not on every SQL replica.",
      input("stagingHost", unc?.[1] || "", "Hostname of the computer hosting the staging folder"),
      "if ($env:COMPUTERNAME -ine ($stagingHost -split '\\.')[0]) { throw 'Run this script on the staging host.' }",
      input("path", staging.read_path, "Dedicated local staging folder (for example D:\\SQL\\Backups)"),
      "$path = [IO.Path]::GetFullPath($path)",
      "if ($path.StartsWith('\\\\') -or $path -eq [IO.Path]::GetPathRoot($path)) { throw 'Choose a dedicated local subfolder.' }",
      writers.length ? `$writers = ${array(writers)}` : "$writers = @((Read-Host 'SQL service Windows accounts, comma-separated; remote virtual accounts use DOMAIN\\HOST$') -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })",
      "if (-not $writers.Count) { throw 'Enter at least one SQL service identity.' }",
      "# Replaces inherited permissions on this dedicated folder. Review the exact path first.",
      "if ((Read-Host \"Type APPLY to protect $path and grant the listed writers Modify access\") -cne 'APPLY') { throw 'Cancelled' }",
      "New-Item -ItemType Directory -Force -Path $path | Out-Null",
      "$acl = [Security.AccessControl.DirectorySecurity]::new()",
      "$acl.SetAccessRuleProtection($true, $false)",
      "$admins = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')",
      "$system = [Security.Principal.SecurityIdentifier]::new('S-1-5-18')",
      "$acl.SetOwner($admins)",
      "foreach ($identity in @($admins, $system)) { $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($identity, 'FullControl', 'ContainerInherit,ObjectInherit', 'None', 'Allow')) }",
      "foreach ($writer in $writers) { $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($writer, 'Modify', 'ContainerInherit,ObjectInherit', 'None', 'Allow')) }",
      "Set-Acl -LiteralPath $path -AclObject $acl"
    ];
    if (unc) stagingCode.push(
      input("shareName", unc[2], "SMB share name"),
      // A SQL path can point below the share root; never silently share that child as the root.
      ...(unc[3] ? ["$shareRoot = Read-Host 'Local folder corresponding to the SMB share ROOT (SQL path contains a subfolder)'", "$shareRoot = [IO.Path]::GetFullPath($shareRoot)", `$expectedPath = [IO.Path]::GetFullPath((Join-Path $shareRoot ${quote(unc[3])}))`, "if ($expectedPath.TrimEnd('\\') -ine $path.TrimEnd('\\')) { throw 'Share root and SQL subfolder do not match the local staging path.' }"] : ["$shareRoot = $path"]),
      "$existing = Get-SmbShare -Name $shareName -ErrorAction SilentlyContinue",
      "if ($existing) {",
      "  if ($existing.Path.TrimEnd('\\') -ine $shareRoot.TrimEnd('\\')) { throw 'Existing share points elsewhere. Review it before making changes.' }",
      "  Get-SmbShareAccess -Name $shareName",
      "  Write-Warning 'Share already exists. Review access above, restrict Change access to the listed SQL writers and enable SMB encryption before proceeding.'",
      "} else {",
      "  $fullAccess = @($admins.Translate([Security.Principal.NTAccount]).Value, $system.Translate([Security.Principal.NTAccount]).Value)",
      "  New-SmbShare -Name $shareName -Path $shareRoot -FullAccess $fullAccess -ChangeAccess $writers -EncryptData $true",
      "}",
      "# Restrict inbound SMB to the SQL hosts using your Windows network policy."
    );
    steps.push({title: "Prepare the protected staging folder" , text: `Run this script elevated on ${unc?.[1] || "the host that reads the staging files"}. It grants folder access to Administrators, SYSTEM and the listed SQL service accounts. Review the path before typing APPLY: it replaces the folder ACL. ${unc ? "The SQL-visible UNC path must map to this local folder. Remote virtual SQL service accounts use DOMAIN\\HOSTNAME$; the SQL backup login is not a Windows file writer." : "If SQL runs on another host without an agent, enter a UNC SQL-visible path above so share instructions can be generated."}`, code: stagingCode.join("\n")});
    if (!repair && !existing.length) {
      const code = ["$ErrorActionPreference = 'Stop'", "$installDir = Read-Host 'Folder containing the installed New-PBSGuiSqlCredentialScript.ps1'", input("login", windowsMode ? windowsAccount : login, windowsMode ? "Existing dedicated Windows account (DOMAIN\\account)" : "New unused backup login name"), databases.length ? `$databases = ${array(databases)}` : "$databases = @((Read-Host 'Backup databases, comma-separated') -split ',' | ForEach-Object { $_.Trim() } | Where-Object { $_ })", "if (-not $databases.Count) { throw 'Select at least one backup database.' }", "$output = Read-Host 'New local output .sql file for review'", "if (Test-Path -LiteralPath $output) { throw 'Choose a new output file; existing files are preserved.' }", "$parameters = @{ Databases = $databases; LoginName = $login }", ...(staging.log_backups ? ["$parameters.LogBackups = $true"] : []), ...(viewServerState ? ["$parameters.ViewServerState = $true"] : []), ...(windowsMode ? ["$parameters.WindowsAccount = $login"] : []), ...(unique.length > 1 && !windowsMode ? ["$parameters.LoginSid = Read-Host 'Shared 16-byte login SID (0x followed by 32 hex digits), same on every replica'"] : []), "& (Join-Path $installDir 'New-PBSGuiSqlCredentialScript.ps1') @parameters | Set-Content -LiteralPath $output -Encoding UTF8", "Get-Content -LiteralPath $output"];
      steps.push({title: "Apply the reviewed credentials, or generate offline SQL", text: "The recommended path is Preview, review confirmation, then Create required credentials in this window. PBSGui generates the same SID/password across replicas and saves the secret in its credential store. The optional script below only generates SQL for review; it does not execute it. For an AG, use the same SID and replace the password placeholder with the same secure password on every replica. Run the reviewed SQL with a temporary provisioning administrator, apply database grants only on writable primaries, then save the runtime credentials in PBSGui. Protect the generated SQL and clear any displayed secret afterward.", code: code.join("\n")});
    } else {
      steps.push({title: "Preview and apply the repair in PBSGui", text: "Tick Repair metadata helpers above and preview again with the temporary administrator. Approve any newly discovered endpoints and certificates, review the confirmation, then click Repair metadata helpers. The repair installs/verifies the bounded signed metadata procedures on all reviewed instances. It preserves the backup account and password. If a login belongs to another application, choose a new unused name and use account creation instead."});
    }
    const readiness = [input("connectionId", savedId, "Saved PBSGui SQL connection ID"), "pbsgui-cli sql readiness $connectionId" + databases.map(db => " --database " + quote(db)).join(""), "pbsgui-cli sql pending"];
    steps.push({title: "Save the connection, check readiness and retry the job", text: "Save the reviewed paths, Windows writers, selected databases and replica endpoints in this connection. Click Check saved backup readiness, or run the commands below on the PBSGui host with application Admin/Config access. The CLI prompts for application credentials when required. Resolve any reported permissions or connectivity errors, then retry the original backup job; preserve pending uploads.", code: readiness.join("\n")});
    return steps;
  }
  function render(container, data) {
    container.replaceChildren();
    const list = document.createElement("ol");
    for (const step of build(data)) {
      const item = document.createElement("li"), title = document.createElement("h4"), explanation = document.createElement("p");
      title.textContent = step.title; explanation.textContent = step.text; item.append(title, explanation);
      if (step.code) {
        const button = document.createElement("button"), code = document.createElement("pre");
        button.type = "button"; button.textContent = "Copy PowerShell";
        code.style.whiteSpace = "pre-wrap"; code.textContent = step.code;
        button.onclick = async () => {
          try { await navigator.clipboard.writeText(step.code); button.textContent = "Copied"; }
          catch {
            const selection = window.getSelection?.();
            if (selection) { const range = document.createRange(); range.selectNodeContents(code); selection.removeAllRanges(); selection.addRange(range); }
            button.textContent = "Script selected; copy it manually";
          }
        };
        item.append(button, code);
      }
      list.append(item);
    }
    container.append(list);
  }
  window.SqlSetupGuide = {build, render};
})();
