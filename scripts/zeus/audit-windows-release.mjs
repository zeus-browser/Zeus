// Read-only Zeus Windows installer admission. This deliberately fails until
// Zeus owns its identity, branding, updater and isolated production feature.
// No installer launch, OS association update, Git mutation or artifact signing.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { resolve, dirname } from "node:path";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(resolve(root, file), "utf8");
const fromJson = (file) => JSON.parse(read(file));

export function releaseBlockers(base, windows, release, desktopCargo) {
  const reasons = [];
  if (release === null) {
    reasons.push(
      "Missing independently reviewed desktop/tauri.zeus-release.conf.json overlay",
    );
  }
  const product = release?.productName ?? base.productName;
  const identifier = release?.identifier ?? base.identifier;
  const title =
    release?.app?.windows?.[0]?.title ??
    windows?.app?.windows?.[0]?.title ??
    base.app?.windows?.[0]?.title;
  const bundle = { ...base.bundle, ...windows.bundle, ...release?.bundle };
  const nsis = {
    ...windows.bundle?.windows?.nsis,
    ...release?.bundle?.windows?.nsis,
  };
  // Tauri config overlays may merge nested updater objects, so overriding
  // endpoints alone does not prove the inherited trust root is gone.
  const updater = { ...base.plugins?.updater, ...release?.plugins?.updater };
  if (product !== "Zeus")
    reasons.push("Windows productName must be independently branded Zeus");
  if (identifier !== "app.zeus")
    reasons.push(
      "Stable identifier must be app.zeus, distinct from QA/upstream",
    );
  if (title !== "Zeus")
    reasons.push("Windows title must be Zeus, not the inherited upstream name");
  if (!bundle || bundle.publisher === "Zephium" || !bundle.publisher)
    reasons.push("Publisher needs explicit Zeus-owned identity");
  if (!bundle?.copyright || /Zephium/i.test(bundle.copyright))
    reasons.push(
      "Release copyright needs reviewed Zeus ownership and retained upstream notices",
    );
  if (!bundle?.homepage || /zephium/i.test(bundle.homepage))
    reasons.push("Homepage must not inherit upstream Zephium");
  if (
    !Array.isArray(bundle.icon) ||
    !bundle.icon.length ||
    bundle.icon.some((path) => !/^icons\/zeus\//i.test(path))
  ) {
    reasons.push(
      "Installer/app icons must use reviewed Zeus-owned icons/zeus assets",
    );
  }
  if (nsis?.installMode !== "currentUser")
    reasons.push("Windows NSIS must be per-user currentUser");
  if (!nsis?.installerHooks)
    reasons.push(
      "NSIS needs an audited uninstall hook scoped to product identity",
    );
  if (
    !nsis?.headerImage?.startsWith("installer/zeus/") ||
    !nsis?.sidebarImage?.startsWith("installer/zeus/")
  ) {
    reasons.push(
      "NSIS header/sidebar must use Zeus-owned installer/zeus artwork",
    );
  }
  if (
    !updater ||
    !Array.isArray(updater.endpoints) ||
    updater.endpoints.length !== 0
  ) {
    reasons.push(
      "Zeus updater endpoints must be empty until independent signature/publisher approval",
    );
  }
  if (
    !release?.plugins?.updater ||
    (base.plugins?.updater?.pubkey &&
      updater.pubkey === base.plugins.updater.pubkey)
  ) {
    reasons.push(
      "Zeus updater trust key must be explicitly reviewed and not inherit Zephium's signing key",
    );
  }
  if (!desktopCargo.includes("zeus-native-product ="))
    reasons.push(
      "Dedicated zeus-native-product Cargo feature has not been implemented",
    );
  if (!desktopCargo.includes("zeus-native-qa ="))
    reasons.push("QA isolation feature missing");
  if (
    !bundle?.resources?.["../LICENSE"] ||
    !bundle?.resources?.["../assets/blocker-seed/v1/NOTICE"]
  ) {
    reasons.push(
      "Release must retain upstream MPL and blocker licensing/NOTICE resources",
    );
  }
  return reasons;
}

export function auditCurrentReleaseSources() {
  let release = null;
  try {
    release = fromJson("desktop/tauri.zeus-release.conf.json");
  } catch {
    /* not created yet */
  }
  const reasons = releaseBlockers(
    fromJson("desktop/tauri.conf.json"),
    fromJson("desktop/tauri.windows.conf.json"),
    release,
    read("desktop/Cargo.toml"),
  );
  return {
    kind: "zeus-windows-release-preflight-v1",
    status: reasons.length ? "BLOCKED" : "SOURCE_READY_ONLY",
    blockers: reasons,
  };
}

if (
  process.argv[1] &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  const result = auditCurrentReleaseSources();
  console.log(JSON.stringify(result, null, 2));
  if (result.blockers.length) process.exitCode = 1;
}
