# Clean-room mapping — owner-supplied IDM.zip → JDM v0.6.14

Owner instruction (2026-12-30): "use it 100% then make clean-room".

## Method and boundary

- Studied: the archive **file list**, file sizes, and generic format
  shape only (text vs binary, line/record structure, standard PAC
  shape, legacy Firefox add-on layout). 42 entries, 1,067,706 bytes.
- Not copied: any code, DLL, script, icon, language/help text, list
  contents, URLs, folder paths, or binary layout. Personal runtime
  values in the archive were not read into JDM or this document.
- Implemented: JDM's own equivalents in
  `crates/jdm-core/src/state_data.rs` (versioned human-readable
  formats, parsers, generators, matchers), the extension helper
  semantics in `extension/shared/protocol.js`, first-run seeding in
  `crates/jdm-ui/src/win.rs` (`seed_state_data_files`), and package
  data generation in `scripts/package-install-layout.py`.
- SQLite (`jdm.db`) remains JDM's live store; the state files are
  inspectable mirrors/defaults, seeded once and never overwritten.

## File-by-file compare

| Tool | কাজ | Free |
|---|---|---|
| `cnlurllist2.dat` (3,904 B, binary URL-list state) | `PendingUrlList` — validated, de-duplicated, bounded pending URL list; seeded `pending-urls.txt` | ✅ |
| `defextmap.dat` (3,954 B, extension→category map) | `CategoryData::generate_filetype_file` → own `JDMFType.dat` (`JDMFT1`, ext⇥category) | ✅ |
| `urlexclist.dat` (3,954 B, URL exclusion list) | `ExclusionList` — host / `*.host` / `host/path/*` / scheme rules; seeded + packaged `defexclist.txt` | ✅ |
| `idmfc.dat` (5,141 B, category data) | `CategoryData` → own `jdmfc.dat` (`JDMFC1`, name⇥folder⇥extensions); both category files derive from one model | ✅ |
| `foldresHistory.txt` (276 B, UTF-16 folder history) | `FolderHistory` — UTF-8, most-recent-first, de-duplicated, cap 20; seeded `folder-history.txt` | ✅ |
| `GlobalErrors.log` (587 B, append error log) | `GlobalErrorLog` — bounded 200 lines, flattened, URL query stripped; seeded `global-errors.log` | ✅ |
| `p_proxy0.pac` (49,060 B, generated PAC, 1 function) | `generate_pac` — own ordered host rules → `jdm_proxy.pac`; loopback/plain hosts direct, first match wins, JS-escaped | ✅ |
| `Scheduler/q_1.dt` (0 B, empty queue state) | `QueueState` — checksummed own text; empty queue is a valid file; seeded `Scheduler/queue-1.jdmstate` | ✅ |
| `Scheduler/s_1.dt` (316 B, fixed-size schedule state) | `ScheduleState` — checksummed start/stop/repeat-days + `is_active_at` incl. overnight windows; seeded `Scheduler/schedule-1.jdmstate` | ✅ |
| `DwnlData/` + `DwnlData/<user>/` (temp download data) | Seeded data-folder `DwnlData/`; live segment state stays in SQLite + sparse files (no assembly) | ✅ |
| `Grabber/` + `Grabber/Projects/` | Seeded data-folder `Grabber/Projects/` for site-grabber projects | ✅ |
| `idmmzcc5/chrome.manifest`, `install.rdf`, `install.js` (legacy Firefox add-on registration) | Modern MV3 `extension/firefox/manifest.json` + native-host manifest; legacy XPCOM registration intentionally not reproduced | ✅ |
| `idmmzcc5/chrome/idmmzcc.jar` (legacy UI archive) | Own extension UI logic in `extension/` (no popup; click toggles capture cross badge) | ✅ |
| `idmmzcc5/components/idmhelper5.js`, `components2/idmhelper.js` (helper scripts) | Own `extension/shared/protocol.js` + service worker; capture decision, exclusions, force/prevent keys, envelope validation | ✅ |
| `idmmzcc5/components/idmmzcc.dll`, `components12/idmmzcc.dll`, `components12/idmmzcc64.dll`, `components2/idmmzcc.dll`, `components2/idmmzcc64.dll` (helper DLLs) | Own `JDMMsgHost.exe` native-messaging host + `jdmfirefox7.dll`/`jdmfirefox7_64.dll` component DLLs in install layout | ✅ |
| `idmmzcc5/components2/idmcchandler2.dll`, `idmcchandler2_64.dll` (content handlers) | Own `jdmcchandler2.dll`/`jdmcchandler2_64.dll` + `jdmcchandler7*` component DLLs; capture logic in extension + msghost | ✅ |
| `idmmzcc5/components/iIDMHelper5.xpt`, `iIDMMzCC.xpt`, `components2/iIDMHelper.xpt`, `components2/iIDMMzCC.xpt` (XPCOM type libs) | Versioned JSON native-messaging protocol (`v:1` envelope, both sides validate); no XPCOM | ✅ |
| `idmmzcc5/icon.png` | Owner-supplied JDM SVG icon set (dark/light) + own extension `icon256.png` | ✅ |
| `idmmzcc5/META-INF/manifest.mf`, `zigbert.sf`, `zigbert.rsa` (add-on signing) | Own CRX3 signing for Chrome/Edge packages + XPI zip for Firefox in the install-layout packager | ✅ |

