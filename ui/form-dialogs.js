// Move existing editors, preserving their inputs, handlers and validation.
(() => {
  "use strict";
  const records = new Map(), $ = id => document.getElementById(id);
  function open(id) {
    const record = records.get(id);
    if (!record) return false;
    if (record.permission && record.node.classList.contains("hidden")) return false;
    for (const other of records.values()) if (other !== record && other.dialog.open) close(other.node.id);
    if (!record.dialog.open) record.opener = document.activeElement;
    if (!record.permission) record.node.classList.remove("hidden");
    record.title.textContent = record.label();
    if (!record.dialog.open) record.dialog.showModal();
    record.node.dispatchEvent(new Event("pbsgui-form-opened"));
    return true;
  }
  function close(id) { const record = records.get(id); if (record?.dialog.open) record.dialog.close(); }
  function register(node, options = {}) {
    if (!node || records.has(node.id)) return;
    if (!node.id) node.id = `form-panel-${records.size + 1}`;
    const dialog = document.createElement("dialog"), header = document.createElement("div"), title = document.createElement("h2"), dismiss = document.createElement("button"), body = document.createElement("div");
    dialog.className = "pbsgui-form-dialog"; dialog.id = `${node.id}-dialog`;
    title.id = `${node.id}-dialog-title`; dialog.setAttribute("aria-labelledby", title.id);
    header.className = "pbsgui-form-dialog-header"; body.className = "pbsgui-form-dialog-body";
    dismiss.type = "button"; dismiss.textContent = "Close"; dismiss.setAttribute("aria-label", "Close editor");
    dismiss.onclick = () => close(node.id); header.append(title, dismiss);
    const record = {node, dialog, title, header, body, permission: !!options.permission, label: () => options.title || node.querySelector("h2")?.textContent || "Configure", opener: null};
    records.set(node.id, record);
    let card;
    if (options.card) {
      card = document.createElement("article"); card.className = "settings-panel pbsgui-editor-card";
      const heading = document.createElement("h2"), description = document.createElement("p"), button = document.createElement("button");
      heading.textContent = record.label(); description.className = "muted";
      description.textContent = options.description || "Open the editor to review or change these settings.";
      button.type = "button"; button.textContent = `Configure ${heading.textContent.toLowerCase()}`; button.setAttribute("aria-controls", dialog.id); button.onclick = () => open(node.id);
      card.append(heading, description, button); node.before(card);
      const sync = () => {
        if (record.permission) { card.classList.toggle("hidden", node.classList.contains("hidden")); if (node.classList.contains("hidden")) close(node.id); }
        const summary = options.summary?.();
        if (summary?.nodeType === 1) description.replaceChildren(...Array.from(summary.childNodes, child=>child.cloneNode(true)));
        else if (summary) description.textContent = summary;
      };
      new MutationObserver(sync).observe(node, {attributes: true, childList: true, subtree: true, characterData: true}); sync();
    }
    if (!record.permission) node.classList.add("hidden");
    body.append(node);
    for (const id of options.include || []) if ($(id)) body.append($(id));
    if (options.status && $(options.status)) {
      const source = $(options.status), status = document.createElement("p"); status.setAttribute("role", "status"); status.setAttribute("aria-live", "polite"); status.className = "settings-status";
      const sync = () => { status.textContent = source.textContent; status.dataset.kind = source.dataset.kind || ""; };
      new MutationObserver(sync).observe(source, {attributes: true, childList: true, subtree: true, characterData: true}); sync(); body.append(status);
    }
    dialog.append(header, body); document.body.append(dialog);
    window.SettingsEditors?.attach(record);
    if (options.trigger) $(options.trigger)?.addEventListener("click", () => open(node.id));
    if (options.autoOpen) new MutationObserver(() => {
      if (node.classList.contains("hidden")) close(node.id); else if (!dialog.open) open(node.id);
    }).observe(node, {attributes: true, attributeFilter: ["class"]});
    dialog.addEventListener("close", () => {
      if (!record.permission) node.classList.add("hidden");
      for (const input of node.querySelectorAll('input[type="password"], .pbsgui-password > input, input[type="file"]')) input.value = "";
      options.onClose?.();
      node.dispatchEvent(new Event("pbsgui-form-closed"));
      if (record.opener?.isConnected && !document.body.classList.contains("app-locked")) record.opener.focus();
    });
    record.card = card;
    return record;
  }
  function closeAll() { for (const record of records.values()) close(record.node.id); }
  window.FormDialogs = {open, close, register, closeAll};
  window.addEventListener("DOMContentLoaded", () => {
    register($("run"),{title:"Job run log"});
    const restoreRecord=register($("rtarget-modal"),{title:"Restore SQL database",onClose:()=>{if(typeof cancelRestoreTarget==='function')cancelRestoreTarget();window.SqlRestoreWizard?.cancel();}});
    if(restoreRecord){restoreRecord.dialog.classList.add("settings-editor","restore-target-dialog");$("rtarget-actions").classList.remove("hidden");restoreRecord.dialog.append($("rtarget-actions"));}
    const editorRecord=register($("editor"), {autoOpen:true,onClose:()=>{if(typeof editing!=="undefined")editing=null;}});
    if(editorRecord){editorRecord.dialog.classList.add("settings-editor");editorRecord.dialog.append($("job-editor-actions"));}
    register($("sql-discovery"), {title:"Discover SQL Servers"});
    register($("sqlc-form"), {title:"SQL connection and backup setup",autoOpen:true,onClose:()=>{if(typeof closeSqlConnForm === "function")closeSqlConnForm();}});
    register($("pbs-form"), {title:"PBS server",onClose:()=>{if(typeof resetPbsForm === "function")resetPbsForm();}});
    register($("service-config"), {autoOpen:true,status:"services-status",onClose:()=>$("service-config-close").click()});
    register($("services-enroll"), {title:"Add a SQL-host service",permission:true,trigger:"services-add",include:["services-download"],status:"services-status",onClose:()=>{$("services-confirm").checked=false;}});
    const servicePermission=()=>$("services-add").classList.toggle("hidden",$("services-enroll").classList.contains("hidden"));
    new MutationObserver(servicePermission).observe($("services-enroll"), {attributes:true,attributeFilter:["class"]}); servicePermission();
    $("settings-view").querySelector(".settings-layout").append($("notify-form"),$("metrics-form"));
    register($("app-users-form"),{title:"User account"});
    register($("notify-form"), {title:"Notifications",card:true,description:"Choose when to notify and configure email or webhook delivery."});
    register($("metrics-form"), {title:"Prometheus metrics",card:true,description:"Configure the metrics endpoint or exporter textfile."});
    function settings() {
      for (const panel of $("settings-view").querySelectorAll(".settings-panel:not(.pbsgui-editor-card)")) {
        const record=register(panel, {card:true,permission:true,status:"settings-status",summary:()=>panel.querySelector("#configuration-auto-summary, #updates-version, #engine-control-summary, #cli-component-summary, #settings-active, #settings-cert-summary, #settings-firewall-target, #proxy-summary")});
        const grid=$("settings-view").querySelector(".settings-layout");
        if(record?.card&&grid)grid.append(record.card);
      }
    }
    settings(); new MutationObserver(settings).observe($("settings-view"), {childList:true,subtree:true});
    document.addEventListener("click", event => { if (event.target.closest(".tabs button, #web-signout")) closeAll(); }, true);
    window.addEventListener("pbsgui-signed-in", closeAll);
    new MutationObserver(()=>{if(document.body.classList.contains("app-locked"))closeAll();}).observe(document.body,{attributes:true,attributeFilter:["class"]});
  });
})();
