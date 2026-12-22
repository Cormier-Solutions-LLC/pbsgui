// Runtime policies are stored by the engine, shared by desktop and browser.
(()=>{
  "use strict";
  const $=id=>document.getElementById(id),invoke=(...args)=>window.pbsgui.invoke(...args);
  window.addEventListener("DOMContentLoaded",()=>{
    const panel=document.createElement("div");panel.id="runtime-settings-panel";panel.className="settings-panel hidden";
    panel.innerHTML=`<h2>Backup engine</h2><p id="engine-control-summary"></p>
      <h3 id="runtime-timeout-heading">SQL backup timeout</h3><form id="sql-timeout-form"><label>Global backup command timeout (seconds)<input id="sql-global-timeout" type="number" min="0" max="4294967295" step="1" value="0" required></label><p>0 waits without a time limit. A positive value limits silence between backup results. Each SQL connection can override this value in its connection wizard. Changes apply to new backups; metadata queries keep their normal timeout.</p><button type="submit">Save timeout</button></form><p id="sql-timeout-status" role="status"></p>
      <h3 id="runtime-restart-heading">Restart engine</h3><p>Restarts the Windows backup engine and reconnects its dependent web interface. Running jobs must finish or be cancelled first. Staged SQL files are retained. You may need to sign in again.</p><button id="engine-restart" type="button">Restart engine</button><p id="engine-control-status" role="status"></p>`;
    $("settings-view").append(panel);
    async function load(){const admin=window.pbsgui.user?.role==="admin";panel.classList.toggle("hidden",!admin);if(!admin)return;
      try{const s=await invoke("get_sql_backup_settings");$("sql-global-timeout").value=s.backup_timeout_seconds;}catch(e){$("sql-timeout-status").textContent=String(e);}
      try{const s=await invoke("get_engine_control");$("engine-control-summary").textContent=s.state?`Service: ${s.state}${s.pid?` (PID ${s.pid})`:""}`:s.message;$("engine-restart").disabled=!s.can_restart||s.restarting;if(s.last_restart)$("engine-control-status").textContent=`Last restart: ${s.last_restart.message} (${new Date(s.last_restart.completed_at*1000).toLocaleString()})`;}catch(e){$("engine-control-status").textContent=String(e);}
    }
    $("sql-timeout-form").onsubmit=async event=>{event.preventDefault();try{const text=$("sql-global-timeout").value,value=Number(text);if(!/^\d+$/.test(text)||!Number.isSafeInteger(value)||value>4294967295)throw new Error("Enter whole seconds, or 0 for unlimited.");await invoke("save_sql_backup_settings",{backupTimeoutSeconds:value});$("sql-timeout-status").textContent="Saved. Applies to new backups that inherit the global timeout.";window.SettingsEditors?.saved("runtime-settings-panel");}catch(e){$("sql-timeout-status").textContent=String(e);}};
    $("engine-restart").onclick=async()=>{if(!window.confirm("Restart the backup engine and web GUI service? Running operations must finish first. Your browser will disconnect and may require sign-in again."))return;$("engine-restart").disabled=true;try{const s=await invoke("restart_engine",{confirmed:true});$("engine-control-status").textContent=s.message+" Refresh this page after the services restart.";}catch(e){$("engine-control-status").textContent=String(e);$("engine-restart").disabled=false;}};
    window.pbsgui.ready.then(load);window.addEventListener("pbsgui-signed-in",load);
  });
})();
