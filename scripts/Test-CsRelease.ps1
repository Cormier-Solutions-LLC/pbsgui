#requires -Version 7.0
[CmdletBinding()]
param([Parameter(Mandatory)][ValidatePattern('^[a-zA-Z0-9._-]+$')][string]$Version)
# FORK ONLY. ZIPs below are private validation fixtures, never release assets.
$ErrorActionPreference='Stop'
$repo=Split-Path $PSScriptRoot -Parent
$dist=Join-Path $repo 'dist'
$online=Join-Path $dist "pbsgui_${Version}_x64-setup-online.exe"
$service=Join-Path $dist "pbsgui-service_${Version}_x64-setup.exe"
$actual=@(Get-ChildItem -LiteralPath $dist -File)
$expected=@([IO.Path]::GetFileName($online),[IO.Path]::GetFileName($service))
if ($actual.Count -ne 2 -or (Compare-Object $expected @($actual.Name))) { throw 'The fork must build exactly the online and service EXE assets.' }
foreach ($file in @($online,$service)) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing release installer: $file" }
}
# The real installer is exercised by the same extraction path used by updates,
# CLI downloads and remote installation, then by the native HTTPS/ACL lifecycle.
pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Test-Operational.ps1') -Profile Package -PackagePath $online -OutputDirectory (Join-Path $repo 'artifacts/operational/online-installer')
if ($LASTEXITCODE -ne 0) { throw 'Online installer native lifecycle failed.' }
$fixture=Join-Path $repo 'artifacts/operational/service-transport'
New-Item -ItemType Directory -Path $fixture -Force | Out-Null
$payload=Join-Path $dist "pbsgui-service-v$Version-windows-x64"
if (-not (Test-Path -LiteralPath $payload)) { $payload=Join-Path $dist "pbsgui-service-$Version-windows-x64" }
$archive=Join-Path $fixture "pbsgui-service-$Version-windows-x64.zip"
Compress-Archive -Path (Join-Path $payload '*') -DestinationPath $archive
$sha=(Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
"$sha  $([IO.Path]::GetFileName($archive))" | Set-Content -LiteralPath "$archive.sha256" -Encoding ascii
pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Test-Operational.ps1') -Profile Package -PackagePath $archive -OutputDirectory (Join-Path $repo 'artifacts/operational/service-installer')
if ($LASTEXITCODE -ne 0) { throw 'Service payload native lifecycle failed.' }
# Refuse corrupted downloads before executing extraction mode.
$negative=Join-Path $fixture 'must-not-exist.zip'
$rejected=$false
try { & (Join-Path $PSScriptRoot 'Expand-PBSGuiInstaller.ps1') -Installer $online -Sha256 ('0'*64) -Archive (Join-Path $dist 'must-not-exist.zip') }
catch { $rejected=$_.Exception.Message -like '*checksum verification failed*' }
if (-not $rejected -or (Test-Path -LiteralPath (Join-Path $dist 'must-not-exist.zip'))) { throw 'Corrupt installer was not rejected before extraction.' }
Write-Output 'Exactly two EXEs built; installer extraction, checksum rejection, HTTPS and service payload lifecycle passed.'
