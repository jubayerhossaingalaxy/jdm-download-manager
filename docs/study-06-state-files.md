# 🗂️ Study 06/10 — File / Registry Behavior Design

> **দৃষ্টিভঙ্গি:** Process Monitor / Regshot দিয়ে দেখলে কী দেখা যেত, সেই চোখে design শেখা।
> **Clean-room নিয়ম:** কোনো IDM exe/dll/sys চালানো হয়নি, কোনো file-এর content পড়া/copy করা হয়নি।
> শুধু user-এর দেওয়া `IDM.zip` (AppData snapshot)-এর **file নাম + আকার** inventory।
> বাকি সব আমাদের নিজের design। 🦀

## 🏷️ Legend

| চিহ্ন | মানে |
|---|---|
| ✅ Observed | Inventory-তে সরাসরি দেখা (নাম/আকার) |
| 🔍 Inference | নাম/আকার/ publicly জানা আচরণ থেকে যুক্তিসঙ্গত অনুমান |
| 🦀 Our design | JDM-এর নিজের সিদ্ধান্ত |

---

## 1️⃣ ✅ Observed — AppData Inventory (নাম/আকার মাত্র)

মোট **30 file, 1,067,706 bytes** (~1.0 MB)। তার মধ্যে state/data file অল্প,
বেশিরভাগ জায়গা পুরনো Firefox integration component (`idmmzcc5/`)-এর।

```text
IDM/                                   <- AppData root
|   📄 cnlurllist2.dat        3,904 B  <- 🔍 Click'n'Load URL list state
|   📄 defextmap.dat          3,954 B  <- 🔍 default extension→category map
|   📄 foldresHistory.txt        276 B  <- 🔍 save-folder history (নামে typo সহ)
|   📄 GlobalErrors.log         587 B  <- 🔍 error log
|   📄 idmfc.dat              5,141 B  <- 🔍 file category data
|   📄 p_proxy0.pac          49,060 B  <- 🔍 তৈরি করা proxy PAC script
|   📄 urlexclist.dat         3,954 B  <- 🔍 URL exclusion list
|
+---📁 DwnlData/Jubayer/      (খালি)   <- 🔍 temp chunk-এর জায়গা, user অনুযায়ী ভাগ
+---📁 Grabber/Projects/      (খালি)   <- 🔍 site grabber project
+---📁 Scheduler/
|       📄 q_1.dt                 0 B  <- 🔍 queue 1 state (খালি)
|       📄 s_1.dt               316 B  <- 🔍 schedule 1 state
|
\---📁 idmmzcc5/                       <- 🦊 পুরনো Firefox component গুচ্ছ
        chrome/, components/, components2/, components12/
        (.dll ×7, .xpt ×4, .js ×3, .jar, .rdf, icon.png …)
```

### সংখ্যায় ছবিটা

| ধরন | সংখ্যা | 🔍 মানে |
|---|---|---|
| `.dat` | 4 | Category / extension-map / exclusion — ছোট binary table |
| `.dt` | 2 | Queue + schedule state, প্রতি queue/schedule-এ আলাদা file |
| `.pac` | 1 | Proxy script, সবচেয়ে বড় state file (49 KB) |
| `.txt` / `.log` | 2 | Folder history + error log, মানুষ-পড়া যায় এমন |
| Firefox component | ~21 | State নয়, browser integration-এর বোঝা AppData-তে |

**শিক্ষা 🦀:** আসল download state খুবই ছোট (কয়েক KB)। বড় জায়গা নেয়
legacy browser component আর তৈরি-করা proxy script — আধুনিক design-এ
দুটোই AppData-তে এভাবে ছড়িয়ে রাখার দরকার নেই।

---

## 2️⃣ 🔍 Process Monitor / Regshot চোখে — কী দেখা যেত

> এটা চালিয়ে দেখা হয়নি (clean-room: execution নয়)। File গঠন থেকে
> অনুমান — user নিজের Windows-এ ProcMon চালালে যাচাই করা যাবে।

