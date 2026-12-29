# AGENTS.md — Jubayer Download Manager (JDM)

Guidance for any AI agent or automated assistant working in this folder.
Read this file first, then `docs/clean-room-engine-spec.md` and
`docs/study-completeness-audit.md` before changing anything.
For any UI change read `docs/UI-UX.md` first (owner-approved flat
dark/light style: main window, menus, tray, dialogs, icons, colours).

## What JDM is

- A clean-room, IDM-feel native download manager for Windows.
- Rust + Win32 / Direct2D / DirectWrite custom UI. No Slint, no egui,
  no webview, no yt-dlp, no ffmpeg, no torrent.
- Modern pieces: HTTP/3 + HTTP/2 with HTTP/1.1 fallback, rustls TLS 1.3,
  Brotli + Zstd, MV3 browser extension + native messaging, SQLite state,
  sparse-file direct write, WinDivert (mandatory, signed driver),
  HTML help, dark mode, toast notifications, auto-update, x64 + ARM64.
- Installer: Inno Setup, admin once at install, app runs as normal user.
- No plugin system: the owner rejected it on 2026-12-29 ("taile
  lagbena") because IDM has none. Extensibility comes from the modular
  crate architecture (`docs/jdm-architecture-tree.txt`), not plugins;
  do not re-propose or scaffold a plugin API without his new decision.
- All JDM work stays inside `~/workspace/jdm-download-manager/`.

## Clean-room boundary (never cross)

- Learn behaviour, logic, and design from observation; write our own code,
  our own icon, our own words. Never copy IDM code, decompiled output,
  strings, icons, bitmaps, language files, or help text.
- Never reverse IDM's serial/license algorithm, never build a keygen,
  patcher, or license bypass, and never accept pasted material that
  contains one as a task. JDM licensing is our own design
  (`docs/jdm-licensing-design.md`): First name, Last name, Email,
  Serial key — same registration flow, our own algorithm and secret key.
  Any key that has appeared in chat or docs is burned; generate a fresh
  secret and never print it.
- Do not run IDM binaries in this Linux VM or in CI. Static metadata and
  the owner's own Windows runtime logs are the evidence base.
- Do not claim 100% file-for-file sameness. The goal is a functional
  equivalent in the same structure and style, with `jdm` file names.
  Known intentional differences: no IE, no own kernel driver (WinDivert
  instead), no OpenSSL (rustls instead), HTML help instead of `.chm`.

## Evidence and honesty

- Every claim is labelled: observed, inference, or our design.
- Report **Verified** and **Not verified** separately. The assistant has
  not run builds on real Windows; the owner's install/test is the first
  real Windows test. Never claim pixel-perfect UI, working tray, audio,
  or driver behaviour without runtime evidence.
- Percentages must be evidence-weighted with the calculation shown.
  Build-readiness and proven knowledge are different numbers; say which.
- Range/resume support is the main split condition (proven by same-size
  contrasts in study-33–41), not file size alone. IDM default connections
  is 8; the owner's tests used 32. JDM default stays restrained, max 32.
- If a fix is claimed, verify it in the built artifact, not only in
  source or samples. List each bug: what it was before, what changed.

## How to talk to the owner

- Reply in Bangla (Bengali script); the owner often writes Roman Banglish.
- Explain human-like, step by step, in simple words, always. Use a real
  everyday example when a concept is abstract, and check the example is
  actually true before using it.
- Lists in table style `Tool | কাজ | Free` with ✅/❌ where that fits.
- Folder structures: always the full colorful tree with a tech note per
  file, pasted in full in chat including Languages and Toolbar — never
  condensed. Source of truth: `docs/JDM-FULL-TREE-COLOR.txt`.
- Live milestone updates as work happens, without being asked.
- Deliver a Windows installer `.exe` (and portable exe) for testing.
  Installer filenames stay the same across versions, so always state
  the version. Unsigned builds: say so, with SmartScreen steps.
- Do not ask the owner for logs or tests without explaining why first;
  his effort is not free.

## Build rules

- Read the full relevant codebase/docs before designing. If the owner
  supplies a screenshot or reference, that is the base — same-to-same
  means 100%, no invented redesign, no skipped files or features.
- Correct control type per option; not everything is a toggle. Controls
  must actually work. No overlap, clipping, misalignment, uneven gaps,
  tofu boxes, or duplicate information. No terminal window beside the GUI.
- Production-ready means: tests pass, clippy `-D warnings` clean on
  Linux and Windows targets, Windows cross-compile succeeds, screenshot
  proof for visible changes. UI side-by-side CI screenshot test plan:
  `docs/jdm-ui-ci-test-plan.md` (CI runs JDM only, never IDM binaries).
- Native, lightweight, low-dependency; watch file size. Highest
  optimisation without feature loss; no packers that trigger antivirus.
- Safety: never write to a real disk in tests; download tests use temp
  files and local servers. Driver install/uninstall must fail honestly
  and leave extension + clipboard capture working.
- Secrets: never ask for or accept raw passwords/tokens in chat; never
  print credentials, license keys, or personal values from runtime logs.
  Generalise paths; omit URLs, cookies, IPs, and filenames from logs.

## Current state (update when it changes)

- Phase 7 v0.6.9 hotfix (2026-12-30, owner: "app open hoina"): fixed the
  silent-exit single-instance bug (stale last-error before CreateMutexW;
  already-running is trusted only when FindWindowW finds the window) and
  made the Download status dialog light-consistent in every theme
  (owner-drawn light buttons, local CTLCOLOR/ERASEBKGND, light D2D
  surface); same wrong LVM_SETITEMSTATE constant fixed in dialogs.rs.
  26-screen layout report via scripts/render_screens.py (real JDM icon,
  client-true sizes; simulations, not runtime screenshots). Version 0.6.9
  everywhere.

## Current state (update when it changes)

- Phase 7 v0.6.8 Stage B (2026-12-29, owner approval: "full implement kor
  sob screen bana"): ~40 audit findings fixed in code after the Stage A
  audit (82 findings, docs/audit/). Headlines: R0 browser capture now
  delivers (spool consumer + referer end-to-end + store v1 migration),
  table refresh is a diff that keeps selection (lParam ids; the wrong
  0x1100 LVM_SETITEMSTATE constant fixed), startup error box + single
  instance, system DPI awareness, min window size + auto column fold +
  TaskbarCreated tray re-add, accelerator table (Ctrl+N/Ctrl+F/F3/Del) +
  Esc/Enter for modeless dialogs + toolbar-by-selection + modal guard,
  complete-dialog gating/replace/safe truncation, Redownload confirm,
  registration via jdm_license::verify_serial (build-time
  JDM_LICENSE_SECRET, never committed), Start queue honours
  max_parallel with a feeder, grabber Stop button, one scheduler timing
  model, engine hardening (CR/LF rejection, 64 KiB head cap, ETag/If-Range
  validator restart, segment-table validation, UA option, HLS key
  downgrade refusal, percent_decode panic fix, 1 Hz state writes),
  version 0.6.8 everywhere + README refresh + installer UTF-8/HKCU
  fixes + help menu names. Evidence: docs/audit/31_FIX_CHANGELOG.md;
  203 unit tests, clippy clean (Linux + x86_64-pc-windows-gnu), release
  cross-build. NOT verified on real Windows yet; D1 (update mechanism),
  D2 (WinDivert), D3 (Bangla UI), D4 (dark dialogs) still open; no
  icon/version resource embedded; tooltips not implemented.

- Clean-room study study-01–41 is done; audit and spec in `docs/`.
- Phase 6 v0.6.7 (2026-12-29, owner: "video ja ja ache sob same to
  same bana"): everything in the two reference recordings rebuilt from
  frame measurements — Download File Info / Duplicate / Tip of the
  Day / Download complete / Download status (tabs, info box, segment
  bar, connections list) dialogs in `win/flow.rs` + `dialogs.rs`,
  two-row Configuration dialog (9 light pages, OK + Help), IDM-shaped
  menus (Tasks/File/Downloads/View/Help/Registration incl. Arrange
  files sorting, Speed Limiter radios, drop target, Find Ctrl+F/F3,
  table right-click menu), Registration/About/Scheduler/Quick Update
  in the reference layout, file-type icons in the list, new settings
  show_complete_dialog + duplicate_action (wired), Tab/Enter/Esc
  navigation for modeless dialogs. Light dialogs use the system UI
  font and our own words only. Verified on Linux only: fmt, clippy
  -D warnings (Linux + x86_64-pc-windows-gnu), tests, release
  cross-build; details in `docs/jdm-ui-measurements-v0.6.6.md`
  (v0.6.7 section). Not built: installer; not verified: Windows
  rendering of the dialogs.
- Phase 6 v0.6.6 (2026-12-29, owner: "100% like IDM" with dark+light
  references): main window re-measured pixel-exact
  (`docs/jdm-ui-measurements-v0.6.6.md`) — Segoe UI 9 system menu
  font, 22px menu strip with system edge + access-key underline, 70px
  toolbar (66/82px buttons, 36px own thin-outline icons, ellipsised
  labels), 143px Categories pane with #DCDCDC frame and 17px tree rows,
  measured columns 152/20/75/65/75/95/65/200, header separators
  #636363, first grid line 17px below the header, body margins in the
  toolbar colour, own title-bar/tray icon, "Dark Classic" (#202020 /
  #393939 / #555555) now the default theme and "Light Classic" mapped
  correctly (menu labels and palettes come from THEME_NAMES). Own
  icons via scripts/draw-icons.py → render-icons.py (one 36px set,
  greyed at runtime). Verified on Linux only: 180 tests, clippy
  -D warnings clean for x86_64-pc-windows-gnu (win.rs now linted) and
  Linux, fmt clean, cargo-zigbuild release JDM.exe; layout simulation
  matches every toolbar icon x-extent within 3px. Owner Windows
  screenshot still pending — nothing pixel-level is claimed verified.
- Phase 6 v0.6.1 built (owner screenshot fixes: distinct Stop Queue ID/label, custom dark menu strip + custom-drawn table header, dim custom grid + 20px rows, own category tree icons, wider Status column; light mode kept). v0.6.0 built (main UI rebuilt to owner dark+light reference: dark default, menu Tasks/File/Downloads/View/Help/Registration, 11 owner-drawn icon+label toolbar buttons, nested Categories tree, measured columns, Tip of the Day; 180 tests). Phase 5 v0.5.1 built (owner screenshot fixes: complete=100%/size from downloaded, segment grid, filename sanitize/.bin, first-run HKCU native-host registration Chrome/Edge/Firefox with stable extension ID, popup wrap; 180 tests, portable v0.5.1). Earlier v0.5.0 built locally 2026-12-29: PAC proxy evaluator
  (FindProxyForURL subset, AutoConfigURL + env PAC_URL, fetch/cache),
  media coverage tests + xml_attrs whitespace-around-= fix, resources
  Languages (en/bn/template, 140 keys) + HTML help (4) + Toolbar BMP/SVG
  wired into Inno script, official signed WinDivert 2.2.2 x64 staged
  locally with LICENSE (binaries git-ignored, never committed; CI stages
  its own copy + Authenticode check), coverage line 97.67%
  (core/engine/store, local llvm-cov; sysproxy 99.36%), 178 tests
  passing, clippy clean, Windows x64 GUI exe 3.8MB + ARM64 3.3MB
  cross-built, portable zip v0.5.0 in dist/. Inno compile not possible
  on this Linux VM (no ISCC/Wine); CI-ready via docs/ci (token lacks
  workflow scope, workflow not pushed, no CI run this phase).
  Real Windows runtime NOT yet verified; owner test pending.
- Still unproven until build + owner Windows test: scheduler edge
  cases, HLS audio/video separate tracks, native-host absence reason,
  WinDivert reliability, exact connection ramp inside the cap.

## Owner principles (2026-12-29, follow always)

- Multi-agent swarm with dynamic model routing: right model/agent per unit,
  parallel where independent, **single writer — one file at a time** (no two
  agents editing the same file concurrently), sequential implementation per
  unit, independent review by a different agent than the implementer.
- Official documentation first (Microsoft Win32/Direct2D docs, Rust/crate
  docs), skills and MCP tools where they fit; source-driven decisions.
- Complete implementation: no placeholder claimed as done; phased delivery,
  each phase working end-to-end. Autonomous execution: do not stop to ask
  permission for in-scope work; find/fix problems, verify each change.
- Differential testing against observed reference behaviour; property/fuzz
  tests for parsers/state; real Windows E2E in CI (windows runner);
  reproducible builds (pinned toolchain/deps via Cargo.lock).
- Evidence-based approval: no PASS without proof (test output, build log,
  screenshot, coverage %). Verified / Not verified always separated.
- Execution mode: Autonomous, Source-Driven, Evidence-Driven, Multi-Agent
  Collaboration, Dynamic Model Routing, Single Writer, Sequential
  Implementation, Independent Review, Continuous Verification, Native
  Windows Runtime Verification, Complete Product Delivery.
- CI discipline: do NOT run CI repeatedly. Local check first, confirm the
  error is fixed locally, only then CI once per milestone.
- MDM reference: ideas/method only, no code copy (GPL-3.0), clean-room own
  implementation. Same for IDM: feel/layout behaviour only, own icons/assets.
- UI: match real IDM feel as closely as possible with own assets; visual
  regression side-by-side similarity % in CI per milestone, iterate on diff.

## Skills + MCP (when and how)

- **Skills first for known workflows:** before starting a unit, check for a
  matching skill (build/release, testing, documents, browser/extension,
  Windows packaging) and follow its playbook instead of improvising. A skill
  is a method, not a source of code to copy into JDM.
- **MCP tools for live facts:** use MCP/connectors when the unit needs
  current external state — official documentation lookup, GitHub repo/CI
  status, issue/PR state — instead of guessing from memory. Read-only MCP
  checks are free to run; writes (push, release, CI trigger) follow the CI
  discipline above: local check first, once per milestone.
- **Official documentation outranks both:** Microsoft Win32/Direct2D/
  DirectWrite docs, Rust std/crate docs, WinDivert and Inno Setup manuals
  are the source of truth for APIs. Skill or MCP output that contradicts
  official docs loses; note the conflict in the unit report.
- **Single writer still applies:** skills/MCP may research in parallel
  across agents, but only one agent writes a given file at a time, and the
  implementer is never the independent reviewer of the same unit.
- **Evidence, not tool claims:** a skill/MCP result is a lead, not proof.
  PASS needs the same evidence as always — test output, build log,
  screenshot/similarity %, coverage % — with Verified / Not verified split.
- **No secret leakage through tools:** never send credentials, tokens,
  owner files, or log contents (URLs/cookies/IPs) to skills, MCP servers,
  or web tools beyond what the unit strictly needs.

## Per-unit workflow (every unit, in order)

DISCOVER → INSPECT → TRACE → DESIGN → IMPLEMENT → FORMAT → LINT →
TYPECHECK → BUILD → UNIT → INTEGRATION → CONFORMANCE → DIFFERENTIAL →
PROPERTY/FUZZ → E2E → SECURITY REVIEW → INDEPENDENT CODE REVIEW →
CODE APPROVAL → REAL WINDOWS RUNTIME → RUNTIME APPROVAL → NEXT UNIT

A unit is not done until its stage evidence exists; runtime approval needs
real Windows evidence (CI windows runner and/or owner's Windows test),
never a Linux-only claim.

- v0.6.10 integration (2026-12-29, owner: "use it"): owner-supplied
  JDM-source-v0.6.10.zip + audit docs adopted as base (Stage B audit
  fixes, Sites Logins page, spool capture). Owner rules re-applied on
  top: only Dark Classic + Light Classic themes (accent variants
  deleted again, old values migrate by brightness), owner SVG toolbar
  icons (dark/light 38px sets), install-layout package via
  scripts/package-install-layout.py (185/190 files, extra 0; missing
  Uninstall.exe Inno-created, WinDivert.cat/.inf/ARM64.sys not in
  official 2.2.2-A, jdmtypeinfo.tlb needs widl). Extension toolbar
  icon opens NO popup: click toggles capture with a cross badge,
  persisted (Chrome/Edge/Firefox). Owner reference screenshots in
  docs/reference-images/ (gitignored, evidence only). 207 Rust tests
  + 7 extension Node tests pass, clippy Linux clean; Windows clippy
  blocked by missing mingw (zigbuild release compile clean). Real
  Windows runtime unverified.
- v0.6.11 hotfix (2026-12-29, owner: "app open hoye auto close hoye
  jai keno?"): single-instance second launch now polls for the
  existing window and SHOWS it (SW_SHOW + SW_RESTORE; tray-hidden
  window was left invisible so launch looked like auto-close), and
  starts normally if the mutex holder never shows a window instead
  of silently exiting. Panic hook writes crash.log and startup
  breadcrumbs write startup.log (data folder + beside JDM.exe);
  message-loop GetMessageW error/quit and WM_DESTROY are logged.
  207 Rust tests + 7 extension Node tests pass, clippy Linux clean,
  zigbuild x64/ARM64 release clean, package 185/190 extra 0.
  Real Windows runtime unverified; owner test + startup.log if it
  still closes.
- v0.6.12 hotfix (2026-12-29, owner startup.log stopped at
  "tip of the day: opening"): Tip dialog is now created and shown
  (centred over main, foreground, Close focused) BEFORE the owner
  window is disabled; creation failure or panic is caught, logged,
  and persists show_tips=false instead of leaving a disabled main
  window with no dialog. Logs: dialog shown / closed / done.
  show_tips defaults OFF for new installs. 207 tests, clippy Linux
  clean, zigbuild package 185/190 extra 0. Real Windows unverified.
- v0.6.13 hotfix (2026-12-30, owner: v0.6.12 window still does not
  stay): Tip of the Day removed from startup entirely (Help > Tips
  on demand only). Every main-window close/hide path now logs a
  caller tag: WM_CLOSE (close_to_tray hide vs destroy), SC_CLOSE,
  WM_QUERYENDSESSION, ID_EXIT, queue ExitJdm, minimize-to-tray,
  WM_DESTROY and WM_QUIT carry the tagged reason. 207 tests, clippy
  Linux clean, zigbuild package 185/190 extra 0. Real Windows
  unverified; owner startup.log last lines if it still closes.
- v0.6.14 clean-room state data (2026-12-30, owner supplied IDM.zip:
  "use it 100% then make clean-room"): archive studied at file-role/
  format-shape level only (42 entries; no code/assets/text/lists or
  personal values copied). Own equivalents in
  crates/jdm-core/src/state_data.rs: ExclusionList (host/*.host/path/
  scheme), PendingUrlList, CategoryData (jdmfc.dat + JDMFType.dat from
  one model), FolderHistory, GlobalErrorLog (bounded, query-stripped),
  QueueState/ScheduleState (checksummed Scheduler/*.jdmstate),
  generate_pac (jdm_proxy.pac), decide_capture (prevent>disabled>
  excluded>force>type>size). Extension protocol.js mirrors exclusion
  path rules + force/prevent keys. First-run seeding in win.rs
  (seed_state_data_files, never overwrites) incl. Grabber/Projects +
  DwnlData dirs. Mapping: docs/clean-room-idm-zip-mapping-v0.6.14.md.
- v0.6.16 flat style (2026-12-30, owner tray-menu screenshot + approved
  main-window demo "I like it very much"): every popup menu owner-drawn
  flat (style_menu_flat: tray, main-menu strip, table right-click,
  submenus) from palette popup tokens (dark #202020/#2B2B2B measured,
  light #FFFFFF/#E5E5E5); tray menu rebuilt Help/About JDM/
  Registration/Contact us/Order online/Speed Limiter>/Show drop
  target/Restore/Exit; dialogs/main flat DWM frame colours per theme.
  UI spec saved in docs/UI-UX.md (referenced from AGENTS/DESIGN).
  Light+Dark only. Real Windows runtime unverified.
- v0.6.17 minimal-safe startup (2026-12-30, owner: v0.6.16 still
  opens then closes): NO auto browser prompt (manual Help > Browser
  extension only) and NO auto Tip; first ~2s of timer ticks only
  refresh the table, full timer work after tick 4; panic=abort
  removed so catch_unwind guards (timer, apply_theme, browser
  prompt) actually work and crash.log/startup.log record panics;
  modal loops treat GetMessageW -1 as error, never repost as
  WM_QUIT; flat-menu owner-draw conversion deferred to first
  menu-strip click (not on_create/apply_theme); DWM startup sets
  immersive dark only (border/caption/text attrs are Win11-only,
  owner is Win10 19045); tray NIM_ADD result logged and
  close-to-tray hides only when the tray icon really exists;
  WM_DESTROY/WM_QUIT log the tagged close reason. Real Windows
  runtime unverified; owner startup.log last lines if it still closes.
- v0.6.18 installer locked-driver fix (2026-12-30, owner screenshot:
  NSIS "Error opening file for writing: ...\WinDivert64.sys" on
  upgrade): installer/jdm.nsi now kills JDM + helpers and stops AND
  deletes the WinDivert service (with sleeps) BEFORE extracting;
  bulk copy uses SetOverwrite try so a still-locked file is skipped,
  never Abort/Retry/Ignore; WinDivert64.sys/WinDivert32.sys/
  WinDivert.dll install via InstallDriverFile macro: skip when the
  installed copy's SHA-256 already matches the staged official
  2.2.2 file, rename old aside (.old, Delete /REBOOTOK) when
  possible, else extract to .new + Rename /REBOOTOK (replacement on
  reboot, MUI reboot prompt). Uninstall stops/deletes the service
  with sleeps and Delete /REBOOTOK for driver files. Driver section
  recreates the service after install. NSIS Setup v0.6.18 built on
  Linux (makensis), package 185/190 extra 0. Real Windows upgrade
  over a running WinDivert service unverified; owner test owed.

## Mandatory Linux test before delivery (owner, 2026-12-30)

- "jora tali diye holeo" + "sob add kor": Wine64 + Xvfb + Playwright +
  xdotool + ImageMagick compare + CI workflow draft + test harness
  scripts/docs are part of the project (docs/TESTING.md).
- Before EVERY delivery run `scripts/linux-test.sh` on Linux: fmt,
  clippy -D warnings, Rust tests, extension tests/validate, Windows
  cross-build, package compare, NSIS installer, then
  `scripts/wine-smoke.sh` (JDM.exe under Wine+Xvfb, alive check,
  xdotool window title, ImageMagick screenshot/compare, startup.log).
- Report Wine result honestly: PASS/FAIL with screenshot/log path.
  Wine is not real Windows; owner Windows test remains final proof.
- v0.6.22 YouTube 403 fix: extension sends cookie/user-agent/referer/
  origin (cookies permission; allow-listed, bounded, Debug-redacted,
  session-only in app, never logged/persisted); engine probe is GET
  Range 0-0 (never HEAD), signed query preserved, extra headers bound
  to first origin; 403 retries fresh alternate format from the picker
  pool. Fixture tests in engine/msghost/spool/protocol.
- SSIM/pixel-diff (owner yes, 2026-12-30): tests/visual/compare.py
  (exact/similarity/diff %, MAE/RMSE, block SSIM, diff image) runs in
  wine-smoke + Linux CI; reference absent = self-test + honest
  "not measured", never a fake %.
