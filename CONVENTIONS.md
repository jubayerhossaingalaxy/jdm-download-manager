# CONVENTIONS.md — JDM code and doc conventions

Applies to all code and docs under `~/workspace/jdm-download-manager/`.
`AGENTS.md` holds the rules; this file holds the habits.

## Code

- Rust, edition and toolchain pinned in the workspace manifest once code
  exists; `cargo fmt` clean, `cargo clippy --all-targets -- -D warnings`
  clean on Linux and Windows targets before any delivery claim.
- Dependencies stay few and named: `windows` crate for Win32/Direct2D/
  DirectWrite, rustls for TLS, SQLite for state, serde for config.
  Adding a dependency needs a reason written in the commit/report.
- Unsafe is confined to small, named FFI modules (Win32, WinDivert,
  COM/native messaging) with a safe wrapper around each. Engine logic
  is safe Rust and unit-testable without Windows.
- Engine knows nothing of UI; UI consumes engine events. Timer-tick
  state machine (about 250 ms) drives progress, speed (EMA), ETA, and
  scheduler checks — one rhythm, no scattered timers.
- Downloads: probe first (HEAD, then Range 0-0), split only when Range
  is proven, cap connections by user setting (default restrained, max
  32), split the largest remaining segment, replace stalled/slow
  connections, write segments directly at final offsets in a sparse
  file. No temp-chunk assembly, no 99% freeze.
- State in one SQLite database (WAL), batched flushes; secrets via
  DPAPI, never plain text. Registry only where Windows requires it
  (native messaging, autostart, shell extension).
- Errors are states, not panics: named error kinds, backoff, honest
  status text. No silent failure; every failure tells the user what
  happened and what still works.
- File names follow the IDM style with `jdm` instead of `idm`
  (`JDM.exe`, `JDMMsgHost.exe`, `jdmbrbtn64.dll`, …) per the full tree.

## Docs

- Bengali table style for lists: `Tool | কাজ | Free` with ✅/❌.
- Study/spec docs label facts ✅ Observed / 🔍 Inference / 🦀 Our design.
- Runtime-log analysis generalises paths and omits personal values
  (URLs, cookies, IPs, filenames, license data) — always.
- The full colorful tree in `docs/JDM-FULL-TREE-COLOR.txt` is the single
  source; the other tree files mirror it. Change all of them together.
- Guidance files (`AGENTS.md`, `CLAUDE.md`, this file, `DESIGN.md`,
  `REVIEW.md`) are ours, in our words. When a rule changes, update the
  rulebook first, then the short files.

## Commits and releases

- One change, one reason, proof attached (test output, screenshot, or
  log summary). Version stated in every delivery message because
  installer filenames do not change.
- Release checklist: tests, clippy zero warnings, Windows build,
  installer + portable produced, size noted, Verified / Not verified
  written, owner test requested with exact steps.
