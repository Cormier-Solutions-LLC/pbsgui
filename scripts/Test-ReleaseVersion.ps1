$ErrorActionPreference='Stop'
$repo=Split-Path $PSScriptRoot -Parent
$fixture=Join-Path ([IO.Path]::GetTempPath()) ('pbsgui-version-'+[guid]::NewGuid())
New-Item -ItemType Directory -Path $fixture | Out-Null
foreach($name in @('Cargo.toml','Cargo.lock','src-tauri/tauri.conf.json','ui/index.html')) {
    $target=Join-Path $fixture $name
    New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
    Copy-Item -LiteralPath (Join-Path $repo $name) -Destination $target
}
$members=[regex]::Match([IO.File]::ReadAllText((Join-Path $repo 'Cargo.toml')),'(?ms)^members\s*=\s*\[(.*?)\]').Groups[1].Value
foreach($member in [regex]::Matches($members,'"([^"]+)"')) {
    $name=$member.Groups[1].Value+'/Cargo.toml';$target=Join-Path $fixture $name
    New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
    Copy-Item -LiteralPath (Join-Path $repo $name) -Destination $target
}
$originalVersion=[regex]::Match([IO.File]::ReadAllText((Join-Path $fixture 'Cargo.toml')),'(?m)^version = "([^"]+)"').Groups[1].Value
$before=[IO.File]::ReadAllText((Join-Path $fixture 'Cargo.lock'))
& "$PSScriptRoot/Set-ReleaseVersion.ps1" -RepositoryRoot $fixture -Version v0.4.0-cs.rc.999
& "$PSScriptRoot/Set-ReleaseVersion.ps1" -RepositoryRoot $fixture -Version 0.4.0-cs.rc.999
$after=[IO.File]::ReadAllText((Join-Path $fixture 'Cargo.lock'))
$localCount=[regex]::Matches($after,'(?m)^version = "0\.4\.0-cs\.rc\.999"').Count
if($localCount -ne 9){throw "Expected all nine local packages, got $localCount"}
if(($before -replace [regex]::Escape($originalVersion),'<local>') -ne ($after -replace '0\.4\.0-cs\.rc\.999','<local>')){throw 'An unrelated lockfile entry changed.'}
if((Get-Content (Join-Path $fixture 'src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json).version -ne '0.4.0-cs.rc.999'){throw 'Tauri package version did not match.'}
Write-Host 'Release version stamping updated all workspace packages and remained idempotent.'

$ui=[IO.File]::ReadAllText((Join-Path $fixture 'ui/index.html'))
foreach($match in [regex]::Matches($ui,'(?:src|href)="[A-Za-z0-9./_-]+\.(?:js|css)([^"]*)"')){if($match.Groups[1].Value -ne '?v=0.4.0-cs.rc.999'){throw 'UI asset cache key did not match the release.'}}
Write-Host 'Shared UI asset URLs carry the stamped release version.'

& "$PSScriptRoot/Set-ReleaseVersion.ps1" -RepositoryRoot $fixture -Version v2028.02.29-23-59-59
if ((Get-Content (Join-Path $fixture 'src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json).version -ne '2028.6023.5959') {
    throw 'Timestamp was not converted to a valid Tauri package version.'
}
if (![IO.File]::ReadAllText((Join-Path $fixture 'ui/index.html')).Contains('?v=2028.02.29-23-59-59')) {
    throw 'Public version lost timestamp precision.'
}
