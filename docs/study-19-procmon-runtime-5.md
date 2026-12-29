# 🪟 Study 19 — Process Monitor Runtime Observation 5 (Split/Range)

> Clean-room: শুধু আচরণ/design-level তথ্য। কোনো personal value, URL, cookie, password, license/serial, IP, আসল filename বা user path এখানে রাখা হয়নি। Path generalized। আগের পর্যবেক্ষণ: [study-15](study-15-procmon-runtime.md), [study-16](study-16-procmon-runtime-2.md), [study-17](study-17-procmon-runtime-3.md), [study-18](study-18-procmon-runtime-4.md)

## 📋 Log সারাংশ

| বিষয় | পর্যবেক্ষণ |
|---|---|
| Source | `Logfile-e5460f2b.CSV` |
| Event | 6,116 |
| সময়কাল | প্রায় 12.4 সেকেন্ড (download অংশ প্রায় 0.5–7.4 সেকেন্ড) |
| Process | শুধু `IDMan.exe` (filter অনুযায়ী) |
| Thread | 3 create / 2 exit |
| Result | 5,813 SUCCESS; বাকি বেশিরভাগ NAME NOT FOUND (237) |
| Final file আকার | 5,242,880 byte, ঠিক 5.0 MiB (ZIP ধরনের file 🔍) |
| শেষ অবস্থা | Download complete — rename ও chunk cleanup দেখা গেছে ✅ |

## 🔢 Operation হিসাব

| Tool | কাজ | Free |
|---|---|---|
| WriteFile | 2,423 বার, মোট প্রায় 9.39 MB, median 1,440 byte | ✅ |
| TCP Receive | 1,715 বার, মোট প্রায় 5.33 MB, median 1,440 byte | ✅ |
| TCP Connect / Disconnect | 20 / 20 বার, 20টা আলাদা endpoint | ✅ |
| TCP Send | 20 বার, প্রায় প্রতিটা 923 byte (request-ধরনের 🔍) | ✅ |
| ReadFile | 48 বার, মোট প্রায় 4.49 MB (assembly পড়া 🔍) | ✅ |
| RegSetValue | 164 বার | ✅ |
| SetRenameInformationFile | 1 বার (final rename) | ✅ |
| SetDispositionInformationEx | 24 বার (chunk cleanup) | ✅ |

