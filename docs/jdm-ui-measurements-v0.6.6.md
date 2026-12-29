# JDM UI measurements — v0.6.6 (owner IDM references, 100% same-to-same)

Tool actually used: **Pillow 11.3 + numpy** (pixel sampling, row/column
scans, text-extent scans) on the owner's two screenshots
(`image.png` light, `Screenshot_4.png` dark, 1365×767, maximized window
with a 23px title bar; client y = screenshot y − 23). No Windows
screenshot of JDM exists yet — the owner's run is the first pixel
proof (CI plan: `docs/jdm-ui-ci-test-plan.md`). Icons are own SVG
drawings (`scripts/draw-icons.py`) in the observed silhouette/colour
family; no IDM asset is copied.

## Measured (identical in both themes unless noted)

| Part | Measurement | Applied in v0.6.6 |
|---|---|---|
| Menu strip | client y 0–18 labels (Segoe UI 9: cap 9px, x-height 6px), row 18 `#F2F2F2` shadow in light, rows 19–21 edge `#F0F0F0` / `#A0A0A0` / `#FFFFFF` in **both** themes | `MENU_H=22`, buttons 19px (dark) / 18px (light), `Palette::menu_edge()` |
| Menu text x | dark: 13 / 63 / 104 / 186 / 230 / 280 (≈23px gaps); light: 7 / 49 / 81 / 153 / 193 / 232 (≈15px gaps); first letter underlined at y=15 | `MENU_PAD=[12,7]`, runtime text width, 1px underline |
| Font | Segoe UI 9 (system menu font) — Tahoma 8 would be 8px cap height | `ui_font()` = `SPI_GETNONCLIENTMETRICS.lfMenuFont` |
| Toolbar strip | y 22–91 (70px), `#F0F0F0` light / `#393939` dark | `TOOLBAR_H=70`, `pal.surface` |
| Toolbar buttons | 8×66px, Start/Stop Queue 82px (66 + 16px dropdown), Tell a Friend 66px; icon box 36px at y+7; labels rows 45–62, 60px text area, ellipsis ("Delete Co…", "Start Qu…", "Stop Qu…") | `TOOLBAR`, `ICON_SIZE=36`, `SPLIT_ICON_W` |
| Dropdown arrow | 7×4px triangle, `#282828` both themes, centre x = button+74, y = strip+30 | `draw_toolbar_button` |
| Disabled state | icons flat light grey (`#CACACA` circle, `#ABABAB` hand, `#C8C8C8` trash), labels `#A0A0A0` — same in dark | `bgra_dib(.., grey)`, `pal.muted` |
| Body margins | toolbar + every margin around pane/table = `#F0F0F0` / `#393939` | `WM_ERASEBKGND` fills `pal.surface` |
| Categories pane | 1px `#DCDCDC` frame x 6–148, y 92 … h−6; 17px header band ("Categories" at x≈11, bold × at 134–141 × 99–105); tree x 8–145 (138px) from y 110 | `PANE_*`, `TREE_*`, `FrameRect` |
| Tree | bg `#FFFFFF` / `#202020` (header colour), 17px rows, native 20px indent, 16px icons | `TVM_SETITEMHEIGHT 17`, `pal.header_bg` |
| Table | 1px `#828790` themed border x 153 … W−7, y 92 … h−5 (4px below) | `TABLE_*` |
| Header | 25px: row 0 body colour (`#393939` dark), rows 1–24 `#202020` / white; text at +5px, black / white; separators `#636363` dark, invisible light; no line above/below | `paint_header`, `pal.header_sep` |
| Columns | 152 / 20 / 75 / 65 / 75 / 95 / 65 / 200 (separators x=305/325/400/465/540/635/700/900); "Last Try…" ellipsises | `COLUMNS` |
| Grid | 17px pitch, first line 17px below the header; horizontal `#F0F0F0` / `#555555`, vertical lines at column edges through the empty area | `draw_table_grid` |
| Title bar | DWM dark (`#000000`) in dark theme; "<product> <version>" | `DWMWA_USE_IMMERSIVE_DARK_MODE`, "Jubayer Download Manager <version>" |

## Icon colours (own drawings, sampled family)

| Button | Sampled colours | Note |
|---|---|---|
| Add URL | fill `#8FC19D`→`#74A4A9` gradient, green outline | plus, 30×30 |
| Resume / Stop | `#CACACA` disabled | circle 34px + arrow / square |
| Stop All | `#ABABAB` disabled | hand 28×36 |
| Delete | `#C8C8C8` disabled | can 28×33 |
| Delete Completed | `#CC5889` can, `#9F659E` handle | check inside |
| Options | `#6976BB` / `#8678CF` | 8-tooth gear 32×34 |
| Scheduler | `#9F7ADF` body, `#B08799` bells | alarm clock 36×34 |
| Start Queue | `#83A3DC` back page, `#83B4A3` front + arrow | 31×33 |
| Stop Queue | `#92B3DE` back, `#9C86AE` front + square | 31×33 |
| Tell a Friend | `#8992CF` outline, `#D0D2DE` cuff | thumbs up 34×34 |

Enabled colours for Resume / Stop / Stop All / Delete (not visible in
the references, which show them disabled) are our design: blue circle
+ arrow, pink circle + square, orange hand, slate trash.

