(() => {
  "use strict";

  const collator = new Intl.Collator(undefined, {numeric: true, sensitivity: "base"});

  function dateEdge(value, end) {
    return new Date(value + (end ? "T23:59:59.999" : "T00:00:00")).getTime() / 1000;
  }

  function rangeEdge(type, value, end) {
    if (value === "") return end ? Infinity : -Infinity;
    return type === "date" ? dateEdge(value, end) : Number(value);
  }

  function matches(column, value, filter) {
    if (column.type === "text") {
      return String(value ?? "").toLocaleLowerCase().includes(filter.query.toLocaleLowerCase());
    }
    if (column.type === "choice") return String(value ?? "") === filter.query;
    return Number.isFinite(value)
      && value >= rangeEdge(column.type, filter.from, false)
      && value <= rangeEdge(column.type, filter.to, true);
  }

  function applyGrid(rows, columns, filters, sort) {
    const filtered = rows.filter(row => columns.every(column => {
      const filter = filters.get(column.key);
      return !filter || matches(column, column.value(row), filter);
    }));
    const column = columns.find(item => item.key === sort?.key);
    if (!column) return filtered;
    return filtered.sort((left, right) => {
      const a = column.value(left), b = column.value(right);
      if (a == null || a === "") return b == null || b === "" ? 0 : 1;
      if (b == null || b === "") return -1;
      const result = typeof a === "number" && typeof b === "number"
        ? a - b : collator.compare(String(a), String(b));
      return sort.descending ? -result : result;
    });
  }

  if (typeof module !== "undefined") module.exports = {applyGrid};
  if (typeof window === "undefined") return;

  function element(tag, label, className) {
    const node = document.createElement(tag);
    if (label) node.textContent = label;
    if (className) node.className = className;
    return node;
  }

  function button(label, className) {
    const node = element("button", label, className);
    node.type = "button";
    return node;
  }

  function addField(form, name, field) {
    const label = element("label", name);
    label.append(field);
    form.append(label);
    return label;
  }

  function input(type, value) {
    const field = element("input");
    field.type = type;
    field.value = value;
    if (type === "number") field.step = "any";
    return field;
  }

  let openPopover = null;
  function dismissFilter() {
    if (openPopover?.matches(":popover-open")) openPopover.hidePopover();
  }
  function editFilter(opener, column, rows, current, save) {
    dismissFilter();
    const popup = element("div", null, "report-column-filter");
    popup.setAttribute("popover", "auto");
    popup.setAttribute("role", "dialog");
    popup.setAttribute("aria-label", `Filter ${column.label}`);
    const form = element("form");
    form.append(element("strong", `Filter ${column.label}`));
    popup.append(form);

    let first, readFilter;
    if (column.type === "choice") {
      const select = element("select");
      const choices = new Set(rows.map(column.value).filter(value => value != null && value !== "").map(String));
      if (current?.query) choices.add(current.query);
      select.append(new Option("All values", ""));
      for (const choice of [...choices].sort(collator.compare)) {
        select.append(new Option(column.display ? column.display(choice) : choice, choice));
      }
      select.value = current?.query || "";
      addField(form, "Value", select);
      first = select;
      readFilter = () => select.value ? {query: select.value} : null;
    } else if (column.type === "text") {
      first = input("search", current?.query || "");
      addField(form, "Contains", first);
      readFilter = () => first.value.trim() ? {query: first.value.trim()} : null;
    } else {
      const isDate = column.type === "date";
      const from = input(column.type, current?.from || "");
      const to = input(column.type, current?.to || "");
      if (column.unit) form.append(element("p", `Enter values in ${column.unit}.`, "muted"));
      let mode;
      if (isDate) {
        mode = element("select");
        mode.append(new Option("Date range", "range"), new Option("On a date", "exact"));
        mode.value = current?.exact ? "exact" : "range";
        addField(form, "Match", mode);
      }
      const startLabel = addField(form, isDate ? "From" : "Minimum", from);
      const endLabel = addField(form, isDate ? "Through" : "Maximum", to);
      if (mode) {
        const sync = () => {
          const exact = mode.value === "exact";
          startLabel.firstChild.textContent = exact ? "Date" : "From";
          endLabel.hidden = exact;
          to.disabled = exact;
        };
        mode.onchange = sync;
        sync();
      }
      first = from;
      readFilter = () => {
        const exact = mode?.value === "exact", end = exact ? from.value : to.value;
        if (!from.value && !end) return null;
        if (rangeEdge(column.type, from.value, false) > rangeEdge(column.type, end, true)) {
          to.setCustomValidity("End of range must be at or after its start.");
          to.reportValidity();
          return undefined;
        }
        return {from: from.value, to: end, exact};
      };
      form.addEventListener("input", () => to.setCustomValidity(""));
    }

    const actions = element("div", null, "report-filter-actions");
    const clear = button("Clear filter"), apply = button("Apply", "primary");
    apply.type = "submit";
    actions.append(clear, apply);
    form.append(actions);
    clear.onclick = () => { save(null); popup.hidePopover(); };
    form.onsubmit = event => {
      event.preventDefault();
      const filter = readFilter();
      if (filter === undefined) return;
      save(filter);
      popup.hidePopover();
    };
    popup.addEventListener("toggle", event => {
      if (event.newState !== "closed") return;
      opener.setAttribute("aria-expanded", "false");
      if (popup.contains(document.activeElement)) opener.focus();
      popup.remove();
      if (openPopover === popup) openPopover = null;
    });
    document.body.append(popup);
    popup.showPopover();
    openPopover = popup;
    opener.setAttribute("aria-expanded", "true");
    const bounds = opener.getBoundingClientRect();
    const left = Math.max(8, Math.min(bounds.right - popup.offsetWidth, window.innerWidth - popup.offsetWidth - 8));
    const top = bounds.bottom + popup.offsetHeight + 12 <= window.innerHeight
      ? bounds.bottom + 4 : Math.max(8, bounds.top - popup.offsetHeight - 4);
    popup.style.left = `${left}px`;
    popup.style.top = `${top}px`;
    first.focus();
  }

  function create(node, columns, renderAction, defaultSort) {
    let rows = [], page = 1, sorting = defaultSort;
    const filters = new Map(), headers = [];
    const wrapper = element("div", null, "data-grid-wrap report-grid-scroll");
    const table = element("table", null, "data-grid report-grid");
    const thead = element("thead"), headerRow = element("tr"), body = element("tbody");
    table.append(thead, body);
    thead.append(headerRow);
    wrapper.append(table);

    const footer = element("div", null, "history-pagination report-grid-footer");
    const status = element("span");
    status.setAttribute("role", "status");
    const pageSize = element("select");
    pageSize.append(new Option("10"), new Option("25"), new Option("50"));
    const previous = button("Previous"), next = button("Next"), clear = button("Clear column filters");
    addField(footer, "Rows per page", pageSize);
    footer.append(status, previous, next, clear);
    node.append(wrapper, footer);

    function selectedRows() {
      return applyGrid(rows, columns, filters, sorting);
    }

    function render() {
      const paged = window.RunHistory.paginate(selectedRows(), page, pageSize.value);
      page = paged.page;
      status.textContent = `${paged.from}–${paged.to} of ${paged.total} · Page ${page} of ${paged.pages}`;
      previous.disabled = page <= 1;
      next.disabled = page >= paged.pages;
      clear.hidden = filters.size === 0;
      for (const {column, header, direction, filter} of headers) {
        const sorted = sorting?.key === column.key;
        if (sorted) header.setAttribute("aria-sort", sorting.descending ? "descending" : "ascending");
        else header.removeAttribute("aria-sort");
        direction.textContent = sorted ? (sorting.descending ? "↓" : "↑") : "↕";
        filter.setAttribute("aria-pressed", String(filters.has(column.key)));
      }
      body.replaceChildren();
      if (!paged.rows.length) {
        const row = element("tr"), cell = element("td", rows.length ? "No matching records." : "No records for this report.", "muted");
        cell.colSpan = columns.length + (renderAction ? 1 : 0);
        row.append(cell);
        body.append(row);
      } else {
        const rendered = paged.rows.map(row => {
          const line = element("tr");
          for (const column of columns) {
            const value = column.value(row);
            const label = value == null || value === "" ? (column.missing || "Not recorded") : column.display ? column.display(value) : String(value);
            const cell = element("td", label, column.wrap ? "report-grid-wrap-text" : null);
            cell.title = label;
            line.append(cell);
          }
          if (renderAction) {
            const cell = element("td", null, "report-grid-actions");
            cell.append(renderAction(row));
            line.append(cell);
          }
          return line;
        });
        body.append(...rendered);
      }
    }

    for (const column of columns) {
      const header = element("th");
      header.scope = "col";
      const controls = element("div", null, "report-grid-header");
      const sort = button(column.label, "report-sort");
      const direction = element("span", "↕");
      direction.setAttribute("aria-hidden", "true");
      sort.append(direction);
      sort.title = `Sort by ${column.label}`;
      sort.onclick = () => {
        sorting = {key: column.key, descending: sorting?.key === column.key && !sorting.descending};
        page = 1;
        render();
      };
      const filter = button(null, "icon-button report-filter-button");
      filter.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3 4h18l-7 8v6l-4 2v-8z"/></svg>';
      filter.title = `Filter ${column.label}`;
      filter.setAttribute("aria-label", filter.title);
      filter.setAttribute("aria-haspopup", "dialog");
      filter.setAttribute("aria-expanded", "false");
      filter.onclick = () => editFilter(filter, column, rows, filters.get(column.key), value => {
        if (value) filters.set(column.key, value);
        else filters.delete(column.key);
        page = 1;
        render();
      });
      controls.append(sort, filter);
      header.append(controls);
      headers.push({column, header, direction, filter});
      headerRow.append(header);
    }
    if (renderAction) {
      const header = element("th", "Logs", "report-grid-actions");
      header.scope = "col";
      headerRow.append(header);
    }

    pageSize.onchange = () => { page = 1; render(); };
    previous.onclick = () => { page--; render(); };
    next.onclick = () => { page++; render(); };
    clear.onclick = () => { filters.clear(); page = 1; render(); };
    render();
    return {
      update(data, resetPage) {
        rows = data;
        if (resetPage) page = 1;
        render();
      },
      rows: selectedRows
    };
  }

  window.ReportGrid = {create, dismissFilter};
})();
