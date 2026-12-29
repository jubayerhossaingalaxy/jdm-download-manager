# CLAUDE.md — JDM session guide

Start every session here. `AGENTS.md` is the rulebook; this file is the
short route through it. If the two ever disagree, `AGENTS.md` wins and
this file gets fixed.

## First five minutes

1. Read `AGENTS.md`.
2. Read `docs/study-completeness-audit.md` for what is proven, what is
   inference, and what is still unknown — with the weighted numbers.
3. Read `docs/clean-room-engine-spec.md` for the engine design we are
   building toward, `docs/JDM-FULL-TREE-COLOR.txt` for the install
   folder shape, and `docs/jdm-architecture-tree.txt` for the modern
   modular project architecture (crates, extension, installer,
   resources, tests). For any UI work also read
   `docs/jdm-ui-ci-test-plan.md` — the visual regression plan: CI
   screenshots JDM only, side-by-side against the owner's reference,
   pixel-diff / similarity percent reported.
4. Check what already exists in this folder before creating anything.
   Study docs study-01–41 are evidence; do not redo them.
5. Confirm the owner's current instruction. Study-first was his order;
   building starts only on his go-ahead.

## Non-negotiables in one breath

Clean-room only: behaviour and logic may be learned, IDM code/assets/
serial algorithm may never be copied or reversed. Own Rust code, own
icon, own licensing. No Slint/egui/webview/yt-dlp/ffmpeg/torrent.
WinDivert mandatory. Range probe decides splitting; sparse-file write
instead of end-of-download assembly; SQLite state instead of scattered
registry/chunk logs; extension capture first, driver second.

## Working rhythm

- Small, verifiable steps. After each milestone, tell the owner in
  Bangla, step by step, in simple words — he should not have to ask.
- Visible change ⇒ screenshot proof. Behaviour change ⇒ test or log
  proof. Every report ends with Verified / Not verified.
- Bug report from the owner ⇒ fix that first, list before/fixed, ship a
  new installer with the version stated. No unrelated redesign.
- Lists as `Tool | কাজ | Free` tables; folder trees full and colorful,
  pasted whole, Languages and Toolbar included.
- When unsure what a short Banglish message means, ask one short
  question instead of guessing a redesign. "hoinai" means rejected.

## Environment notes

- Linux VM; Rust via `~/.cargo/bin`, Windows target
  `x86_64-pc-windows-gnu`, zig for cross-linking, Inno Setup for the
  installer design (compile step may need a Windows/Wine route — verify
  before promising an installer build route).
- The owner tests on Windows 10. His result outranks any local claim.
- Reference clones (e.g. Mister Download Manager) are read-only study
  material: read their guidance files, never run or copy their code
  into JDM. JDM guidance files are written in our own words.
