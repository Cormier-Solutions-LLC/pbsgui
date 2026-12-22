// One form and one set of inputs; changing steps never resets entered data.
(() => {
  "use strict";
  const $ = id => document.getElementById(id);
  const labels = ["Connection", "Backup method & staging", "Credentials & replicas", "Review & save"];
  let current = 0, reached = 0, buttons = [];
  function stageEnabled() { return $("sqln-enabled").checked || $("sqln-fallback").checked; }
  function validate(step) {
    if (step === 0) {
      for (const id of ["sqlc-name", "sqlc-server", "sqlc-port"]) if (!$(id).checkValidity()) { $(id).reportValidity(); return false; }
      if (!$("sqlc-name").value.trim() || !$("sqlc-server").value.trim()) { $("sqlw-error").textContent="Enter a connection name and SQL server."; return false; }
    }
    if (step === 1 && stageEnabled() && (!$("sqln-sqlpath").value.trim() || !$("sqln-readpath").value.trim())) {
      $("sqlw-error").textContent="Enter the SQL-visible and engine-readable staging paths, or select VDI streaming after reviewing its requirements."; return false;
    }
    return true;
  }
  function summary() {
    const area = $("sqlw-summary"); area.replaceChildren();
    const stage = window.SqlNative.fields().staging;
    $("sqlc-save").disabled = !!stage && !stage.databases.length;
    if ($("sqlc-save").disabled) $("sqlw-error").textContent = "Select at least one backup database in Credentials & replicas before saving SQL staging.";
    const values = [
      ["Connection", $("sqlc-name").value], ["Endpoint", $("sqlc-server").value + ":" + ($("sqlc-port").value || "1433")],
      ["Authentication", $("sqlc-auth").selectedOptions[0]?.textContent || $("sqlc-auth").value],
      ["Backup method", $("sqln-vdi").checked ? "VDI" : "SQL staging"],
      ["Fallback to SQL staging", $("sqln-fallback").checked ? "Enabled" : "Disabled"],
      ["SQL staging", stage ? `${stage.sql_path} → ${stage.read_path}` : "Not configured"],
      ["Databases", stage?.databases.join(", ") || "None selected"],
      ["Windows staging writers", stage?.writer_identities.join(", ") || "None selected"],
      ["Log backups", stage?.log_backups ? "Enabled" : "Disabled"],
      ["Replica endpoints", window.SqlNative.fields().replicas.map(r => `${r.server}:${r.port || 1433}`).join(", ") || "Original endpoint only"]
    ];
    for (const [label, value] of values) { const term = document.createElement("dt"), description = document.createElement("dd"); term.textContent = label; description.textContent = value; area.append(term, description); }
  }
  function render(focus = false) {
    $("sqlw-connection").classList.toggle("hidden", current !== 0);
    $("sql-native").classList.toggle("hidden", current === 0 || (current === 3 && !stageEnabled()));
    for (const id of ["sqlw-native-intro", "sqlw-enabled"]) $(id).classList.toggle("hidden", current !== 1);
    for (const [id, step] of [["sqlw-staging",1],["sqlw-credentials",2],["sqlw-instructions",3],["sqlw-review",3]]) $(id).classList.toggle("hidden", current !== step);
    $("sqlc-checks").classList.toggle("hidden", current !== 0);
    $("sqln-status").classList.toggle("hidden", current < 2);
    $("sqlw-back").disabled = current === 0;
    $("sqlw-next").classList.toggle("hidden", current === 3);
    $("sqlc-save").classList.toggle("hidden", current !== 3);
    if (current !== 3) $("sqlc-save").disabled = false;
    buttons.forEach((button, index) => { button.setAttribute("aria-current", index === current ? "step" : "false"); button.disabled = index > reached || (index === 2 && !stageEnabled()); });
    if (current === 2) $("sqln-credentials").open = true;
    if (current === 3) summary();
    if (focus) buttons[current].focus();
  }
  function go(step) {
    $("sqlw-error").textContent = "";
    if (step > current) for (let index = current; index < step; index++) if (!validate(index)) return false;
    current = step; reached = Math.max(reached, step); render(true); return true;
  }
  function next() { go(current === 1 && !stageEnabled() ? 3 : Math.min(3, current + 1)); }
  window.SqlConnectionWizard = {
    reset() { current = reached = 0; if (buttons.length) { $("sqlw-error").textContent=""; render(); } },
    review() { go(3); },
  };
  window.addEventListener("DOMContentLoaded", () => {
    const nav = $("sqlw-progress");
    buttons = labels.map((label, index) => { const button = document.createElement("button"); button.type="button"; button.textContent=`${index + 1}. ${label}`; button.onclick=()=>go(index); nav.append(button); return button; });
    $("sqlw-next").onclick=next;
    $("sqlw-back").onclick=()=>go(current === 3 && !stageEnabled() ? 1 : Math.max(0,current-1));
    $("sqlc-form").addEventListener("submit", event=>{if(current !== 3){event.preventDefault();event.stopImmediatePropagation();next();}},true);
    $("sqlc-form").addEventListener("invalid",event=>{if($("sqlw-connection").contains(event.target)){current=0;render();}},true);
    render();
  });
})();
