// Existing-connection maintenance, independent of the staging/account creation wizard.
(()=>{
  "use strict";
  const $=id=>document.getElementById(id);
  window.addEventListener("DOMContentLoaded",()=>{
    const panel=document.createElement("section");panel.id="sql-metadata-repair";panel.className="hidden";
    panel.innerHTML=`<h2>Refresh / repair SQL metadata</h2><p id="sqlmr-target"></p>
      <ol><li>Choose the saved login, or provide an administrator for this operation only.</li><li>Review metadata helper changes or inspect an interrupted operation.</li><li>Confirm the reviewed action, then retry the affected job.</li></ol>
      <p>Installs or verifies the scoped, certificate-signed metadata helpers on saved endpoints. Existing SQL backup logins, passwords, database grants and pending backup files are preserved. A conflicting helper definition is reported for manual review.</p>
      <form id="sqlmr-form"><label>Connect using<select id="sqlmr-mode"><option value="saved">Existing saved login</option><option value="temporary">One-time administrator</option></select></label>
      <fieldset id="sqlmr-credentials" class="hidden"><legend>Temporary credentials — never saved</legend>
      <label>Account type<select id="sqlmr-kind"><option value="sql_login">SQL login</option><option value="windows_account">Windows account</option></select></label>
      <label>Username<input id="sqlmr-user" autocomplete="off" placeholder="SQL administrator or DOMAIN\\account"></label>
      <label>Password<input id="sqlmr-password" type="password" autocomplete="new-password"></label></fieldset>
      <p>Repair requires CONTROL SERVER on each saved instance. The routine backup account receives no additional server-wide permissions.</p>
      <button id="sqlmr-refresh" type="button">Refresh pending backup metadata</button><p>Reads exact SQL history for retained operations. Verified completion metadata is saved for the next job retry; no backup, upload or file cleanup starts here.</p>
      <button id="sqlmr-preview" type="submit">Check and preview repair</button></form>
      <div id="sqlmr-review"></div>
      <details id="sqlmr-recovery"><summary>Recover an interrupted backup</summary>
      <p>When SQL has no completed history for a retained operation, inspect it here. Retaining the interrupted record preserves the original journal, checkpoint and every staging file, and requires a fresh full backup for this database on its next run. SQL must confirm the operation is no longer active.</p>
      <button id="sqlmr-load-operations" type="button">Load pending operations</button>
      <label>Pending operation<select id="sqlmr-operation"></select></label>
      <button id="sqlmr-inspect-operation" type="button" disabled>Inspect interrupted operation</button>
      <div id="sqlmr-recovery-review"></div>
      <label><input id="sqlmr-reconcile-confirm" type="checkbox" disabled> I reviewed this operation. Preserve its records and files, then allow a fresh full backup for this database.</label>
      </details>
      <p id="sqlmr-status" role="status" aria-live="polite"></p>
      <footer id="sqlmr-actions" class="settings-editor-footer"><button id="sqlmr-cancel" type="button">Cancel</button><button id="sqlmr-apply" type="button" disabled>Apply metadata repair</button><button id="sqlmr-reconcile-apply" class="hidden" type="button" disabled>Retain operation</button></footer>`;
    document.body.append(panel);
    let connection=null,preview=null,reconcilePreview=null,busy=false,generation=0,actionMode="helpers";
    function invalidate(){preview=null;reconcilePreview=null;generation++;$("sqlmr-apply").disabled=true;$("sqlmr-reconcile-apply").disabled=true;$("sqlmr-reconcile-confirm").checked=false;$("sqlmr-reconcile-confirm").disabled=true;$("sqlmr-review").replaceChildren();$("sqlmr-recovery-review").replaceChildren();}
    function clear(){invalidate();$("sqlmr-password").value="";$("sqlmr-user").value="";}
    function credentials(){
      if($("sqlmr-mode").value==="saved")return null;
      if(window.pbsgui.web&&location.protocol!=="https:")throw new Error("Enable HTTPS before sending temporary SQL credentials.");
      const username=$("sqlmr-user").value.trim(),password=$("sqlmr-password").value;
      if(!username||!password)throw new Error("Enter the one-time administrator username and password. They will not be saved.");
      return {auth:{kind:$("sqlmr-kind").value,username},password};
    }
    function buttons(){
      $("sqlmr-apply").classList.toggle("hidden",actionMode!=="helpers");$("sqlmr-reconcile-apply").classList.toggle("hidden",actionMode!=="reconcile");
      $("sqlmr-load-operations").disabled=busy;$("sqlmr-operation").disabled=busy;$("sqlmr-inspect-operation").disabled=busy||!$("sqlmr-operation").value;
      $("sqlmr-reconcile-confirm").disabled=busy||!reconcilePreview;$("sqlmr-reconcile-apply").disabled=busy||!reconcilePreview||!$("sqlmr-reconcile-confirm").checked;
      $("sqlmr-preview").disabled=busy;$("sqlmr-refresh").disabled=busy;$("sqlmr-apply").disabled=busy||!preview;for(const id of ["sqlmr-mode","sqlmr-kind","sqlmr-user","sqlmr-password"])$(id).disabled=busy; }
    function temporary(){ $("sqlmr-mode").value="temporary";$("sqlmr-credentials").classList.remove("hidden");$("sqlmr-user").focus(); }
    $("sqlmr-operation").onchange=()=>{invalidate();actionMode="reconcile";buttons();};
    $("sqlmr-reconcile-confirm").onchange=buttons;
    $("sqlmr-load-operations").onclick=async()=>{
      if(busy||!connection)return;invalidate();actionMode="reconcile";const current=generation,id=connection.id;busy=true;buttons();
      try{const items=(await window.pbsgui.invoke("list_sql_pending")).filter(item=>item.connection_id===id);if(current!==generation)return;
        const select=$("sqlmr-operation");select.replaceChildren();for(const item of items){const option=document.createElement("option");option.value=item.operation;option.textContent=`${item.database} — ${item.operation} (${item.source})`;select.append(option);}select.value=items[0]?.operation||"";
        $("sqlmr-status").textContent=items.length?"Choose the interrupted operation and inspect its SQL completion/activity state.":"No pending operations for this connection.";
      }catch(error){if(current===generation)$("sqlmr-status").textContent=String(error);}finally{busy=false;buttons();}
    };
    $("sqlmr-inspect-operation").onclick=async()=>{
      if(busy||!connection||!$("sqlmr-operation").value)return;invalidate();actionMode="reconcile";const current=generation,operation=$("sqlmr-operation").value;busy=true;buttons();
      $("sqlmr-status").textContent="Inspecting exact SQL history and operation activity…";
      try{const view=await window.pbsgui.invoke("reconcile_sql_pending",{connectionId:connection.id,operation,provision:credentials(),previewToken:null,confirmed:false});if(current!==generation)return;
        if(typeof view==="string"){$("sqlmr-status").textContent=view;return;}
        const list=document.createElement("dl");for(const [name,value]of [["Database",view.database],["Operation",view.operation],["SQL source",view.source],["SQL-visible file",view.sql_file],["Engine-readable file",view.staged_file],["File status",`${view.file?.state||"unknown"}${typeof view.file?.bytes==="number"?` (${view.file.bytes} bytes)`:""}`],["Retained journal",view.archive_path]]){const term=document.createElement("dt"),description=document.createElement("dd");term.textContent=name;description.textContent=value||"";list.append(term,description);}$("sqlmr-recovery-review").append(list);
        reconcilePreview=view.can_apply?{token:view.preview_token,operation,generation}:null;$("sqlmr-status").textContent=view.reason;
      }catch(error){if(current===generation)$("sqlmr-status").textContent=String(error)+" If SQL access was denied, choose a one-time administrator and inspect again.";}
      finally{busy=false;buttons();}
    };
    $("sqlmr-reconcile-apply").onclick=async()=>{
      if(busy||!connection||!reconcilePreview||reconcilePreview.generation!==generation||reconcilePreview.operation!==$("sqlmr-operation").value||!$("sqlmr-reconcile-confirm").checked)return;
      const current=generation,review=reconcilePreview;busy=true;buttons();
      try{const result=await window.pbsgui.invoke("reconcile_sql_pending",{connectionId:connection.id,operation:review.operation,provision:credentials(),previewToken:review.token,confirmed:true});if(current===generation)$("sqlmr-status").textContent=typeof result==="string"?result:result.message;}
      catch(error){if(current===generation)$("sqlmr-status").textContent=String(error);}
      finally{if(current===generation)clear();busy=false;buttons();}
    };
    $("sqlmr-mode").onchange=()=>{invalidate();$("sqlmr-credentials").classList.toggle("hidden",$("sqlmr-mode").value!=="temporary");};
    for(const id of ["sqlmr-kind","sqlmr-user","sqlmr-password"])$(id).oninput=invalidate;
    $("sqlmr-cancel").onclick=()=>window.FormDialogs.close(panel.id);
    panel.addEventListener("pbsgui-form-closed",()=>{clear();connection=null;});
    $("sqlmr-refresh").onclick=async()=>{
      if(busy||!connection)return;invalidate();const current=generation;busy=true;buttons();$("sqlmr-status").textContent="Reading exact SQL completion history…";
      const saved=$("sqlmr-mode").value==="saved";
      try{const result=await window.pbsgui.invoke("repair_sql_metadata",{connectionId:connection.id,provision:credentials(),refreshPending:true,confirmed:false});if(current===generation)$("sqlmr-status").textContent=typeof result==="string"?result:result.message;}
      catch(error){if(current===generation){const missing=/no exact completed history metadata/i.test(String(error));$("sqlmr-status").textContent=missing?"SQL has no completed history for this operation. Expand Recover an interrupted backup, load the pending operations and inspect it before choosing Retain operation.":String(error)+" You can retry with one-time credentials if SQL access was denied.";if(missing){$("sqlmr-recovery").open=true;}else if(saved&&/permission|denied|login failed|CONTROL SERVER/i.test(String(error)))temporary();}}
      finally{$("sqlmr-password").value="";busy=false;buttons();}
    };
    $("sqlmr-form").onsubmit=async event=>{
      event.preventDefault();if(busy||!connection)return;invalidate();actionMode="helpers";const current=generation;busy=true;buttons();
      $("sqlmr-status").textContent="Checking saved endpoints and effective permissions…";
      const saved=$("sqlmr-mode").value==="saved";
      try {
        const view=await window.pbsgui.invoke("repair_sql_metadata",{connectionId:connection.id,provision:credentials(),previewToken:null,confirmed:false});
        if(current!==generation)return;
        const list=document.createElement("ol");for(const target of view.targets||[]){const item=document.createElement("li");item.textContent=`${target.server}:${target.port||1433} — ${target.identity}: ${target.can_provision?"permission approved":"CONTROL SERVER required"}`;list.append(item);}
        const code=document.createElement("pre");code.style.whiteSpace="pre-wrap";code.textContent=view.sql_preview||"";$("sqlmr-review").append(list,code);
        preview=view.can_apply?view.preview_token:null;
        $("sqlmr-status").textContent=preview?"Preview passed. Apply metadata repair to install or verify the reviewed helpers.":"Permission is missing on one or more endpoints. Enter a one-time administrator with CONTROL SERVER and preview again.";
        if(!preview&&saved)temporary();
      }catch(error){if(current!==generation)return;$("sqlmr-status").textContent=String(error)+" Check connectivity, certificate trust and permissions. You can try a one-time administrator below.";if(saved)temporary();}
      finally{busy=false;buttons();}
    };
    $("sqlmr-apply").onclick=async()=>{
      if(busy||!preview||!connection)return;const token=preview,current=generation;busy=true;buttons();
      try{const result=await window.pbsgui.invoke("repair_sql_metadata",{connectionId:connection.id,provision:credentials(),previewToken:token,confirmed:true});if(current===generation)$("sqlmr-status").textContent=typeof result==="string"?result:result.message;}
      catch(error){if(current===generation)$("sqlmr-status").textContent=String(error);}
      finally{clear();busy=false;buttons();}
    };
    window.SqlMetadataRepair={open(value){if(window.pbsgui.user?.role!=="admin")return;clear();connection=value;actionMode="helpers";$("sqlmr-recovery").open=false;$("sqlmr-operation").replaceChildren();$("sqlmr-operation").value="";$("sqlmr-mode").value="saved";$("sqlmr-credentials").classList.add("hidden");$("sqlmr-target").textContent=`Connection: ${value.name} (${value.server}). Includes its saved replica endpoints.`;$("sqlmr-status").textContent="Check and preview to try the saved login first. No changes occur until Apply metadata repair.";const record=window.FormDialogs.register(panel);if(record){record.dialog.classList.add("settings-editor");record.dialog.append($("sqlmr-actions"));}window.FormDialogs.open(panel.id);buttons();}};
  });
})();
