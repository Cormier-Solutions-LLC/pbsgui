(()=>{
  "use strict";const $=id=>document.getElementById(id);let job=null,review=null,generation=0,busy=false;
  window.addEventListener("DOMContentLoaded",()=>{
    const panel=document.createElement("section");panel.id="job-reset";panel.className="hidden";
    panel.innerHTML=`<h2>Reset backups to day 0</h2><p id="job-reset-target"></p><p>This clears this job's local backup tracking and requires a fresh full backup on its next run. Existing PBS snapshots, destination backup files, staged backup payloads, run history and detailed logs are preserved. Original tracking records are archived for recovery.</p><div id="job-reset-preview"></div><button id="job-reset-review" type="button">Refresh preview</button><form id="job-reset-form"><label>Type CONFIRM to reset this job<input id="job-reset-confirm" autocomplete="off" spellcheck="false" required></label></form><p id="job-reset-status" role="status" aria-live="polite"></p><footer id="job-reset-actions" class="settings-editor-footer"><button id="job-reset-cancel" type="button">Cancel</button><button id="job-reset-apply" type="button" disabled>Reset backups to day 0</button></footer>`;
    document.body.append(panel);
    function buttons(){$("job-reset-confirm").disabled=busy;$("job-reset-review").disabled=busy;$("job-reset-apply").disabled=busy||!review||$("job-reset-confirm").value!=="CONFIRM";}
    function clear(){review=null;generation++;$("job-reset-confirm").value="";$("job-reset-preview").replaceChildren();buttons();}
    async function preview(){if(busy||!job)return;clear();const current=generation,id=job.id;busy=true;buttons();$("job-reset-status").textContent="Inspecting this job's local state and SQL activity…";
      try{const view=await window.pbsgui.invoke("reset_job_backups",{jobId:id,previewToken:null,confirmation:null});if(current!==generation)return;const list=document.createElement("ul");for(const file of view.files||[]){const item=document.createElement("li");item.textContent=file;list.append(item);}$("job-reset-preview").append(list);review=view.can_apply?{token:view.preview_token,generation:current,id}:null;$("job-reset-status").textContent=(view.resuming?"An interrupted reset will be completed. ":"")+view.message;}
      catch(error){if(current===generation)$("job-reset-status").textContent=String(error);}finally{busy=false;buttons();}
    }
    async function apply(){if(busy||!review||review.generation!==generation||review.id!==job?.id||$("job-reset-confirm").value!=="CONFIRM")return;
      const current=generation,id=job.id,token=review.token;busy=true;buttons();
      try{const result=await window.pbsgui.invoke("reset_job_backups",{jobId:id,previewToken:token,confirmation:$("job-reset-confirm").value});if(current!==generation)return;clear();$("job-reset-status").textContent=result.message;if(typeof refreshJobs==="function")await refreshJobs();}
      catch(error){if(current===generation){clear();$("job-reset-status").textContent=String(error)+" Refresh the preview before retrying.";}}finally{busy=false;buttons();}
    }
    $("job-reset-confirm").oninput=buttons;$("job-reset-review").onclick=preview;$("job-reset-apply").onclick=apply;$("job-reset-form").onsubmit=event=>{event.preventDefault();apply();};$("job-reset-cancel").onclick=()=>window.FormDialogs.close(panel.id);
    panel.addEventListener("pbsgui-form-closed",()=>{clear();job=null;});
    window.JobReset={open(value){if(window.pbsgui.user?.role!=="admin"||busy)return;job=value;clear();$("job-reset-target").textContent=`Job: ${value.name}`;const record=window.FormDialogs.register(panel);if(record){record.dialog.classList.add("settings-editor");record.dialog.append($("job-reset-actions"));}window.FormDialogs.open(panel.id);preview();}};
  });
})();
