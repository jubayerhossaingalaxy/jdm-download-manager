# 🔗 Study 04/10 — Dependency Analysis (Dependency Walker style)

> 🦀 Jubayer Download Manager clean-room study | Import table থেকে DLL dependency graph
> 🚫 কোনো IDM exe/dll/sys চালানো হয়নি, code copy নয় — শুধু PE metadata (import/delay-import/export count, arch, subsystem)।
> চিহ্ন: ✅ Observed (metadata-তে দেখা) · 🔍 Inference (যুক্তিসঙ্গত অনুমান) · 🦀 Our design (JDM-এর সিদ্ধান্ত)

---

## 1️⃣ সারসংক্ষেপ ✅

- মোট **42টি PE file** বিশ্লেষণ: **27 x86, 14 x64, 1 ARM64** (শুধু WFP driver)।
- Subsystem: **35 GUI, 5 native (driver), 2 console** (`idmftype.dll` জোড়া — DLL হয়েও console subsystem, পুরনো build অভ্যাস 🔍)।
- **সবচেয়ে বড় শিক্ষা:** নিজেদের module-গুলোর মধ্যে static import edge প্রায় নেই বললেই চলে — একমাত্রটি `libssl.dll → libcrypto.dll` (434 symbol)। বাকি সব module শুধু Windows system DLL import করে।
- 🔍 অর্থাৎ module-গুলো পরস্পরকে সরাসরি link করে না; যোগাযোগ **runtime loading + COM + IPC/registry** পথে — মূল app একটা hub, বাকিরা স্বাধীন plugin-ধাঁচের টুকরো।
- কোনো .NET, webview, Direct2D/DirectWrite বা SQLite import নেই — UI পুরোপুরি **Win32 + GDI + COMCTL32**, TLS **OpenSSL**।

## 2️⃣ Dependency Graph 🌳

```mermaid
graph TD
    APP[🦀 IDMan.exe<br/>x86 GUI hub] -.runtime নাম-উল্লেখ.-> HND[🟩 Browser handler DLLs<br/>COM + WININET]
    APP -.runtime.-> VID[🎬 IDMVMPrs / idmvs<br/>খাঁটি parser leaf]
    APP -.runtime.-> MON[🌐 IDMNetMon<br/>WS2_32 + PSAPI]
    APP -.runtime.-> TLS[🔒 libssl.dll]
    TLS -->|একমাত্র static internal edge| CRY[🔒 libcrypto.dll]
    APP -.delay-load.-> NET[🌐 WS2_32 + WININET]
    APP --> UI[🖼️ USER32/GDI32/COMCTL32]
    HND --> COM[🧩 OLE32/OLEAUT32 COM]
    MON -.-> DRV[🟦 WFP/TDI kernel driver]
    DRV --> KERN[⬛ ntoskrnl + fwpkclnt/NDIS/NETIO]
    INT[🛠️ IDMIntegrator64] -.registration.-> HND
    INT -.registration.-> DRV
```

> ⚠️ Runtime নাম-উল্লেখ = file-এর bytes-এ অন্য module-এর নাম পাওয়া গেছে। এটা LoadLibrary-ও হতে পারে, registration/uninstall তালিকাও হতে পারে — তাই 🔍 Inference, নিশ্চিত edge নয়।

## 3️⃣ স্তরভিত্তিক বিশ্লেষণ

### 🦀 মূল app — একটাই hub ✅
- `IDMan.exe` (x86, 6.7 MB): KERNEL32(218), USER32(189), GDI32(62), ADVAPI32(39) static; **WS2_32(23), WININET(7), SHELL32(20), OLE32(32), OLEAUT32(26) delay-load**।
- 🔍 Network আর COM delay-load = startup হালকা রাখা, দরকার পড়লেই লোড। UI import-এর পরিমাণই বলে মূল app-এই UI + engine-এর বড় অংশ।
- নিজের কোনো DLL static import করে না, অথচ bytes-এ 32টি নিজের module-এর নাম আছে — hub হিসেবে সবাইকে runtime-এ ডাকে/নিবন্ধন করে 🔍।

