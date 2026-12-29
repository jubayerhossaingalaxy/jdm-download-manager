# 📊 Study 30 — Process Monitor Runtime 16 (HLS `.ts` final)

> Clean-room: শুধু event সংখ্যা/আকার/সময়; personal/license/URL/cookie/IP/filename value রাখা হয়নি, path generalized।

| বিষয় | মান |
|---|---|
| Zip inventory | 5.7 MB zip, ভেতরে 1টা CSV প্রায় 114.7 MB |
| Event / সময়কাল | 642,656 / প্রায় 165.7s |
| Process | শুধু `IDMan.exe` — browser process নেই |
| ধরন | HLS segment download 🔍 — final file `.ts` (MPEG-TS) |
| Final file আকার | প্রায় 559.7 MiB ✅ (`.ts` file-এর মোট write থেকে) |
| TCP Connect / Disconnect | 222 / 221, একসঙ্গে সর্বোচ্চ প্রায় 32 overlap 🔍 |
| TCP Receive | 187,613 বার, প্রায় 572.4 MiB, সক্রিয় span প্রায় 69s |
| Speed | গড় প্রায় 8.3 MB/s (প্রায় 66 Mbps), সর্বোচ্চ 1s-এ প্রায় 18.2 MB/s |
| Segment/chunk file | 222টা, মোট write প্রায় 559.9 MiB, median প্রায় 2.49 MiB, সর্বোচ্চ প্রায় 4.86 MiB, সর্বনিম্ন প্রায় 26.5 KiB |
| Assembly | `.tmp` নয় — সরাসরি final `.ts`-এ 220টা append write, প্রায় 68.8–154.1s, chunk write চলেছে প্রায় 157.1s পর্যন্ত |
| মোট WriteFile | 439,298 বার, প্রায় 1,120.0 MiB — final-এর প্রায় 2.0 গুণ |
| Chunk log write | 9,836 বার ছোট write (2টা log file, মোট প্রায় 0.44 MiB) |
| RegSetValue | 1,328 বার |
| Rename | 1 বার ✅ |

## তুলনা

| বিষয় | Study 28 | Study 29 | Study 30 (নতুন) |
|---|---|---|---|
| ধরন | HLS, অসম্পূর্ণ | HLS, সম্পূর্ণ | HLS, সম্পূর্ণ `.ts` |
| Final আকার | অজানা | প্রায় 635.5 MiB | প্রায় 559.7 MiB |
| Segment file | 1,236 | 831 | 222 |
| Segment median | প্রায় 47.7 KiB | প্রায় 762.7 KiB | প্রায় 2.49 MiB |
| TCP Connect | 610 | 831 | 222 (প্রায় segment প্রতি 1টা) |
| Assembly গন্তব্য | capture-এ নেই | `.tmp` append | সরাসরি final `.ts` append |
| মোট write | receive-এর সঙ্গে অমিল | final-এর প্রায় 2.0 গুণ | final-এর প্রায় 2.0 গুণ |
| Speed গড় | প্রায় 50 Mbps | প্রায় 42 Mbps | প্রায় 66 Mbps |
| Browser process | ❌ | ❌ | ❌ |

## Findings

- ✅ তৃতীয় HLS capture-এও একই ছবি: প্রতিটা segment আলাদা chunk file-এ নামে (222 segment, 222 connect), তারপর final file-এ জোড়া লাগে। এবার assembly `.tmp`-এ নয়, সরাসরি final `.ts`-এ append — তবু মোট disk write final-এর প্রায় দ্বিগুণ।
- ✅ Segment আকার site অনুযায়ী অনেক বদলায়: median 47.7 KiB (study-28) থেকে 2.49 MiB (study-30) পর্যন্ত। JDM-এর segment queue-কে দুই প্রান্তেই মানিয়ে নিতে হবে 🦀।
- ✅ Connection overlap সর্বোচ্চ প্রায় 32 — 32-cap-এর ছাপ HLS-এও ধারাবাহিক 🔍। Connection pool/keep-alive রাখলে segment প্রতি handshake খরচ কমবে 🦀।
- ✅ Assembly download-এর সঙ্গে সমান্তরালে চলে, শেষে অপেক্ষা নয় 🔍 — তবে chunk file-এ আগে লেখায় write দ্বিগুণ। JDM-এ segment সরাসরি final offset-এ লিখলে এই খরচ বাদ যাবে 🦀।
- ✅ Chunk log-এ 9,836 ছোট write — SQLite batch flush-এর যুক্তি আবার শক্ত 🦀।
- ❌ Browser process এবারও log-এ ছিল না (শুধু `IDMan.exe`, filter আগের মতোই) — video capture-এর মুহূর্ত (Download বোতাম/extension handoff) ধরা পড়েনি, শুধু download অংশ দেখা গেছে। Capture মুহূর্ত পেতে filter কেটে browser processসহ log লাগবে।

## অজানা

- Video capture মুহূর্তের আচরণ — browserসহ log ছাড়া জানা যাবে না।
- Segment গুলো audio/video আলাদা track কিনা log থেকে নিশ্চিত নয় (`.ts` final একটাই)।
- Connect শেষ (প্রায় 62.6s) হওয়ার পরও chunk/assembly write প্রায় 154s পর্যন্ত চলার সঠিক কারণ (buffered data/দ্বিতীয় job 🔍) log থেকে নিশ্চিত নয়।
