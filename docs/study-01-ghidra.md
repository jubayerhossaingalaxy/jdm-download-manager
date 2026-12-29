# 🔬 Study 01/10 — Ghidra / Static Analysis (Clean-Room)

> 🦀 **Jubayer Download Manager**-এর জন্য design-level শিক্ষা। IDM-এর code, decompiled output, disassembly, proprietary string, icon বা language file এখানে নেই, নেওয়াও হয়নি। কোনো IDM exe/dll/sys চালানো হয়নি। License/activation অংশ বিশ্লেষণ করা হয়নি।

## 🛠️ Tool সত্যি কথা

| Tool | অবস্থা |
|---|---|
| 🟥 Ghidra | এই VM-এ **available নয়** (`ghidra`/`analyzeHeadless` নেই), তাই Ghidra ব্যবহারের দাবি করা হচ্ছে না |
| 🟩 radare2 5.5.0 | Available; শুধু PE metadata যাচাইয়ে ব্যবহার |
| 🟩 Python `pefile` 2024.8.26 | Section, import/delay-import, export-count, resource-type metadata |
| 🚫 চালানো/decompile-copy | করা হয়নি |

## 🏷️ Legend

| Mark | অর্থ |
|---|---|
| ✅ Observed | PE metadata থেকে সরাসরি দেখা |
| 🔍 Inference | Metadata থেকে যুক্তিসংগত design অনুমান |
| 🦀 Our design | JDM-এর নিজের সিদ্ধান্ত |

---

## 🌳 Full Tree + Tech (এই slice-এ দেখা module)

```text
C:.
|   🦀 IDMan.exe              <- x86 GUI, 6.73 MB, মূল UI + engine orchestration
|   🟪 IDMMsgHost.exe         <- x86, 39 KB, native-messaging সেতু
|   🦀 idmBroker.exe          <- x86, 157 KB, COM broker/helper
|   🔗 IDMGrHlp.exe           <- x86, 520 KB, site-grabber আলাদা process
|   🦀 IDMIntegrator64.exe    <- x64, 28 KB, browser integration helper
|   🦀 MediumILStart.exe      <- x86, 53 KB, integrity-level launcher
|   🎬 idmbrbtn64.dll         <- x64, 244 KB, video overlay button
|   🟩 idmcchandler2_64.dll   <- x64, 462 KB, browser content handler (পুরনো ধারা)
|   🟩 idmcchandler7_64.dll   <- x64, 754 KB, browser content handler (নতুন ধারা)
|   🔗 IDMGetAll64.dll        <- x64, 96 KB, page-এর সব link ধরা, COM
|   🎬 IDMVMPrs64.dll         <- x64, 411 KB, video/manifest parser
|   🟦 IDMNetMon64.dll        <- x64, 628 KB, network monitor
|   🖱️ IDMShellExt64.dll      <- x64, 38 KB, Explorer shell extension, COM
|   🖱️ downlWithIDM64.dll     <- x64, 159 KB, download-menu COM handler
|   📂 IDMFType64.dll         <- x64, 52 KB, MIME <-> extension mapping
|   🦊 idmmzcc7_64.dll        <- x64, 107 KB, Firefox handler
|   🔒 libssl.dll             <- x86, 380 KB, OpenSSL TLS
|   🔒 libcrypto.dll          <- x86, 1.80 MB, OpenSSL crypto
|
+---🌍 Languages              <- এই slice-এ content পড়া হয়নি
\---🎨 Toolbar                <- এই slice-এ asset নেওয়া হয়নি
```

---

## 1️⃣ মূল app: বড়, কিন্তু স্তর ভাগ করা ✅

- মূল exe **x86 GUI subsystem**, 6,726,656 bytes। `.text` প্রায় 3.17 MB, `.rsrc` প্রায় 2.28 MB — অর্থাৎ code-এর পাশাপাশি বিশাল resource অংশ। ✅
- Resource metadata-তে প্রায় **106 dialog, 174 bitmap, 48 icon, 37 string-table** entry দেখা যায়। 🔍 এটা classic Win32 dialog/resource-ভিত্তিক UI-এর ছাপ; আধুনিক retained-mode UI নয়।
- Static import মূলত `KERNEL32` (218), `USER32` (189), `GDI32` (62), registry-র জন্য `ADVAPI32` (39), common-control/dialog ও shell-helper স্তর। ✅
- **Network DLL static import-এ নেই।** `WS2_32` (23), `WININET` (7), OLE/COM ও shell অংশ **delay-import**। ✅
- 🔍 **Logic শিক্ষা:** app দ্রুত খোলে, network/COM স্তর দরকার হলে তবেই load হয়। কোনো optional স্তর অনুপস্থিত থাকলেও মূল UI দাঁড়িয়ে থাকতে পারে।
- Delay-import করা WinINet surface ছোট এবং মূলত URL/cookie সহায়ক ধরনের; socket surface-ও ছোট। 🔍 Transfer engine সম্ভবত নিজের socket স্তরের উপর, browser/WinINet-এর উপর নির্ভরশীল নয় — এটাই segmentation/resume-এর পূর্ণ নিয়ন্ত্রণের ভিত্তি।
- Thread/sync, file, registry, process/IPC ধরনের API import উপস্থিত। ✅ 🔍 মূল process-ই download worker, state persistence, helper process-এর সঙ্গে যোগাযোগ আর UI একসঙ্গে orchestrate করে।

