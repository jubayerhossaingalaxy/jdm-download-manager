# 02 — Requirements Inventory (JDM v0.6.7)

Requirements are taken from the project's own documents (`PRODUCT.md`,
`DESIGN.md`, `AGENTS.md`, `docs/jdm-window-inventory.md`,
`docs/jdm-installer-design.md`, `docs/jdm-licensing-design.md`). No user
research exists in the repository, so personas/interview findings are
**not** listed: they would be invented. Status column = audit result
(source-level unless noted); details and evidence are in the audit files
named in the last column.

Legend: VERIFIED / CONFIRMED (met, evidence) · PARTIAL (met in part) ·
FAILED (not met) · POTENTIAL (likely defect, needs a Windows run) ·
UNVERIFIED (cannot be checked here) · NOT RUN · N/A. "VERIFIED (code)" means the
code path exists and builds — it is not a runtime claim.

## 2.1 Functional requirements

| ID | Requirement | Source | Status | Evidence / audit file |
|---|---|---|---|---|
| FR-01 | Add a download from a URL (File Info dialog, category, save path, description) | inventory #19 | VERIFIED (code path) | `win/flow.rs` `show_file_info` → `add_download_with` |
| FR-02 | Segmented download with resume, probe first | PRODUCT "Fast the honest way" | VERIFIED (104 engine tests) | `28_TEST_RESULTS.md` |
| FR-03 | Download status dialog with progress, segments, connections, pause/cancel | inventory #35–37 | VERIFIED (code) / UNVERIFIED (rendering) | `04`, `07` |
| FR-04 | Duplicate link handling (ask / numbered / overwrite / resume) | inventory #29 | VERIFIED (code + setting) | `win.rs` `add_download_with` |
| FR-05 | File-exists decision (overwrite / rename / resume) | inventory #28 | VERIFIED (code) | `catalog::file_exists` |
| FR-06 | Queue start/stop, parallel limit, scheduler (days, start/stop) | inventory #79–90 | VERIFIED (code) | `win/dialogs.rs` scheduler |
| FR-07 | Categories with per-category folders; new/rename category | inventory #6–9 | VERIFIED (code) | `props.rs`, dialogs |
| FR-08 | Site grabber (setup, filters, results, download selection) | inventory #107–110 | VERIFIED (logic tests) / UNVERIFIED (UI) | `grabber.rs`, `show_grabber` |
| FR-09 | Batch download, import/export lists, clipboard batch | inventory #21–24 | VERIFIED (code) | `win.rs` `dlg_add_batch` etc. |
| FR-10 | Browser extension capture + native messaging host | PRODUCT "Capture everywhere" | VERIFIED (protocol tests) / UNVERIFIED (real browser) | `extension/`, `jdm-msghost` |
| FR-11 | WinDivert capture of downloads outside the browser | PRODUCT | UNVERIFIED (needs Windows + driver) | `jdm-netmon` |
| FR-12 | Tray icon, tooltip, balloon notifications, tray menu | DESIGN layout | VERIFIED (code) / UNVERIFIED (runtime) | `win.rs` tray |
| FR-13 | Registration with own serial algorithm | PRODUCT, licensing design | **PARTIAL** — UI checks the key *format* only; `jdm_license::verify_serial` is not called | `20_FUNCTIONAL_BUG_REPORT.md` BUG-FN-12 |
| FR-14 | Auto-update | PRODUCT | **PARTIAL** — `jdm-update` crate exists; UI opens the releases page, no in-app download/verify | BUG-FN-13 |
| FR-15 | Dark mode / themes (5) | PRODUCT | VERIFIED (code) / UNVERIFIED (rendering) | `settings.rs` palettes |
| FR-16 | HTML help (own words) | PRODUCT | PARTIAL — 4 pages vs the planned topics | `18_CONTENT_AND_UX_WRITING_AUDIT.md` |
| FR-17 | Installer: Inno Setup wizard, admin once | PRODUCT, installer design | NOT RUN (ISCC unavailable); script reviewed | `25_INSTALLATION_AND_LIFECYCLE_AUDIT.md` |
| FR-18 | Languages: English + Bangla | resources | PARTIAL — language files exist; main-window strings are hardcoded English | BUG-FN-11 |
| FR-19 | Video download panel / quality picker in the browser | inventory #91–94 | **PARTIAL** — in-app pickers for quality / tracks / subtitles exist (generic dialogs); the browser side shows only an overlay button "Download with JDM", no video panel | BUG-UI-12; `04_APPLICATION_INVENTORY.md` SCR-002 |
| FR-20 | Single running instance | implied by tray app | **FAILED** — no guard | BUG-FN-05 |

