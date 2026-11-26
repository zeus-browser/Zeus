import { readFileSync } from "node:fs";
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  auditCurrentReleaseSources,
  effectiveWindowsConfig,
  releaseBlockers,
} from "./audit-windows-release.mjs";

const read = (path) =>
  readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const readJson = (path) => JSON.parse(read(path));
const cargoFeatures = "zeus-native-qa = []\nzeus-native-product = []";

const base = {
  productName: "Zephium",
  identifier: "app.zephium",
  app: { windows: [{ label: "main", title: "Zephium" }] },
  bundle: {
    active: true,
    publisher: "Zephium",
    homepage: "https://zephium.app",
    icon: ["icons/icon.ico"],
    resources: {
      "../LICENSE": "licenses/Zephium-MPL-2.0.txt",
      "../assets/blocker-seed/v1/NOTICE": "licenses/blocker/NOTICE.txt",
    },
  },
  plugins: {
    updater: {
      endpoints: ["https://upstream.example.invalid/latest.json"],
      pubkey: "upstream-fixture-key",
    },
  },
};
const windows = {
  app: { windows: [{ label: "main", title: "Windows upstream" }] },
  bundle: {
    windows: {
      nsis: {
        installMode: "currentUser",
        installerHooks: "windows/installer-hooks.nsh",
      },
    },
  },
  plugins: { updater: { windows: { installMode: "passive" } } },
};
const release = {
  productName: "Zeus",
  identifier: "app.zeus",
  mainBinaryName: "zeus",
  app: { windows: [{ label: "main", title: "Zeus" }] },
  bundle: {
    publisher: "Zeus",
    homepage: "https://zeus.example.invalid",
    copyright: "Zeus 2026 (includes upstream notices)",
    icon: ["icons/zeus/icon.ico"],
    windows: {
      nsis: {
        installerHooks: "windows/zeus-stable-installer-hooks.nsh",
        headerImage: "installer/zeus/header.bmp",
        sidebarImage: "installer/zeus/sidebar.bmp",
      },
    },
  },
  plugins: { updater: null },
};

test("current Stable sources remove inherited trust and keep distribution blocked", () => {
  const product = readJson("zeus/product.json");
  const ordinary = readJson("desktop/tauri.conf.json");
  const platform = readJson("desktop/tauri.windows.conf.json");
  const stable = effectiveWindowsConfig(
    ordinary,
    platform,
    readJson("desktop/tauri.zeus-release.conf.json"),
  );
  const qa = effectiveWindowsConfig(
    ordinary,
    platform,
    readJson("desktop/tauri.zeus-qa.conf.json"),
  );
  const dev = effectiveWindowsConfig(
    ordinary,
    platform,
    readJson("desktop/tauri.dev.conf.json"),
  );
  assert.deepEqual(
    [stable.identifier, qa.identifier, ordinary.identifier, dev.identifier],
    ["app.zeus", "app.zeus.native-qa", "app.zephium", "app.zephium.dev"],
  );
  assert.equal(stable.productName, "Zeus");
  assert.equal(stable.mainBinaryName, "zeus");
  assert.equal(stable.app.windows[0].title, "Zeus");
  assert.equal(stable.app.windows[0].create, false);
  assert.equal(stable.bundle.active, false);
  assert.deepEqual(stable.bundle.targets, []);
  assert.equal(stable.bundle.createUpdaterArtifacts, false);
  assert.equal(stable.plugins.updater, undefined);
  assert.ok(ordinary.plugins.updater.pubkey);
  assert.ok(ordinary.plugins.updater.endpoints.length);
  assert.deepEqual(qa.plugins.updater.endpoints, []);
  assert.equal(stable.bundle.windows.nsis.installMode, "currentUser");
  assert.equal(
    stable.bundle.windows.nsis.installerHooks,
    "windows/zeus-stable-installer-hooks.nsh",
  );
  assert.deepEqual(stable.bundle.icon, []);
  for (const field of ["publisher", "copyright", "homepage"]) {
    assert.equal(stable.bundle[field], undefined);
  }
  for (const field of ["headerImage", "sidebarImage"]) {
    assert.equal(stable.bundle.windows.nsis[field], undefined);
  }
  assert.equal(product.releaseEnabled, false);
  assert.equal(
    product.stage,
    "windows-native-qa-partial-ui-migration-not-for-distribution",
  );
  const result = auditCurrentReleaseSources();
  assert.equal(result.status, "BLOCKED");
  assert.ok(result.blockers.some((reason) => reason.includes("disabled")));
  assert.ok(result.blockers.some((reason) => reason.includes("icons")));
  assert.ok(!result.blockers.some((reason) => reason.includes("updater")));
});

test("a hypothetical independently identified candidate passes source checks only", () => {
  assert.deepEqual(
    releaseBlockers(base, windows, release, cargoFeatures, true),
    [],
  );
  const blocked = releaseBlockers(base, windows, release, cargoFeatures, false);
  assert.equal(blocked.length, 1);
  assert.match(blocked[0], /explicitly disabled/);
});