Count check: 42 archive entries (incl. 10 directories) → every entry
above maps to a JDM equivalent or a stated modern replacement; 0
reference files copied into the package.

## Behaviour implemented this version

| Tool | কাজ | Free |
|---|---|---|
| Exclusion matching | Plain host covers subdomains; `*.host/path/*` and scheme rules; same semantics in Rust and extension JS, both tested | ✅ |
| Capture decision | Prevent key > disabled > invalid > excluded > force key > type > min size (`decide_capture` + `shouldCapture`) | ✅ |
| Category data | One model generates both `jdmfc.dat` and `JDMFType.dat`; parse round-trip tested | ✅ |
| Scheduler state | Queue order/parallelism + schedule window/repeat days, FNV checksum rejects tampered files | ✅ |
| PAC generation | Ordered rules, wildcard host via `dnsDomainIs`/`shExpMatch`, DIRECT/PROXY/SOCKS results | ✅ |
| Folder history / error log | Bounded, de-duplicated, privacy-sanitised (no URL queries in log) | ✅ |
| First-run seeding | All state files + `Scheduler/`, `Grabber/Projects/`, `DwnlData/` created once in `%APPDATA%\JDM`, never overwritten | ✅ |

## Not verified

- Real Windows runtime of the seeding path (owner test is first).
- Legacy Firefox XPCOM behaviour is replaced, not reproduced; modern
  Firefox MV3 + native messaging is the supported path.
- The reference binary `.dat`/`.dt` layouts are intentionally not
  parsed or written; JDM formats are its own.

## Update: IDM-6581efa5.zip (owner, 2026-12-30)

Same 42 entries / 30 files. File-by-file diff vs the previous
archive: only three personal state files changed size
(GlobalErrors.log 587->360, cnlurllist2.dat 3904->271,
foldresHistory.txt 276->352 bytes). No structural, format or
component change; contents were not read into JDM (personal data).
Existing equivalents (bounded error log, pending URL list, folder
history) already cover the behaviour, so no code change was needed
for the data update itself.

Browser auto-detect (v0.6.15): Chrome/Edge/Firefox/Opera/Brave are
detected via App Paths registry + known install folders, the native
host is registered for all five, and a first-run dialog lists the
detected browsers with Install buttons. State lives in
%APPDATA%\JDM\browser-integration.txt beside the other state files.
Silent extension install is not possible outside enterprise policy
(ExtensionInstallForcelist); Install opens each browser's own
extensions page (Firefox: the .xpi) for the user's confirmation.
