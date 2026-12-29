# 🔬 JDM — Ghidra Clean-Room Study Findings

> **নিয়ম:** কোনো IDM exe/dll/sys চালানো হয়নি। Decompiled code, disassembly, proprietary string, icon/bitmap/language text এখানে নেই। শুধু design/logic স্তরে নিজের ভাষায় সারাংশ। License/serial অংশ পুরোপুরি বাদ।

## 🛠️ Tool আসলে যা ব্যবহার হয়েছে

| Tool | Version | কাজ |
|---|---|---|
| 🐉 **Ghidra headless** | 11.3.2 PUBLIC (2025-04-15), JDK 21 | Function count, call-graph আকার, API reference পরিসংখ্যান, string category count |
| 🐍 pefile | Python 3.12 | PE header, section, import/export, delay-import |
| 🦎 radare2 | 5.5.0 | Install করা, backup হিসেবে; মূল পরিসংখ্যান Ghidra থেকে |

> ✅ **Observed:** Ghidra সত্যিই চালানো হয়েছে — ৭টা binary headless analysis শেষ (মূল exe 371s, browser handler 234s, network monitor 106s)। Latest Ghidra 12.2-তে JDK 25 লাগে বলে JDK 21-এর সঙ্গে মিলিয়ে 11.3.2 নেওয়া হয়েছে।

## 📦 Analyzed Files

| File | Size | SHA-256 (প্রথম 16) | Arch |
|---|---:|---|---|
| IDMan.exe | 6,726,656 | `579375495e314067` | x86 GUI |
| idmcchandler7_64.dll | 753,976 | `d464e8e7c84cb2fc` | x64 |
| IDMNetMon64.dll | 627,568 | `9038cf4b19fa1000` | x64 |
| IDMVMPrs64.dll | 410,568 | `6ff10a3025e0e74b` | x64 |
| idmBroker.exe | 156,984 | `97810e0b3838a7dc` | x86 |
| IDMShellExt64.dll | 37,632 | `48e5c5916f100880` | x64 |
| IDMMsgHost.exe | 39,168 | `dba25a49adb88f67` | x86 |
| idmindex.dll | 437,272 | `1fdb0d5b31e0800` | x86 |
| IDMGrHlp.exe | 519,992 | `b3b6281ea820eae8` | x86 |

## 🐉 Ghidra পরিসংখ্যান

| Module | Functions | Median size | p90 | Max | Call out-degree med/p90/max | Strings |
|---|---:|---:|---:|---:|---|---:|
| 🦀 IDMan.exe | 21,982 | 14 | 277 | 15,085 | 1 / 5 / 114 | 7,385 |
| 🟩 idmcchandler7_64 | 3,690 | 27 | 176 | 36,960 | 1 / 2 / 91 | 930 |
| 🟦 IDMNetMon64 | 938 | 205 | 1,162 | 12,945 | 2 / 9 / 44 | 1,207 |
| 🎬 IDMVMPrs64 | 919 | 156 | 716 | 3,263 | 2 / 9 / 23 | 2,125 |
| 🦀 idmBroker | 634 | 59 | 317 | 4,388 | 1 / 7 / 28 | 407 |
| 🟪 IDMMsgHost | 83 | 35 | 226 | 2,854 | 1 / 5 / 29 | 152 |
| 🖱️ IDMShellExt64 | 59 | 70 | 289 | 466 | 1 / 5 / 9 | 125 |

---

## 1️⃣ মূল Engine — IDMan.exe

