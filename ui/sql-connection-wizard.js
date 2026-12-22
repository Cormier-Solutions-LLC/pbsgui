// One form and one set of inputs; changing steps never resets entered data.
(() => {
  "use strict";
  const $ = id => document.getElementById(id);
  const definitions = [
    ["connection", "Connection", "sqlw-connection"],
    ["options", "Backup Options", "sqlw-options"],
    ["staging", "Staging", "sqlw-staging"],
    ["credentials", "Credentials & replicas", "sqlw-credentials"],
    ["review", "Review & save", "sqlw-review"],
  ];
  let current = "connection", reached = 0;
  const buttons = new Map();
  function steps() { return definitions.filter(([key]) => stageEnabled() || !["staging", "credentials"].includes(key)); }
  function stageEnabled() { return $("sqln-enabled").checked || $("sqln-fallback").checked; }
  function validate(step) {
    if (step === "connection") {
      for (const id of ["sqlc-name", "sqlc-server", "sqlc-port"]) if (!$(id).checkValidity()) { $(id).reportValidity(); return false; }
      if (!$("sqlc-name").value.trim() || !$("sqlc-server").value.trim()) { $("sqlw-error").textContent="Enter a connection name and SQL server."; return false; }
    }
    if (step === "staging" && stageEnabled() && (!$("sqln-sqlpath").value.trim() || !$("sqln-readpath").value.trim())) {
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
    const activeSteps = steps(), keys = activeSteps.map(([key]) => key);
    if (!keys.includes(current)) current = "options";
    const index = keys.indexOf(current);
    $("sqlw-connection").classList.toggle("hidden", current !== "connection");
    $("sql-native").classList.toggle("hidden", current === "connection" || (current === "review" && !stageEnabled()));
    $("sqlw-options").classList.toggle("hidden", current !== "options");
    $("sqln-fields").classList.toggle("hidden", !stageEnabled() || !["staging", "credentials", "review"].includes(current));
    for (const [id, step] of [["sqlw-staging","staging"],["sqlw-credentials","credentials"],["sqlw-instructions","review"],["sqlw-review","review"]]) $(id).classList.toggle("hidden", current !== step);
    $("sqlc-checks").classList.toggle("hidden", current !== "connection");
    for (const id of ["sqln-status", "sqln-message"]) $(id).classList.toggle("hidden", !["credentials", "review"].includes(current));
    $("sqlw-back").disabled = index === 0;
    $("sqlw-next").classList.toggle("hidden", current === "review");
    $("sqlc-save").classList.toggle("hidden", current !== "review");
    if (current !== "review") $("sqlc-save").disabled = false;
    if (buttons.size) {
      const visibleButtons = activeSteps.map(([key, label], position) => {
        const button = buttons.get(key);
        button.textContent = `${position + 1}. ${label}`;
        button.setAttribute("aria-current", key === current ? "step" : "false");
        button.disabled = position > reached;
        return button;
      });
      $("sqlw-progress").replaceChildren(...visibleButtons);
      if (focus) buttons.get(current).focus();
    }
    if (current === "credentials") $("sqln-credentials").open = true;
    if (current === "review") summary();
  }
  function go(step) {
    $("sqlw-error").textContent = "";
    const activeSteps = steps(), keys = activeSteps.map(([key]) => key);
    const target = keys.indexOf(step), start = keys.indexOf(current);
    if (target < 0) return false;
    if (target > start) for (let index = start; index < target; index++) if (!validate(keys[index])) return false;
    current = step; reached = Math.max(reached, target); render(true); return true;
  }
  function next() { const active = steps(), index = active.findIndex(([key]) => key === current); go(active[Math.min(active.length - 1,index + 1)][0]); }
  window.SqlConnectionWizard = {
    reset() { current = "connection"; reached = 0; if (buttons.size) { $("sqlw-error").textContent=""; render(); } },
    review() { go("review"); },
    optionsChanged() { reached = Math.min(reached, 1); if (["staging", "credentials", "review"].includes(current)) current = "options"; $("sqlw-error").textContent=""; render(); },
    refresh() { render(); },
  };
  window.addEventListener("DOMContentLoaded", () => {
    for (const [key,,pane] of definitions) {
      const button = document.createElement("button"); button.type="button";
      button.setAttribute("aria-controls",pane); button.onclick=()=>go(key); buttons.set(key,button);
    }
    $("sqlw-next").onclick=next;
    $("sqlw-back").onclick=()=>{ const active = steps(), index = active.findIndex(([key])=>key===current); go(active[Math.max(0,index-1)][0]); };
    $("sqlc-form").addEventListener("submit", event=>{if(current !== "review"){event.preventDefault();event.stopImmediatePropagation();next();}},true);
    $("sqlc-form").addEventListener("invalid",event=>{if($("sqlw-connection").contains(event.target)){current="connection";render();}},true);
    render();
  });
})();
