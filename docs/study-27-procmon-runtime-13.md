# 📊 Study 27 — Process Monitor Runtime 13

> Clean-room: design-level মাত্র, path generalized, personal/license/URL/cookie/IP/filename value নেই।

## Zip inventory

| Tool | কাজ | Free |
|---|---|---|
| `Logfile-6ab3a554.zip` | 904 KB zip, ভেতরে 1টা CSV প্রায় 20 MB | ✅ |

## এই log

| বিষয় | মান | অবস্থা |
|---|---|---|
| Event / সময়কাল | 112,769 / প্রায় 13.4s | ✅ |
| Process | শুধু `IDMan.exe` — browser process নেই | ✅ |
| File আকার | প্রায় 86.6 MiB, media (`.mp4`) ধরনের | ✅ |
| TCP Connect / Disconnect | 42 / 42 বার | ✅ |
| একসঙ্গে connection | সর্বোচ্চ প্রায় 16টা overlap 🔍 | ✅ |
| TCP Send | 151 বার, median 194 byte (request-ধরনের 🔍) | ✅ |
| TCP Receive | 48,231 বার, প্রায় 89.5 MiB | ✅ |
| Job | 2টা job folder: আগের ছোটটা প্রায় 3s-এ শেষ, মূলটা তারপর | ✅ |
| Chunk file (মূল job) | 31টায় data write | ✅ |
| Segment আকার | প্রায় 77.0 MiB মূল chunk থেকে ক্রমশ ছোট হয়ে প্রায় 0.06 MiB | ✅ |
| Chunk log | মূল job-এ 1,762 বার ছোট write | ✅ |
| Assembly | `.tmp`-এ প্রায় 86.6 MiB পুনর্লিখন, প্রায় 10.8–11.3s (প্রায় 0.5s) | ✅ |
| মোট WriteFile | প্রায় 236.1 MiB — final file-এর প্রায় 2.7 গুণ | ✅ |
| RegSetValue | 418 বার, সবই `HKCU\SOFTWARE\DownloadManager` এলাকায় | ✅ |

Connection ধাপে ধাপে খুলেছে: শুরুতে কয়েকটা, তারপর প্রায় 5.8s, 7.3s ও 9.0–9.7s-এ ঢেউয়ে নতুন connection — dynamic split শেষ মুহূর্ত পর্যন্ত চলেছে। মূল chunk একাই প্রায় 77 MiB লিখেছে, বাকি 30টা segment মিলে আরও প্রায় 57 MiB; অর্থাৎ split-এর সময় overlap/পুনরাবৃত্ত লেখা হয়েছে 🔍 — chunk মোট (প্রায় 133.9 MiB) final file-এর চেয়ে অনেক বেশি।

## তুলনা

| বিষয় | Study 19 | Study 20 | Study 21 | Study 24 | Study 26 | Study 27 (নতুন) |
|---|---|---|---|---|---|---|
| File আকার | ঠিক 5.0 MiB | ঠিক 20.0 MiB | ঠিক 50.0 MiB | ঠিক 2.0 MiB × 4 | প্রায় 864 MiB | প্রায় 86.6 MiB |
| TCP Connect | 20 | 56 | 81 | 13 (কার্যকর 1 করে) | 115 | 42 |
| Chunk file | 21 নাম, 19টায় write | 66 নাম, 59টায় write | 97 নাম, 89টায় write | 1 করে | 67টায় write | 31টায় write (মূল job) |
| Assembly | ✅ append | ✅ append | ✅ append | ❌ | ✅ append, প্রায় 22s | ✅ `.tmp` পুনর্লিখন, প্রায় 0.5s |
| মোট WriteFile | প্রায় 1.8 গুণ | প্রায় 1.95 গুণ | প্রায় 1.98 গুণ | প্রায় 1.003 গুণ | প্রায় 1.97 গুণ | প্রায় 2.7 গুণ |
| Chunk log write | 704 | 1,883 | 2,810 | 577 | 3,770 | 1,762 |
| RegSetValue | 164 | 323 | 446 | 441 | 436 | 418 |

Study 15/16-এর প্রায় 100 MB Range-সমর্থক download-এ যথাক্রমে 39 ও 132 connect এবং 19 ও 37 chunk দেখা গিয়েছিল; study 17/18-এ Range ছাড়া 10 MiB ও 100 MiB-তেও single connection ছিল; study 22/23/25-এ 1 KiB–1 MiB-তেও single connection ছিল।

## Findings

- ✅ Range থাকলে প্রায় 86.6 MiB media file-এও আগ্রাসী dynamic split: 42 connect, 31 chunk, segment আকার ক্রমশ ছোট, নতুন connection প্রায় 9.7s পর্যন্ত।
- ✅ নতুন ছাপ: split overlap-এ chunk মোট লেখা final-এর চেয়ে বেশি (প্রায় 133.9 MiB বনাম 86.6 MiB) 🔍 — মূল chunk বড় অংশ লিখে ফেলার পর tail অন্য segment-এ গেছে। JDM-এর sparse-file + segment ownership নিয়মে এই overlap লেখা থাকবে না 🦀।
- ✅ Assembly এখানে দ্রুত (প্রায় 0.5s) হলেও মোট disk write final-এর প্রায় 2.7 গুণ — sparse-file direct write এই খরচ বাদ দেবে 🦀।
- ✅ Media file হলেও log-এ browser process ছিল না — video capture-এর মুহূর্ত এই log-এও ধরা পড়েনি, শুধু download অংশটা দেখা গেছে।
- 🦀 JDM শিক্ষা: probe-এ Range যাচাই, সংযত connection cap, segment ownership স্পষ্ট রাখা, sparse-file write, SQLite batch flush — আগের সিদ্ধান্তই আরও শক্ত হলো।

## অজানা

Site অনুযায়ী video capture আচরণ (browser processসহ log লাগবে); connection সংখ্যার সঠিক নিয়ম; split overlap-এর সঠিক কারণ (log থেকে inference মাত্র)।
