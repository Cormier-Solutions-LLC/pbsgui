# Invoked by the Windows engine. Input contains one-time credentials on stdin only.
param([switch]$LibraryOnly)
$ErrorActionPreference='Stop'
function Assert-RemoteTarget($Target) {
    if($Target.server -notmatch '^[A-Za-z0-9][A-Za-z0-9.-]{0,252}$' -or $Target.port -lt 1 -or $Target.port -gt 65535){throw 'Enter a server hostname and valid WinRM port.'}
    if($Target.kerberos -and ($Target.server -match '^\d+(\.\d+){3}$' -or -not $Target.server.Contains('.'))){throw 'Kerberos requires the server DNS name (normally its FQDN).'}
    if(-not $Target.credentials.username -or -not $Target.credentials.password){throw 'Enter the one-time Windows administrator credentials.'}
}
# This block runs read-only on the target, both at preview and immediately before install.
$RemoteInspection={
 param($Options,$CheckController)
 $ErrorActionPreference='Stop'
 $identity=[Security.Principal.WindowsIdentity]::GetCurrent()
 $admin=([Security.Principal.WindowsPrincipal]::new($identity)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
 if(-not $admin){throw 'The supplied Windows identity does not have an elevated administrator token. Use an authorized administrator; PBSGui does not change UAC policy.'}
 if(-not [Environment]::Is64BitOperatingSystem -or $PSVersionTable.PSVersion -lt [Version]'5.1'){throw 'The backup service requires Windows x64 and PowerShell 5.1 or later.'}
 $machine=(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Cryptography' -Name MachineGuid).MachineGuid
 $services=@(Get-ChildItem 'HKLM:\SYSTEM\CurrentControlSet\Services' | Where-Object {$_.PSChildName -eq 'MSSQLSERVER' -or $_.PSChildName -like 'MSSQL$*'} | ForEach-Object {$r=Get-ItemProperty -LiteralPath $_.PSPath; $account=$r.ObjectName;if($account -eq 'LocalSystem'){$account='NT AUTHORITY\SYSTEM'};[pscustomobject]@{name=$_.PSChildName;account=$account}})
 if($null -eq $Options){$Options=[pscustomobject]@{name=$env:COMPUTERNAME;controller='';install_directory=(Join-Path $env:ProgramFiles 'PBSGui');staging_directory=(Join-Path $env:ProgramData 'PBSGuiSqlStaging');add_to_path=$false;writer_identities=@()}}
 foreach($path in @($Options.install_directory,$Options.staging_directory)){
  if($path -notmatch '^[A-Za-z]:\\[^\x00-\x1f"<>|?*]+$' -or $path -match '(^|\\)\.\.?($|\\)' -or $path.TrimEnd('\') -eq [IO.Path]::GetPathRoot($path).TrimEnd('\')){throw 'Choose absolute, dedicated local installation and staging folders.'}
  $full=[IO.Path]::GetFullPath($path).TrimEnd('\')
  foreach($reserved in @($env:SystemRoot,$env:USERPROFILE,(Join-Path $env:ProgramData 'pbsgui'))){if($full -ieq $reserved -or $full.StartsWith($reserved.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'A selected folder overlaps protected Windows, user or PBSGui configuration data.'}}
  if(Test-Path -LiteralPath $full){throw 'Remote installation requires new folders. Existing applications/staging are preserved; use relay updates for an enrolled service.'}
  $cursor=Split-Path $full -Parent
  while($cursor){if(Test-Path -LiteralPath $cursor){$item=Get-Item -LiteralPath $cursor -Force;if(-not $item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'Selected folder ancestors cannot use reparse points.'}};$next=Split-Path $cursor -Parent;if($next -eq $cursor){break};$cursor=$next}
 }
 if([IO.Path]::GetFullPath($Options.install_directory).TrimEnd('\') -ine (Join-Path $env:ProgramFiles 'PBSGui')){throw 'Remote deployment uses the protected Program Files\PBSGui folder. Use the local installer for a custom application folder.'}
 $install=[IO.Path]::GetFullPath($Options.install_directory).TrimEnd('\');$stage=[IO.Path]::GetFullPath($Options.staging_directory).TrimEnd('\')
 if($install -ieq $stage -or $stage.StartsWith($install+'\',[StringComparison]::OrdinalIgnoreCase) -or $install.StartsWith($stage+'\',[StringComparison]::OrdinalIgnoreCase)){throw 'Installation and staging folders must be separate.'}
 $trusted=@('S-1-5-18','S-1-5-32-544');try{$trusted+=([Security.Principal.NTAccount]'NT SERVICE\TrustedInstaller').Translate([Security.Principal.SecurityIdentifier]).Value}catch{}
 $parentAcl=Get-Acl -LiteralPath $env:ProgramFiles
 if($parentAcl.GetOwner([Security.Principal.SecurityIdentifier]).Value -notin $trusted){throw 'Program Files must have a trusted administrator or system owner.'}
 # Composite Modify includes read/execute rights; test only mutation rights (and raw generic write/all).
 $writes=([int]([Security.AccessControl.FileSystemRights]'WriteData,AppendData,WriteExtendedAttributes,WriteAttributes,Delete,DeleteSubdirectoriesAndFiles,ChangePermissions,TakeOwnership') -bor 0x50000000)
 foreach($rule in $parentAcl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])){if($rule.AccessControlType -eq 'Allow' -and -not ($rule.PropagationFlags -band [Security.AccessControl.PropagationFlags]::InheritOnly) -and $rule.IdentityReference.Value -notin $trusted -and ($rule.FileSystemRights -band $writes)){throw 'Program Files has untrusted write access; fix its policy locally before remote deployment.'}}
 if(Get-Service 'pbsgui-engine','pbsgui-web' -ErrorAction SilentlyContinue){throw 'PBSGui is already installed on this server. Existing services are not replaced by this wizard.'}
 if(Test-Path -LiteralPath (Join-Path $env:ProgramData 'pbsgui')){throw 'Existing PBSGui configuration needs local review before adopting this server. No files were changed.'}
 foreach($writer in @($Options.writer_identities)){if($writer -notin @($services.account)){throw 'Staging writers must match SQL Database Engine service identities discovered on this host.'}}
 if($Options.controller -and $CheckController){
  $uri=[Uri]('https://'+$Options.controller)
  $tcp=New-Object Net.Sockets.TcpClient
  try{$task=$tcp.ConnectAsync($uri.DnsSafeHost,$uri.Port);if(-not $task.Wait(5000) -or -not $tcp.Connected){throw 'SQL host cannot reach the controller relay port.'}}finally{$tcp.Dispose()}
 }
 $drives=@($install.Substring(0,1),$stage.Substring(0,1))|Select-Object -Unique
 $capacity=@($drives|ForEach-Object {$d=Get-PSDrive -Name $_;if($d.Free -lt 536870912){throw 'At least 512 MiB free is required on each selected volume.'};[pscustomobject]@{drive=$_.ToString()+':';free_bytes=[long]$d.Free}})
 [pscustomobject]@{computer_name=$env:COMPUTERNAME;machine_id=$machine;identity=$identity.Name;administrator=$admin;installation_type=(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').InstallationType;powershell=$PSVersionTable.PSVersion.ToString();sql_services=$services;capacity=$capacity;controller_checked=[bool]($CheckController -and $Options.controller);options=$Options}
}
# Existing relays are reviewed separately; the new-install path still rejects them.
$RemoteUpgradeInspection={
 param($Options,$CheckController)
 $ErrorActionPreference='Stop'
 $identity=[Security.Principal.WindowsIdentity]::GetCurrent()
 if(-not ([Security.Principal.WindowsPrincipal]::new($identity)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){throw 'Push upgrade requires an elevated Windows administrator token.'}
 if(-not [Environment]::Is64BitOperatingSystem -or $PSVersionTable.PSVersion -lt [Version]'5.1'){throw 'Push upgrade requires Windows x64 and PowerShell 5.1.'}
 if(-not $Options -or -not $Options.name -or $Options.controller -or $Options.add_to_path -or @($Options.writer_identities).Count){throw 'Push upgrades preserve enrollment, PATH and staging access settings.'}
 $service=Get-ItemProperty -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Services\pbsgui-engine' -ErrorAction Stop
 $image=[Environment]::ExpandEnvironmentVariables($service.ImagePath)
 if($image -notmatch '^"?(.+\\pbsgui-engine(?:-x86_64-pc-windows-msvc)?\.exe)"?\s+service\s+run\s*$'){throw 'Unrecognized engine service registration; review this host locally.'}
 $binary=[IO.Path]::GetFullPath($Matches[1]);$directory=Split-Path $binary -Parent
 $expected=[IO.Path]::GetFullPath((Join-Path $env:ProgramFiles 'PBSGui')).TrimEnd('\')
 if($directory -ine $expected -or ($Options.install_directory -and $Options.install_directory -ine $directory)){throw 'Push upgrade requires the reviewed Program Files\PBSGui service location.'}
 if(Get-Service 'pbsgui-web' -ErrorAction SilentlyContinue){throw 'This host has a web service. Upgrade that management installation separately.'}
 $configuration=Join-Path $env:ProgramData 'pbsgui'
 $role=Join-Path $configuration 'managed-service.json'
 $relay=Join-Path $configuration 'relay.json'
 if(-not (Test-Path -LiteralPath $role -PathType Leaf)){throw 'The target is not an existing managed relay. No configuration was changed.'}
 $trusted=@('S-1-5-18','S-1-5-32-544');try{$trusted+=([Security.Principal.NTAccount]'NT SERVICE\TrustedInstaller').Translate([Security.Principal.SecurityIdentifier]).Value}catch{}
 $configurationTrusted=@($trusted)
 if($service.ObjectName -and $service.ObjectName -ne 'LocalSystem'){
  $configurationTrusted+=([Security.Principal.NTAccount]$service.ObjectName).Translate([Security.Principal.SecurityIdentifier]).Value
 }
 # Composite Modify includes read/execute rights; test only mutation rights (and raw generic write/all).
 $writes=([int]([Security.AccessControl.FileSystemRights]'WriteData,AppendData,WriteExtendedAttributes,WriteAttributes,Delete,DeleteSubdirectoriesAndFiles,ChangePermissions,TakeOwnership') -bor 0x50000000)
 foreach($leaf in @($binary,$role,$relay)){
  $cursor=$leaf
  while($cursor){
   $item=Get-Item -LiteralPath $cursor -Force -ErrorAction Stop
   if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Push upgrade paths cannot contain reparse points.'}
   if($cursor -ieq $binary -or $cursor -ieq $directory -or $cursor -ieq $env:ProgramFiles -or $cursor -ieq $role -or $cursor -ieq $relay -or $cursor -ieq $configuration){
    $allowed=if($cursor -ieq $role -or $cursor -ieq $relay -or $cursor -ieq $configuration){$configurationTrusted}else{$trusted}
    $acl=Get-Acl -LiteralPath $cursor
    if($acl.GetOwner([Security.Principal.SecurityIdentifier]).Value -notin $allowed){throw 'Service and configuration paths must have trusted ownership.'}
    foreach($rule in $acl.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])){if($rule.AccessControlType -eq 'Allow' -and -not ($rule.PropagationFlags -band [Security.AccessControl.PropagationFlags]::InheritOnly) -and $rule.IdentityReference.Value -notin $allowed -and ($rule.FileSystemRights -band $writes)){throw 'Service or configuration paths have untrusted write access.'}}
   }
   $parent=Split-Path $cursor -Parent;if(-not $parent -or $parent -eq $cursor){break};$cursor=$parent
  }
 }
 $enrollment=Get-Content -LiteralPath $relay -Raw | ConvertFrom-Json
 if($enrollment.agent_name -cne $Options.name -or (Test-Path -LiteralPath (Join-Path $configuration 'service-enrollment.pending.json'))){throw 'The installed enrollment does not match the selected relay or has a pending change. Verify pairing before replacing the service.'}
 $drive=Get-PSDrive -Name $directory.Substring(0,1)
 if($drive.Free -lt 536870912){throw 'At least 512 MiB free is required for a push upgrade.'}
 $Options.install_directory=$directory
 [pscustomobject]@{computer_name=$env:COMPUTERNAME;machine_id=(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Cryptography' -Name MachineGuid).MachineGuid;identity=$identity.Name;administrator=$true;installation_type=(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').InstallationType;powershell=$PSVersionTable.PSVersion.ToString();sql_services=@();capacity=@();controller_checked=$false;options=$Options;existing_sha=(Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash;upgrade=$true}
}
function Invoke-RemoteServiceFlow($Data) {
 Assert-RemoteTarget $Data.target
 $secure=ConvertTo-SecureString -String $Data.target.credentials.password -AsPlainText -Force
 $credential=New-Object Management.Automation.PSCredential($Data.target.credentials.username,$secure)
 $session=$null;$temporary=$null
 try {
  $arguments=@{ComputerName=$Data.target.server;Port=[int]$Data.target.port;Credential=$credential;Authentication='Negotiate';SessionOption=(New-PSSessionOption -OpenTimeout 20000 -OperationTimeout 60000);ErrorAction='Stop'}
  if($Data.target.kerberos){$arguments.Authentication='Kerberos'}else{$arguments.UseSSL=$true}
  $session=New-PSSession @arguments
  $upgrade=[bool]$Data.target.upgrade_agent
  $inspectionBlock=if($upgrade){$RemoteUpgradeInspection}else{$RemoteInspection}
  $inspection=Invoke-Command -Session $session -ScriptBlock $inspectionBlock -ArgumentList $Data.options,$Data.check_controller
  if($Data.action -eq 'preview'){return $inspection}
  if($Data.action -ne 'install' -or -not $Data.confirmed){throw 'A reviewed and confirmed installation is required.'}
  if($inspection.machine_id -cne $Data.machine_id -or $inspection.computer_name -cne $Data.computer_name){throw 'The remote machine changed after review. Verify the target again.'}
  if($upgrade -and ($Data.target.upgrade_agent -cne $Data.options.name -or $inspection.existing_sha -cne $Data.existing_sha)){throw 'The reviewed relay installation changed. No upgrade started.'}
  $temporary=Invoke-Command -Session $session -ScriptBlock {
   $folder=Join-Path $env:ProgramData ('PBSGui-Remote-'+[Guid]::NewGuid().ToString('N'))
   $acl=New-Object Security.AccessControl.DirectorySecurity;$acl.SetAccessRuleProtection($true,$false)
   foreach($sid in @('S-1-5-18','S-1-5-32-544')){$rule=New-Object Security.AccessControl.FileSystemAccessRule([Security.Principal.SecurityIdentifier]$sid,'FullControl','ContainerInherit,ObjectInherit','None','Allow');$acl.AddAccessRule($rule)}
   [IO.Directory]::CreateDirectory($folder,$acl)|Out-Null
   $folder
  }
  Copy-Item -LiteralPath $Data.package -Destination ($temporary+'\package.zip') -ToSession $session -ErrorAction Stop
  $installPlan=[pscustomobject]@{options=$Data.options;enrollment=$(if($upgrade){$null}else{$Data.enrollment});sha256=$Data.sha256;version=$Data.version;upgrade=$upgrade;existing_sha=$Data.existing_sha}
  $result=Invoke-Command -Session $session -ArgumentList $temporary,$installPlan -ScriptBlock {
   param($Folder,$Plan)
   $ErrorActionPreference='Stop'
   $package=Join-Path $Folder 'package.zip'
   if((Get-FileHash -LiteralPath $package -Algorithm SHA256).Hash -ine $Plan.sha256){throw 'The transferred package checksum does not match.'}
   $payload=Join-Path $Folder 'payload';New-Item -ItemType Directory -Path $payload|Out-Null
   Add-Type -AssemblyName System.IO.Compression.FileSystem
   $archive=[IO.Compression.ZipFile]::OpenRead($package)
   $allowed=@('pbsgui-engine.exe','Install-PBSGui.ps1','PBSGui.Installer.psm1','Manage-PBSGui.ps1','PBSGui.Maintenance.psm1')
   $seen=@{};$total=0L
   try{
    if($archive.Entries.Count -gt 2048){throw 'Too many package entries.'}
    foreach($entry in $archive.Entries){
     $total+=$entry.Length;if($total -gt 268435456){throw 'Expanded package is too large.'}
     if($entry.FullName -notin $allowed){continue}
     if($seen.ContainsKey($entry.FullName) -or $entry.Length -gt 67108864){throw 'Duplicate or oversized service file.'};$seen[$entry.FullName]=$true
     $destination=Join-Path $payload $entry.FullName
     $source=$entry.Open();$output=[IO.File]::Open($destination,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write)
     try{$written=0L;$buffer=New-Object byte[] 65536;while(($count=$source.Read($buffer,0,$buffer.Length)) -gt 0){$written+=$count;if($written -gt $entry.Length -or $written -gt 67108864){throw 'Expanded service file exceeded its limit.'};$output.Write($buffer,0,$count)};if($written -ne $entry.Length){throw 'Incomplete service file.'}}finally{$output.Dispose();$source.Dispose()}
    }
   }finally{$archive.Dispose()}
   if($seen.Count -ne $allowed.Count){throw 'The package is missing required service components.'}
   $version=& (Join-Path $payload 'pbsgui-engine.exe') --version
   if($LASTEXITCODE -ne 0 -or ($version -split '\s+')[1] -cne $Plan.version){throw 'Package engine version does not match the reviewed controller release.'}
   $options=$Plan.options
   if($Plan.upgrade){
    if(-not $options.name){throw 'Missing relay identity.'}
    $registration=Get-ItemProperty -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Services\pbsgui-engine'
    if($registration.ImagePath -notmatch '^"?(.+\\pbsgui-engine(?:-x86_64-pc-windows-msvc)?\.exe)"?\s+service\s+run\s*$'){throw 'Service registration changed before installation.'}
    $oldBinary=[IO.Path]::GetFullPath($Matches[1])
    if((Split-Path $oldBinary -Parent) -ine $options.install_directory -or (Get-FileHash -LiteralPath $oldBinary -Algorithm SHA256).Hash -cne $Plan.existing_sha){throw 'Installed relay changed before replacement.'}
    if(-not (Test-Path -LiteralPath (Join-Path $env:ProgramData 'pbsgui/managed-service.json'))){throw 'Managed service configuration is missing; no upgrade started.'}
    $config=Join-Path $env:ProgramData 'pbsgui'
    $enrollment=Get-Content -LiteralPath (Join-Path $config 'relay.json') -Raw | ConvertFrom-Json
    if($enrollment.agent_name -cne $options.name -or (Test-Path -LiteralPath (Join-Path $config 'service-enrollment.pending.json'))){throw 'The installed enrollment changed before replacement.'}
    # No enrollment, staging, access, PATH, firewall, uninstall or WIPE arguments.
    $parameters=@{InstallDirectory=$options.install_directory;Components='Service';NonInteractive=$true}
   }else{
    $enrollment=Join-Path $Folder 'enrollment.json'
    [IO.File]::WriteAllText($enrollment,($Plan.enrollment|ConvertTo-Json -Depth 5),(New-Object Text.UTF8Encoding($false)))
    $parameters=@{InstallDirectory=$options.install_directory;Components='Service';NonInteractive=$true;EnrollmentFile=$enrollment;ServiceStagingDirectory=$options.staging_directory;AddToPath=[bool]$options.add_to_path}
   }
   $log=& (Join-Path $payload 'Install-PBSGui.ps1') @parameters *>&1
   if($LASTEXITCODE -ne 0){throw 'Service installer failed. Review the installation on the target; its enrollment is retained for recovery.'}
   $service=Get-Service 'pbsgui-engine' -ErrorAction Stop
   if($service.Status -ne 'Running'){throw 'The installed backup service did not start.'}
   [pscustomobject]@{installed=$true;service_state=$service.Status.ToString();computer_name=$env:COMPUTERNAME;version=$Plan.version}
  }
  return $result
 }finally{
  if($session -and $temporary){try{Invoke-Command -Session $session -ArgumentList $temporary -ScriptBlock {param($Folder);$root=[IO.Path]::GetFullPath($Folder);$parent=[IO.Path]::GetFullPath($env:ProgramData).TrimEnd('\')+'\';if(-not $root.StartsWith($parent,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($root) -notmatch '^PBSGui-Remote-[a-f0-9]{32}$'){throw 'Unexpected temporary installation path.'};$item=Get-Item -LiteralPath $root -ErrorAction SilentlyContinue;if($item -and -not ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)){Remove-Item -LiteralPath $root -Recurse -Force}}|Out-Null}catch{}}
  if($session){Remove-PSSession -Session $session -ErrorAction SilentlyContinue}
  $credential=$null;if($secure){$secure.Dispose()}
 }
}
if(-not $LibraryOnly){
 [Console]::InputEncoding=New-Object Text.UTF8Encoding($false);[Console]::OutputEncoding=New-Object Text.UTF8Encoding($false)
 $env:PSModulePath="$PSHOME\Modules;$env:SystemRoot\System32\WindowsPowerShell\v1.0\Modules"
 try{$inputData=[Console]::In.ReadToEnd()|ConvertFrom-Json;$result=Invoke-RemoteServiceFlow $inputData;[Console]::Out.Write(($result|ConvertTo-Json -Depth 12 -Compress))}catch{[Console]::Out.Write((@{error=$_.Exception.Message}|ConvertTo-Json -Compress));exit 1}
}
