[CmdletBinding()]
param([Parameter(Mandatory)][string]$Version, [string]$RepositoryRoot=(Split-Path $PSScriptRoot -Parent))
$ErrorActionPreference='Stop'
$releaseVersion=$Version -replace '^v',''
if ($releaseVersion -notmatch '^\d+\.\d+\.\d+(?:-[0-9A-Za-z]+(?:[.-][0-9A-Za-z]+)*)?$') {throw 'Enter a semantic release version, for example 0.4.0-cs.rc.20.'}
if($releaseVersion -match '-cs\.' -and $releaseVersion -notmatch '^0\.4\.0-cs\.rc\.[1-9][0-9]*$'){throw 'Release candidates use 0.4.0-cs.rc.N with one whole-number counter.'}
$displayVersion=$releaseVersion
if ($releaseVersion -match '^\d{4}\.\d{2}\.\d{2}(-\d{2}){3}$') {
    $utc=[DateTime]::ParseExact($releaseVersion,'yyyy.MM.dd-HH-mm-ss',[Globalization.CultureInfo]::InvariantCulture)
    $releaseVersion='{0}.{1}.{2}' -f $utc.Year,($utc.DayOfYear*100+$utc.Hour),($utc.Minute*100+$utc.Second)
}
$utf8=[Text.UTF8Encoding]::new($false)
$manifestPath=Join-Path $RepositoryRoot 'Cargo.toml'
$lockPath=Join-Path $RepositoryRoot 'Cargo.lock'
$tauriPath=Join-Path $RepositoryRoot 'src-tauri/tauri.conf.json'
$manifest=[IO.File]::ReadAllText($manifestPath)
$lock=[IO.File]::ReadAllText($lockPath)
# Match only the shared package version; third-party dependencies retain their versions.
$manifestPattern='(?m)(^version = ")[^"]+("\s*$)'
if ([regex]::Matches($manifest,$manifestPattern).Count -ne 1) {throw 'Expected one workspace package version.'}
$nextManifest=[regex]::Replace($manifest,$manifestPattern,{param($m) $m.Groups[1].Value+$releaseVersion+$m.Groups[2].Value})
$members=[regex]::Match($manifest,'(?ms)^members\s*=\s*\[(.*?)\]').Groups[1].Value
$names=@()
foreach($member in [regex]::Matches($members,'"([^"]+)"')) {
    $text=[IO.File]::ReadAllText((Join-Path $RepositoryRoot ($member.Groups[1].Value+'/Cargo.toml')))
    if($text -match '(?m)^version\.workspace\s*=\s*true') {$names += [regex]::Match($text,'(?m)^name\s*=\s*"([^"]+)"').Groups[1].Value}
}
if($names.Count -lt 1){throw 'No workspace packages found.'}
foreach($name in $names){
    $pattern='(?m)(^name = "'+[regex]::Escape($name)+'"\r?\nversion = ")[^"]+("\s*$)'
    if([regex]::Matches($lock,$pattern).Count -ne 1){throw "Expected exactly one local lock entry for $name."}
    $lock=[regex]::Replace($lock,$pattern,{param($m) $m.Groups[1].Value+$releaseVersion+$m.Groups[2].Value})
}
$tauri=[IO.File]::ReadAllText($tauriPath)
$tauri=[regex]::Replace($tauri,'("version"\s*:\s*")[^"]*"+',{param($m) $m.Groups[1].Value+$releaseVersion+'"'})
[IO.File]::WriteAllText($manifestPath,$nextManifest,$utf8)
[IO.File]::WriteAllText($lockPath,$lock,$utf8)
[IO.File]::WriteAllText($tauriPath,$tauri,$utf8)
$uiPath=Join-Path $RepositoryRoot 'ui/index.html'
$ui=[IO.File]::ReadAllText($uiPath)
$ui=[regex]::Replace($ui,'((?:src|href)="[A-Za-z0-9./_-]+\.(?:js|css))(?:\?v=[^"]*)?("+)',{param($m) $m.Groups[1].Value+'?v='+$displayVersion+$m.Groups[2].Value})
$ui=[regex]::Replace($ui,'(<meta name="pbsgui-ui-version" content=")[^"]*("+)',{param($m) $m.Groups[1].Value+$displayVersion+$m.Groups[2].Value})
[IO.File]::WriteAllText($uiPath,$ui,$utf8)
Write-Host "PBSGui package version: $displayVersion ($($names.Count) workspace packages)."
