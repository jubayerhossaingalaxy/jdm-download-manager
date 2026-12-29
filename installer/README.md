# JDM Installer (Inno Setup, v0.5.0)

| Tool | কাজ | Free |
|---|---|---|
| Inno Setup 6 (`ISCC.exe`) | `JDM-Setup.exe` বানানো | ✅ |
| `installer/build.ps1` | Exe build + stage + ISCC + SHA-256, এক command-এ | ✅ |
| `installer/jdm.iss` | Installer script (components/tasks/registry/uninstall) | ✅ |

## Build (Windows / CI)

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1            # v0.5.0
pwsh installer/build.ps1 -Version 0.5.0 -BuildExtension                 # + extension dist
pwsh installer/build.ps1 -RequireWinDivert                              # release: driver না থাকলে fail
pwsh installer/build.ps1 -SkipBuild                                     # dist\ আগে থেকে staged
pwsh installer/build.ps1 -UseZigbuild                                   # cargo-zigbuild cross-build
```

`build.ps1` নিজে ISCC খোঁজে (`-IsccPath`, `$env:ISCC_PATH`, PATH, Inno Setup 6-এর
সাধারণ install folder)। না পেলে সৎভাবে থামে আর install-এর পথ বলে দেয়
(`winget install JRSoftware.InnoSetup`) — চুপিচুপি কিছু install করে না।
শেষে `dist\JDM-Setup.exe` + `dist\JDM-Setup.exe.sha256` তৈরি হয়, version/size/hash
ছাপা হয়। Build **unsigned** — SmartScreen সতর্কতা আসবে (More info → Run anyway)।

## Installer-এ যা যা আছে

| অংশ | আচরণ |
|---|---|
| Components | `main` (fixed) · `driver` (fixed, শুধু vendor file staged থাকলে) · `browser\msghost` · `browser\extension` — ঐচ্ছিক অংশ শুধু তখনই, যখন compile-এর সময় সংশ্লিষ্ট file staged ছিল; না থাকলে script warning দিয়ে সেই অংশ ছাড়া installer বানায় |
| WinDivert driver | `installer/vendor/windivert/`-এ official signed release থেকে মানুষ নিজে stage করে (কখনো download/commit নয়; layout ও নিয়ম ওই folder-এর `README.md`-তে)। x64: `WinDivert.dll` + `WinDivert64.sys`, ARM64: `WinDivert.dll` + `WinDivertARM64.sys`, সাথে upstream `LICENSE` (install হয় `WinDivert-license.txt` নামে); `.cat`/`.inf` থাকলে তবেই include হয়। PC-র arch অনুযায়ী set `{app}`-এ বসে, তারপর `sc.exe create WinDivert ... type= kernel start= demand` + একবার `sc.exe start` দিয়ে signed driver load যাচাই। ব্যর্থ হলে log + সতর্কবার্তা, install চলতে থাকে — extension + clipboard capture কাজ করে, network monitoring সৎভাবে unavailable দেখায়। Uninstall-এ `sc.exe stop` + `sc.exe delete`। Release build-এ driver বাধ্যতামূলক করতে `build.ps1 -RequireWinDivert` |
| ARM64 | ✅ Native ARM64 exe তৈরি: `dist/JDM-ARM64.exe` (3,294,208 bytes, PE32+ GUI Aarch64, machine `0xAA64`)। Target `aarch64-pc-windows-gnullvm` + `cargo-zigbuild` — `aarch64-pc-windows-gnu` নামে কোনো Rust target নেই, `aarch64-pc-windows-msvc` target install করা আছে কিন্তু এই build-এ ব্যবহার হয়নি। এই installer এখনো x64 (`x64compatible`), ARM64 exe এখনো installer-এ ঢোকেনি। ARM64 PC-তে emulated x64 JDM ARM64 `WinDivert.dll` load করতে পারবে না — native ARM64 installer না আসা পর্যন্ত সেখানে extension + clipboard-ই capture পথ, driver সৎভাবে unavailable। আসল ARM64 Windows-এ চালানো যাচাই বাকি ⏳ |
| Types | Full / Compact (শুধু app) / Custom |
| Tasks | Desktop shortcut · "Start JDM with Windows" (default বন্ধ, HKLM Run) |
| Native messaging | Chrome/Edge/Firefox registry নথি; JSON-এর `path` install শেষে আসল `{app}` অনুযায়ী rewrite হয়, তাই custom folder-এও কাজ করে |
| Extension | ফাইল `{app}\extension\`-এ বসে; browser-এ জোর করে বসানো হয় না (Chrome নীতি) — শেষ পর্দায় folder খোলার ঐচ্ছিক tick থাকে |
| Admin | Install-এ একবার UAC; app সাধারণ user হিসেবে চলে |
| চলমান JDM | Install/uninstall-এর আগে বন্ধ করা হয় (file lock এড়াতে) |
| Version তথ্য | `JDM-Setup.exe`-এর file properties-এ version/company/product; filename সব version-এ একই |
| Uninstall | Registry/shortcut/extension/native-host পরিষ্কার; settings/history রাখবে কিনা জিজ্ঞেস করে (silent-এ রাখে); download করা file কখনো মোছে না |

## এখনো নেই / যাচাই বাকি (সৎ তালিকা)

| বিষয় | অবস্থা |
|---|---|
| WinDivert driver install | ✅ script-এ আছে (v0.5.0) — কিন্তু vendor binary repo-তে নেই, official signed release থেকে stage না করলে installer driver ছাড়াই তৈরি হবে (warningসহ); আসল Windows-এ service install/start যাচাই বাকি ⏳ |
| ARM64 WinDivert file নাম | ⏳ upstream 2.2 doc-এ শুধু x86/x64 তালিকা; `WinDivertARM64.sys` নাম official ARM64 release দিয়ে মিলিয়ে দেখা বাকি — stage করার আগে যাচাই করতে হবে |
| Code signing | ❌ certificate নেই, unsigned |
| License page | ❌ repo-তে license file নেই বলে বাদ; থাকলে `LicenseFile=` যোগ হবে |
| আসল Windows-এ compile/install test | ⏳ বাকি — Linux-এ ISCC চলে না; CI windows runner বা owner-এর PC-ই প্রথম আসল যাচাই |
