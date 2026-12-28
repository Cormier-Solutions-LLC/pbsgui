// One form and one set of inputs; changing steps never resets entered data.
(() => {
  "use strict";
  const $ = id => document.getElementById(id);
  const definitions = [
    ["connection", "Connection", "sqlw-connection"],
    ["credential-setup", "Credential Setup", "sqlw-credential-setup"],
    ["options", "Backup Options", "sqlw-options"],
    ["staging", "Staging", "sqlw-staging"],
    ["replicas", "Replicas & readiness", "sqlw-replicas"],
    ["review", "Review & save", "sqlw-review"],
  ];
  let current = "connection", reached = 0;
  let excessive = false, requested = false, testing = false, applying = false;
  const buttons = new Map();
  function setupEnabled() { return excessive || requested; }
  function steps() {
    return definitions.filter(([key]) => {
      if (key === "credential-setup") return setupEnabled();
      if (key === "staging" || key === "replicas") return stageEnabled();
      return true;
    });
  }
  function stageEnabled() { return $("sqln-enabled").checked || $("sqln-fallback").checked; }
  function validate(step) {
    if (step === "connection") {
      if (testing) return false;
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
    const prepared = window.SqlNative.prepared?.();
    $("sqlc-save").disabled = (!!stage && !stage.databases.length) ||
      window.SqlNative.provisioningChanged?.() || (!!prepared && !window.SqlNative.verified());
    if (window.SqlNative.provisioningChanged?.()) $("sqlw-error").textContent = "Return to Credential Setup and execute the updated login changes before saving.";
    else if (stage && !stage.databases.length) $("sqlw-error").textContent = "Select at least one backup database before saving SQL staging.";
    const values = [
      ["Connection", $("sqlc-name").value], ["Endpoint", $("sqlc-server").value + ":" + ($("sqlc-port").value || "1433")],
      ["Backup login", prepared?.username || $("sqlc-auth").selectedOptions[0]?.textContent || $("sqlc-auth").value],
      ...($("sqlc-relay-association").textContent ? [["Connection route", $("sqlc-relay-direct").checked ? "Direct" : $("sqlc-relay-fallback").checked ? "Relay with direct fallback" : "Relay"]] : []),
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
    $("sql-native").classList.toggle("hidden", current === "connection" || (current === "review" && !setupEnabled()));
    $("sqlw-credential-setup").classList.toggle("hidden", current !== "credential-setup");
    $("sqlw-excessive-credentials").classList.toggle("hidden", !excessive);
    $("sqlw-options").classList.toggle("hidden", current !== "options");
    $("sqln-fields").classList.toggle("hidden", !stageEnabled() || !["staging", "replicas"].includes(current));
    for (const [id, step] of [["sqlw-staging","staging"],["sqlw-replicas","replicas"],["sqlw-instructions","review"],["sqlw-review","review"]]) $(id).classList.toggle("hidden", current !== step);
    $("sqlw-staging-scope").classList.toggle("hidden", setupEnabled());
    const scope = $(setupEnabled() ? "sqlw-credential-scope" : "sqlw-staging-scope");
    if ($("sqln-database-scope").parentElement !== scope) scope.append($("sqln-database-scope"));
    const resultPane = { "credential-setup": "sqln-credential-result", replicas: "sqln-readiness-result", review: "sqln-review-result" }[current];
    if (resultPane && $("sqln-result").parentElement !== $(resultPane)) $(resultPane).append($("sqln-result"));
    $("sqlc-checks").classList.toggle("hidden", current !== "connection");
    $("sqlw-setup-credentials").disabled = testing;
    $("sqlw-back").disabled = applying || index === 0;
    $("sqlw-next").disabled = applying || (current === "connection" && testing);
    $("sqlw-next").classList.toggle("hidden", current === "review");
    $("sqlc-save").classList.toggle("hidden", current !== "review");
    $("sqlc-save").textContent = window.SqlNative.prepared?.() ? "Save backup login and connection" : setupEnabled() ? "Save with current login" : "Save connection";
    if (current !== "review") $("sqlc-save").disabled = false;
    if (buttons.size) {
      const visibleButtons = activeSteps.map(([key, label], position) => {
        const button = buttons.get(key);
        button.textContent = `${position + 1}. ${label}`;
        button.setAttribute("aria-current", key === current ? "step" : "false");
        button.disabled = applying || position > reached || (current === "connection" && testing && position > index);
        return button;
      });
      $("sqlw-progress").replaceChildren(...visibleButtons);
      const credentialStep = buttons.get("credential-setup");
      window.HeaderStatus?.mark(credentialStep,excessive?"warning":null,"SQL login has excessive permissions");
      if (focus) buttons.get(current).focus();
    }
    if (current === "review") {
      summary();
      if (window.SqlNative.prepared?.()) window.SqlNative.verify?.();
    }
  }
  function go(step) {
    if (applying) return false;
    $("sqlw-error").textContent = "";
    const activeSteps = steps(), keys = activeSteps.map(([key]) => key);
    const target = keys.indexOf(step), start = keys.indexOf(current);
    if (target < 0) return false;
    if (target > start) for (let index = start; index < target; index++) if (!validate(keys[index])) return false;
    current = step; reached = Math.max(reached, target); render(true); return true;
  }
  function next() { const active = steps(), index = active.findIndex(([key]) => key === current); go(active[Math.min(active.length - 1,index + 1)][0]); }
  window.SqlConnectionWizard = {
    reset() {
      current = "connection";
      reached = 0;
      excessive = requested = testing = applying = false;
      if (buttons.size) {
        $("sqlw-error").textContent = $("sqlw-save-result").textContent = "";
        render();
      }
    },
    connectionTesting(active) { testing = active; render(); },
    connectionChecks(checks) {
      const detected = checks.some(check => check.status === "warn" && check.name === "Excessive SQL privileges");
      if (detected !== excessive) reached = 0;
      excessive = detected;
      render();
    },
    setupRunning(active) { applying = active; render(); },
    optionsChanged() {
      const options = steps().findIndex(([key]) => key === "options");
      reached = Math.min(reached, options);
      if (["staging", "replicas", "review"].includes(current)) current = "options";
      $("sqlw-error").textContent = "";
      render();
    },
    refresh() { render(); },
  };
  window.addEventListener("DOMContentLoaded", () => {
    for (const [key,,pane] of definitions) {
      const button = document.createElement("button"); button.type="button";
      button.setAttribute("aria-controls",pane); button.onclick=()=>go(key); buttons.set(key,button);
    }
    $("sqlw-next").onclick=next;
    $("sqlw-setup-credentials").onclick=()=>{
      if (testing || !validate("connection")) return;
      requested = true;
      go("credential-setup");
    };
    $("sqlw-back").onclick=()=>{ const active = steps(), index = active.findIndex(([key])=>key===current); go(active[Math.max(0,index-1)][0]); };
    $("sqlc-form").addEventListener("submit", event=>{if(current !== "review"){event.preventDefault();event.stopImmediatePropagation();next();}},true);
    $("sqlc-form").addEventListener("invalid",event=>{if($("sqlw-connection").contains(event.target)){current="connection";render();}},true);
    render();
  });
})();
