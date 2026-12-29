# 🪟 Study 20 — Process Monitor Runtime Observation 6 (Split/Range)

> Clean-room: শুধু আচরণ/design-level তথ্য। কোনো personal value, URL, cookie, password, license/serial, IP, আসল filename বা user path এখানে রাখা হয়নি। Path generalized। আগের পর্যবেক্ষণ: [study-15](study-15-procmon-runtime.md), [study-16](study-16-procmon-runtime-2.md), [study-17](study-17-procmon-runtime-3.md), [study-18](study-18-procmon-runtime-4.md), [study-19](study-19-procmon-runtime-5.md)

## 📋 Log সারাংশ

| বিষয় | পর্যবেক্ষণ |
|---|---|
| Source | `Logfile-4b3ca9d9.CSV` |
| Event | 13,363 |
| সময়কাল | প্রায় 30.6 সেকেন্ড (download অংশ প্রায় 0.3–28.9 সেকেন্ড) |
| Process | শুধু `IDMan.exe` (filter অনুযায়ী) |
| Thread | 4 create / 4 exit |
| Result | 13,053 SUCCESS; বাকি বেশিরভাগ NAME NOT FOUND (228) |
| Final file আকার | 20,971,520 byte, ঠিক 20.0 MiB (ZIP ধরনের file 🔍) |
| শেষ অবস্থা | Download complete — assembly, rename ও chunk cleanup দেখা গেছে ✅ |

## 🔢 Operation হিসাব

| Tool | কাজ | Free |
|---|---|---|
| WriteFile | 6,249 বার, মোট প্রায় 40.95 MB, median 1,440 byte | ✅ |
| TCP Receive | 3,548 বার, মোট প্রায় 21.51 MB, median 1,440 byte | ✅ |
| TCP Connect / Disconnect | 56 / 56 বার, ১টা remote endpoint, 56টা আলাদা local endpoint | ✅ |
| TCP Send | 56 বার, প্রতিটা প্রায় 923–926 byte (request-ধরনের 🔍) | ✅ |
| TCP Reconnect | 11 বার | ✅ |
| ReadFile | 130 বার, মোট প্রায় 20.97 MB (assembly পড়া 🔍) | ✅ |
| RegSetValue | 323 বার | ✅ |
| SetRenameInformationFile | 6 বার | ✅ |
| SetDispositionInformationEx | 69 বার (chunk cleanup) | ✅ |

