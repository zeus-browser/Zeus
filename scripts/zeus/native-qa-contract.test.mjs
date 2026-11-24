import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(path.join(root, file), "utf8");
const config = JSON.parse(read("desktop/tauri.zeus-qa.conf.json"));

test("Zeus QA identifier is distinct from both production and all upstream QA identities", () => {
  const prod = JSON.parse(read("desktop/tauri.conf.json"));
  assert.equal(config.identifier, "app.zeus.native-qa");
  assert.notEqual(config.identifier, prod.identifier);
  assert.equal(config.productName, "Zeus Native QA");
  assert.equal(config.build.devUrl, null);
  assert.deepEqual(config.plugins.updater.endpoints, []);
  assert.equal(config.app.windows.length, 1);
  assert.equal(config.app.windows[0].label, "main");
  assert.equal(config.app.windows[0].create, false);
  assert.equal(config.app.windows[0].url, "browser.html");
  assert.equal(config.app.windows[0].title, "Zeus Native QA");
});

test("Build refuses misidentified and non-debug Zeus QA binaries", () => {
  const build = read("desktop/build.rs");
  const cargo = read("desktop/Cargo.toml");
  // The original QA identity also owns the built-in Zeus site adapter now.
  // Validate the complete, explicit feature list rather than a stale
  // pre-integration substring; never silently accept a broader feature set.
  const feature = cargo.match(/^zeus-native-qa\s*=\s*\[([^\]]+)\]/m);
  assert.ok(feature, "Zeus native QA feature must exist");
  assert.deepEqual([...feature[1].matchAll(/"([^"]+)"/g)].map((match) => match[1]), [
    "tauri/custom-protocol",
    "zephium-engine/zeus-native-site-adblock",
    "zephium-engine/zeus-blocker-qa-trace",
    "zephium-engine/zeus-search-perf-qa",
    "zephium-app/zeus-blocker-qa-trace",
    "zephium-engine/zeus-native-fullscreen-seamless",
    "zephium-engine/zeus-native-document-witness",
    "zephium-app/zeus-observe-shell-witness",
    "zephium-core/zeus-developer-observe-contract",
  ]);
  assert.doesNotMatch(cargo.replace(feature[0], ""), /zeus-blocker-qa-trace|zeus-search-perf-qa/);
  assert.ok(build.includes("CARGO_FEATURE_ZEUS_NATIVE_QA"));
  assert.ok(build.includes('env::var("PROFILE").as_deref() != Ok("debug")'));
  assert.ok(build.includes('config.pointer("/plugins/updater/endpoints")'));
  assert.ok(build.includes("Zeus native QA cannot be combined"));
  assert.ok(build.includes("Zeus native QA identity requires the zeus-native-qa feature"));
});

test("Windows protected Work storage explicitly and exclusively admits the Zeus QA identity", () => {
  const selector = read("crates/zephium-store/src/hub/windows_work_storage.rs");
  const anchor = read("crates/zephium-private-fs/src/platform/windows/native_storage.rs");
  const tests = read("crates/zephium-store/src/hub/windows_work_storage_tests.rs");
  assert.ok(selector.includes('"app.zeus.native-qa" => NativeApplication::ZeusNativeQa'));
  assert.ok(anchor.includes('Self::ZeusNativeQa => "app.zeus.native-qa"'));
  assert.ok(tests.includes('"app.zeus.native-qa",'));
  assert.ok(selector.includes('if qa_session.is_some() && application != NativeApplication::ExtensionQa'));
  assert.ok(selector.includes('_ => return Err(PrivateFsError::Unsafe)'));
});
