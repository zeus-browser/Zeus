import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, resolve, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const read = (path) => readFileSync(join(root, path), "utf8");

test("History, Downloads and Settings get lazy Zeus style without replacing their native functionality", () => {
  const css = read("frame/src/styles/zeus/native-internal.css");
  const files = [
    "frame/src/features/history/components/HistoryPage.svelte",
    "frame/src/features/library/components/LibraryPage.svelte",
    "frame/src/features/settings/components/Settings.svelte",
  ];
  for (const path of files) {
    assert.ok(read(path).includes('import "$styles/zeus/native-internal.css"'), path);
  }
  assert.ok(css.includes('.shell[data-zeus-native="v1.5"]'));
  assert.ok(css.includes(':root[data-theme="dark"]'));
  assert.ok(css.includes("@media (forced-colors: active)"));
  assert.ok(read(files[0]).includes("historySession(profile, \"page\")"));
  assert.ok(read(files[0]).includes("void session.clear()"));
  assert.ok(read(files[1]).includes("loadDownloadsList"));
  assert.ok(read(files[2]).includes("loaders = {"));
  assert.ok(!read("frame/src/styles/global.css").includes("native-internal.css"));
});

test("Downloads offers the same full-page action as History without duplicating its data path", () => {
  const downloads = read("frame/src/features/tools/components/previews/DownloadsView.svelte");
  const history = read("frame/src/features/tools/components/previews/HistoryView.svelte");
  assert.ok(history.includes('browser.open("history")'));
  assert.ok(downloads.includes('browser.open("downloads")'));
  assert.ok(downloads.includes("viewProps.onclose()"));
  assert.ok(downloads.includes("onexpand={expand}"));
  assert.ok(downloads.includes("loadDownloadsList"));
});

test("Extension manager inherits Zeus internal-page identity without changing its permission actions", () => {
  const page = read("frame/src/features/webext/components/WebExtensionManager.svelte");
  const row = read("frame/src/features/webext/components/ExtensionRow.svelte");
  const css = read("frame/src/styles/zeus/native-internal.css");
  assert.ok(page.includes('import "$styles/zeus/native-internal.css"'));
  assert.ok(page.includes('class="library-shell zeus-webext-library"'));
  assert.ok(page.includes('class="zeus-internal-heading"'));
  assert.ok(css.includes('.shell[data-zeus-native="v1.5"] .zeus-webext-library .card'));
  assert.ok(page.includes('void webext.chooseFile(id === "folder")'));
  assert.ok(row.includes('void webext.setAccess(extension.id, id)'));
  assert.ok(row.includes('void webext.uninstall(extension.id)'));
});
