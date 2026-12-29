# AGENTS.md — Jubayer Download Manager (JDM)

Guidance for any AI agent or automated assistant working in this folder.
Read this file first, then `docs/clean-room-engine-spec.md` and
`docs/study-completeness-audit.md` before changing anything.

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

- Clean-room study study-01–41 is done; audit and spec in `docs/`.
- v0.6.9 restored in-repo UI/app from v0.6.7 (owner: keep light and dark, delete rest); only Dark Classic + Light Classic themes remain, accent variants deleted, old ui.theme values migrate by brightness, View > Theme + Dark Mode toggle. v0.6.8 owner-supplied UI binary: archive JDM-portable-v0.6.6.zip contained no source (JDM.exe/jdm-msghost.exe/jdm.ico/README only); binary vendored at vendor/owner-ui-v0.6.6 with SHA-256 provenance, previous crates/jdm-ui + crates/jdm-app deleted per owner instruction, v0.6.7 Configuration dialog superseded/not carried unless in supplied binary. Portable v0.6.8 packages supplied UI as-is. Earlier v0.6.7 Configuration dialog rebuilt to owner screenshot (two-row 9 tabs, General Browser/System Integration checklist/Add browser/Keys/Edit/Edit, OK+Help, dark/light palettes, persisted capture/custom-browser/context-menu/panel settings; 181 tests, portable v0.6.7). v0.6.6 install-layout package: scripts/package-install-layout.py stages dist/install-layout/JDM matching docs/JDM-FULL-TREE-COLOR.txt 186/190 files (missing only Uninstall.exe=Inno-created, WinDivert.cat/.inf/ARM64.sys not in official WinDivert 2.2.2-A), component DLLs from crates/jdm-components, portable zip 19MB. Phase 6 v0.6.1 built (owner screenshot fixes: distinct Stop Queue ID/label, custom dark menu strip + custom-drawn table header, dim custom grid + 20px rows, own category tree icons, wider Status column; light mode kept). v0.6.0 built (main UI rebuilt to owner dark+light reference: dark default, menu Tasks/File/Downloads/View/Help/Registration, 11 owner-drawn icon+label toolbar buttons, nested Categories tree, measured columns, Tip of the Day; 180 tests). Phase 5 v0.5.1 built (owner screenshot fixes: complete=100%/size from downloaded, segment grid, filename sanitize/.bin, first-run HKCU native-host registration Chrome/Edge/Firefox with stable extension ID, popup wrap; 180 tests, portable v0.5.1). Earlier v0.5.0 built locally 2026-12-29: PAC proxy evaluator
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
