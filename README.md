# Jubayer Download Manager (JDM)

Clean-room, IDM-feel native download manager for Windows.
Developed by Jubayer Hossain. Own code, own icon, own words — no IDM/MDM
code or assets (MDM is GPL-3.0 reference for method/ideas only, never copied).

## Status: Phase 1 v0.1.0

- Rust workspace: `jdm-core` (types/categories/queue/scheduler logic),
  `jdm-engine` (HTTP probe, Range-proven segmented parallel download,
  sparse/direct offset write, resume state, speed meter),
  `jdm-store` (SQLite via rusqlite bundled), `jdm-ui` (native Win32
  window: menu, toolbar, category list, download table, status bar),
  `jdm-app` (JDM.exe, GUI subsystem, no console).
- Honest limits v0.1: plain `http://` only (https/rustls, HTTP/2, HTTP/3
  are later phases); Win32 controls/GDI rendering (Direct2D later);
  Scheduler/Grabber/Options dialogs are placeholders with honest messages;
  no browser extension / WinDivert yet.
- Tests: local Range-server integration tests; Windows CI runs tests,
  clippy, release build, coverage report, and screenshot visual regression.

See `AGENTS.md` (rulebook), `ROADMAP.md`, `docs/clean-room-engine-spec.md`.
