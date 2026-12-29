# 📊 Study 22 — Process Monitor Runtime 8

> Clean-room: design-level মাত্র, path generalized, personal/license/URL/cookie/IP/filename value নেই।

## এই log

| বিষয় | মান | অবস্থা |
|---|---|---|
| Event / সময়কাল | 2,101 / প্রায় 3.2s | ✅ |
| Process | শুধু `IDMan.exe` | ✅ |
| File আকার | 1,100,144 byte (প্রায় 1.05 MiB) | ✅ |
| TCP Connect / Disconnect | 1 / 1 বার | ✅ |
| TCP Send | 4 বার, মোট 1,621 byte | ✅ |
| TCP Receive | 449 বার, প্রায় 1.11 MB, median 1,440 byte | ✅ |
| Chunk file | 1টা segment file, 179 write, offset 0 থেকে sequential | ✅ |
| Chunk log | 1টা log file-এ 74 বার ছোট write, মোট 3,689 byte | ✅ |
| Assembly | ❌ দরকার হয়নি — single chunk সরাসরি rename | ✅ |
| মোট WriteFile | 1,103,835 byte — final file-এর প্রায় 1.003 গুণ | ✅ |
| RegSetValue | 95 বার, `HKCU\SOFTWARE\DownloadManager` | ✅ |

## তুলনা

| বিষয় | Study 17 | Study 18 | Study 19 | Study 20 | Study 21 | Study 22 (নতুন) |
|---|---|---|---|---|---|---|
| File আকার | প্রায় 10.0 MiB | ঠিক 100.0 MiB | ঠিক 5.0 MiB | ঠিক 20.0 MiB | ঠিক 50.0 MiB | প্রায় 1.05 MiB |
| TCP Connect | 1 | 3 (কার্যকর 1) | 20 | 56 | 81 | 1 |
| Chunk file | 1 | 1 | 21 নাম, 19টায় write | 66 নাম, 59টায় write | 97 নাম, 89টায় write | 1 |
| Assembly | ❌ দরকার হয়নি | ❌ দরকার হয়নি | ✅ append-ধরনের | ✅ append-ধরনের | ✅ append-ধরনের | ❌ দরকার হয়নি |
| মোট WriteFile | প্রায় 1 গুণ | প্রায় 1 গুণ | প্রায় 1.8 গুণ | প্রায় 1.95 গুণ | প্রায় 1.98 গুণ | প্রায় 1.003 গুণ |
| Chunk log write | 71 | 174 | 704 | 1,883 | 2,810 | 74 |
| RegSetValue | 95 | 392 | 164 | 323 | 446 | 95 |

Study 15/16-এর প্রায় 100 MB Range-সমর্থক download-এ যথাক্রমে 39 ও 132 connect এবং 19 ও 37 chunk দেখা গিয়েছিল; এই log-এর ছবি তার সম্পূর্ণ বিপরীত — একটাই connection, একটাই chunk।

## Findings

- ✅ প্রায় 1.05 MiB file-এ split হয়নি: 1 connection, 1 chunk, sequential offset-এ লেখা, শেষে সরাসরি rename, assembly পুনর্লিখন নেই।
- 🔍 Inference: ছোট আকারে single connection-ই যথেষ্ট বলে IDM split করেনি, অথবা এই server Range/resume দেয়নি — এক log দিয়ে দুটো আলাদা করা যায় না। তবে study-19-এ 5 MiB-তে 20 connection দেখা গেছে, তাই split শুরুর সীমা সম্ভবত প্রায় 1 MiB-এর উপরে ও 5 MiB-এর নিচে, যদি server Range দিয়ে থাকে।
- ✅ মোট disk write final file-এর প্রায় 1.003 গুণ — single-segment পথে assembly খরচ নেই, study-17/18-এর সঙ্গে মিল।
- 🦀 JDM শিক্ষা: ছোট file-এ (প্রায় 1–2 MiB পর্যন্ত) single connection রাখাই যুক্তিযুক্ত, handshake খরচ বাঁচে; probe-এ Range যাচাই করে তবেই segmentation, sparse-file direct write-এ সব পথেই assembly থাকবে না।

## অজানা

- এই server Range দিয়েছে কিনা log থেকে নিশ্চিত নয়, তাই আসল split threshold প্রায় 1.05 MiB ও 5 MiB-এর মাঝে কিনা তা Range-সমর্থক একই server থেকে 2 MiB test log পেলে নিশ্চিত হবে। Site অনুযায়ী video capture এখনো অজানা (browser process ছিল না)।
