import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const source = readFileSync(
  new URL(
    "../../frame/src/features/tabs/components/NavigationError.svelte",
    import.meta.url,
  ),
  "utf8",
);
const css = readFileSync(
  new URL("../../frame/src/styles/zeus/navigation-error.css", import.meta.url),
  "utf8",
);
const shell = readFileSync(
  new URL("../../frame/src/app/browser/Shell.svelte", import.meta.url),
  "utf8",
);

test("error visual layer is lazy and only targets v1.5 trusted Shell failures", () => {
  assert.ok(source.includes('import "$styles/zeus/navigation-error.css";'));
  assert.ok(shell.includes("loader={loadNavigationError}"));
  assert.doesNotMatch(shell, /import\s+["'].*navigation-error\.css/);
  assert.match(css, /\.shell\[data-zeus-native="v1\.5"\] \.failed-page/);
  assert.ok(css.includes("var(--color-page)"));
  assert.ok(css.includes("var(--color-text)"));
  assert.match(css, /@media \(forced-colors: active\)/);
  assert.doesNotMatch(
    css,
    /(^|\n)\s*(?:body|html|iframe|video|\.webview)\b[^\n]*\{/,
  );
});

test("certificate bypass, blocked-site controls and native IPC remain unchanged", () => {
  assert.ok(source.includes("commands.tabsContinuePastCertificate(tab.id)"));
  assert.ok(
    source.includes("commands.tabsContinuePastBlock(tab.id, failure.url)"),
  );
  assert.ok(source.includes("m.navigation_error_certificate_unsafe()"));
  assert.match(source, /aria-expanded=\{details\}/);
});
