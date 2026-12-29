# 🪟 Study 17 — Process Monitor Runtime Observation 3 (Split Threshold)

> Clean-room: শুধু আচরণ/design-level তথ্য। কোনো personal value, URL, cookie, password, license/serial, IP, আসল filename বা user path এখানে রাখা হয়নি। Path generalized। আগের পর্যবেক্ষণ: [study-15](study-15-procmon-runtime.md), [study-16](study-16-procmon-runtime-2.md)

## 📋 Log সারাংশ

| বিষয় | পর্যবেক্ষণ |
|---|---|
| Source | `Logfile-127e1dc1.CSV` |
| Event | 6,407 |
| সময়কাল | প্রায় 11.6 সেকেন্ড (download অংশ প্রায় 3.2 সেকেন্ড, বাকিটা completion-পরবর্তী যাচাই) |
| Process | শুধু `IDMan.exe` (filter অনুযায়ী) |
| Thread | 4 create / 2 exit |
| Result | 6,071 SUCCESS; বাকি বেশিরভাগ NAME NOT FOUND (272, optional setting খোঁজা) |
| Final file আকার | 10,490,314 byte, প্রায় 10.0 MiB (PDF ধরনের file 🔍) |
| শেষ অবস্থা | Download complete — rename ও cleanup দেখা গেছে ✅ |

## 🔢 Operation হিসাব

| Tool | কাজ | Free |
|---|---|---|
| TCP Receive | 3,616 বার, মোট প্রায় 10.5 MB, median 1,440 byte | ✅ |
| WriteFile | 1,186 বার, মোট প্রায় 10.5 MB, median প্রায় 15.5 KiB | ✅ |
| RegQueryValue / RegSetValue | 258 / 95 বার | ✅ |
| CreateFile / CloseFile | 44 / 37 বার | ✅ |
| TCP Send | মাত্র 4 বার | ✅ |
| TCP Connect / Disconnect | 1 / 1 বার | ✅ |
| SetDispositionInformationEx | 4 বার (cleanup) | ✅ |
| SetRenameInformationFile | 1 বার (final rename) | ✅ |

## 🎯 Split threshold — মূল পর্যবেক্ষণ ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| File আকার | প্রায় 10.0 MiB |
| Connection | মাত্র 1টা TCP connect, 1টা endpoint থেকে receive |
| Chunk file | মাত্র 1টা segment file (`DwnlData\<user>\<job>\`-এ) |
| Segment লেখা | একটানা offset-এ লেখা, সর্বোচ্চ offset প্রায় 10.0 MiB — split-এর ছাপ নেই |
| Chunk log | 1টা `log_<n>.log`-এ 71 বার ছোট write |
| Assembly | `.cnv.tmp` assembly নেই — single chunk সরাসরি rename |
| মোট WriteFile | প্রায় 10.5 MB — final file-এর প্রায় 1 গুণ (assembly পুনর্লিখন নেই) |

**Inference 🔍:** প্রায় 10 MiB আকারে IDM split করেনি — হয় split threshold 10 MiB-এর উপরে, নয়তো এই server Range/resume সমর্থন করেনি, নয়তো per-download connection setting সীমিত ছিল। একটা log দিয়ে তিনটার মধ্যে কোনটা, তা আলাদা করা যায় না।

**শিক্ষা 🦀:** JDM spec-এর size-ভিত্তিক connection ধাপ (ছোট file-এ 1 connection) এই আচরণের সঙ্গে মেলে। Single segment হলে assembly ছাড়াই সরাসরি final file — sparse-file design-এ এটা স্বাভাবিকভাবেই হবে।

## 🗄️ Settings/state storage ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| মূল জায়গা | `HKCU\SOFTWARE\DownloadManager` |
| Per-download state | সংখ্যা-নামের subkey এই log-এ 1টা |
| সংরক্ষিত তথ্যের ধরন | Status, downloaded পরিমাণ, speed, category, queue, URL/header/referer/cookie/auth-সংক্রান্ত field, local path/name (value বাদ) |
| Update ঘনত্ব | 95 RegSetValue এই ছোট capture-এই |

**শিক্ষা 🦀:** আগের দুই log-এর মতোই Registry-তে per-download state। JDM-এ এক SQLite DB — সিদ্ধান্ত অপরিবর্তিত।

## ⚖️ Study 15/16-এর সঙ্গে তুলনা

| বিষয় | Study 15 | Study 16 | Study 17 (এই log) |
|---|---|---|---|
| Final/received আকার | প্রায় 100 MB final | প্রায় 103.6 MB, চলছিল | প্রায় 10.0 MiB final |
| Event / সময়কাল | 36,117 / প্রায় 51s | 56,378 / প্রায় 113s | 6,407 / প্রায় 11.6s |
| TCP Connect | 39 | 132 (32 করে ঢেউ) | 1 |
| Chunk file | 19 | 37 (32 + পরে 5 split) | 1 |
| Assembly `.cnv.tmp` | ✅ পুরো file পুনর্লিখন | ❌ capture-এ নেই | ❌ দরকারই হয়নি (single chunk) |
| মোট WriteFile | প্রায় 292 MB (3 গুণ) | প্রায় 104.7 MB (1 গুণ) | প্রায় 10.5 MB (1 গুণ) |
| Chunk log write | 2,060 | 6,862 | 71 |
| RegSetValue | 292 | 282 | 95 |

**নতুন শিক্ষা 🔍:** (১) প্রায় 10 MiB-এ split হয়নি — threshold-এর নিচের সীমা পাওয়া গেল; (২) single chunk হলে assembly পুনর্লিখনও হয় না, write 1 গুণই থাকে; (৩) বড় file-এ (প্রায় 100 MB) 19–32+ chunk, ছোট file-এ 1 — আকারভিত্তিক segmentation-এর ছবি আরও স্পষ্ট হলো।

## ❓ এখনো অজানা

| বিষয় | কারণ |
|---|---|
| আসল split threshold | 10 MiB-এ split হয়নি, প্রায় 100 MB-তে হয়েছে — মাঝের সীমা জানতে একই ধরনের server থেকে 20 MB / 50 MB test লাগবে |
| Range সমর্থন বনাম threshold | এই server Range দিয়েছে কিনা log থেকে নিশ্চিত নয় |
| Site অনুযায়ী video capture | এই log-এও browser process ছিল না |
