# Linux থেকে Windows Rust GUI App + Browser Extension Test — Deep Research

> উদ্দেশ্য: JDM (Rust + Win32/Direct2D/DirectWrite GUI, MV3 extension, NSIS/Inno installer)
> delivery-র আগে Linux-এ যতটা সম্ভব test করা, যাতে bug owner-এর Windows PC-তে
> প্রথম ধরা না পড়ে। তারিখ: 2026-12-30। দাম/free tier বদলাতে পারে — link-এ যাচাই করতে হবে।

## সৎ সিদ্ধান্ত (আগে এটা)

1. **Linux-এ ১০০% Windows test সম্ভব নয়।** Wine আসল Windows নয় — WinDivert kernel
   driver, tray, DWM border/caption, SmartScreen, service, registry native-host,
   আসল Chrome/Edge-এর extension install prompt — এগুলো Wine-এ প্রমাণ হয় না।
2. **তিন স্তর একসাথে লাগবে:** (ক) Linux local — Wine+Xvfb smoke test, Playwright
   extension test, screenshot diff; (খ) আসল Windows CI — GitHub Actions
   `windows-latest` (public repo-তে standard runner free); (গ) শেষে owner-এর
   Windows 10 test — এটাই final proof।
3. এই VM-এ এখন আছে: `Xvfb`, `xvfb-run`, `makensis` (NSIS), `node`।
   নেই: `wine`, `xdotool`, `magick` (ImageMagick), `qemu-system-x86_64`,
   `playwright` CLI। অর্থাৎ "সব add" করতে হলে আগে এগুলো install করতে হবে।

## ১. Windows app Linux-এ চালানো (compatibility layer)

