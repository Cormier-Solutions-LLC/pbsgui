# Exercise failure reporting without contacting a service or creating a backup.
function Test-OperationalRunnerFailure {
    $pwsh=[Environment]::ProcessPath
    $root=Join-Path $script:OperationalRepo ('artifacts/runner-self-check/' + [Guid]::NewGuid().ToString('N'))
    foreach ($profile in @('Package','LiveFiles','LiveSql')) {
        $directory=Join-Path $root $profile
        $result=Invoke-OperationalTool $pwsh @('-NoProfile','-File',(Join-Path $script:OperationalRepo 'scripts/Test-Operational.ps1'),'-Profile',$profile,'-OutputDirectory',$directory) -AllowFailure -TimeoutSeconds 30
        Assert-Operational ($result.ExitCode -eq 1) "Missing $profile inputs did not fail closed."
        $report=Get-Content -LiteralPath (Join-Path $directory 'results.json') -Raw | ConvertFrom-Json
        Assert-Operational ($report.status -eq 'failed' -and $report.failed -eq 1 -and $report.passed -eq 0) "Missing $profile inputs produced a false passing report."
        $xml=[xml](Get-Content -LiteralPath (Join-Path $directory 'junit.xml') -Raw)
        Assert-Operational ([int]$xml.testsuite.failures -eq 1) "JUnit did not record the $profile failure."
    }
    # Exercise the real runner/reporting in isolation from package lifecycle checks.
    # An all-PowerShell script can otherwise leave LASTEXITCODE null or stale in its caller.
    $fixture=Join-Path $root 'success-fixture/scripts'
    New-Item -ItemType Directory -Force (Join-Path $fixture 'operational') | Out-Null
    Copy-Item -LiteralPath (Join-Path $script:OperationalRepo 'scripts/Test-Operational.ps1') -Destination $fixture
    Copy-Item -LiteralPath (Join-Path $script:OperationalRepo 'scripts/operational/Common.ps1') -Destination (Join-Path $fixture 'operational')
    Set-Content -LiteralPath (Join-Path $fixture 'operational/Package.ps1') -Value 'function Test-OperationalPackage([string]$ArchivePath) { "Passing isolated runner fixture" }'
    $wrapper=Join-Path $root 'passing-wrapper.ps1'
    Set-Content -LiteralPath $wrapper -Value @'
param([string]$Seed)
$ErrorActionPreference='Stop'
if ($Seed -eq 'null') { Remove-Variable LASTEXITCODE -Scope Global -ErrorAction SilentlyContinue }
else { $global:LASTEXITCODE=[int]$Seed }
& "$PSScriptRoot/success-fixture/scripts/Test-Operational.ps1" -Profile Package -PackagePath fixture.zip -OutputDirectory "$PSScriptRoot/passing-$Seed"
if ($LASTEXITCODE -ne 0) { throw 'Passing runner did not explicitly return exit code zero.' }
exit $LASTEXITCODE
'@
    foreach ($seed in @('null','77')) {
        $result=Invoke-OperationalTool $pwsh @('-NoProfile','-File',$wrapper,'-Seed',$seed) -AllowFailure -TimeoutSeconds 30
        Assert-Operational ($result.ExitCode -eq 0) "Passing runner retained $seed LASTEXITCODE."
        $report=Get-Content -LiteralPath (Join-Path $root "passing-$seed/results.json") -Raw | ConvertFrom-Json
        Assert-Operational ($report.status -eq 'passed' -and $report.passed -eq 1 -and $report.failed -eq 0) 'Passing runner did not produce matching evidence.'
    }
    'Missing inputs fail closed; successful reports explicitly return zero with null or stale caller exit codes.'
}
