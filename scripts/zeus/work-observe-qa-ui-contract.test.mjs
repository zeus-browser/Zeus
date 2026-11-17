import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");

test("the main-chrome-only Tauri QA endpoints cannot read pages and have inert ordinary-build branches", () => {
  const desktop = read("desktop/src/lib.rs");
  for (const name of [
    "zeus_observe_qa_supported", "zeus_observe_qa_prepare", "zeus_observe_qa_arm", "zeus_observe_qa_status", "zeus_observe_qa_stop",
  ]) {
    assert.match(desktop, new RegExp(`\\b${name},`));
    assert.match(desktop, new RegExp(`fn ${name}\\(`));
  }
  const block = desktop.slice(desktop.indexOf("fn zeus_observe_qa_supported("), desktop.indexOf("/// Shows the transient Work browser pane"));
  assert.match(block, /authorize\(&caller, CallerPolicy::Main, "zeus_observe_qa_supported"\)/);
  assert.match(block, /feature = "zeus-native-qa"/);
  assert.match(block, /cfg\(not\(all\(target_os = "windows", feature = "zeus-native-qa"\)\)\)/);
  assert.match(block, /work\.developer_observe_preflight\(&shell\)\.await/);
  assert.match(block, /work\.developer_observe_arm\(&shell, &consent, before\)\.await/);
  assert.match(block, /work\.developer_observe\.begin_native_consent\(\)/);
  assert.match(block, /work\.developer_observe_preflight\(&shell\)\.await/);
  assert.match(block, /MessageDialogButtons::OkCancelCustom/);
  assert.match(block, /\.show\(move \|confirmed\|/);
  assert.match(block, /if !confirmed\s*\|\| !consent\.current\(\)/);
  assert.match(block, /caller\.set_focus\(\)/);
  assert.match(block, /work\.developer_observe_status\(&shell\)\.await/);
  assert.match(block, /work\.developer_observe\.stop\(\)/);
  assert.ok(!block.includes("ObserveAuthority::start"));
  assert.ok(!block.includes("EvidenceBuffer::begin"));
  assert.doesNotMatch(block, /Runtime.callFunctionOn|\.eval\(|\.execute_script\(|cookies\(|Authorization/);
});

test("Work canvas may query the underlying ordinary tab, but Settings/Extensions cannot", () => {
  const scope = read("crates/zephium-app/src/shell/scope.rs");
  const tests = read("crates/zephium-app/src/shell/tests/tabs.rs");
  assert.match(scope, /page != crate::BrowserPage::Work/);
  assert.match(scope, /self\.work_pane\.is_some\(\)/);
  assert.match(scope, /self\.window_visible[\s\S]*self\.window_focused/);
  assert.match(scope, /self\.item_in_scope\(tab, window\.profile, window\.space\)/);
  assert.match(tests, /fn zeus_work_canvas_may_witness_underlying_selected_regular_tab_but_settings_cannot/);
  assert.match(tests, /BrowserPage::Settings/);
  assert.match(tests, /BrowserPage::Extensions/);
});

test("QA Work UI has explicit local readiness and native Stop, while never claiming live collection", () => {
  const ui = read("frame/src/app/zeus/ZeusObserveReadiness.svelte");
  const workspace = read("frame/src/app/browser/WorkWorkspace.svelte");
  for (const command of ["zeus_observe_qa_supported", "zeus_observe_qa_prepare", "zeus_observe_qa_arm", "zeus_observe_qa_status", "zeus_observe_qa_stop"]) {
    assert.ok(ui.includes(command));
  }
  assert.ok(workspace.includes("<ZeusObserveReadiness />"));
  assert.ok(ui.includes("{#if supported}"));
  assert.ok(ui.includes("対象タブを確認"));
  assert.ok(ui.includes("停止・破棄"));
  assert.ok(ui.includes("観測はまだ開始されず、データ収集も無効です"));
  assert.ok(ui.includes("role=\"status\""));
  assert.ok(ui.includes("30秒の権限を開始（収集なし）"));
  assert.ok(ui.includes("armed_no_collection"));
  assert.ok(ui.includes("cancelled"));
  assert.ok(ui.includes("window.clearInterval(statusTimer)"));
  assert.ok(ui.includes("aria-live=\"polite\""));
  assert.ok(ui.includes("return () =>"));
  assert.doesNotMatch(ui, /cookie|pageHtml|console\.log|DOMParser|document\.querySelector/);
  const product = JSON.parse(read("zeus/product.json"));
  assert.equal(product.developerAgentGoal.status, "planned-not-implemented");
  assert.equal(product.developerAgentGoal.observeUiStatus, "qa-work-preflight-30s-local-lease-status-stop-no-collection");
});
