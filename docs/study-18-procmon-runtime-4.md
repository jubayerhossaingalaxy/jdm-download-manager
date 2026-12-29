# 🪟 Study 18 — Process Monitor Runtime Observation 4 (Split Threshold)

> Clean-room: শুধু আচরণ/design-level তথ্য। কোনো personal value, URL, cookie, password, license/serial, IP, আসল filename বা user path এখানে রাখা হয়নি। Path generalized। আগের পর্যবেক্ষণ: [study-15](study-15-procmon-runtime.md), [study-16](study-16-procmon-runtime-2.md), [study-17](study-17-procmon-runtime-3.md)

## 📋 Log সারাংশ

| বিষয় | পর্যবেক্ষণ |
|---|---|
| Source | `Logfile_2_tv9k.CSV` |
| Event | 64,058 |
| সময়কাল | প্রায় 144 সেকেন্ড (download অংশ প্রায় 114 সেকেন্ড) |
| Process | শুধু `IDMan.exe` (filter অনুযায়ী) |
| Thread | 6 create / 8 exit |
| Result | 63,136 SUCCESS; বাকি বেশিরভাগ END OF FILE (393) ও NAME NOT FOUND (390) |
| Final file আকার | 104,857,600 byte, ঠিক 100.0 MiB |
| শেষ অবস্থা | Download complete — rename দেখা গেছে ✅ |

## 🔢 Operation হিসাব

| Tool | কাজ | Free |
|---|---|---|
| TCP Receive | 53,649 বার, মোট প্রায় 105.1 MB, median 1,440 byte | ✅ |
| WriteFile | 6,946 বার, chunk data ঠিক 100.0 MiB, median 16 KiB | ✅ |
| RegSetValue | 392 বার | ✅ |
| TCP Connect / Disconnect | 3 / 3 বার, সব একই remote endpoint-এ | ✅ |
| TCP Send | মাত্র 13 বার (শুরুতে ছোট request-ধরনের) | ✅ |
| ReadFile | 406 বার | ✅ |

## 🎯 Split threshold — মূল পর্যবেক্ষণ ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| File আকার | ঠিক 100.0 MiB — study-15/16-এর প্রায় একই আকার |
| Connection | মাত্র 3টা TCP connect; প্রথম 2টা কয়েক সেকেন্ডেই disconnect (probe/redirect-ধরনের 🔍), তৃতীয়টা পুরো download জুড়ে টানা |
| কার্যকর segment connection | 1টা — parallel segment-এর ছাপ নেই |
| Chunk file | মাত্র 1টা segment file (`DwnlData\<user>\<job>\`-এ) |
| Segment লেখা | একটানা sequential offset 0 → 100.0 MiB, backward jump নেই — split হয়নি |
| Chunk log | 174 বার ছোট write (মোট প্রায় 8 KB) |
| Assembly | `.cnv.tmp` assembly নেই — single chunk সরাসরি rename |
| মোট WriteFile | প্রায় 100.0 MiB — final file-এর প্রায় 1 গুণ |

**Inference 🔍:** একই প্রায় 100 MB আকারে study-15-তে 19 chunk ও study-16-তে 32-connection ঢেউ দেখা গেলেও এই log-এ split হয়নি। অর্থাৎ split শুধু file আকারে ঠিক হয় না — server-এর Range/resume সমর্থন (বা per-download connection setting)-ই মূল শর্ত। এই server সম্ভবত Range দেয়নি বা single connection-এ সীমাবদ্ধ ছিল।

**শিক্ষা 🦀:** JDM engine-এ probe-এ Range সমর্থন যাচাই করে তবেই segmentation চালু করতে হবে; Range না থাকলে single connection sequential write — এই log-এর আচরণই সঠিক fallback। Split threshold test করতে হলে একই Range-সমর্থক server থেকে ভিন্ন আকারের file লাগবে, নইলে আকার বনাম server-সীমা আলাদা করা যায় না।

## 🗄️ Settings/state storage ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| মূল জায়গা | Registry-ভিত্তিক state (আগের log-গুলোর মতোই) |
| Update ঘনত্ব | 392 RegSetValue এই capture-এ |
| সংরক্ষিত তথ্যের ধরন | Per-download state ও category/browser-integration ধরনের field (value বাদ) |

**শিক্ষা 🦀:** Registry state-এর ছবি চতুর্থবারও একই। JDM-এ এক SQLite DB — সিদ্ধান্ত অপরিবর্তিত।

## ⚖️ Study 15/16/17-এর সঙ্গে তুলনা

| বিষয় | Study 15 | Study 16 | Study 17 | Study 18 (এই log) |
|---|---|---|---|---|
| Final/received আকার | প্রায় 100 MB final | প্রায় 103.6 MB, চলছিল | প্রায় 10.0 MiB final | ঠিক 100.0 MiB final |
| Event / সময়কাল | 36,117 / প্রায় 51s | 56,378 / প্রায় 113s | 6,407 / প্রায় 11.6s | 64,058 / প্রায় 144s |
| TCP Connect | 39 | 132 (32 করে ঢেউ) | 1 | 3 (কার্যকর 1) |
| Chunk file | 19 | 37 (32 + পরে 5 split) | 1 | 1 |
| Assembly `.cnv.tmp` | ✅ পুরো file পুনর্লিখন | ❌ capture-এ নেই | ❌ দরকার হয়নি | ❌ দরকার হয়নি |
| মোট WriteFile | প্রায় 292 MB (3 গুণ) | প্রায় 104.7 MB (1 গুণ) | প্রায় 10.5 MB (1 গুণ) | প্রায় 100.0 MiB (1 গুণ) |
| Chunk log write | 2,060 | 6,862 | 71 | 174 |
| RegSetValue | 292 | 282 | 95 | 392 |

**নতুন শিক্ষা 🔍:** (১) প্রায় 100 MB file-ও split ছাড়া নামতে পারে — আকার একা threshold নয়, server Range সমর্থনই মূল শর্ত; (২) শুরুতে ছোট probe/redirect connection এসে বন্ধ হয়ে মূল connection টানা চলতে পারে; (৩) single chunk হলে assembly পুনর্লিখন হয় না, write 1 গুণ — study-17-এর ছবি বড় file-এও নিশ্চিত হলো।

## ❓ এখনো অজানা

| বিষয় | কারণ |
|---|---|
| আসল split threshold | Range-সমর্থক একই server থেকে 1/2/5/20/50 MB test log লাগবে |
| এই server Range দিয়েছে কিনা | Log থেকে সরাসরি নিশ্চিত নয়, আচরণ থেকে inference |
| Site অনুযায়ী video capture | এই log-এও browser process ছিল না |
