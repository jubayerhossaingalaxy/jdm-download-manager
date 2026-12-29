# 01 — Project Discovery (JDM v0.6.7)

সব তথ্য সরাসরি repository থেকে পড়ে নেওয়া (CONFIGURATION/SOURCE EVIDENCE)।

## 1.1 Identity

| Item | Value | Source |
|---|---|---|
| Name | Jubayer Download Manager (JDM) | `Cargo.toml`, `PRODUCT.md` |
| Version | 0.6.7 | `Cargo.toml` (`[workspace.package] version`) |
| License | `LicenseRef-Proprietary` (workspace) | `Cargo.toml` |
| Purpose | Clean-room, IDM-feel native Windows download manager; own code, icons and words | `PRODUCT.md`, `AGENTS.md` |
| First tester | Owner on Windows 10; no automated Windows run yet | `PRODUCT.md`, `AGENTS.md` |

## 1.2 Technology (from source, not assumed)

| Layer | What the code uses | Evidence |
|---|---|---|
| Language / edition | Rust, edition 2021, no `rust-version` pin | `Cargo.toml:7` |
| Toolchain used here | rustc 1.101.0 / cargo 1.101.0 | `rustc --version` |
| Workspace | 9 crates, resolver 2 | `Cargo.toml` `[workspace.members]` |
| UI framework | **None** — raw Win32 via the `windows` crate 0.58 (`Win32_UI_WindowsAndMessaging`, `Controls`, `Gdi`, `Shell`); no Slint/egui/webview | `crates/jdm-ui/Cargo.toml`, `src/win.rs` |
| Rendering | GDI (`DrawTextW`, `FillRect`, `FrameRect`, `Polygon`) for the main window, menus, toolbar and most dialogs; Direct2D **only** for the progress bar (`paint_bar_d2d`) with a GDI fallback; DirectWrite **not used** | `win.rs`, `win/dialogs.rs` |
| Windowing | `CreateWindowExW` top-level windows; dialogs are modeless overlapped windows created by `show_single` (single instance per dialog); modal loops only in `win/flow.rs` | `win.rs:321`, `win/dialogs.rs` (`show_single`), `win/flow.rs` |
| Layout system | Absolute pixel coordinates, constants per window; no layout engine, no anchors; no `WM_GETMINMAXINFO` | `win.rs`, `dialogs.rs` |
| Styling / theming | Palettes in `settings.rs` (`Palette::for_theme`, 5 themes); `apply_theme()` recolours controls; light dialogs ignore the theme | `settings.rs:155–180`, `win.rs` `apply_theme` |
| Typography | Main window + light dialogs: system menu font (`SPI_GETNONCLIENTMETRICS.lfMenuFont`, Segoe UI 9); older dialogs: `DEFAULT_GUI_FONT` (Tahoma 8) | `win.rs` `ui_font`, `set_font` |
| Asset pipeline | Own SVG icons (`scripts/draw-icons.py`) → BGRA bitmaps (`scripts/render-icons.py`) → `include_bytes!`; app icon from `resources/jdm-256.png` via `CreateIconFromResourceEx` | `win.rs` `app_icon`, `scripts/` |
| State | `AppState` with `Mutex` fields (items, live progress, settings, scheduler, store); `static Atomic*` for window handles | `win.rs` `state()` |
| Persistence | SQLite via `rusqlite` 0.32 (bundled) — `jdm-store` | `crates/jdm-store` |
| Networking | Own HTTP client in `jdm-engine` on `rustls` 0.23 (ring) + `webpki-roots`; HTTP/2, HTTP/3, PAC proxy evaluator, HLS/DASH in `media.rs` | `crates/jdm-engine/Cargo.toml`, `src/` |
| Browser integration | MV3 extension (`extension/chrome-edge`, `firefox`) + native messaging host `jdm-msghost.exe` | `extension/`, `crates/jdm-msghost` |
| Driver | WinDivert via `jdm-netmon` | `crates/jdm-netmon` |
| Installer | Inno Setup script `installer/jdm.iss` (+ `build.ps1`); not compiled in this environment | `installer/` |
| Update | `jdm-update` (manifest + signature check) — not wired to a live manifest in the UI | `crates/jdm-update` |
| Licensing | `jdm-license` (own algorithm; secret supplied by the app); UI currently checks the key **format only** | `crates/jdm-license`, `win/dialogs.rs` registration |
| Build profile | release: `opt-level 3`, thin LTO, 1 CGU, strip, `panic = "abort"` | `Cargo.toml` `[profile.release]` |
| DPI awareness | **Not declared** (no `SetProcessDpiAwareness`, no manifest `dpiAware`, no build script) | grep over `crates/` (0 hits) |
| Accessibility APIs | **None** (no UI Automation / `WM_GETOBJECT` / accessible names) | grep (0 hits) |
| Single instance | **No guard** (no `CreateMutexW`; second launch would start a second process) | grep (0 hits) |
| Entry point | `crates/jdm-app/src/main.rs` — `windows_subsystem = "windows"`, `jdm_ui::run()`; on error prints to a console that does not exist and exits 1 | `main.rs` |

