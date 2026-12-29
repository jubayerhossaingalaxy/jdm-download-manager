# 21 — Rust Code Quality Audit

Method: static reading + one reproduced panic (a copy of `percent_decode` was compiled with `rustc` in `/tmp` and panicked on the inputs below). `cargo build/test` results are in `28`. Line numbers are from the working tree (v0.6.7).

| Area | Finding | Severity / status | Evidence |
|---|---|---|---|
| Panic path | **BUG-CORE-01** — `percent_decode` slices `s[i+1..i+3]` after seeing `%` without checking that the next two bytes are ASCII hex; a `%` followed by a multi-byte character is not a char boundary → panic; with `panic = "abort"` the whole app dies. Reached from Add URL, clipboard prompt, import and Site Grabber (`file_name_from_url`). | **P1 CONFIRMED (reproduced)** | `crates/jdm-core/src/lib.rs:253–260`; callers `:250`, `win.rs:3314`. Inputs: `http://h/50%-£5.pdf`, `http://h/%日本語.zip`. The engine's copy (`jdm-engine/src/lib.rs:142–147`) checks hex digits first — port that guard. |
| Panic path | "Download complete" truncation slices at byte 60 for long multi-byte names | P2 CONFIRMED | `win/flow.rs:1131–1135` (BUG-FN-20) |
| Panic path | **BUG-CORE-02** — `end - start` underflow on a corrupt state file | P4 CONFIRMED | `jdm-engine/src/lib.rs:1770` |
| Panic path | `unwrap` sites in engine/media are guarded by `peek()`/length checks; `expect` only on the TLS provider invariant | OK | `media.rs:95,111,1556–1620`, `lib.rs:351` |
| Unsafe code | jdm-ui: 10 blocks / 191 `unsafe fn` declarations (Win32 wrappers); jdm-netmon 13 blocks (WinDivert FFI); jdm-engine 5; other crates 0. No `static mut`, no unsynchronised shared state (handles/brushes are `AtomicUsize`). | OK | counts by grep |
| Unsafe code | **BUG-NET-01** — `Address([u8;64])` passed to WinDivert with alignment 1 while the native struct starts with `INT64` | P3 POTENTIAL | `jdm-netmon/src/lib.rs:150,318` → add `#[repr(C, align(8))]` |
| Unsafe code | **SEC-06** — `WinDivert.dll` loaded by bare name, no signature check → a planted DLL next to a portable exe is executed | P3 CONFIRMED | `jdm-netmon/src/lib.rs:238–239` |
| Unsafe code | **BUG-UI-19** — hand-computed byte offsets for `NMTREEVIEW`/`TVITEMW`/`HDITEM`/`NMCUSTOMDRAW` instead of typed structs | P3 POTENTIAL | `win.rs:2125–2129, 2530–2548, 4977–5000, 5110` |
| Error handling | **BUG-ERR-01** — `let _ =` on results the user needs: settings writes (`set_setting`), terminal status persistence, "delete file" `remove_file`, resume-state save | P3 CONFIRMED | `win.rs:286,414,488,2926–3015,3306,4727`; `dialogs.rs:1221,3616,3804`; `engine lib.rs:1827,1859` |
| Error handling | **BUG-ERR-02** — lock poisoning swallowed at 56 sites (`if let Ok(..) = lock()`): a poisoned store/items mutex becomes a silent no-op (debug builds only; release aborts on panic) | P3 CONFIRMED | `win.rs`, `dialogs.rs` |
| Error handling | Store open failure exits silently | P2 CONFIRMED | `win.rs:592`, `main.rs:6` (BUG-FN-04) |
| Error handling | `message()` always information icon | P2 CONFIRMED | `win.rs:812–821` (BUG-FN-15) |
| Concurrency | **BUG-CON-01** — detached threads per download (up to 32 segment workers), grabber, probe; no join on exit; cancel checked between reads (up to the 30 s timeout) | P4 | `win.rs:2842,5181`; `engine lib.rs:891,1781` |
| Concurrency | Atomics all `Relaxed` — correct for flags read after `join()` | OK | — |
| Dead code | `set_status` no-op with 24 callers; `total_speed` unused; presets `error_dialog`/`tips`/`shutdown_countdown`/`duplicate_url` unreachable; IDs 130/138 unreachable; `Palette.accent/danger` unused in main window | P3 | BUG-UI-18, UI-10 |
| Duplication | Two `percent_decode` implementations (core panics, engine safe); two schedule models (`SchedulerSettings` vs `queue.main.*`); two fonts; two dialog styles | P2 | BUG-FN-22, UI-17 |
| Dependencies in code | `jdm-update`, `jdm-license`, `jdm-netmon` have no consumer | P1 (claims) | BUG-FN-12/13, FN-01 |
| Documentation | Code comments are honest about unproven parts (netmon header, `lib.rs:6–14`) | OK | — |

Score (source-level): ownership/borrowing OK · error handling WEAK (silent failures) · panics 2 reachable · unsafe acceptable except netmon alignment/DLL loading · maintainability WEAK (5,189-line `win.rs`, 4,421-line `dialogs.rs`).
