# 22 — Architecture Audit

| Aspect | Finding | Status |
|---|---|---|
| Crate layout | 9 crates: core (types, names), engine (HTTP/TLS/HLS/DASH/proxy), store (SQLite), ui (Win32 + pure logic), app (entry), msghost (native host), license, update, netmon | VERIFIED |
| Dependency direction | app → ui → {core, engine, store}; license → (none); update → license; netmon/msghost standalone. Clean, no cycles. | VERIFIED |
| Separation of concerns (ui) | Pure logic is split into Linux-testable modules (`settings`, `catalog`, `dialog_logic`, `props`, `grabber`); Windows code isolated in `win.rs` + `win/` (`cfg(windows)`) | VERIFIED (good) |
| God files | **BUG-ARCH-01** — `win.rs` 5,189 lines and `win/dialogs.rs` 4,421 lines mix layout, drawing, state, timers, command routing and business actions | P3 (maintainability) |
| State ownership | **BUG-ARCH-02** — `AppState` (Mutex per field) + ~40 `static Atomic*` handles/flags + `Mutex<Option<..>>` globals in dialogs; ownership is spread; a single `App` struct with typed sub-structs would localise it | P3 |
| Event architecture | **BUG-ARCH-03** — one `wnd_proc` + per-dialog procs; commands by integer id; no accelerator table; `on_command` is a 300-line match | P3 |
| Error propagation | `Result` in engine/store; UI converts most errors into `let _ =` or a message box | P2 (see 21) |
| Data flow | Extension → msghost → spool file → **(nothing)**; clipboard/WinDivert paths: clipboard works, WinDivert not wired | **P0 gap** (BUG-FN-01) |
| Feature wiring | license, update, netmon crates exist and are tested but unused by the app → product claims in `PRODUCT.md`/`AGENTS.md` exceed the binary | P1 (honesty) |
| Extensibility | New dialogs follow one pattern (`register_dialog_class` + `show_single` + `dialog_tail`); generic builder covers 37 dialogs | VERIFIED |
| Testability | **BUG-ARCH-05** — pure modules tested (181 tests); 10,791 Windows-only lines have no tests and no UI harness on Linux; `tests/visual` needs a Windows runner | P2 |
| Store schema | **BUG-ARCH-04** — 3 tables, parameterised SQL, WAL; **no migration mechanism** (`CREATE TABLE IF NOT EXISTS` only, no `user_version`) | P3 |
| Reproducibility | **BUG-ARCH-06** — `Cargo.lock` committed; no `rust-version`/`rust-toolchain` pin | P4 |

Strengths to keep: small dependency footprint, pure-logic split, honest comments, parameterised SQL, bounded native-messaging parser.
