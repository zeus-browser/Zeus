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
  const features = (name) => {
    const entry = cargo.match(new RegExp(`^${name}\\s*=\\s*\\[([^\\]]+)\\]`, "m"));
    assert.ok(entry, `missing desktop feature: ${name}`);
    return [...entry[1].matchAll(/"([^"]+)"/g)].map((match) => match[1]);
  };
  const shared = [
    "tauri/custom-protocol",
    "zephium-core/zeus",
    "zephium-app/zeus",
    "zephium-engine/zeus",
  ];
  assert.deepEqual(features("zeus-native-product"), shared);
  assert.deepEqual(features("zeus-native-qa"), [
    ...shared,
    "zephium-app/zeus-qa-trace",
    "zephium-engine/zeus-qa-trace",
  ]);
  assert.deepEqual(features("default"), ["work-product", "macos-page-permission-prompts"]);
  const qaEntry = cargo.match(/^zeus-native-qa\s*=\s*\[[^\]]+\]/m);
  assert.doesNotMatch(cargo.replace(qaEntry[0], ""), /zeus-qa-trace/);
  for (const crate of ["zephium-app", "zephium-engine"]) {
    const manifest = read(`crates/${crate}/Cargo.toml`);
    assert.match(manifest, /^zeus\s*=\s*\[\]/m);
    assert.match(manifest, /^zeus-qa-trace\s*=\s*\[\]/m);
  }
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