### 📂 File activity (অনুমান)

| মুহূর্ত | 🔍 সম্ভাব্য file ছোঁয়া | কারণ |
|---|---|---|
| App শুরু | `.dat` ×4 পড়া, `Scheduler/*.dt` পড়া | Category/exclusion/queue load |
| Download শুরু | `DwnlData/<user>/`-এ temp chunk তৈরি | Segment অনুযায়ী আলাদা temp file |
| Download চলাকালীন | Temp chunk-এ ঘন ঘন write | প্রতি connection নিজের chunk লেখে |
| Download শেষ | Temp chunk জোড়া দিয়ে final file, temp মোছা | **99% stitch freeze-এর উৎস** ⚠️ |
| Pause/বন্ধ | State file-এ resume তথ্য লেখা | কোথায় থেমেছিল মনে রাখা |
| Scheduler বদল | `q_*.dt` / `s_*.dt` আবার লেখা | প্রতি queue আলাদা file |
| Proxy চালু | `p_proxy0.pac` তৈরি/হালনাগাদ | Browser-কে PAC script দেওয়া |
| Error | `GlobalErrors.log`-এ append | ছোট log, 587 B মাত্র |

### 📝 Registry activity (অনুমান)

- 🔍 Settings-এর বড় অংশ সম্ভবত Registry-তে (install folder/AppData-তে
  settings file-এর অনুপস্থিতি থেকে অনুমান — inventory-তে কোনো
  `settings.*` / `.ini` / `.json` নেই ✅)।
- 🔍 Browser integration, shell extension, autostart — এগুলো স্বভাবতই
  Registry entry (COM registration, Run key, native messaging host পথ)।
- ⚠️ Regshot দিয়ে দেখলে সম্ভবত: install-এ অনেক key, প্রতিদিনের
  ব্যবহারে settings বদলালে ছোট ছোট key write।

**শিক্ষা 🦀:** State তিন জায়গায় ছড়ানো — Registry (settings),
AppData binary (queue/category), temp folder (chunk)। একটা ভাঙলে
বাকিগুলোর সঙ্গে মিল থাকে না, backup/export কঠিন, debug কঠিন।

---

## 3️⃣ 🦀 JDM Design — এক SQLite, পরিষ্কার ভাগ

### নীতি

1. **এক file-এ সব state:** `%APPDATA%\JubayerDownloadManager\jdm.db`
   (SQLite, WAL mode, transaction — crash/power গেলেও অর্ধেক লেখা নয়)।
2. **Temp chunk নেই:** Sparse file-এ সরাসরি offset write —
   `DwnlData` ধারণাটাই বাদ, 99% freeze বাদ। 💾
3. **Registry শুধু যেখানে বাধ্যতামূলক:** Native messaging host
   registration, shell extension COM, autostart Run key, WinDivert
   service — settings কখনোই Registry-তে নয়।
4. **মানুষ-পড়া log:** `logs/jdm.log` ঘূর্ণায়মান (rotation, আকার সীমা),
   error + গুরুত্বপূর্ণ ঘটনা; ব্যক্তিগত URL log-এ নয় (privacy)।
5. **Export/import:** এক click-এ পুরো `jdm.db` backup + settings JSON
   export — IDM-এর ছড়ানো binary-তে যা প্রায় অসম্ভব।

### Folder গঠন (আমাদের)

```text
%APPDATA%\JubayerDownloadManager\
|-- 🗄️ jdm.db                 <- সব state (SQLite WAL)
|-- 🗄️ jdm.db-wal / -shm      <- SQLite নিজে সামলায়
|-- 📄 settings-export.json    <- user export করলে তবেই
|-- 📁 logs/
|       📄 jdm.log            <- ঘূর্ণায়মান log
|-- 📁 grabber/                <- site grabber project (SQLite-তে index)
\-- 📄 proxy.pac               <- দরকার হলে তৈরি, cache হিসেবে
```

### SQLite schema (নিজের design)

