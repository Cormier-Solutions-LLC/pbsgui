const{test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');const context={module:{exports:{}},window:{addEventListener(){}}};vm.runInNewContext(fs.readFileSync(require.resolve('../reports.js'),'utf8'),context);const{csvCell,csv}=context.module.exports;
test('CSV escapes formulas, quotes, delimiters and multiline results',()=>{for(const text of ['=cmd()',' +1','-4','@x','\tx'])assert.ok(csvCell(text).startsWith('"\''));assert.equal(csvCell('two,"three"\nfour'),'"two,""three""\nfour"');assert.equal(csv([[null,42],['safe','x']]),'"","42"\r\n"safe","x"');});

const {applyGrid}=require("../report-grid.js");
const columns = [
  {key:"job",type:"text",value:row=>row.job},
  {key:"outcome",type:"choice",value:row=>row.outcome},
  {key:"finished",type:"date",value:row=>row.finished},
  {key:"bytes",type:"number",value:row=>row.bytes}
];
const localTime=(day,hour=0)=>new Date(2026,11,day,hour).getTime()/1000;
const runs=[
  {job:"Orders 10",outcome:"success",finished:localTime(26,23),bytes:100},
  {job:"Orders 2",outcome:"success",finished:localTime(26),bytes:20},
  {job:"Inventory",outcome:"failed",finished:localTime(27,1),bytes:null}
];

test("report sorting uses numeric values and keeps unmeasured rows last",()=>{
  const titles=order=>applyGrid(runs,columns,new Map(),order).map(row=>row.job);
  assert.deepEqual(titles({key:"bytes",descending:false}),["Orders 2","Orders 10","Inventory"]);
  assert.deepEqual(titles({key:"bytes",descending:true}),["Orders 10","Orders 2","Inventory"]);
  assert.deepEqual(titles({key:"job",descending:false}),["Inventory","Orders 2","Orders 10"]);
  assert.equal(runs[0].bytes,100);
});

test("text, choice, inclusive dates and numeric filters combine",()=>{
  const filters=new Map([
    ["job",{query:"ORDERS"}],
    ["outcome",{query:"success"}],
    ["finished",{from:"2026-12-26",to:"2026-12-26",exact:true}],
    ["bytes",{from:"20",to:""}]
  ]);
  assert.deepEqual(applyGrid(runs,columns,filters,{key:"bytes"}).map(row=>row.bytes),[20,100]);
  filters.set("bytes",{from:"21",to:"100"});
  assert.deepEqual(applyGrid(runs,columns,filters).map(row=>row.bytes),[100]);
  filters.clear();
  filters.set("finished",{from:"2026-12-26",to:"2026-12-27"});
  assert.equal(applyGrid(runs,columns,filters).length,3);
});
