# 📊 Study 25 — Process Monitor Runtime 11

> Clean-room: design-level মাত্র, path generalized, personal/license/URL/cookie/IP/filename value নেই।

## এই log

| বিষয় | মান | অবস্থা |
|---|---|---|
| Event / সময়কাল | 4,936 / প্রায় 57.4s | ✅ |
| Process | শুধু `IDMan.exe` | ✅ |
| Download | একই আকারের 3টা download পরপর | ✅ |
| File আকার | প্রতিটা ঠিক 1,024 byte (1 KiB), `.zip` | ✅ |
| TCP Connect / Disconnect | 9 / 9 বার, 1টা remote endpoint | ✅ |
| TCP Send | 38 বার, মোট 24,155 byte | ✅ |
| TCP Receive | 89 বার, মোট 148,630 byte | ✅ |
| Chunk file | প্রতিটা download-এ 1টা করে, মোট 3টা; প্রতিটায় 1 write, offset 0 | ✅ |
| Chunk log | 4টা log file-এ 494 বার ছোট write, মোট 26,028 byte | ✅ |
| Assembly | ❌ দরকার হয়নি — প্রতিটা single chunk সরাসরি rename | ✅ |
| মোট WriteFile | 29,108 byte — এর প্রায় পুরোটাই log/state overhead; chunk data ঠিক final-এর 1 গুণ | ✅ |
| RegSetValue | 677 বার (এর 495 বার `HKCU\SOFTWARE\DownloadManager` এলাকায়) | ✅ |

প্রতিটা 1 KiB download আলাদা job folder-এ 1টা chunk file-এ এক write-এ লেখা হয়েছে এবং শেষে সরাসরি rename হয়েছে; `.cnv.tmp` assembly বা append পুনর্লিখন দেখা যায়নি। 9টা TCP connect তিনটা download জুড়ে ছড়ানো (probe/redirect/list-check ধরনের অতিরিক্ত connectসহ 🔍) — কার্যকর segment connection প্রতিবার 1টাই, কারণ chunk write হয়েছে মাত্র 1টা file-এ। Receive করা byte (148,630) final data-র (3,072) চেয়ে অনেক বেশি — ছোট file-এ header/TLS/অতিরিক্ত request-এর overhead-ই প্রধান খরচ 🔍।

## তুলনা

| বিষয় | Study 19 | Study 20 | Study 21 | Study 22 | Study 23 | Study 24 | Study 25 (নতুন) |
|---|---|---|---|---|---|---|---|
| File আকার | ঠিক 5.0 MiB | ঠিক 20.0 MiB | ঠিক 50.0 MiB | প্রায় 1.05 MiB | ঠিক 1.0 MiB | ঠিক 2.0 MiB × 4 | ঠিক 1 KiB × 3 |
| TCP Connect | 20 | 56 | 81 | 1 | 9 (কার্যকর 1) | 13 (কার্যকর 1 করে) | 9 (কার্যকর 1 করে) |
| Chunk file | 21 নাম, 19টায় write | 66 নাম, 59টায় write | 97 নাম, 89টায় write | 1 | 1 | 1 করে | 1 করে |
| Assembly | ✅ append | ✅ append | ✅ append | ❌ | ❌ | ❌ | ❌ |
| মোট WriteFile | প্রায় 1.8 গুণ | প্রায় 1.95 গুণ | প্রায় 1.98 গুণ | প্রায় 1.003 গুণ | প্রায় 1.019 গুণ | প্রায় 1.003 গুণ | log overhead প্রধান, data 1 গুণ |
| Chunk log write | 704 | 1,883 | 2,810 | 74 | 387 | 577 | 494 |
| RegSetValue | 164 | 323 | 446 | 95 | 481 | 441 | 677 |

Study 15/16-এর প্রায় 100 MB Range-সমর্থক download-এ যথাক্রমে 39 ও 132 connect এবং 19 ও 37 chunk দেখা গিয়েছিল; study 17/18-এ Range ছাড়া 10 MiB ও 100 MiB-তেও single connection ছিল।

## Findings

- ✅ ঠিক 1 KiB file-এ split হয়নি — তিনবারই 1 কার্যকর connection, 1 chunk, এক write, সরাসরি rename। ছোট file-এ single-segment আচরণ 1 KiB থেকে 2 MiB পর্যন্ত এখন ধারাবাহিকভাবে দেখা গেল (study-22/23/24/25)।
- 🔍 Split সীমা আগের মতোই 2 MiB-এর উপরে ও 5 MiB-এর নিচে (study-19-এ 5 MiB-তে 20 connection), যদি server Range দিয়ে থাকে — এই log থেকে Range সরাসরি নিশ্চিত নয়, আর 1 KiB-তে split অর্থহীন বলেই এই log threshold সংকীর্ণ করে না।
- ✅ ছোট file-এ আসল খরচ data নয়, overhead: 3 KiB data-র জন্য 148,630 byte receive, 26,028 byte log write আর 677 RegSetValue — JDM-এ SQLite batch flush ও connection reuse-এর যুক্তি আরও শক্ত হলো 🦀।
- 🦀 JDM শিক্ষা: প্রায় 2 MiB পর্যন্ত single connection যথেষ্ট; probe-এ Range যাচাই করে তবেই segmentation; sparse-file design-এ assembly থাকবে না; ছোট download-এ log/registry overhead কমানোই আসল optimization।

## অজানা

| বিষয় | অবস্থা |
|---|---|
| আসল split threshold | 2–5 MiB-এর মাঝে; 3–4 MiB test log লাগবে, তবে design-এর জন্য বর্তমান সীমাই যথেষ্ট |
| Site অনুযায়ী video capture | browser process এই log-এ ছিল না, এখনো অজানা |
