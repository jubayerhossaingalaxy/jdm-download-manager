# 🚀 Jubayer Download Manager — Clean-Room Engine Spec

> 🦀 Rust + Win32/Direct2D/DirectWrite | 🟩 MV3 Extension | 🟦 WinDivert (mandatory) | 🔒 rustls TLS 1.3 | ⚡ HTTP/3 QUIC → HTTP/2 → HTTP/1.1 fallback
>
> **Clean-room নিয়ম:** IDM-এর code, icon, bitmap, language file copy নয়। কোনো IDM exe/dll/sys চালানো হয়নি। শুধু folder inventory, PE header/import metadata, AppData file-এর নাম/আকার, আর publicly জানা আচরণ থেকে design-level শেখা। বাকিটা আমাদের নিজের design।

## 🏷️ Legend — কোনটা কতটা নিশ্চিত

| Mark | অর্থ |
|---|---|
| ✅ **Observed** | File inventory / PE metadata / user-এর দেওয়া tree থেকে সরাসরি দেখা |
| 🔍 **Inference** | নাম, আকার, import দেখে যুক্তিসংগত অনুমান — runtime-এ যাচাই বাকি |
| 🦀 **Our design** | JDM-এর নিজের সিদ্ধান্ত, IDM থেকে নেওয়া নয় |

---

## 1️⃣ Static Evidence Summary

### ✅ Observed — install folder (189 entries, ~32 MB uncompressed)

| ধরন | সংখ্যা | মানে |
|---|---|---|
| `.lng` language | 85 | 🌍 নিজের language-file format, installer + app দুটোই |
| `.dll` | 29 | 🧩 কাজ ভাগ করা: browser, video, shell, network, file-type |
| `.exe` | 8 | মূল app + helper process-রা |
| `.sys` driver | 5 | 🟦 TDI (পুরনো) + WFP (আধুনিক), 32/64/ARM |
| `.crx` / `.xpi` | 2 / 3 | 🟩 Chrome/Edge + Firefox extension প্যাকেজ |
| `.chm` help | 4 | 📖 পুরনো Windows help format |
| `.bmp` toolbar | 6 | 🎨 Toolbar ছবি, HiDPI variantসহ |

- মূল exe ~6.7 MB, **x86, GUI subsystem** — 64-bit Windows-এও মূল app 32-bit, পাশে 64-bit DLL জোড়া জোড়া। ✅
- Installer ~12 MB, PE32 GUI। ✅ (শুধু metadata, চালানো হয়নি)

### ✅ Observed — PE import metadata (design-level)

| Component | Arch | Import দেখে বোঝা যায় |
|---|---|---|
| মূল app | x86 GUI | শুধু Win32 UI স্তর: USER32, GDI32, COMCTL32, COMDLG32, SHLWAPI — network DLL সরাসরি import নেই, অর্থাৎ network অংশ আলাদা module / runtime-loaded 🔍 |
| Browser handler DLL-রা | x86+x64 | WININET + OLE/COM — browser-এর ভেতরে বসে request ধরে ✅ |
| Video button DLL | x86+x64 | GDI32 + MSIMG32 — নিজে আঁকা overlay বোতাম 🔍 |
| Video parser / stream DLL | x86+x64 | শুধু KERNEL32 + CRT — খাঁটি parsing logic, UI/network নেই ✅ |
| Network monitor DLL | x86+x64 | WS2_32 + PSAPI + PROPSYS — কোন process কোন connection, তা চেনে 🔍 |
| Shell extension | x86+x64 | SHELL32 + SHLWAPI — Explorer right-click menu ✅ |
| Native messaging host | x86, ~39 KB | ছোট, OLE/COM — extension ↔ app সেতু ✅ |
| Site grabber helper | x86 | WININET + urlmon + COMDLG — আলাদা process-এ crawl 🔍 |
| WFP driver | x86/x64/ARM | fwpkclnt + NETIO + NDIS — Windows Filtering Platform callout ✅ |
| TDI driver | x86/x64 | TDI.SYS — পুরনো স্তর, legacy support 🔍 |
| TLS | x86 | OpenSSL libssl/libcrypto আলাদা DLL হিসেবে ✅ |
| Proxy script DLL | x86 | আধুনিক api-ms-win-* — PAC script চালানোর আলাদা, নতুন করে লেখা অংশ 🔍 |