## 2.2 Non-functional requirements

| ID | Requirement | Source | Status | Evidence |
|---|---|---|---|---|
| NFR-01 | Tests pass, clippy `-D warnings` clean (Linux + Windows), cross-build | PRODUCT quality bar | VERIFIED | baseline in `AUDIT_MANIFEST.md` |
| NFR-02 | No overlap / clipping / misalignment / tofu; nothing clipped | PRODUCT, AGENTS | UNVERIFIED (no Windows screenshot) — layout simulation only | `27_VISUAL_VERIFICATION.md` |
| NFR-03 | Every control works or is visibly disabled with a reason | PRODUCT | **FAILED** — 5 dead controls and greyed items without a reason (BUG-FN-10) | `12_COMPONENT_AUDIT.md` |
| NFR-04 | Keyboard and screen-reader paths (focus order, shortcuts, UIA labels) | DESIGN rules | **FAILED** — no UI Automation, no accessible names; keyboard limited to Ctrl+N, Ctrl+F, F3, Del | `15_ACCESSIBILITY_AUDIT.md` |
| NFR-05 | DPI-scaled, compact rows, nothing clipped at any DPI | DESIGN tokens | **FAILED** — process is not DPI-aware (Windows bitmap-stretches the window) | BUG-UI-01 |
| NFR-06 | Responsive: window fits the work area; columns hide at small widths | DESIGN rules | **FAILED** — no minimum window size; columns can be hidden only by hand (Column chooser), never automatically | BUG-FN-23 |
| NFR-07 | Native/light: low dependency, small size | PRODUCT | VERIFIED — 4 third-party crates (rustls, webpki-roots, rusqlite, windows) + windivert FFI; JDM.exe 4.2 MB | `24_SECURITY_AND_DEPENDENCY_AUDIT.md` |
| NFR-08 | Honest failure: errors visible to the user | AGENTS | **FAILED** for startup (error printed to a non-existent console) | BUG-FN-04 |
| NFR-09 | No secrets/credentials/URLs/cookies in logs | AGENTS | VERIFIED at source level (one `eprintln!` in `main.rs`; no URL logging found) | `24` |
| NFR-10 | Clean-room: no IDM strings/icons/bitmaps/help text | AGENTS | VERIFIED at source level for the audited files (own words; dialog *layouts* follow the reference) | `18` |
| NFR-11 | User data preserved on upgrade/uninstall | installer design | UNVERIFIED (installer not built/run) | `25` |
| NFR-12 | Startup / idle CPU / memory within reason | implicit | **POTENTIAL** — the table is rebuilt every 500 ms (delete + reinsert all rows) | `23_PERFORMANCE_AND_BENCHMARK_AUDIT.md` |
| NFR-13 | Bangla and mixed-script text renders correctly | DESIGN font token | UNVERIFIED — GDI `DrawTextW` without DirectWrite; needs a Windows screenshot | `10_TYPOGRAPHY_AND_COLOR_AUDIT.md` |
| NFR-14 | Reproducible build (pinned deps) | AGENTS | VERIFIED — `Cargo.lock` committed; toolchain not pinned (`rust-version` absent) | `24` |

## 2.3 UI / UX requirements (from the owner's instructions)

| ID | Requirement | Status |
|---|---|---|
| UX-01 | Main window 100% like the owner's IDM screenshots (dark + light) | PARTIAL — layout measured and implemented; pixel match UNVERIFIED on Windows |
| UX-02 | Everything shown in the two reference recordings reproduced same-to-same | PARTIAL — dialogs/menus implemented from frame measurements (v0.6.7); runtime UNVERIFIED; items with no JDM feature are omitted or greyed (see `04`) |
| UX-03 | Controls must actually work | **FAILED** — the exceptions (dead/disabled controls) are listed in `12` and `20` (BUG-FN-10) |
| UX-04 | Reply/report style: Bangla, Verified / Not verified separated | VERIFIED — followed in this audit |

## 2.5 Requirements that are not applicable (with reason)

| Item | Reason |
|---|---|
| Personas, JTBD, interview findings | no user research artefacts in the repository — not invented |
| Mobile / touch targets | desktop mouse/keyboard application |
| Motion / animation specification | native Win32 controls; the only animation is the progress bar and tray icon; see `16` |
| macOS / Linux accessibility APIs | Windows-only application |