## 🎯 Split/Range — মূল পর্যবেক্ষণ ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| File আকার | ঠিক 20.0 MiB — study-19-এর 5 MiB-এর 4 গুণ |
| Connection | 56টা TCP connect, প্রায় 0.3–18.6 সেকেন্ড জুড়ে ধাপে ধাপে/ঢেউয়ে খুলেছে, শেষে প্রায় 26.8 সেকেন্ডে আরও ১টা |
| একসঙ্গে connection | Connect/disconnect event অনুযায়ী সর্বোচ্চ প্রায় 35টা overlap (disconnect event-এর বিলম্ব/reconnect মিশে থাকতে পারে 🔍) |
| Chunk file | 66টা segment নাম (`DwnlData\<user>\<job>\`-এ, মূল + 65টা ক্রমিক), এর মধ্যে 59টায় data write, 7টায় write হয়নি |
| Segment আকার | সবচেয়ে বড় প্রায় 2.66 MB, তারপর 1.82 / 1.55 / 1.20 / 1.06 MB; শেষের দিকে অনেকগুলো প্রায় 100–265 KB, কয়েকটা মাত্র প্রায় 195–198 byte |
| Split-এর ছাপ | নতুন chunk প্রায় 18.6 সেকেন্ড পর্যন্ত, এমনকি শেষের দিকে প্রায় 26.8 সেকেন্ডেও তৈরি হয়েছে — dynamic split শেষ মুহূর্ত পর্যন্ত চলেছে |
| Chunk log | 1টা log file-এ 1,883 বার ছোট write (মোট প্রায় 68 KB) |
| Assembly | মূল chunk (প্রায় 1.06 MB) rename-এর পর বাকি chunk পড়ে final file-এ append-ধরনের লেখা: 53 write, প্রায় 19.91 MB, প্রায় 28.7–28.9 সেকেন্ডে, সর্বোচ্চ শেষ offset ঠিক 20.0 MiB |
| মোট WriteFile | প্রায় 40.95 MB — final file-এর প্রায় 1.95 গুণ |
| Receive overhead | TCP Receive মোট final-এর চেয়ে প্রায় 2.6% বেশি (header/probe ধরনের খরচ 🔍) |

**Inference 🔍:** Range-সমর্থক server-এ 20 MiB file-এও আগ্রাসী dynamic split হয়েছে — 56টা connection পর্যন্ত খুলেছে, segment আকার ক্রমশ ছোট হয়েছে, শেষ মুহূর্তেও নতুন split হয়েছে। Study-19 (5 MiB-এ 20 connection) আর study-16 (প্রায় 100 MB-তে 32 করে ঢেউ)-এর সঙ্গে মিলিয়ে ছবিটা একই: split-এর মূল শর্ত server-এর Range/resume সমর্থন, file আকার নয় (study-17/18-তে Range ছাড়া 10/100 MiB single connection)। মোট connection সংখ্যা আকারের সরল অনুপাতে বাড়ে না; সময়ের সঙ্গে split হতে হতে বাড়ে।

**শিক্ষা 🦀:** JDM engine-এ (১) probe-এ Range যাচাই-ই segmentation-এর প্রধান শর্ত; (২) connection ধাপে ধাপে বাড়ানো ও ধীর segment split করা IDM-এর প্রমাণিত ছন্দ, তবে ছোট/মাঝারি file-এ 56 connection পর্যন্ত যাওয়া handshake/request খরচে লাভের চেয়ে বেশি হতে পারে — JDM-এর সংযত ধাপ (size-ভিত্তিক উপরের সীমা) যুক্তিযুক্ত; (৩) sparse-file direct write-এ assembly-র প্রায় 1.95 গুণ write ও শেষ মুহূর্তের পুনর্লিখন থাকবে না; (৪) chunk log-এর 1,883 ছোট write-এর বদলে SQLite batch flush।

## 🗄️ Settings/state storage ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| মূল জায়গা | `HKCU\SOFTWARE\DownloadManager` Registry state (আগের log-গুলোর মতোই) |
| Update ঘনত্ব | 323 RegSetValue এই capture-এ |
| সংরক্ষিত তথ্যের ধরন | 1টা per-download সংখ্যা-নামের subkeyসহ per-download state ধরনের field (value বাদ) |

**শিক্ষা 🦀:** Registry state-এর ছবি ষষ্ঠবারও একই। JDM-এ এক SQLite DB — সিদ্ধান্ত অপরিবর্তিত।

## ⚖️ Study 15–19-এর সঙ্গে তুলনা

| বিষয় | Study 15 | Study 16 | Study 17 | Study 18 | Study 19 | Study 20 (এই log) |
|---|---|---|---|---|---|---|
| Final/received আকার | প্রায় 100 MB final | প্রায় 103.6 MB, চলছিল | প্রায় 10.0 MiB final | ঠিক 100.0 MiB final | ঠিক 5.0 MiB final | ঠিক 20.0 MiB final |
| Event / সময়কাল | 36,117 / প্রায় 51s | 56,378 / প্রায় 113s | 6,407 / প্রায় 11.6s | 64,058 / প্রায় 144s | 6,116 / প্রায় 12.4s | 13,363 / প্রায় 30.6s |
| TCP Connect | 39 | 132 (32 করে ঢেউ) | 1 | 3 (কার্যকর 1) | 20 | 56 |
| Chunk file | 19 | 37 (32 + পরে 5 split) | 1 | 1 | 21 নাম, 19টায় write | 66 নাম, 59টায় write |
| Assembly | ✅ পুরো file পুনর্লিখন | ❌ capture-এ নেই | ❌ দরকার হয়নি | ❌ দরকার হয়নি | ✅ append-ধরনের | ✅ append-ধরনের |
| মোট WriteFile | প্রায় 292 MB (3 গুণ) | প্রায় 104.7 MB (1 গুণ) | প্রায় 10.5 MB (1 গুণ) | প্রায় 100.0 MiB (1 গুণ) | প্রায় 9.39 MB (1.8 গুণ) | প্রায় 40.95 MB (1.95 গুণ) |
| Chunk log write | 2,060 | 6,862 | 71 | 174 | 704 | 1,883 |
| RegSetValue | 292 | 282 | 95 | 392 | 164 | 323 |

**নতুন শিক্ষা 🔍:** (১) 20 MiB-তেও 56 connection পর্যন্ত dynamic split — Range থাকলে split আগ্রাসী, আকার বাধা নয়; (২) segment আকার বড় থেকে ক্রমশ ছোট — ধীর/বাকি অংশ বারবার split হওয়ার ছাপ; (৩) assembly append-ধরনের হলেও মোট write প্রায় 1.95 গুণ — sparse-file design-এর যুক্তি আরও শক্ত; (৪) একসঙ্গে connection-এর overlap প্রায় 35 পর্যন্ত দেখা গেছে, তবে reconnect/disconnect বিলম্ব মিশে থাকায় আসল cap এই log থেকে নিশ্চিত নয়।

## ❓ এখনো অজানা

| বিষয় | কারণ |
|---|---|
| Connection সংখ্যার সঠিক নিয়ম ও আসল cap | 5 MiB-এ 20, 20 MiB-তে 56, প্রায় 100 MB-তে 32 করে ঢেউ — গতি/server ভেদে বদলায় বলে মনে হয় 🔍 |
| 1/2 MB file-এর আচরণ | আরও ছোট test log লাগবে |
| Site অনুযায়ী video capture | এই log-এও browser process ছিল না |
