import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");

test("native engine lifecycle invalidates candidate before dispatching Shell engine events", () => {
  const source = read("desktop/src/lib.rs");
  const sink = source.slice(source.indexOf("let engine = Arc::new(zephium_engine::install("));
  const cancel = sink.indexOf("zeus_work_observe::invalidates_engine_preflight(&event)");
  const stop = sink.indexOf("work.developer_observe.stop();", cancel);
  const dispatch = sink.indexOf("shell.dispatch(Command::Engine(event));", stop);
  assert.ok(cancel >= 0 && stop > cancel && dispatch > stop);
  assert.ok(dispatch - stop < 2000, "cancellation must happen in the same event callback");
  assert.match(sink.slice(cancel - 150, dispatch), /feature = "zeus-native-qa"/);
});

test("Shell projections invalidate the preflight before privileged UI delivery", () => {
  const source = read("desktop/src/lib.rs");
  const start = source.indexOf("let emit: EmitFn = Box::new(move |projection| {");
  const end = source.indexOf("forward_emit(projection);", start);
  const owner = source.slice(start, end);
  assert.ok(start > 0 && end > start);
  assert.match(owner, /zeus_work_observe::invalidates_shell_preflight\(&projection\)/);
  assert.match(owner, /work.developer_observe.stop\(\);/);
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
  for (const event of ["Projection::Items", "Projection::Layout", "Projection::Focus", "Projection::Profiles", "Projection::RuntimeStatus"]) {
    assert.ok(shell.includes(event), `missing Shell cancellation projection ${event}`);
  }
  assert.doesNotMatch(engine, /\.eval\(|Runtime.callFunctionOn|\bfetch\(|cookie|Authorization/);
  const product = JSON.parse(read("zeus/product.json"));
  assert.equal(product.developerAgentGoal.status, "planned-not-implemented");
});
