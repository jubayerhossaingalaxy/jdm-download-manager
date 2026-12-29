# 20 — Functional Bug Report (Stage A, evidence-based)

Evidence types: SOURCE (read in code), BUILD/TEST (command output), LOG
(none — no Windows run), SCREENSHOT (none). Confidence: HIGH = the code
path was read end-to-end; MEDIUM = read but runtime behaviour decides;
LOW = inferred. Every finding has status CONFIRMED (proven from source)
or POTENTIAL (needs a Windows run). "Fixed" = 0 in Stage A. This file
lists the functional and UI findings; engineering and security findings
(code quality, architecture, performance, SEC-01…13) are in `21`–`24`.
The consolidated register of all 82 findings is the appendix of
`33_FINAL_AUDIT_REPORT.md`.

| Severity | Found | Fixed | Verified fixed | Remaining |
|---|---:|---:|---:|---:|
| P0 | 1 | 0 | 0 | 1 |
| P1 | 5 | 0 | 0 | 5 |
| P2 | 26 | 0 | 0 | 26 |
| P3 | 14 | 0 | 0 | 14 |
| P4 | 11 | 0 | 0 | 11 |
| **Total** | **57** | **0** | **0** | **57** |

---

## P0 — Critical

### BUG-FN-01 — Browser-captured downloads are cancelled and never downloaded
- Screen: SCR-002 (extension) → DLG-001 path · Component: native host `jdm-msghost`
- Status: CONFIRMED (SOURCE) · Confidence HIGH
- File: `crates/jdm-msghost/src/lib.rs:279–319`, `extension/chrome-edge/service-worker.js:129–135`
- Expected: a link captured by the extension is added to JDM and downloaded.
- Actual: the host writes the request to `%LOCALAPPDATA%\JDM\spool` and acknowledges; the service worker then **cancels and erases the browser's download**. No code in `jdm-ui`/`jdm-app` reads the spool directory (grep `spool`: only `jdm-msghost` hits), and `jdm-netmon` (WinDivert) is not a dependency of the app either. The popup still shows "Connected to JDM" (ping is answered directly).
- User impact: the product's promised main capture path loses the download silently.
- Root cause: the app side of the capture pipeline (spool consumer / IPC) was never wired.
- Fix: in `on_timer` (or a directory watcher) read `%LOCALAPPDATA%\JDM\spool\*.json`, call `add_download_with(prompt:false)`, delete the file; add a Linux-testable parser for the envelope; alternatively an IPC channel. Verification: integration test with a fixture spool file + Windows run with the extension.

## P1 — High

### BUG-FN-02 — Downloads table is rebuilt every 500 ms (selection cleared, scroll reset, flicker)
- Screen: SCR-001 / C-004 · Status CONFIRMED (SOURCE) HIGH · `win.rs:2644–2735`, timer `win.rs:2337`
- Actual: `LVM_DELETEALLITEMS` + full reinsert on every `WM_TIMER`, no `WM_SETREDRAW`, no selection/scroll restore; also runs while hidden in the tray.
- Impact: selected row loses selection twice a second → Resume/Stop/Delete/Properties act on nothing; long lists jump to the top; visible flicker and CPU.
- Fix: diff by download id (update texts of existing rows, insert/remove only changed), `WM_SETREDRAW` around changes, keep `LVIS_SELECTED` and top index; skip when hidden. Verify with a Windows recording.

### BUG-FN-03 — Actions target the wrong download after "Arrange files" (regression in v0.6.7)
- Screen: SCR-001 · Status CONFIRMED (SOURCE) HIGH · `win.rs:2782` vs `2646`
- Actual: the table shows `arrange_items(visible_items())` but `selected_download_id()` maps the row index through the **unsorted** `visible_items()`; with any Arrange order other than "By Order Of Addition", Resume/Stop/Delete/Properties hit a different item.
- Fix: store the download id in each row's `lParam` and read it back from the selected item. Verify: unit-test the mapping + Windows check with Arrange = By File Name.

