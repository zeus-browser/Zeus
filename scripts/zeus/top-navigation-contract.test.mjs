import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const read = (name) => readFileSync(path.join(root, name), "utf8");

test("Zeus has one permanent top tabstrip, one authoritative address field", () => {
  const shell = read("frame/src/app/browser/Shell.svelte");
  const top = read("frame/src/app/zeus/ZeusTopChrome.svelte");
  assert.ok(shell.includes("<ZeusTopChrome onSelect={selectTab} />"));
  assert.ok(top.includes('aria-label="タブ一覧"'));
  assert.ok(top.includes('aria-label="ブラウザ操作"'));
  assert.ok(top.includes("onSelect(tab.id)"));
  assert.ok(top.includes("data-zephium-tab-id={tab.id}"));
  assert.ok(top.includes('data-zephium-tab-url={tab.url ?? ""}'));
  assert.ok(top.includes("data-zephium-projection-revision={tab.projection_revision}"));
  assert.ok(top.includes("data-zephium-tab-label>{tab.title}</span>"));
  assert.ok(top.includes("tabs.close(tab.id)"));
  assert.ok(top.includes("onclick={tabs.open}"));
  assert.ok(top.includes("<AddressField>"));
  assert.equal((shell.match(/<AddressField/g) ?? []).length, 0);
  assert.equal((top.match(/<AddressField/g) ?? []).length, 1);
  assert.ok(top.includes("SiteDetails"));
  assert.ok(top.includes("BlockerShield"));
});

test("Native content cannot cover the top toolbar, and fullscreen media remains full-window", () => {
  const layout = read("crates/zephium-core/src/layout.rs");
  const rust = read("crates/zephium-app/src/shell/window_layout.rs");
  const css = read("frame/src/styles/zeus/native.css");
  assert.match(layout, /cfg!\(target_os = "windows"\)\s*\{\s*76\.0\s*\}/);
  assert.ok(layout.includes("84.0, 936.0, 708.0"));
  assert.ok(rust.includes("metrics.caption = 0.0"));
  assert.ok(css.includes('flex: 0 0 76px'));
  assert.ok(css.includes(".zeus-top-tabstrip"));
  assert.ok(!css.includes(".zeus-top-chrome:hover"));
});

test("No left-edge hover required for normal tabs and shortcut opens a native tab", () => {
  const mode = read("frame/src/session/sidebar-mode.svelte.ts");
  const shell = read("frame/src/app/browser/Shell.svelte");
  const home = read("frame/src/app/zeus/ZeusNativeHome.svelte");
  assert.ok(mode.includes("enableZeusPersistentRail"));
  assert.ok(mode.includes('mode = "compact"'));
  assert.ok(mode.includes('if (zeusPersistentRail) return;'));
  assert.ok(shell.includes("enableZeusPersistentRail()"));
  assert.ok(home.includes("commands.browserOpenUrl(link.url, true)"));
  assert.ok(!shell.includes("<TabRail"));
});

test("Settings alone widens the auxiliary rail so navigation labels and search are readable", () => {
  const mode = read("frame/src/session/sidebar-mode.svelte.ts");
  const shell = read("frame/src/app/browser/Shell.svelte");
  assert.ok(mode.includes("export function setZeusSettingsExpanded(expanded: boolean)"));
  assert.ok(mode.includes('mode = expanded ? "default" : "compact"'));
  assert.ok(shell.includes('setZeusSettingsExpanded(browserPage.currentPage() === "settings")'));
  assert.ok(shell.includes("<ZeusTopChrome onSelect={selectTab} />"));
});

test("Zeus-owned ask labels do not display upstream brand", () => {
  const brand = read("frame/src/app/zeus/brand.ts");
  const tools = read("frame/src/features/dock/lib/dock-tools.ts");
  const composer = read("frame/src/features/assist/components/Composer.svelte");
  const views = read("frame/src/features/tools/components/tool-views.ts");
  const faults = read("frame/src/features/assist/lib/faults.ts");
  assert.ok(brand.includes('replaceAll("Zephium", "Zeus")'));
  assert.ok(tools.includes("zeusBrandLabel(m.panel_ask_zephium())"));
  assert.ok(composer.includes("zeusBrandLabel(m.assist_placeholder())"));
  assert.ok(views.includes("zeusBrandLabel(m.tool_zephium())"));
  assert.ok(faults.includes("zeusBrandLabel(m.assist_refusal_no_model_help())"));
});
