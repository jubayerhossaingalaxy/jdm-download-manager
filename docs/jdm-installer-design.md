# 📦 JDM Installer Design

> Clean-room: IDM-এর মতো install অভিজ্ঞতা (feel/flow), কিন্তু নিজের code, নিজের নাম/icon/লেখা। IDM-এর installer, ছবি, লেখা বা ভেতরের code copy নয়। Implementation: Inno Setup (free), Mister Download Manager-এর মতোই — IDM নিজের installer ব্যবহার করলেও একই ধাপ Inno Setup দিয়েই বানানো যায়।

## 📊 এক নজরে

| অংশ | কাজ |
|---|---|
| Installer file | `JDM-Setup.exe`, এক file-এ সব |
| Admin | Install-এর শুরুতে একবার UAC অনুমতি |
| Install জায়গা | `C:\Program Files\Jubayer Download Manager\` |
| Driver | WinDivert signed driver, mandatory |
| Browser | Chrome/Edge/Firefox extension + native messaging |
| Uninstall | `Uninstall.exe`, driverসহ সব পরিষ্কার |
| আকার লক্ষ্য | ছোট, IDM-এর মতো হালকা (প্রায় 12 MB ধাঁচ) |

## 🪜 Install Flow — ধাপে ধাপে (IDM-এর মতো)

| ধাপ | পর্দায় যা দেখবে | কাজ |
|---|---|---|
| 1. ভাষা | Language বাছাই (English/Bangla আগে) | Installer-এর ভাষা ঠিক |
| 2. Welcome | JDM logo, version, Next | শুরু |
| 3. License | License লেখা, I Agree | রাজি না হলে এগোবে না |
| 4. Folder | Install জায়গা, Browse, জায়গা কত লাগবে | User বদলাতে পারবে |
| 5. Components | Browser integration, shell menu, auto-start tick | কোনটা বসবে বাছাই |
| 6. Installing | Progress bar, কোন file বসছে, animation | File copy + registration |
| 7. Driver | WinDivert driver বসানো হচ্ছে | Admin কাজ, একটু সময় |
| 8. Browser | Extension যোগের নির্দেশ/অবস্থা | Chrome/Edge/Firefox |
| 9. Complete | Finish, "JDM চালু করো" tick | Tray-তে চালু হয়ে যাবে |

| নিয়ম | কাজ |
|---|---|
| প্রতি ধাপে animation | Progress, tick, মসৃণ বদল — স্থির পর্দা নয় |
| Back/Next/Cancel | সব ধাপে, Cancel-এ নিশ্চিতকরণ |
| ভুল হলে | সহজ ভাষায় কারণ + আবার চেষ্টা, অর্ধেক install নয় |
| চলমান JDM থাকলে | আগে বন্ধ করে তারপর install (file lock এড়াতে) |
| Upgrade হলে | পুরনো version-এর উপরেই বসবে, settings থাকবে |

## 🔐 Admin (UAC)

| বিষয় | কাজ |
|---|---|
| কেন admin | Program Files-এ লেখা, driver বসানো, সব user-এর জন্য registration |
| কখন চাইবে | Installer খুললেই একবার, বারবার নয় |
| Admin না দিলে | Install থামবে, কারণ সহজ ভাষায় বলবে |
| App চালু | সাধারণ user হিসেবেই চলবে, admin লাগবে না |
| MediumIL ধাঁচ | Browser থেকে ডাক এলে সাধারণ অধিকারে app খুলবে |

## 🟦 WinDivert Driver Install

| ধাপ | কাজ |
|---|---|
| File বসানো | x64: `WinDivert.dll` + `WinDivert64.sys`; ARM64: `WinDivert.dll` + `WinDivertARM64.sys`; upstream `LICENSE` → `{app}\WinDivert-license.txt`। `.cat`/`.inf` upstream-এর install পদ্ধতিতে লাগে না (শুধু DLL + `.sys` exe-র পাশে) — official release-এ থাকলে তবেই include হয়, বানানো/অন্য product থেকে নেওয়া নয় |
| Vendor staging | `installer/vendor/windivert/{x64,arm64}/` + `LICENSE`; official signed release (2.2.2+, reqrypt.org) থেকে মানুষ নিজে stage করে, signature `Get-AuthenticodeSignature` দিয়ে যাচাই করে। Binary কখনো download/commit হয় না (`.gitignore` আটকায়)। পুরো নিয়ম: `installer/vendor/windivert/README.md` |
| Vendor না থাকলে | Compile-time warning দিয়ে driver ছাড়া installer তৈরি হয় (চুপিচুপি নয়); release build-এ `build.ps1 -RequireWinDivert` দিলে সৎভাবে fail করে |
| Architecture বাছাই | PC অনুযায়ী ঠিক set-ই বসবে (`IsX64Windows` / `IsArm64Windows` check; emulated installer process-এর জন্য `PROCESSOR_ARCHITEW6432` দেখা হয়) |
| Service তৈরি | `sc.exe create WinDivert binPath= "{app}\WinDivert64.sys" type= kernel start= demand` (Pascal code, install-এর শেষে); আগে থেকে থাকলে (1073) সেটাই reuse |
| Signed driver | WinDivert-এর নিজের signature; `.sys`/`.dll` বদলানো/rename-inside করা যাবে না, বদলালে signature ভাঙবে (Windows error 577) |
| যাচাই | Install শেষে একবার `sc.exe start WinDivert` (0 = load হয়েছে, 1056 = আগে থেকেই চলছে), ফল installer log-এ। Idle হলে driver নিজে থেমে যাওয়া upstream-এর on-demand আচরণ, ব্যর্থতা নয় |
| ব্যর্থ হলে | Log + সতর্কবার্তা (silent install-এ শুধু log), install চলতে থাকে — extension + clipboard capture তখনো চলবে, network monitoring সৎভাবে unavailable |
| Uninstall | File মোছার আগে `sc.exe stop WinDivert` + `sc.exe delete WinDivert`; ব্যর্থতা log করে এড়িয়ে যাওয়া হয়। Service নাম upstream-এর fixed নাম, অন্য WinDivert app-এর সাথে shared হতে পারে — সেই app পরের elevated `WinDivertOpen()`-এ নিজেই আবার বসিয়ে নেয় |
| Antivirus সতর্কতা | কিছু antivirus সন্দেহ করতে পারে — signed driver + About-এ credit |
| License | Dual LGPLv3/GPLv2 থেকে LGPLv3 option; DLL dynamic load হয় বলে user বদলাতে পারে; license file driver-এর পাশেই থাকে |
| ARM64 সতর্কতা | Emulated x64 JDM ARM64 DLL load করতে পারে না, x64 `.sys` ARM64 kernel-এ চলেই না — ARM64-তে driver capture-এর জন্য native ARM64 JDM installer লাগবে। Upstream 2.2 doc-এ ARM64 file-এর তালিকা নেই, তাই `WinDivertARM64.sys` নাম official ARM64 release দিয়ে মিলিয়ে দেখা বাকি (not verified) |

> সিদ্ধান্ত (2026-12-29): WinDivert optional নয়, mandatory — install-এ admin এই কারণেই।
> বাস্তবায়ন (Phase 4, v0.4.0, 2026-12-29): উপরের vendor packaging + conditional
> `[Files]` + fixed `driver` component + `sc.exe` service install/uninstall
> `installer/jdm.iss`-এ, vendor যাচাই `installer/build.ps1`-এ
> (`-RequireWinDivert`)। Vendor binary এখনো staged নয়, আসল Windows-এ
> compile/install/service-start যাচাই বাকি — Linux থেকে কোনোটাই প্রমাণিত নয়।

## 🟩 Browser Extension Registration

| Browser | কাজ |
|---|---|
| Chrome | MV3 extension (`JDMChromeExt.crx`), native messaging host নথি |
| Edge | MV3 extension (`JDMEdgeExt.crx`), একই host |
| Firefox | Extension (`jdmfirefox.xpi`), আলাদা manifest |
| Native messaging | `JDMMsgHost.exe` + `JDMMsgHost.json` / `JDMMsgHostMoz.json`, registry-তে পথ নথি |
| Integrator | `JDMIntegrator64.exe` প্রথম চালুতে browser অবস্থা যাচাই |
| Video button | পেজে Download বোতাম, extension-এর content script |
| সততা | Chrome নীতিতে বাইরে থেকে জোর করে extension বসানো যায় না — দরকার হলে user-কে এক ক্লিকে যোগ করতে বলবে, চুপিচুপি নয় |
| Incognito | Default বন্ধ, user চাইলে চালু |

## 🗂️ আর যা যা নথি হবে

| অংশ | কাজ |
|---|---|
| Registry settings | `HKCU\Software\Jubayer Download Manager` ধাঁচ, নিজের নামে |
| Auto-start | Windows চালু হলে tray-তে JDM (user বন্ধ করতে পারবে) |
| Shell extension | Explorer right-click-এ "Download with JDM" |
| File association | দরকারি ধরনে JDM-এর নাম, জোর করে দখল নয় |
| Shortcut | Desktop + Start Menu, user বাছাই |
| `jdm://` link | Browser/অন্য app থেকে JDM ডাকা |
| Setup log | `JDMSetup.log`, সমস্যা হলে দেখার জন্য |
| Uninstall নথি | Windows Apps তালিকায় JDM, versionসহ |

