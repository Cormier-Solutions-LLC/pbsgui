(()=>{
  "use strict";const $=id=>document.getElementById(id),invoke=(...args)=>window.pbsgui.invoke(...args);
  window.addEventListener("DOMContentLoaded",()=>{
    const panel=document.createElement("div");panel.id="cli-components-panel";panel.className="settings-panel hidden";
    panel.innerHTML=`<h2>Command-line interface</h2><p id="cli-component-summary"></p>
      <h3 id="cli-install-heading">Install on server</h3><p>Add the CLI beside the running engine without replacing the engine or restarting services. It uses the verified release package matching this PBSGui version from the configured GitHub repository.</p><button id="cli-component-install" type="button">Install CLI on this PBSGui server</button><p id="cli-component-install-status" role="status"></p>
      <h3 id="cli-download-heading">Download CLI</h3><p>Download pbsgui-cli.exe to the computer using this browser. Save prepares and downloads the matching, verified executable. In the desktop app, use the web interface to download a copy to another computer.</p><button id="cli-component-download" type="button">Download pbsgui-cli.exe</button><p id="cli-component-download-status" role="status"></p>`;
    $("settings-view").append(panel);
    function display(value){$("cli-component-summary").textContent=`Server CLI: ${value.installed?"installed":"not installed"}. Version: ${value.version}.`;$("cli-component-install").disabled=!value.can_install||value.installed;$("cli-component-download").disabled=!window.pbsgui.web;}
    async function load(){panel.classList.toggle("hidden",window.pbsgui.user?.role!=="admin");if(window.pbsgui.user?.role!=="admin")return;try{display(await invoke("get_cli_component"));}catch(e){$("cli-component-install-status").textContent=String(e);}}
    $("cli-component-install").onclick=async()=>{const button=$("cli-component-install");button.disabled=true;try{$("cli-component-install-status").textContent="Downloading and verifying the matching CLI…";const value=await invoke("install_cli_component");display(value);$("cli-component-install-status").textContent=value.message;window.SettingsEditors?.saved(panel.id);}catch(e){$("cli-component-install-status").textContent=String(e);button.disabled=false;}};
    $("cli-component-download").onclick=async()=>{const button=$("cli-component-download");button.disabled=true;try{$("cli-component-download-status").textContent="Preparing and verifying the matching CLI…";const value=await invoke("prepare_cli_component");if(!value.prepared)throw new Error("Matching CLI is not ready.");const link=document.createElement("a");link.href="/api/settings/cli/download";link.download="pbsgui-cli.exe";link.click();$("cli-component-download-status").textContent="CLI download started.";window.SettingsEditors?.saved(panel.id);}catch(e){$("cli-component-download-status").textContent=String(e);}finally{button.disabled=false;}};
    window.pbsgui.ready.then(load);window.addEventListener("pbsgui-signed-in",load);
  });
})();