### BUG-FN-04 — Startup failure is invisible
- Screen: startup · Status CONFIRMED (SOURCE) HIGH · `crates/jdm-app/src/main.rs:6`
- Actual: `windows_subsystem = "windows"` + `eprintln!` → if `jdm_ui::run()` fails (store open, class registration), the process exits with code 1 and the user sees nothing.
- Fix: show a `MessageBoxW` with the error (generalised path) before exiting; write a minimal log file in %APPDATA%\JDM. Verify: inject a failure in a debug build.

### BUG-FN-05 — No single-instance guard
- Status CONFIRMED (SOURCE, absence) HIGH · grep `CreateMutexW|FindWindowW` = 0 hits
- Actual: a second launch starts a second process on the same SQLite state and tray icon.
- Fix: named mutex at startup; on collision activate the existing window. Verify: launch twice on Windows.

### BUG-UI-01 — Process is not DPI-aware
- Status CONFIRMED (SOURCE, absence) HIGH · no `SetProcessDpiAwareness`, no manifest
- Actual: on 125–200 % scaling Windows bitmap-stretches the whole UI (blurry text, oversized window); all coordinates are raw pixels.
- Fix: per-monitor-v2 awareness (manifest or `SetProcessDpiAwarenessContext`) + a `scale()` helper applied to every layout constant and font; test at 100/125/150 %. Regression risk high (see `29`).

## P2 — Medium

