# 🔬 Study 02/10 — radare2/Rizin-style Static Metadata

> **Clean-room নিয়ম:** কোনো IDM exe/dll/sys চালানো হয়নি, disassembly/decompiled code নেওয়া হয়নি, license bypass দেখা হয়নি। শুধু PE metadata — imports, exports, sections, linked libraries — থেকে design-level শিক্ষা। প্রতিটা তথ্য: ✅ Observed / 🔍 Inference / 🦀 Our design।

## 🛠️ Tool সত্যি কথা

- ✅ **radare2 5.5.0** এই VM-এ পাওয়া গেছে, `rabin2 -j -I/-l/-i/-E/-S` (JSON) দিয়ে 27টা module-এর metadata নেওয়া হয়েছে।
- ✅ Aggregation-এর জন্য নিজের Python script (`study/slice02/analyze.py`, raw ফল `study/slice02/results.json`)।
- ❌ Strings dump, disassembly, decompiler — এই slice-এ ব্যবহারই হয়নি।
- ⚠️ `idmtdi64.sys`-এ rabin2 import পায়নি (0) — এটা parser সীমা হতে পারে, "driver কিছু import করে না" এমন দাবি করা যাবে না।

## 📊 Module Metadata Table (✅ Observed)

| Module | Bits | Size | Imports | Exports | মূল linked libs |
|---|---|---:|---:|---:|---|
| 🦀 IDMan.exe | 32 | 6,726,656 | 634 | 0 | kernel32, user32, gdi32, ws2_32, wininet, shell32, ole32 |
| 🟪 IDMMsgHost.exe | 32 | 39,168 | 84 | 4* | kernel32, advapi32, ole32 |
| 🦀 idmBroker.exe | 32 | 156,984 | 138 | 0 | kernel32, user32, ole32/oleaut32 |
| 🔗 IDMGrHlp.exe | 32 | 519,992 | 345 | 0 | wininet, urlmon, user32, gdi32 |
| 🦀 IDMIntegrator64.exe | 64 | 27,864 | 59 | 4* | kernel32, advapi32, shell32 |
| 🦀 MediumILStart.exe | 32 | 53,000 | 60 | 0 | kernel32, ole32 |
| 📖 IEMonitor.exe | 32 | 384,312 | 347 | 0 | wininet, user32, gdi32, ole32 |
| 🦀 downlWithIDM64.dll | 64 | 159,288 | 156 | 4 | wininet, ole32, advapi32 |
| 🎬 idmbrbtn64.dll | 64 | 244,080 | 177 | 11 | user32, gdi32, msimg32, ole32 |
| 🦊 idmcchandler2_64.dll | 64 | 461,848 | 173 | 8 | wininet, user32, advapi32, shell32 |
| 🦊 idmcchandler7_64.dll | 64 | 753,976 | 170 | 14 | wininet, user32, advapi32, shell32 |
| 🔗 IDMGetAll64.dll | 64 | 95,800 | 134 | 4 | wininet, ole32, advapi32 |
| 📖 IDMIECC64.dll | 64 | 672,680 | 223 | 6 | wininet, ws2_32, urlmon, user32 |
| 🟦 IDMNetMon64.dll | 64 | 627,568 | 243 | 7 | ws2_32, psapi, user32, advapi32 |
| 🖱️ IDMShellExt64.dll | 64 | 37,632 | 62 | 9 | shell32, shlwapi, advapi32 |
| 🎬 IDMVMPrs64.dll | 64 | 410,568 | 63 | **645** | শুধু msvcrt + kernel32 |
| 🎬 idmvs.dll | 32 | 21,248 | 18 | 10 | শুধু msvcrt + kernel32 |
| 🦀 idmfsa.dll | 32 | 92,416 | 126 | 4 | kernel32, rpcrt4, ole32 |
| 📂 IDMFType64.dll | 64 | 52,240 | 57 | 2 | kernel32, advapi32 |
| 🗄️ idmindex.dll | 32 | 437,272 | 92 | **200** | শুধু msvcrt + kernel32 |
| ⌨️ idmmkb.dll | 32 | 34,104 | 62 | 8 | kernel32, user32, advapi32 |
| 🦊 idmmzcc7_64.dll | 64 | 107,320 | 86 | 5 | kernel32, version, advapi32 |
| 🔒 libssl.dll | 32 | 380,272 | 473 | 499 | libcrypto, kernel32 |
| 🔒 libcrypto.dll | 32 | 1,798,512 | 148 | **4,400** | ws2_32, advapi32, kernel32 |
| 🌐 oldjsproxy.dll | 32 | 45,568 | 94 | 6 | ws2_32, iphlpapi, oleaut32, api-ms-win-* |
| 🟦 idmwfp64.sys | 64 | 187,064 | 124 | 0 | ntoskrnl, fwpkclnt, ndis, netio |
| 🟦 idmtdi64.sys | 64 | 231,776 | 0⚠️ | 0 | (rabin2 পায়নি) |

\* exe-র 4টা export আসলে CRT symbol, আসল interface নয়।

## 🔍 মূল Findings

### 1. মূল app 32-bit, browser-মুখী অংশ 64-bit (✅)
- IDMan.exe, MsgHost, Broker, GrHlp, IEMonitor, OpenSSL — সব 32-bit। Browser-এর ভেতরে ঢোকা DLL (content handler, video button, shell ext, netmon) 64-bit জোড়া আছে।
- 🔍 শিক্ষা: bitness মেলাতে হয় যেখানে code অন্য process-এ load হয়; নিজের process-এ তা লাগে না।
- 🦀 JDM: মূল app 64-bit একটাই; extension + native messaging-এ in-process DLL-ই লাগবে না, তাই 32/64 জোড়ার বোঝা নেই। Shell extension চাইলে শুধু সেটার 64-bit DLL।

