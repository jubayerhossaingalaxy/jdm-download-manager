# 25 — Installation, Update and Lifecycle Audit

Installer **not compiled or run** here (ISCC unavailable → BLOCKED). Findings are from `installer/jdm.iss`, `installer/build.ps1` and the app code.

| Stage | Finding | Status |
|---|---|---|
| Fresh install | Inno Setup wizard: Welcome → Setup Type → Components (Custom) → Tasks → Destination → Installing → Finished; installs to `{autopf}\Jubayer Download Manager`; `PrivilegesRequired=admin`, 64-bit, Windows 10+; unsigned | NOT RUN |
| Shortcuts / registration | Start-menu and desktop shortcuts optional; HKLM uninstall keys; native-host HKLM keys when the browser component is chosen | NOT RUN |
| First launch | App writes its own HKCU native-host keys (`win.rs:549–557`) on every start; Tip of the Day posted | UNVERIFIED |
| Exe metadata | JDM.exe has **no embedded icon and no version resource** (no build script); Explorer shows the generic icon and no file version | CONFIRMED (BUG-FN-27) |
| Version consistency | workspace 0.6.7 · installer default `0.6.1` (`jdm.iss:16`) · extension manifests `0.5.1` · shipped README v0.1.0 · `installer/README.md` v0.5.1 | CONFIRMED |
| Shipped files | Installs the stale root `README.md` and the dev `resources/Toolbar/README.md`; `Languages\`, `help\`, `Toolbar\` copied although the UI reads none of `Languages`/`Toolbar` | CONFIRMED |
| License page | None (`LicenseFile` not set) — DESIGN.md plans one | CONFIRMED |
| Languages | Installer English only | CONFIRMED |
| Upgrade | `AppId` constant; in-place upgrade over existing files; user data in `%APPDATA%\JDM` untouched | UNVERIFIED |
| Schema migration | none (see 22) → a future column addition would break old databases | P3 |
| Uninstall | removes HKLM keys, shortcuts, five subfolders, stops/deletes the WinDivert service (`sc` failures ignored — the service name is shared with other WinDivert apps); prompts to keep or delete `%APPDATA%\JDM` and `%LOCALAPPDATA%\JDM`; **HKCU native-host keys written by the app are not removed**; spool dir never pruned | CONFIRMED (BUG-UI-23/24) |
| Update | `jdm-update` has version compare, size and SHA-256 checks but no signature, no rollback, and is not wired; the UI opens the releases page | CONFIRMED (BUG-FN-13, SEC-04) |
| Native host JSON | rewritten without UTF-8 at install (`jdm.iss:365`) → non-ASCII install paths may corrupt `path` | POTENTIAL |
| Clean-room | own words and icons; no IDM assets in the script (two comments state the rule) | VERIFIED |

Proposal (Stage B R10): build script embedding `jdm.ico` + version info (`winresource`-style `.rc`), single version source for installer/extension/README, ship a current README, UTF-8 for the host JSON, uninstaller removes HKCU keys and the spool dir, optional License page with the project's own terms.
