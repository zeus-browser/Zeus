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
  assert.doesNotMatch(beforeTests, /EvidenceBuffer::begin\(/);
});

test("accepted Work/AI disable revokes immediately, even while persistence is pending", () => {
  const desktop = read("desktop/src/lib.rs");
  const start = desktop.indexOf('if matches!(key.as_str(), "ai.enabled" | "work.enabled")');
  const end = desktop.indexOf("return result;", start);
  assert.ok(start > 0 && end > start);
  const branch = desktop.slice(start, end);
  assert.match(branch, /let result = owner[\s\S]*\.operations\s*\.preference\(/);
  assert.match(branch, /if result\.accepted && value == "false" \{\s*owner\.developer_observe\.stop\(\);/);
});

test("Work pane hiding and desktop shutdown terminate observations before cleanup", () => {
  const desktop = read("desktop/src/lib.rs");
  const pane = desktop.slice(desktop.indexOf("fn work_pane_hide("), desktop.indexOf("fn tabs_split("));
  assert.match(pane, /authorize\(&caller, CallerPolicy::Main, "work_pane_hide"\)/);
  assert.match(pane, /owner\.developer_observe\.stop\(\);/);
  const shutdown = desktop.slice(desktop.indexOf("fn request(&self, app: tauri::AppHandle, shell: Handle)"));
  const stop = shutdown.indexOf("work.developer_observe.stop();");
  const shutdownTasks = shutdown.indexOf("operations.shutdown().await");
  assert.ok(stop >= 0 && shutdownTasks > stop, "stop must precede Work task cleanup");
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
