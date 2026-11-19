import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (relative) => readFileSync(path.join(root, relative), "utf8");
const preview = read("frame/src/app/zeus/ZeusChromePreview.svelte");
const css = read("frame/src/app/zeus/zeus-chrome.css");
const svg = read("frame/public/zeus/geometry.svg");

test("visual preview contains all approved Zeus full-frame anchors", () => {
  for (const marker of [
    "zeus-windowbar", "zeus-navbar", "zeus-side-rail", "zeus-brandmark",
    "zeus-search-shell", "zeus-shortcuts", "zeus-bottom-widgets",
    "zeus-news-widget", "zeus-clock-widget", "zeus-weather-widget",
  ]) {
    assert.ok(preview.includes(marker), "missing UI element " + marker);
    assert.ok(css.includes("." + marker), "missing styling for " + marker);
  }
  assert.ok(preview.includes("FAST <span>/</span> PRIVATE <span>/</span> FLEXIBLE"));
});

test("the reference geometry is CSS+SVG, not a flattened screenshot or a busy animated canvas", () => {
  assert.ok(svg.includes('viewBox="0 0 1672 850"'));
  assert.ok(svg.includes("<path"));
  assert.ok(svg.includes("<linearGradient"));
  assert.ok(!svg.includes("<script"));
  assert.ok(!svg.includes("<image"));
  assert.ok(css.includes('url("/zeus/geometry.svg")'));
  assert.ok(!css.includes("zeus-ui-reference-original.png"));
  assert.ok(!preview.includes("<canvas"));
});

test("review preview is isolated from trusted native browser and accurately labels fake data", () => {
  const cfg = read("frame/vite.zeus-preview.config.ts");
  const html = read("frame/zeus-preview.html");
  const production = read("frame/vite.config.ts");
  assert.ok(cfg.includes("zeus-preview.html"));
  assert.ok(html.includes("zeus-preview.ts"));
  assert.ok(!production.includes("zeus-preview"));
  assert.ok(preview.includes("デザインプレビュー"));
  assert.ok(preview.includes("サンプル"));
  assert.ok(preview.includes("天気未接続"));
  assert.ok(!preview.includes("commands.runCommand"));
  assert.ok(!preview.includes("window.location.href"));
});

test("Frost Light / Mystic Night are user-controlled and locally persisted", () => {
  const product = JSON.parse(read("zeus/product.json"));
  const tokens = JSON.parse(read("zeus/ui/design-tokens.json"));
  assert.deepEqual(product.design.approvedAmendments, [
    "docs/zeus/DESIGN_AMENDMENT_V1_1.md",
    "docs/zeus/DESIGN_AMENDMENT_V1_2.md",
    "docs/zeus/DESIGN_AMENDMENT_V1_3.md",
    "docs/zeus/DESIGN_AMENDMENT_V1_4.md",
    "docs/zeus/DESIGN_AMENDMENT_V1_5.md",
  ]);
  assert.equal(product.design.approvedMotionExperiment, "docs/zeus/DESIGN_AMENDMENT_V1_3.md");
  assert.equal(product.design.defaultMajesty, true);
  assert.equal(product.design.status, "owner-approved-visual-v1.5-native-qa-first-stage");
  assert.equal(product.nativeUiMigration.qaIdentity, "app.zeus.native-qa");
  assert.equal(product.nativeUiMigration.googleYoutubeLoginValidated, false);
  assert.equal(product.nativeUiMigration.stableDistributionEnabled, false);
  assert.deepEqual(tokens.appearance.themes, ["light", "dark"]);
  assert.equal(tokens.appearance.defaultTheme, "light");
  assert.ok(preview.includes('data-theme={theme}'));
  assert.ok(preview.includes("zeus.preview.theme"));
  assert.ok(preview.includes("zeus-theme-toggle"));
  assert.ok(preview.includes('role="switch"'));
  assert.ok(css.includes('.zeus-chrome[data-theme="dark"]'));
  assert.ok(css.includes("color-scheme: dark"));
});

