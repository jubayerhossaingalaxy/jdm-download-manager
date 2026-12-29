# 12 — Component Audit

| Component | Variants in use | States handled | Issues |
|---|---|---|---|
| Buttons | native push (21/22/30px), default push, owner-drawn (flow dialogs, dark fill `#333333`, border `#9A9899`, default `#FFFFFF`) | normal/disabled/default; hover/pressed only on native | three metrics (BUG-UI-17); `DEFAULT_BTN` global (UI-20) |
| Toolbar / menu buttons | owner-drawn `BS_OWNERDRAW` with icon + label | normal/pressed/disabled; **no hover, no focus** | BUG-UI-22; not tab-reachable (BUG-FN-09) |
| Check boxes / radios | `BS_AUTOCHECKBOX`, `BS_AUTORADIOBUTTON` | native | Duplicate radios lack `WS_GROUP` (UI-20) |
| Edits | single-line (bordered), read-only multi-line (info boxes), multi-line with scroll (file types, notice) | native; URL/Save forced white in dark theme | brush leak (FN-21) |
| Combo boxes | `CBS_DROPDOWNLIST` | native | — |
| Tab control | `SysTabControl32`, `TCS_MULTILINE` (Configuration), single-row (Download status) | native theme | tab 3 of Download status dead (FN-10) |
| List views | table (custom header/grid, 17px rows, icons), Download status connections, Scheduler queues | selected/full-row | rebuild every tick (FN-02); connections list rebuilt every 500 ms |
| Tree view | categories, 17px rows, own icons | expanded/selected | "Hide categories" label (UI-05) |
| Menus | native `TrackPopupMenu` (6 main, 7 submenus, tray, context) | enabled/disabled/checked/radio | context menu never greys (UI-09); tray items duplicate actions (FN-08) |
| Progress | Direct2D bar (GDI fallback), segment grid | running/complete | stale after removal (FN-17) |
| Tray | icon, tooltip, balloons, menu | — | no `TaskbarCreated` (FN-25) |
| Message boxes | `MessageBoxW` MB_OK information | — | icon wrong for errors (FN-15) |
| Links | static text in blue, click-tested by hand (Registration, About) | — | no hover/underline; no keyboard access |
| Tooltips | none | — | MISSING (UI-22) |
| Generic dialog fields | edit-only (also for yes/no, lists, track formats) | — | typed controls needed (UI-10) |