### 2. Main exe-তেই network import আছে (✅, আগের inference সংশোধন)
- IDMan.exe: ws2_32 থেকে 23, wininet থেকে 7 import; user32 189, kernel32 218, gdi32 62 — UI-ই সবচেয়ে বড় অংশ, network ছোট কিন্তু সরাসরি।
- প্রায় সব module-এ `LoadLibrary`+`GetProcAddress` আছে (✅) → 🔍 অনেক ক্ষমতা runtime-এ dynamic load হয় (যেমন OpenSSL), তাই import table পুরো ছবি নয়।
- 🦀 JDM: engine আলাদা module হলেও static link (rustls), dynamic loading শুধু WinDivert-এর জন্য।

### 3. দুটো "লুকানো library" export দিয়ে চেনা যায় (✅)
- 🗄️ `idmindex.dll`-এর 200 export-ই `sqlite3_*` — অর্থাৎ ভেতরে **SQLite** embedded। আগের "database নেই, শুধু binary" ধারণা আংশিক ভুল: index/search-এ SQLite আছে, download state binary file-এ।
- 🎬 `IDMVMPrs64.dll`-এর 645 export-এর বড় অংশ `__xml*` — ভেতরে **libxml2** embedded, সঙ্গে MPD (DASH manifest) parser interface। শুধু kernel32+CRT import → খাঁটি parsing, network/UI নেই।
- 🦀 JDM: SQLite history সিদ্ধান্ত ঠিক পথেই আছে; video manifest (MPD/HLS) parsing আলাদা খাঁটি parser module-এ রাখা — IDM-এর এই ভাগটাই world-class।

### 4. COM-ই browser/OS integration-এর ভাষা (✅)
- downlWithIDM, GetAll, ShellExt, idmfsa — export ঠিক 4টা করে: `DllCanUnloadNow/DllGetClassObject/DllRegisterServer/DllUnregisterServer` = classic COM in-process server।
- Content handler-দের export নামেই কাজ বোঝা যায়: observe করা, download link/all, শেষ video ধরা, listener state, tab select।
- idmmkb export: hook install/remove, mouse hook, Alt/Ctrl state → 🔍 keyboard/mouse hook দিয়ে force/prevent-download shortcut।
- 🦀 JDM: COM DLL-এর বদলে MV3 extension + native messaging; hook-এর বদলে extension shortcut + clipboard। একই কাজ, আধুনিক পথ।

### 5. Section আকারে UI-এর ওজন (✅)
- IDMan.exe `.rsrc` 2.28 MB (মোটের ~34%) — icon/dialog/bitmap resource-ই বিশাল; `.text` 3.17 MB।
- idmbrbtn64 `.rsrc` 161,792 / মোট 244,080 (~66%) — video বোতাম মূলত ছবি/skin।
- Parser/index DLL-এ `.rsrc` মাত্র ~1.5–2 KB — কোনো UI নেই, নিশ্চিত।
- 🦀 JDM: resource হালকা রাখা (vector-drawn icon, Direct2D) — installer ছোট রাখার চাবি এখানেই।

### 6. Network monitor + driver জুটি (✅)
- IDMNetMon64: ws2_32 20 import, psapi (process চেনা), `DeviceIoControl` আছে → 🔍 user-mode অংশ driver-এর সঙ্গে কথা বলে, কোন process traffic করছে তা মেলায়।
- idmwfp64.sys: ntoskrnl 92, fwpkclnt 23, ndis/netio — WFP callout driver নিশ্চিত।
- 🦀 JDM: WinDivert (mandatory, user সিদ্ধান্ত) ঠিক এই জুটির জায়গা নেবে — signed তৈরি driver + নিজের user-mode monitor। HTTPS-এর ভেতরের URL driver দেখে না, extension-ই মূল capture।

### 7. পুরনো স্তর এখনো বয়ে বেড়াচ্ছে (✅)
- msvcr90.dll (VS2008 CRT) কয়েকটা DLL-এ, IE module 672 KB, TDI driver, oldjsproxy-তে api-ms-win-* — যুগের পর যুগের compatibility বোঝা।
- 🦀 JDM: এই বোঝা না নেওয়াই আমাদের সুবিধা — IE/TDI/পুরনো CRT বাদ, শুধু আধুনিক পথ।

## 🦀 JDM Design-এ সরাসরি প্রভাব

| শিক্ষা | JDM সিদ্ধান্ত |
|---|---|
| Parser খাঁটি, UI/network ছাড়া | `jdm-parser` crate: MPD/HLS/HTML link, কোনো IO নয় |
| SQLite index-এ ছিলই | SQLite history + search, শুরু থেকেই |
| COM in-process DLL জোড়া | Extension + native messaging, DLL জোড়া নেই |
| Resource-ই আকারের বড় অংশ | Vector icon, ছোট .rsrc, installer হালকা |
| Dynamic load-এ ক্ষমতা লুকানো | Static link সব, শুধু WinDivert dynamic |
| Hook দিয়ে shortcut | Extension command + clipboard monitor |
| NetMon + WFP driver জুটি | WinDivert mandatory + নিজের monitor |

## ❓ অজানা (metadata দিয়ে জানা যায় না)

- Segmentation-এর আসল threshold/নিয়ম, connection বাড়ানো-কমানোর সিদ্ধান্ত।
- Dynamic load করে ঠিক কোন library কখন আনে।
- TDI driver-এর import (rabin2 সীমা)।
- এগুলো আচরণ observation / অন্য slice-এর বিষয়।