test("celestial SVG and floating animation are independently optional and respect reduced motion", () => {
  const tokens = JSON.parse(read("zeus/ui/design-tokens.json"));
  const constellations = read("frame/public/zeus/constellations.svg");
  const kinetic = read("frame/src/app/zeus/ZeusKineticField.svelte");
  assert.equal(tokens.appearance.defaultAmbientMotion, false);
  assert.equal(tokens.appearance.honorPrefersReducedMotion, true);
  assert.deepEqual(tokens.appearance.motionProperties, ["transform"]);
  assert.equal(tokens.appearance.motionModel, "independent-parametric-ellipses");
  assert.deepEqual(tokens.appearance.primaryReviewViewport, [1920, 1080]);
  assert.ok(css.includes("zeus-float-lightning 7.5s"));
  assert.ok(css.includes("@keyframes zeus-parametric-orbit"));
  assert.ok(css.includes("calc(var(--orbit-x) * .7071)"));
  assert.ok(kinetic.includes('class="zeus-parametric-orbit"'));
  assert.ok(kinetic.includes('class="zeus-parametric-turn"'));
  assert.ok(preview.includes('import ZeusKineticField'));
  assert.ok(preview.includes('<ZeusKineticField />'));
  assert.ok(preview.includes('class="zeus-brand-bolt"'));
  assert.ok(!css.includes("zeus-float-geometry"));
  assert.ok(!css.includes("zeus-float-starmap"));
  assert.ok(constellations.includes('viewBox="0 0 1672 850"'));
  assert.ok(constellations.includes("<circle"));
  assert.ok(constellations.includes("<path"));
  assert.ok(!constellations.includes("<script"));
  assert.ok(css.includes('url("/zeus/constellations.svg")'));
  assert.ok(css.includes('.zeus-chrome[data-motion="on"]'));
  assert.ok(css.includes("@keyframes zeus-float-lightning"));
  assert.ok(preview.includes("zeus.preview.motion"));
  assert.ok(preview.includes("prefers-reduced-motion: reduce"));
  assert.ok(preview.includes("motionEnabled && !reducedMotion"));
  assert.ok(read("AGENTS.md").includes("DESIGN_AMENDMENT_V1_1.md"));
  assert.ok(read("AGENTS.md").includes("DESIGN_AMENDMENT_V1_2.md"));
  assert.ok(read("AGENTS.md").includes("DESIGN_AMENDMENT_V1_3.md"));
});

test("compact browser density and ring-versus-bolt motion boundaries", () => {
  const tokens = JSON.parse(read("zeus/ui/design-tokens.json"));
  assert.equal(tokens.chromeDensity.tabHeightPx, 32);
  assert.equal(tokens.chromeDensity.navbarHeightPx, 46);
  assert.equal(tokens.chromeDensity.railWidthPx, 64);
  assert.equal(tokens.chromeDensity.shortcutPlateWidthPx, 72);
  assert.ok(css.includes('height: 32px;'));
  assert.ok(css.includes('left: 64px;'));
  assert.ok(css.includes('.zeus-chrome[data-motion="on"] .zeus-brand-bolt'));
  assert.ok(!css.includes('.zeus-chrome[data-motion="on"] .zeus-brandmark svg'));
  assert.ok(css.includes('.zeus-chrome .zeus-parametric-orbit,'));
});

test("owner controls browser chrome size and locally persists a bounded slider", () => {
  const tokens = JSON.parse(read("zeus/ui/design-tokens.json"));
  assert.deepEqual(tokens.appearance.controlSizeScale, {
    min: 0.8, default: 1, max: 1.25, step: 0.01,
    storageKey: "zeus.preview.controlScale",
  });
  for (const marker of [
    'id="zeus-control-scale"',
    'type="range"',
    'min="0.8"',
    'max="1.25"',
    'step="0.01"',
    "zeus.preview.controlScale",
    "setControlScale(1)",
    "Math.max(0.8, Math.min(1.25, next))",
    "style:--zeus-ui-scale={controlScale}",
  ]) assert.ok(preview.includes(marker), "missing UI scale contract: " + marker);
  for (const marker of [
    "var(--zeus-shell-height)",
    "var(--zeus-command-width)",
    "height: calc(32px * var(--zeus-ui-scale))",
    "width: calc(72px * var(--zeus-ui-scale))",
  ]) assert.ok(css.includes(marker), "missing scalable CSS: " + marker);
  assert.ok(read("AGENTS.md").includes("DESIGN_AMENDMENT_V1_4.md"));
});

test("local password and Google sign-in goals are gated and sound cues are silent", () => {
  const product = JSON.parse(read("zeus/product.json"));
  const contract = read("docs/zeus/IDENTITY_AND_PASSWORD_TARGET.md");
  const cues = read("frame/src/app/zeus/interaction-cues.ts");
  assert.equal(product.productNorthStar.accountLoginGoal, "google-youtube-web-sign-in-feasibility-gated");
  assert.equal(product.productNorthStar.localPasswordGoal, "secure-save-edit-delete-autofill");
  assert.equal(product.productNorthStar.googleChromeSyncRequired, false);
  assert.ok(contract.includes("WebView2"));
  assert.ok(contract.includes("OAuth"));
  assert.ok(contract.includes("origin-bound"));
  for (const cue of ["tab.open", "tab.close", "tab.select"]) {
    assert.ok(cues.includes(cue));
  }
  assert.ok(!cues.includes("new Audio"));
  assert.ok(!cues.includes("play()"));
  assert.ok(preview.includes('interactionCues.emit("tab.open")'));
  assert.ok(preview.includes('interactionCues.emit("tab.close")'));
  assert.ok(preview.includes('interactionCues.emit("tab.select")'));
});

