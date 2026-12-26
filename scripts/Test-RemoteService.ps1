#requires -Version 7.0
# Remoting and remote scripts are mocked. No server, service, credential store or firewall is changed.
$ErrorActionPreference='Stop'
. "$PSScriptRoot/Remote-PBSGuiService.ps1" -LibraryOnly
function Assert($Condition,$Message){if(-not $Condition){throw $Message}}
function Expect-Failure([scriptblock]$Action,[string]$Pattern){try{& $Action;throw 'Expected failure'}catch{if($_.Exception.Message -notmatch $Pattern){throw}}}
$script:events=[Collections.Generic.List[string]]::new();$script:seenArguments=$null
function New-PSSessionOption {param($OpenTimeout,$OperationTimeout);[pscustomobject]@{OpenTimeout=$OpenTimeout}}
function New-PSSession {param($ComputerName,$Port,$Credential,$Authentication,$SessionOption,[switch]$UseSSL,$ErrorAction);$script:seenArguments=$PSBoundParameters;$script:events.Add('connect');[pscustomobject]@{Id=1}}
function Remove-PSSession {param($Session,$ErrorAction);$script:events.Add('close')}
function Copy-Item {param($LiteralPath,$Destination,$ToSession,$ErrorAction);$script:events.Add('copy')}
function Invoke-Command {
 param($Session,$ScriptBlock,$ArgumentList)
 if($ScriptBlock.ToString().Contains('$identity=')){$script:events.Add('inspect');return [pscustomobject]@{computer_name='DB01';machine_id=$script:machine;identity='EXAMPLE\admin';options=$script:options;existing_sha=$script:existingHash}}
 if($ScriptBlock.ToString().Contains('[IO.Directory]::CreateDirectory')){$script:events.Add('create-private-temp');return 'C:\ProgramData\PBSGui-Remote-0123456789abcdef0123456789abcdef'}
 if($ArgumentList.Count -eq 2){$script:seenPlan=$ArgumentList[1];$script:events.Add('install');Assert ($ArgumentList[1].PSObject.Properties.Name -notcontains 'target') 'One-time credentials were forwarded to the installation script';return [pscustomobject]@{installed=$true;version='0.4.0-cs.rc.30'}}
 $script:events.Add('clean-private-temp')
}
$script:machine='reviewed-machine'
$script:options=[pscustomobject]@{name='DB01';controller='manager:8317';install_directory='C:\Program Files\PBSGui';staging_directory='D:\PBSGuiSqlStaging';add_to_path=$false;writer_identities=@()}
function New-RemoteFixture($Action){[pscustomobject]@{action=$Action;target=[pscustomobject]@{server='db01.example.test';port=5986;kerberos=$false;credentials=[pscustomobject]@{username='EXAMPLE\admin';password='Fixture-Only-Password'}};options=$script:options;confirmed=$true;machine_id='reviewed-machine';computer_name='DB01';package='C:\fixture\package.zip';sha256=('a'*64);version='0.4.0-cs.rc.30';enrollment=[pscustomobject]@{agent_name='DB01';token='fixture-only-token'}}}
$preview=New-RemoteFixture preview;$result=Invoke-RemoteServiceFlow $preview
Assert (($script:events -join ',') -eq 'connect,inspect,close') 'Preview performed a remote mutation'
Assert ($script:seenArguments.UseSSL -and $script:seenArguments.Authentication -eq 'Negotiate') 'HTTPS was not enforced'
$script:events.Clear();$domain=New-RemoteFixture preview;$domain.target.kerberos=$true;$domain.target.port=5985;Invoke-RemoteServiceFlow $domain|Out-Null
Assert (-not $script:seenArguments.UseSSL -and $script:seenArguments.Authentication -eq 'Kerberos') 'Domain mode did not require Kerberos'
$script:events.Clear();$install=New-RemoteFixture install;Invoke-RemoteServiceFlow $install|Out-Null
Assert (($script:events -join ',') -eq 'connect,inspect,create-private-temp,copy,install,clean-private-temp,close') 'Install order or cleanup was incorrect'
$script:events.Clear();$script:machine='changed-machine';Expect-Failure {Invoke-RemoteServiceFlow (New-RemoteFixture install)} 'machine changed'
Assert (($script:events -join ',') -eq 'connect,inspect,close') 'Changed target was mutated'
$script:machine='reviewed-machine';$script:events.Clear();$unconfirmed=New-RemoteFixture install;$unconfirmed.confirmed=$false;Expect-Failure {Invoke-RemoteServiceFlow $unconfirmed} 'confirmed'
Assert (-not ($script:events -contains 'copy')) 'An unconfirmed install copied files'
$script:events.Clear();$unsafe=New-RemoteFixture preview;$unsafe.target.server='db01; whoami';Expect-Failure {Invoke-RemoteServiceFlow $unsafe} 'hostname'
Assert ($script:events.Count -eq 0) 'Unsafe host reached remoting'
$unsafe=New-RemoteFixture preview;$unsafe.target.kerberos=$true;$unsafe.target.server='192.0.2.20';Expect-Failure {Invoke-RemoteServiceFlow $unsafe} 'DNS name'
Write-Output 'Passed 7 remote deployment scenarios: read-only preview, HTTPS, Kerberos, confirmed install, changed identity, missing confirmation and hostile target; no real remoting or installation.'


