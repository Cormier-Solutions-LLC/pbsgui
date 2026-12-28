//! Service-only enrollment and SQL-host configuration. No local application IPC.
use super::{
    management::Enrollment,
    proto::{ControlMsg, ManagedAction},
    setup, staging,
};
use anyhow::{ensure, Context};
use pbsgui_ipc::{RelayStagingChange, SqlStaging};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
pub(super) static STAGING_GATE: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    schema: u32,
    staging_root: String,
    #[serde(default)]
    staging_initialized: bool,
}
#[derive(Serialize, Deserialize)]
struct SqlService {
    name: String,
    account: String,
}
fn policy_path() -> PathBuf {
    crate::config::config_dir().join("managed-service.json")
}
fn pending_path() -> PathBuf {
    crate::config::config_dir().join("service-enrollment.pending.json")
}
pub fn enabled() -> bool {
    policy_path().exists()
}
fn read_bounded(path: &Path) -> anyhow::Result<Vec<u8>> {
    ensure!(
        std::fs::metadata(path)?.len() <= 131072,
        "Service configuration exceeds its size limit"
    );
    let bytes = pbsgui_core::storage::read(path)?;
    ensure!(
        bytes.len() <= 65536,
        "Service configuration exceeds its size limit"
    );
    Ok(bytes)
}
fn policy() -> anyhow::Result<Policy> {
    let p: Policy = serde_json::from_slice(&read_bounded(&policy_path())?)
        .map_err(|_| anyhow::anyhow!("Invalid managed service configuration"))?;
    ensure!(p.schema == 1, "Unsupported managed service configuration");
    Ok(p)
}
fn effective_root<'a>(
    policy: &'a Policy,
    stage: Option<&'a SqlStaging>,
) -> anyhow::Result<&'a str> {
    let root = match stage {
        Some(stage) => {
            ensure!(
                stage.sql_path == stage.read_path,
                "Managed staging requires a single local folder"
            );
            &stage.sql_path
        }
        None => &policy.staging_root,
    };
    validate_root(Path::new(root))?;
    Ok(root)
}

fn validate_root(path: &Path) -> anyhow::Result<()> {
    ensure!(
        path.is_absolute() && !path.to_string_lossy().starts_with("\\\\"),
        "Service staging must be an absolute local dedicated folder"
    );
    ensure!(
        path.components()
            .all(|c| !matches!(c, std::path::Component::ParentDir)),
        "Parent traversal is not allowed in service staging"
    );
    fn normalized(path: &Path) -> String {
        let path = path.canonicalize().unwrap_or_else(|_| {
            path.parent()
                .and_then(|p| p.canonicalize().ok())
                .map(|p| p.join(path.file_name().unwrap_or_default()))
                .unwrap_or_else(|| path.to_path_buf())
        });
        path.to_string_lossy()
            .replace('/', "\\")
            .trim_start_matches("\\\\?\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    }
    let full = normalized(path);
    let config = normalized(&crate::config::config_dir());
    ensure!(
        path.file_name().is_some()
            && path.parent().is_some()
            && full != config
            && !full.starts_with(&(config.clone() + "\\"))
            && !config.starts_with(&(full.clone() + "\\")),
        "Staging must be outside application configuration and its parents"
    );
    for key in [
        "ProgramData",
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "USERPROFILE",
    ] {
        if let Some(value) = std::env::var_os(key) {
            let forbidden = normalized(Path::new(&value));
            ensure!(
                full != forbidden
                    && (key == "ProgramData" || !full.starts_with(&(forbidden + "\\"))),
                "Use a dedicated staging folder outside protected application/Windows/user folders"
            );
        }
    }
    let mut current = Some(path);
    while let Some(p) = current {
        if let Ok(metadata) = std::fs::symlink_metadata(p) {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                ensure!(
                    metadata.file_attributes() & 0x400 == 0,
                    "Service staging cannot use reparse points"
                );
            }
            ensure!(
                !metadata.file_type().is_symlink(),
                "Service staging cannot use symbolic links"
            );
        }
        current = p.parent();
    }
    Ok(())
}
fn validate_new_root(directory: &str) -> anyhow::Result<()> {
    use std::path::{Component, Prefix};
    let root = Path::new(directory);
    ensure!(
        directory.encode_utf16().count() <= 240
            && matches!(root.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_)))
            && root.is_absolute(),
        "Enter a dedicated folder on a local drive on the SQL host"
    );
    for component in directory[3..]
        .trim_end_matches(['\\', '/'])
        .split(['\\', '/'])
    {
        let device = component
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        ensure!(
            !component.is_empty()
                && !component.ends_with(['.', ' '])
                && !component
                    .chars()
                    .any(|c| c.is_control() || "<>:\"|?*".contains(c))
                && !matches!(
                    device.as_str(),
                    "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                )
                && !device
                    .strip_prefix("COM")
                    .or_else(|| device.strip_prefix("LPT"))
                    .is_some_and(|index| matches!(
                        index,
                        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                    )),
            "Use ordinary Windows folder names for staging"
        );
    }
    validate_root(root)
}

