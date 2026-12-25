#requires -Version 7.0
# Fixture-only release layout checks. No installer or service is executed.
$ErrorActionPreference='Stop'
$repo=Split-Path $PSScriptRoot -Parent
$fixture=Join-Path $repo ('artifacts/release-channel-tests/'+[Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $fixture -Force | Out-Null
$version='0.4.0-cs.rc.36'
$tag="v$version"
$names=@("pbsgui_${version}_x64-setup.exe","pbsgui_${version}_x64-setup-online.exe","pbsgui-service_${version}_x64-setup.exe","pbsgui-windows-$tag-windows-x64.zip","pbsgui-service-$tag-windows-x64.zip")
foreach($name in $names){[IO.File]::WriteAllBytes((Join-Path $fixture $name),[byte[]](0,1,2,3,4,5))}
foreach($name in $names | Where-Object {$_ -like '*.zip'}){
    $hash=(Get-FileHash -LiteralPath (Join-Path $fixture $name) -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $name" | Set-Content -LiteralPath (Join-Path $fixture "$name.sha256") -Encoding ascii
}
$validate=Join-Path $PSScriptRoot 'Test-CsRelease.ps1'
& $validate -Version $version -DistributionDirectory $fixture -ArtifactsOnly
function Expect-Failure([scriptblock]$Action){$failed=$false;try{&$Action | Out-Null}catch{$failed=$true};if(-not $failed){throw 'An incomplete or conflicting release was accepted.'}}
$offline=Join-Path $fixture $names[0]
$saved=Join-Path $fixture 'saved-installer'
Move-Item -LiteralPath $offline -Destination $saved
Expect-Failure {& $validate -Version $version -DistributionDirectory $fixture -ArtifactsOnly}
Move-Item -LiteralPath $saved -Destination $offline
$wrong=Join-Path $fixture 'pbsgui_0.4.0_x64-setup.exe'
[IO.File]::WriteAllBytes($wrong,[byte[]](9,8,7))
Expect-Failure {& $validate -Version $version -DistributionDirectory $fixture -ArtifactsOnly}
Remove-Item -LiteralPath $wrong
[IO.File]::WriteAllBytes((Join-Path $fixture $names[3]),[byte[]](9,8,7))
Expect-Failure {& $validate -Version $version -DistributionDirectory $fixture -ArtifactsOnly}
Expect-Failure {& $validate -Version '0.4.0' -DistributionDirectory $fixture -ArtifactsOnly}
Expect-Failure {& $validate -Version $version -DistributionDirectory $fixture -ArtifactsOnly -CiBuild}
$ciVersion="$version-headless.12345.1-gabcdef0"
$ciFixture=Join-Path $fixture 'ci'
New-Item -ItemType Directory -Path $ciFixture -Force | Out-Null
$ciNames=@("pbsgui_${ciVersion}_x64-setup.exe","pbsgui_${ciVersion}_x64-setup-online.exe","pbsgui-service_${ciVersion}_x64-setup.exe","pbsgui-windows-v$ciVersion-windows-x64.zip","pbsgui-service-v$ciVersion-windows-x64.zip")
foreach($name in $ciNames){[IO.File]::WriteAllBytes((Join-Path $ciFixture $name),[byte[]](0,1,2,3,4,5))}
foreach($name in $ciNames | Where-Object {$_ -like '*.zip'}){
    $hash=(Get-FileHash -LiteralPath (Join-Path $ciFixture $name) -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $name" | Set-Content -LiteralPath (Join-Path $ciFixture "$name.sha256") -Encoding ascii
}
& $validate -Version $ciVersion -DistributionDirectory $ciFixture -ArtifactsOnly -CiBuild
Expect-Failure {& $validate -Version $ciVersion -DistributionDirectory $ciFixture -ArtifactsOnly}
Write-Output 'PASS missing offline asset, conflicting source name, corrupt archive and unqualified CS version rejection.'
Write-Output 'PASS complete CI package layout and explicit CI/release version separation.'
