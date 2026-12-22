$ErrorActionPreference='Stop'
$repo=Split-Path $PSScriptRoot -Parent
$fixture=Join-Path ([IO.Path]::GetTempPath()) ('pbsgui-version-'+[guid]::NewGuid())
New-Item -ItemType Directory -Path $fixture | Out-Null
foreach($name in @('Cargo.toml','Cargo.lock','src-tauri/tauri.conf.json')) {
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
$before=[IO.File]::ReadAllText((Join-Path $fixture 'Cargo.lock'))
& "$PSScriptRoot/Set-ReleaseVersion.ps1" -RepositoryRoot $fixture -Version v0.4.0-cs.rc.21
& "$PSScriptRoot/Set-ReleaseVersion.ps1" -RepositoryRoot $fixture -Version 0.4.0-cs.rc.21
$after=[IO.File]::ReadAllText((Join-Path $fixture 'Cargo.lock'))
$localCount=[regex]::Matches($after,'(?m)^version = "0\.4\.0-cs\.rc\.21"').Count
if($localCount -ne 9){throw "Expected all nine local packages, got $localCount"}
if(($before -replace '0\.4\.0-cs\.rc\.20','<local>') -ne ($after -replace '0\.4\.0-cs\.rc\.21','<local>')){throw 'An unrelated lockfile entry changed.'}
if((Get-Content (Join-Path $fixture 'src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json).version -ne '0.4.0-cs.rc.21'){throw 'Tauri package version did not match.'}
Write-Host 'Release version stamping updated all workspace packages and remained idempotent.'
