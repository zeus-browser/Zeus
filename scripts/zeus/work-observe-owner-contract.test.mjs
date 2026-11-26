import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (name) => readFileSync(path.join(root, name), "utf8");

test("work owns QA-gated local lease; no browser page/model can access receipts or collectors", () => {
  const desktop = read("desktop/src/lib.rs");
  const work = read("desktop/src/work_product.rs");
  const owner = read("desktop/src/zeus_work_observe.rs");
  assert.match(desktop, /\#\[cfg\(all\(\s*target_os = "windows",\s*feature = "zeus-native-qa",\s*feature = "work-product"\s*\)\)\]\s*mod zeus_work_observe;/);
  assert.match(work, /\#\[cfg\(all\(target_os = "windows", feature = "zeus-native-qa"\)\)\]\s*pub\(crate\) developer_observe: super::zeus_work_observe::WorkObserveOwner/);
  assert.match(work, /developer_observe: super::zeus_work_observe::WorkObserveOwner::default\(\)/);
  assert.match(owner, /Mutex<Session>/);
  assert.match(owner, /ObserveAuthority/);
  assert.match(owner, /EvidenceBuffer/);
  const codeOnly = owner.replace(/\/\/[^\r\n]*/g, "");
  assert.doesNotMatch(codeOnly, /\#\[tauri::command\]|\#\[specta::specta\]|serde::|Serialize|\bWebView2\b|Runtime\.callFunctionOn/);
  assert.match(owner, /fn test_begin\(/);
  const beforeTests = owner.split("#[cfg(test)]")[0];
  assert.equal((beforeTests.match(/\.start\(/g) ?? []).length, 1);
  assert.match(beforeTests, /DirectUserConsent::SelectedBrowseTab/);
  assert.match(beforeTests, /state\.lease = Some\(LocalLease/);
  const finishStart = beforeTests.indexOf("fn finish_snapshot(");
  assert.ok(finishStart >= 0);
  const finish = beforeTests.slice(finishStart);
  assert.doesNotMatch(beforeTests.slice(0, finishStart), /EvidenceBuffer::begin\(/);
  assert.match(finish, /counts: zephium_engine::ZeusDiagnosticCounts/);
  assert.equal([...finish.matchAll(/EvidenceBuffer::begin\(/g)].length, 1);
  assert.match(finish, /EvidenceBuffer::begin\(\s*&mut state\.authority,\s*lease\.receipt,\s*Some\(lease\.document\),\s*now,/);
  assert.match(finish, /evidence\s*\.finish\(&mut state\.authority, Some\(lease\.document\), now\)/);
});

test("accepted Work/AI disable revokes immediately, even while persistence is pending", () => {
  const desktop = read("desktop/src/lib.rs");
  const start = desktop.indexOf('if matches!(key.as_str(), "ai.enabled" | "work.enabled")');
  const end = desktop.indexOf("return result;", start);
  assert.ok(start > 0 && end > start);
  const branch = desktop.slice(start, end);
  assert.match(branch, /let result = owner[\s\S]*\.operations\s*\.preference\(/);
  assert.match(branch, /#\[cfg\(all\(target_os = "windows", feature = "zeus-native-qa"\)\)\]\s*if result\.accepted && value == "false" \{\s*owner\.developer_control\.stop\(\);\s*owner\.developer_observe_stop\(\);\s*\}/);
});

test("Work pane hiding and desktop shutdown terminate observations before cleanup", () => {
  const desktop = read("desktop/src/lib.rs");
  const work = read("desktop/src/work_product.rs");
  assert.match(work, /fn developer_observe_stop\(&self\) \{\s*self\.developer_observe\.stop\(\);\s*self\.native_observe_engine\.zeus_native_diagnostic_cancel\(\);\s*\}/);
  const pane = desktop.slice(desktop.indexOf("fn work_pane_hide("), desktop.indexOf("fn tabs_split("));
  const authorize = pane.indexOf('authorize(&caller, CallerPolicy::Main, "work_pane_hide")');
  const paneStop = pane.indexOf("owner.developer_observe_stop();");
  const release = pane.indexOf("work_product::release_human_presentations(");
  const dispatch = pane.indexOf("dispatch_operation(caller.app_handle(), &shell, Command::WorkPaneHide)");
  assert.ok(authorize >= 0 && authorize < paneStop && paneStop < release && release < dispatch);
  const shutdown = desktop.slice(desktop.indexOf("fn request(&self, app: tauri::AppHandle, shell: Handle)"));
  const stop = shutdown.indexOf("work.developer_observe_stop();");
  const spawn = shutdown.indexOf("tauri::async_runtime::spawn(async move {");
  const shutdownTasks = shutdown.indexOf("operations.shutdown().await");
  assert.ok(stop >= 0 && stop < spawn && spawn < shutdownTasks, "stop must precede Work task cleanup");
});

test("synthetic issuance tests never create a live UI/Work recording tool", () => {
  const owner = read("desktop/src/zeus_work_observe.rs");
  assert.match(owner, /\#\[cfg\(test\)\]\s*mod tests/);
  const testsOnly = owner.slice(owner.indexOf("#[cfg(test)]\nmod tests"));
  assert.match(testsOnly, /DirectUserConsent::SelectedBrowseTab/);
  assert.match(testsOnly, /fn work_disable_revokes_a_synthetic_active_grant_and_erases_evidence/);
  assert.match(testsOnly, /fn native_navigation_unknown_and_tab_closed_both_revoke/);
  assert.ok(!read("desktop/src/work_product.rs").includes("DirectUserConsent::SelectedBrowseTab"));
});