fn read_enrollment(
    path: &Path,
    expected_digest: Option<&str>,
) -> anyhow::Result<(Enrollment, String)> {
    use sha2::{Digest, Sha256};
    let bytes = read_bounded(path)?;
    let digest = format!("{:x}", Sha256::digest(&bytes));
    if let Some(expected) = expected_digest {
        ensure!(expected.len() == 64 && expected.bytes().all(|c| c.is_ascii_hexdigit()) && expected.eq_ignore_ascii_case(&digest), "Enrollment file changed since certificate review. Select the file and review its certificate again");
    }
    let bundle: Enrollment = serde_json::from_slice(&bytes)
        .map_err(|_| anyhow::anyhow!("Invalid service enrollment file"))?;
    bundle.validate()?;
    Ok((bundle, digest))
}
/// Installer preview: no credential or private key is returned, and no state is changed.
pub fn review_enrollment(path: &Path) -> anyhow::Result<String> {
    let (bundle, digest) = read_enrollment(path, None)?;
    Ok(format!(
        "{digest}\r\nController: {}\r\nService: {}\r\nSHA-256 certificate fingerprint:\r\n{}",
        bundle.proxy_addr, bundle.agent_name, bundle.proxy_fingerprint
    ))
}
pub fn prepare(
    enrollment: Option<&Path>,
    root: Option<&Path>,
    apply: bool,
    expected_digest: Option<&str>,
) -> anyhow::Result<()> {
    ensure!(
        expected_digest.is_none() || enrollment.is_some(),
        "Certificate review requires an enrollment file"
    );
    let old = if enabled() { Some(policy()?) } else { None };
    if old.is_none() {
        ensure!(!crate::config::config_dir().join("web.json").exists() && !crate::config::config_dir().join("users.json").exists() && crate::connstore::sql_connections().list().is_empty() && crate::connstore::pbs_servers().list().is_empty() && crate::jobstore::JobStore::load().list().is_empty(),"This host is a PBSGui management installation. Install the service-only package on a separate SQL host; existing application settings were preserved");
    }
    let active = if old.is_some() {
        staging::load()?
    } else {
        None
    };
    let saved_root = old
        .as_ref()
        .map(|p| effective_root(p, active.as_ref()))
        .transpose()?;
    let root = root
        .map(Path::to_path_buf)
        .or_else(|| saved_root.map(PathBuf::from))
        .unwrap_or_else(|| {
            crate::config::config_dir()
                .parent()
                .unwrap()
                .join("PBSGuiSqlStaging")
        });
    validate_root(&root)?;
    if let Some(saved_root) = saved_root {
        ensure!(
            Path::new(saved_root) == root,
            "This service already uses staging folder {saved_root}. Leave the staging field blank to keep it during an upgrade"
        );
    }
    let bundle = if let Some(path) = enrollment {
        let (bundle, _) = read_enrollment(path, expected_digest)?;
        Some(bundle)
    } else {
        None
    };
    if apply {
        crate::config::ensure_dirs()?;
        if let Some(bundle) = bundle {
            crate::signed::write_atomic(&pending_path(), &serde_json::to_vec(&bundle)?)?;
        }
        crate::signed::write_atomic(
            &policy_path(),
            &serde_json::to_vec_pretty(&Policy {
                schema: 1,
                staging_root: root.to_string_lossy().into_owned(),
                staging_initialized: active.is_some() || old.is_some_and(|p| p.staging_initialized),
            })?,
        )?;
        println!("Service-only role saved. Enrollment credentials are imported by the Windows service into its own credential vault and the protected pending copy is removed.");
    } else {
        println!("Service-only setup preflight passed. No settings changed.");
    }
    Ok(())
}
fn consume_enrollment() -> anyhow::Result<()> {
    if !pending_path().exists() {
        return Ok(());
    }
    let enrollment: Enrollment = serde_json::from_slice(&read_bounded(&pending_path())?)
        .map_err(|_| anyhow::anyhow!("Invalid pending service enrollment"))?;
    enrollment.validate()?;
    crate::secrets::set(setup::AGENT_TOKEN_KEY, &enrollment.token)?;
    ensure!(
        crate::secrets::get(setup::AGENT_TOKEN_KEY)?.as_deref() == Some(&enrollment.token),
        "Could not verify service credential storage"
    );
    let file = setup::AgentFile {
        proxy_addr: enrollment.proxy_addr,
        proxy_fingerprint: enrollment.proxy_fingerprint,
        agent_name: enrollment.agent_name,
    };
    crate::signed::write_atomic(
        &setup::agent_file_path(),
        &serde_json::to_vec_pretty(&file)?,
    )?;
    std::fs::remove_file(pending_path())?;
    Ok(())
}
pub async fn run() -> anyhow::Result<()> {
    effective_root(&policy()?, staging::load()?.as_ref())?;
    crate::updates::initialize();
    consume_enrollment()?;
    if let Some(f) = setup::load_agent_file() {
        let token = crate::secrets::get(setup::AGENT_TOKEN_KEY)?.context(
            "No service enrollment credential is stored; import an enrollment file during setup",
        )?;
        let cfg = super::agent::AgentConfig {
            proxy_addr: f.proxy_addr,
            proxy_fingerprint: f.proxy_fingerprint,
            agent_name: f.agent_name,
            token,
        };
        super::agent::run_agent(
            cfg,
            std::sync::Arc::new(super::agent::VdiDeviceRunner),
            tokio_util::sync::CancellationToken::new(),
        )
        .await;
    } else {
        tracing::info!("Service-only installation is waiting for enrollment. Download an enrollment file from PBSGui Backup Services and import it with service setup.");
        std::future::pending::<()>().await;
    }
    Ok(())
}
fn validate_writers(services: &[SqlService], writers: &[String]) -> anyhow::Result<()> {
    ensure!(
        !writers.is_empty() && writers.len() <= 64,
        "Select the local SQL service accounts allowed to write"
    );
    ensure!(
        writers
            .iter()
            .all(|w| services.iter().any(|s| s.account.eq_ignore_ascii_case(w))),
        "Writer identities must match SQL Database Engine services installed on this host"
    );
    Ok(())
}
async fn query(action: ManagedAction) -> anyhow::Result<Value> {
    let _configuration = if matches!(action, ManagedAction::Configure { .. }) {
        Some(STAGING_GATE.try_write().map_err(|_| {
            anyhow::anyhow!("Wait for active staging transfers before changing SQL service access")
        })?)
    } else {
        None
    };
    let policy = policy()?;
    let mut active = staging::load()?;
    let mut root = effective_root(&policy, active.as_ref())?.to_owned();
    let services: Vec<SqlService> =
        serde_json::from_value(windows_setup(&root, None, false, false, None).await?)
            .context("Reading SQL service identities")?;
    if let ManagedAction::Configure {
        writer_identities,
        staging: change,
    } = action
    {
        let initialized = active.is_some() || policy.staging_initialized;
        let stage = apply_staging(
            &staging::path(),
            root,
            initialized,
            change,
            writer_identities,
            &services,
        )
        .await?;
        root = stage.sql_path.clone();
        active = Some(stage);
    }
    let configured = active.is_some();
    let writers = active.map(|s| s.writer_identities).unwrap_or_default();
    Ok(json!({
        "staging_root": root,
        "sql_services": services,
        "writer_identities": writers,
        "configured": configured,
        "staging_change_capable": cfg!(windows),
        "build": option_env!("PBSGUI_BUILD").unwrap_or("development")
    }))
}
async fn apply_staging(
    settings_path: &Path,
    mut root: String,
    mut initialized: bool,
    change: Option<RelayStagingChange>,
    writer_identities: Vec<String>,
    services: &[SqlService],
) -> anyhow::Result<SqlStaging> {
    validate_writers(services, &writer_identities)?;
    let require_parent = change.is_some();
    if let Some(change) = change {
        ensure!(change.expected_directory == root, "The staging folder changed since you opened it. Reopen Configure and review the current folder");
        validate_new_root(&change.directory)?;
        root = change.directory.trim_end_matches(['\\', '/']).to_owned();
        initialized = false;
    }
    windows_setup(
        &root,
        Some(&writer_identities),
        initialized,
        require_parent,
        Some(services),
    )
    .await?;
    let stage = SqlStaging {
        sql_path: root.clone(),
        read_path: root,
        databases: vec![],
        log_backups: false,
        follow_primary: false,
        writer_identities,
    };
    // Native staging and the installation's configuration view read this
    // file. The path and writers become active in a single atomic write.
    crate::signed::write_atomic(settings_path, &serde_json::to_vec_pretty(&stage)?)
        .context("Could not save the staging configuration; the previous path remains active")?;
    Ok(stage)
}