### 🦀 JDM সিদ্ধান্ত
- একটাই x64 Rust binary মূল app; UI **Win32 + Direct2D/DirectWrite**, resource-dialog নির্ভর নয়।
- Engine, capture, parser আলাদা Rust module/crate; network স্তর lazy-init, UI আগে খুলবে।
- নিজের HTTP engine raw connection-এর উপর, যাতে Range, connection reuse, split সিদ্ধান্ত আমাদের হাতে থাকে।

## 2️⃣ Helper process: ছোট, একেকটার এক কাজ ✅

| Helper | আকার | Metadata ছাপ | শিক্ষা |
|---|---:|---|---|
| Native-messaging host | 39 KB | CRT + kernel + সামান্য registry/COM | Extension সেতু পাতলা রাখা ✅ |
| Browser integrator | 28 KB | CRT + kernel + সামান্য registry/shell | Install/integration কাজ মূল app থেকে আলাদা ✅ |
| Integrity launcher | 53 KB | প্রায় শুধু kernel + COM init | Privilege/integrity সমস্যা ছোট launcher দিয়ে সামলানো 🔍 |
| Broker | 157 KB | COM/OLE automation স্তর বেশি | Browser/app-এর মধ্যে মধ্যস্থতাকারী process 🔍 |
| Site grabber | 520 KB | নিজের UI + WinINet/urlmon + COM | Crawl-এর মতো ভারী/ঝুঁকিপূর্ণ কাজ আলাদা process-এ, crash হলে মূল app বাঁচে 🔍 |

### 🦀 JDM সিদ্ধান্ত
- `JDMMsgHost.exe` পাতলা থাকবে: extension message যাচাই করে মূল app-এ পাঠাবে, download logic রাখবে না।
- Grabber ভবিষ্যতে আলাদা helper process; মূল engine-এর সঙ্গে IPC।
- WinDivert mandatory হলেও capture helper আলাদা রাখলে driver/permission ব্যর্থতা মূল UI-কে ফেলবে না — তবে feature হিসেবে তা optional করা হবে না, install-এ admin ধাপ থাকবে।

## 3️⃣ Browser capture স্তর ✅

- Content-handler DLL-র দুই প্রজন্ম পাশাপাশি আছে (প্রায় 462 KB ও 754 KB), দুটোতেই browser-observer/download-action ধরনের export surface, WinINet-এর মাত্র 1টি static import, COM/OLE ও registry স্তর। ✅
- 🔍 **Logic শিক্ষা:** capture logic browser-এর ভেতরে পর্যবেক্ষক হিসেবে বসে; আসল transfer সেখানে হয় না, সিদ্ধান্ত/URL মূল app-এ যায়। পুরনো browser ধারা বাঁচাতে parallel handler রাখা হয়েছে — compatibility-র খরচ।
- Page-link সংগ্রহের DLL ছোট (96 KB), প্রমিত COM server export আকৃতি। ✅
- Firefox handler আলাদা ছোট module (107 KB), প্রায় শুধু kernel/user স্তর। ✅
- Video-button DLL-তে `.rsrc` প্রায় 162 KB, `.text` মাত্র 46 KB; GDI ও alpha-blend স্তর আছে। ✅ 🔍 Overlay বোতাম মূলত asset-ভারী, নিজে আঁকা UI; logic ছোট।

### 🦀 JDM সিদ্ধান্ত
- আধুনিক পথ একটাই: **MV3 extension (Chrome/Edge) + Firefox extension + native messaging**; IE/legacy handler ধারা নেওয়া হবে না।
- Extension শুধু capture করবে — কোন URL, কোন page থেকে, কোন media — transfer সবসময় JDM engine-এ।
- Video overlay extension-এর content-script-এ, নিজের icon/asset দিয়ে।

## 4️⃣ Video/manifest parser: খাঁটি, বিচ্ছিন্ন ✅

- Parser DLL 411 KB, import প্রায় শুধু CRT + `KERNEL32`; UI, network, registry import নেই। ✅
- Export surface বড় (645) এবং তার বড় অংশ XML-parsing ধরনের। ✅ 🔍 DASH/MPD-জাতীয় manifest parse করা এই module-এর কেন্দ্রীয় কাজ; media segment-এর তালিকা বের করে মূল engine-কে দেওয়া হয়।
- 🔍 **Logic শিক্ষা:** অনির্ভরযোগ্য বাইরের manifest parse করা অংশ network/UI থেকে আলাদা — test করা সহজ, ভাঙলে সীমা বোঝা যায়।

