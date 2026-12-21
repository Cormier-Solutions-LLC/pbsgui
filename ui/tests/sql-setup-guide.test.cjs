const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs'),vm=require('node:vm'),path=require('node:path');
const context=vm.createContext({window:{}});
vm.runInContext(fs.readFileSync(require.resolve('../sql-setup-guide.js'),'utf8'),context);
const build=context.window.SqlSetupGuide.build;
const known={server:'AUSDBPROD01',port:1433,login:'sql-backup-user',savedId:'profile-id',replicas:[{server:'AUSDBPROD02',port:1433}],staging:{sql_path:'\\\\STAGING\\SqlBackups$',read_path:'D:\\SQL\\Backups',writer_identities:['propago\\AUSDBPROD01$','propago\\AUSDBPROD02$'],databases:['ARGOSY_SITE','ASPState'],log_backups:true}};
test('default instructions prefill known paths, identities, endpoints, databases and readiness scope',()=>{
 const steps=build(known),code=steps.map(s=>s.code||'').join('\n');
 assert.equal(steps.length,5);
 for(const expected of ["$stagingHost = 'STAGING'","$path = 'D:\\SQL\\Backups'","$shareName = 'SqlBackups$'","'propago\\AUSDBPROD01$'","'propago\\AUSDBPROD02$'","$server = 'AUSDBPROD02'","$databases = @('ARGOSY_SITE', 'ASPState')","$connectionId = 'profile-id'","--database 'ARGOSY_SITE' --database 'ASPState'","$parameters.LogBackups = $true","$parameters.LoginSid = Read-Host"])assert.ok(code.includes(expected),expected);
 assert.ok(steps.every(step=>step.title&&step.text));
 assert.match(code,/SetAccessRuleProtection\(\$true, \$false\)/);
 assert.match(code,/-ChangeAccess \$writers -EncryptData \$true/);
});
test('missing information prompts locally and discovery databases are never silently selected',()=>{
 const steps=build({view:{available_databases:['master','Orders']}}),code=steps.map(s=>s.code||'').join('\n');
 assert.match(steps[0].text,/No databases are selected/);
 for(const expected of ["$server = Read-Host", "$port = [int](Read-Host", "$path = Read-Host", "$writers = @((Read-Host", "$databases = @((Read-Host", "$connectionId = Read-Host"])assert.ok(code.includes(expected),expected);
 assert.doesNotMatch(code,/\$databases = @\('master'/);
});
test('existing login conflicts explain repair without offering new-account SQL or password changes',()=>{
 const steps=build({...known,view:{targets:[{server:'AUSDBPROD01',login_exists:true}]}}),all=steps.map(s=>s.text+'\n'+(s.code||'')).join('\n');
 assert.match(all,/already exists on AUSDBPROD01/);assert.match(all,/tick Repair metadata helpers/);
 assert.match(all,/does not add missing database grants or adopt/);
 assert.doesNotMatch(all,/New-PBSGuiSqlCredentialScript|DROP LOGIN|ALTER LOGIN|PASSWORD\s*=/i);
});
test('edits invalidate old preview blockers and stale targets',()=>{
 const steps=build({...known,stale:true,view:{targets:[{server:'OLDHOST',login_exists:true}]}});
 assert.match(steps[0].text,/form changed; preview again/);
 assert.doesNotMatch(JSON.stringify(steps),/OLDHOST|already exists on/);
});
test('Windows account mode prompts for missing identity and uses the Windows generator parameter',()=>{
 const code=build({...known,windowsMode:true}).map(s=>s.code||'').join('\n');
 assert.match(code,/\$login = Read-Host 'Existing dedicated Windows account/);
 assert.match(code,/\$parameters.WindowsAccount = \$login/);
 assert.doesNotMatch(code,/\$parameters.LoginSid/);
});
test('UNC subfolders require matching share root rather than exporting a mismatched folder',()=>{
 const code=build({...known,staging:{...known.staging,sql_path:'\\\\STAGING\\SqlBackups$\\nested'}}).map(s=>s.code||'').join('\n');
 assert.match(code,/\$shareRoot = Read-Host/);assert.match(code,/Join-Path \$shareRoot 'nested'/);assert.match(code,/do not match the local staging path/);
});
test('all generated PowerShell variants parse, including quote and interpolation characters',()=>{
 const directory=path.resolve(__dirname,'../../artifacts/sql-guide');fs.mkdirSync(directory,{recursive:true});
 const scenarios=[known,{}, {...known,windowsMode:true}, {...known,login:"back'up$(throw 'injected')",staging:{...known.staging,read_path:"D:\\SQL\\O'Brien",databases:["O'Brien",'$(throw 123)'],writer_identities:["DOMAIN\\O'Brien$"]}}, {...known,staging:{...known.staging,sql_path:'\\\\STAGING\\SqlBackups$\\nested'}}];
 scenarios.forEach((data,index)=>build(data).forEach((step,number)=>{if(step.code)fs.writeFileSync(path.join(directory,`${index}-${number}.ps1`),step.code);}));
 const {execFileSync}=require('node:child_process');
 const result=execFileSync('pwsh',['-NoProfile','-Command',"$ErrorActionPreference='Stop'; foreach($file in Get-ChildItem -LiteralPath '"+directory.replace(/'/g,"''")+"' -Filter '*.ps1') { $tokens=$null;$issues=$null;[Management.Automation.Language.Parser]::ParseFile($file.FullName,[ref]$tokens,[ref]$issues)|Out-Null;if($issues.Count){throw ($file.Name+': '+($issues.Message -join '; '))} };'Parsed'"],{encoding:'utf8'});
 assert.match(result,/Parsed/);
});
