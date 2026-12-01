import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const read = (name) => readFileSync(join(root, name), "utf8");

test("native caption controls stay present without pointer hover and keep Windows' own commands", () => {
  const native = read("desktop/src/platform/windows_caption.rs");
  assert.ok(native.includes("const ZEUS_PERSISTENT_CAPTION: bool = true;"));
  assert.ok(native.includes("ZEUS_PERSISTENT_CAPTION && show"));
  assert.ok(native.includes("(*p).opacity = 255;"));
  assert.ok(native.includes("if ZEUS_PERSISTENT_CAPTION {\n            0.0"));
  assert.ok(native.includes("let page_left = if ZEUS_PERSISTENT_CAPTION {\n        None"));
  assert.ok(native.includes(".unwrap_or(rect.right - controls_width)"));
  assert.ok(native.includes(".clamp(0, (rect.right - controls_width).max(0))"));
  assert.ok(native.includes("SetWindowTextW(button, PCWSTR(name.as_ptr()))"));
  assert.ok(native.includes("SC_MINIMIZE"));
  assert.ok(native.includes("SC_MAXIMIZE"));
  assert.ok(native.includes("SC_RESTORE"));
  assert.ok(native.includes("SC_CLOSE"));
  assert.ok(native.includes('if ZEUS_PERSISTENT_CAPTION {\n        return;'));
  assert.ok(native.includes("(*p).suppressed"));
});

test("Chrome-like new-tab button follows the actual last tab, not the far right of the window", () => {
  const css = read("frame/src/styles/zeus/native.css");
  const top = read("frame/src/app/zeus/ZeusTopChrome.svelte");
  assert.ok(css.includes("padding-inline-end: 138px"));
  assert.match(css, /\.zeus-top-tabstrip\s*\{[^}]*flex:\s*0 1 auto;/s);
  assert.match(css, /\.zeus-top-tabstrip\s*\{[^}]*width:\s*max-content;/s);
  assert.ok(top.indexOf("</div>\n    <button") > top.indexOf("{/each}"));
  assert.ok(top.includes('aria-label="新しいタブ"'));
});

test("pending first-site navigation is visible, without relaxing its trusted presentation barrier", () => {
  const shell = read("frame/src/app/browser/Shell.svelte");
  const native = read("crates/zephium-app/src/shell/presentation.rs");
  assert.ok(shell.includes('data-zeus-navigation-pending'));
  assert.ok(shell.includes('tabs.activeTab()?.loading && browserPage.currentPage() === null'));
  assert.ok(shell.includes('aria-label="ページを読み込んでいます"'));
  assert.ok(native.includes("request_chrome_presentation"));
  assert.ok(native.includes("presentation_matches_current_url"));
});