| ID | Title | Evidence | Status / confidence |
|---|---|---|---|
| BUG-FN-06 | "Download complete" dialog never appears when all three notification flags (toast complete, toast error, sounds) are off — the dialog sits inside that `if` | `win.rs:3030` vs `3053` | CONFIRMED HIGH |
| BUG-FN-07 | File ▸ Redownload deletes the finished file from disk **without confirmation** | `win.rs:4857–4883` | CONFIRMED HIGH |
| BUG-FN-08 | Queue controls: "Start queue" starts every non-complete item and ignores `max_parallel`; "Pause All", "Stop All" and "Stop queue" are one action (ID 150 ≡ ID 104) | `win.rs:4673–4694`, `1426–1429` | CONFIRMED HIGH |
| BUG-FN-09 | Keyboard: Ctrl+N / Ctrl+F / F3 / Delete are handled only in the main window procedure — they do nothing while the table or tree has focus; toolbar and menu buttons are created without `WS_TABSTOP`; the underlined access keys have no Alt handler | `win.rs:5141`, `721`, `1019–1033` | CONFIRMED (absence) HIGH |
| BUG-FN-10 | Dead controls: Duplicate dialog "Remember my selection" (never read, `flow.rs:903–946`); Download status ▸ "Options on completion" checkboxes (never read, `dialogs.rs:2655–2670`); Speed Limiter page — unchecking does nothing (`dialogs.rs:2853–2861`); Scheduler ▸ Delete permanently disabled with no handler (`dialogs.rs:1462`, `1739`); View ▸ Toolbar/Font items greyed without reason | as listed | CONFIRMED HIGH |
| BUG-FN-11 | Language files are never read: `resources/Languages/*.lng` (140 keys) have no reader; every UI string is hardcoded English; the Language menu only stores a preference; two help pages promise Bangla | grep `.lng|Languages` in crates = 0 hits; `win.rs:4251–4262` | CONFIRMED HIGH |
| BUG-FN-12 | Registration validates the serial **format** only; `jdm_license::verify_serial` is never called (`jdm-ui` does not depend on `jdm-license`) | `dialogs.rs` registration, Cargo.toml | CONFIRMED HIGH |
| BUG-FN-13 | Update check opens the GitHub releases page; `jdm-update` (signature-verified manifest) is not wired | `win.rs:4908`, `dialogs.rs` Quick Update | CONFIRMED HIGH |
| BUG-FN-14 | Status feedback lost: `set_status()` is an intentional no-op after the status bar was removed, but 24 call sites still "report" through it (scheduler started/stopped, speed limit changed, file moved, option not enforced…) | `win.rs:2430` and callers | CONFIRMED HIGH |
| BUG-FN-15 | Every message box uses `MB_ICONINFORMATION`, including failures (import failed, invalid times, delete errors); no Retry/Details path | `win.rs:812–821` | CONFIRMED HIGH |
| BUG-FN-16 | Toolbar Resume / Stop / Delete are enabled by *list* state, not by the selection; clicking them with no selection does nothing silently | `win.rs:2739–2764` | CONFIRMED HIGH |
| BUG-FN-17 | Download status dialog goes stale when the download is removed while open: title keeps "N% name", bar paints 30 %, timer keeps running, Cancel opens a confirm for a dead id | `dialogs.rs:2679–2682`, `2988` | CONFIRMED HIGH |
| BUG-FN-18 | "Download complete" dialog is single-instance with one shared `DONE_PATH`: when a second file finishes while it is open, the label still shows file A but "Open" launches file B | `flow.rs:1115–1125`, `1165` | CONFIRMED HIGH |
| BUG-FN-19 | Dark theme incomplete: theme-following dialogs (File Info, Duplicate, Tip, Complete, Download status, Queue/Category/Grabber, generic) keep the light `COLOR_BTNFACE` class background (no `WM_ERASEBKGND`) and a light title bar; main menus, tray menu and table context menu are never dark | `win.rs:389` (class brush), `dialog_tail`, `flow_tail` | CONFIRMED source · visual UNVERIFIED |
| BUG-FN-20 | Crash (panic = abort) in "Download complete" for file names longer than 60 bytes with multi-byte characters: the slice falls back to byte 60, which may not be a char boundary | `flow.rs:1131–1135` | CONFIRMED by reasoning (input-dependent) |
| BUG-FN-21 | GDI handle leak: File Info creates a new white brush on every `WM_CTLCOLOREDIT` for the URL/Save edits and never deletes the previous one | `flow.rs:653–657` | CONFIRMED HIGH |
| BUG-FN-22 | Two sources of truth for the queue schedule: Scheduler ▸ Apply writes `SchedulerSettings` only; Queue Properties reads stale `queue.main.*` and its Save overwrites the scheduler | `dialogs.rs:1664–1676` vs `3613–3620` | CONFIRMED HIGH |
| BUG-FN-23 | No minimum window size: the window can shrink below the toolbar (758px) and the pane/table (100×50 clamp); columns never hide automatically | `win.rs:2419–2420` | CONFIRMED HIGH |
| BUG-FN-24 | "Last Try" column shows raw Unix seconds | `win.rs:2694` | CONFIRMED HIGH |
| BUG-FN-25 | Tray icon is not re-added after Explorer restarts (no `TaskbarCreated` handling) | `win.rs` (absence) | CONFIRMED (absence) MEDIUM |
| BUG-FN-26 | Site Grabber: no Stop/Cancel for an explore; the worker thread keeps running after Close; errors are shown only when zero results | `dialogs.rs:3967`, `4044`, `4149` | CONFIRMED HIGH |
| BUG-FN-27 | Version drift and packaging: JDM.exe has no embedded icon or version resource (no build script/.rc); installer default version 0.6.1 (`jdm.iss:16`); extension manifests 0.5.1; the installer ships the stale v0.1.0 `README.md` and the dev `Toolbar/README.md` | `installer/jdm.iss:16,154,160`; `extension/*/manifest.json` | CONFIRMED HIGH |
| BUG-FN-28 | Delete sets the cancel flag and removes the file immediately while the worker thread may still hold it open | `win.rs:4723–4728` | POTENTIAL MEDIUM |
| BUG-FN-29 | `on_timer` re-enters while modal dialogs are open; only generic and countdown dialogs are guarded, so a MessageBox/flow dialog can stack with another dialog | `win.rs:3131`, `3168` | POTENTIAL MEDIUM |
| BUG-FN-30 | Fast failures (Probing → Error within one 500 ms tick) are never announced because the transition check needs a non-empty previous status | `win.rs:3047`, `3071` | POTENTIAL MEDIUM |
| BUG-PERF-01 | Per tick: `arrange_items` clones and sorts all items, `refresh_table` re-inserts every row (8 messages per row), a mutex lookup per row for icons; `total_speed` computed and discarded; runs while hidden | `win.rs:1653`, `2649–2734` | CONFIRMED HIGH (measure NOT RUN) |

