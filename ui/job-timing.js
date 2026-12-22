(()=>{
 "use strict";
 function duration(value){if(!Number.isFinite(value))return "∞";const n=Math.max(0,Math.round(value));return `${Math.floor(n/3600)}h ${String(Math.floor(n%3600/60)).padStart(2,"0")}m ${String(n%60).padStart(2,"0")}s`;}
 function job(timing,running,delta=0){return `Job Estimation: ${duration(timing?.average_seconds)} / Actual: ${duration(Number.isFinite(timing?.elapsed_seconds)?timing.elapsed_seconds+(running?Math.max(0,delta):0):null)}`;}
 function phase(phase,running,delta=0){if(!phase?.key)return '';return `Phase ${phase.index??'?'}/${phase.total||'?'}: Estimation ${duration(phase.average_seconds)} / Actual ${duration(Number.isFinite(phase.elapsed_seconds)?phase.elapsed_seconds+(running?Math.max(0,delta):0):null)}`;}
 function lines(timing,running,delta=0,current=null){if(!timing||!Number.isFinite(timing.elapsed_seconds))return [];return [phase(current,running,delta)].filter(Boolean);}
 window.JobTiming={duration,job,phase,lines,render(node,run){if(!node)return;node.replaceChildren();const delta=run.timingReceived?Math.max(0,(Date.now()-run.timingReceived)/1000):0,visible=run.display?.timing!==false;const values=visible?lines(run.timing,run.running,delta,run.phase):[];node.classList.toggle("hidden",!values.length);for(const text of values){const item=document.createElement("span");item.textContent=text;item.title=run.phase?.name||text;node.append(item);}const summary=document.getElementById('run-job-estimation');if(summary){summary.hidden=!visible;summary.textContent=job(run.timing,run.running,delta);summary.title='Estimated total from successful comparable runs; actual elapsed time. ∞ means no comparable measurement.';}}};
 window.addEventListener("DOMContentLoaded",()=>{setInterval(()=>{if(typeof renderSelectedRunTiming==='function')renderSelectedRunTiming();},1000);});
 if(typeof module!=="undefined")module.exports={duration,job,phase,lines};
})();