**শিক্ষা 🦀:** World-class গঠন = ছোট মূল app + কাজ অনুযায়ী আলাদা module + helper process। একটা module crash করলে পুরো app পড়ে না। JDM-ও এই গঠন নেবে, তবে Rust crate/module হিসেবে, অপ্রয়োজনীয় 32-bit জোড়া ছাড়া (শুধু shell extension-এ 32+64 লাগতে পারে)।

### ✅ Observed — AppData গঠন (নাম/আকার মাত্র, content পড়া হয়নি)

```
AppData/
|-- DwnlData/<user>/        <- 🔍 temp chunk-এর জায়গা (খালি ছিল)
|-- Scheduler/q_1.dt, s_1.dt  <- 🔍 queue/schedule binary state
|-- Grabber/Projects/       <- 🔍 site grabber project
|-- p_proxy0.pac  (49 KB)   <- 🔍 তৈরি করা proxy script
|-- idmfc.dat, defextmap.dat, urlexclist.dat, cnlurllist2.dat
|                           <- 🔍 category / extension-map / exclusion তালিকা
|-- foldresHistory.txt, GlobalErrors.log
```

**শিক্ষা 🦀:** State ছড়ানো binary file-এ — দ্রুত, কিন্তু ভাঙলে উদ্ধার কঠিন, debug কঠিন। JDM নেবে **SQLite** (এক file, transaction, crash-safe) + sparse-file direct write, যাতে temp chunk জোড়া দেওয়ার 99% freeze-ই না থাকে।

---

## 2️⃣ Component Map (JDM) 🦀

```mermaid
graph TD
    EXT[🟩 MV3 Extension<br/>Chrome Edge Firefox] -->|native messaging| HOST[🟪 JDMMsgHost.exe]
    HOST --> APP[🦀 JDM.exe<br/>Win32 Direct2D UI]
    WD[🟦 WinDivert driver<br/>mandatory] --> NETMON[🌐 JDMNetMon<br/>capture outside browser]
    NETMON --> APP
    CLIP[📋 Clipboard monitor] --> APP
    SHELL[🖱️ Shell extension] --> APP
    APP --> ENG[⚡ Engine<br/>HTTP3/2/1.1 FTP]
    ENG --> TLS[🔒 rustls]
    ENG --> FILE[💾 Sparse file<br/>direct write]
    APP --> DB[🗄️ SQLite<br/>history queue state]
    APP --> TRAY[🔔 Tray + toast]
    GRAB[🔗 Site grabber helper] --> APP
```

| JDM file | কাজ | Tech |
|---|---|---|
| `JDM.exe` | মূল UI + engine host | 🦀 Rust, Win32/Direct2D/DirectWrite |
| `JDMMsgHost.exe` + `.json` | Extension সেতু | 🦀 Rust, stdio native messaging |
| `JDMChromeExt.crx` / `JDMEdgeExt.crx` | Browser capture + video বোতাম | 🟩 MV3 |
| `jdmfirefox.xpi` | Firefox capture | 🦊 WebExtension |
| `WinDivert.dll/.sys` | Browser-এর বাইরের capture | 🟦 Signed driver, mandatory, admin at install |
| `JDMNetMon64.dll` | WinDivert traffic বিশ্লেষণ | 🦀 Rust |
| `JDMShellExt64.dll` (+32) | Explorer menu | 🦀 Rust COM |
| `JDMGrHlp.exe` | Site grabber | 🦀 Rust helper process |
| `jdmbrbtn64.dll` | Video overlay বোতাম (native অংশ) | 🦀 Rust |
| `Languages/*.lng` | নিজের লেখা ভাষা file | 🌍 |
| `Toolbar/*.bmp` | নিজে আঁকা toolbar | 🎨 HiDPI |
| `Uninstall.exe` | NSIS | 🗑️ |

