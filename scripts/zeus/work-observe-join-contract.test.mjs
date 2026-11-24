import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");

test("Work reuses the existing native engine for a QA-only readiness and local lease, without model exposure", () => {
  const work = read("desktop/src/work_product.rs");
  const owner = read("desktop/src/zeus_work_observe.rs");
  const desktop = read("desktop/src/lib.rs");
  assert.match(work, /native_observe_engine: std::sync::Arc<zephium_engine::WebviewEngine>/);
  assert.match(work, /let native_observe_engine = engine.clone\(\);/);
  assert.match(work, /pub\(crate\) async fn developer_observe_preflight\(/);
  assert.match(work, /\.preflight_selected\(shell, &self.native_observe_engine\)/);
  assert.ok((work.match(/self.operations\s*\.developer_observe_preflight_allowed\(\)/g) ?? []).length >= 1);
  const operations = read("desktop/src/work_operations.rs");
  assert.match(operations, /pub\(crate\) fn developer_observe_preflight_allowed\(&self\)/);
  assert.match(operations, /!registry.closing[\s\S]*registry.preference.is_none\(\)[\s\S]*registry.ai_enabled[\s\S]*registry.work_enabled/);
  assert.match(owner, /pub\(crate\) async fn preflight_selected\(/);
  const qaCheck = desktop.slice(desktop.indexOf("async fn zeus_observe_qa_prepare("), desktop.indexOf("fn zeus_observe_qa_stop("));
  assert.match(qaCheck, /work\.developer_observe_preflight\(&shell\)\.await/);
  assert.match(qaCheck, /feature = "zeus-native-qa"/);
  assert.ok(!desktop.includes("ObserveAuthority::start("));
  assert.ok(!desktop.includes("EvidenceBuffer::begin("));
  assert.match(work, /pub\(crate\) async fn developer_observe_arm\(/);
  assert.match(work, /pub\(crate\) async fn developer_observe_status\(/);
  assert.doesNotMatch(owner, /\#\[tauri::command\]|\#\[specta::specta\]|Runtime.callFunctionOn/);
});

test("native preflight checks shell/engine/shell/engine/shell and refuses mismatched identity", () => {
  const owner = read("desktop/src/zeus_work_observe.rs");
  const preflight = owner.slice(owner.indexOf("async fn attest_selected("), owner.indexOf("async fn query_shell("));
  assert.match(preflight, /let first = query_shell\(shell\)\.await\?/);
  assert.match(preflight, /let first_native = query_engine\(engine, first\)\.await\?/);
  assert.match(preflight, /let second = query_shell\(shell\)\.await\?/);
  assert.match(preflight, /let second_native = query_engine\(engine, second\)\.await\?/);
  assert.match(preflight, /let third = query_shell\(shell\)\.await\?/);
  assert.match(preflight, /join_read_only\(first, first_native, second, second_native, third\)/);
  assert.match(preflight, /guard.current\(\)/);
  assert.match(preflight, /guard.scope\(first\)/);
  assert.match(owner, /first != second[\s\S]*first != third[\s\S]*first_native != second_native/);
  assert.match(owner, /first.profile != first_native.profile/);
  assert.match(owner, /first.tab != first_native.tab/);
  assert.match(owner, /first_native.committed_epoch != first_native.committed_generation/);
});

test("every actor response is timeout bounded and Stop/invalidation revoke in-flight preflight", () => {
  const owner = read("desktop/src/zeus_work_observe.rs");
  assert.match(owner, /const PROBE_WAIT: Duration = Duration::from_millis\(350\);/);
  assert.ok((owner.match(/recv_timeout\(PROBE_WAIT\)/g) ?? []).length === 2);
  assert.ok(owner.includes("state.revocations.checked_add(1)"));
  assert.ok(owner.includes("fn revoke(state: &mut Session)"));
  assert.match(owner, /fn work_stop_and_tab_invalidation_retire_inflight_preflight_revision\(/);
  assert.match(owner, /fn revision_overflow_permanently_refuses_future_preflight\(/);
  const product = JSON.parse(read("zeus/product.json"));
  assert.equal(product.developerAgentGoal.status, "windows-qa-selected-tab-numeric-diagnostics-not-product-accepted");
  assert.equal(product.developerAgentGoal.nativeWitnessStatus, "qa-native-selected-scope-and-committed-document-rechecked");
});
