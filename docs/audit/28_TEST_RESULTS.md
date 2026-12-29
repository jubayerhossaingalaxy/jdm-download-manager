# 28 — Test Results (baseline, Linux sandbox)

Environment: rustc 1.101.0 (2026-12-22) · cargo 1.101.0 · Linux x86_64 · target `x86_64-pc-windows-gnu` via cargo-zigbuild 0.25.1 / Zig 0.17.1 (CC wrapper for clippy).

| Test | Command | Exit | Result | Status |
|---|---|---|---|---|
| Format | `cargo fmt --all -- --check` | 0 | clean | VERIFIED |
| Lint Linux | `cargo clippy --workspace --all-targets -- -D warnings` | 0 | 0 warnings | VERIFIED |
| Lint Windows target | `cargo clippy --target x86_64-pc-windows-gnu -p jdm-ui -- -D warnings` | 0 | 0 warnings (win.rs, dialogs.rs, flow.rs linted) | VERIFIED |
| Build debug Windows | `cargo zigbuild --target x86_64-pc-windows-gnu -p jdm-ui` | 0 | ok | VERIFIED |
| Build release Windows | `cargo zigbuild --release --target x86_64-pc-windows-gnu -p jdm-app -p jdm-msghost` | 0 | JDM.exe 4,227,072 B · jdm-msghost.exe 446,464 B | VERIFIED |
| Unit tests | `cargo test --workspace` | 0 | jdm-core 17 · jdm-engine 104 · jdm-ui 32 · jdm-store 5 · jdm-license 8 · jdm-update 3 · jdm-netmon 6 · jdm-msghost 6 = **181 passed, 0 failed, 0 ignored** | VERIFIED |
| Extension protocol tests | `node extension/tests/protocol.test.mjs` (5 tests) | — | NOT RUN in this audit | NOT RUN |
| Integration tests (UI) | — | — | none exist | N/A — Windows UI not testable on Linux |
| E2E / visual / accessibility / performance | — | — | — | NOT RUN |
| Security scan | `cargo audit` / `cargo deny` | — | tools not installed | NOT RUN |
| Coverage | `scripts/coverage.sh` | — | NOT RUN this audit (earlier phase reported 97.67 % for core/engine/store) | NOT RUN |

Not testable on Linux: `win.rs`, `win/dialogs.rs`, `win/flow.rs` (10,791 lines, `cfg(windows)`) — no test targets. Recommendation: keep pure logic out of `win*` files (as `dialog_logic.rs` does) and add a Windows CI job that at least opens every dialog (`tests/visual`).
