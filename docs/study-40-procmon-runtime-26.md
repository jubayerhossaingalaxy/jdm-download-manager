# Study 40 — ProcMon Runtime 26 (প্রায় 99.8 MiB × 2, Range ছাড়া single connection)

> Clean-room: design-level পর্যবেক্ষণ মাত্র। Path generalized, personal/license/URL/cookie/IP/filename value রাখা হয়নি।
> প্রেক্ষাপট: user IDM-এ connection setting **32** করে রেখেছেন (default 8); BDIX server Range দেয় বলে সেখানে split হয় — এই log-এর server সেই আচরণ দেখায়নি।

## 📊 এক নজরে

| বিষয় | মান |
|---|---|
| Event / সময়কাল | 58,991 / প্রায় 37.8s |
| Process | শুধু `IDMan.exe` |
| সম্পূর্ণ download | **2টা, প্রতিটা 104,677,209 byte (প্রায় 99.8 MiB, `.zip` ধরনের)** |
| TCP Connect | **2টা মোট — download প্রতি কার্যকর data connection 1টা**, overlap সর্বোচ্চ 1 |
| Chunk file | download প্রতি **1টা**, sequential offset 0 → final আকার |
| Assembly | ❌ দরকার হয়নি, সরাসরি rename (2টা rename) |
| মোট WriteFile | 209,362,258 byte — দুই final-এর প্রায় **1.00004 গুণ** (chunk logসহ) |
| Chunk log write | 156 (download প্রতি 78) |
| RegSetValue | 209 |
| Scheduler file | `q_*.dt`/`s_*.dt` ধরনের file-এ 4টা ছোট write (মোট 14 byte) |

## 🔍 Findings

| বিষয় | কাজ |
|---|---|
| ✅ প্রায় 100 MiB-তেও split নেই | দুটো download-ই 1 chunk, offset একটানা 0 → 104,677,209 byte, write median প্রায় 14–15 KiB |
| ✅ অতিরিক্ত probe connection-ও নেই | মোট TCP Connect ঠিক 2টা; প্রতি connection-এ প্রায় 104.90 MB receive (file + প্রায় 221 KB header/অন্যান্য 🔍) |
| ✅ Download গুলো পরপর, সমান্তরাল নয় | Connect প্রায় 0.1s ও 19.6s-এ; rename প্রায় 13.1s ও 36.0s-এ; মাঝে প্রায় 6.5s বিরতি — queue/scheduler বা হাতে আবার শুরু, এক log দিয়ে আলাদা করা যায় না 🔍 |
| ✅ Scheduler state ছোঁয়া হয়েছে | Download শুরু/শেষের আশেপাশে scheduler file-এ ছোট write (প্রায় 0.0s, 13.1s, 19.6s, 32.3s) — queue state update-এর ছাপ 🔍 |
| ⚠️ Range-সমর্থক server-এর সঙ্গে বৈপরীত্য | BDIX-এর মতো Range-সমর্থক server-এ 50 MiB-তে 81 connection / 89 chunk split হয়েছিল (study-21); এখানে প্রায় দ্বিগুণ আকারেও **1 connection / 1 chunk** — 32-connection setting দুটোতেই এক |
| 🔍 Inference | Split-এর প্রধান শর্ত file আকার নয় — server-এর Range/resume সমর্থন বা server-ভিত্তিক connection সীমা। এই server সম্ভবত Range দেয়নি বা single-connection সীমা দিয়েছে। Study-18-এর 100 MiB single-connection ছবিরই পুনরাবৃত্তি |
| 🦀 JDM শিক্ষা | Probe-এ Range যাচাই-ই segmentation-এর প্রধান শর্ত; Range থাকলে তবেই dynamic split, না থাকলে single sequential download। আকার শুধু connection সংখ্যার উপরের সীমা ঠিক করবে। Sparse-file design-এ দুই ক্ষেত্রেই assembly থাকবে না; scheduler state SQLite-এ batch flush হবে |

## 📈 তুলনা (32-connection setting)

| File আকার | Connection | Chunk | Study |
|---|---|---|---|
| 1 KB–4 MiB | 1 | 1 | 22–25, 33–35 |
| 5 MiB (Range-সমর্থক/BDIX 🔍) | 20 | 19 | 19 |
| 5–10 MiB (Range ছাড়া 🔍) | 1 | 1 | 36, 37, 38 |
| 20 MiB (Range-সমর্থক 🔍) | 56 | 59 | 20 |
| 50 MiB (Range-সমর্থক/BDIX 🔍) | 81 | 89 | 21 |
| প্রায় 50.1 MiB × 3 (Range ছাড়া 🔍) | 1 করে | 1 করে | 39 |
| 100 MiB (Range ছাড়া 🔍) | 1 | 1 | 18 |
| **প্রায় 99.8 MiB × 2 (এই log, Range ছাড়া 🔍)** | **1 করে** | **1 করে** | **40** |

## ❓ অজানা

| বিষয় | কাজ |
|---|---|
| এই server Range দিয়েছিল কিনা | Log থেকে সরাসরি নিশ্চিত নয় — header দেখা যায় না; BDIX-এর split আচরণের সঙ্গে বৈপরীত্যই Range-অনুপস্থিতি বা server সীমার পরোক্ষ ছাপ 🔍 |
| Scheduler/queue দিয়ে চলেছে কিনা | Scheduler file ছোঁয়া হয়েছে, কিন্তু download গুলোর মাঝের বিরতি হাতে শুরু করলেও হতো — নিশ্চিত নয় 🔍 |
| Per-download setting আলাদা ছিল কিনা | User-এর 32-connection setting ধরে নেওয়া হয়েছে; download-ভিত্তিক সীমা থাকলে একই ছবি হতো |
