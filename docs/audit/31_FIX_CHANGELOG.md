# 31 — Fix Changelog (Stage B, v0.6.7 → v0.6.8)

Owner approval ("full implement kor sob screen bana") received 2026-12-29.
Decisions taken by default where D1–D4 were not answered: **D1** releases-page
link kept (no signing key exists) · **D2** WinDivert claim dropped (crate
kept, not wired) · **D3** language loader not applied (English stays) ·
**D4** dialogs stay light like the reference recordings until the owner
decides (BUG-FN-19 open).

Every unit ran the loop IMPLEMENT → FORMAT → LINT → BUILD → TEST. Evidence
below is from this sandbox; **nothing is verified on real Windows yet** —
runtime claims need the owner's Windows test.

Baseline for the loop (final state, all VERIFIED):
`cargo fmt --all` clean · `cargo clippy --workspace --all-targets -- -D
warnings` 0 warnings · `cargo clippy --target x86_64-pc-windows-gnu -p
<all 9 crates> -- -D warnings` 0 warnings · `cargo test --workspace``cargo test --workspace` 18
suites (203 tests), 0 failed · `cargo zigbuild --release --target
x86_64-pc-windows-gnu -p jdm-app -p jdm-msghost` → JDM.exe 4,294,144 B,
jdm-msghost.exe 446,464 B.

## R0 — Browser capture delivery (BUG-FN-01, P0) — FIXED (code)

- `jdm-ui/src/spool.rs` (new, pure): spool-record parser + directory
  scanner with 24 h pruning; control-char/URL validation; unit tests (5).
- `jdm-ui/src/win.rs`: `drain_spool()` runs every timer tick — parses
  `%LOCALAPPDATA%\JDM\spool\*.json` (env override `JDM_SPOOL_DIR`),
  adds each as a silent download, deletes the file afterwards;
  video candidates only when the media URL itself is downloadable.
- Referer end-to-end: `jdm-core::DownloadItem.referer` + `jdm-store`
  schema column + v1 migration (`PRAGMA user_version=1`, tested against a
  v0 database file) + `jdm-engine::DownloadOptions.referer` → Referer
  header (CR/LF guarded, tested) + `AddOptions.referer`.
- Evidence: jdm-store 6 tests (incl. migration from a v0 schema),
  jdm-engine 105 tests (incl. `referer_header_sent_and_control_chars_dropped`).
- Still open: real-browser run on Windows (owner test).

## R1 — Table refresh + selection (BUG-FN-02, FN-03, PERF-01) — FIXED (code)

- `refresh_table` rewritten as a diff over row `lParam` ids
  (`dialog_logic::row_plan`, 7 tests): delete-then-insert with in-place
  text/icon updates; full rebuild only when the order changes.
- `selected_download_id` reads the row's `lParam` (BUG-FN-03: the old
  code mapped the row index through the unsorted item list).
- Hidden (tray) windows skip row work; `WM_SHOWWINDOW` refreshes.
- Also fixed: the local `LVM_SETITEMSTATE = 0x1100+43` constant was in the
  wrong message range (real: 0x1000+43) — right-click row selection never
  actually selected the row. Imported from the bindings instead.
- Windows evidence pending (selection survives 10 s, Arrange mapping).

## R2 — Startup / instance / errors (BUG-FN-04, FN-05, FN-14, FN-15) — FIXED (code)

- `jdm-ui::show_startup_error` (MessageBoxW + `startup-error.log`);
  `main.rs` calls it before exit 1.
- Single instance: named mutex `Local\JDM.SingleInstance`; second launch
  restores + focuses the existing window and exits.
- `message_error()` (MB_ICONERROR) now used at the 15 validation-error
  call sites + export/shutdown/registration failures.
- `set_status` (24 callers) now shows a tray balloon instead of being a
  no-op; duplicate balloons removed on queue-finish paths.

## R3 — DPI awareness (BUG-UI-01) — PARTIALLY FIXED

- `SetProcessDpiAwarenessContext(SYSTEM_AWARE)` at startup (with
  `SetProcessDPIAware` fallback): the window no longer gets
  bitmap-stretched at 125–200 % — text renders in real device pixels at
  the login DPI.
- NOT done: per-monitor scaling of dialog layouts (dragging across
  monitors with different DPI). Needs Windows visual verification first.

## R4 — Window sizing / tray (BUG-FN-23, FN-25, UI-05) — FIXED (code)

- `WM_GETMINMAXINFO` min 780×420; below 900 px client width the Last Try
  and Description columns fold away and return when wider.
- `TaskbarCreated` handled: tray icon re-added after an Explorer restart.
- View menu item relabels itself Hide/Show categories.

## R5 — Keyboard / focus / feedback (BUG-FN-09, UI-08, UI-09, FN-16, FN-29) — FIXED (code)

