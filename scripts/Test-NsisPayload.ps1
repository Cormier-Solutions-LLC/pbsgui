#requires -Version 7.0
[CmdletBinding()]
param([string]$MakeNsis,[string]$InstallerPath,[string]$RenderedScript)
# Verify the real installer, or its exact Tauri-rendered extraction block.
$ErrorActionPreference='Stop'
$repo=Split-Path $PSScriptRoot -Parent
if (-not $IsWindows) { throw 'NSIS extraction verification requires Windows.' }
$config=Get-Content -LiteralPath (Join-Path $repo 'src-tauri/engine-sidecar.conf.json') -Raw | ConvertFrom-Json
if ($InstallerPath) {
    $fixture=Join-Path $repo ('artifacts/nsis-installer/'+[Guid]::NewGuid().ToString('N'))
    $extracted=Join-Path $fixture 'payload'
    New-Item -ItemType Directory -Path $fixture -Force | Out-Null
    $installer=(Resolve-Path -LiteralPath $InstallerPath).Path
    if ([Diagnostics.FileVersionInfo]::GetVersionInfo($installer).Comments -ne 'PBSGui payload verification v1') { throw 'This installer does not support safe extraction-only verification; it was not launched.' }
    $principal=[Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
    if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Actual installer verification requires an elevated runner. Use its rendered script for an unelevated fixture.' }
    $process=Start-Process -FilePath $installer -ArgumentList @('/S',('/EXTRACTONLY="'+$extracted+'"')) -WindowStyle Hidden -PassThru
    if (-not $process.WaitForExit(120000)) { $process.Kill();throw 'Installer extraction-only verification timed out.' }
    if ($process.ExitCode -ne 0) { throw "Actual installer payload extraction failed (exit $($process.ExitCode))." }
    foreach ($resource in $config.bundle.resources.PSObject.Properties) {
        $source=Join-Path (Join-Path $repo 'src-tauri') $resource.Name
        $destination=Join-Path $extracted $resource.Value
        if (-not (Test-Path -LiteralPath $destination -PathType Leaf) -or (Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $destination).Hash) { throw "Installer payload is missing or changed: $($resource.Value)." }
    }
    foreach ($binary in $config.bundle.externalBin) {
        $source=Join-Path (Join-Path $repo 'src-tauri') ($binary+'-x86_64-pc-windows-msvc.exe')
        $destination=Join-Path $extracted ((Split-Path $binary -Leaf)+'.exe')
        if (-not (Test-Path -LiteralPath $destination -PathType Leaf) -or (Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $destination).Hash) { throw "Installer sidecar is missing or changed: $binary." }
    }
    Write-Output "Actual installer extracted all $($config.bundle.resources.PSObject.Properties.Name.Count) resources and $($config.bundle.externalBin.Count) sidecars with matching hashes; no services or installation settings changed."
    return
}
if (-not $MakeNsis) {
    $MakeNsis=Get-ChildItem -Path (Join-Path $env:LOCALAPPDATA 'tauri/NSIS-*/makensis.exe') -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
}
if (-not $MakeNsis -or -not (Test-Path -LiteralPath $MakeNsis)) { throw 'Pass -MakeNsis or build the Tauri installer first to download its NSIS compiler.' }
$fixture=Join-Path $repo ('artifacts/nsis-payload/'+[Guid]::NewGuid().ToString('N'))
$extracted=Join-Path $fixture 'extracted'
New-Item -ItemType Directory -Path $extracted -Force | Out-Null
function Nsis-String([string]$Value) { $Value.Replace('$','$$').Replace('"','$\"') }
if (-not $RenderedScript) { $RenderedScript=Join-Path $repo 'target/release/nsis/x64/installer.nsi' }
$rendered=Get-Content -LiteralPath $RenderedScript -Raw
$resourceBlock=[regex]::Match($rendered,'(?s); PBSGUI_PAYLOAD_RESOURCES_BEGIN\s*(.*?)\s*; PBSGUI_PAYLOAD_RESOURCES_END')
if (-not $resourceBlock.Success) { throw 'Bundle the installer first: its Tauri-rendered resource extraction block is required.' }
$extract=$resourceBlock.Groups[1].Value
if ($extract.Contains('{{')) { throw 'Tauri left an unexpanded expression in the installer extraction block.' }
$capture=[Collections.Generic.List[string]]::new()
foreach ($resource in $config.bundle.resources.PSObject.Properties) {
    $target=$resource.Value.Replace('/','\')
    $destination=Join-Path $extracted $target
    $capture.Add('CreateDirectory "'+(Nsis-String (Split-Path $destination -Parent))+'"')
    # SHFileOperation requires Windows separators; extraction targets above remain raw.
    $capture.Add('CopyFiles /SILENT "$PLUGINSDIR\payload\'+(Nsis-String $target.Replace('/','\'))+'" "'+(Nsis-String $destination)+'"')
}
$exe=Join-Path $fixture 'extract.exe'
$script=@'
Unicode true
RequestExecutionLevel user
SilentInstall silent
!include FileFunc.nsh
OutFile "__EXE__"
Section
 InitPluginsDir
 SetOutPath "$PLUGINSDIR\payload"
 SetOverwrite try
__EXTRACT__
__CAPTURE__
SectionEnd
'@
$script=$script.Replace('__EXE__',(Nsis-String $exe)).Replace('__EXTRACT__',$extract).Replace('__CAPTURE__',($capture -join "`r`n"))
$scriptPath=Join-Path $fixture 'extract.nsi'
Set-Content -LiteralPath $scriptPath -Value $script -Encoding utf8
& $MakeNsis /V2 $scriptPath
if ($LASTEXITCODE -ne 0) { throw 'NSIS payload fixture compilation failed.' }
$process=Start-Process -FilePath $exe -WindowStyle Hidden -Wait -PassThru
if ($process.ExitCode -ne 0) { throw "NSIS payload extraction failed (exit $($process.ExitCode))." }
foreach ($resource in $config.bundle.resources.PSObject.Properties) {
    $source=Join-Path (Join-Path $repo 'src-tauri') $resource.Name
    $destination=Join-Path $extracted $resource.Value
    if (-not (Test-Path -LiteralPath $destination -PathType Leaf)) { throw "NSIS did not extract $($resource.Value)." }
    if ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $destination).Hash) { throw "NSIS changed $($resource.Value)." }
}
Write-Output "NSIS extracted all $($config.bundle.resources.PSObject.Properties.Name.Count) resources with matching hashes, including nested SQL metadata files."
