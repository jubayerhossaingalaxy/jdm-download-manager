# 📊 Study 21 — Process Monitor Runtime 7

> Clean-room: design-level মাত্র, path generalized, personal/license/URL/cookie/IP/filename value নেই।

## এই log

| বিষয় | মান | অবস্থা |
|---|---|---|
| Event / সময়কাল | 25,730 / প্রায় 63.9s | ✅ |
| Process | শুধু `IDMan.exe` | ✅ |
| File আকার | ঠিক 50.0 MiB | ✅ |
| TCP Connect / Disconnect | 81 / 80 বার | ✅ |
| TCP Send | 81 বার, median 926 byte (request-ধরনের 🔍) | ✅ |
| TCP Receive | 7,941 বার, প্রায় 53.1 MB, median 1,440 byte | ✅ |
| Chunk file | 97টা segment নাম, 89টায় data write | ✅ |
| Chunk log | 1টা log file-এ 2,810 বার ছোট write | ✅ |
| Assembly | append-ধরনের: final file-এ 79 write, সর্বোচ্চ শেষ offset ঠিক 50.0 MiB | ✅ |
| মোট WriteFile | প্রায় 103.9 MB — final file-এর প্রায় 1.98 গুণ | ✅ |
| RegSetValue | 446 বার, `HKCU\SOFTWARE\DownloadManager` | ✅ |

## তুলনা

| বিষয় | Study 17 | Study 18 | Study 19 | Study 20 | Study 21 (নতুন) |
|---|---|---|---|---|---|
| File আকার | প্রায় 10.0 MiB | ঠিক 100.0 MiB | ঠিক 5.0 MiB | ঠিক 20.0 MiB | ঠিক 50.0 MiB |
| TCP Connect | 1 | 3 (কার্যকর 1) | 20 | 56 | 81 |
| Chunk file | 1 | 1 | 21 নাম, 19টায় write | 66 নাম, 59টায় write | 97 নাম, 89টায় write |
| Assembly | ❌ দরকার হয়নি | ❌ দরকার হয়নি | ✅ append-ধরনের | ✅ append-ধরনের | ✅ append-ধরনের |
| মোট WriteFile | প্রায় 1 গুণ | প্রায় 1 গুণ | প্রায় 1.8 গুণ | প্রায় 1.95 গুণ | প্রায় 1.98 গুণ |
| Chunk log write | 71 | 174 | 704 | 1,883 | 2,810 |
| RegSetValue | 95 | 392 | 164 | 323 | 446 |

## Findings

- ✅ 50.0 MiB file-এ 81 connection ধাপে ধাপে/ঢেউয়ে খুলেছে (প্রায় 0.3–54.5 সেকেন্ড), segment আকার প্রায় 4.20 MB থেকে ক্রমশ ছোট হয়ে প্রায় 0.09 MB — dynamic split শেষ পর্যন্ত চলেছে।
- 🔍 Inference: Range থাকলে connection সংখ্যা file আকারের সঙ্গে বাড়ে (5 MiB-এ 20, 20 MiB-তে 56, 50 MiB-তে 81), কিন্তু Range না থাকলে 100 MiB-ও single connection (study-18)। Split-এর মূল শর্ত আকার নয়, server-এর Range/resume সমর্থন।
- ✅ Assembly append-ধরনের পুনর্লিখনে মোট write প্রায় 1.98 গুণ — sparse-file direct write এই পুনর্লিখন বাদ দেবে।
- 🦀 JDM শিক্ষা: probe-এ Range যাচাই-ই segmentation-এর প্রধান শর্ত; connection-এর উপরের সীমা নিজের spec অনুযায়ী সংযত রাখা (handshake খরচ), SQLite batch flush chunk log-এর ঘন ছোট write বাদ দেবে।

## অজানা

- Connection সংখ্যার সঠিক নিয়ম/আসল cap (overlap বনাম reconnect আলাদা করা যায়নি), 1/2 MB file-এর আচরণ, site অনুযায়ী video capture (browser process ছিল না)।
