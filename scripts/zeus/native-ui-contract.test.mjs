import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const source = (file) => readFileSync(path.join(root, file), "utf8");
const shell = source("frame/src/app/browser/Shell.svelte");
const home = source("frame/src/app/zeus/ZeusNativeHome.svelte");
const appearance = source("frame/src/domain/native-appearance/native-appearance.svelte.ts");
const nativeCss = source("frame/src/styles/zeus/native.css");
const homeCss = source("frame/src/app/zeus/native-home.css");

test("Native Zeus UI is attached to the actual Shell without replacing Browse/Work", () => {
  assert.ok(shell.includes('data-zeus-native="v1.5"'));
  assert.ok(shell.includes("loadZeusNativeHome = () => import("));
  assert.ok(shell.includes("zeusNativeAppearance.init()"));
  assert.ok(shell.includes("loadNewTabSearch"));
  assert.ok(shell.includes("loader={loadWorkWorkspace}"));
  assert.ok(shell.includes('browserPage.currentPage() === "settings"'));
  assert.ok(shell.includes("<Sidebar"));
  assert.ok(!home.includes("デザインプレビューです"));
});

test("Native newtab shortcuts and search use real app commands", () => {
  assert.ok(home.includes("{@render search()}"));
  assert.ok(home.includes("commands.browserOpenUrl(link.url, event.ctrlKey || event.metaKey)"));
  assert.ok(home.includes('browserPage.open("history")'));
  assert.ok(home.includes('browserPage.open("work")'));
  assert.ok(home.includes('preferences.set("appearance"'));
  assert.ok(home.includes('aria-label="浮遊アニメーション"'));
  assert.ok(!home.includes("preview.notice"));
});

test("Motion, real control scale and distinct UI scope are bounded", () => {
  assert.ok(appearance.includes("Math.max(0.8, Math.min(1.25"));
  assert.ok(appearance.includes('window.matchMedia("(prefers-reduced-motion: reduce)")'));
  assert.ok(appearance.includes("this.motion && !this.reduced"));
  assert.ok(nativeCss.includes(".shell[data-zeus-native"));
  assert.ok(homeCss.includes('data-zeus-motion="on"'));
  assert.ok(nativeCss.includes(":root[data-theme=\"dark\"]"));
  assert.ok(homeCss.includes(".zeus-native-crest"));
  assert.ok(homeCss.includes(".zeus-brand-bolt"));
  assert.ok(homeCss.includes(".zeus-native-search"));
  assert.ok(!nativeCss.includes("iframe"));
  assert.ok(home.includes('import "./native-home.css"'));
  assert.ok(source("frame/src/styles/global.css").includes('@import "./zeus/native.css";'));
});
