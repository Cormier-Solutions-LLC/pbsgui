const {test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
function page(handler=async()=>[],role='admin'){
 const elements=new Map(),calls=[];
 function node(){const classes=new Set();return {dataset:{},style:{},children:[],textContent:'',innerHTML:'',classList:{add:x=>classes.add(x),remove:x=>classes.delete(x),toggle(x,on){on?classes.add(x):classes.delete(x);},contains:x=>classes.has(x)},setAttribute(){},append(...nodes){this.children.push(...nodes);},closest(){return null;}};}
 const el=id=>{if(!elements.has(id))elements.set(id,node());return elements.get(id);};
 el('run-button').dataset.jobRun='j';el('cancel-button').dataset.jobCancel='j';
 const context=vm.createContext({console,window:{addEventListener(){},JobActions:{confirmCancel:async()=>({retainIncomplete:true,keepFinishedStaged:true})},pbsgui:{user:{role},Channel:class{},invoke:async(name,args)=>{calls.push({name,args});return handler(name,args);}}},document:{getElementById:el,createElement:node,querySelectorAll:selector=>selector==='[data-job-run]'?[el('run-button')]:selector==='[data-job-cancel]'?[el('cancel-button')]:[]}});
 vm.runInContext(fs.readFileSync(require.resolve('../main.js'),'utf8'),context);vm.runInContext('loadJobs = async () => {};',context);
 return {el,context,calls,run:code=>vm.runInContext(code,context)};
}
test('a terminal failed result updates the title and releases running and cancel controls',()=>{
 const p=page(()=>new Promise(()=>{}));p.run('streamRun("Running: Nightly", "run_job", {id:"j"})');
 p.calls[0].args.onEvent.onmessage({reply:'finished',success:false,message:'SQL backup failed'});
 assert.equal(p.el('run-title').textContent,'Failed: Nightly');assert.equal(p.run('isJobRunning("j")'),false);assert.equal(p.el('run-stop').classList.contains('hidden'),true);assert.equal(p.el('run-button').textContent,'Run');
});
test('a terminal error also finishes a stream even without a subsequent finished event',()=>{
 const p=page(()=>new Promise(()=>{}));p.run('streamRun("Running: Nightly", "run_job", {id:"j"})');
 p.calls[0].args.onEvent.onmessage({reply:'error',message:'SQL connection failed'});
 assert.equal(p.el('run-title').textContent,'Failed: Nightly');assert.equal(p.run('isJobRunning("j")'),false);
});
test('a stale active-job poll cannot resurrect a run after its terminal result',async()=>{
 let resolve;const p=page(name=>name==='list_running'?new Promise(done=>{resolve=done;}):new Promise(()=>{}));
 p.run('streamRun("Running: Nightly", "run_job", {id:"j"})');const pending=p.context.pollRunning();
 p.calls[0].args.onEvent.onmessage({reply:'finished',success:false,message:'failed'});resolve([{job_id:'j',started:100,fraction:0,message:'old response'}]);await pending;
 assert.equal(p.run('isJobRunning("j")'),false);assert.equal(p.el('run-title').textContent,'Failed: Nightly');
});
test('a scheduled monitor reads the saved failure instead of assuming success when it stops',async()=>{
 const p=page();p.run('jobsCache=[{id:"j",name:"Nightly",last_run:200,last_status:"SQL backup failed"}]; engineRunning.set("j", {started:100,fraction:0,message:"working"}); monitorJob("j");');
 await p.context.pollRunning();assert.equal(p.el('run-title').textContent,'Failed: Nightly');assert.equal(p.run('[...runs.values()][0].success'),false);
});
test('scheduled jobs can be cancelled and stay cancelling until the engine confirms their result',async()=>{
 let active=true;const p=page(async name=>name==='list_running'?(active?[{job_id:'j',started:100,fraction:0,message:'working'}]:[]):'cancelling');
 p.run('jobsCache=[{id:"j",name:"Nightly",last_run:200,last_status:"cancelled by request"}];engineRunning.set("j",{started:100,fraction:0,message:"working"});');
 await p.context.cancelRunningJob('j');assert.ok(p.calls.some(call=>call.name==='cancel_job_with_options'&&call.args.id==='j'));assert.equal(p.el('cancel-button').disabled,true);assert.equal(p.el('cancel-button').textContent,'Cancelling…');
 active=false;await p.context.pollRunning();assert.equal(p.run('isJobRunning("j")'),false);assert.equal(p.el('cancel-button').classList.contains('hidden'),true);assert.equal(p.run('cancellationRequests.has("j")'),false);
});
test('Config and read-only users cannot issue cancellation through the UI',async()=>{
 for(const role of ['config','read_only']){const p=page(undefined,role);await p.context.cancelRunningJob('j');assert.equal(p.calls.length,0);}
});

test('a deferred backup is shown as deferred rather than completed',()=>{
 const p=page(()=>new Promise(()=>{}));p.run('streamRun("Running: Nightly", "run_job", {id:"j"})');
 p.calls[0].args.onEvent.onmessage({reply:'finished',success:false,message:'paused: application update installation is in progress'});
 assert.equal(p.el('run-title').textContent,'Deferred: Nightly');assert.equal(p.run('isJobRunning("j")'),false);
});


test('running polls never overlap while a prior engine request is pending',async()=>{
 let finish;const p=page(()=>new Promise(resolve=>finish=resolve));const first=p.context.pollRunning();await p.context.pollRunning();await p.context.pollRunning();assert.equal(p.calls.length,1);finish([]);await first;
});

test('a monitor displays retained engine logs and stops on its own terminal result',async()=>{
 const p=page();p.context.window.JobRunLogs={create(){return {text:'[time] SQL failed\\nFAILED: fixture SQL failure',read:async()=>({job_id:'j',run_id:'engine-one',started:100,running:false,success:false,status:'fixture SQL failure',has_more:false})}}};
 p.run('jobsCache=[{id:"j",name:"Nightly"}];engineRunning.set("j",{run_id:"engine-one",started:100,fraction:0,message:"starting"});monitorJob("j");');
 await new Promise(done=>setImmediate(done));assert.match(p.el('log').textContent,/SQL failed/);assert.equal(p.el('run-title').textContent,'Failed: Nightly');assert.equal(p.run('isJobRunning("j")'),false);
});

test('viewing an old completed log cannot hide a newer run of the same job',async()=>{
 const p=page();p.run('jobsCache=[{id:"j",name:"Nightly"}];engineRunning.set("j",{run_id:"new-run",started:200,fraction:0,message:"working"});runs.set("old-view",{runId:"old-view",jobId:"j",engineRunId:"old-run",title:"Running: Nightly",running:true,label:"done",fraction:0,logText:""});finishRun(runs.get("old-view"),false);');assert.equal(p.run('isJobRunning("j")'),true);
});

test('snapshot reads are deduplicated until completion and a new outcome requests fresh history',async()=>{
 let finish;const p=page(()=>new Promise(resolve=>finish=resolve));const job={id:'j',last_run:10,source:{type:'sql',databases:['Orders']}};
 const first=p.context.fetchJobHistory(job),second=p.context.fetchJobHistory(job);assert.equal(p.calls.length,1);assert.equal(first,second);finish([]);await first;
 p.context.fetchJobHistory({...job,last_run:20});assert.equal(p.calls.length,2);finish([]);
});

test("running status hides generic placeholders and retains a meaningful phase",()=>{const p=page();for(const text of ["starting...","Starting backup","running…",""]){assert.equal(p.context.progressMessage(text),"");}assert.equal(p.context.progressMessage("SQL staging Full backup of [ARGOSY_SITE]"),"SQL staging Full backup of [ARGOSY_SITE]");});

test('a committed pause finishes the current run as paused and releases its running controls',()=>{const p=page(()=>new Promise(()=>{}));p.run('streamRun("Running: Nightly", "run_job", {id:"j"})');p.calls[0].args.onEvent.onmessage({reply:'finished',success:false,message:'paused: ready for update; committed databases were preserved'});assert.equal(p.el('run-title').textContent,'Paused: Nightly');assert.equal(p.run('isJobRunning("j")'),false);assert.match(p.el('log').textContent,/PAUSED:/);});

test('declining cancellation sends no request and leaves the run active',async()=>{const p=page();p.context.window.JobActions.confirmCancel=async()=>null;p.run('engineRunning.set("j",{started:100,message:"working"});');await p.context.cancelRunningJob('j');assert.equal(p.calls.length,0);assert.equal(p.run('isJobRunning("j")'),true);});
test('heartbeat updates live status without appending an output line',()=>{const p=page(()=>new Promise(()=>{}));p.run('streamRun("Running: Nightly","run_job",{id:"j"})');const before=p.el('log').textContent;p.calls[0].args.onEvent.onmessage({reply:'heartbeat',fraction:.05,message:'SQL executing; elapsed 0h 07m 30s'});assert.equal(p.el('log').textContent,before);assert.match(p.el('progress-label').textContent,/0h 07m 30s/);});