### 🟩 Browser handler — COM-ভারী, network-হালকা ✅
- `downlWithIDM`, `IDMGetAll`, `idmcchandler2/7`, `IDMIECC` (প্রতিটা x86+x64 জোড়া): OLE32/OLEAUT32 COM import প্রধান, WININET মাত্র 1–7 symbol।
- 🔍 এরা নিজে download করে না; browser থেকে link ধরে COM/IPC দিয়ে মূল app-কে হস্তান্তর করে। ছোট WININET ছোঁয়া সম্ভবত URL/cookie যাচাইয়ের জন্য।
- `idmbrbtn` (video বোতাম): network import **শূন্য**, USER32(53)+GDI32(18) — খাঁটি overlay UI টুকরো ✅।

### 🎬 খাঁটি leaf module — সেরা design শিক্ষা ✅
- `IDMVMPrs.dll` জোড়া: শুধু KERNEL32 + CRT, অথচ **645 export** — বড় parsing library, বাইরের জগতের সঙ্গে সম্পর্ক নেই।
- `idmindex.dll`: KERNEL32+CRT, **200 export**। `idmftype` জোড়া ও `idmvs.dll`-ও একই ধাঁচ।
- 🦀 শিক্ষা: parsing/logic আলাদা খাঁটি crate-এ রাখলে test সহজ, crash ঝুঁকি কম, browser process-এ ঢুকলেও নিরাপদ।

### 🌐 Network monitor + driver ✅
- `IDMNetMon` জোড়া: WS2_32(20), PSAPI(2), PROPSYS(1) — socket পর্যবেক্ষণ + কোন process তা চেনা 🔍।
- WFP driver (x86/x64/ARM64): `fwpkclnt.sys`(23), NDIS(5), NETIO(4), ntoskrnl — আধুনিক WFP callout ✅।
- TDI driver (x86/x64): `TDI.SYS`(3) — পুরনো স্তর, legacy বোঝা ✅। JDM-এ TDI নয়, WinDivert (WFP-ভিত্তিক) 🦀।

### 🔒 OpenSSL — একমাত্র third-party জোড়া ✅
- `libssl.dll` → `libcrypto.dll`(434); libcrypto-র **4400 export**, libssl-র 499।
- মূল app এদের static import করে না, নাম runtime-এ উল্লেখ আছে — দরকারে লোড 🔍।
- 🦀 JDM: rustls static link, আলাদা TLS DLL-ই থাকবে না।

### 🧰 ছোট helper-রা ✅
- `IDMMsgHost.exe` (39 KB): KERNEL32+CRT+সামান্য COM, UI/network শূন্য — native messaging host যত ছোট হওয়া উচিত ঠিক ততটাই।
- `MediumILStart.exe`: শুধু KERNEL32+OLE32(3) — integrity-level launcher এককাজের টুকরো।
- `IDMShellExt` জোড়া: SHELL32(3)+SHLWAPI(1), COM import ছাড়াই 9 export — হালকা shell extension 🔍।
- `oldjsproxy.dll`: সবার থেকে আলাদা — অনেক `api-ms-win-*` API-set + ntdll, delay-load WS2_32/IPHLPAPI। 🔍 নতুন toolchain-এ বানানো আলাদা প্রজন্মের component (proxy PAC)।

### ⚠️ CRT বিশৃঙ্খলা — legacy ঝুঁকি ✅
| CRT | Module সংখ্যা |
|---|---|
| msvcrt.dll (system CRT) | 23 |
| কোনো CRT import নেই (static/none) | 16 |
| MSVCR90.dll (VS2008, 2008 সালের!) | 3 |

- MSVCR90 শুধু তিনটি x64 module-এ (`downlWithIDM64`, `idmcchandler2_64`, `IDMGetAll64`) — পুরনো runtime dependency এখনো বয়ে বেড়াচ্ছে।
- 🦀 JDM: Rust static CRT (`crt-static`) — runtime DLL dependency শূন্য।