Full colorful tree: `JDM-FULL-TREE-COLOR.txt` — file নাম IDM style-এ, `idm` → `jdm`। 🦀

---

## 3️⃣ Engine Logic Spec 🦀

### 3.1 Probe (download শুরুর আগে)
1. `HEAD` বা ছোট `Range: bytes=0-0` request — size, `Accept-Ranges`, ETag, Last-Modified, filename (`Content-Disposition`), MIME।
2. Redirect follow (সর্বোচ্চ 10), cookie/referer extension থেকে এলে সঙ্গে রাখা।
3. Range support না থাকলে single connection, resume বন্ধ — UI-তে স্পষ্ট বলা।
4. ফলাফল SQLite-তে cache, যাতে restart-এ আবার probe না লাগে।

### 3.2 Dynamic Segmentation — মূল logic
> 🔍 Publicly জানা IDM আচরণ: file ভাগ করে parallel connection, ধীর connection-এর বাকি অংশ দ্রুত connection নিয়ে নেয়, সর্বোচ্চ 32 connection। নিচের সংখ্যাগুলো **আমাদের নিজের design** 🦀, IDM-এর ভেতরের সংখ্যা নয়।

- **শুরু:** file size অনুযায়ী connection — <1 MB: 1, <10 MB: 4, <100 MB: 8, বড়: 16, সর্বোচ্চ 32 (user setting)।
- **ভাগ:** সমান ভাগ নয় — প্রথমে মোটামুটি সমান segment, প্রতিটা segment-এর `start/end/downloaded` state।
- **Split নিয়ম:** কোনো connection শেষ হলে, সবচেয়ে বেশি বাকি থাকা চলমান segment-এর **বাকি অংশের অর্ধেক** নতুন connection নেয় — যদি বাকি > 512 KB হয়। এতে শেষ দিকে একটা ধীর connection পুরো download আটকে রাখে না।
- **ধীর connection:** গতি median-এর 25%-এর নিচে 10 সেকেন্ড থাকলে সেই segment ছেড়ে নতুন connection-এ দেওয়া।
- **Server সীমা শেখা:** 403/429/connection reset পেলে সেই host-এর জন্য connection কমিয়ে মনে রাখা (SQLite `host_limits`)।
- **লেখা:** sparse file-এ সরাসরি offset-এ write — temp chunk নেই, stitch নেই, 99% freeze নেই। 💾

### 3.3 Connection Reuse
- একই host-এ keep-alive connection pool; segment শেষ হলে connection ফেলে না দিয়ে পরের segment-এ reuse — TLS handshake বাঁচে। 🔍 (IDM-এর পরিচিত শক্তি)
- HTTP/2 হলে এক connection-এ multiplexed stream; HTTP/3 QUIC হলে stream + 0-RTT চেষ্টা, ব্যর্থ হলে HTTP/2 → HTTP/1.1 fallback। ⚡🦀
- DNS cache + Happy Eyeballs (IPv6/IPv4 race)। 🦀

### 3.4 Resume State
- SQLite `segments` table: download id, start, end, downloaded, etag, last-modified।
- প্রতি 1 সেকেন্ডে বা 1 MB-তে state flush (transaction) — crash/power গেলেও resume।
- Resume-এর আগে ETag/Last-Modified/size মিলিয়ে দেখা; বদলে গেলে user-কে জিজ্ঞেস করে নতুন করে শুরু।
- Pause = connection বন্ধ, state থাকে; Stop = state থাকে, queue থেকে সরে; Delete = state + partial file মোছা (জিজ্ঞেস করে)।

### 3.5 Queue / Scheduler
- একাধিক queue (Main + user-এর তৈরি), প্রতি queue-তে একসঙ্গে কয়টা download চলবে।
- Scheduler: নির্দিষ্ট সময়ে শুরু/বন্ধ, শেষ হলে shutdown/sleep/quit বিকল্প (সতর্কবার্তাসহ)।
- 🔍 IDM-এর Scheduler folder-এ আলাদা binary state দেখা গেছে — আমরা SQLite-তেই রাখব। 🦀