## Owner decisions reverted by this pass (the reference wins, 2026-12-29 "100% like IDM")

- v0.6.2 "Delete Completed" shown in full → now ellipsised ("Delete
  Co…") in a 66px button like the reference.
- v0.6.2 Categories pane 196px → 143px like the reference ("Main
  download queue" will truncate when Queues is expanded, as in IDM).
- v0.6.2 Status column 132px for "Complete (100.0%)" → 65px; the cell
  shows the state word when idle and the percent while transferring.

## Verification status

- Verified (Linux, cross toolchain): `cargo test` 180 pass,
  `cargo clippy -D warnings` clean on `x86_64-pc-windows-gnu` (now
  including `win.rs`) and Linux, `cargo fmt --check` clean, release
  cross-build of JDM.exe via cargo-zigbuild; layout simulation
  (`scripts/preview_layout.py`, stand-in font) matches every toolbar
  icon x-extent of both references within 3px.
- Not verified: real Windows rendering (font metrics, themed ListView
  border `#828790`, tree +/- boxes vs dark chevrons, ClearType) — needs
  the owner's Windows screenshot side by side with these references.

## v0.6.7 — dialogs, menus, Scheduler (reference: the owner's two screen recordings, 1364×768 frames)

Measured with the same Pillow/numpy method on ffmpeg-extracted frames
(`work/frames`), client pixels at 96 DPI unless noted. Reference keeps
these dialogs light (F0F0F0 face, white pages) even while the main
window is dark; JDM follows that (light surface, system UI font).
Every text is JDM's own wording; no IDM string, icon or help text is
copied.

| Surface | Reference measurement | JDM implementation |
| --- | --- | --- |
| Configuration | window 430×531; tab strip 2 rows at client (1,0,414,46) — selected row always the bottom row; white page 381×422 at (15,46); OK 70×22 at (264,477), Help 72×22 at (341,477) | 9 tabs General / File types / Save to / Downloads / Connection / Proxy / Socks / Sounds / Appearance / Advanced (`TCS_MULTILINE`), page icon 32px at (34,4), right-aligned bold title, #A0A0A0 rule at y=32, OK default + Help (opens help/jdm.html) |
| Download status | tabs (7,3,513,27); info box (12,34,503,138); bar (11,180,505,13) track #E6E6E6 fill #06B025; buttons "<< Hide details" (23,205,137) / Pause (298,205,81) / Cancel (406,205,86); caption y=231; segment bar (11,249,505,12); list (11,273,505,128) columns 40/110/345; client 527×406 / 527×233 | same geometry; title "{pct}% {file}"; Speed Limiter and Options on completion pages on tabs 2–3 |
| Registration | window 373×247; info text centred; framed box (28,56)–(344,184); right-aligned labels, edits 219×22 at x=130; OK (14,194,99) default / How to License (122,194,127) / Cancel (258,194,97); link bottom-right | same geometry, own words; link opens the licensing design doc |
| About | window ≈390×440; icon 48px; bold title + version; "Check for Update" (132,74,147); licensed box (13,122,348,74); How to License / Registration (y=204); notice box with scrollbar; Home Site / Support Team links; copyright; Close centred | same geometry; links open the project's GitHub pages; notice text own |
| Scheduler | window ≈560×420; left: icon + "Queues" + list (14,44,248,284) + New queue / Delete; vertical rule at x=272; right: selected entry's settings; bottom Start now / Stop / Help / Apply | same geometry; list = Main download queue (start/stop/days/parallel/shutdown) + Download limits (timed speed window) |
| Menus | Tasks: Add new download / Add batch download / Add batch download from clipboard / Run site grabber / Show drop target / Export ▸ / Import ▸ / Exit; File: Stop Download / Remove / Download Now / Redownload; Downloads: Pause All / Stop All / Delete All Completed / Find (Ctrl-F) / Find Next (F3) / Scheduler / Start queue ▸ / Stop queue ▸ / Speed Limiter ▸ / Options; View: Hide categories / Arrange files ▸ (8 sort orders) / Toolbar ▸ / Dark Mode support ☑ / Font ▸ / Language ▸; Help: Help contents / Tutorials / Scheduler and queues / Grabber Help / Tip of the Day… / Home Page / Check for updates… / About / Tell a friend; Registration ▸ | implemented with the same items (JDM-only extras after a separator); drop target accepts dragged .url/text files; Arrange files sorts the list; Speed Limiter Turn on/off radios; check marks refreshed on WM_INITMENUPOPUP; toolbar/font submenus greyed (fixed toolbar/font) |
| Table | rows show the file type's system icon | 16px shell icons per extension in a 16×17 image list (rows stay 17px) |

New settings: `show_complete_dialog`, `duplicate_action` (ask /
numbered / overwrite / resume), both wired (complete dialog gating,
duplicate handling). Modeless dialogs now get Tab/Enter/Esc navigation
through `IsDialogMessageW`.

Verification (Linux): fmt clean, clippy `-D warnings` clean for
x86_64-pc-windows-gnu and Linux, workspace tests pass, release
cross-build JDM.exe 4,227,072 bytes. Not verified: any real Windows
rendering of these dialogs (positions come from the frames, not from a
JDM screenshot).
