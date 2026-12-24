// A cursor into engine-owned output, shared by web and desktop viewers.
(() => {
  "use strict";
  window.JobRunLogs = {create(jobId, runId = null, options = {}) {
    let cursor = 0, pending = null, text = "", state = null, displayKey=null;
    return {
      get text() { return text; },
      get state() { return state; },
      read() {
        if (pending) return pending;
        pending = (async () => {
          for (let page = 0; page < 8; page++) {
            const view = await window.pbsgui.invoke("get_job_run_log", {jobId,runId,after:cursor});
            if (!view || !Array.isArray(view.entries) || view.job_id !== jobId || (runId && view.run_id !== runId)) throw new Error("The engine returned output for a different run. Refresh the job status.");
            runId = view.run_id || runId;
            const nextDisplay=JSON.stringify(options.all?{}:view.display||{});
            if(displayKey!==null&&displayKey!==nextDisplay){displayKey=nextDisplay;cursor=0;text="";continue;}
            displayKey=nextDisplay;
            if(view.purged){text="Detailed logs were purged. Run history and the result were retained.\n";state=view;break;}
            const display=options.all?{}:view.display||{};
            if (view.truncated) text += "[Earlier run output is no longer retained.]\n";
            for (const entry of view.entries) {
              if (entry.sequence <= cursor || typeof entry.line !== "string") continue;
              cursor = entry.sequence;
              const level=/^FAILED:|^error/i.test(entry.line)?"error":/^warning|^cancelled/i.test(entry.line)?"warning":entry.level||"info";
              const visible=entry.kind==="progress"?display.progress!==false:level==="error"?display.errors!==false:level==="warning"?display.warnings!==false:display.information!==false;
              if(visible)text += (display.timestamps===false?"":`[${new Date(entry.time * 1000).toLocaleTimeString()}] `)+entry.line+"\n";
            }
            if (!options.all && text.length > 512 * 1024) {
              const start = text.indexOf("\n",text.length - 512 * 1024);
              text = "[Earlier displayed output was trimmed.]\n" + text.slice(start + 1);
            }
            state = view;
            if (!view.has_more || view.unavailable) break;
          }
          return state;
        })().finally(() => { pending = null; });
        return pending;
      },
    };
  }};
})();
