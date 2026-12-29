# 29 — Change Impact and Rollback Plan (for Stage B)

Stage A changed **no source file**; only this `docs/audit/` folder was
added. The plan below governs Stage B.

## 29.1 Safety rules for Stage B

| Rule | How |
|---|---|
| Preserve owner work | all v0.6.6/v0.6.7 changes are uncommitted in the working tree; Stage B edits continue on top of them — no `git reset/clean/checkout --` |
| One writer per file | `win.rs`, `win/dialogs.rs`, `win/flow.rs`, `settings.rs`, `catalog.rs` are edited by one unit at a time |
| Small units | each roadmap item (R1…Rn in `30_IMPLEMENTATION_ROADMAP.md`) is one commit-sized change: implement → fmt → clippy (Linux + Windows target) → test → cross-build |
| Backup before risky units | copy the touched files to `docs/audit/.backup/<unit>/` (outside git) before editing; delete after the unit is verified |
| No data migration without a plan | settings keys are added, never renamed; unknown keys are ignored by `from_lookup` (backwards compatible) |
| Evidence per unit | command output pasted into `31_FIX_CHANGELOG.md` with exit codes |

## 29.2 Impact analysis per roadmap item

| Item | Files | Affected screens | Regression risk | Data risk | Rollback |
|---|---|---|---|---|---|
| R0 Browser capture delivery (spool consumer) | `win.rs` (`on_timer`, new `spool.rs` parser module) | main window list | low — new code path; validate every field before adding | none (spool files are deleted only after a successful add) | remove the module + timer call |
| R1 Table refresh without rebuild (selection/scroll kept, no flicker) | `win.rs` (`refresh_table`, `on_timer`) | main window | medium — row indices used by `selected_download_id` must stay consistent with `visible_items()` | none | restore backup of `win.rs` |
| R2 Startup error message box + single instance | `jdm-app/src/main.rs`, `win.rs` (`run`) | startup | low | none | restore 2 files |
| R3 DPI awareness (per-monitor v2) + scale all pixel constants | `win.rs`, `win/dialogs.rs`, `win/flow.rs` (a `scale()` helper), manifest/build script | every window | **high** — every absolute coordinate changes meaning | none | restore backups; keep the helper behind a constant so the old behaviour is one edit away |
| R4 Minimum window size + automatic column hiding | `win.rs` (`WM_GETMINMAXINFO`, `WM_SIZE`) | main window | low | none | restore `win.rs` |
| R5 Keyboard focus order, Esc/Enter, accessible names (`WM_SETTEXT`-based names exist; add UIA `UiaReturnRawElementProvider` only if feasible, otherwise document) | `win.rs`, `dialogs.rs`, `flow.rs` | all dialogs | medium | none | restore backups |
| R6 Registration calls `jdm_license::verify_serial` (secret supplied by the app at build time, never printed) | `jdm-ui` (dependency on `jdm-license`), `dialogs.rs`, build script | Registration, About | medium | stores only the fingerprint (unchanged) | remove dependency line + restore `dialogs.rs` |
| R7 Wire the update dialog to `jdm-update` manifest check with signature verification | `jdm-ui` (dependency on `jdm-update`), `dialogs.rs` Quick Update | Quick Update | medium | none | restore |
| R8 Dead / greyed controls: make each work or show a reason tooltip | `win.rs` menus, `dialogs.rs` | menus, scheduler | low | none | restore |
| R9 Language files applied to the UI (main window + dialogs) | new `i18n.rs`, all UI files | every window | high (text widths change) | none | restore |
| R10 Exe icon + version resource, installer texts/pages | `jdm-app` build script (`winresource`/`.rc`), `installer/jdm.iss` | Explorer, installer | low | none | remove build script |
| R11 Documentation consistency (DESIGN.md status bar / DirectWrite / UIA lines) | `DESIGN.md` | docs | none | none | restore |
| R12 Optional extension / category work | `extension/*`, `dialogs.rs` | extension popup | low | none | restore |
| R13 Code health | `win.rs`, `dialogs.rs`, `engine lib.rs`, `jdm-core`, `jdm-store`, CI yaml | all (behaviour unchanged) | medium (exit path, lock handling) | schema: only additive migrations, old files must keep opening | restore backups; keep `user_version` 0 compatible |

## 29.3 Rollback procedure (any unit)

1. Stop editing; note the unit id in `31_FIX_CHANGELOG.md` as NOT FIXED.
2. Copy the files from `docs/audit/.backup/<unit>/` back over the edited files.
3. `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` must return to the baseline (see `AUDIT_MANIFEST.md`).
4. Record the result; the owner's pre-Stage-B tree is then intact.

## 29.4 Out-of-scope changes that would need a new decision

| Change | Why it is not in Stage B by default |
|---|---|
| DirectWrite text rendering (Bangla shaping) | new rendering path for every custom-drawn surface; decide after the owner's Windows screenshot shows whether GDI output is acceptable |
| Adding site logins / dial-up pages to Configuration | no engine feature behind them (controls would be dead) |
| Plugin system | rejected by the owner on 2026-12-29 (`AGENTS.md`) |
| Any IDM string, icon or help text | clean-room boundary (`AGENTS.md`) |
