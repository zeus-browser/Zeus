import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");

test("native engine lifecycle invalidates candidate before dispatching Shell engine events", () => {
  const source = read("desktop/src/lib.rs");
  const install = source.indexOf("let engine = Arc::new(zephium_engine::install(");
  const start = source.indexOf("move |event| {", install);
  const end = source.indexOf("move |reason| {", start);
  assert.ok(install >= 0 && start > install && end > start);
  const sink = source.slice(start, end);
  const cancel = sink.indexOf("work.developer_observe_cancel_sample();");
  const dispatch = sink.indexOf("shell.dispatch(Command::Engine(event));");
  assert.ok(cancel >= 0 && dispatch > cancel, "cancel the sampler before Shell dispatch");
  const gate = sink.indexOf("if zeus_work_observe::invalidates_engine_preflight(&event)");
  assert.ok(gate >= 0 && gate < cancel);
  assert.match(sink.slice(0, gate), /#\[cfg\(all\(target_os = "windows", feature = "zeus-native-qa"\)\)\]\s*$/);
  assert.match(sink.slice(gate, dispatch), /if work\.developer_observe\.engine_event\(&event\) \{\s*work\.developer_observe_cancel_sample\(\);\s*\}/);
});

test("Shell projections invalidate the preflight before privileged UI delivery", () => {
  const source = read("desktop/src/lib.rs");
  const start = source.indexOf("let emit: EmitFn = Box::new(move |projection| {");
  const end = source.indexOf("forward_emit(projection);", start);
  const owner = source.slice(start, end);
  assert.ok(start > 0 && end > start);
  assert.match(owner, /zeus_work_observe::invalidates_shell_preflight\(&projection\)/);
  assert.match(owner, /if work\.developer_observe\.shell_projection\(&projection\) \{\s*work\.developer_observe_cancel_sample\(\);\s*\}/);
  assert.match(source.slice(0, start), /#\[cfg\(all\(target_os = "windows", feature = "zeus-native-qa"\)\)\]\s*$/);
  assert.match(source, /let forward_emit: EmitFn = Box::new\(move \|projection\| match projection/);
  assert.match(source, /\#\[cfg\(not\(all\(target_os = "windows", feature = "zeus-native-qa"\)\)\)\]\s*let emit = forward_emit;/);
});

test("explicit risky event set is native-owned and cancels on navigation, crash, restart, layout", () => {
  const owner = read("desktop/src/zeus_work_observe.rs");
  const engine = owner.slice(owner.indexOf("pub(crate) fn invalidates_engine_preflight"), owner.indexOf("pub(crate) fn invalidates_shell_preflight"));
  for (const event of ["LoadingChanged { loading: true", "UrlChanged", "PresentationPending", "NavigationFailed", "NavigationFailureReported", "Crashed", "ViewDiscarded", "ProfileProcessExited", "RuntimeRestartRequired", "SplitChanged"]) {
    assert.ok(engine.includes(event), `missing native cancellation event ${event}`);
  }
  const shell = owner.slice(owner.indexOf("pub(crate) fn invalidates_shell_preflight"), owner.indexOf("#[derive(Default)]"));
  for (const event of ["Projection::Items", "Projection::Layout", "Projection::Profiles", "Projection::RuntimeStatus"]) {
    assert.ok(shell.includes(event), `missing Shell cancellation projection ${event}`);
  }
  assert.ok(!shell.includes("Projection::Focus"), "Focus projection means Focus Mode, not OS window focus");
  const desktop = read("desktop/src/lib.rs");
  const blurred = desktop.slice(desktop.indexOf("tauri::WindowEvent::Focused(false) => {"));
  assert.ok(blurred.indexOf("work.developer_observe.stop_on_window_focus_loss();") < blurred.indexOf("resize_shell.dispatch(Command::SetWindowFocused(false));"));
  assert.doesNotMatch(engine, /\.eval\(|Runtime.callFunctionOn|\bfetch\(|cookie|Authorization/);
  const product = JSON.parse(read("zeus/product.json"));
  assert.equal(product.developerAgentGoal.status, "windows-qa-selected-tab-numeric-diagnostics-not-product-accepted");
});

test("only the selected actor/engine identity can revoke after the first Shell witness", () => {
  const owner = read("desktop/src/zeus_work_observe.rs");
  for (const required of [
    "enum ProbeScope", "Selected(ZeusSelectedBrowseScope)",
    "fn engine_event_affects(", "*id == selected.tab",
    "*profile == selected.profile", "*window == selected.window",
    "fn shell_event_affects(", "tab.id == selected.tab.to_string()",
    "fn begin_preflight(", "state.lease.map_or(ProbeScope::Unknown",
    "guard.scope(first)", "impl Drop for ProbeGuard",
  ]) assert.ok(owner.includes(required), `missing scoped preflight behavior: ${required}`);
  assert.ok(!owner.includes("Projection::Focus(_)"));
});
