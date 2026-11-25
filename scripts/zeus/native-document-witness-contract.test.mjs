import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");

test("the native document and selected-tab witness features are isolated to Zeus QA", () => {
  const desktopCargo = read("desktop/Cargo.toml");
  const engineCargo = read("crates/zephium-engine/Cargo.toml");
  const appCargo = read("crates/zephium-app/Cargo.toml");
  assert.match(engineCargo, /^zeus-native-document-witness\s*=\s*\[\]/m);
  assert.match(appCargo, /^zeus-observe-shell-witness\s*=\s*\[\]/m);
  const qa = desktopCargo.match(/^zeus-native-qa\s*=\s*\[([\s\S]*?)\]/m)?.[1];
  assert.ok(qa);
  assert.ok(qa.includes('"zephium-engine/zeus-native-document-witness"'));
  assert.ok(qa.includes('"zephium-app/zeus-observe-shell-witness"'));
});

test("native witness refuses stale navigation, private partitions and unpresented page", () => {
  const tracker = read("crates/zephium-engine/src/navigation_epoch.rs");
  const host = read("crates/zephium-engine/src/host/zeus_document_witness.rs");
  assert.ok(tracker.includes("zeus_observe_committed_epoch"));
  assert.ok(tracker.includes("state.activity == Some(NavigationActivity(current.epoch.0))"));
  assert.ok(tracker.includes("!current.document_replaced"));
  assert.ok(host.includes("Partition::Default(profile) | Partition::Persistent(profile)"));
  assert.ok(host.includes("*profile == expected_profile"));
  assert.ok(host.includes("view.presentable"));
  assert.ok(host.includes("view.presentation_permit.load(Ordering::Acquire)"));
  assert.ok(host.includes("zeus_observe_committed_epoch()"));
  assert.doesNotMatch(host, /Runtime\.callFunctionOn|\.eval\(|\.fetch\(|Cookie|Authorization|requestBody/);
});

test("Windows WebView2 policy callback fences the Observe witness synchronously before native event delivery", () => {
  const tracker = read("crates/zephium-engine/src/navigation_epoch.rs");
  const builder = read("crates/zephium-engine/src/host/construction.rs");
  const handler = builder.slice(builder.indexOf(".with_navigation_handler(move |target| {"));
  const fence = handler.indexOf("policy_navigation.zeus_note_main_frame_policy_entry();");
  const admission = handler.indexOf("navigation_permit.allows_navigation(&target)");
  assert.ok(fence > 0 && admission > fence && admission - fence < 1000);
  assert.match(handler.slice(0, fence), /target_os = "windows", feature = "zeus-native-document-witness"/);
  assert.ok(tracker.includes("pub(crate) fn zeus_note_main_frame_policy_entry(&self)"));
  assert.ok(tracker.includes("state.committed_policy_generation = None;"));
  assert.ok(tracker.includes("state.committed_policy_generation = Some(state.policy_generation);"));
  assert.ok(tracker.includes("state.committed_policy_generation == Some(state.policy_generation)"));
  for (const name of [
    "zeus_policy_entry_fences_prior_document_before_later_observer_event",
    "zeus_policy_start_failed_navigation_does_not_resurrect_old_committed_epoch",
    "zeus_policy_fence_overflow_permanently_refuses_stale_witness",
  ]) assert.ok(tracker.includes(name));
});

test("the Shell actor—not an untrusted Work UI ID—selects the exact ordinary tab", () => {
  const scope = read("crates/zephium-app/src/shell/scope.rs");
  const actor = read("crates/zephium-app/src/actor/mod.rs");
  const api = read("crates/zephium-app/src/api.rs");
  assert.ok(scope.includes("pub(super) fn zeus_selected_browse_scope(&self)"));
  assert.ok(scope.includes("self.window_focused"));
  assert.ok(scope.includes("self.work_pane.is_some()"));
  assert.ok(scope.includes("page != crate::BrowserPage::Work"));
  assert.ok(scope.includes("self.item_in_scope(tab, window.profile, window.space)"));
  assert.ok(scope.includes("TabContent::Web"));
  assert.ok(scope.includes("state.loading"));
  assert.ok(scope.includes("ProfileKind::Incognito"));
  assert.ok(api.includes("ZeusSelectedBrowseScope {"));
  assert.match(actor, /pub fn zeus_selected_browse_scope\(&self\) -> Receiver<Option<crate::ZeusSelectedBrowseScope>>/);
  assert.doesNotMatch(api, /\#\[tauri::command\]|\#\[specta::specta\]/);
});

test("the QA-only local lease arms without sampling and guards numeric evidence", () => {
  const desktop = read("desktop/src/lib.rs");
  const owner = read("desktop/src/zeus_work_observe.rs");
  const engine = read("crates/zephium-engine/src/lib.rs");
  const product = JSON.parse(read("zeus/product.json"));
  assert.ok(engine.includes("pub fn zeus_native_document_witness("));
  assert.ok(engine.includes("self.answer_on_host("));
  assert.ok(!desktop.includes("zeus_native_document_witness("));
  const runtime = owner.split("#[cfg(test)]")[0];
  assert.match(runtime, /LOCAL_LEASE_LIFETIME: Duration = Duration::from_secs\(30\)/);
  const armStart = runtime.indexOf("fn arm_attested(");
  const snapshotStart = runtime.indexOf("pub(crate) async fn selected_diagnostic_snapshot(");
  const finishStart = runtime.indexOf("fn finish_snapshot(");
  assert.ok(armStart >= 0 && armStart < snapshotStart && snapshotStart < finishStart);
  const arm = runtime.slice(armStart, snapshotStart);
  assert.match(arm, /state\.authority\.start\(\s*DirectUserConsent::SelectedBrowseTab/);
  assert.doesNotMatch(arm, /EvidenceBuffer::begin\(|zeus_native_diagnostic_snapshot\(/);
  const snapshot = runtime.slice(snapshotStart, finishStart);
  const before = snapshot.indexOf("if before != expected.document || !guard.current()");
  const sample = snapshot.indexOf("engine.zeus_native_diagnostic_snapshot(");
  const after = snapshot.indexOf("if after != expected.document || !guard.current()");
  const finalize = snapshot.indexOf("self.finish_snapshot(expected, counts, Instant::now())");
  assert.ok(before >= 0 && before < sample && sample < after && after < finalize);
  const finish = runtime.slice(finishStart);
  assert.match(finish, /counts: zephium_engine::ZeusDiagnosticCounts/);
  const begin = finish.indexOf("let mut evidence = EvidenceBuffer::begin(");
  assert.ok(begin >= 0);
  const authorityCheck = finish.slice(0, begin).replace(/\s+/g, " ");
  const refusalConditions = [
    "lease.receipt != expected.receipt",
    "lease.document != expected.document",
    "now >= lease.expires_at",
    "state.retired",
  ].join(" || ");
  assert.ok(authorityCheck.endsWith(`if ${refusalConditions} { return None; } `));
  assert.equal([...runtime.matchAll(/EvidenceBuffer::begin\(/g)].length, 1);
  const factKinds = new Set([...finish.matchAll(/SanitizedFact::(\w+)/g)].map(([, kind]) => kind));
  assert.deepEqual(factKinds, new Set(["Dom", "Console", "ConsoleError", "Performance", "Network"]));
  assert.doesNotMatch(runtime, /Runtime\.callFunctionOn|\.eval\(/);
  assert.equal(product.developerAgentGoal.status, "windows-qa-selected-tab-numeric-diagnostics-not-product-accepted");
});