## 🎯 Split/Range — মূল পর্যবেক্ষণ ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| File আকার | ঠিক 5.0 MiB — study-17-এর 10 MiB-এর অর্ধেক |
| Connection | 20টা TCP connect, প্রায় 0.3–6.4 সেকেন্ড জুড়ে ধাপে ধাপে খুলেছে |
| Chunk file | 21টা segment নাম (`DwnlData\<user>\<job>\`-এ, মূল + 20টা ক্রমিক), এর মধ্যে 19টায় data write |
| Segment আকার | সবচেয়ে বড় প্রায় 1.12 MB, তারপর ক্রমশ ছোট — শেষেরগুলো প্রায় 22–55 KB |
| Split-এর ছাপ | নতুন chunk শেষ মুহূর্ত পর্যন্ত (প্রায় 6.4 সেকেন্ডে) তৈরি হয়েছে — dynamic split |
| Chunk log | 1টা log file-এ 704 বার ছোট write |
| Assembly | মূল chunk rename-এর পর বাকি chunk পড়ে final file-এ append-ধরনের লেখা (18 write, সর্বোচ্চ শেষ offset ঠিক 5.0 MiB) |
| মোট WriteFile | প্রায় 9.39 MB — final file-এর প্রায় 1.8 গুণ |

**Inference 🔍:** মাত্র 5 MiB file-এও 20 connection ও dynamic split হয়েছে, অথচ study-17-তে 10 MiB ও study-18-তে 100 MiB file single connection-এ নেমেছে। অর্থাৎ split-এর মূল শর্ত file আকার নয় — server-এর Range/resume সমর্থন। Range থাকলে ছোট file-ও আগ্রাসীভাবে split হয়; Range না থাকলে বড় file-ও single connection। Connection সংখ্যা আকারের সঙ্গে সরল অনুপাতে বাড়ে না (5 MiB-এ 20, প্রায় 100 MB-তে 32 cap)।

**শিক্ষা 🦀:** JDM engine-এ probe-এ Range যাচাই-ই segmentation-এর প্রধান শর্ত; আকার শুধু connection সংখ্যার উপরের সীমা ঠিক করবে, split হবে কিনা তা নয়। ছোট file-এ অতিরিক্ত connection-এর খরচ (TLS handshake, request overhead) লাভের চেয়ে বেশি হতে পারে — JDM-এর size-ভিত্তিক ধাপ এখানে IDM-এর চেয়ে সংযত রাখা যুক্তিযুক্ত। Sparse-file direct write-এ assembly-র 1.8 গুণ write-ও থাকবে না।

## 🗄️ Settings/state storage ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| মূল জায়গা | Registry-ভিত্তিক state (আগের log-গুলোর মতোই) |
| Update ঘনত্ব | 164 RegSetValue এই capture-এ |
| সংরক্ষিত তথ্যের ধরন | Per-download state ধরনের field (value বাদ) |

**শিক্ষা 🦀:** Registry state-এর ছবি পঞ্চমবারও একই। JDM-এ এক SQLite DB — সিদ্ধান্ত অপরিবর্তিত।

## ⚖️ Study 15–18-এর সঙ্গে তুলনা

| বিষয় | Study 15 | Study 16 | Study 17 | Study 18 | Study 19 (এই log) |
|---|---|---|---|---|---|
| Final/received আকার | প্রায় 100 MB final | প্রায় 103.6 MB, চলছিল | প্রায় 10.0 MiB final | ঠিক 100.0 MiB final | ঠিক 5.0 MiB final |
| Event / সময়কাল | 36,117 / প্রায় 51s | 56,378 / প্রায় 113s | 6,407 / প্রায় 11.6s | 64,058 / প্রায় 144s | 6,116 / প্রায় 12.4s |
| TCP Connect | 39 | 132 (32 করে ঢেউ) | 1 | 3 (কার্যকর 1) | 20 |
| Chunk file | 19 | 37 (32 + পরে 5 split) | 1 | 1 | 21 নাম, 19টায় write |
| Assembly | ✅ পুরো file পুনর্লিখন | ❌ capture-এ নেই | ❌ দরকার হয়নি | ❌ দরকার হয়নি | ✅ append-ধরনের |
| মোট WriteFile | প্রায় 292 MB (3 গুণ) | প্রায় 104.7 MB (1 গুণ) | প্রায় 10.5 MB (1 গুণ) | প্রায় 100.0 MiB (1 গুণ) | প্রায় 9.39 MB (1.8 গুণ) |
| Chunk log write | 2,060 | 6,862 | 71 | 174 | 704 |
| RegSetValue | 292 | 282 | 95 | 392 | 164 |

**নতুন শিক্ষা 🔍:** (১) Range থাকলে 5 MiB file-ও 20 connection-এ split হয় — split threshold আকারভিত্তিক নয়, Range-ভিত্তিক; (২) connection ধাপে ধাপে খোলে, একসঙ্গে সব নয়; (৩) segment আকার ক্রমশ ছোট হয় — dynamic split-এর স্পষ্ট ছাপ; (৪) assembly সবসময় পুরো পুনর্লিখন নয়, মূল chunk rename + বাকি append-ও হতে পারে।

## ❓ এখনো অজানা

| বিষয় | কারণ |
|---|---|
| Connection সংখ্যার সঠিক নিয়ম | 5 MiB-এ 20, প্রায় 100 MB-তে 32 — মাঝের ধাপ জানতে Range-সমর্থক একই server থেকে 20/50 MB test লাগবে |
| 1/2 MB file-এর আচরণ | আরও ছোট test log লাগবে |
| Site অনুযায়ী video capture | এই log-এও browser process ছিল না |