| Table | কাজ | IDM-এর কোন ছড়ানো file-এর বদলে |
|---|---|---|
| `downloads` | URL, filename, size, status, category, save path, etag, তারিখ | Binary state + Registry মিশ্রণ |
| `segments` | প্রতি download-এর অংশ: start/end/downloaded | Temp chunk + resume state |
| `queues` | Queue নাম, একসঙ্গে কয়টা চলবে, ক্রম | `Scheduler/q_*.dt` |
| `schedules` | শুরু/বন্ধ সময়, শেষে shutdown/sleep/quit | `Scheduler/s_*.dt` |
| `categories` | নাম, extension তালিকা, default folder | `idmfc.dat` + `defextmap.dat` |
| `exclusions` | কোন URL/host ধরবে না | `urlexclist.dat` + `cnlurllist2.dat` |
| `host_limits` | Host অনুযায়ী শেখা connection সীমা | (IDM-তে অদৃশ্য/অজানা) |
| `settings` | key-value, সব user setting | Registry |
| `folder_history` | সাম্প্রতিক save folder | `foldresHistory.txt` |
| `history` | শেষ হওয়া download-এর record | (ছড়ানো) |

### লেখার নিয়ম (crash-safety)

- Segment progress: প্রতি **1 সেকেন্ডে বা 1 MB**-তে এক transaction flush।
- Status বদল (pause/resume/finish/error): সঙ্গে সঙ্গে transaction।
- App বন্ধের সময়: WAL checkpoint, পরিষ্কার বন্ধ।
- DB ভাঙলে: আগের backup থেকে restore-এর প্রস্তাব, নীরবে data ফেলা নয়।
- Schema version table + migration — update-এ পুরনো DB নিজে থেকে উঠবে।

### Registry — শুধু বাধ্যতামূলক জায়গায়

| কাজ | Registry | বিকল্প আছে? |
|---|---|---|
| Native messaging host (Chrome/Edge) | ✅ লাগবেই | না, browser-এর নিয়ম |
| Shell extension COM | ✅ লাগবেই | না |
| Autostart | Run key | Startup folder shortcut-ও চলবে |
| WinDivert service | ✅ driver service | না |
| সব settings | ❌ নয় | SQLite `settings` table |

---

## 4️⃣ তুলনা এক নজরে

| বিষয় | IDM (✅/🔍) | JDM 🦀 |
|---|---|---|
| State জায়গা | Registry + `.dat/.dt` + temp folder | 🗄️ এক SQLite file |
| Temp chunk | `DwnlData/<user>/`, শেষে stitch | 💾 Sparse direct write, stitch নেই |
| Queue/schedule | প্রতি queue আলাদা `.dt` | `queues` + `schedules` table |
| Category/exclusion | আলাদা `.dat` file | Table, UI থেকে সম্পাদনা |
| Proxy script | AppData-তে 49 KB `.pac` | দরকারে তৈরি cache |
| Browser component | AppData-তে পুরনো Firefox গুচ্ছ | Install folder-এ MV3 extension |
| Backup | ছড়ানো, কঠিন | এক file copy / JSON export |
| Crash recovery | Binary ভাঙলে উদ্ধার কঠিন | WAL transaction, migration |

---

## 5️⃣ ❓ অজানা — user-এর Windows observation লাগবে

- IDM আসলে কোন settings Registry-তে রাখে, কোনটা file-এ — ProcMon/Regshot
  user নিজে চালালে নিশ্চিত হওয়া যাবে (আমরা চালাইনি, clean-room)।
- Temp chunk-এর আসল নামকরণ/আকার download চলাকালীন কেমন — snapshot-এ
  folder খালি ছিল ✅, তাই শুধু অনুমান 🔍।
- Resume state ঠিক কত ঘন ঘন লেখা হয় — আমাদের 1s/1MB নিয়ম নিজের design 🦀।

> সারকথা: IDM-এর state ছোট কিন্তু ছড়ানো; JDM-এর state এক SQLite-তে,
> temp chunk ছাড়া, Registry শুধু বাধ্যতামূলক জায়গায়। 🦀
