# Study 39 — ProcMon Runtime 25 (প্রায় 50.1 MiB × 3, Range/split চূড়ান্ত বৈপরীত্য)

> Clean-room: design-level পর্যবেক্ষণ মাত্র। Path generalized, personal/license/URL/cookie/IP/filename value রাখা হয়নি।
> প্রেক্ষাপট: user IDM-এ connection setting **32** করে রেখেছেন (default 8); আগের সব log-ও এই setting-এর।

## 📊 এক নজরে

| বিষয় | মান |
|---|---|
| Event / সময়কাল | 53,762 / প্রায় 32.4s |
| Process | শুধু `IDMan.exe` |
| সম্পূর্ণ download | **3টা, প্রতিটা 52,528,950 byte (প্রায় 50.1 MiB, `.zip` ধরনের)** |
| TCP Connect | **3টা মোট — download প্রতি কার্যকর data connection 1টা**, 1টা remote endpoint (https) |
| Chunk file | download প্রতি **1টা** (মোট 3টা job folder), sequential offset 0 → final আকার |
| Assembly | ❌ দরকার হয়নি, সরাসরি rename (3টা rename) |
| মোট WriteFile | 157,598,044 byte — তিন final-এর প্রায় **1.0001 গুণ** (chunk logসহ) |
| Chunk log write | 225 (3টা log file-এ) |
| RegSetValue | 300 |
| Scheduler file | `q_*.dt`-তে 6টা ছোট write (মোট 21 byte) — queue state ছোঁয়া হয়েছে |

## 🔍 Findings

| বিষয় | কাজ |
|---|---|
| ✅ প্রায় 50 MiB-তেও split নেই | তিনটা download-ই 1 chunk, offset একটানা 0 → 52,528,950 byte, write median প্রায় 14–16 KiB, max 16 KiB |
| ✅ অতিরিক্ত probe connection-ও নেই | মোট TCP Connect ঠিক 3টা; প্রতি connection-এ প্রায় 52.65 MB receive (file + প্রায় 115 KB header/অন্যান্য 🔍), study-38-এর ছবির পুনরাবৃত্তি বড় আকারে |
| ✅ Download গুলো পরপর, সমান্তরাল নয় | Connect প্রায় 0.1s, 12.3s, 23.5s-এ; প্রতিটা chunk write span প্রায় 6.4–6.6s, শেষের সঙ্গে সঙ্গে rename, তারপর প্রায় 4–5s বিরতি — queue/scheduler বা হাতে আবার শুরু, এক log দিয়ে আলাদা করা যায় না 🔍 |
| ⚠️ Study-21-এর সঙ্গে সবচেয়ে শক্ত বৈপরীত্য | ঠিক একই প্রায় 50 MiB আকারে study-21-এ **81 connection / 89 chunk**-এ dynamic split + assembly (write প্রায় 1.98 গুণ) হয়েছিল; এখানে **1 connection / 1 chunk**, assembly নেই, write প্রায় 1.0 গুণ — 32-connection setting দুটোতেই এক |
| 🔍 Inference | Split-এর প্রধান শর্ত file আকার নয় — server-এর Range/resume সমর্থন বা server-ভিত্তিক connection সীমা। এই server সম্ভবত Range দেয়নি বা single-connection সীমা দিয়েছে। আকারভিত্তিক threshold (study-33–35-এর 4–5 MiB সীমা) সর্বজনীন নিয়ম নয়; study-36/37/38-এর সিদ্ধান্তই এখন সবচেয়ে বড় আকারে নিশ্চিত হলো |
| 🦀 JDM শিক্ষা | Probe-এ Range যাচাই-ই segmentation-এর প্রধান শর্ত; Range থাকলে তবেই dynamic split, না থাকলে single sequential download। আকার শুধু connection সংখ্যার উপরের সীমা ঠিক করবে, split হবে কিনা তা নয়। Sparse-file design-এ দুই ক্ষেত্রেই assembly থাকবে না |

## 📈 তুলনা (32-connection setting)

| File আকার | Connection | Chunk | Study |
|---|---|---|---|
| 1 KB–4 MiB | 1 | 1 | 22–25, 33–35 |
| 5 MiB (Range-সমর্থক server 🔍) | 20 | 19 | 19 |
| 5–10 MiB (Range ছাড়া 🔍) | 1 | 1 | 36, 37, 38 |
| 20 MiB | 56 | 59 | 20 |
| 50 MiB (Range-সমর্থক server 🔍) | 81 | 89 | 21 |
| **প্রায় 50.1 MiB × 3 (এই log, Range ছাড়া 🔍)** | **1 করে** | **1 করে** | **39** |
| 100 MiB (Range ছাড়া 🔍) | 1 | 1 | 18 |

## ❓ অজানা

| বিষয় | কাজ |
|---|---|
| এই server Range দিয়েছিল কিনা | Log থেকে সরাসরি নিশ্চিত নয় — header দেখা যায় না; study-21-এর বৈপরীত্যই Range-অনুপস্থিতি বা server সীমার পরোক্ষ ছাপ 🔍 |
| Scheduler/queue দিয়ে চলেছে কিনা | `q_*.dt` ছোঁয়া হয়েছে, কিন্তু download গুলোর মাঝের বিরতি হাতে শুরু করলেও হতো — নিশ্চিত নয় 🔍 |
| Per-download setting আলাদা ছিল কিনা | User-এর 32-connection setting ধরে নেওয়া হয়েছে; download-ভিত্তিক সীমা থাকলে একই ছবি হতো |