## 4️⃣ System DLL ব্যবহারের হার ✅

| DLL | কয়টি module ব্যবহার করে | ভূমিকা |
|---|---|---|
| KERNEL32 | 36 | ভিত্তি |
| ADVAPI32 | 30 | Registry/security 🔍 |
| USER32 | 25 | Win32 UI |
| OLE32 / OLEAUT32 | 23 / 23 | COM — module যোগাযোগের মেরুদণ্ড 🔍 |
| msvcrt | 23 | C runtime |
| GDI32 | 17 | আঁকা (Direct2D নয়) |
| WININET | 13 | Browser-ঘেঁষা HTTP ছোঁয়া |
| SHELL32 | 10 | Explorer integration |
| VERSION | 9 | File version যাচাই 🔍 |
| WS2_32 | 7 | আসল socket engine অল্প জায়গায় |
| COMCTL32 | 2 | Common controls (মূল app + uninstaller) |

🔍 ছবিটা পরিষ্কার: socket-level network মাত্র 7টি module-এ, কিন্তু COM 23টিতে — IDM-এর আসল স্থাপত্য **COM-ভিত্তিক টুকরো + একটা hub**, network তার একটা অংশ মাত্র।

## 5️⃣ পূর্ণ তালিকা (42 PE) 📋

> বন্ধনীতে import করা symbol সংখ্যা। `delay:` = delay-load।

| Module | Arch | প্রধান import | Export |
|---|---|---|---|
| IDMan.exe | x86 | KERNEL32(218) USER32(189) GDI32(62) ADVAPI32(39); delay: OLE32(32) OLEAUT32(26) WS2_32(23) SHELL32(20) WININET(7) | 0 |
| IDMGrHlp.exe | x86 | KERNEL32(131) USER32(124) GDI32(32) OLE32(19) OLEAUT32(15) WININET(1) URLMON(2) | 0 |
| IEMonitor.exe | x86 | KERNEL32(131) USER32(124) GDI32(32) OLE32(18) OLEAUT32(19); delay: WININET(2) | 0 |
| idmBroker.exe | x86 | KERNEL32(94) OLEAUT32(17) ADVAPI32(10) OLE32(9) USER32(7) | 0 |
| IDMIntegrator64.exe | x64 | KERNEL32(30) msvcrt(22) ADVAPI32(4) USER32(2) SHELL32(1) | 4 |
| IDMMsgHost.exe | x86 | KERNEL32(42) msvcrt(35) ADVAPI32(3) OLE32(3) | 4 |
| MediumILStart.exe | x86 | KERNEL32(57) OLE32(3) | 0 |
| Uninstall.exe | x86 | KERNEL32(77) MSVCRT(57) USER32(53) ADVAPI32(17) | 0 |
| downlWithIDM.dll / 64 | x86/x64 | KERNEL32 OLEAUT32(17) OLE32(10) ADVAPI32(9) WININET(2) | 4/4 |
| idmbrbtn.dll / 64 | x86/x64 | USER32(53/54) KERNEL32 GDI32(18) OLEAUT32(12) | 11/11 |
| idmcchandler2.dll / _64 | x86/x64 | KERNEL32 USER32(25) ADVAPI32(15) OLEAUT32(8) WININET(1) | 8/8 |
| idmcchandler7.dll / _64 | x86/x64 | KERNEL32 USER32(26) ADVAPI32(17) OLEAUT32(8) WININET(1) | 14/14 |
| IDMGetAll.dll / 64 | x86/x64 | KERNEL32 OLEAUT32(16) ADVAPI32(8) OLE32(7) WININET(2) | 4/4 |
| IDMIECC.dll / 64 | x86/x64 | KERNEL32 USER32(40) OLEAUT32(25) ADVAPI32(19) WININET(7) WS2_32(1) | 6/6 |
| IDMNetMon.dll / 64 | x86/x64 | WS2_32(20) USER32(34) ADVAPI32(16) OLEAUT32(15) PSAPI(2) | 7/7 |
| IDMShellExt.dll / 64 | x86/x64 | KERNEL32(28) ADVAPI32(14) SHELL32(3) SHLWAPI(1) | 9/9 |
| IDMVMPrs.dll / 64 | x86/x64 | KERNEL32 + CRT মাত্র | 645/645 |
| idmindex.dll | x86 | KERNEL32(78) msvcrt(14) | 200 |
| idmfsa.dll | x86 | KERNEL32(82) ADVAPI32(14) RPCRT4(12) OLEAUT32(11) | 4 |
| idmftype.dll / IDMFType64 | x86/x64 | msvcrt(34) KERNEL32(20) ADVAPI32(3) | 2/2 |
| idmmkb.dll | x86 | KERNEL32(29) msvcrt(17) ADVAPI32(5); delay: VERSION(3) | 8 |
| idmmzcc7.dll / _64 | x86/x64 | KERNEL32 ADVAPI32(3) VERSION(3) USER32(1) | 4/5 |
| idmvs.dll | x86 | KERNEL32(13) msvcrt(5) | 10 |
| oldjsproxy.dll | x86 | api-ms-win-* API-set + ntdll(12); delay: WS2_32(10) OLEAUT32(5) IPHLPAPI(1) | 6 |
| libssl.dll | x86 | libcrypto(434) msvcrt(22) KERNEL32(17) | 499 |
| libcrypto.dll | x86 | msvcrt(65) KERNEL32(46) WS2_32(28) | 4400 |
| idmwfp32/64/AA.sys | x86/x64/ARM64 | ntoskrnl fwpkclnt(23) NDIS(5) NETIO(4) | 0 |
| idmtdi32/64.sys | x86/x64 | ntoskrnl TDI(3) | 0 |

