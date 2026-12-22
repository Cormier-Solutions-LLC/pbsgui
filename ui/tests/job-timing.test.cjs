const{test}=require('node:test'),assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');const window={addEventListener(){}};vm.runInNewContext(fs.readFileSync(require.resolve('../job-timing.js'),'utf8'),{window,Date});const{job,phase,duration}=window.JobTiming;
test('job header distinguishes historical estimate from actual elapsed time',()=>{
 assert.equal(job({average_seconds:100,elapsed_seconds:30},true,5),'Job Estimation: History 0h 01m 40s / Actual: 0h 00m 35s');
 assert.equal(job({elapsed_seconds:5},true),'Job Estimation: History ∞ / Actual: 0h 00m 05s');
});
test('phase shows history, actual and unknown live estimate separately',()=>{
 assert.equal(phase({key:'upload',index:3,total:5,average_seconds:100,elapsed_seconds:20},true,3),'Phase 3/5: History 0h 01m 40s / Actual 0h 00m 23s / Live estimate ∞ / Remaining ∞');
});
test('phase live estimate uses elapsed time and progress without replacing history',()=>{
 assert.equal(phase({key:'backup',index:2,total:8,elapsed_seconds:195},true,0,.05),'Phase 2/8: History ∞ / Actual 0h 03m 15s / Live estimate 1h 05m 00s / Remaining ~1h 01m 45s');
 assert.match(phase({key:'backup',elapsed_seconds:200,average_seconds:999},true,0,.5),/History 0h 16m 39s.*Live estimate 0h 06m 40s.*Remaining ~0h 03m 20s/);
 for(const fraction of [0,null,NaN,-1,2])assert.match(phase({key:'backup',elapsed_seconds:200},true,0,fraction),/Live estimate ∞/);
 assert.match(phase({key:'backup',elapsed_seconds:200},true,0,1),/Remaining ~0h 00m 00s/);
});
test('finished measurements stay fixed and durations use hours minutes seconds',()=>{assert.match(job({average_seconds:40,elapsed_seconds:42},false,999),/Actual: 0h 00m 42s/);assert.equal(duration(3661),'1h 01m 01s');assert.equal(duration(null),'∞');});
