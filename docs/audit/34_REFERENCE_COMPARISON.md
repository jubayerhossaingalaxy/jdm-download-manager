# 34 — Reference comparison: JDM v0.6.9 vs the owner's IDM 6.43 screenshots (178 images)

Source: `image.zip` (180 images: 178 IDM 6.43 desktop screenshots, idman643build20.exe,
plus 8 study gifs). Verdicts: MATCH (structure/layout same) · DIFF (visible difference
with reason) · MISSING (IDM has it, JDM does not — needs a feature decision).

## Verdict per screen (checked against the contact sheet + full-size views)

| # | IDM screen | JDM v0.6.9 | Verdict |
|---|---|---|---|
| 1 | Main window dark: 6 menus (Tasks/File/Downloads/View/Help/Registration), 11 toolbar buttons with big outline icons + labels, Categories tree (All Downloads/Compressed/Documents/Music/Programs/Video, Unfinished/Finished/Grabber projects/Queues), table File Name/Q/Size/Status | same structure, same menus, same 11 buttons, same tree items, same columns | **MATCH** (v0.6.6 measurements) |
| 2 | Toolbar icon style: large colourful outline glyphs (~36px, one accent colour per icon) | own thin grey outline icons, greyed when disabled | **DIFF (visual)** — icon artwork needs a re-draw pass (own assets, style match) |
| 3 | Configuration: 9 tabs in 2 rows, order General, File types, Save to, Downloads, Connection, Proxy/Socks, **Sites Logins**, **Dial Up / VPN**, Sounds | 9 tabs, first 6 identical, then Sounds, Appearance, Advanced | **PARTIALLY FIXED (v0.6.10)** — Sites Logins is now a real page (per-host credentials -> engine auth); Dial Up / VPN remains absent (no honest modem feature) and Appearance/Advanced stay (working controls). JDM shows 10 tabs vs IDM's 9 — final tab-set decision = D5. |
| 4 | "Using special keys" sub-dialog (keys that prevent/force capture) | not implemented (no key-based capture feature) | **MISSING (feature decision)** |
| 5 | Scheduler, Download status, File Info, Registration, About, Quick Update | same structures per the recordings used in v0.6.7 | **MATCH (structure)** |
| 6 | Tray menu, table right-click menu, drop target | implemented in v0.6.7/v0.6.8 | **MATCH (structure)** |
| 7 | Help pages in browser | 4 own-word pages | **DIFF (content volume)** |
| 8 | Extension overlay/video panel in browser | popup exists; overlay is a plain button (BUG-UI-12) | **DIFF (feature decision, R12)** |

## What this means

Structurally the app matches the reference (menus, buttons, tree, table, dialog
inventory from the v0.6.6/v0.6.7 frame measurements). The visible gaps are:
(1) toolbar icon artwork style, (2) the two missing Configuration tabs and the
"Using special keys" dialog, (3) help content volume, (4) extension video panel.
Each needs either a feature decision (D5: Sites Logins page) or an asset re-draw
pass (toolbar icons). None were silently marked as "same-to-same".

## Proposed next round (needs owner approval)

- R14: Toolbar icon re-draw (large outline style, one accent colour per icon).
- R15: Sites Logins Configuration page (real: per-host user/password, applied by
  the engine) + tab order matched to the reference.
- R16: "Using special keys"-style capture-key options (needs engine capture work).
- D5 owner decision: keep Appearance/Advanced tabs (they work) or swap for the
  reference set.
