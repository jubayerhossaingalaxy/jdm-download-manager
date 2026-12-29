#!/usr/bin/env node
/*
 * Assemble loadable extension folders from the shared sources:
 *   extension/dist/chrome-edge/  (Chrome + Edge, MV3 service worker)
 *   extension/dist/firefox/      (Firefox, MV3 event page)
 * Usage: node extension/package.mjs
 * The dist folders are build output — load them unpacked for testing,
 * or zip them for store submission. No dependencies.
 */
import { cpSync, mkdirSync, rmSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = dirname(fileURLToPath(import.meta.url));
const dist = join(root, "dist");

function build(target, manifestSource) {
  const out = join(dist, target);
  rmSync(out, { recursive: true, force: true });
  mkdirSync(join(out, "shared"), { recursive: true });
  mkdirSync(join(out, "icons"), { recursive: true });

  cpSync(join(root, manifestSource), join(out, "manifest.json"));
  for (const file of ["service-worker.js", "content.js"]) {
    cpSync(join(root, "chrome-edge", file), join(out, file));
  }
  cpSync(join(root, "shared", "protocol.js"), join(out, "shared", "protocol.js"));
  cpSync(join(root, "shared", "video-formats.js"), join(out, "shared", "video-formats.js"));
  for (const size of [16, 32, 48, 128, 256]) {
    cpSync(join(root, "icons", `icon${size}.png`), join(out, "icons", `icon${size}.png`));
  }
  console.log(`built ${out}`);
}

if (!existsSync(join(root, "icons", "icon256.png"))) {
  console.error("missing extension/icons/icon256.png");
  process.exit(1);
}
build("chrome-edge", join("chrome-edge", "manifest.json"));
build("firefox", join("firefox", "manifest.json"));
