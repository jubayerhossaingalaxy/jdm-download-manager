# 13 — Information Architecture and Navigation Audit

| Item | Finding | Status |
|---|---|---|
| Menu structure | Tasks · File · Downloads · View · Help · Registration — matches the reference | VERIFIED |
| Downloads menu length | 24 items (reference has 12 + JDM-only 13 appended after a separator) → scanning cost (Hick's law) | P3 — move the 13 JDM-only items (Queue/Category/Save path/Site logins/Sounds/Hotkeys/Clipboard/Video…) into Configuration tabs or a "Tools" submenu |
| Unreachable features | `ID_SPEED_LIMIT` (Speed limit dialog), `ID_LANGUAGE` (Language dialog) have handlers but no entry | CONFIRMED |
| Dead links in help | "Tools → Site grabber", "Queue → Scheduler", toolbar Pause/Site Grabber | CONFIRMED (BUG-UI-03) |
| Settings distribution | Configuration (9 tabs) + 13 standalone dialogs (Site logins, Sounds, Hotkeys, Clipboard, Video…, Timed limit) → settings live in two places | P3 — fold standalone settings into Configuration tabs (Sounds ✅ exists; others as new tabs or sub-pages) |
| Navigation completeness | every menu item opens something; every dialog closes (X or button); Esc does not close modeless dialogs (UI-08); Enter only where `IsDialogMessageW` is active | PARTIAL |
| Back / cancel | Configuration and Scheduler discard on X (no Cancel button, as the reference); Queue/Category also discard | VERIFIED (intentional) — needs a visible hint or Apply button? Reference wins: keep |
| Focus restoration | after a dialog closes, focus is not returned to the invoking control | P4 |
| Search / filter | Find dialog + Status filter + Arrange files; no header-click sort | P3 |
