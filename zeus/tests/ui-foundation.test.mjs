import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (p) => readFileSync(path.join(root, p), "utf8");
const tokens = JSON.parse(read("zeus/ui/design-tokens.json"));
const css = read("frame/src/styles/zeus/theme.css");
const frame = JSON.parse(read("frame/package.json"));
const lock = read("pnpm-lock.yaml");

test("Zeus canonical palette and dimensions match the standalone CSS", () => {
  assert.equal(tokens.lockedVisualAnchors.length, 10);
  for (const [name, value] of Object.entries(tokens.colors)) {
    assert.ok(css.includes("--zeus-" + name + ": " + value.toLowerCase() + ";"));
  }
  for (const [name, ref] of Object.entries(tokens.semantic)) {
    assert.ok(css.includes("--zeus-" + name + ": var(--zeus-" + ref + ");"));
  }
  for (const [name, pixels] of Object.entries(tokens.space)) {
    assert.ok(css.includes("--zeus-space-" + name + ": " + pixels + "px;"));
  }
  for (const [name, pixels] of Object.entries(tokens.radius)) {
    assert.ok(css.includes("--zeus-radius-" + name + ": " + pixels + "px;"));
  }
});

test("Zeus theme is available in both main and panel CSS yet remains opt-in", () => {
  for (const file of ["frame/src/styles/global.css", "frame/src/styles/panel.css"]) {
    assert.ok(read(file).includes('@import "./zeus/theme.css";'));
  }
  assert.ok(css.includes(":where([data-zeus-ui])"));
  assert.ok(css.includes("@media (prefers-reduced-motion: reduce)"));
  assert.ok(css.includes("@media (forced-colors: active)"));
  assert.ok(css.includes("pointer-events: none;"));
});

test("OSS additions are pinned with Bits UI reuse and independent shadcn-inspired component", () => {
  assert.equal(frame.dependencies["bits-ui"], "2.18.1");
  assert.equal(frame.dependencies["@lucide/svelte"], "1.72.0");
  assert.equal(frame.dependencies.motion, "14.12.0");
  for (const packageName of ["'@lucide/svelte'", "motion:"]) {
    assert.ok(lock.includes(packageName), "missing lockfile entry " + packageName);
  }
  const button = read("frame/src/shared/ui/zeus/GlassButton.svelte");
  assert.ok(button.includes('from "@lucide/svelte"'));
  assert.ok(button.includes("zeus-glass-button"));
  assert.ok(button.includes("@media (prefers-reduced-motion: reduce)"));
  assert.ok(read("frame/src/shared/ui/zeus/motion.ts").includes('from "motion"'));
});

test("Figma project and reference sites are recorded, but cannot overrule canonical PNG", () => {
  const doc = read("docs/zeus/FIGMA_DESIGN_SYSTEM.md");
  assert.ok(doc.includes("6dpxohrSfd8i8a97SP0Wvj"));
  assert.ok(doc.includes("DESIGN_CANONICAL_V1.md"));
  const sources = read("docs/zeus/UI_STACK_AND_REFERENCES.md");
  for (const host of ["bits-ui.com", "shadcn-svelte.com", "lucide.dev",
    "motion.dev", "figma.com/community", "mobbin.com", "tympanus.net/codrops"]) {
    assert.ok(sources.includes(host));
  }
  assert.ok(read("AGENTS.md").includes("UI_STACK_AND_REFERENCES.md"));
});