## 6️⃣ JDM-এর জন্য সিদ্ধান্ত 🦀

| IDM-এর ধাঁচ ✅ | JDM-এর পথ 🦀 |
|---|---|
| 42 PE, x86 মূল app, x86+x64 জোড়া সর্বত্র | x64 প্রধান; শুধু shell extension-এ প্রয়োজনে x86 জোড়া |
| Module যোগাযোগ COM + runtime loading | Extension ↔ native messaging; ভেতরে Rust crate, IPC শুধু সীমানায় |
| OpenSSL DLL জোড়া runtime লোড | rustls static — TLS DLL নেই |
| MSVCR90 (2008) এখনো 3 module-এ | Rust `crt-static`, runtime dependency শূন্য |
| GDI UI, Direct2D নেই | Win32 + Direct2D/DirectWrite (Bangla shaping) |
| নিজের WFP+TDI driver | WinDivert signed driver (mandatory), TDI বাদ |
| খাঁটি parser leaf (VMPrs/index) | খাঁটি Rust engine/parser crate — এই শিক্ষাটা হুবহু নেওয়া |
| Delay-load network/COM | Rust-এ দরকারি অংশ lazy init; startup হালকা |
| ছড়ানো binary state | SQLite এক file |

**Dependency লক্ষ্য 🦀:** `JDM.exe` (static সবকিছু) + `JDMMsgHost.exe` + `JDMShellExt64.dll` + `WinDivert.dll/.sys` + extension — IDM-এর 42 PE-র বদলে হাতে-গোনা কয়েকটা, কিন্তু কাজের ভাগ একই যুক্তিতে।

## 7️⃣ সীমা ও অজানা ⚠️

- Import table বলে **কী লোড হয়**, কীভাবে ডাকা হয় তা নয় — runtime loading-এর আসল ক্রম Windows-এ পর্যবেক্ষণ ছাড়া নিশ্চিত নয় 🔍।
- Bytes-এ নাম পাওয়া মানেই LoadLibrary নয়; registration/uninstall তালিকাও হতে পারে।
- COM interface-এর ভেতরের চুক্তি এই slice-এর বাইরে; দরকার হলে আলাদা study slice।
