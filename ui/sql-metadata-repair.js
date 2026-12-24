// Existing-connection maintenance, independent of the staging/account creation wizard.
(()=>{
  "use strict";
  const $=id=>document.getElementById(id);
  window.addEventListener("DOMContentLoaded",()=>{
    const panel=document.createElement("section");panel.id="sql-metadata-repair";panel.className="hidden";
    panel.innerHTML=`<h2>Refresh / repair SQL metadata</h2><p id="sqlmr-target"></p>
      <ol><li>Check the saved login, or provide an administrator for this operation only.</li><li>Review the saved SQL endpoints and required helper changes.</li><li>Apply the repair, then retry backup readiness or the affected job.</li></ol>
      <p>Installs or verifies the scoped, certificate-signed metadata helpers on saved endpoints. Existing SQL backup logins, passwords, database grants and pending backup files are preserved. A conflicting helper definition is reported for manual review.</p>
      <form id="sqlmr-form"><label>Connect using<select id="sqlmr-mode"><option value="saved">Existing saved login</option><option value="temporary">One-time administrator</option></select></label>
      <fieldset id="sqlmr-credentials" class="hidden"><legend>Temporary credentials — never saved</legend>
      <label>Account type<select id="sqlmr-kind"><option value="sql_login">SQL login</option><option value="windows_account">Windows account</option></select></label>
      <label>Username<input id="sqlmr-user" autocomplete="off" placeholder="SQL administrator or DOMAIN\\account"></label>
      <label>Password<input id="sqlmr-password" type="password" autocomplete="new-password"></label></fieldset>
      <p>Repair requires CONTROL SERVER on each saved instance. The routine backup account receives no additional server-wide permissions.</p>
      <button id="sqlmr-refresh" type="button">Refresh pending backup metadata</button><p>Reads exact SQL history for retained operations. Verified completion metadata is saved for the next job retry; no backup, upload or file cleanup starts here.</p>
      <button id="sqlmr-preview" type="submit">Check and preview repair</button></form>
      <div id="sqlmr-review"></div><p id="sqlmr-status" role="status" aria-live="polite"></p>
      <footer id="sqlmr-actions" class="settings-editor-footer"><button id="sqlmr-cancel" type="button">Cancel</button><button id="sqlmr-apply" type="button" disabled>Apply metadata repair</button></footer>`;
    document.body.append(panel);
    let connection=null,preview=null,busy=false,generation=0;
    function invalidate(){preview=null;generation++;$("sqlmr-apply").disabled=true;$("sqlmr-review").replaceChildren();}
    function clear(){invalidate();$("sqlmr-password").value="";$("sqlmr-user").value="";}
    function credentials(){
      if($("sqlmr-mode").value==="saved")return null;
      if(window.pbsgui.web&&location.protocol!=="https:")throw new Error("Enable HTTPS before sending temporary SQL credentials.");
      const username=$("sqlmr-user").value.trim(),password=$("sqlmr-password").value;
      if(!username||!password)throw new Error("Enter the one-time administrator username and password. They will not be saved.");
      return {auth:{kind:$("sqlmr-kind").value,username},password};
    }
    function buttons(){ $("sqlmr-preview").disabled=busy;$("sqlmr-refresh").disabled=busy;$("sqlmr-apply").disabled=busy||!preview;for(const id of ["sqlmr-mode","sqlmr-kind","sqlmr-user","sqlmr-password"])$(id).disabled=busy; }
    function temporary(){ $("sqlmr-mode").value="temporary";$("sqlmr-credentials").classList.remove("hidden");$("sqlmr-user").focus(); }
    $("sqlmr-mode").onchange=()=>{invalidate();$("sqlmr-credentials").classList.toggle("hidden",$("sqlmr-mode").value!=="temporary");};
    for(const id of ["sqlmr-kind","sqlmr-user","sqlmr-password"])$(id).oninput=invalidate;
    $("sqlmr-cancel").onclick=()=>window.FormDialogs.close(panel.id);
    panel.addEventListener("pbsgui-form-closed",()=>{clear();connection=null;});
    $("sqlmr-refresh").onclick=async()=>{
      if(busy||!connection)return;invalidate();const current=generation;busy=true;buttons();$("sqlmr-status").textContent="Reading exact SQL completion history…";
      const saved=$("sqlmr-mode").value==="saved";
      try{const result=await window.pbsgui.invoke("repair_sql_metadata",{connectionId:connection.id,provision:credentials(),refreshPending:true,confirmed:false});if(current===generation)$("sqlmr-status").textContent=typeof result==="string"?result:result.message;}
      catch(error){if(current===generation){$("sqlmr-status").textContent=String(error)+" You can retry with one-time credentials.";if(saved)temporary();}}
      finally{$("sqlmr-password").value="";busy=false;buttons();}
    };
    $("sqlmr-form").onsubmit=async event=>{
      event.preventDefault();if(busy||!connection)return;invalidate();const current=generation;busy=true;buttons();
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
    window.SqlMetadataRepair={open(value){if(window.pbsgui.user?.role!=="admin")return;clear();connection=value;$("sqlmr-mode").value="saved";$("sqlmr-credentials").classList.add("hidden");$("sqlmr-target").textContent=`Connection: ${value.name} (${value.server}). Includes its saved replica endpoints.`;$("sqlmr-status").textContent="Check and preview to try the saved login first. No changes occur until Apply metadata repair.";const record=window.FormDialogs.register(panel);if(record){record.dialog.classList.add("settings-editor");record.dialog.append($("sqlmr-actions"));}window.FormDialogs.open(panel.id);buttons();}};
  });
})();
