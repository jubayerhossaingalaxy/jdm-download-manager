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
  headless: !process.env.DISPLAY, // headless shell has no extensions; xvfb headed in CI
  ...(fs.existsSync(sysChromium) ? { executablePath: sysChromium } : {}),
  args: [`--disable-extensions-except=${ext}`, `--load-extension=${ext}`],
});
const page = await ctx.newPage();
// Content scripts only match http/https, so serve the fixture over a
// routed http origin (about:blank would never get the video panel).
await page.route("http://fixture.local/**", (route) =>
  route.fulfill({ contentType: "text/html", body: `<title>fixture</title><video controls width="640" height="360" src="http://fixture.local/movie.mp4"></video>` }));
await page.goto("http://fixture.local/watch");
await page.waitForTimeout(2000);
const panel = await page.locator(".jdm-video-panel").count();
console.log("video panel count:", panel);
if (panel < 1) { console.error("FAIL: video panel not injected"); process.exitCode = 1; }
await page.screenshot({ path: path.join(root, "dist/playwright-extension.png") });
console.log("playwright extension screenshot: dist/playwright-extension.png");
await ctx.close();
