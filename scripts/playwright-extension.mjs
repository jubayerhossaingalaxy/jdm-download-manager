// Playwright harness: load the unpacked JDM extension in Chromium and
// screenshot a local fixture page (video panel). Requires:
//   npm i -D playwright && npx playwright install chromium
// Honest failure if Playwright/browser is unavailable.
import { chromium } from "playwright";
import path from "node:path";
import { fileURLToPath } from "node:url";
const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const ext = path.join(root, "extension/dist/chrome-edge");
import fs from "node:fs";
const sysChromium = "/opt/hatch/bin/hatch-chromium-sandbox";
const ctx = await chromium.launchPersistentContext("", {
  headless: true,
  ...(fs.existsSync(sysChromium) ? { executablePath: sysChromium } : {}),
  args: [`--disable-extensions-except=${ext}`, `--load-extension=${ext}`],
});
const page = await ctx.newPage();
await page.setContent(`<title>fixture</title><video controls width="640" height="360"></video>`);
await page.waitForTimeout(1500);
await page.screenshot({ path: path.join(root, "dist/playwright-extension.png") });
console.log("playwright extension screenshot: dist/playwright-extension.png");
await ctx.close();
