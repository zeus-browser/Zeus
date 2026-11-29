import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");

test("Zeus native Observe contracts are shared while runtime commands and tools require Windows QA", () => {
  const coreCargo = read("crates/zephium-core/Cargo.toml");
  const core = read("crates/zephium-core/src/lib.rs");
  const desktop = read("desktop/src/lib.rs");
  assert.match(coreCargo, /^zeus\s*=\s*\[\]/m);
  assert.match(core, /#\[cfg\(feature = "zeus"\)\]\s*pub mod zeus_observe;/);
  for (const tool of ["zeus_model_diagnostics", "zeus_model_control"]) {
    assert.match(desktop, new RegExp(
      `#\\[cfg\\(all\\(\\s*target_os = "windows",\\s*feature = "zeus-native-qa",\\s*feature = "work-product"\\s*\\)\\)\\]\\s*mod ${tool};`,
    ));
  }
  const registration = desktop.match(/let with_qa = \|\| \{\s*desktop_commands!\[([^\]]+)\]/);
  assert.ok(registration);
  for (const command of ["supported", "prepare", "arm", "status", "snapshot", "stop"]) {
    const name = `zeus_observe_qa_${command}`;
    assert.ok(registration[1].includes(`${name},`));
    assert.equal(desktop.split(`${name},`).length - 1, 1, `${name} has another registration`);
  }
  assert.match(desktop, /#\[cfg\(all\(target_os = "windows", feature = "zeus-native-qa"\)\)\]\s*let commands = \{\s*#\[cfg\(test\)\]\s*let _ = export_bindings;\s*with_qa\(\)/);
  assert.match(desktop, /#\[cfg\(not\(test\)\)\]\s*desktop_commands!\[\]/);
  assert.match(desktop, /let specta = specta_builder\(\s*#\[cfg\(test\)\]\s*false,?\s*\);/);
});

test("No live developer tool, CDP, WebView IPC or model token is added by the contract", () => {
  const rust = read("crates/zephium-core/src/zeus_observe.rs");
  const desktop = read("desktop/src/lib.rs");
  const product = JSON.parse(read("zeus/product.json"));
  for (const forbidden of [
    "#[tauri::command]", "#[specta::specta]", "Runtime.callFunctionOn",
    "serde::Serialize", "impl Serialize", "WebviewEngine", "Cookie",
    "XMLHttpRequest", "eval(", "fetch(",
  ]) assert.ok(!rust.includes(forbidden), `unexpected Observe exposure: ${forbidden}`);
  assert.ok(!desktop.includes("zeus_observe::ObserveAuthority"));
  assert.equal(product.developerAgentGoal.status, "windows-qa-selected-tab-numeric-diagnostics-not-product-accepted");
  assert.equal(product.developerAgentGoal.mvp, "one-consented-tab-read-only-observation");
});

test("policy contract remains one-tab, revocable and bound to a specific document generation", () => {
  const rust = read("crates/zephium-core/src/zeus_observe.rs");
  for (const required of [
    "MAX_OBSERVE_LIFETIME", "NEXT_OBSERVE_RECEIPT", "DirectUserConsent::SelectedBrowseTab",
    "BrowseSource::Regular", "document_generation", "navigation_epoch",
    "profile", "space", "tab", "window", "AnotherTabAlreadyObserved",
    "pub fn admits(", "pub fn stop(", "pub fn invalidate_if_changed(",
  ]) assert.ok(rust.includes(required), `missing native authority constraint: ${required}`);
});

test("redaction-first evidence stores only bounded classification enums and refuses stale delivery", () => {
  const rust = read("crates/zephium-core/src/zeus_evidence.rs");
  const core = read("crates/zephium-core/src/lib.rs");
  assert.match(core, /#\[cfg\(feature = "zeus"\)\]\s*pub mod zeus_evidence;/);
  for (const required of ["MAX_FACTS", "MAX_EVENT_COUNT", "SanitizedFact", "DomCategory", "ConsoleSeverity", "NetworkResourceKind", "NetworkOutcome", "LatencyBucket", "SafeReport", "EvidenceBuffer", "authority.admits(", "pub fn finish(", "pub fn clear("]) {
    assert.ok(rust.includes(required), `missing no-secrets evidence safety: ${required}`);
  }
  // Only Rust documentation/comments may mention raw secret-bearing types;
  // data structures and fields contain no dynamic strings or byte arrays.
  const sourceWithoutComments = rust.replace(/\/\/[^\r\n]*/g, "").replace(/\/\*[\s\S]*?\*\//g, "");
  assert.doesNotMatch(sourceWithoutComments, /\bString\b|&str|Vec\s*<\s*u8\s*>|serde::|Serialize|WebView|CDP/);
  assert.doesNotMatch(sourceWithoutComments, /\b(?:url|body|cookie|raw_header)\s*:\s*(?:String|&str|Vec)/);
  assert.doesNotMatch(rust, /\#\[tauri::command\]|\#\[specta::specta\]/);
});
