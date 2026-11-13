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
