// Read-only Zeus Windows installer admission. This deliberately fails until
// Zeus owns its identity, branding, updater and isolated production feature.
// No installer launch, OS association update, Git mutation or artifact signing.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { resolve, dirname } from "node:path";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(resolve(root, file), "utf8");
const fromJson = (file) => JSON.parse(read(file));

function isObject(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

// RFC 7396, matching the merge used by Tauri's build and code generation.
// Keep null deletions and array replacement observable to the trust audit.
function mergePatch(target, patch) {
  if (!isObject(patch)) return patch;
  const result = new Map(Object.entries(isObject(target) ? target : {}));
  for (const [key, value] of Object.entries(patch)) {
    if (value === null) result.delete(key);
    else result.set(key, mergePatch(result.get(key), value));
  }
  return Object.fromEntries(result);
}

export function effectiveWindowsConfig(base, windows, release) {
  const platform = mergePatch(base, windows);
  return release === null ? platform : mergePatch(platform, release);
}

function ownedAsset(path, prefix) {
  return (
    typeof path === "string" &&
    path.startsWith(prefix) &&
    path
      .slice(prefix.length)
      .split("/")
      .every((part) => /^[a-z0-9_][a-z0-9_.-]*$/iu.test(part))
  );
}

export function releaseBlockers(
  base,
  windows,
  release,
  desktopCargo,
  releaseEnabled,
) {
  const reasons = [];
  if (release === null) {
    reasons.push(
      "Missing independently reviewed desktop/tauri.zeus-release.conf.json overlay",
    );
  }
  const config = effectiveWindowsConfig(base, windows, release);
  const bundle = config?.bundle;
  const nsis = bundle?.windows?.nsis;
  const updater = config?.plugins?.updater;
  if (releaseEnabled !== true || bundle?.active !== true) {
    reasons.push(
      "Release is explicitly disabled in product or bundle configuration",
    );
  }
  if (config?.productName !== "Zeus")
    reasons.push("Windows productName must be independently branded Zeus");
  if (config?.identifier !== "app.zeus")
    reasons.push(
      "Stable identifier must be app.zeus, distinct from QA/upstream",
    );
  if (config?.mainBinaryName !== "zeus")
    reasons.push("Stable binary name must be zeus");
  if (
    !Array.isArray(config?.app?.windows) ||
    !config.app.windows.some(
      (window) => window?.label === "main" && window.title === "Zeus",
    )
  )
    reasons.push("Windows title must be Zeus, not the inherited upstream name");
  if (!bundle?.publisher || /zephium/i.test(bundle.publisher))
    reasons.push("Publisher needs explicit Zeus-owned identity");
  if (!bundle?.copyright || /Zephium/i.test(bundle.copyright))
    reasons.push(
      "Release copyright needs reviewed Zeus ownership and retained upstream notices",
    );
  if (!bundle?.homepage || /zephium/i.test(bundle.homepage))
    reasons.push("Homepage must not inherit upstream Zephium");
  if (
    !Array.isArray(bundle?.icon) ||
    !bundle.icon.length ||
    bundle.icon.some((path) => !ownedAsset(path, "icons/zeus/"))
  ) {
    reasons.push(
      "Installer/app icons must use reviewed Zeus-owned icons/zeus assets",
    );
  }
  if (nsis?.installMode !== "currentUser")
    reasons.push("Windows NSIS must be per-user currentUser");
  if (nsis?.installerHooks !== "windows/zeus-stable-installer-hooks.nsh")
    reasons.push(
      "NSIS needs an audited uninstall hook scoped to product identity",
    );
  if (
    !ownedAsset(nsis?.headerImage, "installer/zeus/") ||
    !ownedAsset(nsis?.sidebarImage, "installer/zeus/")
  ) {
    reasons.push(
      "NSIS header/sidebar must use Zeus-owned installer/zeus artwork",
    );
  }
  if (updater !== undefined) {
    reasons.push(
      "Zeus updater configuration must be absent until independent signature/publisher approval",
    );
    const upstream = effectiveWindowsConfig(base, windows, null);
    const key = upstream?.plugins?.updater?.pubkey;
    if (key && updater?.pubkey === key) {
      reasons.push("Zeus updater must not inherit the upstream trust key");
    }
  }
  if (bundle?.createUpdaterArtifacts)
    reasons.push("Zeus updater artifact creation must remain disabled");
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
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
  }
  const reasons = releaseBlockers(
    fromJson("desktop/tauri.conf.json"),
    fromJson("desktop/tauri.windows.conf.json"),
    release,
    read("desktop/Cargo.toml"),
    fromJson("zeus/product.json").releaseEnabled,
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