## 🗑️ Uninstall

| ধাপ | কাজ |
|---|---|
| শুরু | Apps তালিকা বা `Uninstall.exe` থেকে, admin একবার |
| চলমান JDM | আগে বন্ধ, tray icon সরানো |
| Driver | WinDivert service থামিয়ে মুছে ফেলা |
| Extension নথি | Native messaging registry পরিষ্কার, browser-কে জানানো |
| Shell menu | Right-click menu সরানো |
| File | Install folder পুরো মোছা |
| Settings | "Settings রাখবে?" — হ্যাঁ হলে history/settings থাকবে, না হলে সব যাবে |
| Download করা file | কখনোই মোছা হবে না, ওগুলো user-এর |
| শেষ | "Uninstall শেষ" পর্দা, restart লাগলে বলবে |

## 🔄 Update / Upgrade

| বিষয় | কাজ |
|---|---|
| খোঁজ | `update.dll` নতুন version আছে কিনা দেখবে |
| জানানো | Toast + app-এর ভেতরে নোটিশ, জোর করে নয় |
| বসানো | নতুন installer পুরনোর উপরে, settings/history অক্ষত |
| ব্যর্থ হলে | পুরনো version চলতে থাকবে, অর্ধেক অবস্থা নয় |

## 🛠️ Inno Setup Implementation Notes