- ✅ **Observed:** মূল app **x86, GUI subsystem**, `.text` 3.17 MB, `.rsrc` 2.28 MB (UI resource-ই আকারের বড় অংশ), entropy স্বাভাবিক — packer নেই।
- ✅ **Observed:** Network **delay-load** করা: WS2_32 থেকে মাত্র 23টা function — `socket/connect/send/recv/select/ioctlsocket/gethostbyname` ধাঁচের **raw Winsock, select-based** engine। WinINet থেকে শুধু URL ভাঙা/জোড়া আর cookie helper (7টা) — HTTP নিজের হাতে লেখা।
- 🔍 **Inference:** `select` + non-blocking socket মানে এক thread-এ অনেক connection multiplex করা যায়; `gethostbyname` পুরনো IPv4-কেন্দ্রিক DNS — আধুনিক IPv6/DoH এখানে দুর্বল জায়গা।
- ✅ **Observed:** `CreateThread` reference মাত্র 6 জায়গায়, `SetTimer` 91, `SendMessageA` 1,280 reference — engine/UI সমন্বয় **window message + timer** দিয়ে, thread-per-connection নয়।
- 🔍 **Inference:** State machine timer-tick চালিত: প্রতি tick-এ segment অগ্রগতি, speed হিসাব, UI refresh, scheduler পরীক্ষা — একই ছন্দে।
- ✅ **Observed:** Registry API reference হাজারো (`RegQueryValueExA` 659, `RegSetValueExA` 586) — settings/state-এর বড় অংশ Registry-তে।
- ✅ **Observed:** `GetProcAddress` 336 reference, `LoadLibrary` পরিবার আছে — অনেক feature runtime-এ load হয় (delay-load + plugin ধাঁচ), তাই startup হালকা।
- ✅ **Observed:** File API: `CreateFileW` 116, `ReadFile` 71, `WriteFile` 59, `LockFile/UnlockFile`, `SetFilePointerEx` — বড় file-এর জন্য 64-bit offset, file locking দিয়ে state সুরক্ষা।
- ✅ **Observed:** String category count: http 169, ftp 108, proxy 95, queue 67, grab 66, video 64, auth 49, schedul 43, cookie 38, resume 33, range 25, segment 10 — feature-এর ওজন বোঝা যায়: FTP/proxy/queue/grabber প্রথম শ্রেণির নাগরিক।

### 🦀 JDM design সিদ্ধান্ত
- Raw socket engine-এর বদলে Rust async নয়, **thread-per-segment + channel** অথবা `mio` event loop — দুটোই select-মডেলের আধুনিক রূপ; প্রথম version-এ thread-per-segment সহজ ও নিরাপদ।
- Timer-tick state machine রাখা: 250ms tick-এ speed/ETA/scheduler/UI — IDM feel-এর ছন্দ এটাই।
- Registry-র বদলে SQLite + TOML settings; delay-load ধারণাটা রাখা: WinDivert/extension অংশ আলাদা process/DLL, মূল app হালকা।

## 2️⃣ Browser Handler — idmcchandler7_64.dll

- ✅ **Observed:** Export মাত্র 14টা, নামেই কাজ বোঝা যায়: download-all, download-link, last-video, observe, tab-select, should-load জাতীয় lifecycle hook।
- ✅ **Observed:** 3,690 function কিন্তু median মাত্র 27 byte — বেশিরভাগই ছোট wrapper/thunk; একটা বিশাল function 36,960 byte।
- 🔍 **Inference:** বিশাল function-টা সম্ভবত কেন্দ্রীয় message dispatch / state machine — সব browser ঘটনা এক জায়গায় এসে সিদ্ধান্ত হয়।
- ✅ **Observed:** Shared memory (`CreateFileMapping/MapViewOfFile`), mutex, event, thread (8 জায়গায়) — browser process থেকে মূল app-এ খবর পাঠানো IPC দিয়ে, সরাসরি download এখানে নয়।
- ✅ **Observed:** Video string category 45, http 25 — capture সিদ্ধান্তের কেন্দ্র এই module।

### 🦀 JDM design সিদ্ধান্ত
- Extension → native messaging host → মূল app: একই তিন স্তর, কিন্তু shared memory-র বদলে named pipe + JSON, পরিষ্কার protocol।
- কেন্দ্রীয় dispatch একটাই রাখা, কিন্তু ছোট ছোট function-এ ভাগ করে — 37KB-এর এক function রক্ষণাবেক্ষণের দুঃস্বপ্ন।

## 3️⃣ Network Monitor — IDMNetMon64.dll

- ✅ **Observed:** WS2_32 server ধাঁচ: `socket/bind/listen/accept/WSAEventSelect` — নিজে local server হয়ে শোনে।
- ✅ **Observed:** `SetWindowsHookExW` 5, `SetWinEventHook`, window enumeration, process enumeration (PSAPI), `ReadProcessMemory` — কোন app/window-এর traffic তা চেনার চেষ্টা।
- ✅ **Observed:** Video category string 45, range 7, segment 6, proxy 3, cookie 3 — media stream চেনাই মূল কাজ।
- 🔍 **Inference:** Driver ছাড়াও user-mode hook + local proxy + window পর্যবেক্ষণ মিলিয়ে capture-এর বড় অংশ হয়; kernel driver শেষ আশ্রয়।

### 🦀 JDM design সিদ্ধান্ত
- WinDivert mandatory থাকলেও প্রথমে extension + local proxy পথ; hook/read-process-memory পথ **নেব না** — antivirus ও স্থিতির ঝুঁকি বেশি।

## 4️⃣ Video Parser — IDMVMPrs64.dll