| Tool | কাজ | Free |
|---|---|---|
| [Wine](https://en.wikipedia.org/wiki/Wine_(software)) | Windows API Linux-এ re-implement করে .exe চালায়; VM/Windows licence লাগে না; LGPL open source. JDM main window খোলে কিনা, dialog crash করে কিনা — smoke test-এর মূল tool. Driver/tray/DWM আচরণ প্রমাণ হয় না | ✅ |
| [Bottles](https://altaitools.com/top/best-windows-emulators/) | Wine prefix GUI দিয়ে manage করা; প্রতিটা app-এর আলাদা environment. CI-তে নয়, manual debug-এ কাজে লাগে | ✅ |
| [CrossOver](https://alloynodes.com/blog/best-windows-emulators/) | CodeWeavers-এর supported Wine; $74 / 12 মাস support+upgrade. JDM-এর জন্য দরকার নেই, plain Wine-ই যথেষ্ট | ❌ |
| [winetricks](https://en.wikipedia.org/wiki/Wine_(software)) | Wine prefix-এ font/DLL/component বসানো; JDM-এর font rendering মেলাতে লাগতে পারে | ✅ |
| WINEDEBUG (Wine-এর ভিতরেই) | `WINEDEBUG=+seh,+loaddll wine JDM.exe` — crash/exception trace; startup close bug ধরার প্রথম অস্ত্র | ✅ |

## ২. Virtual screen + automation (headless GUI test)

| Tool | কাজ | Free |
|---|---|---|
| [Xvfb](https://man.archlinux.org/man/Xvfb.1.raw) | Monitor ছাড়া virtual screen (framebuffer memory-তে); Wine GUI + screenshot CI-তে চালানোর ভিত্তি. এই VM-এ installed আছে | ✅ |
| xdotool | Virtual screen-এ window খোঁজা, click, type, key পাঠানো — Add URL dialog খুলে URL type করে test | ✅ |
| wmctrl | Window list/activate/resize script থেকে | ✅ |
| scrot / maim / ImageMagick `import` | Xvfb screen-এর screenshot PNG নেওয়া | ✅ |
| ffmpeg x11grab | GUI test-এর video record — owner-কে প্রমাণ দেখাতে | ✅ |
| [SikuliX / OculiX](https://katalon.com/resources-center/blog/desktop-automation-tools) | ছবি match করে click (image-based); custom-drawn UI-তে যেখানে accessibility tree নেই. Theme/DPI বদলালে ভাঙে — fallback মাত্র | ✅ |
| [FlaUI](https://devhunt.org/blog/open-source-automation-testing-tools-for-desktop-application-a-guide) | আসল Windows-এ UI Automation দিয়ে control খুঁজে click/type (C#, MIT). Linux-এ নয় — Windows CI/VM-এর ভিতরে চলে | ✅ |
| [pywinauto](https://devhunt.org/blog/open-source-automation-testing-tools-for-desktop-application-a-guide) | FlaUI-এর Python সংস্করণ (BSD-3); Windows CI-তে সহজ script | ✅ |
| [Appium + NovaWindows driver](https://katalon.com/resources-center/blog/desktop-automation-tools) | WebDriver style Windows UI test; WinAppDriver-এর আধুনিক বিকল্প | ✅ |
| WinAppDriver | Microsoft-এর পুরনো driver; 2020-এর পর release নেই — নতুন কাজে ব্যবহার না করাই ভালো | ✅ |
| AutoHotkey | Windows-এর ভিতরে click/type automate; CI-তে installer wizard চালাতে | ✅ |
| Robot Framework | Keyword-style readable test; desktop library community-নির্ভর | ✅ |

## ৩. আসল Windows CI (সবচেয়ে গুরুত্বপূর্ণ স্তর)

| Tool | কাজ | Free |
|---|---|---|
| [GitHub Actions](https://docs.github.com/en/enterprise-cloud@latest/actions/how-tos/write-workflows/choose-where-workflows-run/choose-the-runner-for-a-job) | `windows-latest` আসল Windows VM; **public repo-তে standard runner free ও unlimited** (JDM repo public). Build + test + installer compile + FlaUI/pywinauto + screenshot — সব এখানে. বাধা: workflow file push-এ token-এ `workflow` scope লাগে, owner-কে `gh auth refresh -s workflow` করতে হবে | ✅ |
| [Azure Pipelines](https://azure.microsoft.com/en-us/pricing/details/devops/azure-devops-services/) | Microsoft-hosted Windows agent; free 1 parallel job, মাসে 1,800 minute; extra job $40/মাস | ✅ |
| [AppVeyor](https://foropensource.com/company/azure-pipelines/) | Open-source/public project free (1 concurrent job, 60 min cap); Windows image-এ অনেক Visual Studio version | ✅ |
| [CircleCI](https://www.angularminds.com/blog/ci-cd-tools) | Windows executor আছে; free 30,000 credit/মাস, কিন্তু Windows minute credit বেশি খায়; paid $15/মাস থেকে | ✅ |
| [GitLab CI](https://devopsplatforms.com/buying-guides/best-ci-cd-platforms) | Free 400 compute minute/মাস; hosted Windows runner সীমিত/beta — JDM-এর জন্য GitHub-এর চেয়ে দুর্বল | ✅ |
| [Jenkins](https://devopsplatforms.com/buying-guides/best-ci-cd-platforms) | Self-hosted CI server (MIT); নিজের Windows machine agent হিসেবে যোগ করতে হয় — machine না থাকলে কাজে আসে না | ✅ |

নিয়ম (owner-এর): local check আগে, fix confirm হলে CI **একবার** প্রতি milestone —
বারবার CI run নয়।

## ৪. VM (পুরো আসল Windows Linux-এর ভিতরে)

| Tool | কাজ | Free |
|---|---|---|
| [QEMU + KVM](https://www.opensourcefeed.org/software/qemu-kvm/) | Linux-এ পুরো Windows guest; KVM থাকলে near-native speed. Windows licence/ISO নিজের লাগবে; এই VM-এ KVM আছে কিনা যাচাই হয়নি, QEMU installed নেই | ✅ |
| [VirtualBox](https://altaitools.com/top/best-windows-emulators/) | GUI VM, snapshot; base package GPL free. Windows licence আলাদা | ✅ |
| [Docker (Windows container)](https://www.docker.com/blog/dockerforws2016/) | **Linux host-এ Windows container চলে না** — container host kernel share করে. Linux Docker দিয়ে শুধু Linux test/build environment হয়, Windows GUI নয় | ✅ |
| [BrowserStack](https://www.browserstack.com/pricing) | আসল device/browser cloud; Live $12.50/মাস থেকে, Automate Desktop $99/মাস থেকে. Desktop .exe test-এর জন্য নয়, browser/extension-এর জন্য | ❌ |
| [Sauce Labs](https://diffy.website/percy-alternatives/) | Browser/device cloud + visual; free tier নেই, trial আছে | ❌ |

## ৫. Browser extension test

| Tool | কাজ | Free |
|---|---|---|
| [Playwright (bundled Chromium)](https://playwright.dev/python/docs/chrome-extensions) | MV3 extension load করে service worker, content script, storage, video panel test; persistent context + `channel: 'chromium'` লাগে. Branded Chrome/Edge `--load-extension` flag সরিয়ে দিয়েছে, তাই bundled Chromium-ই পথ. Toolbar icon click test হয় না — ✕ toggle logic unit test + manual | ✅ |
| [Puppeteer + Chrome for Testing](https://extenify.app/blog/browser-two-week-release-cycle-for-extensions) | Chrome for Testing build-এ extension load; Playwright-এর বিকল্প | ✅ |
| [Mozilla web-ext](https://extensionworkshop.allizom.org/documentation/develop/getting-started-with-web-ext/) | Firefox extension lint + temporary load + auto-reload; `web-ext lint` manifest ভুল ধরে | ✅ |
| Node unit test (আছে) | Protocol/format parse logic; আসল browser আচরণ প্রমাণ করে না | ✅ |
| Selenium / WebDriver BiDi | `webExtension.install` দিয়ে extension বসানো; setup Playwright-এর চেয়ে ভারী | ✅ |

## ৬. Screenshot diff / visual regression

| Tool | কাজ | Free |
|---|---|---|
| [ImageMagick compare](https://harvard-lil.github.io/binoc/core-developers/research/format-aware-diff-tools/) | দুই screenshot-এর pixel diff, AE/RMSE/SSIM metric, diff image. এই VM-এ installed নেই | ✅ |
| [pixelmatch](https://harvard-lil.github.io/binoc/core-developers/research/format-aware-diff-tools/) | JS visual-regression default; Playwright snapshot-এর ভিতরেও থাকে | ✅ |
| [odiff](https://verificationtools.app/compare/imagemagick-compare-vs-odiff) | দ্রুত screenshot diff, JSON output, ignore region | ✅ |
| dssim | Perceptual (SSIM) diff; font anti-aliasing noise-এ pixelmatch-এর চেয়ে সহনশীল | ✅ |
| Playwright `toHaveScreenshot()` | Browser/extension UI-এর baseline screenshot compare | ✅ |
| [Percy](https://diffy.website/percy-alternatives/) | Cloud visual review; free 5,000 screenshot/মাস, paid $199/মাস থেকে. Desktop window নয়, মূলত web | ✅ |
| [Chromatic](https://diffy.website/percy-alternatives/) | Storybook component visual test; free 5,000 snapshot/মাস. JDM desktop UI-তে সরাসরি কাজে আসে না | ✅ |

সতর্কতা: Wine screenshot আর আসল Windows screenshot font/DPI-তে আলাদা হবে —
diff baseline একই environment-এ (Wine vs Wine, CI Windows vs CI Windows) রাখতে হবে,
নইলে প্রতিবার false alarm।

## ৭. Installer compile (Linux থেকে)

| Tool | কাজ | Free |
|---|---|---|
| [NSIS makensis](http://nsis.sourceforge.net/Docs/AppendixG.html) | Native Linux compiler দিয়ে Windows installer .exe; **এই VM-এ installed, JDM-এর বর্তমান installer এটা দিয়েই** | ✅ |
| [Inno Setup via Wine](https://git.blizzard.systems/github-mirrors/operese/src/commit/01fa393a497428da3419a2999eb1601a49813f55/docs/src/development-environment/building.md?display=source) | Inno-র native Linux build নেই; Wine-এ ISCC.exe চালিয়ে compile, বা Docker image `amake/innosetup`. Wine install হলেই সম্ভব | ✅ |
| [WiX Toolset](https://en.wikipedia.org/wiki/WiX) | MSI বানায়; Windows-only, নতুন version-এ maintenance fee শর্ত — Linux-এ সরাসরি নয় | ❌ |
| [msitools / wixl](https://github.com/GNOME/msitools) | Linux-native MSI build (WiX XML-এর subset); WiX-এর সব feature নেই | ✅ |
| [cargo-wix](https://@github.com/volks73/cargo-wix) | Rust project থেকে MSI; WiX Windows-only বলে Windows machine/CI লাগে | ✅ |
| [innoextract](https://@github.com/dscharrer/innoextract) | Inno installer না চালিয়ে ভিতরের file list/extract — package compare যাচাইয়ে | ✅ |
| 7-Zip | NSIS installer-এর ভিতরের file list দেখা — install layout compare | ✅ |
| [osslsigncode](https://my-ssl.com/learn/how-to-sign-an-exe-on-linux) | Linux থেকে Authenticode sign/verify; tool free, কিন্তু **code-signing certificate paid** (hardware token/cloud HSM লাগে) — SmartScreen সতর্কতা দূর করতে certificate-ই খরচ | ✅ |

## ৮. Rust cross-build (Linux থেকে Windows .exe)

| Tool | কাজ | Free |
|---|---|---|
| [cargo-zigbuild + Zig](https://microsoft.github.io/RustTraining/engineering-book/ch10-windows-and-conditional-compilation.html) | JDM-এর বর্তমান পথ (`x86_64-pc-windows-gnu`); দ্রুত, Microsoft SDK লাগে না | ✅ |
| [cargo-xwin](https://microsoft.github.io/RustTraining/engineering-book/ch10-windows-and-conditional-compilation.html) | MSVC ABI build Linux থেকে; Microsoft CRT/SDK download করে, Microsoft licence প্রযোজ্য | ✅ |
| MinGW-w64 | GNU toolchain দিয়ে Windows target; clippy Windows target-এ চালাতে লাগে | ✅ |
| cross (Docker) | Container-এ cross-compile; ভারী, zigbuild থাকলে দরকার কম | ✅ |

## ৯. Debug / trace

| Tool | কাজ | Free |
|---|---|---|
| strace | Linux process-এর syscall trace; Wine-এর নিচে file/network সমস্যা দেখতে | ✅ |
| ltrace | Library call trace | ✅ |
| Valgrind | Linux binary-র memory bug; Wine-এর ভিতরে সীমিত/ধীর — Rust-এ মূলত native test binary-তে | ✅ |
| gdb | Crash backtrace; Wine process-এও attach হয় | ✅ |
| `startup.log` / `crash.log` (JDM নিজের) | Owner-এর PC থেকে আসল stage প্রমাণ — এখনো সবচেয়ে নির্ভরযোগ্য Windows evidence | ✅ |

## JDM-এর জন্য সুপারিশ করা pipeline (delivery-র আগে বাধ্যতামূলক)

1. `cargo test` + clippy `-D warnings` + fmt (Linux) — আছে।
2. Extension: Node test + `web-ext lint` (Firefox) + Playwright bundled Chromium-এ
   MV3 load, video panel, format list fixture test।
3. Wine + Xvfb smoke: `JDM.exe` চালু → ১০ সেকেন্ড বেঁচে আছে কিনা → screenshot →
   xdotool দিয়ে Add URL dialog খোলা → screenshot → ImageMagick/odiff diff
   (Wine baseline-এর সঙ্গে)। Crash হলে WINEDEBUG log সহ fail।
4. Installer: makensis compile + 7-Zip দিয়ে ভিতরের file list install-tree-র
   সঙ্গে compare (missing/extra report)।
5. Milestone-এ একবার GitHub Actions `windows-latest`: build, test, NSIS + Inno
   compile, pywinauto/FlaUI দিয়ে main window + dialog, screenshot artifact।
   (আগে owner-এর `gh auth refresh -s workflow` লাগবে।)
6. তারপর owner-এর Windows 10 test — tray, WinDivert, extension আসল Chrome-এ,
   SmartScreen — এগুলো শুধু এখানেই প্রমাণ হয়।

## যা Linux-এ কিছুতেই প্রমাণ হবে না (সৎ সীমা)

- WinDivert kernel driver load/service আচরণ (Wine-এ kernel driver চলে না)।
- আসল tray icon, DWM border/caption রঙ (Windows 10 vs 11 পার্থক্য সহ)।
- SmartScreen / unsigned সতর্কতা, admin UAC prompt-এর আসল রূপ।
- Branded Chrome/Edge-এ extension install prompt ও native messaging আসল পথে।
- YouTube-এর আসল 403/cookie আচরণ — fixture test শুধু logic প্রমাণ করে।