$script:events.Clear();$script:existingHash='A'*64
$upgrade=New-RemoteFixture install
$upgrade.target | Add-Member -NotePropertyName upgrade_agent -NotePropertyValue 'DB01'
$upgrade | Add-Member -NotePropertyName existing_sha -NotePropertyValue $script:existingHash
Invoke-RemoteServiceFlow $upgrade|Out-Null
Assert $script:seenPlan.upgrade 'Upgrade did not use the existing-service path'
Assert ($null -eq $script:seenPlan.enrollment) 'An upgrade forwarded a replacement enrollment'
Assert (($script:events -join ',') -eq 'connect,inspect,create-private-temp,copy,install,clean-private-temp,close') 'Upgrade order was incorrect'
$script:events.Clear();$upgrade.existing_sha='B'*64
Expect-Failure {Invoke-RemoteServiceFlow $upgrade} 'installation changed'
Assert (($script:events -join ',') -eq 'connect,inspect,close') 'Changed existing service received replacement files'
Write-Output 'Passed existing-service upgrade and changed-binary rejection; no new enrollment or actual remote installation.'

# Assert the real preflight expressions, including Windows default read/execute ACEs.
foreach ($inspection in @($RemoteInspection, $RemoteUpgradeInspection)) {
    $assignment = $inspection.Ast.Find({
        param($node)
        $node -is [System.Management.Automation.Language.AssignmentStatementAst] -and
        $node.Left.Extent.Text -eq '$writes'
    }, $true)
    Assert ($null -ne $assignment) 'Inspection mutation-rights mask was not found'
    $mask = & ([scriptblock]::Create($assignment.Extent.Text + '; $writes'))
    foreach ($rights in @('Read','ReadAndExecute','ReadPermissions','Synchronize','ListDirectory')) {
        Assert (([int][Security.AccessControl.FileSystemRights]$rights -band $mask) -eq 0) ('Read-only rights were classified as write access: {0}' -f $rights)
    }
    foreach ($rights in @('WriteData','AppendData','WriteExtendedAttributes','WriteAttributes','Delete','DeleteSubdirectoriesAndFiles','ChangePermissions','TakeOwnership','Modify','FullControl')) {
        Assert (([int][Security.AccessControl.FileSystemRights]$rights -band $mask) -ne 0) ('Mutation rights were missed: {0}' -f $rights)
    }
    Assert (($mask -band 0x40000000) -ne 0) 'Generic write was missed'
    Assert (($mask -band 0x10000000) -ne 0) 'Generic all was missed'
}
Write-Output 'Passed read-only versus mutation ACL mask checks in both inspection modes.'