## P3 — Low

| ID | Title | Evidence | Status |
|---|---|---|---|
| BUG-UI-02 | `SS_RIGHT` is defined as 1 (which is `SS_CENTER`) → Download File Info labels and the Download status caption are centred instead of right-aligned | `flow.rs:38`, `dialogs.rs:2576` | CONFIRMED |
| BUG-UI-03 | Help pages name menus that do not exist ("Tools → Site grabber", "Queue → Scheduler") and toolbar buttons that do not exist (Pause, Site Grabber) | `resources/help/*.html:18,26–27` | CONFIRMED |
| BUG-UI-04 | "Find Next (F3)" only reopens the Find dialog | `win.rs:4888` | CONFIRMED |
| BUG-UI-05 | "Hide categories" never changes to "Show categories" | `win.rs:1546` | CONFIRMED |
| BUG-UI-06 | Drop target reports "Added 0 download(s)" after an empty drop; Speed Limiter "Turn on" silently restores a 256 KB/s default | `win.rs:1891`, `4909–4915` | CONFIRMED |
| BUG-UI-07 | Registration "Thank you" box is parented to the dialog that was just destroyed | `dialogs.rs:2038–2043` | CONFIRMED |
| BUG-UI-08 | Esc does not close any modeless dialog; Enter does nothing in About/Download status; Tab navigation is missing for Queue/Category/Grabber/File Info/Complete | `dialogs.rs:368–383` | CONFIRMED |
| BUG-UI-09 | Table context menu never greys items (Open download on an incomplete file fails silently); right-click on empty space selects row 0 | `win.rs:1746–1748`, `5100` | CONFIRMED |
| BUG-UI-10 | Catalog: 4 presets unreachable (`error_dialog`, `tips`, `shutdown_countdown`, `duplicate_url`); 20 "Generic" entries have no preset; several notes contradict the UI (10 vs 9 tabs, "Dial-up/VPN implemented", "open folder" button, connections on Downloads tab) | `catalog.rs:394,668,822,851,863,874,892` | CONFIRMED |
| BUG-UI-11 | Silent numeric fallbacks: Scheduler KB/s → 256 and parallel → 3 on invalid input; Queue speed → 0 (unlimited); "Start now" ignores validation | `dialogs.rs:1622–1672`, `3597–3599` | CONFIRMED |
| BUG-UI-12 | Extension: overlay button says "Download with JDM" (owner expects a video panel); dark mode only for two elements; hardcoded English; hidden settings `excludedHosts`/`minSizeBytes` have no UI | `extension/chrome-edge/*` | CONFIRMED |
| BUG-UI-13 | Unused or stale assets: `resources/Toolbar/*` installed but not used by the UI; `tree-all-downloads-16.bgra`, `tree-queue-16.bgra`, `icons/contact-sheet.png` unused; dark icon variants never rendered; `icons/owner/README.md` references files that do not exist | `resources/` | CONFIRMED |
| BUG-DOC-01 | Stale documents: `README.md` (v0.1.0), `ROADMAP.md` (Phase 1, points to a non-existent `.github/workflows/ci.yml`), `DESIGN.md` (status bar, DirectWrite, UIA, DPI claims), `CONVENTIONS.md` (toolchain pin, DPAPI), `PRODUCT.md` (HTTP/3, Brotli/Zstd, Direct2D/DirectWrite claims), `installer/README.md` (v0.5.1) | as listed | CONFIRMED |
| BUG-DOC-02 | `docs/jdm-window-inventory.md` lists 110 planned surfaces; 30+ have no implementation (see `03`) | `04_APPLICATION_INVENTORY.md` §4.6 | CONFIRMED |

## P4 — Cosmetic