- ✅ **Observed:** 645 export-এর প্রায় সবই **libxml2**-এর (xml/html parser), নিজের export মাত্র দুটো ধাঁচের: MPD parser info আর parse entry।
- ✅ **Observed:** Import শুধু msvcrt + KERNEL32 (23টা) — network নেই, UI নেই, খাঁটি parsing।
- 🔍 **Inference:** DASH/MPD manifest XML parse করে segment তালিকা বের করাই এর কাজ; HLS-এর জন্য আলাদা হালকা parser মূল app/handler-এ থাকতে পারে।

### 🦀 JDM design সিদ্ধান্ত
- MPD/HLS manifest parser আলাদা ছোট Rust module, `quick-xml` বা হাতে লেখা সীমিত parser; ffmpeg/yt-dlp ছাড়াই manifest থেকে segment জোড়া দেওয়া।

## 5️⃣ বাকি Module

- 🟪 **IDMMsgHost.exe** ✅: মাত্র 83 function, stdin/stdout (`GetStdHandle/ReadFile/WriteFile`), overlapped I/O, thread 3 জায়গায় — native messaging-এর পাতলা সেতু। 🦀 JDM-এও একই পাতলা host।
- 🦀 **idmBroker.exe** ✅: COM (ole32/oleaut32), registry-ভারী, message loop — integrity level পেরিয়ে মূল app-এর সঙ্গে কথা বলার মধ্যস্থতাকারী। 🔍 Admin/non-admin সীমানা পার হওয়াই এর অস্তিত্বের কারণ।
- 🖱️ **IDMShellExt64.dll** ✅: মাত্র 59 function, COM class factory export, registry — Explorer context menu-র পাতলা খোলস।
- 🗄️ **idmindex.dll** ✅: 200 export সবই **sqlite3_** — অর্থাৎ IDM নিজেই ভেতরে SQLite ব্যবহার করে (সম্ভবত site/index data-র জন্য)। 🦀 আমাদের SQLite সিদ্ধান্ত তাই industry-মিল।
- 🔗 **IDMGrHlp.exe** ✅: MFC-ধাঁচের UI (USER32 124, GDI32 32), urlmon/ole — site grabber আলাদা app হিসেবে, মূল app ভারী না করে।
- 🎬 **idmbrbtn64.dll** ✅: `.rsrc` 161KB বনাম `.text` 46KB — video button-এর বেশিরভাগই ছবি/resource, logic ছোট।
- ⌨️ **idmmkb.dll** ✅: keyboard/mouse hook export (`InstallHook` ধাঁচ) — hotkey capture আলাদা DLL-এ।
- 🌍 **Extension** ✅: Chrome MV3, service worker, content script সব frame-এ `document_start`, permission: webRequest, downloads, cookies, contextMenus, nativeMessaging, proxy ইত্যাদি; background script 57KB, content script 29KB — capture logic-এর বড় অংশ extension-এই।

## 6️⃣ Engine Logic — সারসংক্ষেপ (নিজের design)

```text
Probe ──► Segment plan ──► select/event loop ──► timer tick (speed/ETA/UI)
  │              │                  │
  │              └─ ধীর segment ভাগ/বদলি (inference: timer-এ সিদ্ধান্ত)
  └─ Range/ETag/cookie/auth ──► resume state (file lock + registry/SQLite)
Queue/Scheduler ──► একই tick-এ পরীক্ষা
Capture: Extension ─► MsgHost ─► মূল app ;  NetMon/WinDivert ─► মূল app
```

- 🔍 **Inference:** Segmentation সিদ্ধান্ত সম্ভবত timer-tick-এ: প্রতি tick-এ প্রতিটা connection-এর গতি মেপে সবচেয়ে ধীর/বড় বাকি অংশ ভাগ করা।
- 🦀 **Our design:** একই ছন্দ, কিন্তু sparse-file direct write, SQLite resume, HTTP/3→2→1.1 fallback, rustls, IPv6 ঠিকঠাক।

## ❓ এখনো অজানা

- আসল split threshold ও connection বাড়ানো-কমানোর সংখ্যা (runtime observation লাগবে)
- কোন site-এ video capture কীভাবে সিদ্ধান্ত নেয় (extension আচরণ Windows-এ দেখতে হবে)
- Scheduler/queue edge case, error পুনঃচেষ্টার ব্যবধান
- WinDivert দিয়ে HTTPS-এর ভেতরের URL দেখা যায় না — extension-ই মূল, এ সীমা আগের মতোই

## 📁 Study artifact

- Ghidra summary JSON: `study/ghidra-out/*.json` (7 file)
- PE metadata: `study/pe_study.json`
- Script: `study/ghidra-scripts/StudySummary.py`, `study/scripts/pe_study.py`
- Extract করা install folder: `study/idm-install/` (চালানো হয়নি)
