# 04 — Application Inventory (every screen, window, dialog, popup, panel, tab, menu)

Discovery source: static reading of the code (no Windows runtime available).
Status legend: IMPLEMENTED = code exists and builds; UNVERIFIED = never run on
Windows in this audit; MISSING = planned but no code.

## 4.1 Top-level surfaces

| ID | Surface | Kind | Where (file:line) | Trigger | Font / theme | Status |
|---|---|---|---|---|---|---|
| SCR-001 | Main window "Jubayer Download Manager 0.6.7" (980×620, no min size) | window | `win.rs:641–676` | startup | Segoe UI 9 / theme | IMPLEMENTED · UNVERIFIED |
| SCR-002 | Browser extension popup (360px, capture + video-panel toggles, URL form) | popup page | `extension/chrome-edge/popup.html`, `popup.js` | toolbar button | system-ui 13px / light+minimal dark | IMPLEMENTED · UNVERIFIED |
| SCR-003 | Installer wizard (Inno Setup: Welcome → Setup Type → Components → Tasks → Destination → Installing → Finished) | wizard | `installer/jdm.iss` | setup.exe | Inno default | NOT RUN (no ISCC) |
| SCR-004 | Uninstaller (keep/delete %APPDATA%\JDM prompt) | wizard | `installer/jdm.iss:395–405` | Apps & Features | Inno default | NOT RUN |

## 4.2 Main window children (SCR-001)

| ID | Component | Kind | Details | Status |
|---|---|---|---|---|
| C-001 | Menu strip: Tasks, File, Downloads, View, Help, Registration | 6 owner-drawn buttons + popups | `win.rs:1448–1617` | IMPLEMENTED |
| C-002 | Toolbar: Add URL, Resume, Stop, Stop All, Delete, Delete Completed, Options, Scheduler, Start Queue, Stop Queue, Tell a Friend | 11 owner-drawn buttons (66/82px, 36px icons) | `win.rs:1977–1989` | IMPLEMENTED |
| C-003 | Categories pane: header "Categories" + close ×, tree (All Downloads ▸ Compressed/General/Documents/Music/Programs/Video, Unfinished ▸ Finished, Grabber projects, Queues ▸ Main download queue, Synchronization) | tree | `win.rs:2254–2288` | IMPLEMENTED |
| C-004 | Downloads table: File Name, Q, Size, Status, Time left, Transfer rate, Last Try, Description (17px rows, file-type icons) | ListView + custom header/grid | `win.rs:2291–2334` | IMPLEMENTED |
| C-005 | Table right-click menu: Resume/Stop, Redownload, Open download, Open with…, Open folder, Delete, Download progress, Segment progress…, Move download…, Properties | context menu | `win.rs:1735–1760` | IMPLEMENTED |
| C-006 | Tray icon + tooltip + balloon notifications | tray | `win.rs:1366–1412` | IMPLEMENTED |
| C-007 | Tray menu: Open JDM, Add new download, Pause All, Stop All, Start queue, Stop queue, Scheduler, Options, About JDM, Exit | popup menu | `win.rs:1421–1442` | IMPLEMENTED |
| C-008 | Drop target window "JDM Drop Target" (220×140, always on top) | tool window | `win.rs:1866–1971` | IMPLEMENTED |
| C-009 | Status bar | — | removed by owner decision (`win.rs:2426`) | N/A (owner decision) |
| C-010 | Tooltips on toolbar buttons | — | none in source | MISSING (P4) |

### Menus (item level)

