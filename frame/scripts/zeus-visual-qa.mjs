import { mkdir } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import { chromium } from "playwright";

// Real Chromium screenshots and interaction tests of the *isolated*
// Zeus Svelte UI preview. Never point at a native browser or private profile.
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const dir = path.join(root, "docs", "zeus", "reviews", "v1.3");
const url = process.env.ZEUS_PREVIEW_URL ?? "http://127.0.0.1:1428/zeus-preview.html";
await mkdir(dir, { recursive: true });

const browser = await chromium.launch({ headless: true });
try {
  const context = await browser.newContext({
    viewport: { width: 1920, height: 1080 },
    deviceScaleFactor: 1,
    reducedMotion: "no-preference",
  });
  const page = await context.newPage();
  const pageErrors = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  await page.goto(url, { waitUntil: "networkidle", timeout: 30_000 });
  await page.evaluate(() => document.fonts.ready);
  await page.locator(".zeus-brand-bolt").waitFor();
  assert.equal(await page.locator(".zeus-chrome").getAttribute("data-motion"), "off");
  assert.equal(await page.locator(".zeus-chrome").getAttribute("data-theme"), "light");

  const frameSizes = await page.evaluate(() => {
    const dimensions = (selector) => {
      const box = document.querySelector(selector)?.getBoundingClientRect();
      return box ? { width: box.width, height: box.height } : null;
    };
    return {
      tab: dimensions(".zeus-tab"),
      navbar: dimensions(".zeus-navbar"),
      rail: dimensions(".zeus-side-rail"),
      shortcut: dimensions(".zeus-shortcut-plate"),
    };
  });
  assert.equal(frameSizes.tab.height, 32);
  assert.equal(frameSizes.navbar.height, 46);
  assert.equal(frameSizes.rail.width, 64);
  assert.equal(frameSizes.shortcut.width, 72);
  await page.screenshot({ path: path.join(dir, "zeus-light-1920x1080.png") });

  await page.getByRole("button", { name: "背景アニメーション" }).click();
  assert.equal(await page.locator(".zeus-chrome").getAttribute("data-motion"), "on");
  const readMotion = () =>
    page.evaluate(() => {
      const ring = document.querySelector(".zeus-brandmark svg circle").getBoundingClientRect();
      const bolt = document.querySelector(".zeus-brand-bolt").getBoundingClientRect();
      const orbiters = [...document.querySelectorAll(".zeus-parametric-orbit")];
      return {
        ring: { x: ring.x, y: ring.y },
        bolt: { x: bolt.x, y: bolt.y },
        orbiters: orbiters.map((el) => getComputedStyle(el).transform),
        animations: orbiters.filter(
          (el) => getComputedStyle(el).animationName === "zeus-parametric-orbit",
        ).length,
        ringAnimation: getComputedStyle(document.querySelector(".zeus-brandmark svg circle"))
          .animationName,
      };
    });
  const first = await readMotion();
  await page.waitForTimeout(1450);
  const second = await readMotion();
  assert.equal(first.animations, 18);
  assert.equal(first.ringAnimation, "none");
  assert.equal(first.ring.x, second.ring.x);
  assert.equal(first.ring.y, second.ring.y);
  assert.ok(Math.hypot(first.bolt.x - second.bolt.x, first.bolt.y - second.bolt.y) > 1);
  assert.ok(first.orbiters.some((transform, i) => transform !== second.orbiters[i]));
  await page.screenshot({ path: path.join(dir, "zeus-light-motion-on-1920x1080.png") });

  await page.getByRole("button", { name: "ダークモードに切り替え" }).click();
  assert.equal(await page.locator(".zeus-chrome").getAttribute("data-theme"), "dark");
  await page.screenshot({ path: path.join(dir, "zeus-dark-motion-on-1920x1080.png") });
  await page.reload({ waitUntil: "networkidle" });
  assert.equal(await page.locator(".zeus-chrome").getAttribute("data-theme"), "dark");
  assert.equal(await page.locator(".zeus-chrome").getAttribute("data-motion"), "on");
  await page.getByRole("button", { name: "背景アニメーション" }).click();
  assert.equal(await page.locator(".zeus-chrome").getAttribute("data-motion"), "off");
  const off = await page.evaluate(() =>
    [
      ...document.querySelectorAll(
        ".zeus-parametric-orbit, .zeus-parametric-turn, .zeus-brand-bolt",
      ),
    ].every((el) => getComputedStyle(el).animationName === "none"),
  );
  assert.ok(off, "animations must stop when OFF");
  await page.screenshot({ path: path.join(dir, "zeus-dark-1920x1080.png") });

  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.getByRole("button", { name: "背景アニメーション" }).click();
  assert.equal(await page.locator(".zeus-chrome").getAttribute("data-motion"), "off");
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.waitForFunction(
    () => document.querySelector(".zeus-chrome")?.getAttribute("data-motion") === "on",
    null,
    { timeout: 5_000 },
  );
  assert.equal(await page.locator(".zeus-chrome").getAttribute("data-motion"), "on");
  await context.close();

  const compact = await browser.newPage({ viewport: { width: 1366, height: 768 } });
  await compact.goto(url, { waitUntil: "networkidle" });
  await compact.screenshot({ path: path.join(dir, "zeus-light-1366x768.png") });
  const overflow = await compact.evaluate(() => ({
    content: document.documentElement.scrollWidth - document.documentElement.clientWidth,
    rail: document.querySelector(".zeus-side-rail").getBoundingClientRect().width,
  }));
  assert.ok(overflow.content <= 0, "no horizontal document overflow");
  await compact.getByRole("button", { name: "ダークモードに切り替え" }).click();
  await compact.screenshot({ path: path.join(dir, "zeus-dark-1366x768.png") });
  await compact.setViewportSize({ width: 1672, height: 941 });
  await compact.screenshot({ path: path.join(dir, "zeus-dark-1672x941.png") });
  await compact.getByRole("button", { name: "ライトモードに切り替え" }).click();
  await compact.screenshot({ path: path.join(dir, "zeus-light-1672x941.png") });
  await compact.close();
  assert.deepEqual(pageErrors, []);
  const result = {
    passed: true,
    viewport: "1920x1080, 1672x941, 1366x768",
    frameSizes,
    animationGroups: first.animations,
    orbitChanged: true,
    boltOnly: true,
    reducedMotion: true,
    reloadPersistence: true,
    compactOverflow: overflow.content,
    outputDir: dir,
  };
  process.stdout.write(JSON.stringify(result, null, 2) + "\n");
} finally {
  await browser.close();
}
