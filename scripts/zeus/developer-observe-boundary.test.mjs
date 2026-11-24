import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");

test("Zeus native Observe contract is QA-only and not part of ordinary core builds", () => {
  const coreCargo = read("crates/zephium-core/Cargo.toml");
  const core = read("crates/zephium-core/src/lib.rs");
  const desktopCargo = read("desktop/Cargo.toml");
  assert.match(coreCargo, /^zeus-developer-observe-contract\s*=\s*\[\]/m);
  assert.match(core, /\#\[cfg\(feature = "zeus-developer-observe-contract"\)\]\s*pub mod zeus_observe;/);
  assert.match(desktopCargo, /^zeus-native-qa\s*=\s*\[[\s\S]*?"zephium-core\/zeus-developer-observe-contract",/m);
  assert.doesNotMatch(desktopCargo, /^default\s*=\s*\[[^\]]*"zephium-core\/zeus-developer-observe-contract"/m);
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
  assert.match(core, /\#\[cfg\(feature = "zeus-developer-observe-contract"\)\]\s*pub mod zeus_evidence;/);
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
