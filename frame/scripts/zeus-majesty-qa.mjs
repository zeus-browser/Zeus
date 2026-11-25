import { mkdir } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import { chromium } from "playwright";

// Standalone Chromium UI regression. Not a native Zeus browser build.
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const folder = path.join(root, "docs", "zeus", "reviews", "v1.5");
const url = process.env.ZEUS_PREVIEW_URL ?? "http://127.0.0.1:1428/zeus-preview.html";
await mkdir(folder, { recursive: true });

const browser = await chromium.launch({ headless: true });
const results = [];
try {
  for (const [width, height] of [
    [1920, 1080],
    [1366, 768],
  ]) {
    const context = await browser.newContext({
      viewport: { width, height },
      deviceScaleFactor: 1,
      reducedMotion: "no-preference",
    });
    const page = await context.newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(error.message));
    await page.goto(url, { waitUntil: "networkidle" });
    await page.evaluate(() => document.fonts.ready);

    const measure = () =>
      page.evaluate(() => {
        const rect = (selector) => {
          const bounds = document.querySelector(selector).getBoundingClientRect();
          return { x: bounds.x, y: bounds.y, w: bounds.width, h: bounds.height };
        };
        return {
          tab: rect(".zeus-tab"),
          ring: rect(".zeus-brandmark svg circle"),
          crestDisplay: getComputedStyle(document.querySelector(".zeus-majestic-crest")).display,
          backdrop: getComputedStyle(document.querySelector(".zeus-chrome")).backgroundImage,
          scale: Number(
            getComputedStyle(document.querySelector(".zeus-chrome")).getPropertyValue(
              "--zeus-ui-scale",
            ),
          ),
          overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
        };
      });
    const ceremonial = await measure();
    assert.equal(await page.locator(".zeus-chrome").getAttribute("data-majesty"), "on");
    assert.equal(ceremonial.crestDisplay, "block");
    assert.equal(ceremonial.scale, 1);
    assert.equal(ceremonial.tab.h, 32);
    assert.ok(ceremonial.overflow <= 0);
    await page.screenshot({ path: path.join(folder, `light-ceremonial-${width}x${height}.png`) });

    await page.getByRole("button", { name: "設定", exact: true }).click();
    await page.getByRole("switch", { name: "荘厳な意匠" }).click();
    await page.getByRole("button", { name: "新しいタブへ戻る" }).click();
    const baseline = await measure();
    assert.equal(await page.locator(".zeus-chrome").getAttribute("data-majesty"), "off");
    assert.equal(baseline.crestDisplay, "none");
    assert.equal(baseline.scale, ceremonial.scale);
    assert.deepEqual(baseline.tab, ceremonial.tab);
    assert.deepEqual(baseline.ring, ceremonial.ring);
    assert.notEqual(baseline.backdrop, ceremonial.backdrop);
    assert.ok(baseline.overflow <= 0);
    await page.screenshot({ path: path.join(folder, `light-baseline-${width}x${height}.png`) });
    await page.reload({ waitUntil: "networkidle" });
    assert.equal(await page.locator(".zeus-chrome").getAttribute("data-majesty"), "off");

    await page.getByRole("button", { name: "ダークモードに切り替え" }).click();
    assert.equal(await page.locator(".zeus-chrome").getAttribute("data-theme"), "dark");
    await page.screenshot({ path: path.join(folder, `dark-baseline-${width}x${height}.png`) });
    await page.getByRole("button", { name: "設定", exact: true }).click();
    await page.getByRole("switch", { name: "荘厳な意匠" }).click();
    await page.getByRole("button", { name: "新しいタブへ戻る" }).click();
    const dark = await measure();
    assert.equal(dark.crestDisplay, "block");
    assert.equal(dark.tab.h, 32);
    assert.deepEqual(dark.ring, ceremonial.ring);
    assert.ok(dark.overflow <= 0);
    await page.screenshot({ path: path.join(folder, `dark-ceremonial-${width}x${height}.png`) });

    await page.getByRole("button", { name: "背景アニメーション" }).click();
    assert.equal(await page.locator(".zeus-chrome").getAttribute("data-motion"), "on");
    const moving = await page.locator(".zeus-parametric-orbit").count();
    assert.equal(moving, 18);
    assert.equal(
      await page
        .locator(".zeus-majestic-crest")
        .evaluate((el) => getComputedStyle(el).animationName),
      "none",
    );
    await page.getByRole("button", { name: "設定", exact: true }).click();
    const size = page.getByRole("slider", { name: /操作UIの大きさ/ });
    await size.focus();
    await size.press("End");
    await page.getByRole("button", { name: "新しいタブへ戻る" }).click();
    assert.ok(Math.abs((await measure()).tab.h - 40) < 0.1);
    assert.deepEqual(errors, []);
    results.push({
      viewport: `${width}x${height}`,
      lightDarkOnOff: true,
      baselineIdenticalLayout: true,
      persisted: true,
      motionCount: moving,
      fixedCrest: true,
      sliderMax: true,
      noOverflow: true,
    });
    await context.close();
  }
  const result = { passed: true, results, captures: folder };
  process.stdout.write(JSON.stringify(result, null, 2) + "\n");
} finally {
  await browser.close();
}
