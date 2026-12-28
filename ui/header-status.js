(() => {
  "use strict";

  const $ = id => document.getElementById(id);
  const scopes = new Map();
  const mirrors = new Map();
  const groups = new WeakMap();
  const levels = {error: "errors and updates", warning: "warnings"};
  let dialog, heading, list, returnFocus;

  function entries(scope, source) {
    const sources = scopes.get(scope);
    if (!sources) return [];
    const sets = source === undefined ? [...sources.values()] : [sources.get(source)];
    return sets.flatMap(items => [...(items?.values() || [])]).filter(item => !item.hidden);
  }

  function detach(header, group) {
    if (!group) return;
    group.remove();
    const anchor = header.parentElement;
    if (anchor?.classList.contains("header-status-anchor")) anchor.replaceWith(header);
    groups.delete(header);
  }

  function renderHeader(header, items, render) {
    if (!header?.parentElement) return;
    let group = groups.get(header);
    const unread = items.filter(item => !item.viewed);
    if (!unread.length) {
      detach(header, group);
      return;
    }
    if (!group) {
      group = document.createElement("span");
      group.className = "header-status-group";
      groups.set(header, group);
    }
    if (header.matches("button")) {
      let anchor = header.parentElement;
      if (!anchor.classList.contains("header-status-anchor")) {
        anchor = document.createElement("span");
        anchor.className = "header-status-anchor";
        header.before(anchor);
        anchor.append(header);
      }
      if (group.parentElement !== anchor) anchor.append(group);
    } else if (group.parentElement !== header) {
      header.append(group);
    }

    for (const [severity, label] of Object.entries(levels)) {
      const matching = unread.filter(item => item.severity === severity);
      let button = group.querySelector(`[data-severity="${severity}"]`);
      if (!matching.length) {
        button?.remove();
        continue;
      }
      if (!button) {
        button = document.createElement("button");
        button.type = "button";
        button.className = "header-status";
        button.textContent = "!";
        button.dataset.severity = severity;
        button.setAttribute("aria-haspopup", "dialog");
        group.append(button);
      }
      const name = header.textContent.trim().replace(/\s*!+\s*$/, "");
      const accessibleLabel = `View ${label} in ${name} (${matching.length})`;
      button.title = accessibleLabel;
      button.setAttribute("aria-label", accessibleLabel);
      button.onclick = () => view(header, name, label, matching, render);
    }
  }

  function render(scope) {
    const redraw = () => render(scope);
    if (typeof scope !== "string") {
      renderHeader(scope, entries(scope), redraw);
      return;
    }
    const items = entries(scope);
    renderHeader($(`tab-${scope}`), items, redraw);
    renderHeader($(`${scope}-view`)?.querySelector("h1"), items, redraw);
    for (const [header, filter] of mirrors) {
      if (!header.isConnected) mirrors.delete(header);
      else if (filter.scope === scope) renderHeader(header, entries(scope, filter.source), redraw);
    }
  }

  function replace(scope, source, items, {rememberViewed = false} = {}) {
    if (!scopes.has(scope)) scopes.set(scope, new Map());
    const sources = scopes.get(scope);
    const previous = sources.get(source);
    const current = new Map();
    for (const item of items) {
      const old = previous?.get(item.id);
      const same = old?.severity === item.severity && old.title === item.title &&
        old.detail === item.detail && old.revision === item.revision;
      current.set(item.id, {...item, viewed: same && old.viewed});
    }
    // Terminal task results can leave the current page without being resolved.
    if (rememberViewed) {
      for (const [id, item] of previous || []) {
        if (item.viewed && !current.has(id)) current.set(id, {...item, hidden: true});
      }
    }
    if (current.size) sources.set(source, current);
    else sources.delete(source);
    render(scope);
    if (!sources.size) scopes.delete(scope);
  }

  function section(scope, source, severity, title, detail) {
    replace(scope, source, severity ? [{id: source, severity, title, detail}] : []);
  }

  function mirror(scope, source, header) {
    if (!header || mirrors.has(header)) return;
    mirrors.set(header, {scope, source});
    render(scope);
  }

  function createDialog() {
    dialog = document.createElement("dialog");
    dialog.className = "pbsgui-form-dialog header-issues";
    dialog.setAttribute("aria-labelledby", "header-issues-title");
    const header = document.createElement("div");
    header.className = "pbsgui-form-dialog-header";
    heading = document.createElement("h2");
    heading.id = "header-issues-title";
    const close = document.createElement("button");
    close.type = "button";
    close.textContent = "Close";
    close.autofocus = true;
    close.onclick = () => dialog.close();
    header.append(heading, close);
    const body = document.createElement("div");
    body.className = "pbsgui-form-dialog-body";
    list = document.createElement("ul");
    body.append(list);
    dialog.append(header, body);
    dialog.addEventListener("close", () => {
      list.replaceChildren();
      if (returnFocus?.isConnected) returnFocus.focus();
      returnFocus = null;
    });
    document.body.append(dialog);
  }

  function view(header, name, label, matching, render) {
    if (!dialog) createDialog();
    heading.textContent = `${label[0].toUpperCase() + label.slice(1)} in ${name}`;
    list.replaceChildren(...matching.map(issue => {
      const row = document.createElement("li");
      const title = document.createElement("strong");
      title.textContent = issue.title;
      row.append(title);
      if (issue.detail) {
        const detail = document.createElement("p");
        detail.textContent = issue.detail;
        row.append(detail);
      }
      return row;
    }));
    if (!header.matches("button") && !header.hasAttribute("tabindex")) header.setAttribute("tabindex", "-1");
    returnFocus = header;
    dialog.showModal();
    for (const issue of matching) issue.viewed = true;
    render();
  }

  function reset() {
    if (dialog?.open) dialog.close();
    const previous = [...scopes.keys()];
    scopes.clear();
    for (const scope of previous) render(scope);
  }

  window.HeaderStatus = {replace, section, mirror, mark: (header, severity, label) => {
    if (header) section(header, "status", severity, label);
  }};
  window.addEventListener("pbsgui-signed-in", reset);
})();