### 3.6 Categories
- Extension অনুযায়ী: Compressed, Documents, Music, Programs, Video + user category।
- প্রতি category-র default save folder; download dialog-এ বদলানো যায়।
- 🔍 IDM-এর category/extension-map data file আলাদা — আমাদেরটা SQLite + settings। 🦀

### 3.7 Speed Limiter
- Global limit + প্রতি-download limit, token-bucket পদ্ধতি।
- UI-তে live speed graph, ETA = বাকি byte / সাম্প্রতিক গড় গতি (EMA smoothing)। 🦀

### 3.8 Error Handling
| অবস্থা | আচরণ 🦀 |
|---|---|
| Link মেয়াদ শেষ (403/410) | Refresh link চাওয়া, state রেখে |
| Server Range দেয় না | Single connection-এ নামা, জানানো |
| Disk full | Pause, জায়গা খালি করতে বলা, state অক্ষত |
| Network গেছে | Auto-retry backoff (5s→15s→60s), queue চলতে থাকে |
| File বদলে গেছে (ETag) | Resume বন্ধ, user সিদ্ধান্ত |
| Antivirus file আটকেছে | Retry + স্পষ্ট message |

---

## 4️⃣ Browser Capture Design 🦀

- **MV3 extension** (Chrome/Edge) + Firefox WebExtension: download link click, right-click menu, page-এর media request পর্যবেক্ষণ।
- **Video বোতাম:** page-এ video element-এর উপর ছোট overlay — click করলে ধরা media URL + cookie/referer native messaging দিয়ে app-এ। Paste-link extraction নয়; browser যা ইতিমধ্যে এনেছে সেটাই ধরা — IDM-এরও মূল কৌশল এটাই 🔍, yt-dlp/ffmpeg লাগে না।
- **Native messaging host:** ছোট exe, length-prefixed JSON, শুধু আমাদের extension ID গ্রহণ করে।
- **Get-all-links:** page-এর সব link তালিকা করে বেছে download। 🔗
- Exclusion তালিকা: কোন site/file-type ধরবে না, user নিয়ন্ত্রণ। 🚫

## 5️⃣ WinDivert Capture (mandatory) 🟦🦀

- User সিদ্ধান্ত (2026-12-29): **optional নয়, সবসময় চালু**, install-এ admin।
- কাজ: browser-এর বাইরের app (Telegram, Store, game launcher) download ধরার সংকেত।
- সীমা সৎভাবে: HTTPS traffic-এর ভেতরের URL দেখা যায় না (encrypted) — host/flow দেখা যায়, তারপর user-কে জানানো / clipboard/manual পথ। Extension-ই মূল capture, WinDivert বাড়তি চোখ।
- ঝুঁকি নোট: কিছু antivirus WinDivert সন্দেহ করতে পারে; signed driver, LGPL license মেনে bundle, About-এ credit।

## 6️⃣ UI Flow Spec 🦀 (IDM feel, নিজের আঁকা)

- **Main window:** menu bar, toolbar (Add URL, Resume, Stop, Stop All, Delete, Options, Scheduler, Grabber), বামে category tree, ডানে download list, নিচে status bar।
- **List column:** File Name, Q, Size, Status, Time Left, Transfer Rate, Last Try Date, Description।
- **Download dialog:** URL, category, save path, filename, Start Now / Later।
- **Progress dialog:** segment grid (প্রতিটা connection-এর অংশ রঙে), speed, ETA, Pause/Resume/Cancel, speed limit।
- **Tray:** minimize → tray, tooltip-এ live অবস্থা, right-click menu। 🔔
- **Theme:** light/dark, Windows theme অনুযায়ী; Direct2D/DirectWrite-এ Bangla shaping ঠিকঠাক। 🌙
- কোনো terminal window নয়, GUI subsystem।

## 7️⃣ Data Design 🦀

