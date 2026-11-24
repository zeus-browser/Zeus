import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");

test("Windows Zeus Native QA inherits upstream Work runtime, not a separate model runtime", () => {
  const cargo = read("desktop/Cargo.toml");
  const desktop = read("desktop/src/lib.rs");
  const provider = read("desktop/src/work_provider.rs");
  assert.match(cargo, /default\s*=\s*\["work-product"/);
  for (const dependency of ["zephium-app/work-runtime", "dep:zephium-agentic", "dep:zephium-agent-controller", "dep:zephium-agent-runtime", "dep:zephium-work-composition"]) {
    assert.ok(cargo.includes(dependency), `Work dependency: ${dependency}`);
  }
  assert.match(desktop, /work_product::install\(/);
  assert.match(desktop, /work_product::work_operation/);
  assert.match(provider, /NativeWorkComposition::new\(engine\.clone\(\), store\)/);
  assert.match(provider, /grant\.validate\(\)\?/);
});

test("existing Windows WebView2 observation is a fixed, document-sensitive reader, not unrestricted AI CDP", () => {
  const reader = read("crates/zephium-engine/src/platform/windows/browse_reader.rs");
  for (const evidence of ["isolated world", "Runtime.callFunctionOn", "userGesture: false", "SemanticWorldName", "get_frame_tree_command", "forget_document", "pub(crate) fn read(", "pub(crate) fn begin_load(", "pub(crate) fn commit("]) {
    assert.ok(reader.includes(evidence), `expected native observation evidence: ${evidence}`);
  }
  assert.match(reader, /read\(&self, epoch: u64/);
  assert.match(reader, /fn act\(/);
});

test("Work can be disabled by the owner and only valid privileged Work operations can run", () => {
  const work = read("desktop/src/work_product.rs");
  const provider = read("desktop/src/work_provider.rs");
  for (const source of ["ai.enabled", "work.enabled", "WorkOperations::with_enablement", "selected_work", "WorkCommandId"]) {
    assert.ok(work.includes(source));
  }
  assert.match(provider, /WorkRuntimeIntent::BeginAgent/);
  assert.match(provider, /command\.version != 1/);
  assert.match(provider, /WorkOperationV1::ReadPublic[\s\S]*?Err\(WorkError::Unavailable\)/);
});

test("Zeus native Developer Agent stays unimplemented until authenticated, scoped Observe readiness", () => {
  const product = JSON.parse(read("zeus/product.json"));
  const target = read("docs/zeus/NATIVE_DEVELOPER_AGENT_TARGET.md");
  const credentials = read("desktop/src/browser_credentials.rs");
  const browser = read("crates/zephium-engine/src/host/construction.rs");
  assert.equal(product.developerAgentGoal.status, "windows-qa-selected-tab-numeric-diagnostics-not-product-accepted");
  assert.equal(product.developerAgentGoal.liminalRequired, false);
  assert.equal(product.developerAgentGoal.mvp, "one-consented-tab-read-only-observation");
  assert.ok(product.developerAgentGoal.prerequisites.includes("identity-and-password-feasibility"));
  assert.match(target, /Phase 0: Reuse/);
  assert.match(target, /Phase 1: Read-only one-tab MVP/);
  assert.match(credentials, /\#\[cfg\(not\(target_os = "macos"\)\)\][\s\S]*?system_password_autofill: false/);
  assert.match(browser, /with_general_autofill_enabled\(false\)/);
  assert.ok(product.gates.includes("native-developer-agent-read-only-observe"));
  assert.equal(product.releaseEnabled, false);
});
