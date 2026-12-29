import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

test("toolbar icon opens no popup in Chrome/Edge and Firefox", () => {
  for (const target of ["chrome-edge", "firefox"]) {
    const manifest = JSON.parse(
      readFileSync(join(root, target, "manifest.json"), "utf8"),
    );
    assert.equal(manifest.action.default_popup, undefined, target);
  }
});

test("click toggles capture with a cross badge, persisted", () => {
  const sw = readFileSync(join(root, "chrome-edge", "service-worker.js"), "utf8");
  assert.match(sw, /chrome\.action\.onClicked\.addListener/);
  assert.match(sw, /captureEnabled: next/);
  assert.match(sw, /chrome\.storage\.local\.set/);
  assert.match(sw, /\\u2715/);
  assert.match(sw, /applyCaptureBadge\(next\)/);
});
