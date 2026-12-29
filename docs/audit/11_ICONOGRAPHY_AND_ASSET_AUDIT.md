# 11 — Iconography and Asset Audit

| Asset set | Purpose | Used by | Verdict |
|---|---|---|---|
| `resources/icons/toolbar/*.svg` → `rendered/toolbar-*-36.bgra` (11) | toolbar buttons | `win.rs` `include_bytes!` | VERIFIED — own drawings, thin outline family, consistent 36px grid |
| `resources/icons/tree-*.svg` → `rendered/tree-*-16.bgra` (10) | category tree | `win.rs` | VERIFIED; `tree-all-downloads-16`, `tree-queue-16` unused (BUG-UI-13) |
| `resources/jdm-256.png` → `app_icon()` | window/tray/dialog icons | `win.rs:805` | VERIFIED; exe itself has no icon resource (BUG-FN-27) |
| `resources/jdm.ico` | installer / shortcut | `installer/jdm.iss` | VERIFIED |
| `resources/Toolbar/*.bmp|svg`, `toolbar.bmp` | legacy toolbar set | installer only | UNUSED by UI — remove from the installer or wire (BUG-UI-13) |
| `resources/icons/owner/{light,dark}/*.svg` | dark variants | none | never rendered/embedded |
| `resources/icons/contact-sheet.png`, `icons/owner/README.md` (references missing `preview.html`, `docs/preview.png`) | dev artefacts | none | stale (BUG-UI-13) |
| Shell file-type icons | list rows | `SHGetFileInfoW` per extension, cached | VERIFIED (code) |
| Extension `icons/icon256.png` | extension icon | manifest | VERIFIED; manifest version 0.5.1 |

Rules for Stage B: one icon source of truth (`scripts/draw-icons.py`), delete unused renders, embed `jdm.ico` into the exe, keep the shell icons (they are Windows', not IDM's).