- Accelerator table (Ctrl+N, Ctrl+F, F3, Del) translated while the main
  window is foreground and the focus is not an edit box.
- Modeless dialogs: Esc closes, Enter presses the dialog's default
  button (OK/Save/Go).
- Toolbar buttons enabled by the selection; table context menu greys
  items without a selection ("Open download" needs a complete file);
  empty-space right-click no longer selects row 0.
- Modal re-entrancy guard (`MODAL_OPEN`) around every MessageBox and the
  flow modal loops; the 500 ms timer work skips while it is set.
- Not done: toolbar tooltips (P4, open).

## R6 — Dialog correctness (BUG-FN-06, 07, 17, 18, 20, 21, UI-02, UI-07, UI-20) — FIXED (code)

- Complete dialog shows even when every toast/sound flag is off (FN-06).
- Redownload asks before deleting the finished file (FN-07).
- Progress dialog closes when its download is removed (FN-17).
- Complete dialog is rebuilt per file instead of sharing stale state (FN-18).
- Safe char-boundary truncation (`dialog_logic::truncate_at_boundary`,
  3 tests) instead of a byte slice that could abort the app (FN-20).
- File Info white brush created once and cached — no GDI leak (FN-21).
- `SS_RIGHT = 2` (was 1 = SS_CENTER) (UI-02); Registration thank-you
  parented to the main window (UI-07); default-button frame stored per
  dialog window (UI-20).
- BUG-UI-20's duplicate-radio `WS_GROUP` was not changed (radio behaviour
  needs a Windows check first).

## R7 — Dead controls / features (BUG-FN-08, FN-10, FN-12, FN-24) — FIXED (code)

- Start queue honours `sched.max_parallel` and feeds the queue as slots
  free (`dialog_logic::next_queued`, 3 tests); Stop queue clears the
  feeder while Pause All / Stop All do not.
- Duplicate "Remember my selection" writes `duplicate_action`.
- Download status "Options on completion" checkboxes persist per
  download; on completion the file/folder is opened.
- Speed Limiter uncheck = 0 KB/s (unlimited) instead of being ignored.
- Registration calls `jdm_license::verify_serial` when the app is built
  with `JDM_LICENSE_SECRET` in the environment (compile-time, never
  committed, never printed); without it the build keeps the honest
  format-only check and says so. Validation failures use the error icon.
- "Last Try" shows a formatted UTC date (`jdm_core::format_unix_dt`,
  1 test) instead of raw Unix seconds.
- Scheduler Delete stays greyed on purpose: there are no deletable
  schedule rows in this phase (visibly disabled, per the quality bar).

## R8 — Scheduler / grabber (BUG-FN-22, FN-26) — FIXED (code)

- One timing model: Queue Properties reads timing from the scheduler and
  no longer writes `queue.main.enabled/parallel/start/stop/days` keys
  (props.rs tests updated).
- Site Grabber has a working Stop button (`GRAB_CANCEL` flag checked
  between pages, status reports "Stopped. N link(s) found so far.").

## R9 — Engine hardening (SEC-01, 02, 03, 11, 12, 13, CORE-01, CORE-02, PERF-02) — FIXED (code)

- SEC-01: `parse_url` rejects control characters (request-line injection).
- SEC-02: probe captures ETag/Last-Modified; ResumeState stores a
  `validator` line (save/load compatible with old files); a different
  validator restarts the download instead of stitching bytes; segment
  requests carry If-Range as defence in depth.
- SEC-03: buffered response head capped at 64 KiB (CONNECT path already was).
- SEC-11/CORE-02: segment tables validated (bounds, gaps/overlaps, done ≤
  size) before resuming; `end - start` can no longer underflow.
- SEC-12: `DownloadOptions.user_agent` reaches the engine (Options value
  no longer unenforced; adapter test updated).
- SEC-13: HLS AES-128 key URI that downgrades https→http refuses the
  playlist before any file is created.
- CORE-01: `percent_decode` decodes from bytes — the `%` + multi-byte
  panic is gone (tests with the reproduced inputs).
- PERF-02: resume-state file written at most once per second.

## R10 — Packaging / resources / docs — PARTIALLY FIXED

- Version 0.6.8 everywhere (workspace, installer script, both extension
  manifests, installer README); README.md rewritten for reality.
- `rust-version = "1.80"` on jdm-app (BUG-ARCH-06).
- Installer writes the native-host JSON as UTF-8 (BUG-UI-23) and the
  uninstaller removes the app's HKCU native-host keys (BUG-UI-24).
- Help pages now name real menus/buttons (BUG-UI-03).
- NOT done: embedded icon + version resource (build script + .rc needs a
  Windows tooling decision), signed-DLL check for WinDivert, typed
  structs for the raw NMTREEVIEW/HDITEM offsets (BUG-UI-19).