| IDM (observed/inferred) | JDM |
|---|---|
| ছড়ানো binary `.dt/.dat` | 🗄️ SQLite এক file |
| Temp chunk + stitch | 💾 Sparse file direct write |
| Registry + binary | SQLite + settings table |
| `.lng` language | 🌍 নিজের `.lng` (নিজের লেখা) |
| CHM help | HTML help |

SQLite table: `downloads`, `segments`, `queues`, `categories`, `host_limits`, `settings`, `history`।

## 8️⃣ Modern Tech Mapping 🦀

| স্তর | IDM | JDM |
|---|---|---|
| ভাষা/UI | C/C++ Win32/GDI | 🦀 Rust + Win32/Direct2D/DirectWrite |
| Protocol | HTTP/1.1 (+2) | ⚡ HTTP/3 QUIC → HTTP/2 → HTTP/1.1 |
| TLS | OpenSSL DLL | 🔒 rustls TLS 1.3 |
| Compression | Brotli | 🗜️ Brotli + Zstd |
| Extension | MV2/MV3 মিশ্র legacy | 🟩 MV3 + Firefox |
| Driver | নিজের WFP/TDI (paid signing) | 🟦 WinDivert signed (mandatory) |
| Data | Binary + Registry | 🗄️ SQLite |
| File write | Temp chunk stitch | 💾 Sparse direct |
| IE অংশ | এখনো আছে | ❌ নেই, আধুনিক যুগ |

## 9️⃣ Phased Build Plan 🦀

| Phase | কাজ | প্রমাণ |
|---|---|---|
| 1 | Engine core: probe, segmentation, resume, sparse write + test | Unit test, local server test |
| 2 | Main UI: toolbar/category/list/dialog, tray | Screenshot, Windows exe |
| 3 | Extension + native messaging + video বোতাম | Browser test (user) |
| 4 | Queue/scheduler/categories/limiter/clipboard | Test + screenshot |
| 5 | WinDivert mandatory capture + admin installer | User Windows test |
| 6 | Languages (EN/BN আগে), toolbar art, help, polish | Installer exe |
| 7 | Grabber, shell extension, বাকি ভাষা | Installer exe |

প্রতি phase-এ: zero warning, test pass, Windows installer/portable exe, live milestone update।

---

## ❓ যা এখনো অজানা (runtime observation-এর পর, 2026-12-29 update)

> Study-15–41 (27টা ProcMon log) দিয়ে আগের অজানা প্রশ্নের বেশিরভাগের উত্তর এসেছে — নিচে Runtime Update অংশ দেখুন। **চূড়ান্ত সিদ্ধান্ত: split-এর মূল শর্ত file আকার নয়, server-এর Range/resume সমর্থন; BDIX Range দেয় বলে split হয়, Range না থাকলে 200 MB-ও 1 connection (study-41)।** বাকি যা আছে, কোনোটাই build-এর বাধা নয়। আনুমানিক সম্পূর্ণতা **প্রায় 91%** (হিসাব study-completeness-audit.md-এ)।

- 32-cap-এর ভেতরে connection বাড়ানোর সঠিক নিয়ম — নিজের সংখ্যা test-এ টিউন হবে।
- Native messaging host process log-এ কেন দেখা যায়নি (study-31/32) — design বদলায় না।
- Scheduler/queue-এর edge case আচরণ — বানানোর পর test।
- HLS audio/video আলাদা track কিনা — manifest parser বানানোর সময় site test-এ যাচাই।
- WinDivert দিয়ে বাইরের app capture বাস্তবে কতটা নির্ভরযোগ্য — JDM বানানোর পর user test-ই প্রমাণ।

> সারকথা: গঠন আর logic-এর শিক্ষা নেওয়া হয়েছে, code নয়। JDM হবে IDM-feel, ভেতরে আধুনিক Rust। 🦀

---

## 🐉 Ghidra Study Update (2026-12-29)

Full findings: `docs/ghidra-study-findings.md` — Ghidra 11.3.2 headless, 7 binary analyzed, no code copied, nothing executed.

