# 33 — Final Audit Report (Stage A) — JDM 0.6.7

Status vocabulary: VERIFIED · CONFIRMED · FAILED · POTENTIAL · UNVERIFIED ·
BLOCKED · NOT RUN · N/A. "CONFIRMED (source)" means the defect was proven by
reading the code path end-to-end; nothing in this report was observed on
Windows, because this audit ran in a Linux sandbox without a Windows runtime.

## A. Project overview
Jubayer Download Manager 0.6.7 · Rust 2021 (built with rustc 1.101.0) · UI: raw Win32 through the `windows` crate 0.58, GDI + Direct2D (progress bar only) · 9 crates, 32,074 lines of Rust · targets Windows x64/ARM64 · branch `main` @ `3904e4c` plus the owner's uncommitted v0.6.6 → v0.6.7 work (preserved) · scope: every screen, dialog, menu, popup and tab, the Rust code, dependencies, installer and update lifecycle.

## B. Requirement coverage (38 requirements — `02`, `03`)

| Result | Count | Meaning |
|---|---:|---|
| VERIFIED (code / tests) | 18 | code path exists and builds; 4 of them carry "rendering / real browser UNVERIFIED" |
| PARTIAL | 7 | feature exists but a promised part is missing |
| FAILED | 7 | promised, not met (single instance, keyboard/screen reader, DPI, responsive layout, honest startup failure, every control works, controls actually work) |
| UNVERIFIED | 4 | needs Windows / installer / driver |
| POTENTIAL | 1 | idle CPU (list rebuilt every 500 ms) |
| NOT RUN | 1 | installer |

## C. Application coverage (`04`)

| Measure | Count |
|---|---:|
| Screens discovered (top-level + dedicated + generic) | 55 (4 + 14 + 37) |
| Screens implemented in code | 55 (installer wizard not compiled here) |
| Screens run on Windows in this audit | **0** |
| Menus / submenus / tabs | 6 + 7 (+ tray menu + table context menu) / 12 |
| Planned surfaces in `docs/jdm-window-inventory.md` with no code | 30+ (`04` §4.6) |

## D. Audit coverage

| Checklist area | Items | VERIFIED | PARTIAL | FAILED | UNVERIFIED | POTENTIAL | N/A | NOT RUN |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| UI/UX checklist A–Z (`06`) | 40 | 6 | 10 | 17 | 2 | — | 4 | 1 |
| Requirements (`02`) | 38 | 18 | 7 | 7 | 4 | 1 | — | 1 |
| Engineering audits (`21`–`25`) | 5 documents | findings listed in §E | | | | | | |

Every checklist item was examined at source level. That is not a claim that every defect was found: runtime behaviour, rendering and the installer were not exercised.

## E. Bug summary (consolidated register — appendix at the end of this file)

| Severity | Found | Fixed | Verified fixed | Remaining |
|---|---:|---:|---:|---:|
| P0 | 1 | 0 | 0 | 1 |
| P1 | 6 | 0 | 0 | 6 |
| P2 | 32 | 0 | 0 | 32 |
| P3 | 24 | 0 | 0 | 24 |
| P4 | 19 | 0 | 0 | 19 |
| **Total** | **82** | **0** | **0** | **82** |

82 = 57 findings in `20_FUNCTIONAL_BUG_REPORT.md` + 25 engineering/security findings in `21`–`24`. Status: 74 CONFIRMED (two reproduced on Linux: `percent_decode` panic, device-name sanitising) · 8 POTENTIAL (need a Windows run). `SEC-05` is the same finding as `BUG-FN-12` and is not counted twice.

Most important, in order:
1. **BUG-FN-01 (P0)** — a download captured by the browser extension is cancelled in the browser and never downloaded: the native host only writes a spool file and nothing in the app reads it.
2. **BUG-FN-02 / FN-03 (P1)** — the list is rebuilt every 500 ms (selection and scroll position lost) and after "Arrange files" Resume / Stop / Delete act on a different download (regression from v0.6.7).
3. **BUG-FN-04 / FN-05 (P1)** — a startup failure shows nothing; a second launch starts a second process.
4. **BUG-UI-01 (P1)** — no DPI awareness: the whole window is bitmap-stretched at 125–200 % scaling.
5. **BUG-CORE-01 (P1)** — a URL containing `%` followed by a multi-byte character crashes the app (`panic = "abort"`).

