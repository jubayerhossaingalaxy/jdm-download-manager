# 📊 Study 26 — Process Monitor Runtime 12

> Clean-room: design-level মাত্র, path generalized, personal/license/URL/cookie/IP/filename value নেই।

## Zip inventory

| Tool | কাজ | Free |
|---|---|---|
| `Logfile.zip` | 8.7 MB zip, ভেতরে 1টা CSV প্রায় 189 MB | ✅ |

## এই log

| বিষয় | মান | অবস্থা |
|---|---|---|
| Event / সময়কাল | 1,101,553 / প্রায় 112.3s | ✅ |
| Process | শুধু `IDMan.exe` — browser process নেই | ✅ |
| File আকার | প্রায় 906.0 MB (প্রায় 864 MiB), media file ধরনের | ✅ |
| TCP Connect / Disconnect | 115 / 115 বার, 1টা remote endpoint | ✅ |
| একসঙ্গে connection | সর্বোচ্চ প্রায় 33টা overlap 🔍 | ✅ |
| TCP Send | 114 বার, median 819 byte (request-ধরনের 🔍) | ✅ |
| TCP Receive | 549,655 বার, প্রায় 909.4 MB | ✅ |
| Chunk file | 67টা segment-এ data write (আরেক job-এ 32 KiB-র 1টা) | ✅ |
| Segment আকার | প্রায় 36.1 MB থেকে ক্রমশ ছোট হয়ে প্রায় 0.03 MB | ✅ |
| Chunk log | 1টা log file-এ 3,770 বার ছোট write | ✅ |
| Assembly | append-ধরনের: final file-এ 180 write, প্রায় 869.7 MB append | ✅ |
| মোট WriteFile | প্রায় 1.79 GB — final file-এর প্রায় 1.97 গুণ | ✅ |
| RegSetValue | 436 বার, এর 425 বার `HKCU\SOFTWARE\DownloadManager` এলাকায় | ✅ |

Connection ধাপে ধাপে খুলেছে: প্রথম 10 সেকেন্ডে 17টা, পরের 10 সেকেন্ডে 64টা, তারপর শেষের দিকে (প্রায় 80–87 সেকেন্ডে) আবার 22টা। নতুন chunk প্রায় 87 সেকেন্ড পর্যন্ত তৈরি হয়েছে — dynamic split শেষ পর্যন্ত চলেছে। Assembly প্রায় 88–110 সেকেন্ডে, অর্থাৎ download শেষের পর প্রায় 22 সেকেন্ড শুধু জোড়া লাগাতে গেছে।

## তুলনা

| বিষয় | Study 19 | Study 20 | Study 21 | Study 24 | Study 25 | Study 26 (নতুন) |
|---|---|---|---|---|---|---|
| File আকার | ঠিক 5.0 MiB | ঠিক 20.0 MiB | ঠিক 50.0 MiB | ঠিক 2.0 MiB × 4 | ঠিক 1 KiB × 3 | প্রায় 864 MiB |
| TCP Connect | 20 | 56 | 81 | 13 (কার্যকর 1 করে) | 9 (কার্যকর 1 করে) | 115 |
| Chunk file | 21 নাম, 19টায় write | 66 নাম, 59টায় write | 97 নাম, 89টায় write | 1 করে | 1 করে | 67টায় write |
| Assembly | ✅ append | ✅ append | ✅ append | ❌ | ❌ | ✅ append, প্রায় 22s |
| মোট WriteFile | প্রায় 1.8 গুণ | প্রায় 1.95 গুণ | প্রায় 1.98 গুণ | প্রায় 1.003 গুণ | log overhead প্রধান | প্রায় 1.97 গুণ |
| Chunk log write | 704 | 1,883 | 2,810 | 577 | 494 | 3,770 |
| RegSetValue | 164 | 323 | 446 | 441 | 677 | 436 |

Study 15/16-এর প্রায় 100 MB Range-সমর্থক download-এ যথাক্রমে 39 ও 132 connect এবং 19 ও 37 chunk দেখা গিয়েছিল; study 17/18-এ Range ছাড়া 10 MiB ও 100 MiB-তেও single connection ছিল।

## Findings

- ✅ সবচেয়ে বড় file-এও (প্রায় 864 MiB) একই ছবি: Range থাকলে আগ্রাসী dynamic split, segment আকার ক্রমশ ছোট, নতুন chunk শেষ মুহূর্ত পর্যন্ত। একসঙ্গে connection-এর overlap প্রায় 33 — 32-cap-এর ছাপের সঙ্গে মেলে 🔍।
- ✅ Assembly খরচ বড় file-এ স্পষ্ট: প্রায় 22 সেকেন্ড, মোট disk write final-এর প্রায় 1.97 গুণ। Sparse-file direct write এই পুরো ধাপটাই বাদ দেবে 🦀।
- ✅ Media file হলেও log-এ browser process ছিল না — video capture-এর মুহূর্ত এই log-এ ধরা পড়েনি, শুধু download অংশটা দেখা গেছে।
- 🦀 JDM শিক্ষা: বড় file-এ connection cap সংযত রাখা, probe-এ Range যাচাই, sparse-file write, SQLite batch flush — আগের সিদ্ধান্তই আরও শক্ত হলো।

## অজানা

Site অনুযায়ী video capture আচরণ (browser processসহ log লাগবে); connection সংখ্যার সঠিক নিয়ম।