Design নিশ্চিত/বদল:
- ✅ Engine raw Winsock select-based, WinINet শুধু URL/cookie helper — JDM thread-per-segment/event-loop সিদ্ধান্ত ঠিক আছে।
- ✅ Timer-tick state machine (SetTimer 91, SendMessage 1,280 ref) — JDM 250ms tick রাখা।
- ✅ idmindex.dll আসলে SQLite — JDM SQLite সিদ্ধান্ত industry-মিল।
- ✅ Video parser = libxml2 + MPD entry, খাঁটি parsing — JDM আলাদা manifest parser module।
- ✅ Extension MV3-তে capture logic-এর বড় অংশ, MsgHost পাতলা সেতু — একই তিন স্তর।
- ⚠️ Hook/ReadProcessMemory পথ JDM নেবে না (antivirus/স্থিতি ঝুঁকি); WinDivert + extension + proxy-ই পথ।

---

## 📊 Runtime Observation Update (2026-12-29, study-15–41)

User-এর নিজের PC থেকে 27টা Process Monitor log, design-level বিশ্লেষণ মাত্র — personal/license/URL/cookie value রাখা হয়নি।

**🎛️ Connection setting প্রেক্ষাপট:** IDM default **8 connection**, user সব download-এ **32 set** করেছেন। নিচের সব connection সংখ্যা এই 32-setting-এর ফল, IDM default নয়। JDM সিদ্ধান্ত 🦀: default সংযত (8-এর মতো), user সর্বোচ্চ 32 পর্যন্ত বাড়াতে পারবে।

| পর্যবেক্ষণ ✅ | Design সিদ্ধান্ত 🦀 |
|---|---|
| Range থাকলে split, না থাকলে 100 MB-ও 1 connection (study-18/19) | Probe-এ Range যাচাই-ই segmentation-এর প্রধান শর্ত |
| 1 KB–4 MB single connection পর্যবেক্ষণ (study-22–25, 33–35) | ছোট file-এ সংযত single connection |
| একই 5 MB: Range/BDIX-এ 20 connection, Range ছাড়া 1 (study-19 বনাম 36/37); 50 MB: 81 বনাম 1 (21 বনাম 39); 100/200 MB Range ছাড়া 1 (40/41) | **আকারভিত্তিক threshold সর্বজনীন নয় — Range-ই মূল শর্ত** ✅ |
| BDIX server Range দেয় (user নিশ্চিত) | BDIX-এ আগ্রাসী split-এর কারণ |
| 5 MB-তে 20, 20 MB-তে 56, 50 MB-তে 81 connect (32-setting-এ, study-19–21) | Dynamic split আগ্রাসী, নিজের সংযত ধাপ test-এ টিউন |
| Overlap সর্বোচ্চ ঠিক 32 (study-31), HLS-এও প্রায় 32 (study-30) | User cap-ই সীমা, connection pool/keep-alive |
| Temp chunk + assembly, disk write 1.8–2.7 গুণ (study-15–31) | Sparse-file direct write, assembly/99% freeze নেই |
| HLS segment queue — Vimeoসহ, 222–1,236 segment, median 47.7 KiB–2.49 MiB (study-28–30) | Manifest parser + segment queue, দুই প্রান্তে মানানো |
| HLS assembly `.tmp`/final `.ts` append, write প্রায় 2.0 গুণ (study-29/30) | Segment সরাসরি final offset-এ |
| YouTube capture handoff — chrome সক্রিয়, IDMan প্রায় 3.5s পরে, প্রথম connection প্রায় 0.2s-এ (study-32) | Extension → native messaging → তাৎক্ষণিক probe/segment |
| Chunk log-এ হাজারো ছোট write, Registry state (study-15–41) | SQLite batch flush, DPAPI-তে সংবেদনশীল field |

> সারকথা: runtime প্রশ্নের উত্তর এসে গেছে। বাকি unknown ঐচ্ছিক নিখুঁতকরণ মাত্র — JDM v0.1 build শুরু করার জন্য যথেষ্ট তথ্য আছে, user go-ahead-ই পরের ধাপ।
