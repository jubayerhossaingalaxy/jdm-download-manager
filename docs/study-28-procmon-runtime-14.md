# 📊 Study 28 — Process Monitor Runtime 14

> Clean-room: design-level মাত্র, path generalized, personal/license/URL/cookie/IP/filename value নেই।

## Zip inventory

| Tool | কাজ | Free |
|---|---|---|
| `Logfile-2834fa0b.zip` | 2.7 MB zip, ভেতরে 1টা CSV প্রায় 55 MB | ✅ |

## এই log

| বিষয় | মান | অবস্থা |
|---|---|---|
| Event / সময়কাল | 296,241 / প্রায় 184.6s | ✅ |
| Process | শুধু `IDMan.exe` — browser process নেই | ✅ |
| ধরন | HLS-ধাঁচের segment download 🔍 — `.m3u8`-ভিত্তিক নামের 1,236টা segment file | ✅ |
| TCP Connect / Disconnect | 610 / 545 বার, 1টা remote endpoint | ✅ |
| TCP Receive | 127,110 বার, প্রায় 193.5 MiB, সক্রিয় span প্রায় 32.1s | ✅ |
| Speed | গড় প্রায় 6.03 MB/s (প্রায় 50.6 Mbps), সর্বোচ্চ 1s-এ প্রায় 12.95 MB/s | ✅ |
| Segment file | 1,236টা, মোট write প্রায় 457.2 MiB, আকার median প্রায় 47.7 KiB, সর্বোচ্চ প্রায় 1.33 MiB | ✅ |
| Segment log | 2টা log file-এ 56,584 বার ছোট write, মোট প্রায় 2.09 MiB | ✅ |
| Assembly | capture-এ নেই — `.tmp`/rename দেখা যায়নি, download অসম্পূর্ণ অবস্থায় log শেষ 🔍 | ✅ |
| মোট WriteFile | 128,992 বার, প্রায় 459.3 MiB | ✅ |
| RegSetValue | 5,764 বার | ✅ |

## Findings

| তথ্য | কাজ |
|---|---|
| এক file split নয়, হাজারো ছোট HLS segment আলাদা file-এ নামে 🔍 | JDM-এ manifest parser + segment queue আলাদা module |
| 610 connection, সেকেন্ডে সর্বোচ্চ 51টা নতুন connection | Connection pool/keep-alive না থাকলে handshake খরচ বেশি — JDM-এ reuse |
| Segment log-এ 56,584 ছোট write | SQLite batch flush-এর যুক্তি আরও শক্ত |
| Receive (193.5 MiB) আর segment write (457.2 MiB) মেলে না 🔍 | Retry/overlap বা capture হিসাবের সীমা — final আকার এই log থেকে নিশ্চিত নয় |
| BDIX speed-এ গড় 50 Mbps, peak প্রায় 104 Mbps | Speed বাড়িয়ে test করলে তথ্য পরিষ্কার হয়, কোনো সমস্যা নেই |

## তুলনা

| বিষয় | Study 19 | Study 21 | Study 26 | Study 27 | Study 28 (নতুন) |
|---|---|---|---|---|---|
| File আকার | ঠিক 5.0 MiB | ঠিক 50.0 MiB | প্রায় 864 MiB | প্রায় 86.6 MiB | HLS segment, মোট write প্রায় 457 MiB |
| TCP Connect | 20 | 81 | 115 | 42 | 610 |
| Chunk/segment file | 19টায় write | 89টায় write | 67টায় write | 31টায় write | 1,236 segment |
| Assembly | ✅ append | ✅ append | ✅ append, প্রায় 22s | ✅ `.tmp`, প্রায় 0.5s | ❌ capture-এ নেই |
| Speed | — | — | — | — | গড় প্রায় 6.03 MB/s |

## অজানা

| বাকি | কাজ |
|---|---|
| Final file আকার ও assembly খরচ | সম্পূর্ণ download-এর log লাগবে |
| Receive/write অমিলের কারণ | Retry নাকি হিসাবের সীমা, আলাদা করা যায়নি |
| Video capture-এর মুহূর্ত | Browser process log-এ ছিল না |