| বিষয় | কাজ |
|---|---|
| Inno Setup version | 6.x, free |
| UI | Wizard + নিজের পর্দা (Pascal Script), IDM-ধাঁচের ধাপ, নিজের ছবি, প্রতি ধাপে animation |
| Admin | `PrivilegesRequired=admin` |
| Compression | LZMA2 solid, ছোট installer |
| Architecture | x64/ARM64 বুঝে ঠিক file বসানো |
| Components | Main, Browser, Shell, Auto-start — tick অনুযায়ী |
| Driver বসানো | Service তৈরি/চালুর command, ফল যাচাই, log |
| Registry | Native messaging, uninstall, auto-start নথি |
| চলমান app বন্ধ | Install/uninstall-এর আগে JDM বন্ধ করা |
| Silent install | `/VERYSILENT` চলবে, নিজের PC-তে পরীক্ষার জন্য |
| Version তথ্য | File-এ version/company, filename একই থাকলেও version স্পষ্ট |
| Signing | পরে certificate হলে installer sign, SmartScreen সতর্কতা কমবে |
| যাচাই | Install → চালু → download → uninstall, আসল Windows-এ user test |

## ✅ যাচাই তালিকা (প্রতি release-এ)

| পরীক্ষা | পাস মানে |
|---|---|
| নতুন install | সব ধাপ, driver, extension, tray ঠিক |
| Upgrade | Settings/history অক্ষত |
| Admin ছাড়া | সহজ ভাষায় থামবে |
| Browser capture | Chrome/Edge/Firefox-এ download ধরে |
| Uninstall | Driver/menu/registry পরিষ্কার, download file অক্ষত |
| আবার install | Uninstall-এর পর পরিষ্কারভাবে বসে |

## 🚫 যা করা হবে না

| বিষয় | কারণ |
|---|---|
| IDM installer copy | অন্যের সম্পদ |
| চুপিচুপি extension বসানো | Browser নীতি + user-এর বিশ্বাস |
| নিজের kernel driver | Signing খরচ, WinDivert-ই পথ |
| Download file মোছা | User-এর সম্পদ |
