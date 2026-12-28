// Reports read retained summaries; clearing detailed output never erases outcomes.
(() => {
  "use strict";

  function csvCell(value) {
    let text = String(value ?? "");
    if (/^\s*[=+@-]/.test(text) || /^[\t\r]/.test(text)) text = "'" + text;
    return '"' + text.replace(/"/g, '""') + '"';
  }
  function csv(rows) {
    return rows.map(row => row.map(csvCell).join(",")).join("\r\n");
  }
  if (typeof module !== "undefined") module.exports = {csvCell, csv};

  const $ = id => document.getElementById(id);
  const invoke = (...args) => window.pbsgui.invoke(...args);
  const measures = {bytes: value => formatBytes(value), duration: value => window.JobTiming.duration(value)};
  const time = value => new Date(value * 1000).toLocaleString();
  const iso = value => Number.isFinite(value) ? new Date(value * 1000).toISOString() : null;
  const named = value => value ? value[0].toUpperCase() + value.slice(1) : "";
  const count = (key, label) => ({key, label, type: "number", value: row => row[key]});
  const duration = (label, value) => ({key: "runtime", label, type: "number", unit: "seconds", value, display: measures.duration, csvLabel: label + " (seconds)"});
  const bytes = (key, label, value = row => row[key]) => ({key, label, type: "number", unit: "bytes", value, display: measures.bytes, csvLabel: /bytes/i.test(label) ? label : label + " (bytes)"});
  const text = (key, label, value = row => row[key]) => ({key, label, type: "text", value});
  const choice = (key, label, value = row => row[key], display = named) => ({key, label, type: "choice", value, display});
  const jobChoice = () => choice("job", "Job", row => row.job, value => value);
  const date = (key, label, value = row => row[key]) => ({key, label, type: "date", value, display: time, csvLabel: label + " UTC", csvValue: iso});

  const reports = [
    {
      id: "overview", title: "Overview", kind: "history",
      description: "Backup counts, runtimes, sizes and daily activity.",
      columns: [
        text("name", "Job"), count("runs", "Runs"), count("failed", "Failed"),
        duration("Recorded runtime", row => row.measured_runtime ? row.runtime_seconds : null),
        bytes("bytes", "Logical backup bytes", row => row.measured_sizes ? row.bytes : null)
      ],
      data: report => report.jobs
    },
    {
      id: "phases", title: "Phase breakdown", kind: "history",
      description: "Recorded time spent in each backup phase.",
      columns: [text("name", "Phase"), duration("Recorded runtime", row => row.seconds)],
      data: report => report.phases
    },
    {
      id: "runs", title: "Run outcomes", kind: "history",
      description: "Individual backup results, measurements and run logs.",
      columns: [
        date("finished", "Finished"), jobChoice(),
        choice("outcome", "Outcome"), duration("Duration", row => row.duration_seconds),
        bytes("bytes", "Logical bytes", row => row.sizes?.bytes),
        {...text("message", "Result"), wrap: true}
      ],
      data: report => report.runs,
      sort: {key: "finished", descending: true},
      exportRows: rows => [
        ["Finished UTC", "Job", "Outcome", "Duration seconds", "Logical bytes", "Uploaded bytes", "New stored bytes", "Result"],
        ...rows.map(row => [
          iso(row.finished), row.job, row.outcome, row.duration_seconds,
          row.sizes?.bytes, row.sizes?.uploaded_bytes, row.sizes?.stored_bytes, row.message
        ])
      ],
      actions: runActions
    },
    {
      id: "capacity", title: "Drive and datastore capacity", kind: "capacity",
      description: "Space available on sampled engine, SQL Server and PBS storage.",
      columns: [
        {...choice("source", "Source"), display: value => value},
        text("server", "Server", row => row.server || "This engine"),
        text("volume", "Volume", row => row.volume || "Unavailable"),
        bytes("total_bytes", "Total"), bytes("used_bytes", "Used"), bytes("free_bytes", "Free"),
        choice("status", "Status", row => row.status || "unavailable"),
        {...text("error", "Details"), wrap: true, missing: "—"}
      ],
      data: report => report.rows
    },
    {
      id: "retained", title: "Retained SQL staging", kind: "staging",
      description: "SQL staging files kept for upload, reconciliation or recovery.",
      columns: [
        date("recorded_at", "Recorded"), jobChoice(),
        text("database", "Database"), text("operation", "Operation"), choice("state", "State"),
        {...bytes("bytes", "Staged size"), missing: "Unavailable / missing"},
        {...text("path", "Recorded source"), wrap: true}
      ],
      data: report => report.retained?.operations,
      sort: {key: "recorded_at", descending: true}
    },
    {
      id: "cleanup", title: "Staging cleanup", kind: "staging",
      description: "Cleanup outcomes, recovered space and deferred operations.",
      columns: [
        date("last_attempt", "Last attempt", row => row.last_attempt || null),
        jobChoice(), choice("mode", "Reason"),
        choice("status", "Status", row => row.complete ? "finished" : "deferred"),
        bytes("bytes_removed", "Reclaimed"),
        {...text("notes", "Notes", row => row.notes?.join(" · ") || "Completed"), wrap: true}
      ],
      data: report => report.retained?.cleanup,
      sort: {key: "last_attempt", descending: true}
    }
  ];

  const selection = {
    history: {days: "30", job: "", outcome: ""},
    capacity: {source: ""},
    staging: {days: "", job: ""}
  };
  const pages = new Map();
  let active = null, revision = 0, storageRequest = null, knownJobs = new Map();

  function runActions(row) {
    const actions = document.createElement("div");
    actions.className = "history-actions";
    const view = window.RunHistory.icon("eye", "View run log");
    const download = window.RunHistory.icon("download", "Download run log");
    view.disabled = download.disabled = !row.run_id;
    view.onclick = () => {
      showView("jobs");
      viewRun(row.job_id, row.run_id);
    };
    download.onclick = async () => {
      download.disabled = true;
      try {
        await window.RunHistory.download({id: row.job_id, name: row.job}, {
          ...row, status: row.message, timing: {duration_seconds: row.duration_seconds}
        });
      } catch (error) {
        $("report-status").textContent = String(error);
      } finally {
        download.disabled = false;
      }
    };
    actions.append(view, download);
    return actions;
  }

  function renderOverview(report) {
    const summary = report.summary;
    const cards = $("report-summary");
    cards.replaceChildren();
    const values = [
      ["Runs", summary.runs], ["Success", summary.outcomes.success || 0],
      ["Warnings", summary.outcomes.warning || 0], ["Failed", summary.outcomes.failed || 0],
      ["Cancelled", summary.outcomes.cancelled || 0],
      ["Average completed runtime", window.JobTiming.duration(summary.average_seconds)],
      ["Logical backup bytes", summary.measured_sizes ? formatBytes(summary.bytes) : "Not recorded"],
      ["New stored data", summary.measured_sizes ? formatBytes(summary.stored_bytes) : "Not recorded"]
    ];
    for (const [label, value] of values) {
      const card = document.createElement("article");
      card.className = "settings-panel";
      const title = document.createElement("span"), amount = document.createElement("strong");
      title.textContent = label;
      amount.textContent = value;
      card.append(title, amount);
      cards.append(card);
    }
    $("report-overview-coverage").textContent =
      `Size measurements available for ${summary.measured_sizes} of ${summary.runs} runs. New stored data excludes reused chunks.`;

    const chart = $("report-daily");
    chart.replaceChildren();
    if (!report.daily.length) chart.textContent = "No daily activity in this selection.";
    const max = Math.max(1, ...report.daily.map(day => day.runs));
    for (const day of report.daily) {
      const row = document.createElement("div"), label = document.createElement("span");
      const bar = document.createElement("div"), value = document.createElement("span");
      row.className = "report-day";
      label.textContent = iso(day.day).slice(0, 10);
      bar.className = "report-day-bar";
      bar.style.width = `${day.runs / max * 100}%`;
      bar.setAttribute("aria-hidden", "true");
      value.textContent = `${day.runs} ${day.runs === 1 ? "run" : "runs"} · ${day.failed} failed`;
      row.append(label, bar, value);
      chart.append(row);
    }
  }

  function setOptions(picker, first, entries, selected) {
    picker.replaceChildren(new Option(first, ""), ...entries.map(([id, name]) => new Option(name, id)));
    picker.value = entries.some(([id]) => id === selected) ? selected : "";
  }

  function storage() {
    if (storageRequest) return storageRequest;
    const pending = invoke("get_storage_report").finally(() => {
      if (storageRequest === pending) storageRequest = null;
    });
    storageRequest = pending;
    return storageRequest;
  }

  function render(page, resetPage) {
    if (!page.data) return;
    const report = page.report, data = page.data, filter = selection[report.kind];
    let rows = report.data(data) || [];
    if (report.kind === "capacity" && filter.source) rows = rows.filter(row => row.source === filter.source);
    if (report.kind === "staging") {
      const from = filter.days ? Math.floor(Date.now() / 1000) - Number(filter.days) * 86400 : -Infinity;
      rows = rows
        .filter(row => (!filter.job || filter.job === row.job_id) && (from === -Infinity || (row.recorded_at || row.last_attempt || 0) >= from))
        .map(row => ({...row, job: page.jobs.get(row.job_id) || row.job_id}));
    }
    if (report.id === "overview") renderOverview(data);
    page.grid.update(rows, resetPage);
    $("report-export").disabled = false;
  }

  function reportStamp(page) {
    const data = page.data;
    if (!data) return "";
    return `Updated ${time(data.generated_at)}${data.truncated ? " · showing the newest 10,000 matching runs" : ""}`;
  }

  function renderNotes(page) {
    $("report-status").textContent = reportStamp(page);
    const data = page.data;
    $("report-coverage").textContent = page.report.kind === "staging" ? data?.retained?.note || "" : data?.coverage || "";
    const messages = page.report.kind === "history"
      ? data?.errors?.map(error => `${error.job}: ${error.error}`) || []
      : page.report.kind === "staging" && data?.retained?.error ? [data.retained.error] : [];
    $("report-errors").textContent = messages.join("\n");
  }

  function loadFilters(page) {
    const filter = selection[page.report.kind];
    if (page.report.kind === "capacity") {
      const sources = [...new Set((page.data?.rows || []).map(row => row.source).filter(Boolean))].sort();
      setOptions($("report-source"), "All sources", sources.map(value => [value, value]), filter.source);
      filter.source = $("report-source").value;
    } else {
      const jobs = new Map(page.data ? page.jobs : knownJobs);
      if (page.report.kind === "staging") {
        for (const row of page.report.data(page.data || {}) || []) {
          if (row.job_id && !jobs.has(row.job_id)) jobs.set(row.job_id, row.job_id);
        }
      }
      setOptions($("report-job"), "All jobs", [...jobs.entries()], filter.job);
      filter.job = $("report-job").value;
    }
  }

  async function load(resetPage = false) {
    const page = active;
    if (!page) return;
    const update = ++revision, user = window.pbsgui.user;
    const current = () => active === page && update === revision && user === window.pbsgui.user;
    const kind = page.report.kind, filter = selection[kind];
    const scope = () => kind === "history" ? JSON.stringify(filter) : kind;
    const hasCurrentData = () => page.data && page.scope === scope();
    $("report-content").hidden = !hasCurrentData();
    $("report-status").textContent = hasCurrentData() ? "Refreshing report…" : "Loading report…";
    $("report-content").setAttribute("aria-busy", "true");
    $("report-refresh").disabled = true;
    $("report-export").disabled = true;
    try {
      let data, jobs;
      if (kind === "history") {
        jobs = await invoke("list_jobs");
        if (!current()) return;
        if (!jobs.some(job => job.id === filter.job)) filter.job = "";
        data = await invoke("get_reports", {
          days: Number(filter.days), jobId: filter.job || null, outcome: filter.outcome || null
        });
      } else if (kind === "capacity") {
        data = await storage();
        jobs = [];
      } else {
        [jobs, data] = await Promise.all([invoke("list_jobs"), storage()]);
      }
      if (!current()) return;
      window.HeaderStatus?.section("reports",page.report.id,null);
      if (data.loading) {
        $("report-status").textContent = data.message || "Storage collection is in progress. Refresh shortly.";
        return;
      }
      page.data = data;
      page.scope = scope();
      page.jobs = new Map(jobs.map(job => [job.id, job.name]));
      if (kind !== "capacity") knownJobs = page.jobs;
      loadFilters(page);
      render(page, resetPage);
      renderNotes(page);
    } catch (error) {
      if (current()) {
        $("report-status").textContent = String(error);
        window.HeaderStatus?.section("reports",page.report.id,"error",`${page.report.title} could not be loaded`,String(error));
      }
    } finally {
      if (current()) {
        $("report-content").removeAttribute("aria-busy");
        $("report-content").hidden = !hasCurrentData();
        $("report-refresh").disabled = false;
        $("report-export").disabled = !hasCurrentData();
      }
    }
  }

  function open(id, navigate = true) {
    const page = pages.get(id);
    if (!page) return home(navigate);
    if (navigate && location.hash !== `#reports/${id}`) history.pushState(null, "", `#reports/${id}`);
    window.ReportGrid.dismissFilter();
    active = page;
    $("reports-home").hidden = true;
    $("report-detail").hidden = false;
    $("report-title").textContent = page.report.title;
    $("report-title").focus();
    $("report-job-label").hidden = page.report.kind === "capacity";
    $("report-history-period-label").hidden = page.report.kind !== "history";
    $("report-staging-period-label").hidden = page.report.kind !== "staging";
    $("report-outcome-label").hidden = page.report.kind !== "history";
    $("report-source-label").hidden = page.report.kind !== "capacity";
    $("report-overview").hidden = id !== "overview";
    for (const [key, view] of pages) view.node.hidden = key !== id;
    $("report-history-period").value = selection.history.days;
    $("report-staging-period").value = selection.staging.days;
    $("report-outcome").value = selection.history.outcome;
    loadFilters(page);
    renderNotes(page);
    return load();
  }

  function home(navigate = true) {
    const previous = active;
    window.ReportGrid.dismissFilter();
    active = null;
    revision++;
    if (navigate && location.hash !== "#reports") history.pushState(null, "", "#reports");
    $("report-detail").hidden = true;
    $("reports-home").hidden = false;
    $("report-content").removeAttribute("aria-busy");
    if (navigate && previous) previous.card.focus();
  }

  function download() {
    if (!active?.data) return;
    const report = active.report, rows = active.grid.rows();
    const output = report.exportRows ? report.exportRows(rows) : [
      report.columns.map(column => column.csvLabel || column.label),
      ...rows.map(row => report.columns.map(column => {
        const value = column.value(row);
        return column.csvValue ? column.csvValue(value) : value;
      }))
    ];
    window.RunHistory.saveText(`pbsgui-${report.id}.csv`, csv(output), "text/csv;charset=utf-8");
  }

  window.addEventListener("DOMContentLoaded", () => {
    const panel = document.createElement("section");
    panel.id = "reports-view";
    panel.className = "hidden";
    panel.innerHTML = `
      <section id="reports-home" aria-labelledby="reports-heading">
        <div class="section-head"><h1 id="reports-heading">Reports</h1></div>
        <div id="report-cards" class="settings-layout"></div>
      </section>
      <section id="report-detail" aria-labelledby="report-title" hidden>
        <div class="section-head">
          <button id="report-back" type="button">Back to reports</button>
          <h1 id="report-title" tabindex="-1"></h1>
        </div>
        <div class="report-toolbar">
          <div class="history-filters report-toolbar-filters">
            <label id="report-history-period-label">Period
              <select id="report-history-period">
                <option value="7">Last 7 days</option>
                <option value="30">Last 30 days</option>
                <option value="90">Last 90 days</option>
                <option value="365">Last 365 days</option>
              </select>
            </label>
            <label id="report-staging-period-label" hidden>Period
              <select id="report-staging-period">
                <option value="">Any date</option>
                <option value="7">Last 7 days</option>
                <option value="30">Last 30 days</option>
                <option value="90">Last 90 days</option>
                <option value="365">Last 365 days</option>
              </select>
            </label>
            <label id="report-job-label">Job<select id="report-job"><option value="">All jobs</option></select></label>
            <label id="report-outcome-label">Outcome
              <select id="report-outcome">
                <option value="">All outcomes</option>
                <option value="success">Success</option>
                <option value="warning">Warning</option>
                <option value="failed">Failed</option>
                <option value="cancelled">Cancelled</option>
                <option value="paused">Paused</option>
                <option value="skipped">Skipped</option>
              </select>
            </label>
            <label id="report-source-label" hidden>Source<select id="report-source"><option value="">All sources</option></select></label>
          </div>
          <div class="report-toolbar-actions">
            <button id="report-refresh" type="button">Refresh</button>
            <button id="report-export" type="button" disabled>Download CSV</button>
          </div>
        </div>
        <p id="report-status" role="status"></p>
        <div id="report-content">
          <div id="report-overview" hidden>
            <div id="report-summary" class="report-summary"></div>
            <p id="report-overview-coverage" class="muted"></p>
            <h2>Daily runs (UTC)</h2>
            <div id="report-daily"></div>
            <h2>Jobs</h2>
          </div>
          <div id="report-grids"></div>
          <p id="report-coverage" class="muted"></p>
          <p id="report-errors" class="settings-status" role="status"></p>
        </div>
      </section>`;
    document.querySelector("main").append(panel);

    for (const report of reports) {
      const card = document.createElement("article");
      card.className = "settings-panel pbsgui-editor-card report-card";
      const heading = document.createElement("h2"), description = document.createElement("p");
      heading.textContent = report.title;
      description.textContent = report.description;
      const view = document.createElement("button");
      view.type = "button";
      view.textContent = "View";
      view.setAttribute("aria-label", `View ${report.title}`);
      view.onclick = () => open(report.id);
      card.append(heading, description, view);
      $("report-cards").append(card);
      const node = document.createElement("div");
      node.id = `report-grid-${report.id}`;
      node.hidden = true;
      $("report-grids").append(node);
      const grid = window.ReportGrid.create(node, report.columns, report.actions, report.sort);
      pages.set(report.id, {report, node, grid, card: view, jobs: new Map(), data: null});
    }

    $("report-back").onclick = () => home();
    $("report-refresh").onclick = () => load();
    $("report-export").onclick = download;
    $("report-history-period").onchange = event => { selection.history.days = event.target.value; load(true); };
    $("report-outcome").onchange = event => { selection.history.outcome = event.target.value; load(true); };
    $("report-job").onchange = event => {
      if (!active) return;
      selection[active.report.kind].job = event.target.value;
      if (active.report.kind === "history") load(true);
      else render(active, true);
    };
    $("report-staging-period").onchange = event => {
      selection.staging.days = event.target.value;
      if (active) render(active, true);
    };
    $("report-source").onchange = event => {
      selection.capacity.source = event.target.value;
      if (active) render(active, true);
    };
    window.addEventListener("pbsgui-signed-in", () => {
      home(false);
      storageRequest = null;
      knownJobs = new Map();
      for (const page of pages.values()) {
        page.data = null;
        page.jobs = new Map();
        page.grid.update([], true);
      }
      $("report-summary").replaceChildren();
      $("report-daily").replaceChildren();
      $("report-overview-coverage").textContent = "";
    });
    window.Reports = {home, route: id => open(id, false)};
  });
})();
