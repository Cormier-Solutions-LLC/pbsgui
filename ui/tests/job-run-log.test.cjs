const {test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
function reader(handler){const calls=[],window={pbsgui:{invoke:async(command,args)=>{calls.push({command,args});return handler(args,calls.length);}}};vm.runInNewContext(fs.readFileSync(require.resolve('../job-run-log.js'),'utf8'),{window,Date});return {log:window.JobRunLogs.create('j','run-one'),calls};}
const view=(entries=[],extra={})=>({job_id:'j',run_id:'run-one',started:1,running:true,entries,has_more:false,...extra});
const entry=(sequence,line)=>({sequence,time:1,line});
test('engine output follows cursors and de-duplicates replies across refreshes',async()=>{
 const p=reader((args)=>args.after===0?view([entry(1,'SQL backup started')]):view([entry(1,'SQL backup started'),entry(2,'uploading')]));
 await p.log.read();await p.log.read();assert.equal(p.calls[1].args.after,1);assert.equal(p.log.text.match(/SQL backup started/g).length,1);assert.match(p.log.text,/uploading/);
});
test('overlapping viewers share one pending read instead of filling request slots',async()=>{
 let finish;const p=reader(()=>new Promise(resolve=>finish=resolve));const first=p.log.read(),second=p.log.read();assert.equal(first,second);assert.equal(p.calls.length,1);finish(view());await first;
});
test('retained output pages through a backlog before reporting completion',async()=>{
 const p=reader((args)=>args.after===0?view([entry(30,'retained output')],{truncated:true,has_more:true}):view([entry(31,'CANCELLED: cancelled')],{running:false,status:'cancelled',success:false}));
 const state=await p.log.read();assert.equal(p.calls.length,2);assert.equal(p.calls[1].args.after,30);assert.equal(state.running,false);assert.match(p.log.text,/Earlier run output/);assert.match(p.log.text,/CANCELLED:/);
});
test('an unrelated run cannot overwrite the selected run and failed reads can retry',async()=>{
 const p=reader((_args,count)=>count===1?view([entry(1,'unrelated')],{run_id:'other'}):view([entry(1,'correct run')]));
 await assert.rejects(p.log.read(),/different run/);assert.equal(p.log.text,'');await p.log.read();assert.match(p.log.text,/correct run/);
});

test('display filters advance the cursor and changing them rebuilds from retained engine output',async()=>{
 let display={information:false,progress:false,warnings:true,errors:true,timestamps:false};
 const entries=[{...entry(1,'hidden information'),level:'info'}, {...entry(2,'hidden progress'),kind:'progress'}, {...entry(3,'WARNING: keep warning'),level:'warning'}, {...entry(4,'FAILED: keep failure'),level:'error'}];
 const p=reader(()=>view(entries,{display}));await p.log.read();assert.equal(p.calls[0].args.after,0);assert.doesNotMatch(p.log.text,/hidden/);assert.match(p.log.text,/WARNING: keep warning/);assert.match(p.log.text,/FAILED: keep failure/);assert.doesNotMatch(p.log.text,/\[/);
 display={...display,information:true,progress:true};await p.log.read();assert.equal(p.calls.at(-1).args.after,0);assert.match(p.log.text,/hidden information/);assert.match(p.log.text,/hidden progress/);assert.equal(p.log.text.match(/keep failure/g).length,1);
});
test('purging details clears a previously displayed buffer and retains the recorded outcome',async()=>{
 const p=reader((_args,count)=>count===1?view([entry(1,'sensitive old detail')]):view([],{purged:true,running:false,status:'SQL backup failed',success:false,timing:{elapsed_seconds:42}}));
 await p.log.read();const state=await p.log.read();assert.doesNotMatch(p.log.text,/sensitive/);assert.match(p.log.text,/Detailed logs were purged/);assert.equal(state.status,'SQL backup failed');assert.equal(state.timing.elapsed_seconds,42);
});

test('a raw download ignores display filters and includes all retained pages',async()=>{let cursor=0;const window={pbsgui:{invoke:async(_command,args)=>{cursor=args.after;return view([{...entry(args.after+1,'raw information'),level:'info'}],{display:{information:false},has_more:args.after<2});}}};vm.runInNewContext(fs.readFileSync(require.resolve('../job-run-log.js'),'utf8'),{window,Date});const log=window.JobRunLogs.create('j','run-one',{all:true});await log.read();assert.equal(cursor,2);assert.equal(log.text.match(/raw information/g).length,3);});
