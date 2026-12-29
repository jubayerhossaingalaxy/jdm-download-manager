# UI-UX.md — JDM UI কেমন হবে (owner-approved flat style)

Owner decisions (2026-12-29/30): only **Dark Classic** (default) and
**Light Classic** themes; flat context-menu style everywhere; approved
demo `media-generation-main-window-demo-exactly-based-0-*.webp`
("I like it very much") is the main-window base; owner SVG toolbar
icons; no bottom status bar. Owner screenshot/demo wins over this file.
Clean-room: layout/feel only, own code/icons/words, never IDM assets.

![Owner UI reference — dark main window + flat tray menu, light main window](images/ui-reference.png)

Reference image: `docs/images/ui-reference.png` (owner-supplied
2026-12-30) — dark main window with the flat tray menu open, light
main window below. This is the look to match; JDM name/icon/words
stay our own.

## 1. Flat style rule (সব জায়গায়)

- Flat surfaces only: no glass, no gradient, no raised/3D borders,
  no drop-shadow decoration beyond the native menu shadow.
- Every popup menu is owner-drawn flat (`MF_OWNERDRAW` in
  `crates/jdm-ui/src/win.rs::style_menu_flat`): tray menu, main-menu
  strip popups (Tasks/File/Downloads/View/Help/Registration), table
  right-click menu, queue/limiter/arrange/language/theme submenus.
- Dialogs: flat DWM frame (border/caption/text from the popup
  palette, immersive dark mode per theme), flat 1px control borders,
  no sunken client-edge look.
- Hover = one flat row colour change only. Check mark = flat tick in
  the left gutter. Submenu arrow = flat filled triangle. Separator =
  1px dim line, inset 8px both sides.

## 2. Colours (measured, `crates/jdm-ui/src/settings.rs`)

| Tool | কাজ | Free |
|---|---|---|
| Dark popup bg | `#202020` (owner tray-menu screenshot measured) | ✅ |
| Dark popup hover | `#2B2B2B` (measured) | ✅ |
| Dark popup border / separator | `#3A3A3A` / `#3D3D3D` | ✅ |
| Dark menu strip / header / tree bg | `#202020` | ✅ |
| Dark toolbar + body | `#393939`, grid `#555555`, header sep `#636363` | ✅ |
| Dark text / muted | `#FFFFFF` / `#A0A0A0` | ✅ |
| Light popup bg / hover | `#FFFFFF` / `#E5E5E5` | ✅ |
| Light popup border / separator | `#D0D0D0` / `#E0E0E0` | ✅ |
| Light toolbar / body | `#F0F0F0` / `#FFFFFF`, grid `#F0F0F0` | ✅ |
| Light text / muted | `#000000` / `#A0A0A0` | ✅ |
| Accent | dark `#2FA85C`, light `#2E7FC2` (progress/links only) | ✅ |

Only these two themes exist. Accent variants (blue/green/purple/
orange/teal) were deleted by owner order; old saved values migrate
by brightness to Dark/Light Classic. View > Dark Mode and
View > Theme (2 radio items) switch; choice persists.

## 3. Main window (approved demo layout)

- Title: "Jubayer Download Manager", own icon, flat frame.
- Menu strip 22px: Tasks / File / Downloads / View / Help /
  Registration, system menu font (Segoe UI 9), access-key underline,
  one click opens the flat popup under the label.
- Toolbar 70px: 11 owner SVG icons (38px, dark/light sets) with
  label under each — Add URL, Resume, Stop, Stop All, Delete,
  Delete Completed, Options, Scheduler, Start Queue ▾, Stop Queue ▾,
  Tell a Friend. Disabled = grey icon + grey label. Queue buttons
  have a small dropdown triangle.
- Left: Categories pane 143px, 1px flat border `#DCDCDC`, header
  "Categories" + × close, tree rows 17px with own small icons:
  All Downloads (General/Compressed/Documents/Music/Programs/Video),
  Unfinished, Finished, Grabber projects, Queues (Main download
  queue, Synchronization). Collapsed groups stay collapsed.
- Right: download table, flat header, columns File Name 152 / Q 20 /
  Size 75 / Status 65 / Time left 75 / Transfer rate 95 /
  Last Try 65 / Description 200, 17px grid rows, dim grid lines,
  full-row selection, right-click flat menu.
- **No bottom status bar** (owner deleted it): table/tree run to the
  window bottom edge.
- Responsive: min window 780×420, columns fold at small widths,
  nothing clipped/overlapping/duplicated at any monitor/DPI.

## 4. Tray menu (owner screenshot order, own words)

```
Help
About JDM
Registration
─────────────
Contact us
Order online
─────────────
Speed Limiter  >
Show drop target
Restore
─────────────
Exit
```

- Rows 28px, text starts after a 28px check gutter, min width 180px.
- Speed Limiter submenu: Turn on / Turn off, radio check shows the
  live state. Contact us opens the project issues page; Order online
  opens Registration (own licensing, never IDM serials); Restore
  shows the main window; Exit really quits (close-to-tray is only
  the window × / minimize behaviour).
- Same flat drawing in Light: white bg, `#E5E5E5` hover, black text.

## 5. Menus everywhere

- Same flat owner-drawn style for every popup in the app; native
  white menus in dark mode are a bug.
- Checked/radio items show the flat tick; disabled items are muted
  (`#A0A0A0`) and never hover-highlight.
- Labels never truncate in menus (width = measured text + gutter +
  arrow room); table header may ellipsise like the reference.
- Theme switch recolours open-next menus immediately (background
  brush refresh in `apply_theme`).

## 6. Dialogs

- Configuration: two-row tabs (Proxy/Socks, Sites Logins,
  Dial Up/VPN, Sounds / General, File types, Save to, Downloads,
  Connection), General page = Browser/System Integration with
  capture-browser checklist, Add browser…, Keys…/Edit…/Edit…,
  OK + Help only.
- Download progress: real percent/size/speed/ETA, segment grid from
  live engine state, 100% + real size on Complete, no placeholder
  text, no fake progress.
- Add URL / File Info / Duplicate / Complete / Scheduler / Grabber /
  Registration / About / Tip of the Day (Help > Tips only, never at
  startup): flat frame, correct control per option (checkbox =
  on/off, dropdown = choice, slider = range; not all toggles),
  every control wired to real behaviour or visibly disabled.
- Buttons: flat, 1px border, hover fill only; default button marked.
- Dialogs centre on the main window, foreground, first control
  focused, Esc/Enter work, no dialog may disable the main window
  before it is shown (v0.6.12 hang lesson).

## 7. Icons

- Owner-supplied SVG set is the toolbar source (dark + light);
  rendered at 38px, greyed at runtime when disabled. Tree/category
  icons are own small outline SVGs. App/tray icon is JDM's own.
- No IDM icon/bitmap is ever copied; BMP toolbar strips in the
  package are generated from the owner SVGs.

## 8. Extension UX

- Toolbar icon click opens **no popup**: click toggles capture with
  a cross badge, click again removes it; state persists
  (Chrome/Edge/Firefox). First run detects installed browsers and
  offers Install per browser; silent force-install is not promised
  (Chrome policy only).

## 9. Proof rules

- Demo approval = approval of that look only; the build still has to
  match it on the owner's Windows PC. Linux tests/cross-compile never
  prove Windows rendering.
- Every visual change: state what changed, ship installer + portable
  with version, compare package against the install tree
  (185/190, missing named, extra 0), wait for owner screenshot.
- Owner "hoinai" ends the argument: revert and follow his reference.
