# DESIGN.md — JDM design tokens and UI rules

JDM should feel like IDM — dense, fast, familiar — with our own icon,
colours, and words. The owner's screenshot or reference, when given,
is the base and wins over anything written here.

## Layout

- Main window: menu + toolbar (Add URL, Resume, Stop, Stop All, Delete,
  Scheduler, Grabber, Options), category/queue tree on the left, dense
  download table on the right (File Name, Q, Size, Status, Time Left,
  Transfer Rate, Last Try, Description), status bar below.
- Add-download dialog: probe result, filename, category, folder, queue,
  connections, duplicate warning, disk-space warning.
- Progress dialog: segment grid, percent, speed, ETA, connection count,
  Pause/Resume/Cancel, hide-to-tray, completion and error states.
- Scheduler, Grabber, Options (General, Downloads, Connection, Browser,
  Categories, Scheduler, Proxy, Notifications, Appearance, Advanced),
  Registration (First name, Last name, Email, Serial key), About.
- Video download button overlay in the browser; quality picker; tray
  icon with live tooltip; toast on completion.

## Tokens (starting values, tune with screenshots)

| Token | Value | কাজ |
|---|---|---|
| Accent | deep green | Primary actions, progress |
| Surface | white / dark grey | Window background, dark mode pair |
| Text | near-black / near-white | Body text, AA contrast minimum |
| Muted | mid grey | Secondary labels |
| Danger | red | Delete, erase, error states |
| Radius | 4–6 px | Buttons, cards — restrained, native feel |
| Font | Segoe UI + DirectWrite shaping | Latin + Bangla conjuncts correct |
| Row height | compact, DPI-scaled | Dense table, no clipping at any DPI |

## Rules

- Native Win32/Direct2D rendering, dirty-rect redraw; no webview, no
  glass effects, no decorative overlap. Motifs, if any, are background
  only and never touch text.
- Correct control per option: dropdowns for choices, sliders for
  ranges, checkboxes for on/off, buttons for actions. Not all toggles.
- Every control works or is visibly disabled with a reason. One click
  opens menus. Numbers centred, gaps consistent, nothing clipped,
  nothing duplicated.
- Responsive: window fits the work area on any monitor; columns hide
  gracefully at small widths instead of clipping.
- Keyboard and screen-reader paths are part of the design, not an
  afterthought: focus order, shortcuts, UIA labels.
- Installer: language → Welcome → License → Folder → Components →
  Installing with animation on every step → Driver → Browser →
  Complete. Back/Next/Cancel throughout; honest failure screens.
- Any visible change ships with before/after screenshots. The owner's
  "hoinai" ends the argument; revert and follow his reference.

## Reference docs

- **UI/UX specification: `docs/UI-UX.md`** — owner-approved flat
  dark/light style (main window, menus, tray, dialogs, icons,
  spacing, colours, approved demo). Read it before any UI change;
  it wins over the starting tokens above where they differ.

- Project structure: `docs/jdm-architecture-tree.txt` — the modern
  modular architecture tree (crates, extension, installer, resources,
  tests, docs) with a tech note per file. New UI files land where that
  tree says; update the tree in the same change if the shape changes.
- Visual proof: `docs/jdm-ui-ci-test-plan.md` — the visual regression
  plan. CI builds and screenshots JDM only (never IDM binaries),
  compares side by side against the owner's reference screenshots, and
  reports pixel-diff / similarity percent before any UI is called done.
