import { mkdir } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import { chromium } from "playwright";

// Actual Chromium UI-slider verification. Dedicated ephemeral browser
// context; no user profile, installed Zeus browser or privileged IPC.
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const output = path.join(root, "docs", "zeus", "reviews", "v1.4");
const url = process.env.ZEUS_PREVIEW_URL ?? "http://127.0.0.1:1428/zeus-preview.html";
await mkdir(output, { recursive: true });

const browser = await chromium.launch({ headless: true });
const results = [];
try {
  for (const [width, height] of [
    [1920, 1080],
    [1672, 941],
    [1366, 768],
  ]) {
    const context = await browser.newContext({
      viewport: { width, height },
      deviceScaleFactor: 1,
      reducedMotion: "no-preference",
    });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (err) => errors.push(err.message));
    await page.goto(url, { waitUntil: "networkidle" });
    await page.evaluate(() => document.fonts.ready);

    const measurements = () =>
      page.evaluate(() => {
        const rect = (selector) => {
          const el = document.querySelector(selector);
          if (!el) return null; // New-tab-only cards are hidden on Settings.
          const box = el.getBoundingClientRect();
          return { width: box.width, height: box.height };
        };
        return {
          scale: Number(
            getComputedStyle(document.querySelector(".zeus-chrome")).getPropertyValue(
              "--zeus-ui-scale",
            ),
          ),
          tab: rect(".zeus-tab"),
          nav: rect(".zeus-navbar"),
          rail: rect(".zeus-side-rail"),
          shortcut: rect(".zeus-shortcut-plate"),
          overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
        };
      });

    const normal = await measurements();
    assert.equal(normal.scale, 1);
    assert.equal(normal.tab.height, 32);
    assert.equal(normal.rail.width, width <= 830 ? 56 : 64);
    assert.equal(normal.shortcut.width, 72);
    if (width === 1920)
      await page.screenshot({ path: path.join(output, "zeus-default-1920x1080.png") });

    await page.getByRole("button", { name: "設定", exact: true }).click();
    const slider = page.getByRole("slider", { name: /操作UIの大きさ/ });
    assert.equal(await slider.inputValue(), "1");

    await slider.focus();
    await slider.press("Home");
    await page.waitForFunction(
      () =>
        getComputedStyle(document.querySelector(".zeus-chrome"))
          .getPropertyValue("--zeus-ui-scale")
          .trim() === "0.8",
    );
    if (width !== 1672)
      await page.screenshot({ path: path.join(output, `zeus-settings-80-${width}x${height}.png`) });
    await page.getByRole("button", { name: "新しいタブへ戻る" }).click();
    const small = await measurements();
    assert.ok(Math.abs(small.tab.height - 25.6) < 0.1);
    assert.ok(Math.abs(small.shortcut.width - 57.6) < 0.1);
    assert.ok(small.rail.width < normal.rail.width);
    assert.equal(small.overflow, 0);
    if (width === 1920)
      await page.screenshot({ path: path.join(output, "zeus-compact-1920x1080.png") });
    await page.getByRole("button", { name: "設定", exact: true }).click();
    await slider.focus();
    await slider.press("End");
    await page.waitForFunction(
      () =>
        getComputedStyle(document.querySelector(".zeus-chrome"))
          .getPropertyValue("--zeus-ui-scale")
          .trim() === "1.25",
    );
    if (width !== 1672)
      await page.screenshot({
        path: path.join(output, `zeus-settings-125-${width}x${height}.png`),
      });
    await page.getByRole("button", { name: "新しいタブへ戻る" }).click();
    const large = await measurements();
    assert.ok(Math.abs(large.tab.height - 40) < 0.1);
    assert.ok(Math.abs(large.rail.width - 80) < 0.1);
    assert.ok(Math.abs(large.shortcut.width - 90) < 0.1);
    assert.equal(large.overflow, 0);
    if (width === 1920)
      await page.screenshot({ path: path.join(output, "zeus-large-1920x1080.png") });
    await page.reload({ waitUntil: "networkidle" });
    const persisted = await measurements();
    assert.equal(persisted.scale, 1.25);
    assert.ok(Math.abs(persisted.tab.height - 40) < 0.1);

    await page.getByRole("button", { name: "設定", exact: true }).click();
    await page.getByRole("button", { name: "標準に戻す" }).click();
    const reset = await measurements();
    assert.equal(reset.scale, 1);
    assert.equal(reset.tab.height, 32);

    await page.getByRole("switch", { name: "ダークモード", exact: true }).click();
    assert.equal(await page.locator(".zeus-chrome").getAttribute("data-theme"), "dark");
    await page.getByRole("switch", { name: "浮遊アニメーション", exact: true }).click();
    assert.equal(await page.locator(".zeus-chrome").getAttribute("data-motion"), "on");
    const count = await page.locator(".zeus-parametric-orbit").count();
    assert.equal(count, 18);
    assert.deepEqual(errors, []);

    results.push({
      viewport: `${width}x${height}`,
      minTab: small.tab.height,
      defaultTab: normal.tab.height,
      maxTab: large.tab.height,
      minRail: small.rail.width,
      maxRail: large.rail.width,
      saveReload: true,
      reset: true,
      noOverflow: true,
      darkMotion: true,
    });
    await context.close();
  }
  const result = { passed: true, results, screenshots: output };
  process.stdout.write(JSON.stringify(result, null, 2) + "\n");
} finally {
  await browser.close();
}