| Menu | Items (command id) |
|---|---|
| Tasks | Add new download (101) · Add batch download (122) · Add batch download from clipboard (170) · Run site grabber (107) · — · Show drop target (232) · — · Export ▸ Export download list… (124) · Import ▸ Import from a file… (123), Import from clipboard (170) · — · Add download (advanced)… (121) · — · Exit (109) |
| File | Stop Download (103) · Remove (105) · Download Now (102) · Redownload (171) · — · Download progress (113) · Properties (118) · Move download… (125) · Start later… (127) · Refresh session link… (128) · Segment progress… (129) · Category picker… (126) · Complete actions… (131) |
| Downloads | Pause All (104) · Stop All (150) · — · Delete All Completed (119) · — · Find Ctrl-F (146) · Find Next F3 (172) · — · Scheduler (106) · Start queue ▸ Main queue (114) · Stop queue ▸ Main queue (150) · — · Speed Limiter ▸ Turn on (230) / Turn off (231) · — · Options (108) · — · Queue Properties (116) · Category Properties (117) · New category… (132) · Rename category… (133) · New queue… (134) · Queue order… (135) · Save path… (143) · Timed speed limit… (144) · Site logins… (136) · Sounds and events… (137) · Hotkey settings… (139) · Clipboard monitoring… (140) · Video capture settings… (141) · Video download panel… (142) |
| View | Hide categories (151) · Arrange files ▸ 8 sort orders (180–187) · Toolbar ▸ Customize… (greyed) · Dark Mode support ☑ (112) · Font ▸ Choose Font… / Reset to default Font (greyed) · — · Language ▸ English (210), বাংলা (211) · Theme ▸ 5 themes (160–164) · — · Status filter… (147) · Sort options… (148) · Column chooser… (145) |
| Help | Help contents (220) · Tutorials (221) · Scheduler and queues (222) · Grabber Help (223) · Tip of the Day… (120) · — · JDM Home Page (224) · — · Check for updates… (225) · — · About JDM (110) · Tell a friend (149) |
| Registration | Registration (111) |

Defined but unreachable: `ID_SPEED_LIMIT` (130), `ID_LANGUAGE` (138).

## 4.3 Dialogs and windows (dedicated code)

| ID | Title | Class · size | Theme / font | Opened from | Status |
|---|---|---|---|---|---|
| DLG-001 | Download File Info (570×235) | `JDMFileInfo` | theme / Tahoma 8 | Add URL, Ctrl+N | IMPLEMENTED · UNVERIFIED |
| DLG-002 | Duplicate download link (590×232, modal) | `JDMDuplicate` | theme | add duplicate URL (when action = ask) | IMPLEMENTED |
| DLG-003 | Tip of the Day (380×294, modal) | `JDMTip` | theme | startup, Help | IMPLEMENTED |
| DLG-004 | Download complete (420×176) | `JDMComplete` | theme | on completion | IMPLEMENTED |
| DLG-005 | Download status (527×406 / 527×233; tabs: Download status · Speed Limiter · Options on completion) | `JDMProgressDialog` | theme | double-click, File menu | IMPLEMENTED (tab 3 controls dead → BUG-FN-10) |
| DLG-006 | Jubayer Download Manager Configuration (430×531; tabs General · File types · Save to · Downloads · Connection · Proxy / Socks · Sounds · Appearance · Advanced) | `JDMOptionsDialog` | always light / Segoe UI 9 | Options | IMPLEMENTED |
| DLG-007 | Scheduler (560×420; list: Main download queue, Download limits) | `JDMSchedulerDialog` | light | Scheduler | IMPLEMENTED |
| DLG-008 | Registration (373×247) | `JDMRegistrationDialog` | light | Registration | IMPLEMENTED (format check only → BUG-FN-12) |
| DLG-009 | About (390×441) | `JDMAboutDialog` | light | About | IMPLEMENTED |
| DLG-010 | JDM Quick Update (340×150) | `JDMQuickUpdate` | light | Check for updates | IMPLEMENTED (opens a web page → BUG-FN-13) |
| DLG-011 | Queue Properties (560×540) | `JDMQueuePropertiesDialog` | theme | Downloads menu | IMPLEMENTED |
| DLG-012 | Category Properties (580×360) | `JDMCategoryPropertiesDialog` | theme | Downloads menu, File Info "+" | IMPLEMENTED |
| DLG-013 | Site Grabber (720×560) | `JDMGrabberDialog` | theme | Tasks | IMPLEMENTED (no stop → BUG-FN-26) |
| DLG-014 | Shutting Down countdown (480×210, modal) | `JDMShutdownCountdown` | theme | queue drain | IMPLEMENTED |