## 1.3 Repository map (line counts, `wc -l`)

| Crate / path | Lines (src) | Role |
|---|---:|---|
| `crates/jdm-ui/src/win.rs` | 5,189 | main window, menus, tray, table, tree, toolbar, drop target |
| `crates/jdm-ui/src/win/dialogs.rs` | 4,421 | Configuration, Scheduler, Registration, About, Download status, Quick Update, queue/category/grabber/generic dialogs |
| `crates/jdm-ui/src/win/flow.rs` | 1,181 | Download File Info, Duplicate, Tip of the Day, Download complete |
| `crates/jdm-ui/src/catalog.rs` + `dialog_logic.rs` | 1,426 + 1,399 | catalog of generic dialogs and their pure logic (tested on Linux) |
| `crates/jdm-ui/src/settings.rs`, `props.rs`, `grabber.rs`, `engine_adapter.rs` | 757 / 361 / 367 / 225 | settings model, category/queue properties, grabber logic, engine bridge |
| `crates/jdm-engine/src` | ~9,100 (`lib.rs` 4,444, `sysproxy.rs` 3,629, `media.rs` 3,141, `http2.rs` 1,493) | download engine |
| `crates/jdm-core`, `jdm-store`, `jdm-license`, `jdm-update`, `jdm-netmon`, `jdm-msghost` | 655 / 314 / 817 / 456 / 806 / 926 | core types, SQLite, licensing, update, driver, native host |
| `extension/` | — | MV3 popup/content/service worker, protocol, native-host manifests |
| `installer/`, `resources/` (help 4 pages, 3 language files, toolbar, icons), `docs/` (63 files incl. 42 study notes), `scripts/`, `tests/visual` | — | packaging, assets, design docs, tooling |

Total Rust: **32,074 lines** (`wc -l crates/*/src/*.rs crates/*/src/**/*.rs`).

## 1.4 Tests present (count of `#[test]`)

| Crate | Tests | Testable on Linux |
|---|---:|---|
| jdm-core | 17 | yes |
| jdm-engine | 104 | yes (local HTTP/TLS test servers) |
| jdm-ui | 32 | yes — only the pure modules (`settings`, `catalog`, `dialog_logic`, `grabber`, `props`); **`win.rs` / `win/*.rs` have no tests** (compiled only for Windows) |
| jdm-store | 5 | yes |
| jdm-license | 8 | yes |
| jdm-update | 3 | yes |
| jdm-netmon | 6 | yes (parsing only) |
| jdm-msghost | 6 | yes |
| **Total** | **181** | |

## 1.5 Documents that define intent

| Document | Role | Notes for the audit |
|---|---|---|
| `AGENTS.md` | working rules, clean-room boundary, evidence policy | current-state section already at v0.6.7 |
| `PRODUCT.md` | product promises and quality bar | every control works or is visibly disabled; honest Verified / Not verified |
| `DESIGN.md` | tokens and UI rules | mentions a status bar (removed by owner decision), DirectWrite shaping (not used), UIA labels (absent), DPI-scaled rows (no DPI awareness) → see finding DOC-01 |
| `docs/jdm-window-inventory.md` | planned inventory: 46 windows / 110 sub-dialogs | used as the requirement baseline in `03_REQUIREMENT_TRACEABILITY_MATRIX.md` |
| `docs/jdm-ui-measurements-v0.6.6.md` | pixel measurements vs the owner's references | evidence for the main-window layout |
| `docs/jdm-ui-ci-test-plan.md` | Windows CI screenshot plan | CI workflow exists (`docs/ci/ci.yml`) but is not active on GitHub |
| `docs/jdm-licensing-design.md`, `jdm-installer-design.md` | licensing and installer designs | compared with the implementation in `25_INSTALLATION_AND_LIFECYCLE_AUDIT.md` |

## 1.6 Git state (preserved, not modified in Stage A)

```
branch main @ 3904e4c  (uncommitted owner work: 104 paths)
 M AGENTS.md  Cargo.lock  Cargo.toml  crates/jdm-ui/Cargo.toml
 M crates/jdm-ui/src/settings.rs  crates/jdm-ui/src/win.rs  crates/jdm-ui/src/win/dialogs.rs
?? crates/jdm-ui/src/win/flow.rs  docs/jdm-ui-measurements-v0.6.6.md  scripts/draw-icons.py  scripts/preview_layout.py
 M resources/icons/* (own icon regeneration)   M scripts/render-icons.py
```

No commit, push, reset or clean was performed.
