# JDM main UI — design plan + todo (v0.6.2, owner approved demo variants 2026-12-29)

Base: owner references dark `image-301c81d1.png`, light
`image-bc0313d6.png`, rejected v0.6.1 `image-3201844a.png`.
Measurements: `docs/jdm-ui-measurements-v0.6.2.md` (Pillow pixel
sampling; ImageMagick/odiff/pixelmatch not installed here, Spy++ /
ShareX Windows-only — no diff % claimed without a Windows screenshot).

## Design spec (measured)

| Tool | কাজ | Free |
|---|---|---|
| Menu strip | Tasks/File/Downloads/View/Help/Registration; dark #202020, light #FFFFFF | ✅ |
| Toolbar strip | dark #393939, light #F0F0F0; 11 buttons icon+label | ✅ |
| Toolbar icons | own-drawn filled colourful ~38px (plus, disc+arrow, disc+square, hand, trash, magenta trash+check, gear, alarm clock, stacked docs+badge ×2, thumbs-up) | ✅ |
| Disabled state | Resume/Stop/Stop All/Delete greyed when nothing to act on | ✅ |
| Queue dropdown | small triangle right of Start/Stop Queue | ✅ |
| Labels | full text, no ellipsis ("Delete Completed" 118px button) | ✅ |
| Categories header | "Categories" text + X close (View > Categories reopens) | ✅ |
| Categories pane | 196px (owner: no "Main download queue" truncation) | ✅ |
| Tree default | All Downloads expanded (Compressed/Documents/Music/Programs/Video); Unfinished/Finished/Grabber projects/Queues collapsed | ✅ |
| Table body | dark #393939, light #FFFFFF | ✅ |
| Table header | dark #202020, light #FFFFFF, separators | ✅ |
| Grid | dark #555555, light #F0F0F0, row pitch 17px | ✅ |
| Columns | File Name/Q/Size/Status/Time left/Transfer rate/Last Try/Description; Status 132px | ✅ |

## Todo

- [x] Measure references (Pillow): colours, grid, row pitch, columns
- [x] Write measurements doc
- [x] Draft code changes in working tree (icons, widths, pane, tree
      state, disabled grey, dropdown triangles, palette) — **not
      built/packaged/pushed, awaiting owner approval of this plan**
- [x] Owner approved demo variants; 5 theme variants (Dark Classic/Light Classic/Dark Blue/Light Green/Dark Purple), View > Theme picker persisted ui.theme; status count/total/speed/Ready removed
- [x] cargo test 180 pass + clippy Linux clean; Windows zigbuild x64/ARM64 warning-free (mingw clippy unavailable)
- [x] Windows x64 + ARM64 + msghost build, portable zip v0.6.2; own SVG icons resources/icons (23) rendered via scripts/render-icons.py, contact sheet resources/icons/contact-sheet.png
- [x] Commit + push private repo
- [ ] Owner Windows screenshot (dark + light) → side-by-side compare,
      iterate on differences
- [ ] Later: pixel-diff % in Windows CI (odiff/pixelmatch there)
