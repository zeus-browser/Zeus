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
  ]);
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
  assert.equal(tokens.appearance.defaultAmbientMotion, false);
  assert.equal(tokens.appearance.honorPrefersReducedMotion, true);
  assert.deepEqual(tokens.appearance.motionProperties, ["transform", "opacity"]);
  assert.deepEqual(tokens.appearance.ambientMotionCyclesSeconds, [7.5, 9, 12]);
  assert.deepEqual(tokens.appearance.primaryReviewViewport, [1920, 1080]);
  assert.ok(css.includes("zeus-float-lightning 7.5s"));
  assert.ok(css.includes("zeus-float-geometry 12s"));
  assert.ok(css.includes("zeus-float-starmap 9s"));
  assert.ok(css.includes("translate3d(4px, -19px, 0)"));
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
});
