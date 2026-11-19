import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join, resolve } from "node:path";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const read = (file) => readFileSync(join(root, file), "utf8");

test("native chrome presentation and return verify only the unique, canonical top-tab identity", () => {
  const native = read("desktop/src/lib.rs");
  const presentation = native
    .split("pub(crate) fn apply_chrome_presentation(")[1]
    .split("pub(crate) fn restore_browser_chrome(")[0];
  const restoring = native
    .split("pub(crate) fn restore_browser_chrome(")[1]
    .split("const LAUNCHER_THEME_KEYS:")[0];
  for (const [name, source] of [
    ["presentation", presentation],
    ["return", restoring],
  ]) {
    assert.ok(source, `missing ${name} barrier`);
    assert.match(source, /\.zeus-top-tabstrip \[data-zephium-tab-id\]/);
    assert.doesNotMatch(
      source,
      /querySelectorAll\(['"]\[data-zephium-tab-id\]['"]\)/,
    );
    assert.match(source, /zephiumProjectionRevision/);
    assert.match(source, /zephiumTabUrl/);
    assert.match(source, /\[data-zephium-tab-label\]/);
  }
  assert.match(restoring, /rows\.length !== 1/);
  assert.match(presentation, /matches\.length > 1/);
  assert.match(presentation, /!row && active === tab\.id/);
  assert.match(restoring, /\[data-zephium-address\]/);
});

test("the canonical top strip is persistent, but other views intentionally replicate tab markers", () => {
  const shell = read("frame/src/app/browser/Shell.svelte");
  const top = read("frame/src/app/zeus/ZeusTopChrome.svelte");
  const rail = read("frame/src/features/tabs/components/TabRail.svelte");
  const workPreview = read(
    "frame/src/features/work/components/pane/BrowserPane.svelte",
  );
  assert.match(shell, /<ZeusTopChrome onSelect=\{selectTab\}/);
  assert.match(top, /class="zeus-top-tabstrip"/);
  assert.match(top, /data-zephium-tab-id=\{tab\.id\}/);
  assert.match(rail, /data-zephium-tab-id=\{tab\.id\}/);
  assert.match(workPreview, /data-zephium-tab-id=\{tab\.id\}/);
  // In Work, clicking an ordinary top tab must request native browsing, not
  // turn it into a Work preview or demand a second user confirmation.
  const select = shell
    .split("function selectTab(id: string)")[1]
    ?.split("</script>")[0];
  assert.ok(select);
  assert.match(select, /tabs\.activate\(id\)/);
  assert.doesNotMatch(select, /requestTab\(id\)/);
});