## 4.4 Generic dialog builder (`show_generic`, 110 catalog entries)

One class (`JDMGenericDialog`, 520px wide, modal, theme / Tahoma 8) renders 37
"Implemented" presets reached from 45 call sites in `win.rs`:

| Group | Dialogs |
|---|---|
| Main window tools | Column Chooser · Search · Status Filter · Sort Options · New Category · Rename Category · New Queue · Queue Order |
| Add / move | Move Download · Add Download (advanced) · Batch Pattern · Batch Preview · Import URL List · Import/Export selection · Save Path · Category Picker · Start Later · Session Refresh |
| Download details | Segment detail · Speed Limit · Complete Actions · Properties · Delete choice · Clear-completed confirm · File exists |
| Settings pages (standalone) | Site Logins · Sounds and Events · Language · Hotkeys · Clipboard monitoring + clipboard prompt · Video capture settings · Video download panel · Video quality / tracks / subtitles pickers · Timed Speed Limit |
| Errors / prompts | Auth 401 / 407 prompt · Post-process result |

Unreachable presets (0 call sites): `error_dialog`, `tips`, `shutdown_countdown`, `duplicate_url`. 73 catalog entries are "Generic" (preset only); 20 of them have no preset function at all (`catalog.rs` notes #9, 13, 26, 38, 43–49, 67, 88, 95–97, 100–103, 106).

## 4.5 Message boxes and notifications

| ID | Surface | Notes |
|---|---|---|
| POP-001 | `message()` MessageBox (MB_OK, always information icon) — ~35 titles (Batch Download, Import URL List, Export List, Move Download, Scheduler, Registration…) | `win.rs:812–821`; error cases use the same icon (BUG-FN-15) |
| POP-002 | Tray balloons: Download complete · Download failed · Queue finished · Shutdown cancelled · "JDM is still running" | `win.rs` |
| POP-003 | Extension: context-menu items (3) + overlay button "Download with JDM" + badge "!" | `extension/chrome-edge` |
| POP-004 | Help pages (HTML, default browser): jdm.html · tutor.html · scheduler.html · grabber.html | `resources/help` |

## 4.6 Planned but missing (from `docs/jdm-window-inventory.md`, 110 entries)

| Planned # | Item | Status |
|---|---|---|
| 26, 32–34, 38–39, 42–50, 56–57, 64, 67–70, 86, 88, 93–95, 97, 100–103, 106 | Drag-drop confirm, download/proxy auth (standalone), resume choice, cancel confirm, error dialogs (generic/network/HTTP/disk full/file locked/resume unsupported/expired link/checksum/post-process), file-type edit, capture exclusions, proxy edit, custom browser, site logins edit, dial-up/VPN, run-program action, schedule conflict, track/subtitle pickers, capture exclusion prompt, extension repair, native-host error, trial reminder/expired, update available/result, help & diagnostics | generic presets exist for some (auth 401/407, post-process, quality/tracks/subtitles), others MISSING — see `03_REQUIREMENT_TRACEABILITY_MATRIX.md` |
| 72 | Notification settings page | present only as checkboxes on Configuration ▸ Advanced |
| 96–97 | Extension repair / native-host error | MISSING |
| 100–101 | Trial reminder / expired | MISSING (no trial logic) |
| 102–103 | Update available / result | replaced by Quick Update (web page) |
| 25 | Clipboard detected prompt | generic preset, timer-driven |
| 106 | Help and diagnostics | MISSING (no diagnostics view) |

## 4.7 Coverage numbers

| Count | Value |
|---|---:|
| Top-level surfaces | 4 (main window, extension popup, installer, uninstaller) |
| Dedicated dialogs / windows | 14 |
| Generic dialogs reachable | 37 |
| Popups / notification surfaces | 4 groups |
| Menus (popups) | 6 main + 7 submenus + tray + table context |
| Tabs | Configuration 9 + Download status 3 |
| Screens discovered (top-level + dedicated + generic) | 55 |
| Screens implemented (code builds) | 55 (installer not compiled here) |
| Screens run on Windows in this audit | 0 |