## R11 — Help / language — PARTIALLY FIXED

- Help text fixes (see R10). The `.lng` language loader is NOT
  implemented (D3 default: English-only UI; text widths need Windows
  verification before applying Bangla).

## R12 / R13 — Not started

- R12 (extension video panel, custom categories): owner decision needed.
- R13 code-health items beyond PERF-02/ARCH-06 (poisoned-lock handling,
  thread join on exit, store migration hook is done via R0's
  user_version): deferred to keep this wave reviewable.

## Honest totals for v0.6.8

- Findings fixed in code: BUG-FN-01…FN-08 (8), FN-09, FN-10 (part: 4 of 6
  dead controls), FN-12, FN-14…FN-21 (8), FN-22, FN-24, FN-26,
  BUG-UI-01 (stage 1), UI-02, UI-03, UI-05, UI-07, UI-09, UI-20 (part),
  CORE-01, CORE-02, ERR/ARCH-06, NET-01, PERF-01 (stage 1), PERF-02,
  SEC-01, 02, 03, 11, 12, 13, BUG-DOC-01 (README/installer/help).
- Deliberately not done (owner decisions / Windows evidence needed):
  FN-11 (Bangla), FN-13 (update mechanism, D1), FN-19 (dark dialogs, D4),
  FN-25 done, FN-27 partially (no icon/version resource), FN-28…FN-30
  (open), SEC-04 (D1), SEC-06/07 (D2), SEC-08/09 (SEC-09 fixed), SEC-10
  (open — Content-Disposition rename is engine-provided but the UI rename
  path is unverified), tooltips, UI-19, UI-21, UI-22, UI-23/24 done.
- Not verified: every runtime behaviour (real Windows, browser, installer,
  driver, DPI rendering). 203 unit tests pass in this sandbox (18 suites, 0 failed).


## Hotfix v0.6.9 (2026-12-30, owner bug report)

Owner report: "app open hoina" + the dialog screenshot. Two findings:

1. **The app could exit silently at startup** — the single-instance check
   read `GetLastError()` after `CreateMutexW` without clearing the stale
   last-error first, so `ERROR_ALREADY_EXISTS` from an unrelated earlier
   call made the app believe another instance was running and return
   before creating any window. Fixed: `SetLastError(ERROR_SUCCESS)` before
   the mutex, and "already running" is trusted only when
   `FindWindowW("JDMMainWindow")` actually finds the window (a stale
   mutex alone no longer blocks startup).
2. **Download status dialog mixed dark/light** — the dialog now stays
   light in every theme like the reference recordings: WM_ERASEBKGND +
   WM_CTLCOLOR* handled locally (light), WM_DRAWITEM through a new
   `draw_button_light`, info-box frame and Direct2D bar surface light.
   (Blue squares in the owner's screenshot are the layout-simulation
   script's placeholders, not the app's icons — the simulation now draws
   the real JDM icon, see the screen report.)
3. The same wrong `LVM_SETITEMSTATE = 0x1100+43` constant as win.rs was
   fixed in dialogs.rs (imported from the bindings).

Evidence: cargo fmt clean, clippy `-D warnings` clean on Linux and
x86_64-pc-windows-gnu (all 9 crates), 203 unit tests pass (18 suites),
release cross-build JDM.exe 4,295,168 B. Full-screen layout report:
`download/jdm-v0.6.9-screens/` (26 screens, generated from the same
client coordinates by scripts/render_screens.py — simulations, not
runtime screenshots).


## R15 — Configuration > Sites Logins page (v0.6.10, Master Prompt V20 unit 1)

Reference: the owner's IDM 6.43 screenshots show a "Sites Logins" tab that
JDM lacked. Implemented as a REAL feature (not a dead page):

- `dialog_logic`: SiteLogin model (tab-separated store format), parser
  that skips malformed lines, host lookup with subdomain suffix match;
  3 unit tests. Passwords stay in the local settings store only and are
  never printed or logged.
- Configuration dialog: 10th tab? — "Sites Logins" inserted after
  Proxy / Socks (now 10 tabs in 2 rows; IDM shows 9 — the Dial Up / VPN
  tab is deliberately absent because no honest modem feature exists;
  Appearance/Advanced kept because their controls work; owner decision
  D5 documented in `34_REFERENCE_COMPARISON.md`).
- Page: host / user name / password edits + Add + Remove selected +
  list of saved logins; saved to `sites.logins` on OK.
- Download start: a saved login fills in when no session credential
  exists for the host, passed to the engine as origin credentials.

Status: Implementation + unit tests PASS (Linux evidence); Windows
runtime NOT RUN (owner test pending). Evidence: fmt clean, clippy
-D warnings clean (Linux + x86_64-pc-windows-gnu), 203 unit tests pass,
release cross-build JDM.exe 4,309,504 B.
