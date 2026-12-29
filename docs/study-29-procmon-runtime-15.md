# 📊 Study 29 — Process Monitor Runtime 15 (HLS সম্পূর্ণ)

> Clean-room: শুধু event সংখ্যা/আকার/সময়; personal/license/URL/cookie/IP/filename value রাখা হয়নি, path generalized।

| বিষয় | মান |
|---|---|
| Zip inventory | 3.6 MB zip, ভেতরে 1টা CSV প্রায় 73.7 MB |
| Event / সময়কাল | 393,260 / প্রায় 149.4s |
| Process | শুধু `IDMan.exe` — browser process নেই |
| ধরন | HLS segment download 🔍 — `.m3u8`-ভিত্তিক নামের segment file |
| Final file আকার | প্রায় 635.5 MiB 🔍 (assembly tmp-এর মোট write থেকে) |
| TCP Connect / Disconnect | 831 / 831, একসঙ্গে সর্বোচ্চ প্রায় 32 overlap 🔍 |
| TCP Receive | 245,289 বার, প্রায় 639.9 MiB, সক্রিয় span প্রায় 126.9s |
| Speed | গড় প্রায় 5.04 MB/s (প্রায় 42 Mbps), সর্বোচ্চ 1s-এ প্রায় 11.59 MB/s (প্রায় 97 Mbps) |
| HLS segment file | 831টা, মোট write প্রায় 635.5 MiB, median প্রায় 762.7 KiB, সর্বোচ্চ প্রায় 1.71 MiB |
| Assembly | `.tmp`-এ প্রায় 635.5 MiB, segment নামার সঙ্গে সমান্তরালে (প্রায় 5.9–133.9s) |
| মোট WriteFile | প্রায় 1,272.4 MiB — final-এর প্রায় 2.0 গুণ |
| Segment log write | 31,832 বার ছোট write (মোট প্রায় 1.06 MiB) |
| RegSetValue | 3,568 বার |
| Rename | 1 বার (final) ✅ |

## তুলনা

| বিষয় | Study 28 | Study 29 (নতুন) |
|---|---|---|
| ধরন | HLS, অসম্পূর্ণ capture | HLS, সম্পূর্ণ |
| Segment file | 1,236 | 831 |
| TCP Connect | 610 | 831 (প্রায় segment প্রতি 1টা) |
| Assembly | capture-এ নেই | ✅ সমান্তরাল `.tmp` append |
| মোট write | receive-এর সঙ্গে অমিল | final-এর প্রায় 2.0 গুণ |
| Speed গড় | প্রায় 50 Mbps | প্রায় 42 Mbps |

## Findings

- ✅ HLS-এ প্রতিটা segment আলাদা file-এ নামে, তারপর `.tmp`-এ জোড়া লাগে — assembly download শেষে নয়, segment আসার সঙ্গে সমান্তরালে চলে 🔍। তবু মোট disk write final-এর প্রায় দ্বিগুণ।
- ✅ Connection প্রায় segment প্রতি একটা (831 segment, 831 connect), একসঙ্গে সর্বোচ্চ প্রায় 32 — 32-cap-এর ছাপ আবার 🔍। JDM-এ connection pool/keep-alive রাখলে handshake খরচ কমবে 🦀।
- ✅ Segment log-এ 31,832 ছোট write — SQLite batch flush-এর যুক্তি আরও শক্ত 🦀।
- 🦀 JDM শিক্ষা: manifest parser + segment queue আলাদা module; segment সরাসরি final file-এর সঠিক offset-এ লিখলে (sparse/ordered append) দ্বিগুণ write বাদ যাবে; audio/video আলাদা track হলে ffmpeg ছাড়া জোড়ার সীমা আগের মতোই।
- ✅ Browser process না থাকায় video capture-এর মুহূর্ত ধরা পড়েনি, শুধু download অংশ দেখা গেছে।

## অজানা

- Segment গুলো audio/video আলাদা track কিনা log থেকে নিশ্চিত নয়।
- Site অনুযায়ী video capture আচরণ (browser process ছিল না)।