| ID | Title | Evidence | Status |
|---|---|---|---|
| BUG-UI-14 | Hardcoded colours outside `Palette`: `0x282828` triangle, `0xC4C4C4` disabled icons, `0xF2F2F2` shadow, light-dialog greys, flow-dialog fills | `win.rs:2165,2067,5030`; `dialogs.rs:74–79,455,470,1693,1816,1982,2872`; `flow.rs:266–287,341,653,699,1043` | CONFIRMED |
| BUG-UI-15 | Accent colour inconsistency: extension orange `#e86a17`, help pages green `#14532d`, DESIGN.md "deep green"; palette `accent`/`danger` fields unused by the main window | `popup.css`, `help/*.html`, `DESIGN.md:27` | CONFIRMED |
| BUG-UI-16 | Light-theme muted text `#A0A0A0` on `#F0F0F0` ≈ 2.3:1 contrast (fails WCAG AA for normal text) — used for disabled/secondary labels | `settings.rs` LIGHT palette | CONFIRMED (calculated) |
| BUG-UI-17 | Inconsistent control metrics across dialogs: edits 22/24/16px, buttons 21/22/30px, labels 16/18/20px, two fonts (Tahoma 8 vs Segoe UI 9) | `dialogs.rs`, `flow.rs` | CONFIRMED |
| BUG-UI-18 | "Q" table column is always blank; `total_speed` computed but unused; dead `set_status` callers | `win.rs:2684`, `2649–2734` | CONFIRMED |
| BUG-UI-19 | Raw-offset struct reads for `NMTREEVIEW`/`TVITEMW`/`HDITEM` assume the x64 layout (fine on x64/ARM64, fragile) | `win.rs:2530–2548`, `5110`, `1083–1111` | POTENTIAL LOW |
| BUG-UI-20 | Duplicate radios lack `WS_GROUP` (Options radios set it); `DEFAULT_BTN` is one global so only the last-built flow dialog keeps its default frame | `flow.rs:113–125`, `45` | CONFIRMED |
| BUG-UI-21 | Text-width risks (needs Windows measurement): Configuration "Close button hides JDM…" checkbox 70 chars in 345px; Scheduler note 234×36; Quick Update 190 chars in 300×52; Sounds/Appearance notes 345×20 | `dialogs.rs:784,1531,1541,2089,1060,1079` | POTENTIAL MEDIUM |
| BUG-UI-22 | No tooltips on toolbar buttons or tray icon actions; no hover/focus state on owner-drawn buttons (`ODS_HOTLIGHT`/`ODS_FOCUS` not handled) | `win.rs` (absence) | CONFIRMED (absence) |
| BUG-UI-23 | Installer: no license page, English only; native-host JSON rewritten without UTF-8 (non-ASCII install paths may corrupt `path`) | `installer/jdm.iss:365` | POTENTIAL LOW |
| BUG-UI-24 | Uninstaller removes HKLM keys only; the app's own HKCU native-host keys remain | `installer/jdm.iss:211–222`, `win.rs:549–557` | POTENTIAL LOW |

## Not a bug (checked)

- Hand-computed `NMTREEVIEW` offsets: pointer size is 8 on both supported targets (x64, ARM64).
- Duplicate control ids 6001/6002 in Quick Update and Queue Properties: different parent windows.
- Extension `icons/`/`shared/` paths: resolved in the flattened `dist/` package.

## Stage B (v0.6.8) — fix status

Fixed in code (verified in this sandbox by tests/build; runtime claims
still need Windows): FN-01..FN-09, FN-10 (4 of 6 dead controls),
FN-12, FN-14..FN-22, FN-24, FN-26, UI-01 (stage 1), UI-02, UI-03, UI-05,
UI-07, UI-09, UI-20 (part), PERF-01 (stage 1), DOC-01 (README/installer/help).
Still open: FN-11 (Bangla, D3), FN-13 (D1), FN-19 (D4), FN-23 (min size done
in v0.6.8 — auto-hide done; column-chooser interplay needs a Windows check),
FN-27 (part — no icon/version resource), FN-28..FN-30, UI-10..UI-24 mostly
open (UI-22 tooltips, UI-19 typed structs), PERF-02 fixed in v0.6.8.
Details + evidence: `31_FIX_CHANGELOG.md`.
