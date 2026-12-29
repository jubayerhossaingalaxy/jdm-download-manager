# JDM Installer (Inno Setup, v0.3.0)

| Tool | কাজ | Free |
|---|---|---|
| Inno Setup 6 (`ISCC.exe`) | `JDM-Setup.exe` বানানো | ✅ |
| `installer/build.ps1` | Exe build + stage + ISCC + SHA-256, এক command-এ | ✅ |
| `installer/jdm.iss` | Installer script (components/tasks/registry/uninstall) | ✅ |

## Build (Windows / CI)

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1            # v0.3.0
pwsh installer/build.ps1 -Version 0.3.0 -BuildExtension                 # + extension dist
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
| Components | `main` (fixed) · `browser\msghost` · `browser\extension` — msghost/extension শুধু তখনই, যখন compile-এর সময় `dist\JDMMsgHost.exe` / `extension\dist\` staged ছিল; না থাকলে script warning দিয়ে app-only installer বানায় |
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
| WinDivert driver install | ❌ এই script-এ নেই — driver file bundle হলে আলাদা ধাপ লাগবে |
| Code signing | ❌ certificate নেই, unsigned |
| License page | ❌ repo-তে license file নেই বলে বাদ; থাকলে `LicenseFile=` যোগ হবে |
| আসল Windows-এ compile/install test | ⏳ বাকি — Linux-এ ISCC চলে না; CI windows runner বা owner-এর PC-ই প্রথম আসল যাচাই |