## F. UI/UX scores (source-based, 0–100; `07`)

Main window 62 · Extension popup 58 · Download File Info 55 · Download status 60 · Configuration 72 · Scheduler 64 · Registration / About / Quick Update 60 · Queue / Category / Grabber 55 · Generic dialogs 48 · Installer NOT RUN. Categories that cannot be judged without Windows (visual polish, text clipping, Bangla shaping, DPI) score 0 in these figures, so the real values may be higher or lower.

## G. Original vs improved design
Already implemented before this audit (v0.6.6 / v0.6.7): main window laid out from the owner's reference measurements; File Info, Duplicate, Tip, Complete and Download status dialogs; two-row Configuration; menus shaped like the reference; Registration, About, Scheduler, Quick Update; file-type icons; table context menu; drop target. Kept on purpose: own icons and words (clean-room), small dependency footprint, tested engine, pure-logic modules. Proposed next: design tokens and component rules (`08`–`12`), then the roadmap (`30`). No before/after screenshots exist because nothing was run on Windows.

## H. Code changes
None. Stage A added only this `docs/audit/` folder. No dependency, configuration or source change.

## I. Performance comparison
NOT RUN (no Windows runtime). Source-level risks: BUG-PERF-01 (list rebuilt every 500 ms, also while hidden), BUG-PERF-02 (resume state written every 100 ms), BUG-FN-21 (GDI brush leak). Measurement plan: `23`.

## J. Testing results (`28`)

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | VERIFIED — clean |
| `cargo clippy` Linux workspace and Windows target (`-D warnings`) | VERIFIED — 0 warnings |
| `cargo test --workspace` | VERIFIED — 181 unit tests pass |
| Windows cross-build (debug `jdm-ui`, release `jdm-app` + `jdm-msghost`) | VERIFIED (build only) |
| Extension protocol tests, E2E, visual, accessibility, performance, coverage | NOT RUN |
| `cargo audit` / `cargo deny` | NOT RUN (tools absent) |
| Installer build | BLOCKED (no Inno Setup compiler) |

## K. Remaining issues
All 82 findings are open (`20`, `21`–`24`, `32`). Owner decisions needed before Stage B: **D1** update mechanism (wire `jdm-update` with a signed manifest, or keep the releases-page link) · **D2** WinDivert capture (elevated helper, or drop the claim) · **D3** apply the Bangla language files to the UI or keep English · **D4** should dialogs follow the dark theme or stay light like the reference recordings.

## L. What was not tested
Real Windows rendering of any screen · keyboard walkthrough · screen reader / UI Automation · High-DPI · installer, uninstaller, upgrades · WinDivert driver · the extension in a real browser · performance · `cargo audit` · ARM64 build · Bangla text rendering · extension protocol tests.

## M. Final project status
**IN PROGRESS — Stage B executed after the owner's one-time approval (2026-12-29, "full implement kor sob screen bana").** Fixes are in code and verified by 203 unit tests + clean clippy (Linux + Windows target) + a release cross-build in this sandbox; **no runtime behaviour is verified** (no Windows). Per-item evidence: `31_FIX_CHANGELOG.md`. The product is **not production-ready**: one P0 (browser capture) and six P1 findings are open, and no screen has been verified on Windows. Stage B order: `30_IMPLEMENTATION_ROADMAP.md` R0 → R13, each item through IMPLEMENT → FORMAT → LINT → BUILD → TEST → RUNTIME → VERIFY, recorded in `31_FIX_CHANGELOG.md`, followed by an independent re-audit.

## Appendix — Consolidated findings register (generated from the audit files by `scripts/audit_register.py`)

