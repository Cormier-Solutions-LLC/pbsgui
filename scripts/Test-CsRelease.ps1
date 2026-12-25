#requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^0\.4\.0-cs\.rc\.[1-9][0-9]*(?:-headless\.[1-9][0-9]*\.[1-9][0-9]*-g[a-f0-9]{7})?$')][string]$Version,
    [string]$DistributionDirectory,
    [switch]$ArtifactsOnly,
    [switch]$CiBuild
)
# Validate the original installer downloads and separate CS deployment packages.
$ErrorActionPreference='Stop'
if ($CiBuild.IsPresent -ne ($Version -match '-headless\.')) { throw 'CI package versions require -CiBuild; release validation requires a plain 0.4.0-cs.rc.N version.' }
$repo=Split-Path $PSScriptRoot -Parent
$dist=if($DistributionDirectory){[IO.Path]::GetFullPath($DistributionDirectory)}else{Join-Path $repo 'dist'}
$offline=Join-Path $dist "pbsgui_${Version}_x64-setup.exe"
$online=Join-Path $dist "pbsgui_${Version}_x64-setup-online.exe"
$service=Join-Path $dist "pbsgui-service_${Version}_x64-setup.exe"
$actual=@(Get-ChildItem -LiteralPath $dist -File)
$tag="v$Version"
$fullArchive=Join-Path $dist "pbsgui-windows-$tag-windows-x64.zip"
$serviceArchive=Join-Path $dist "pbsgui-service-$tag-windows-x64.zip"
$expected=@(
    [IO.Path]::GetFileName($offline)
    [IO.Path]::GetFileName($online)
    [IO.Path]::GetFileName($service)
    [IO.Path]::GetFileName($fullArchive)
    "$([IO.Path]::GetFileName($fullArchive)).sha256"
    [IO.Path]::GetFileName($serviceArchive)
    "$([IO.Path]::GetFileName($serviceArchive)).sha256"
)
if ($actual.Count -ne $expected.Count -or (Compare-Object $expected @($actual.Name))) { throw 'The release must include offline/online installers and the separate CS deployment packages.' }
foreach ($file in @($offline,$online,$service)) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing release installer: $file" }
}
foreach($archive in @($fullArchive,$serviceArchive)) {
    $record=(Get-Content -LiteralPath "$archive.sha256" -Raw).Trim() -split '\s+'
    if($record.Count -ne 2 -or $record[1].TrimStart('*') -cne [IO.Path]::GetFileName($archive) -or $record[0] -notmatch '^[a-fA-F0-9]{64}$' -or (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ine $record[0]) {throw "Invalid release package checksum: $archive"}
}
if($ArtifactsOnly){Write-Output 'PASS original offline/online installers, CS deployment layout and bound archive checksums.';return}
# The real installer is exercised by the same extraction path used by updates,
# CLI downloads and remote installation, then by the native HTTPS/ACL lifecycle.
foreach($package in @($offline,$online,$fullArchive,$serviceArchive)) {
    pwsh -NoProfile -File (Join-Path $PSScriptRoot 'Test-Operational.ps1') -Profile Package -PackagePath $package -OutputDirectory (Join-Path $repo ('artifacts/operational/release-'+[IO.Path]::GetFileNameWithoutExtension($package)))
    if ($LASTEXITCODE -ne 0) { throw "Release package lifecycle failed: $package" }
}
# Refuse corrupted downloads before executing extraction mode.
$rejected=$false
try { & (Join-Path $PSScriptRoot 'Expand-PBSGuiInstaller.ps1') -Installer $online -Sha256 ('0'*64) -Archive (Join-Path $dist 'must-not-exist.zip') }
catch { $rejected=$_.Exception.Message -like '*checksum verification failed*' }
if (-not $rejected -or (Test-Path -LiteralPath (Join-Path $dist 'must-not-exist.zip'))) { throw 'Corrupt installer was not rejected before extraction.' }
Write-Output 'Offline/online installers and CS packages validated; checksum rejection, HTTPS and service lifecycle passed.'
