const {test}=require('node:test');
const assert=require('node:assert/strict');
const fs=require('node:fs'),vm=require('node:vm');
const context=vm.createContext({window:{}});
vm.runInContext(fs.readFileSync(require.resolve('../sql-setup-guide.js'),'utf8'),context);
const build=context.window.SqlSetupGuide.build;
const checks = [
  {section:"endpoints",host:"DB01:1433",status:"ok",detail:"Authenticated"},
  {section:"login",host:"DB01:1433",status:"ok",detail:"Permissions verified"},
  {section:"databases",host:"DB01:1433",status:"ok",detail:"BACKUP DATABASE"},
  {section:"staging",host:"STAGING",status:"ok",detail:"Folder verified"},
];

test("the five rows verify backup readiness and keep PowerShell hidden when checks pass",()=>{
  const result = build({view:{checks},ready:true});
  assert.equal(result.length,5);
  assert.equal(result.at(-1).checks[0].status,"ok");
  assert.ok(result.every(step=>step.checks.every(check=>!check.code)));
});

test("only an actual staging failure generates a repair script on the affected host",()=>{
  const staging = {sql_path:"\\\\STAGING\\PBSGuiSqlStaging$\\db",read_path:"D:\\stage\\db",writer_identities:["DOMAIN\\SQL01$"]};
  const failed = [{...checks[1],status:"fail"}, {...checks[3],status:"fail",relay_agent:"staging"}];
  const result = build({view:{checks:failed},staging,ready:true});
  assert.equal(result[1].checks[0].code,undefined);
  const check = result[3].checks[0];
  assert.equal(check.relay_agent,"staging");
  assert.ok(check.code.includes("$stagingHost = 'STAGING'"));
  assert.ok(check.code.includes("$shareRoot = Read-Host"));
  assert.ok(check.code.includes("DOMAIN"));
  assert.equal(result[4].checks[0].status,"fail");
});

test("an unverified or changed form has no repair scripts",()=>{
  const result = build({verifying:true});
  assert.equal(result.at(-1).checks[0].status,"pending");
  assert.ok(result.every(step=>step.checks.every(check=>!check.code)));
});
