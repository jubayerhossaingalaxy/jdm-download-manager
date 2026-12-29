# 📊 Study 23 — Process Monitor Runtime 9

> Clean-room: design-level মাত্র, path generalized, personal/license/URL/cookie/IP/filename value নেই।

## এই log

| বিষয় | মান | অবস্থা |
|---|---|---|
| Event / সময়কাল | 23,352 / প্রায় 60.7s | ✅ |
| Process | শুধু `IDMan.exe` | ✅ |
| File আকার | ঠিক 1,048,576 byte (1.0 MiB) | ✅ |
| TCP Connect / Disconnect | 9 / 9 বার, তবে কার্যকর segment connection 1টা | ✅ |
| TCP Send | 36 বার, মোট 25,695 byte | ✅ |
| TCP Receive | 579 বার, মোট 1,247,323 byte, median 1,440 byte | ✅ |
| Chunk file | 1টা segment file, 69 write, offset 0 থেকে sequential | ✅ |
| Chunk log | 2টা log file-এ 387 বার ছোট write, মোট 20,243 byte | ✅ |
| Assembly | ❌ দরকার হয়নি — single chunk সরাসরি rename | ✅ |
| মোট WriteFile | 1,068,823 byte — final file-এর প্রায় 1.019 গুণ | ✅ |
| RegSetValue | 481 বার, এর মধ্যে 299 বার `HKCU\SOFTWARE\DownloadManager` এলাকায় | ✅ |

Capture-এর প্রথম প্রায় 57 সেকেন্ডে মূলত registry enumeration ও আগের download তালিকার যাচাই (7টা per-download subkey/job folder-এর ছোঁয়া) দেখা গেছে; আসল file লেখা শেষ প্রায় 3 সেকেন্ডে। শুরুর দিকের 6টা TCP connect সেই আগের কার্যকলাপের সঙ্গে মেশানো, এই 1 MiB file-এর segment নয় — কারণ পুরো capture-এ chunk write হয়েছে মাত্র 1টা file-এ, sequential offset-এ।

## তুলনা

| বিষয় | Study 17 | Study 18 | Study 19 | Study 20 | Study 21 | Study 22 | Study 23 (নতুন) |
|---|---|---|---|---|---|---|---|
| File আকার | প্রায় 10.0 MiB | ঠিক 100.0 MiB | ঠিক 5.0 MiB | ঠিক 20.0 MiB | ঠিক 50.0 MiB | প্রায় 1.05 MiB | ঠিক 1.0 MiB |
| TCP Connect | 1 | 3 (কার্যকর 1) | 20 | 56 | 81 | 1 | 9 (কার্যকর segment 1) |
| Chunk file | 1 | 1 | 21 নাম, 19টায় write | 66 নাম, 59টায় write | 97 নাম, 89টায় write | 1 | 1 |
| Assembly | ❌ | ❌ | ✅ append | ✅ append | ✅ append | ❌ | ❌ |
| মোট WriteFile | প্রায় 1 গুণ | প্রায় 1 গুণ | প্রায় 1.8 গুণ | প্রায় 1.95 গুণ | প্রায় 1.98 গুণ | প্রায় 1.003 গুণ | প্রায় 1.019 গুণ |
| Chunk log write | 71 | 174 | 704 | 1,883 | 2,810 | 74 | 387 |
| RegSetValue | 95 | 392 | 164 | 323 | 446 | 95 | 481 |

Study 15/16-এর প্রায় 100 MB Range-সমর্থক download-এ যথাক্রমে 39 ও 132 connect এবং 19 ও 37 chunk দেখা গিয়েছিল।

## Findings

- ✅ ঠিক 1.0 MiB file-এ split হয়নি: 1টা chunk, sequential offset-এ 69 write (বেশিরভাগ 16 KiB), শেষে সরাসরি rename, assembly পুনর্লিখন নেই। Study-22-এর প্রায় 1.05 MiB ফলাফলেরই পুনরাবৃত্তি — ছোট file-এ single-segment আচরণ এখন দুইবার দেখা গেল।
- 🔍 Inference: split শুরুর সীমা প্রায় 1 MiB-এর উপরে ও 5 MiB-এর নিচে (study-19-এ 5 MiB-তে 20 connection), যদি server Range দিয়ে থাকে। এই log থেকেও server Range দিয়েছে কিনা সরাসরি নিশ্চিত নয়।
- ✅ Capture শুরুর registry enumeration (RegQueryKey/RegEnumKey মিলিয়ে 11,000-এর বেশি event) দেখায় IDM download তালিকা/state registry থেকে পড়ে — JDM-এ SQLite query দিয়ে এই খরচ অনেক কম হবে।
- 🦀 JDM শিক্ষা: প্রায় 1–2 MiB পর্যন্ত single connection-ই যথেষ্ট; probe-এ Range যাচাই করে তবেই segmentation; sparse-file direct write-এ assembly থাকবে না; state SQLite-এ রাখলে startup enumeration খরচ কমবে।

## অজানা

- আসল split threshold 1 MiB ও 5 MiB-এর মাঝে ঠিক কোথায় — Range-সমর্থক একই server থেকে 2 MiB test log পেলে সীমা সংকীর্ণ হবে। Site অনুযায়ী video capture এখনো অজানা (browser process ছিল না)।
