const {test} = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../..");
const forbidden = [
  /\b(?:access|licensing|ui)\.cormierconsulting\.io\b/i,
  /\b(?:CORMIER_ACCESS|COMMON_UI)_[A-Z_]+\b/,
  /@cormier(?:-solutions-llc)?\//i,
  /\/_cui\b/,
  /\bcui-[a-z]/,
];

function files(directory) {
  return fs.readdirSync(directory, {withFileTypes: true}).flatMap(entry => {
    if (["tests", "target", "node_modules", "binaries", "gen"].includes(entry.name)) return [];
    const filename = path.join(directory, entry.name);
    return entry.isDirectory() ? files(filename) : /\.(?:rs|js|css|html|json|toml|ps1|psm1|sh)$/.test(entry.name) ? [filename] : [];
  });
}

test("shipped application sources remain independent of suite services and SDKs", () => {
  const sources = ["ui", "crates", "src-tauri", "scripts"].flatMap(directory => files(path.join(root, directory)));
  sources.push(path.join(root, "Cargo.toml"), path.join(root, "Cargo.lock"));
  for (const filename of sources) {
    const text = fs.readFileSync(filename, "utf8");
    for (const pattern of forbidden) {
      assert.doesNotMatch(text, pattern, `${path.relative(root, filename)} contains a suite dependency`);
    }
  }
});