pub async fn serve(
    stream: &mut tokio_rustls::client::TlsStream<tokio::net::TcpStream>,
    action: ManagedAction,
) -> anyhow::Result<u64> {
    let view = match action {
        ManagedAction::Update { repository, tag } => {
            crate::updates::relays::install(&repository, &tag).await?
        }
        ManagedAction::InstallUpdate { tag, bytes, sha256 } => {
            crate::updates::relays::install_stream(stream, &tag, bytes, &sha256).await?
        }
        action => query(action).await?,
    };
    super::proto::write_control(stream, &ControlMsg::ManagedInfo { view }).await?;
    super::proto::write_control(
        stream,
        &ControlMsg::End {
            ok: true,
            error: None,
        },
    )
    .await?;
    Ok(0)
}

#[cfg(windows)]
async fn windows_setup(
    root: &str,
    writers: Option<&[String]>,
    initialized: bool,
    require_parent: bool,
    services: Option<&[SqlService]>,
) -> anyhow::Result<Value> {
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.encode(serde_json::to_vec(
        &json!({"root":root,"writers":writers,"initialized":initialized,"require_parent":require_parent,"services":services}),
    )?);
    let script=r#"$ErrorActionPreference='Stop'
[Console]::OutputEncoding=New-Object Text.UTF8Encoding($false)
$env:PSModulePath="$PSHOME\Modules;$env:SystemRoot\System32\WindowsPowerShell\v1.0\Modules"
$data=[Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('@@DATA@@'))|ConvertFrom-Json
$services=if($null -ne $data.services){@($data.services)}else{@(Get-ChildItem 'HKLM:\SYSTEM\CurrentControlSet\Services' | Where-Object {$_.PSChildName -eq 'MSSQLSERVER' -or $_.PSChildName -like 'MSSQL$*'} | ForEach-Object {$r=Get-ItemProperty -LiteralPath $_.PSPath; $account=$r.ObjectName; if($account -eq 'LocalSystem'){$account='NT AUTHORITY\SYSTEM'}; [pscustomobject]@{name=$_.PSChildName;account=$account}})}
if ($null -ne $data.writers) {
 function Write-PathError([string]$message) {
   ConvertTo-Json -InputObject @{staging_path_error=$message} -Compress
 }
 $root=[IO.Path]::GetFullPath($data.root)
 $drive=[IO.DriveInfo]::new([IO.Path]::GetPathRoot($root))
 $hostName=$env:COMPUTERNAME
 if ($drive.DriveType -notin @('Fixed','Removable')) {
   $localNames=@([IO.DriveInfo]::GetDrives() | Where-Object {$_.DriveType -in @('Fixed','Removable')} | ForEach-Object {$_.Name})
   $available=if($localNames.Count){$localNames -join ', '}else{'none'}
   Write-PathError "Drive $($drive.Name) is not visible as a local drive to the PBSGui Backup Service on $hostName. Local drives visible to the service: $available. A mapped drive in a signed-in Windows session can be unavailable to the service."
   return
 }
 if (-not $drive.IsReady) {
   Write-PathError "Drive $($drive.Name) is visible on $hostName, but Windows reports that it is not ready."
   return
 }
 $parent=[IO.Path]::GetDirectoryName($root.TrimEnd('\'))
 if ($data.require_parent) {
   try {
     $parentAttributes=[IO.File]::GetAttributes($parent)
   } catch {
     $cause=$_.Exception.GetBaseException()
     if ($cause -is [IO.DirectoryNotFoundException] -or $cause -is [IO.FileNotFoundException]) {
       Write-PathError "Parent folder '$parent' was not found on $hostName."
     } else {
       Write-PathError "The PBSGui Backup Service on $hostName could not inspect parent folder '${parent}'. $($cause.Message)"
     }
     return
   }
   if (-not ($parentAttributes -band [IO.FileAttributes]::Directory)) {
     Write-PathError "The staging parent '$parent' on $hostName is a file. Choose an existing parent folder."
     return
   }
 }
 $exists=Test-Path -LiteralPath $root
 if ($exists -and -not $data.initialized) {
   Write-PathError "The staging folder '$root' already exists on $hostName. Choose a new dedicated folder."
   return
 }
 $trusted=@('S-1-5-18','S-1-5-32-544')
 $identity=[Security.Principal.WindowsIdentity]::GetCurrent()
 if(([Security.Principal.WindowsPrincipal]::new($identity)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){$trusted+=$identity.User.Value}
 try{$trusted+=([Security.Principal.NTAccount]'NT SERVICE\TrustedInstaller').Translate([Security.Principal.SecurityIdentifier]).Value}catch{}
 $danger=[Security.AccessControl.FileSystemRights]'DeleteSubdirectoriesAndFiles,Delete,ChangePermissions,TakeOwnership'
 $ancestor=$root
 while($ancestor){
   if(Test-Path -LiteralPath $ancestor){
     $item=Get-Item -LiteralPath $ancestor -Force
     if(-not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'Unsafe staging ancestor'}
     $existingAcl=Get-Acl -LiteralPath $ancestor
     if($existingAcl.GetOwner([Security.Principal.SecurityIdentifier]).Value -notin $trusted){throw 'Staging ancestors must be administrator-owned'}
     foreach($rule in $existingAcl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])){
       if($rule.AccessControlType -eq 'Allow' -and -not ($rule.PropagationFlags -band [Security.AccessControl.PropagationFlags]::InheritOnly) -and $rule.IdentityReference.Value -notin $trusted -and ($rule.FileSystemRights -band $danger)){throw 'An untrusted identity can replace a staging ancestor; choose a protected parent folder'}
     }
   }
   $next=Split-Path $ancestor -Parent
   if($next -eq $ancestor){break};$ancestor=$next
 }
 if ($exists) {
   $item=Get-Item -LiteralPath $root -Force
   if (-not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {throw 'Unsafe staging folder'}
   $owner=(Get-Acl -LiteralPath $root).GetOwner([Security.Principal.SecurityIdentifier]).Value
   if ($owner -notin @('S-1-5-18','S-1-5-32-544')) {throw 'Staging folder must be owned by Administrators or SYSTEM'}
 }
 $acl=New-Object Security.AccessControl.DirectorySecurity
 $acl.SetOwner((New-Object Security.Principal.SecurityIdentifier('S-1-5-32-544')))
 $acl.SetAccessRuleProtection($true,$false)
 foreach ($sid in @('S-1-5-18','S-1-5-32-544')) {
   $acl.AddAccessRule((New-Object Security.AccessControl.FileSystemAccessRule((New-Object Security.Principal.SecurityIdentifier($sid)),'FullControl','ContainerInherit,ObjectInherit','None','Allow')))
 }
 foreach ($writer in $data.writers) {
   if (-not @($services | Where-Object {$_.account -ieq $writer}).Count) {throw 'Writer is not a local SQL Database Engine service identity'}
   $sid=(New-Object Security.Principal.NTAccount($writer)).Translate([Security.Principal.SecurityIdentifier])
   if ($sid.Value -notin @('S-1-5-18','S-1-5-32-544')) {
      $acl.AddAccessRule((New-Object Security.AccessControl.FileSystemAccessRule($sid,'ReadAndExecute,Write','None','None','Allow')))
      $acl.AddAccessRule((New-Object Security.AccessControl.FileSystemAccessRule($sid,'Modify','ContainerInherit,ObjectInherit','InheritOnly','Allow')))
   }
 }
 if($exists){
   Set-Acl -LiteralPath $root -AclObject $acl
 } else {
   $temporary=[IO.Path]::Combine($parent,('.pbsgui-staging-'+[Guid]::NewGuid().ToString('N')))
   [IO.Directory]::CreateDirectory($temporary,$acl)|Out-Null
   $marker=Join-Path $temporary '.pbsgui-service-staging'
   try {
     [IO.File]::WriteAllText($marker,'PBSGui managed SQL staging v1')
     [IO.Directory]::Move($temporary,$root)
   } finally {
     if ([IO.Directory]::Exists($temporary)) {
       [IO.File]::Delete($marker)
       [IO.Directory]::Delete($temporary)
     }
   }
 }
}
ConvertTo-Json -InputObject @($services) -Compress
"#.replace("@@DATA@@",&data);
    let encoded = base64::engine::general_purpose::STANDARD.encode(
        script
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let exe = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Windows"))
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut cmd = tokio::process::Command::new(exe);
    cmd.args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded])
        .creation_flags(0x08000000)
        .kill_on_drop(true);
    let result = tokio::time::timeout(std::time::Duration::from_secs(30), cmd.output())
        .await
        .context("SQL service setup timed out")??;
    ensure!(
        result.status.success(),
        "SQL host staging setup failed: {}",
        String::from_utf8_lossy(&result.stderr).trim()
    );
    let view: Value = serde_json::from_slice(&result.stdout)?;
    if let Some(error) = view.get("staging_path_error").and_then(Value::as_str) {
        anyhow::bail!("{error}");
    }
    Ok(view)
}
#[cfg(not(windows))]
async fn windows_setup(
    _root: &str,
    _writers: Option<&[String]>,
    _initialized: bool,
    _require_parent: bool,
    _services: Option<&[SqlService]>,
) -> anyhow::Result<Value> {
    anyhow::bail!("Managed SQL host services require Windows")
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "requires elevated disposable Windows staging ACL fixture; selected by OFF-14"]
    async fn managed_service_native_acl_protects_root_and_preserves_unrelated_folders(
    ) -> anyhow::Result<()> {
        use anyhow::{ensure, Context};
        let parent = std::env::var_os("ProgramData")
            .map(std::path::PathBuf::from)
            .context("ProgramData missing")?;
        let fixture = tempfile::Builder::new()
            .prefix("PBSGui-service-acl-test-")
            .tempdir_in(&parent)?;
        let base = fixture.path().to_path_buf();
        ensure!(
            base.canonicalize()?.starts_with(parent.canonicalize()?),
            "Fixture escaped ProgramData"
        );
        let root = base.join("staging");
        let services = vec![super::SqlService {
            name: "permission-fixture-only".into(),
            account: "NT AUTHORITY\\LOCAL SERVICE".into(),
        }];
        let writers = vec![services[0].account.clone()];
        super::validate_writers(&services, &writers)?;
        super::windows_setup(
            root.to_str().unwrap(),
            Some(&writers),
            false,
            true,
            Some(&services),
        )
        .await?;
        let quoted = root.to_string_lossy().replace('\'', "''");
        let verify=crate::port_access::powershell(format!(r"$ErrorActionPreference='Stop';$env:PSModulePath=$PSHOME+'\Modules;'+$env:SystemRoot+'\System32\WindowsPowerShell\v1.0\Modules';$acl=Get-Acl -LiteralPath '{quoted}';if(-not $acl.AreAccessRulesProtected){{throw 'Inheritance remained enabled'}};if($acl.GetOwner([Security.Principal.SecurityIdentifier]).Value -ne 'S-1-5-32-544'){{throw 'Wrong owner'}};foreach($r in $acl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])){{if($r.IdentityReference.Value -notin @('S-1-5-18','S-1-5-32-544','S-1-5-19')){{throw 'Unexpected staging principal'}};if($r.IdentityReference.Value -eq 'S-1-5-19' -and -not ($r.PropagationFlags -band [Security.AccessControl.PropagationFlags]::InheritOnly) -and ($r.FileSystemRights -band [Security.AccessControl.FileSystemRights]::Delete)){{throw 'SQL writer can replace the staging root'}}}};'Protected staging ACL verified'")).await?;
        ensure!(verify.success, "{}", verify.stderr);
        super::windows_setup(
            root.to_str().unwrap(),
            Some(&writers),
            true,
            false,
            Some(&services),
        )
        .await?;
        let unrelated = base.join("unrelated");
        std::fs::create_dir(&unrelated)?;
        std::fs::write(unrelated.join("keep.txt"), b"preserve this unrelated file")?;
        ensure!(
            super::windows_setup(
                unrelated.to_str().unwrap(),
                Some(&writers),
                false,
                true,
                Some(&services)
            )
            .await
            .is_err(),
            "Adopted an unrelated existing directory"
        );
        ensure!(
            std::fs::read(unrelated.join("keep.txt"))? == b"preserve this unrelated file",
            "Unrelated contents changed"
        );
        let settings = base.join("relay-staging.json");
        let original = root
            .to_str()
            .context("Fixture path is not Unicode")?
            .to_owned();
        let next = base.join("replacement").to_string_lossy().into_owned();
        let retained = root.join("retained.bak");
        std::fs::write(&retained, b"existing backup")?;
        assert!(super::apply_staging(
            &settings,
            original.clone(),
            true,
            Some(super::RelayStagingChange {
                expected_directory: next.clone(),
                directory: next.clone(),
            }),
            writers.clone(),
            &services,
        )
        .await
        .is_err());
        assert!(!std::path::Path::new(&next).exists());
        let stage = super::apply_staging(
            &settings,
            original.clone(),
            true,
            Some(super::RelayStagingChange {
                expected_directory: original.clone(),
                directory: next.clone(),
            }),
            writers.clone(),
            &services,
        )
        .await?;
        let saved: super::SqlStaging = serde_json::from_slice(&std::fs::read(&settings)?)?;
        assert_eq!(saved, stage);
        assert_eq!(saved.read_path, next);
        let policy = super::Policy {
            schema: 1,
            staging_root: original,
            staging_initialized: true,
        };
        assert_eq!(super::effective_root(&policy, Some(&saved))?, next);
        assert_eq!(std::fs::read(&retained)?, b"existing backup");
        let link = base.join("junction");
        let create = crate::port_access::powershell(format!(
            "New-Item -ItemType Junction -Path '{}' -Target '{}' -ErrorAction Stop | Out-Null",
            link.to_string_lossy().replace('\'', "''"),
            unrelated.to_string_lossy().replace('\'', "''")
        ))
        .await?;
        ensure!(
            create.success,
            "Could not create the isolated junction fixture"
        );
        ensure!(
            super::windows_setup(
                link.to_str().unwrap(),
                Some(&writers),
                true,
                false,
                Some(&services)
            )
            .await
            .is_err(),
            "Configured staging through a junction"
        );
        std::fs::remove_dir(&link)?;
        ensure!(
            std::fs::read(unrelated.join("keep.txt"))? == b"preserve this unrelated file",
            "Junction target changed"
        );
        Ok(())
    }
    #[cfg(windows)]
    #[tokio::test]
    async fn staging_path_errors_distinguish_the_drive_parent_and_existing_folder(
    ) -> anyhow::Result<()> {
        use windows::Win32::Storage::FileSystem::GetLogicalDrives;
        let drives = unsafe { GetLogicalDrives() };
        if let Some(letter) = (0..26).rev().find(|i| drives & (1 << i) == 0) {
            let directory = format!(
                "{}:\\unused-{}\\stage",
                char::from(b'A' + letter as u8),
                uuid::Uuid::new_v4()
            );
            let error = super::windows_setup(&directory, Some(&[]), false, true, Some(&[]))
                .await
                .unwrap_err()
                .to_string();
            assert!(error.contains("not visible as a local drive"), "{error}");
            assert!(
                error.contains("Local drives visible to the service"),
                "{error}"
            );
        }

        let parent = std::env::temp_dir().join(format!("pbsgui-missing-{}", uuid::Uuid::new_v4()));
        let directory = parent.join("stage");
        let error = super::windows_setup(
            &directory.to_string_lossy(),
            Some(&[]),
            false,
            true,
            Some(&[]),
        )
        .await
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("Parent folder") && error.contains("was not found"),
            "{error}"
        );
        assert!(!parent.exists());

        // Reaching the existing-folder rejection proves an immediate local
        // drive root passed parent validation. This branch performs no writes.
        let system_root = std::env::var("SystemRoot")?;
        let error = super::windows_setup(&system_root, Some(&[]), false, true, Some(&[]))
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("already exists"), "{error}");
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn remote_staging_requires_a_new_local_directory() {
        for directory in [
            r"C:\",
            r"C:relative",
            r"\\server\share\staging",
            r"C:\..\staging",
            r"C:\staging:stream",
            r"C:\NUL.txt",
            r"C:\Windows. \staging",
        ] {
            assert!(super::validate_new_root(directory).is_err(), "{directory}");
        }
    }

    #[test]
    fn only_actual_local_sql_service_accounts_can_receive_staging_write_access() {
        let services = vec![super::SqlService {
            name: "MSSQLSERVER".into(),
            account: "DOMAIN\\sqlsvc".into(),
        }];
        assert!(super::validate_writers(&services, &["domain\\SQLSVC".into()]).is_ok());
        for writers in [
            vec![],
            vec!["Everyone".into()],
            vec!["DOMAIN\\unrelated".into()],
        ] {
            assert!(super::validate_writers(&services, &writers).is_err());
        }
    }
    #[test]
    fn pending_enrollment_is_imported_then_removed_without_persisting_token_in_role_files() {
        let name = format!("unit-{}", uuid::Uuid::new_v4().simple());
        let enrollment = super::Enrollment {
            schema: 1,
            agent_name: name.clone(),
            proxy_addr: "127.0.0.1:8317".into(),
            proxy_fingerprint: "a".repeat(64),
            token: "b".repeat(64),
        };
        std::fs::create_dir_all(crate::config::config_dir()).unwrap();
        let previous = std::fs::read(super::setup::agent_file_path()).ok();
        std::fs::write(
            super::pending_path(),
            serde_json::to_vec(&enrollment).unwrap(),
        )
        .unwrap();
        super::consume_enrollment().unwrap();
        assert!(!super::pending_path().exists());
        assert_eq!(
            crate::secrets::get(super::setup::AGENT_TOKEN_KEY)
                .unwrap()
                .as_deref(),
            Some(enrollment.token.as_str())
        );
        let saved = std::fs::read_to_string(super::setup::agent_file_path()).unwrap();
        assert!(saved.contains(&name) && !saved.contains(&enrollment.token));
        crate::secrets::delete(super::setup::AGENT_TOKEN_KEY).unwrap();
        if let Some(bytes) = previous {
            std::fs::write(super::setup::agent_file_path(), bytes).unwrap();
        } else {
            std::fs::remove_file(super::setup::agent_file_path()).unwrap();
        }
    }
    #[test]
    fn enrollment_review_hides_credentials_and_binds_the_reviewed_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("enrollment.json");
        let enrollment = super::Enrollment {
            schema: 1,
            agent_name: "DB01".into(),
            proxy_addr: "controller.example:8317".into(),
            proxy_fingerprint: super::super::tls::fingerprint_hex(b"fixture certificate"),
            token: uuid::Uuid::new_v4().simple().to_string().repeat(2),
        };
        std::fs::write(&file, serde_json::to_vec(&enrollment).unwrap()).unwrap();
        let review = super::review_enrollment(&file).unwrap();
        assert!(!review.contains(&enrollment.token));
        assert!(review.contains(&enrollment.proxy_fingerprint));
        let digest = &review[..64];
        assert!(super::read_enrollment(&file, Some(digest)).is_ok());
        std::fs::write(&file, serde_json::to_vec_pretty(&enrollment).unwrap()).unwrap();
        assert!(super::read_enrollment(&file, Some(digest)).is_err());
        assert!(super::read_enrollment(&file, None).is_ok());
    }
}
