import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../..",
);
const read = (file) => readFileSync(path.join(root, file), "utf8");

test("main-chrome-only Tauri QA endpoints have inert production branches and no arbitrary JS or account data", () => {
  const desktop = read("desktop/src/lib.rs");
  for (const name of [
    "zeus_observe_qa_supported",
    "zeus_observe_qa_prepare",
    "zeus_observe_qa_arm",
    "zeus_observe_qa_status",
    "zeus_observe_qa_snapshot",
    "zeus_observe_qa_stop",
  ]) {
    assert.match(desktop, new RegExp(`\\b${name},`));
    assert.match(desktop, new RegExp(`fn ${name}\\(`));
  }
  const block = desktop.slice(
    desktop.indexOf("fn zeus_observe_qa_supported("),
    desktop.indexOf("/// Shows the transient Work browser pane"),
  );
  assert.match(
    block,
    /authorize\(&caller, CallerPolicy::Main, "zeus_observe_qa_supported"\)/,
  );
  assert.match(block, /feature = "zeus-native-qa"/);
  assert.match(
    block,
    /cfg\(not\(all\(target_os = "windows", feature = "zeus-native-qa"\)\)\)/,
  );
  assert.match(block, /work\.developer_observe_preflight\(&shell\)\.await/);
  assert.match(
    block,
    /work\.developer_observe_arm\(&shell, &consent, before\)\.await/,
  );
  assert.match(block, /work\.developer_observe\.begin_native_consent\(\)/);
  assert.match(block, /work\.developer_observe_preflight\(&shell\)\.await/);
  assert.match(block, /MessageDialogButtons::OkCancelCustom/);
  assert.match(block, /\.show\(move \|confirmed\|/);
  assert.match(block, /if !confirmed\s*\|\| !consent\.current\(\)/);
  assert.match(block, /caller\.set_focus\(\)/);
  assert.match(block, /work\.developer_observe_status\(&shell\)\.await/);
  assert.match(block, /work\.developer_observe_snapshot\(&shell\)\.await/);
  assert.match(block, /work\.developer_observe_stop\(\)/);
  assert.ok(!block.includes("ObserveAuthority::start"));
  assert.ok(!block.includes("EvidenceBuffer::begin"));
  assert.doesNotMatch(
    block,
    /Runtime.callFunctionOn|\.eval\(|\.execute_script\(|cookies\(|Authorization/,
  );
});

test("Work canvas may query the underlying ordinary tab, but Settings/Extensions cannot", () => {
  const scope = read("crates/zephium-app/src/shell/scope.rs");
  const tests = read("crates/zephium-app/src/shell/tests/tabs.rs");
  assert.match(scope, /page != crate::BrowserPage::Work/);
  assert.match(scope, /self\.work_pane\.is_some\(\)/);
  assert.match(scope, /self\.window_visible[\s\S]*self\.window_focused/);
  assert.match(
    scope,
    /self\.item_in_scope\(tab, window\.profile, window\.space\)/,
  );
  assert.match(
    tests,
    /fn zeus_work_canvas_may_witness_underlying_selected_regular_tab_but_settings_cannot/,
  );
  assert.match(tests, /BrowserPage::Settings/);
  assert.match(tests, /BrowserPage::Extensions/);
});

test("QA Work has one understandable diagnosis action, native consent, one sample, and automatic Stop", () => {
  const ui = read("frame/src/app/zeus/ZeusObserveReadiness.svelte");
  const workspace = read("frame/src/app/browser/WorkWorkspace.svelte");
  for (const command of [
    "zeus_observe_qa_supported",
    "zeus_observe_qa_arm",
    "zeus_observe_qa_snapshot",
    "zeus_observe_qa_stop",
  ]) {
    assert.ok(ui.includes(command));
  }
  assert.ok(workspace.includes("<ZeusObserveReadiness />"));
  assert.ok(ui.includes("{#if supported}"));
  assert.ok(ui.includes("このページを診断"));
  assert.ok(
    ui.includes("診断を許可") ||
      read("desktop/src/lib.rs").includes("診断を許可"),
  );
  assert.ok(ui.includes('aria-label="ページ診断"'));
  assert.ok(ui.includes("詳細を見る"));
  assert.ok(ui.includes('role="status"'));
  assert.ok(ui.includes("キャンセル"));
  assert.ok(ui.includes("armed_no_collection"));
  assert.ok(ui.includes("leaseActive = true"));
  assert.ok(ui.includes('await invoke("zeus_observe_qa_stop")'));
  assert.ok(!ui.includes('invoke<string>("zeus_observe_qa_prepare")'));
  assert.ok(!ui.includes("対象タブを確認"));
  assert.ok(!ui.includes("30秒の権限を開始（収集なし）"));
  assert.ok(ui.includes("cancelled"));
  assert.ok(ui.includes('aria-live="polite"'));
  assert.ok(ui.includes("return () =>"));
  assert.doesNotMatch(
    ui,
    /cookie|pageHtml|console\.log|DOMParser|document\.querySelector/,
  );
  const product = JSON.parse(read("zeus/product.json"));
  assert.equal(product.developerAgentGoal.status, "windows-qa-selected-tab-numeric-diagnostics-not-product-accepted");
  assert.equal(
    product.developerAgentGoal.observeUiStatus,
    "qa-one-action-native-consent-auto-sample-auto-revoke-localhost-native-pass-broader-qa-open",
  );
});

test("bounded native source reads response status classes, never network payloads, and stop cancels the native sampler", () => {
  const native = read(
    "crates/zephium-engine/src/platform/windows/zeus_diagnostics.rs",
  );
  const owner = read("desktop/src/zeus_work_observe.rs");
  const work = read("desktop/src/work_product.rs");
  assert.match(native, /Performance\.getMetrics/);
  assert.match(native, /Performance\.enable/);
  assert.match(native, /Performance\.disable/);
  assert.match(native, /fn request_node_metrics\(sample: &Rc<Sample>\)/);
  // CDP may replay historical Log/Runtime events while enabling domains;
  // these must not count as new events in the 1.8-second sampling window.
  assert.match(native, /fn measured\(&self\) -> bool \{\s*self\.enable_acknowledged\.get\(\)/);
  assert.match(native, /fn should_disable\(&self\) -> bool \{\s*self\.enable_dispatched\.get\(\)/);
  for (const [name, domain] of [
    ["listen_log", "log"],
    ["listen_console_api", "runtime"],
    ["listen_uncaught_exceptions", "runtime"],
    ["listen_network", "network"],
    ["listen_network_failed", "network"],
  ]) {
    const start = native.indexOf(`fn ${name}(`);
    const listener = native.slice(start, native.indexOf("\n}\n", start));
    assert.ok(start >= 0 && listener.length > 0, `missing ${name} listener`);
    assert.ok(listener.includes(`state.within_window() && state.${domain}.measured()`));
    if (domain === "network") {
      assert.match(listener, /_args\|/);
      assert.doesNotMatch(listener, /\.ParameterObjectAsJson\(/);
    }
  }
  assert.match(native, /fn within_window\(&self\) -> bool \{\s*self\.active\.get\(\) && self\.started\.elapsed\(\) < SAMPLE_WINDOW/);
  const httpStart = native.indexOf("fn listen_http_response(");
  const http = native.slice(httpStart, native.indexOf("\n}\n", httpStart));
  assert.match(http, /sample\.core\.cast::<ICoreWebView2_2>\(\)/);
  assert.match(http, /state\.within_window\(\)/);
  assert.match(http, /response\.StatusCode\(&mut status\)/);
  assert.doesNotMatch(http, /\.(?:Request|Uri|Headers|GetContent|ReasonPhrase|ParameterObjectAsJson)\(/);
  assert.match(native, /remove_WebResourceResponseReceived\(self\.token\)/);
  assert.match(native, /self\.http_responses\.borrow_mut\(\)\.take\(\)/);
  assert.match(native, /else\s*\{\s*sample\.cancel\(\);/);
  assert.match(native, /done\(\(deliver && !inconsistent_navigation\)\.then_some\(counts\)\)/);
  assert.match(native, /Log\.entryAdded/);
  assert.match(native, /Runtime\.consoleAPICalled/);
  assert.match(native, /Runtime\.exceptionThrown/);
  assert.match(native, /Network\.requestWillBeSent/);
  assert.match(native, /Network\.loadingFailed/);
  assert.match(native, /cancel_active\(\)/);
  assert.doesNotMatch(
    native,
    /Runtime\.evaluate|Runtime\.callFunctionOn|Network\.getResponseBody/,
  );
  assert.match(owner, /selected_diagnostic_snapshot\(/);
  assert.match(
    owner,
    /self\.finish_snapshot\(expected, counts, Instant::now\(\)\)/,
  );
  assert.match(work, /developer_observe_stop\(&self\)/);
  assert.match(
    work,
    /native_observe_engine\.zeus_native_diagnostic_cancel\(\)/,
  );
  assert.match(native, /fn console_api_level\(event: &str\)/);
  assert.match(native, /fn listen_uncaught_exceptions\(sample: &Rc<Sample>\)/);
  assert.match(native, /fn listen_network_failed\(sample: &Rc<Sample>\)/);
});