test("a mixed identity and configured update source are refused", () => {
  const mixed = {
    ...release,
    identifier: "app.zeus.native-qa",
    plugins: { updater: { endpoints: ["https://upstream.example.invalid"] } },
  };
  const blockers = releaseBlockers(base, windows, mixed, cargoFeatures, true);
  assert.ok(blockers.some((reason) => reason.includes("identifier")));
  assert.ok(blockers.some((reason) => reason.includes("updater")));
});

test("empty endpoints still inherit the key and Windows updater settings", () => {
  const endpointOnly = { ...release, plugins: { updater: { endpoints: [] } } };
  assert.deepEqual(
    effectiveWindowsConfig(base, windows, endpointOnly).plugins.updater,
    {
      endpoints: [],
      pubkey: "upstream-fixture-key",
      windows: { installMode: "passive" },
    },
  );
  const blockers = releaseBlockers(
    base,
    windows,
    endpointOnly,
    cargoFeatures,
    true,
  );
  assert.ok(blockers.some((reason) => reason.includes("trust key")));
});

test("null removes inherited fields and arrays replace platform values", () => {
  const patch = {
    ...release,
    app: { windows: [] },
    bundle: { publisher: null, icon: [] },
  };
  const effective = effectiveWindowsConfig(base, windows, patch);
  assert.equal(effective.bundle.publisher, undefined);
  assert.deepEqual(effective.bundle.icon, []);
  assert.deepEqual(effective.app.windows, []);
  assert.deepEqual(effective.plugins, {});
  assert.equal(base.bundle.publisher, "Zephium");
  assert.equal(base.plugins.updater.pubkey, "upstream-fixture-key");
});

test("updater artifacts and a traversal to upstream artwork are refused", () => {
  const unsafeBundle = {
    ...release,
    bundle: {
      ...release.bundle,
      createUpdaterArtifacts: true,
      icon: ["icons/zeus/../icon.ico"],
    },
  };
  const blockers = releaseBlockers(
    base,
    windows,
    unsafeBundle,
    cargoFeatures,
    true,
  );
  assert.ok(blockers.some((reason) => reason.includes("artifact creation")));
  assert.ok(blockers.some((reason) => reason.includes("icons")));
});

test("Stable uninstall guards and removes only the fixed Zeus registry entries", () => {
  const hook = read("desktop/windows/zeus-stable-installer-hooks.nsh");
  assert.deepEqual(
    hook.match(/^\s*DeleteReg(?:Key|Value) .+$/gmu)?.map((line) => line.trim()),
    [
      String.raw`DeleteRegKey HKCU "Software\Classes\ZeusURL"`,
      String.raw`DeleteRegKey HKCU "Software\Clients\StartMenuInternet\Zeus"`,
      String.raw`DeleteRegValue HKCU "Software\RegisteredApplications" "Zeus"`,
    ],
  );
  assert.ok(
    hook.includes(
      String.raw`$R0 == "Software\Clients\StartMenuInternet\Zeus\Capabilities"`,
    ),
  );
  assert.match(hook, /\$R1 == "Zeus"/u);
  assert.match(hook, /\$R0 == "ZeusURL"/u);
  assert.match(hook, /\$R1 == "ZeusURL"/u);
  assert.match(hook, /\$R0 == "Zeus Web Page"/u);
  assert.doesNotMatch(
    hook,
    /\b(?:HKLM|RMDir|ExecWait|FileOpen|UserChoice)\b/iu,
  );
});

test("Stable data, Work and registration derive from the matching isolated identity", () => {
  const tauri = read("vendor/tauri/src/path/desktop.rs");
  const desktop = read("desktop/src/lib.rs");
  const store = read("crates/zephium-store/src/hub/windows_work_storage.rs");
  const nativeStorage = read(
    "crates/zephium-private-fs/src/platform/windows/native_storage.rs",
  );
  const registration = read("desktop/src/default_browser/windows.rs");
  assert.match(
    tauri,
    /pub fn app_data_dir\([^}]+dir\.join\(&self\.0\.config\(\)\.identifier\)/u,
  );
  assert.match(desktop, /let data_dir = app\.path\(\)\.app_data_dir\(\)\?/u);
  assert.match(desktop, /data_dir\.join\("web-content"\)/u);
  assert.match(
    desktop,
    /WindowsWorkStorage::for_application\(\s*&app\.config\(\)\.identifier,/u,
  );
  assert.match(store, /"app\.zeus" => NativeApplication::ZeusStable/u);
  assert.match(nativeStorage, /Self::ZeusStable => "app\.zeus"/u);
  assert.match(nativeStorage, /Self::ZeusNativeQa => "app\.zeus\.native-qa"/u);
  assert.match(nativeStorage, /Self::Product => "app\.zephium"/u);
  assert.match(
    desktop,
    /default_browser::windows::claim\(\s*context\s*\.config\(\)\s*\.product_name/u,
  );
  assert.match(
    registration,
    /REGISTRATION\.set\(Registration::for_product\(product\)\)/u,
  );
  assert.match(registration, /format!\("\{client\}URL"\)/u);
});
