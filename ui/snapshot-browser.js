(() => {
  "use strict";

  const $ = id => document.getElementById(id);
  const invoke = (...args) => window.pbsgui.invoke(...args);
  let response = null, generation = 0, user = null;
  const mode = () => $("browse-mode").value;

  function option(value, label) {
    const node = document.createElement("option");
    node.value = value;
    node.textContent = label;
    return node;
  }

  const group = row => `${row.snapshot.backup_type}/${row.snapshot.backup_id}`;
  const host = row => row.sql_host || group(row);
  const key = row => mode() === "job" ? row.job_id || "(unassigned)" : host(row);

  function renderFilters() {
    const filter = $("browse-snapshot-filter");
    const previous = filter.value;
    $("browse-snapshot-filter-label").firstChild.textContent = mode() === "job" ? "Job " : "Host / backup group ";
    const names = new Map((response?.rows || []).map(row => [key(row), mode() === "job" ? row.job_name || "No saved job" : host(row)]));
    filter.replaceChildren(option("", mode() === "job" ? "All jobs and unassigned" : "All hosts / groups"),
      ...[...names].sort((a,b) => a[1].localeCompare(b[1])).map(([id, name]) => option(id, name)));
    if (names.has(previous)) filter.value = previous;
  }

  function nativeLink() {
    if (!response?.host) return null;
    const link = document.createElement("a");
    const host = response.host.includes(":") && !response.host.startsWith("[") ? `[${response.host}]` : response.host;
    try { link.href = new URL(`https://${host}:${response.port}/`).href; }
    catch { return null; }
    link.target = "_blank";
    link.rel = "noopener";
    link.textContent = "Open PBS restore tools";
    return link;
  }

  async function exportSql(row) {
    const destination = await invoke("pick_destination");
    if (!destination) return;
    const creds = await destCredsFor(destination);
    if (creds === "cancel") return;
    const recoveryKey = $("browse-snapshot-key").value.trim() || null;
    $("browse-snapshot-key").value = "";
    streamRun(`Exporting SQL backup ${row.snapshot.backup_id}`, "restore_pbs_snapshot",
      {snapshot:row.snapshot,recoveryKey,files:null,destination,...creds});
  }

  function render() {
    const list = $("snapshots-list");
    list.replaceChildren();
    const filter = $("browse-snapshot-filter").value;
    const rows = (response?.rows || []).filter(row => !filter || key(row) === filter);
    if (!rows.length) {
      list.append(placeholderDiv(response ? "No visible snapshots match this selection." : "Choose a configured PBS repository."));
      return;
    }
    for (const row of rows) {
      const line = document.createElement("div");
      line.className = "snap-row";
      const title = document.createElement("span");
      title.textContent = [row.sql_host, group(row), row.database, row.snapshot.namespace || "Root",
        new Date(row.snapshot.backup_time * 1000).toLocaleString(), row.size == null ? null : formatBytes(row.size)].filter(Boolean).join(" · ");
      const actions = document.createElement("span");
      actions.className = "snap-actions";
      const isAdmin = window.pbsgui.user?.role === "admin";
      if (row.category === "files") {
        actions.append(mkbtn("Browse files", "", () => loadFiles(null, row.snapshot.backup_time, row.snapshot.backup_time, row.snapshot)));
      } else if (row.category === "sql" && isAdmin) {
        if (row.job_id && row.database && !row.log) {
          actions.append(mkbtn("Restore to SQL instance", "", () => restoreSqlFull(row.job_id, row.database, row.snapshot.backup_time)));
        }
        actions.append(mkbtn("Save SQL backup to file", "", () => exportSql(row)));
      } else {
        const link = nativeLink();
        if (link) actions.append(link);
      }
      if (mode() === "job") title.textContent = `${row.job_name || "No saved job"} · ${title.textContent}`;
      const archives = document.createElement("div");
      archives.className = "muted";
      archives.textContent = (row.archives || []).join(", ");
      const details = document.createElement("div");
      details.append(title, archives);
      line.append(details, actions);
      list.append(line);
    }
  }

  function renderMode() {
    const jobRestore = mode() === "restore-points";
    $("browse-pbs-label").classList.toggle("hidden", jobRestore);
    $("browse-snapshot-filter-label").classList.toggle("hidden", jobRestore);
    $("browse-snapshot-key-panel").classList.toggle("hidden", jobRestore || window.pbsgui.user?.role !== "admin");
    $("browse-job-label").classList.toggle("hidden", !jobRestore);
    if (!jobRestore) { $("restore-all").disabled = window.pbsgui.user?.role !== "admin"; $("restore-selected").disabled = $("restore-all").disabled; }
    if (jobRestore) {
      $("browse-snapshot-status").textContent = "";
      $("snapshots-list").replaceChildren(placeholderDiv("Choose a job to see its restore points."));
      onBrowseJobChange();
    } else {
      $("browse-db-label").classList.add("hidden");
      renderFilters();
      render();
    }
    $("files-panel").classList.add("hidden");
  }

  async function load() {
    const selected = $("browse-pbs").value;
    const active = ++generation;
    const account = window.pbsgui.user;
    $("files-panel").classList.add("hidden");
    if (!selected) { response = null; render(); return; }
    $("browse-snapshot-status").textContent = "Loading snapshots from PBS…";
    try {
      const result = await invoke("browse_pbs_snapshots", {serverId:selected});
      if (generation !== active || account !== window.pbsgui.user || mode() === "restore-points") return;
      response = result;
      const errors = result.errors || [];
      $("browse-snapshot-status").textContent = errors.length ? errors.join(" ") : `${result.rows.length} snapshots · ${result.datastore}`;
      sectionIssue("browse","pbs-catalog",errors.length?"warning":null,"Some PBS snapshots could not be loaded",errors.join(" "));
      renderFilters();
      render();
    } catch (error) {
      if (generation !== active || account !== window.pbsgui.user) return;
      response = null;
      $("browse-snapshot-status").textContent = String(error);
      sectionIssue("browse","pbs-catalog","error","Could not load PBS snapshots",String(error));
      renderFilters();
      render();
    }
  }

  async function open() {
    const active = ++generation, account = window.pbsgui.user;
    if (user !== account) {
      user = account;
      response = null;
      $("browse-pbs").replaceChildren();
      $("browse-snapshot-key").value = "";
    }
    try {
      const servers = await invoke("list_pbs_servers");
      if (generation !== active || account !== window.pbsgui.user) return;
      const select = $("browse-pbs"), previous = select.value;
      select.replaceChildren(...servers.map(server => option(server.id, server.name)));
      if (servers.some(server => server.id === previous)) select.value = previous;
      renderMode();
      if (mode() !== "restore-points") await load();
    } catch (error) {
      if (generation === active) $("browse-snapshot-status").textContent = String(error);
    }
  }

  window.SnapshotBrowser = {open, load};
  $("browse-mode").onchange = () => {
    generation++;
    $("browse-snapshot-key").value = "";
    renderMode();
    if (mode() !== "restore-points" && !response) load();
  };
  $("browse-pbs").onchange = () => { response = null; $("browse-snapshot-key").value = ""; render(); load(); };
  $("browse-snapshot-filter").onchange = render;
})();
