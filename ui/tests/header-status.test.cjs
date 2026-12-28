const {test} = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

function app() {
  const events = {};
  class Element {
    constructor(tag) {
      this.tag = tag;
      this.children = [];
      this.dataset = {};
      this.attributes = {};
      this.events = {};
      this.classList = {contains: name => this.className?.split(" ").includes(name)};
    }
    get isConnected() { return this === body || !!this.parentElement?.isConnected; }
    get textContent() { return (this.text || "") + this.children.map(child => child.textContent).join(""); }
    set textContent(value) { this.replaceChildren(); this.text = value; }
    matches(selector) {
      const severity = selector.match(/^\[data-severity="(.*?)"\]$/);
      if (severity) return this.dataset.severity === severity[1];
      return selector.startsWith(".") ? this.classList.contains(selector.slice(1)) : this.tag === selector;
    }
    find(predicate) {
      for (const child of this.children) {
        if (predicate(child)) return child;
        const match = child.find(predicate);
        if (match) return match;
      }
    }
    querySelector(selector) { return this.find(child => child.matches(selector)); }
    append(...children) {
      for (const child of children) {
        child.remove();
        child.parentElement = this;
        this.children.push(child);
      }
    }
    before(child) {
      child.remove();
      child.parentElement = this.parentElement;
      this.parentElement.children.splice(this.parentElement.children.indexOf(this), 0, child);
    }
    replaceWith(child) { this.before(child); this.remove(); }
    replaceChildren(...children) { for (const child of [...this.children]) child.remove(); this.append(...children); }
    remove() {
      if (!this.parentElement) return;
      this.parentElement.children.splice(this.parentElement.children.indexOf(this), 1);
      this.parentElement = null;
    }
    setAttribute(name, value) { this.attributes[name] = value; }
    hasAttribute(name) { return Object.hasOwn(this.attributes, name); }
    addEventListener(event, fn) { this.events[event] = fn; }
    showModal() { this.open = true; }
    close() { this.open = false; this.events.close?.(); }
    focus() { document.activeElement = this; }
  }
  const body = new Element("body");
  const document = {body, createElement: tag => new Element(tag), getElementById: id => body.find(child => child.id === id)};
  const window = {addEventListener: (event, handler) => events[event] = handler};
  vm.runInNewContext(fs.readFileSync(require.resolve("../header-status.js"), "utf8"), {document, window});
  function section(id, title) {
    const nav = new Element("nav"), tab = new Element("button"), view = new Element("section"), heading = new Element("h1");
    tab.id = `tab-${id}`;
    view.id = `${id}-view`;
    tab.textContent = heading.textContent = title;
    nav.append(tab); view.append(heading); body.append(nav, view);
    return {tab, nav, view};
  }
  return {api: window.HeaderStatus, body, document, events, section};
}

const badge = (parent, severity) => parent.querySelector(`[data-severity="${severity}"]`);
const error = {id: "relay-one", severity: "error", title: "SQL Nightly", detail: "Relay DB01 is offline"};
const warning = {id: "credentials", severity: "warning", title: "SQL reporting", detail: "The account has CONTROL SERVER"};

test("each icon shows its own reasons and clears that severity on both headers", () => {
  const {api, body, document, section} = app();
  const {nav, view, tab} = section("sql", "SQL Servers");
  api.replace("sql", "checks", [error, warning]);
  const red = badge(nav, "error");
  assert.equal(red.attributes["aria-label"], "View errors and updates in SQL Servers (1)");
  assert.notEqual(red.parentElement, tab);
  red.onclick();
  const dialog = body.querySelector("dialog");
  assert.match(dialog.textContent, /SQL Nightly.*Relay DB01 is offline/);
  assert.doesNotMatch(dialog.textContent, /CONTROL SERVER/);
  assert.equal(badge(nav, "error"), undefined);
  assert.equal(badge(view, "error"), undefined);
  assert.ok(badge(nav, "warning"));
  dialog.close();
  assert.equal(document.activeElement, tab);
  badge(view, "warning").onclick();
  assert.match(dialog.textContent, /CONTROL SERVER/);
  assert.equal(badge(nav, "warning"), undefined);
  assert.equal(badge(view, "warning"), undefined);
});

test("refresh keeps viewed items clear and a changed or recurring issue appears again", () => {
  const {api, body, section} = app();
  const {nav} = section("jobs", "Jobs");
  api.replace("jobs", "runs", [error]);
  badge(nav, "error").onclick();
  body.querySelector("dialog").close();
  api.replace("jobs", "runs", [{...error}]);
  assert.equal(badge(nav, "error"), undefined);
  api.replace("jobs", "runs", [{...error, revision: 2}]);
  assert.ok(badge(nav, "error"));
  badge(nav, "error").onclick();
  body.querySelector("dialog").close();
  api.replace("jobs", "runs", []);
  api.replace("jobs", "runs", [{...error, revision: 2}]);
  assert.ok(badge(nav, "error"));
});

test("a settings tab acknowledges its own update while other errors remain unread", () => {
  const {api, body, document, section} = app();
  const {nav} = section("settings", "Settings");
  const strip = document.createElement("div"), tab = document.createElement("button");
  tab.textContent = "Available update";
  strip.append(tab); body.append(strip);
  api.mirror("settings", "updates", tab);
  api.section("settings", "updates", "error", "Update RC50 is available");
  api.section("settings", "proxy", "error", "Proxy change failed");
  badge(strip, "error").onclick();
  const dialog = body.querySelector("dialog");
  assert.match(dialog.textContent, /Update RC50/);
  assert.doesNotMatch(dialog.textContent, /Proxy change failed/);
  assert.equal(badge(strip, "error"), undefined);
  assert.ok(badge(nav, "error"));
});

test("viewed task alerts stay cleared through paging and reset on sign-in", () => {
  const {api, body, events, section} = app();
  const {nav} = section("tasks", "Tasks");
  const options = {rememberViewed: true};
  api.replace("tasks", "results", [error], options);
  badge(nav, "error").onclick();
  body.querySelector("dialog").close();
  api.replace("tasks", "results", [], options);
  api.replace("tasks", "results", [error], options);
  assert.equal(badge(nav, "error"), undefined);
  events["pbsgui-signed-in"]();
  api.replace("tasks", "results", [error], options);
  assert.ok(badge(nav, "error"));
});