### 🦀 JDM সিদ্ধান্ত
- HLS/DASH manifest parser হবে pure Rust module: input text, output segment তালিকা; network নিজে করবে না।
- Fuzz/unit test এই module-এ সবচেয়ে বেশি, কারণ বাইরের data এখানেই প্রথম ঢোকে।

## 5️⃣ Network monitor ও shell স্তর ✅

- Network-monitor DLL 628 KB: socket স্তর (20 import), process-attribution ধরনের স্তর, property-system, COM, সামান্য UI। ✅ 🔍 কোন process কোন connection খুলেছে তা চেনা এবং capture সিদ্ধান্তে ব্যবহার করাই এর কাজ।
- Shell extension মাত্র 38 KB, প্রমিত COM আকৃতি, registry স্তর। ✅
- File-type DLL 52 KB, প্রায় শুধু CRT/kernel, MIME ও extension mapping-এর ছোট export surface। ✅ 🔍 Category সিদ্ধান্তের ভিত্তি আলাদা, পুনর্ব্যবহারযোগ্য mapping স্তর।

### 🦀 JDM সিদ্ধান্ত
- Browser-এর বাইরের capture-এ **WinDivert mandatory** + process attribution; extension তবু browser-এর ভেতরের মূল capture, কারণ HTTPS-এর ভেতরের URL packet স্তরে দেখা যায় না।
- Category mapping data-driven table হবে, code-এ ছড়ানো শর্ত নয়।

## 6️⃣ প্রজন্মের ছাপ ও ঋণ 🔍

- কিছু DLL পুরনো CRT ধারায়, কিছু system CRT-তে; মূল app x86 হলেও পাশে x64 জোড়া। ✅
- 🔍 এটা দীর্ঘদিন ধরে স্তরে স্তরে বেড়ে ওঠা product-এর ছাপ: যা কাজ করে তা রাখা, নতুন browser/OS এলে পাশে নতুন module। শক্তি হলো compatibility, খরচ হলো রক্ষণাবেক্ষণ।
- Section entropy স্বাভাবিক পরিসরে; packer-এর স্পষ্ট ছাপ metadata-তে নেই। 🔍

### 🦀 JDM সিদ্ধান্ত
- শুরু থেকেই এক toolchain, এক architecture (x64), module সীমানা পরিষ্কার — যাতে ২০ বছর পরেও ঋণ না জমে। Shell extension-এ প্রয়োজন হলে তবেই 32-bit জোড়া ভাবা হবে।

---

## 🧠 Engine logic — এই slice থেকে যা দাঁড়ায়

```text
Capture (extension / WinDivert / clipboard)
        |
        v
পাতলা সেতু (native messaging / helper IPC)
        |
        v
মূল app orchestration
   |-- probe: আকার, Range সমর্থন, filename, ETag/Last-Modified
   |-- segmentation: connection ভাগ, ধীর অংশ অন্য connection-কে দেওয়া
   |-- transfer: নিজের socket স্তর, connection reuse, TLS আলাদা স্তর
   |-- state: resume/queue/scheduler persistence
   |-- category: MIME/extension mapping table
        |
        v
Sparse file-এ সরাসরি লেখা (আমাদের উন্নতি, 99% stitch freeze নেই)
```

- ✅ স্তর ভাগ: capture ≠ parse ≠ transfer ≠ UI ≠ state।
- 🔍 মূল app orchestration-এর কেন্দ্র; helper-রা সিদ্ধান্ত নয়, ঘটনা পাঠায়।
- 🦀 State SQLite-তে, temp chunk জোড়া দেওয়ার বদলে sparse-file direct write।

## ❓ যা এই slice-এ জানা যায়নি

- Segmentation-এর আসল threshold: কত আকারে কয় connection, কখন split, ধীর connection কখন বদলি — static metadata থেকে বলা যায় না; runtime আচরণ পর্যবেক্ষণ লাগবে।
- Resume state-এর ভেতরের গঠন ও crash-recovery নিয়ম।
- Site অনুযায়ী video capture-এর edge case।
- Ghidra দিয়ে function-graph স্তরের যাচাই — tool available হলে পরের slice-এ, একই clean-room সীমায়।

## ✅ সারকথা

IDM-এর world-class দিকটা কোনো একটা গোপন algorithm নয়; **ছোট ছোট এককাজের module, পাতলা সেতু, delay-loaded network স্তর, বিচ্ছিন্ন parser, আর মূল app-এর হাতে orchestration** — এই গঠনটাই শিক্ষা। JDM সেই গঠন নেবে আধুনিক Rust-এ: MV3, rustls, HTTP/3→2→1.1, SQLite, sparse file, WinDivert mandatory।
