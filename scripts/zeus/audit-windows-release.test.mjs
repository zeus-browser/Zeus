import { test } from "node:test";
import assert from "node:assert/strict";
import {
  releaseBlockers,
  auditCurrentReleaseSources,
} from "./audit-windows-release.mjs";

test("the current inherited Zephium package is blocked, never presented as a Zeus installer", () => {
  const result = auditCurrentReleaseSources();
  assert.equal(result.status, "BLOCKED");
  assert.ok(result.blockers.some((reason) => reason.includes("identifier")));
  assert.ok(result.blockers.some((reason) => reason.includes("updater")));
  assert.ok(result.blockers.some((reason) => reason.includes("icons")));
  assert.ok(result.blockers.some((reason) => reason.includes("Cargo feature")));
});

test("a hypothetical independently identified candidate passes source checks only", () => {
  const base = {
    productName: "Zephium",
    identifier: "app.zephium",
    app: { windows: [{ title: "Zephium" }] },
    bundle: {
      publisher: "Zephium",
      homepage: "https://zephium.app",
      icon: ["icons/icon.ico"],
      resources: {
        "../LICENSE": "licenses/Zephium-MPL-2.0.txt",
        "../assets/blocker-seed/v1/NOTICE": "licenses/blocker/NOTICE.txt",
      },
    },
    plugins: {
      updater: { endpoints: ["https://example.invalid/latest.json"] },
    },
  };
  const windows = {
    app: { windows: [{ title: "Zephium" }] },
    bundle: {
      windows: {
        nsis: {
          installMode: "currentUser",
          installerHooks: "windows/installer-hooks.nsh",
        },
      },
    },
  };
  const release = {
    productName: "Zeus",
    identifier: "app.zeus",
    app: { windows: [{ title: "Zeus" }] },
    bundle: {
      publisher: "Zeus",
      homepage: "https://zeus.example.invalid",
      copyright: "Zeus 2026 (includes upstream notices)",
      icon: ["icons/zeus/icon.ico"],
      windows: {
        nsis: {
          headerImage: "installer/zeus/header.bmp",
          sidebarImage: "installer/zeus/sidebar.bmp",
        },
      },
    },
    plugins: {
      updater: {
        endpoints: [],
        pubkey: "synthetic-zeus-review-key-for-source-test-only",
      },
    },
  };
  assert.deepEqual(
    releaseBlockers(
      base,
      windows,
      release,
      "zeus-native-qa = []\nzeus-native-product = []",
    ),
    [],
  );
});

test("a mixed identity or inherited update endpoint is refused even if branding looks good", () => {
  const release = {
    productName: "Zeus",
    identifier: "app.zeus.native-qa",
    app: { windows: [{ title: "Zeus" }] },
    bundle: {
      publisher: "Zeus",
      copyright: "Zeus © 2026",
      homepage: "https://zeus.example.invalid",
      icon: ["icons/zeus/icon.ico"],
      resources: {
        "../LICENSE": "licenses/Zephium-MPL-2.0.txt",
        "../assets/blocker-seed/v1/NOTICE": "licenses/blocker/NOTICE.txt",
      },
      windows: {
        nsis: {
          installMode: "currentUser",
          installerHooks: "windows/installer-hooks.nsh",
          headerImage: "installer/zeus/header.bmp",
          sidebarImage: "installer/zeus/sidebar.bmp",
        },
      },
    },
    plugins: {
      updater: {
        endpoints: [
          "https://github.com/zephium-browser/Zephium/releases/latest/download/latest.json",
        ],
      },
    },
  };
  const blockers = releaseBlockers(
    release,
    { bundle: { windows: { nsis: release.bundle.windows.nsis } } },
    release,
    "zeus-native-product = []\nzeus-native-qa = []",
  );
  assert.ok(blockers.some((reason) => reason.includes("identifier")));
  assert.ok(blockers.some((reason) => reason.includes("updater")));
});

test("empty Zeus endpoints alone do not authorize retaining upstream's updater trust key", () => {
  const base = {
    productName: "Zeus",
    identifier: "app.zeus",
    app: { windows: [{ title: "Zeus" }] },
    bundle: {
      publisher: "Zeus",
      copyright: "Zeus © 2026",
      homepage: "https://zeus.example.invalid",
      icon: ["icons/zeus/icon.ico"],
      resources: {
        "../LICENSE": "licenses/Zephium-MPL-2.0.txt",
        "../assets/blocker-seed/v1/NOTICE": "licenses/blocker/NOTICE.txt",
      },
    },
    plugins: {
      updater: {
        endpoints: ["https://upstream.example.invalid"],
        pubkey: "upstream-key",
      },
    },
  };
  const windows = {
    bundle: {
      windows: {
        nsis: {
          installMode: "currentUser",
          installerHooks: "windows/installer-hooks.nsh",
          headerImage: "installer/zeus/header.bmp",
          sidebarImage: "installer/zeus/sidebar.bmp",
        },
      },
    },
  };
  const release = {
    productName: "Zeus",
    identifier: "app.zeus",
    app: { windows: [{ title: "Zeus" }] },
    plugins: { updater: { endpoints: [] } },
  };
  const blockers = releaseBlockers(
    base,
    windows,
    release,
    "zeus-native-product = []\nzeus-native-qa = []",
  );
  assert.ok(blockers.some((reason) => reason.includes("trust key")));
});
