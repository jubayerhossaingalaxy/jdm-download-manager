# WinDivert vendor staging (not committed)

Driver binaries are **never downloaded by scripts and never committed** to
this repo (`installer/vendor/.gitignore` blocks them). A human stages them
here, once per WinDivert release, from the official signed distribution,
then `installer/build.ps1` / `installer/jdm.iss` pick them up. If this
folder has no complete architecture set, the installer still compiles and
installs **without** the driver, with a compile-time warning; browser
extension + clipboard capture keep working and `jdm-netmon` reports
`DriverUnavailable` honestly. For a release build that must contain the
driver, run `build.ps1 -RequireWinDivert` (fails loudly instead).

## Where to obtain (official, signed)

| Step | কাজ |
|---|---|
| Download | Official WinDivert site only: https://reqrypt.org/windivert-doc.html (docs) and the download page linked from it / https://reqrypt.org/download . Do not take driver binaries from random mirrors, other apps' folders, or DLL sites. |
| Version | Use 2.2.2 or newer. Upstream FAQ (https://reqrypt.org/windivert-faq.html) says every version below 2.2.2 is deprecated and must not be used. |
| Signature | The pre-built `.sys` drivers in the official distribution are already digitally signed (upstream docs, "Driver Signing"). On Windows, verify before staging: `Get-AuthenticodeSignature .\WinDivert64.sys` must report `Valid`. Never re-sign, patch, rename-inside, or strip the `.sys`/`.dll` — any modification breaks the signature and Windows will refuse to load it (error 577). |
| Hash record | Record the SHA-256 of each staged file in the release notes for that JDM version (`Get-FileHash`), so a later build can prove it shipped the same vendor files. |
| License choice | WinDivert is dual-licensed LGPLv3 **or** GPLv2 (its `LICENSE` file); JDM ships it under the LGPLv3 option, dynamically loaded (`LoadLibraryW("WinDivert.dll")` in `crates/jdm-netmon`), so the user can replace the DLL. A commercial WinDivert license is the upstream alternative. This is packaging practice, not legal advice. |

## Exact layout to stage

```text
installer/vendor/windivert/
├── README.md                  <- this file (committed)
├── LICENSE                    <- upstream license file, verbatim (required
│                                 for a driver build; LICENSE.txt or
│                                 WinDivert-license.txt also accepted).
│                                 Installed as {app}\WinDivert-license.txt
├── x64/
│   ├── WinDivert.dll          <- REQUIRED, 64-bit user-mode library
│   ├── WinDivert64.sys        <- REQUIRED, signed x64 kernel driver
│   ├── WinDivert64.cat        <- optional: include only if the official
│   │                             release you took provides it
│   └── windivert64.inf        <- optional: same rule as .cat
└── arm64/
    ├── WinDivert.dll          <- REQUIRED for ARM64, ARM64 user-mode library
    ├── WinDivertARM64.sys     <- REQUIRED for ARM64, signed ARM64 driver
    ├── WinDivertARM64.cat     <- optional: only if officially provided
    └── windivertarm64.inf     <- optional: only if officially provided
```

Honest notes on the file list:

- Upstream's own "Installing" table requires only `WinDivert.dll` +
  the architecture `.sys`, placed beside the application; the driver is
  then installed on demand by `WinDivertOpen()` (admin). No `.cat`/`.inf`
  is required for that mechanism, and the current official 2.2 docs do
  not list one — so JDM treats `.cat`/`.inf` as **include-if-provided**,
  never invented or copied from another product. If a future official
  release ships them, staging them here is enough; `jdm.iss` includes
  each one only when present.
- The upstream 2.2 documentation table lists x86/x64 only. The ARM64
  file names above follow JDM's installer design
  (`docs/jdm-installer-design.md`) and third-party ARM64 packagings;
  they are **not verified** against an official ARM64 release in this
  repo yet. Stage ARM64 files only from an official signed source and
  re-check the exact names against that release before a release build.
- No x86 (32-bit) set: JDM ships x64 (and ARM64) only, and the installer
  is `x64compatible`, so `WinDivert32.sys` is deliberately not staged.
- `WinDivert.lib` / headers / sample programs from the vendor package are
  build-time only and are **not** staged or shipped; JDM loads the DLL
  dynamically and links nothing from WinDivert.

## What the installer does with them

| ধাপ | আচরণ |
|---|---|
| Compile time | `jdm.iss` preprocessor checks each file. Complete x64 set and/or complete ARM64 set present → fixed `driver` component. Absent → `#pragma warning`, app-only installer, no silent pretence. Partial set (DLL without `.sys` or vice versa) → warning, that architecture is skipped. |
| Install | Only the set matching the PC architecture is copied to `{app}` beside `JDM.exe` (`Check: IsX64Windows` / `IsArm64Windows`), plus `WinDivert-license.txt`. Then Pascal code registers the demand-start kernel service `WinDivert` via `sc.exe create ... type= kernel start= demand` and tries `sc.exe start` once to validate the signed driver loads. |
| Driver failure | Create/start failure is logged and shown as a warning (not in silent mode); installation continues. Extension + clipboard capture work; network monitoring reports unavailable until the driver is fixed/repaired. The installer never aborts the whole install for the driver and never claims it works. |
| Uninstall | `sc.exe stop WinDivert` + `sc.exe delete WinDivert` before files are removed; failures are logged and ignored. The service name is upstream's fixed name and may be shared with other WinDivert apps — such an app re-installs it on its next elevated `WinDivertOpen()`, per upstream's on-demand design. |
| ARM64 caveat | An x64 `JDM.exe` running emulated on ARM64 Windows cannot load an ARM64 `WinDivert.dll`, and an x64 kernel driver cannot load at all on ARM64. Driver capture on ARM64 therefore needs the native ARM64 JDM build; until that installer exists, ARM64 machines get extension + clipboard capture and an honest unavailable status. |
