(() => {
  "use strict";

  const $ = id => document.getElementById(id);
  const invoke = (...args) => window.pbsgui.invoke(...args);
  const panel = $("staging-cleanup-panel");
  let items = [], selected = null, sort = "age", descending = false, revision = 0, busy = false;
  const columns = [
    ["age","Age",item => `${Math.floor(item.age / 86400)}d ${Math.floor(item.age / 3600) % 24}h`],
    ["bytes","Size", item => item.bytes == null ? "Unavailable / missing" : `${formatBytes(item.bytes)}${item.size_recorded ? " (recorded)" : ""}`],
    ["database","Database",item => item.database],
    ["source","SQL host",item => item.source],
    ["job_id","Job",item => item.job_name || item.job_id],
    ["state","Status",item => item.state],
    ["path","Recorded source",item => item.path],
  ];

  function resetSelection() {
    selected = null;
    $("staging-cleanup-input").value = "";
    $("staging-cleanup-confirm").classList.add("hidden");
    $("staging-cleanup-delete").disabled = true;
  }

  function render() {
    const container = $("staging-cleanup-rows");
    container.replaceChildren();
    if (!items.length) {
      container.append(placeholderDiv("No retained SQL staging items to show."));
      return;
    }
    const table = document.createElement("table");
    table.className = "report-table";
    const head = document.createElement("thead");
    const headers = document.createElement("tr");
    for (const [key, label] of columns) {
      const cell = document.createElement("th");
      cell.scope = "col";
      cell.setAttribute("aria-sort", key === sort ? (descending ? "descending" : "ascending") : "none");
      const button = mkbtn(label + (key === sort ? (descending ? " ↓" : " ↑") : " ↕"), "", () => {
        descending = key === sort ? !descending : false;
        sort = key;
        render();
      });
      cell.append(button);
      headers.append(cell);
    }
    const action = document.createElement("th");
    action.textContent = "Action";
    headers.append(action);
    head.append(headers);
    const body = document.createElement("tbody");
    const sorted = [...items].sort((a,b) => {
      const left = a[sort], right = b[sort];
      if (left == null) return right == null ? 0 : 1;
      if (right == null) return -1;
      const result = typeof left === "number" ? left - right : String(left).localeCompare(String(right));
      return result * (descending ? -1 : 1);
    });
    for (const item of sorted) {
      const row = document.createElement("tr");
      for (const [,,value] of columns) {
        const cell = document.createElement("td");
        cell.textContent = value(item);
        row.append(cell);
      }
      const cell = document.createElement("td");
      const button = mkbtn("Review cleanup", "", () => select(item));
      button.disabled = busy || !!item.active;
      if (item.active) button.title = "Pending backup operations must finish or be reconciled first.";
      cell.append(button);
      row.append(cell);
      body.append(row);
    }
    table.append(head, body);
    container.append(table);
  }

  function select(item) {
    if (busy || item.active) return;
    selected = item;
    $("staging-cleanup-input").value = "";
    $("staging-cleanup-delete").disabled = true;
    $("staging-cleanup-impact").textContent = `Delete retained staging for ${item.database} on ${item.source} (operation ${item.operation})? Any staged file will be permanently removed and can no longer be uploaded or recovered from this folder. Existing PBS snapshots and the cleanup audit record remain available. If the file is already missing, cleanup only removes the entry from the list.`;
    $("staging-cleanup-confirm").classList.remove("hidden");
    $("staging-cleanup-input").focus();
  }

  async function load(message = "") {
    const active = ++revision;
    resetSelection();
    $("staging-cleanup-status").textContent = "Loading retained staging…";
    try {
      const report = await invoke("list_staging_cleanup");
      if (active !== revision) return;
      const jobs = await invoke("list_jobs").catch(() => []);
      if (active !== revision) return;
      const names = new Map(jobs.map(job => [job.id, job.name]));
      const now = Date.now() / 1000;
      items = (report.operations || []).map(item => ({
        ...item, job_name:names.get(item.job_id), age:Math.max(0, now - item.recorded_at),
      }));
      render();
      $("staging-cleanup-status").textContent = message;
    } catch (error) {
      if (active !== revision) return;
      items = [];
      render();
      $("staging-cleanup-status").textContent = error?.message || String(error);
    }
  }

  $("staging-cleanup-refresh").onclick = () => { if (!busy) load(); };
  $("staging-cleanup-cancel").onclick = () => { if (!busy) resetSelection(); };
  $("staging-cleanup-input").oninput = () => {
    $("staging-cleanup-delete").disabled = busy || $("staging-cleanup-input").value !== "delete";
  };
  $("staging-cleanup-confirm").onsubmit = async event => {
    event.preventDefault();
    const confirmation = $("staging-cleanup-input").value;
    if (!selected || confirmation !== "delete" || busy) return;
    const active = revision;
    busy = true;
    $("staging-cleanup-delete").disabled = true;
    $("staging-cleanup-status").textContent = "Checking and cleaning up the selected staging operation…";
    try {
      const result = await invoke("delete_staging_item", {operation:selected.operation,confirmation});
      if (revision === active) await load(result.message);
    } catch (error) {
      if (revision === active) $("staging-cleanup-status").textContent = error?.message || String(error);
    } finally {
      busy = false;
      $("staging-cleanup-input").value = "";
      render();
    }
  };
  panel.addEventListener("pbsgui-form-opened", () => load());
  panel.addEventListener("pbsgui-form-closed", () => { revision++; resetSelection(); });
  window.addEventListener("pbsgui-signed-in", () => {
    panel.classList.toggle("hidden", window.pbsgui.user?.role !== "admin");
  });
})();
