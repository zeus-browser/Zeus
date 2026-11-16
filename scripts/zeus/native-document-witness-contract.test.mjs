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

test("the Shell actor—not an untrusted Work UI ID—selects the exact ordinary tab", () => {
  const scope = read("crates/zephium-app/src/shell/scope.rs");
  const actor = read("crates/zephium-app/src/actor/mod.rs");
  const api = read("crates/zephium-app/src/api.rs");
  assert.ok(scope.includes("pub(super) fn zeus_selected_browse_scope(&self)"));
  assert.ok(scope.includes("self.window_focused"));
  assert.ok(scope.includes("self.work_pane.is_some()"));
  assert.ok(scope.includes("self.active_browser_page().is_some()"));
  assert.ok(scope.includes("self.item_in_scope(tab, window.profile, window.space)"));
  assert.ok(scope.includes("TabContent::Web"));
  assert.ok(scope.includes("state.loading"));
  assert.ok(scope.includes("ProfileKind::Incognito"));
  assert.ok(api.includes("ZeusSelectedBrowseScope {"));
  assert.match(actor, /pub fn zeus_selected_browse_scope\(&self\) -> Receiver<Option<crate::ZeusSelectedBrowseScope>>/);
  assert.doesNotMatch(api, /\#\[tauri::command\]|\#\[specta::specta\]/);
});

test("there is no new observation start, page content capture or model tool", () => {
  const desktop = read("desktop/src/lib.rs");
  const owner = read("desktop/src/zeus_work_observe.rs");
  const engine = read("crates/zephium-engine/src/lib.rs");
  const product = JSON.parse(read("zeus/product.json"));
  assert.ok(engine.includes("pub fn zeus_native_document_witness("));
  assert.ok(engine.includes("self.answer_on_host("));
  assert.ok(!desktop.includes("zeus_native_document_witness("));
  assert.doesNotMatch(owner.split("#[cfg(test)]")[0], /\.start\(|EvidenceBuffer::begin\(/);
  assert.equal(product.developerAgentGoal.status, "planned-not-implemented");
});