| ID | Sev | Finding | Audit file | Status |
|---|---|---|---|---|
| BUG-FN-01 | P0 | Browser-captured downloads are cancelled and never downloaded | 20 | CONFIRMED (SOURCE) · OPEN |
| BUG-FN-02 | P1 | Downloads table is rebuilt every 500 ms (selection cleared, scroll reset, flicker) | 20 | CONFIRMED (SOURCE) · OPEN |
| BUG-FN-03 | P1 | Actions target the wrong download after "Arrange files" (regression in v0.6.7) | 20 | CONFIRMED (SOURCE) · OPEN |
| BUG-FN-04 | P1 | Startup failure is invisible | 20 | CONFIRMED (SOURCE) · OPEN |
| BUG-FN-05 | P1 | No single-instance guard | 20 | CONFIRMED (SOURCE, absence) · OPEN |
| BUG-UI-01 | P1 | Process is not DPI-aware | 20 | CONFIRMED (SOURCE, absence) · OPEN |
| BUG-CORE-01 | P1 | percent_decode panics on % + multi-byte char (app aborts) | 21 | CONFIRMED (reproduced on Linux) · OPEN |
| BUG-FN-06 | P2 | "Download complete" dialog never appears when all three notification flags (toast complete, toast error, sounds) are off — the dialog sits inside that `if` | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-07 | P2 | File ▸ Redownload deletes the finished file from disk **without confirmation** | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-08 | P2 | Queue controls: "Start queue" starts every non-complete item and ignores `max_parallel`; "Pause All", "Stop All" and "Stop queue" are one action (ID 150 ≡ ID 104) | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-09 | P2 | Keyboard: Ctrl+N / Ctrl+F / F3 / Delete are handled only in the main window procedure — they do nothing while the table or tree has focus; toolbar and menu buttons are created without `WS_TABSTOP`; the underlined access keys have no Alt handler | 20 | CONFIRMED (absence) HIGH · OPEN |
| BUG-FN-10 | P2 | Dead controls: Duplicate dialog "Remember my selection" (never read, `flow.rs:903–946`); Download status ▸ "Options on completion" checkboxes (never read, `dialogs.rs:2655–2670`); Speed Limiter page — unchecking does nothing (`dialogs.rs:2853–2861`); Scheduler ▸ Delete permanently disabled with no handler (`dialogs.rs:1462`, `1739`); View ▸ Toolbar/Font items greyed without reason | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-11 | P2 | Language files are never read: `resources/Languages/*.lng` (140 keys) have no reader; every UI string is hardcoded English; the Language menu only stores a preference; two help pages promise Bangla | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-12 | P2 | Registration validates the serial **format** only; `jdm_license::verify_serial` is never called (`jdm-ui` does not depend on `jdm-license`) | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-13 | P2 | Update check opens the GitHub releases page; `jdm-update` (signature-verified manifest) is not wired | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-14 | P2 | Status feedback lost: `set_status()` is an intentional no-op after the status bar was removed, but 24 call sites still "report" through it (scheduler started/stopped, speed limit changed, file moved, option not enforced…) | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-15 | P2 | Every message box uses `MB_ICONINFORMATION`, including failures (import failed, invalid times, delete errors); no Retry/Details path | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-16 | P2 | Toolbar Resume / Stop / Delete are enabled by *list* state, not by the selection; clicking them with no selection does nothing silently | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-17 | P2 | Download status dialog goes stale when the download is removed while open: title keeps "N% name", bar paints 30 %, timer keeps running, Cancel opens a confirm for a dead id | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-18 | P2 | "Download complete" dialog is single-instance with one shared `DONE_PATH`: when a second file finishes while it is open, the label still shows file A but "Open" launches file B | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-19 | P2 | Dark theme incomplete: theme-following dialogs (File Info, Duplicate, Tip, Complete, Download status, Queue/Category/Grabber, generic) keep the light `COLOR_BTNFACE` class background (no `WM_ERASEBKGND`) and a light title bar; main menus, tray menu and table context menu are never dark | 20 | CONFIRMED source · visual UNVERIFIED · OPEN |
| BUG-FN-20 | P2 | Crash (panic = abort) in "Download complete" for file names longer than 60 bytes with multi-byte characters: the slice falls back to byte 60, which may not be a char boundary | 20 | CONFIRMED by reasoning (input-dependent) · OPEN |
| BUG-FN-21 | P2 | GDI handle leak: File Info creates a new white brush on every `WM_CTLCOLOREDIT` for the URL/Save edits and never deletes the previous one | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-22 | P2 | Two sources of truth for the queue schedule: Scheduler ▸ Apply writes `SchedulerSettings` only; Queue Properties reads stale `queue.main.*` and its Save overwrites the scheduler | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-23 | P2 | No minimum window size: the window can shrink below the toolbar (758px) and the pane/table (100×50 clamp); columns never hide automatically | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-24 | P2 | "Last Try" column shows raw Unix seconds | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-25 | P2 | Tray icon is not re-added after Explorer restarts (no `TaskbarCreated` handling) | 20 | CONFIRMED (absence) MEDIUM · OPEN |
| BUG-FN-26 | P2 | Site Grabber: no Stop/Cancel for an explore; the worker thread keeps running after Close; errors are shown only when zero results | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-27 | P2 | Version drift and packaging: JDM.exe has no embedded icon or version resource (no build script/.rc); installer default version 0.6.1 (`jdm.iss:16`); extension manifests 0.5.1; the installer ships the stale v0.1.0 `README.md` and the dev `Toolbar/README.md` | 20 | CONFIRMED HIGH · OPEN |
| BUG-FN-28 | P2 | Delete sets the cancel flag and removes the file immediately while the worker thread may still hold it open | 20 | POTENTIAL MEDIUM · OPEN |
| BUG-FN-29 | P2 | `on_timer` re-enters while modal dialogs are open; only generic and countdown dialogs are guarded, so a MessageBox/flow dialog can stack with another dialog | 20 | POTENTIAL MEDIUM · OPEN |
| BUG-FN-30 | P2 | Fast failures (Probing → Error within one 500 ms tick) are never announced because the transition check needs a non-empty previous status | 20 | POTENTIAL MEDIUM · OPEN |
| BUG-PERF-01 | P2 | Per tick: `arrange_items` clones and sorts all items, `refresh_table` re-inserts every row (8 messages per row), a mutex lookup per row for icons; `total_speed` computed and discarded; runs while hidden | 20 | CONFIRMED HIGH (measure NOT RUN) · OPEN |
| BUG-ARCH-05 | P2 | 10,791 Windows-only lines have no tests / harness | 22 | CONFIRMED (counts) · OPEN |
| SEC-01 | P2 | CR/LF not rejected before the HTTP request line | 24 | CONFIRMED (code); exploitability POTENTIAL · OPEN |
| SEC-02 | P2 | Resume without If-Range / ETag / Content-Range validation | 24 | CONFIRMED (source) · OPEN |
| SEC-03 | P2 | HTTP/1.1 response head read without size limit | 24 | CONFIRMED (source) · OPEN |
| SEC-04 | P2 | Update manifest unsigned | 24 | CONFIRMED (source) · OPEN |
| SEC-07 | P2 | WinDivert needs elevation; app runs unelevated | 24 | CONFIRMED (design gap) · OPEN |
| BUG-DOC-01 | P3 | Stale documents: `README.md` (v0.1.0), `ROADMAP.md` (Phase 1, points to a non-existent `.github/workflows/ci.yml`), `DESIGN.md` (status bar, DirectWrite, UIA, DPI claims), `CONVENTIONS.md` (toolchain pin, DPAPI), `PRODUCT.md` (HTTP/3, Brotli/Zstd, Direct2D/DirectWrite claims), `installer/README.md` (v0.5.1) | 20 | CONFIRMED · OPEN |
| BUG-DOC-02 | P3 | `docs/jdm-window-inventory.md` lists 110 planned surfaces; 30+ have no implementation (see `03`) | 20 | CONFIRMED · OPEN |
| BUG-UI-02 | P3 | `SS_RIGHT` is defined as 1 (which is `SS_CENTER`) → Download File Info labels and the Download status caption are centred instead of right-aligned | 20 | CONFIRMED · OPEN |
| BUG-UI-03 | P3 | Help pages name menus that do not exist ("Tools → Site grabber", "Queue → Scheduler") and toolbar buttons that do not exist (Pause, Site Grabber) | 20 | CONFIRMED · OPEN |
| BUG-UI-04 | P3 | "Find Next (F3)" only reopens the Find dialog | 20 | CONFIRMED · OPEN |
| BUG-UI-05 | P3 | "Hide categories" never changes to "Show categories" | 20 | CONFIRMED · OPEN |
| BUG-UI-06 | P3 | Drop target reports "Added 0 download(s)" after an empty drop; Speed Limiter "Turn on" silently restores a 256 KB/s default | 20 | CONFIRMED · OPEN |
| BUG-UI-07 | P3 | Registration "Thank you" box is parented to the dialog that was just destroyed | 20 | CONFIRMED · OPEN |
| BUG-UI-08 | P3 | Esc does not close any modeless dialog; Enter does nothing in About/Download status; Tab navigation is missing for Queue/Category/Grabber/File Info/Complete | 20 | CONFIRMED · OPEN |
| BUG-UI-09 | P3 | Table context menu never greys items (Open download on an incomplete file fails silently); right-click on empty space selects row 0 | 20 | CONFIRMED · OPEN |
| BUG-UI-10 | P3 | Catalog: 4 presets unreachable (`error_dialog`, `tips`, `shutdown_countdown`, `duplicate_url`); 20 "Generic" entries have no preset; several notes contradict the UI (10 vs 9 tabs, "Dial-up/VPN implemented", "open folder" button, connections on Downloads tab) | 20 | CONFIRMED · OPEN |
| BUG-UI-11 | P3 | Silent numeric fallbacks: Scheduler KB/s → 256 and parallel → 3 on invalid input; Queue speed → 0 (unlimited); "Start now" ignores validation | 20 | CONFIRMED · OPEN |
| BUG-UI-12 | P3 | Extension: overlay button says "Download with JDM" (owner expects a video panel); dark mode only for two elements; hardcoded English; hidden settings `excludedHosts`/`minSizeBytes` have no UI | 20 | CONFIRMED · OPEN |
| BUG-UI-13 | P3 | Unused or stale assets: `resources/Toolbar/*` installed but not used by the UI; `tree-all-downloads-16.bgra`, `tree-queue-16.bgra`, `icons/contact-sheet.png` unused; dark icon variants never rendered; `icons/owner/README.md` references files that do not exist | 20 | CONFIRMED · OPEN |
| BUG-ERR-01 | P3 | let _ = on results the user needs (settings, status, delete) | 21 | CONFIRMED (source) · OPEN |
| BUG-ERR-02 | P3 | Lock poisoning swallowed at 56 sites | 21 | CONFIRMED (source) · OPEN |
| BUG-NET-01 | P3 | WinDivert Address struct alignment | 21 | POTENTIAL · OPEN |
| BUG-ARCH-01 | P3 | God files win.rs / dialogs.rs | 22 | CONFIRMED (source) · OPEN |
| BUG-ARCH-02 | P3 | State ownership spread over ~40 statics | 22 | CONFIRMED (source) · OPEN |
| BUG-ARCH-03 | P3 | No accelerator table; 300-line command match | 22 | CONFIRMED (source) · OPEN |
| BUG-ARCH-04 | P3 | Store schema has no migration mechanism | 22 | CONFIRMED (source) · OPEN |
| SEC-06 | P3 | WinDivert.dll loaded by bare name, no signature check | 24 | CONFIRMED (source) · OPEN |
| SEC-10 | P3 | Content-Disposition rename not applied to dest path | 24 | CONFIRMED (source) · OPEN |
| SEC-11 | P3 | Resume segment table not validated | 24 | CONFIRMED (source) · OPEN |
| BUG-UI-14 | P4 | Hardcoded colours outside `Palette`: `0x282828` triangle, `0xC4C4C4` disabled icons, `0xF2F2F2` shadow, light-dialog greys, flow-dialog fills | 20 | CONFIRMED · OPEN |
| BUG-UI-15 | P4 | Accent colour inconsistency: extension orange `#e86a17`, help pages green `#14532d`, DESIGN.md "deep green"; palette `accent`/`danger` fields unused by the main window | 20 | CONFIRMED · OPEN |
| BUG-UI-16 | P4 | Light-theme muted text `#A0A0A0` on `#F0F0F0` ≈ 2.3:1 contrast (fails WCAG AA for normal text) — used for disabled/secondary labels | 20 | CONFIRMED (calculated) · OPEN |
| BUG-UI-17 | P4 | Inconsistent control metrics across dialogs: edits 22/24/16px, buttons 21/22/30px, labels 16/18/20px, two fonts (Tahoma 8 vs Segoe UI 9) | 20 | CONFIRMED · OPEN |
| BUG-UI-18 | P4 | "Q" table column is always blank; `total_speed` computed but unused; dead `set_status` callers | 20 | CONFIRMED · OPEN |
| BUG-UI-19 | P4 | Raw-offset struct reads for `NMTREEVIEW`/`TVITEMW`/`HDITEM` assume the x64 layout (fine on x64/ARM64, fragile) | 20 | POTENTIAL LOW · OPEN |
| BUG-UI-20 | P4 | Duplicate radios lack `WS_GROUP` (Options radios set it); `DEFAULT_BTN` is one global so only the last-built flow dialog keeps its default frame | 20 | CONFIRMED · OPEN |
| BUG-UI-21 | P4 | Text-width risks (needs Windows measurement): Configuration "Close button hides JDM…" checkbox 70 chars in 345px; Scheduler note 234×36; Quick Update 190 chars in 300×52; Sounds/Appearance notes 345×20 | 20 | POTENTIAL MEDIUM · OPEN |
| BUG-UI-22 | P4 | No tooltips on toolbar buttons or tray icon actions; no hover/focus state on owner-drawn buttons (`ODS_HOTLIGHT`/`ODS_FOCUS` not handled) | 20 | CONFIRMED (absence) · OPEN |
| BUG-UI-23 | P4 | Installer: no license page, English only; native-host JSON rewritten without UTF-8 (non-ASCII install paths may corrupt `path`) | 20 | POTENTIAL LOW · OPEN |
| BUG-UI-24 | P4 | Uninstaller removes HKLM keys only; the app's own HKCU native-host keys remain | 20 | POTENTIAL LOW · OPEN |
| BUG-CON-01 | P4 | Detached worker threads, no join on exit | 21 | CONFIRMED (source) · OPEN |
| BUG-CORE-02 | P4 | end - start underflow on a corrupt state file | 21 | CONFIRMED (source) · OPEN |
| BUG-ARCH-06 | P4 | No rust-version / toolchain pin | 22 | CONFIRMED (source) · OPEN |
| BUG-PERF-02 | P4 | Resume state rewritten every 100 ms per download | 23 | CONFIRMED (source) · OPEN |
| SEC-08 | P4 | Only Mozilla roots trusted | 24 | CONFIRMED (source) · OPEN |
| SEC-09 | P4 | Device names pass file-name sanitising | 24 | CONFIRMED (reproduced) · OPEN |
| SEC-12 | P4 | User-Agent hardcoded; setting saved but not sent (app warns) | 24 | CONFIRMED (source) · OPEN |
| SEC-13 | P4 | HLS key URI https to http downgrade unchecked | 24 | CONFIRMED (source) · OPEN |
| SEC-05 | P2 | same finding as BUG-FN-12 (registration format-only check) | 24 | not counted |