test("v1.5 Olympian poise is optional, locally saved, and ring remains stationary", () => {
  const tokens = JSON.parse(read("zeus/ui/design-tokens.json"));
  assert.deepEqual(tokens.appearance.majesticDetails, {
    defaultEnabledInPreview: true,
    storageKey: "zeus.preview.majesticDetails",
    ownerApproval: "approved-default-v1.5",
  });
  assert.ok(preview.includes('data-majesty={majesticDetails ? "on" : "off"}'));
  assert.ok(preview.includes("zeus.preview.majesticDetails"));
  assert.ok(preview.includes('aria-label="荘厳な意匠"'));
  assert.ok(preview.includes('class="zeus-majestic-crest"'));
  assert.ok(css.includes('.zeus-chrome[data-majesty="on"] .zeus-majestic-crest'));
  assert.ok(!css.includes('.zeus-chrome[data-motion="on"] .zeus-majestic-crest'));
  assert.ok(read("docs/zeus/DESIGN_AMENDMENT_V1_5.md").includes("Owner-approved"));
});

test("Work inheritance and generic Native Developer Agent have bounded future gates", () => {
  const product = JSON.parse(read("zeus/product.json"));
  const target = read("docs/zeus/NATIVE_DEVELOPER_AGENT_TARGET.md");
  assert.equal(product.developerAgentGoal.base, "reuse-upstream-work");
  assert.equal(product.developerAgentGoal.focus, "general-native-browser-diagnostics");
  assert.equal(product.developerAgentGoal.liminalRequired, false);
  assert.equal(product.developerAgentGoal.status, "planned-not-implemented");
  assert.equal(product.developerAgentGoal.observePolicyContract, "qa-only-pure-rust-scope-no-live-observation");
  assert.equal(product.developerAgentGoal.evidencePolicyContract, "qa-only-bounded-enums-no-live-page-capture");
  assert.equal(product.developerAgentGoal.workOwnerStatus, "qa-work-owned-30s-local-lease-readonly-native-cdp-sample-source-not-native-qualified");
  assert.equal(product.developerAgentGoal.nativeWitnessStatus, "qa-work-read-only-rechecked-no-consent-or-page-collection");
  assert.equal(product.developerAgentGoal.nativeRevocationStatus, "qa-engine-shell-event-preflight-cancellation-not-atomic-grants");
  assert.equal(product.developerAgentGoal.nativeScopeStatus, "qa-selected-tab-scoped-readonly-sample-with-native-consent");
  assert.equal(product.developerAgentGoal.nativeNavigationFenceStatus, "qa-native-policy-fences-committed-document-before-sampling");
  assert.equal(product.developerAgentGoal.nativeConsentStatus, "qa-native-os-dialog-pre-post-document-match-no-page-reader");
  assert.equal(product.developerAgentGoal.nativeExpiryStatus, "qa-receipt-bound-native-30s-timer-revokes-and-cancels-sample");
  assert.equal(product.developerAgentGoal.observeUiStatus, "qa-one-action-native-consent-auto-sample-auto-revoke-localhost-native-pass-broader-qa-open");
  assert.equal(product.developerAgentGoal.readOnlySampleStatus, "qa-only-cdp-bounded-dom-node-runtime-console-exception-browser-log-network-event-counts-not-native-qualified");
  assert.ok(product.developerAgentGoal.prerequisites.includes("identity-and-password-feasibility"));
  assert.ok(product.gates.includes("work-windows-inheritance"));
  assert.ok(product.gates.includes("native-developer-agent-read-only-observe"));
  assert.ok(product.gates.includes("zma-read-only-audit"));
  const north = read("docs/zeus/PRODUCT_NORTH_STAR_V1.md");
  assert.ok(north.includes("**G6 Work and Native Developer Agent"));
  assert.ok(north.includes("**G7 ZMA maintenance"));
  for (const term of [
    "Phase 0", "Phase 1", "Phase 2", "Phase 3", "Phase 4",
    "DOM", "Console", "Network", "redact", "Work",
    "read-only", "one-tab", "Liminal", "CDP", "lease",
  ]) assert.ok(target.toLowerCase().includes(term.toLowerCase()), "missing agent target: " + term);
  assert.ok(read("docs/zeus/PRODUCT_NORTH_STAR_V1.md").includes("NATIVE_DEVELOPER_AGENT_TARGET.md"));
  assert.ok(read("AGENTS.md").includes("NATIVE_DEVELOPER_AGENT_TARGET.md"));
});
