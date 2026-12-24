#requires -Version 5.1
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Installer,
    [Parameter(Mandatory)][ValidatePattern('^[a-f0-9]{64}$')][string]$Sha256,
    [Parameter(Mandatory)][string]$Archive
)
# Internal transport only. Release downloads contain the two EXE installers.
$ErrorActionPreference='Stop'
$installerPath=(Get-Item -LiteralPath $Installer).FullName
$archivePath=[IO.Path]::GetFullPath($Archive)
$root=[IO.Path]::GetDirectoryName($installerPath).TrimEnd('\')+'\'
if (-not $archivePath.StartsWith($root,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetExtension($archivePath) -ne '.zip') { throw 'Payload archive must stay inside the protected update directory.' }
if ((Get-FileHash -LiteralPath $installerPath -Algorithm SHA256).Hash -ine $Sha256) { throw 'Installer checksum verification failed; nothing was executed.' }
if ([Diagnostics.FileVersionInfo]::GetVersionInfo($installerPath).Comments -ne 'PBSGui payload verification v1') { throw 'Installer does not support safe extraction-only mode; nothing was executed.' }
$payload=Join-Path $root ('extract-'+[Guid]::NewGuid().ToString('N'))
if (Test-Path -LiteralPath $payload) { throw 'Extraction directory already exists.' }
try {
    $process=Start-Process -FilePath $installerPath -ArgumentList @('/S',('/EXTRACTONLY="'+$payload+'"')) -WindowStyle Hidden -PassThru
    if (-not $process.WaitForExit(120000)) { $process.Kill();$process.WaitForExit();throw 'Installer extraction timed out.' }
    if ($process.ExitCode -ne 0) { throw "Installer extraction failed (exit $($process.ExitCode))." }
    $files=@(Get-ChildItem -LiteralPath $payload -Recurse -Force)
    if ($files.Count -gt 128 -or @($files | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint }).Count) { throw 'Unsafe extracted payload.' }
    $allowed=@('pbsgui.exe','pbsgui-engine.exe','pbsgui-web.exe','pbsgui-config.exe','pbsgui-cli.exe','Install-PBSGui.ps1','PBSGui.Installer.psm1','Manage-PBSGui.ps1','PBSGui.Maintenance.psm1','Verify-WebViewInstaller.ps1','INSTALLATION.md','SECURITY-VALIDATION.md','SERVER-CORE.md','CLI.md','LICENSE','LOCAL-ACCOUNTS.md','SQL-CREDENTIALS.md','SERVICE.md','CONFIGURATION-BACKUP.md','UPDATES.md','New-PBSGuiSqlCredentialScript.ps1','sql-metadata\metadata-state.sql','sql-metadata\metadata-backup.sql','sql-metadata\metadata-topology.sql')
    $length=0L
    foreach ($file in $files | Where-Object { -not $_.PSIsContainer }) {
        $relative=$file.FullName.Substring($payload.Length+1)
        if ($relative -cnotin $allowed) { throw "Unexpected installer payload file: $relative" }
        $length+=$file.Length
        if ($length -gt 1073741824) { throw 'Extracted payload exceeds its size limit.' }
    }
    foreach ($name in @('pbsgui-engine.exe','pbsgui-web.exe','pbsgui-config.exe','pbsgui-cli.exe','Install-PBSGui.ps1','PBSGui.Installer.psm1','Manage-PBSGui.ps1','PBSGui.Maintenance.psm1')) {
        if (-not (Test-Path -LiteralPath (Join-Path $payload $name) -PathType Leaf)) { throw "Required installer payload missing: $name" }
    }
    if (Test-Path -LiteralPath $archivePath) {
        if ((Get-Item -LiteralPath $archivePath -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Payload archive is a reparse point.' }
        Remove-Item -LiteralPath $archivePath -Force
    }
    Compress-Archive -Path (Join-Path $payload '*') -DestinationPath $archivePath -CompressionLevel NoCompression
} finally {
    # Delete only this newly created UUID directory under the validated update root.
    $resolved=[IO.Path]::GetFullPath($payload)
    $cleanupItems=@(Get-Item -LiteralPath $resolved -Force -ErrorAction SilentlyContinue)
    $cleanupItems+=@(Get-ChildItem -LiteralPath $resolved -Recurse -Force -ErrorAction SilentlyContinue)
    if ($cleanupItems.Count -and $resolved.StartsWith($root,[StringComparison]::OrdinalIgnoreCase) -and [IO.Path]::GetFileName($resolved) -match '^extract-[a-f0-9]{32}$' -and -not @($cleanupItems | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint }).Count) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
