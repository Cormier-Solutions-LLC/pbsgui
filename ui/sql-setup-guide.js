// Reviewable setup instructions. Scripts are displayed/copied, never executed here.
(() => {
  "use strict";
  const quote = value => "'" + String(value).replace(/'/g, "''") + "'";
  const array = values => "@(" + values.map(quote).join(", ") + ")";
  const input = (name, value, prompt) => `$${name} = ${value ? quote(value) : `Read-Host ${quote(prompt)}`}`;
  function stagingScript(staging, host) {
    const unc = /^\\\\([^\\]+)\\([^\\]+)(?:\\(.*))?$/.exec(staging.sql_path || "");
    const writers = staging.writer_identities || [];
    const stagingCode = [
      "$ErrorActionPreference = 'Stop'",
      "# Run PowerShell as Administrator on the staging host, not on every SQL replica.",
      input("stagingHost", host, "Hostname of the computer hosting the staging folder"),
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
    return stagingCode.join("\n");
  }

  function build({view, staging = {}, ready = false, verifying = false} = {}) {
    const groups = [
      ["endpoints", "SQL hosts and replica endpoints"],
      ["login", "Backup login and metadata helpers"],
      ["databases", "Database and transaction-log backup access"],
      ["staging", "Staging location and access"],
    ];
    const checks = view?.checks || [];
    const steps = groups.map(([section, title]) => ({
      title,
      checks: checks.filter(check => check.section === section).map(check => {
        if (check.status !== "fail" || section !== "staging" || !check.host || !staging.read_path) return check;
        return {...check, code:stagingScript(staging, check.host)};
      }),
    }));
    return [...steps, {
      title: "Ready to save",
      checks: [{status: checks.some(check => check.status === "fail") ? "fail" : checks.length ? "ok" : "pending",
        detail: verifying ? "Verification is running." : !ready ? "Execute credential setup to verify the backup login." :
          !checks.length ? "Verification has not run." : checks.some(check => check.status === "fail") ?
            "Resolve the failed checks and verify again." : "The backup login and the selected options passed verification."}],
    }];
  }
  function render(container, data) {
    container.replaceChildren();
    const list = document.createElement("ol");
    for (const step of build(data)) {
      const item = document.createElement("li"), title = document.createElement("h4");
      title.textContent = step.title;
      item.append(title);
      if (!step.checks.length) {
        const status = document.createElement("p");
        status.textContent = data.verifying ? "Checking…" : "Awaiting verification.";
        item.append(status);
      }
      for (const check of step.checks) {
        const status = document.createElement("p");
        const label = {ok:"Passed",fail:"Failed",skipped:"Skipped",pending:"Pending"}[check.status];
        status.textContent = [label,check.host,check.label,check.detail].filter(Boolean).join(" · ");
        item.append(status);
        if (!check.code) continue;
        const instruction = document.createElement("p");
        instruction.textContent = `Run this PowerShell as administrator on ${check.host}. Review the dedicated staging folder and accounts before applying.`;
        const actions = document.createElement("div");
        actions.className = "actions";
        const code = document.createElement("pre");
        code.style.whiteSpace = "pre-wrap";
        code.textContent = check.code;
        const remoteResult = document.createElement("p");
        remoteResult.setAttribute("role", "status");
        if (check.relay_agent && data.remote) {
          const remote = document.createElement("button");
          remote.type = "button";
          remote.textContent = "Run remote";
          remote.onclick = async () => {
            if (!window.confirm(`Apply the listed staging writer permissions through relay ${check.relay_agent} on ${check.host}?`)) return;
            remote.disabled = true;
            remoteResult.textContent = "Running relay staging repair…";
            try { remoteResult.textContent = await data.remote(check.relay_agent); }
            catch (error) { remoteResult.textContent = error?.message || String(error); }
            finally { remote.disabled = false; }
          };
          actions.append(remote);
        }
        const copy = document.createElement("button");
        copy.type = "button";
        copy.textContent = "Copy PowerShell";
        copy.onclick = async () => {
          try { await navigator.clipboard.writeText(check.code); copy.textContent = "Copied"; }
          catch {
            const selection = window.getSelection?.();
            if (selection) { const range = document.createRange(); range.selectNodeContents(code); selection.removeAllRanges(); selection.addRange(range); }
            copy.textContent = "Script selected; copy it manually";
          }
        };
        actions.append(copy);
        item.append(instruction, actions, code, remoteResult);
      }
      list.append(item);
    }
    container.append(list);
  }
  window.SqlSetupGuide = {build, render};
})();
