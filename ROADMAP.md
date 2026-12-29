# ROADMAP.md — Jubayer Download Manager (JDM)

Where JDM stands and what comes next. Working rules live in
`AGENTS.md`; the engine spec is `docs/clean-room-engine-spec.md` and
the evidence audit is `docs/study-completeness-audit.md`.

## Done

| Phase | State |
|---|---|
| Clean-room study | Static study-01–14 (Ghidra, radare2, PE/dependency analysis, free/Linux tools) and runtime study-15–41 from the owner's own Process Monitor logs — complete |
| Key findings | Range/resume support is the main split condition, not file size; assembly costs ~1.8–2.7× disk writes; HLS segment queues; extension → native-messaging capture |
| Design docs | Full colorful install tree, engine spec, installer design (Inno Setup), licensing design, UI flow spec |
| AI guidance files | `AGENTS.md` rulebook plus per-tool pointers (CLAUDE, GEMINI, QWEN, Cursor, Aider) and CONVENTIONS/DESIGN/REVIEW |

## Current state (2026-12-29, Phase 1 v0.1.0 built locally)

- Rust workspace crates jdm-core / jdm-engine / jdm-store / jdm-ui / jdm-app.
- Engine: HTTP probe (HEAD + 1-byte Range proof), segmented parallel
  download (default 8, max 32), sparse/direct offset write, .jdmstate
  resume, single-stream + chunked fallback, speed meter. http only in v0.1.
- Store: SQLite (rusqlite bundled). UI: native Win32 main window
  (menu/toolbar/category list/download table/status bar) + Add URL dialog;
  Scheduler/Grabber/Options are honest placeholders. Direct2D later.
- Verified locally: 24 unit/integration tests (local Range server),
  clippy -D warnings clean (Linux), Windows x86_64 GUI exe cross-built
  with cargo-zigbuild (dist/JDM.exe, portable zip). Not verified: real
  Windows runtime (owner test + CI windows runner pending), https,
  pixel similarity vs reference (no owner reference screenshot yet).
- GitHub private repo + Windows CI (tests/clippy/coverage/screenshot
  visual regression): see .github/workflows/ci.yml. CI once per milestone.

## Next, in order

1. **v0.1 core** — Rust engine: Range probe, dynamic segmentation
   (default restrained, max 32 connections), sparse-file direct write,
   SQLite resume state, queue. Win32/Direct2D main window with toolbar,
   categories, and download list. Inno Setup installer `.exe` for the
   owner's Windows test.
2. **Browser capture** — MV3 extension (Chrome/Edge) + Firefox package,
   native messaging host, video download button, clipboard monitor.
3. **WinDivert integration** — mandatory signed driver, honest failure
   mode that keeps extension + clipboard capture working.
4. **Scheduler and grabber** — queues, timed starts, shutdown option,
   site grabber with filters.
5. **HLS/DASH** — manifest parsing and ordered segment queue.
6. **Polish** — dark mode, toast notifications, auto-update, HTML help,
   languages, ARM64 build, signing.

## Still unproven until build + owner Windows test

- Scheduler/queue edge cases.
- HLS audio/video separate-track handling.
- Exact connection ramp inside the cap.
- WinDivert reliability on the owner's machine.
- Native-messaging host behaviour in the capture moment.

## Not planned

- Plugin system — the owner rejected it on 2026-12-29 because IDM has
  none; the modular crate architecture
  (`docs/jdm-architecture-tree.txt`) is the extensibility story instead.
- Torrent, yt-dlp, ffmpeg, webview UI, IE integration, own kernel
  driver, or any IDM code/asset/serial reuse — clean-room always.
