#!/usr/bin/env node
/*
 * Validate a built extension folder the way Chrome's "Load unpacked"
 * would reject it: manifest JSON, every referenced file present,
 * icon PNG dimensions matching their declared size, JS syntax, and
 * MV3 shape (service worker for Chrome, event page for Firefox).
 * Usage: node extension/validate.mjs <folder> [<folder>...]
 * Exit code 1 with one line per problem when anything is wrong.
 */
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import vm from "node:vm";

const problems = [];
const fail = (folder, msg) => problems.push(`${folder}: ${msg}`);

function pngSize(path) {
  const buf = readFileSync(path);
  const sig = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
  if (buf.length < 24 || sig.some((b, i) => buf[i] !== b)) return null;
  return [buf.readUInt32BE(16), buf.readUInt32BE(20)];
}

function checkRef(folder, rel, what) {
  if (typeof rel !== "string" || !rel) return fail(folder, `${what} missing`);
  if (rel.startsWith("/") || rel.includes("\\") || rel.includes(".."))
    return fail(folder, `${what} bad path ${rel}`);
  if (!existsSync(join(folder, rel))) fail(folder, `${what} file not found: ${rel}`);
}

function checkIcons(folder, icons, what) {
  if (!icons || typeof icons !== "object") return fail(folder, `${what} missing`);
  for (const [size, rel] of Object.entries(icons)) {
    checkRef(folder, rel, `${what}[${size}]`);
    const path = join(folder, rel);
    if (!existsSync(path)) continue;
    const dims = pngSize(path);
    if (!dims) fail(folder, `${what}[${size}] not a PNG: ${rel}`);
    else if (dims[0] !== Number(size) || dims[1] !== Number(size))
      fail(folder, `${what}[${size}] is ${dims[0]}x${dims[1]}: ${rel}`);
  }
}

function validate(folder) {
  const manifestPath = join(folder, "manifest.json");
  if (!existsSync(manifestPath)) return fail(folder, "manifest.json not found");
  let m;
  try {
    m = JSON.parse(readFileSync(manifestPath, "utf8"));
  } catch (e) {
    return fail(folder, `manifest.json invalid JSON: ${e.message}`);
  }
  if (m.manifest_version !== 3) fail(folder, "manifest_version must be 3");
  if (!m.name || !m.version) fail(folder, "name/version missing");
  if (!/^\d+(\.\d+){0,3}$/.test(m.version || "")) fail(folder, `bad version ${m.version}`);

  const isFirefox = Boolean(m.browser_specific_settings?.gecko);
  if (isFirefox) {
    for (const rel of m.background?.scripts || []) checkRef(folder, rel, "background.scripts");
    if (!m.background?.scripts?.length) fail(folder, "firefox background.scripts empty");
  } else {
    checkRef(folder, m.background?.service_worker, "background.service_worker");
    if (m.background?.scripts) fail(folder, "chrome MV3 must not use background.scripts");
  }

  checkIcons(folder, m.icons, "icons");
  if (typeof m.action?.default_icon === "string")
    checkRef(folder, m.action.default_icon, "action.default_icon");
  else checkIcons(folder, m.action?.default_icon, "action.default_icon");
  if (m.action?.default_popup) checkRef(folder, m.action.default_popup, "action.default_popup");

  const jsFiles = new Set();
  for (const cs of m.content_scripts || []) {
    if (!cs.matches?.length) fail(folder, "content_scripts matches empty");
    for (const rel of cs.js || []) { checkRef(folder, rel, "content_scripts.js"); jsFiles.add(rel); }
    for (const rel of cs.css || []) checkRef(folder, rel, "content_scripts.css");
  }
  if (m.background?.service_worker) jsFiles.add(m.background.service_worker);
  for (const rel of m.background?.scripts || []) jsFiles.add(rel);
  // Files pulled in at runtime must exist too (importScripts targets).
  for (const rel of [...jsFiles]) {
    const path = join(folder, rel);
    if (!existsSync(path)) continue;
    const src = readFileSync(path, "utf8");
    try { new vm.Script(src, { filename: rel }); }
    catch (e) { fail(folder, `JS syntax error in ${rel}: ${e.message}`); }
    for (const match of src.matchAll(/importScripts\(\s*"([^"]+)"/g))
      checkRef(folder, match[1], `importScripts in ${rel}`);
  }

  const perms = new Set(m.permissions || []);
  for (const needed of ["nativeMessaging", "downloads", "contextMenus", "storage"])
    if (!perms.has(needed)) fail(folder, `permission missing: ${needed}`);
  if (!m.host_permissions?.length) fail(folder, "host_permissions empty");
}

const folders = process.argv.slice(2);
if (!folders.length) {
  console.error("usage: node extension/validate.mjs <folder> [...]");
  process.exit(2);
}
for (const folder of folders) validate(folder);
if (problems.length) {
  for (const p of problems) console.error(`INVALID ${p}`);
  process.exit(1);
}
console.log(`extension OK: ${folders.join(", ")}`);
