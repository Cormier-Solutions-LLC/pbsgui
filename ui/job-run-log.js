// A cursor into engine-owned output, shared by web and desktop viewers.
(() => {
  "use strict";
  window.JobRunLogs = {create(jobId, runId = null) {
    let cursor = 0, pending = null, text = "", state = null;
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
            if (view.truncated) text += "[Earlier run output is no longer retained.]\n";
            for (const entry of view.entries) {
              if (entry.sequence <= cursor || typeof entry.line !== "string") continue;
              text += `[${new Date(entry.time * 1000).toLocaleTimeString()}] ${entry.line}\n`;
              cursor = entry.sequence;
            }
            if (text.length > 512 * 1024) {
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
