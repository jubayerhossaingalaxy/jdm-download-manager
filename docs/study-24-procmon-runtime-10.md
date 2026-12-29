# 📊 Study 24 — Process Monitor Runtime 10

> Clean-room: design-level মাত্র, path generalized, personal/license/URL/cookie/IP/filename value নেই।

## এই log

| বিষয় | মান | অবস্থা |
|---|---|---|
| Event / সময়কাল | 7,962 / প্রায় 42.5s | ✅ |
| Process | শুধু `IDMan.exe` | ✅ |
| Download | একই আকারের 4টা download পরপর | ✅ |
| File আকার | প্রতিটা ঠিক 2,097,152 byte (2.0 MiB) | ✅ |
| TCP Connect / Disconnect | 13 / 14 বার, 1টা remote endpoint | ✅ |
| TCP Send | 57 বার, মোট 33,735 byte | ✅ |
| TCP Receive | 2,979 বার, মোট 8,593,992 byte, median 1,440 byte | ✅ |
| Chunk file | প্রতিটা download-এ 1টা করে, মোট 4টা; প্রতিটায় 137–142 write, offset 0 থেকে sequential | ✅ |
| Chunk log | 4টা log file-এ 577 বার ছোট write, মোট 26,652 byte | ✅ |
| Assembly | ❌ দরকার হয়নি — প্রতিটা single chunk সরাসরি rename | ✅ |
| মোট WriteFile | 8,415,268 byte — 4টা final file-এর মোটের প্রায় 1.003 গুণ | ✅ |
| RegSetValue | 441 বার, সবই `HKCU\SOFTWARE\DownloadManager` এলাকায় | ✅ |

প্রতিটা 2.0 MiB download আলাদা job folder-এ 1টা chunk file-এ sequential offset-এ লেখা হয়েছে এবং শেষে সরাসরি rename হয়েছে; `.cnv.tmp` assembly বা append পুনর্লিখন দেখা যায়নি। 13টা TCP connect চারটা download জুড়ে ছড়ানো (download প্রতি প্রায় 3টা, probe/redirect ধরনের অতিরিক্ত connectসহ 🔍) — কার্যকর segment connection প্রতিবার 1টাই, কারণ chunk write হয়েছে মাত্র 1টা file-এ।

## তুলনা

| বিষয় | Study 19 | Study 20 | Study 21 | Study 22 | Study 23 | Study 24 (নতুন) |
|---|---|---|---|---|---|---|
| File আকার | ঠিক 5.0 MiB | ঠিক 20.0 MiB | ঠিক 50.0 MiB | প্রায় 1.05 MiB | ঠিক 1.0 MiB | ঠিক 2.0 MiB × 4 |
| TCP Connect | 20 | 56 | 81 | 1 | 9 (কার্যকর 1) | 13 (কার্যকর 1 করে) |
| Chunk file | 21 নাম, 19টায় write | 66 নাম, 59টায় write | 97 নাম, 89টায় write | 1 | 1 | 1 করে |
| Assembly | ✅ append | ✅ append | ✅ append | ❌ | ❌ | ❌ |
| মোট WriteFile | প্রায় 1.8 গুণ | প্রায় 1.95 গুণ | প্রায় 1.98 গুণ | প্রায় 1.003 গুণ | প্রায় 1.019 গুণ | প্রায় 1.003 গুণ |
| Chunk log write | 704 | 1,883 | 2,810 | 74 | 387 | 577 |
| RegSetValue | 164 | 323 | 446 | 95 | 481 | 441 |

Study 15/16-এর প্রায় 100 MB Range-সমর্থক download-এ যথাক্রমে 39 ও 132 connect এবং 19 ও 37 chunk দেখা গিয়েছিল; study 17/18-এ Range ছাড়া 10 MiB ও 100 MiB-তেও single connection ছিল।

## Findings

- ✅ ঠিক 2.0 MiB file-এও split হয়নি — চারবারই 1 connection, 1 chunk, sequential write, সরাসরি rename। 1 MiB-এর দুই আগের ফলাফলের (study-22/23) সঙ্গে মিলিয়ে ছোট file-এ single-segment আচরণ এখন 2 MiB পর্যন্ত দেখা গেল।
- 🔍 Inference: split শুরুর সীমা 2 MiB-এর উপরে ও 5 MiB-এর নিচে (study-19-এ 5 MiB-তে 20 connection), যদি server Range দিয়ে থাকে। এই log থেকেও server Range দিয়েছে কিনা সরাসরি নিশ্চিত নয় — Range না থাকলে আকার নির্বিশেষে single connection-ই হয় (study-18)।
- ✅ Assembly পুনর্লিখন শুধু multi-chunk download-এই হয়; single chunk-এ মোট disk write final file-এর প্রায় 1 গুণ।
- 🦀 JDM শিক্ষা: প্রায় 2 MiB পর্যন্ত single connection যথেষ্ট; probe-এ Range যাচাই করে তবেই segmentation; sparse-file direct write-এ কোনো আকারেই assembly থাকবে না; chunk log-এর ঘন ছোট write-এর বদলে SQLite batch flush।

## অজানা

- আসল split threshold 2 MiB ও 5 MiB-এর মাঝে ঠিক কোথায় — Range-সমর্থক একই server থেকে 3–4 MiB test log পেলে সীমা আরও সংকীর্ণ হবে, তবে design-এর জন্য বর্তমান সীমাই যথেষ্ট। Site অনুযায়ী video capture এখনো অজানা (browser process ছিল না)।
