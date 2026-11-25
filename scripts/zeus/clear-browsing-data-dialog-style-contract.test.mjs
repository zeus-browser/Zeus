import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const componentPath = "../../frame/src/features/settings/components/";
const dialog = read(`${componentPath}ClearBrowsingData.svelte`);
const css = read(`${componentPath}zeus-clear-browsing-data-dialog.css`);
const tokens = read("../../frame/src/styles/tokens/zeus-dialog.css");
const design = JSON.parse(read("../../zeus/ui/design-tokens.json"));

test("clear browsing data styling targets the portaled dialog in the native v1.5 document", () => {
  assert.match(dialog, /import "\.\/zeus-clear-browsing-data-dialog\.css";/);
  assert.match(dialog, /<Dialog\.Portal\s*>/);
  assert.match(
    dialog,
    /class="settings-dialog zeus-clear-browsing-data-dialog"/,
  );
  const rules = css.match(/^\s*:root[^{}]+(?=\{)/gm).map((rule) => rule.trim());
  assert.ok(rules.length > 0);
  for (const rule of rules) {
    assert.match(
      rule,
      /^:root:has\(\.shell\[data-zeus-native="v1\.5"\]\)\s+\.zeus-clear-browsing-data-dialog\b/,
    );
  }
  assert.match(css, /background-color: var\(--zeus-dialog-surface\)/);
  assert.match(css, /--color-muted: var\(--zeus-dialog-muted\)/);
  assert.match(
    css,
    /\[role="alert"\]\s*\{\s*color: var\(--zeus-dialog-alert\)/,
  );
  assert.match(
    css,
    /@media \(forced-colors: active\)[\s\S]*background: Canvas;[\s\S]*box-shadow: none;/,
  );
  assert.doesNotMatch(css, /\b(?:animation|transition)[\w-]*\s*:/);
});

test("clear browsing data dialog uses canonical Frost Light and Mystic Night tokens", () => {
  for (const [role, canonicalRole] of [
    ["surface", "surface-glass"],
    ["raised", "surface-raised"],
    ["text", "text-primary"],
    ["muted", "text-muted"],
  ]) {
    assert.ok(
      tokens.includes(`--zeus-dialog-${role}: var(--zeus-${canonicalRole});`),
    );
    assert.ok(
      tokens.includes(
        `--zeus-dialog-${role}: ${design.night[canonicalRole].toLowerCase()};`,
      ),
    );
  }
  assert.match(
    tokens,
    /:root\[data-theme="dark"\] \.zeus-clear-browsing-data-dialog/,
  );
});
