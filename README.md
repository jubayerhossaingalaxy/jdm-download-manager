# Jubayer Download Manager (JDM)

Clean-room, IDM-feel native download manager for Windows.
Developed by Jubayer Hossain. Own code, own icon, own words — no IDM/MDM
code or assets (MDM is GPL-3.0 reference for method/ideas only, never copied).

## Status: v0.6.11 (Stage B + Sites Logins)

- 9-crate Rust workspace: `jdm-core`, `jdm-engine` (HTTP/1.1+HTTP/2 over
  rustls, HLS/DASH, PAC proxy, segmented resume), `jdm-store` (SQLite),
  `jdm-ui` (raw Win32 + GDI/Direct2D, dark themes), `jdm-app` (JDM.exe),
  `jdm-msghost` (Chrome/Edge/Firefox native host), `jdm-license`,
  `jdm-update`, `jdm-netmon` (WinDivert, unwired — see the audit).
- Browser extension (`extension/chrome-edge`, `firefox`) captures
  downloads through the native host spool; the app consumes the spool
  (v0.6.8; the v0.6.9 hotfix repairs the silent-exit single-instance
  bug and makes the Download status dialog light-consistent).
- 188 unit tests pass on Linux; clippy `-D warnings` clean (Linux +
  `x86_64-pc-windows-gnu`); release cross-build verified.
- Not verified on real Windows yet: rendering, installer, driver, the
  extension in a real browser. Evidence-first reports live in
  `docs/audit/` (Stage A audit, 82 findings; fixes tracked in
  `31_FIX_CHANGELOG.md`).

## Build (from a Linux sandbox, cross-compiled)

```
cargo zigbuild --release --target x86_64-pc-windows-gnu -p jdm-app -p jdm-msghost
```

See `AGENTS.md` (rulebook), `ROADMAP.md`, `docs/`, `installer/`.
