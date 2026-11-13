import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const read = (path) => readFileSync(join(root, path), "utf8");
const locales = readdirSync(join(root, "frame/messages")).filter((x) => x.endsWith(".json"));

test("Every locale uses Zeus for owned browser settings, never upstream account providers", () => {
  assert.equal(locales.length, 13);
  for (const locale of locales) {
    const m = JSON.parse(read(`frame/messages/${locale}`));
    for (const key of ["settings_about", "general_default_title", "general_login_title"]) {
      assert.ok(m[key].includes("Zeus"), `${locale} ${key} is not Zeus-branded`);
      assert.ok(!m[key].includes("Zephium"), `${locale} ${key} leaks product brand`);
    }
    // These labels refer to a real hosted provider, not to the forked app.
    for (const key of ["account_intro_title", "account_server_default", "ai_cloud_title"]) {
      assert.ok(m[key].includes("Zephium"), `${locale} ${key} mislabels upstream service`);
    }
  }
});

test("Settings use Zeus artwork while retaining explicit OSS upstream credit", () => {
  const general = read("frame/src/features/settings/components/sections/GeneralPage.svelte");
  const about = read("frame/src/features/settings/components/sections/AboutPage.svelte");
  assert.ok(!general.includes("/zephium-icon.png"));
  assert.ok(general.includes("<Zap"));
  assert.ok(about.includes('aria-label="Zeus Browser"'));
  assert.ok(about.includes("Built on the open-source Zephium browser"));
  assert.ok(!about.includes('class="zephium-wordmark"'));
  const gallery = read("frame/src/features/settings/components/appearance/ThemeGallery.svelte");
  assert.ok(gallery.includes('entry.id === "zephium" ? "Zeus" : entry.name'));
});

test("Frost Light has legible dark typography, Mystic Night retains its pale ceremonial type", () => {
  const home = read("frame/src/app/zeus/native-home.css");
  assert.match(home, /\.zeus-native-home\s*\{[^}]*color:\s*#23375e;/);
  assert.match(
    home,
    /:root\[data-theme="dark"\] \.zeus-native-home\s*\{[^}]*color:\s*#f6f1e9;/,
  );
  assert.ok(home.includes(':root:not([data-theme="dark"]) .zeus-brand-bolt path:first-child'));
  assert.ok(home.includes('.zeus-native-home :is(.zeus-parametric-orbit, .zeus-parametric-turn, .zeus-brand-bolt)'));
});
