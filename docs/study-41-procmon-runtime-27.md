# Study 41 — ProcMon Runtime 27 (প্রায় 200.3 MiB, Range ছাড়া single connection)

> Clean-room: design-level পর্যবেক্ষণ মাত্র। Path generalized, personal/license/URL/cookie/IP/filename value রাখা হয়নি।
> প্রেক্ষাপট: user IDM-এ connection setting **32** করে রেখেছেন (default 8); BDIX server Range দেয় বলে সেখানে split হয় — এই log-এর server সেই আচরণ দেখায়নি।

## 📊 এক নজরে

| বিষয় | মান |
|---|---|
| Event / সময়কাল | 54,436 / প্রায় 26.8s |
| Process | শুধু `IDMan.exe` |
| সম্পূর্ণ download | **1টা, 209,979,281 byte (প্রায় 200.3 MiB)** |
| TCP Connect | **1টা মোট — কার্যকর data connection 1টা**, disconnect download শেষে |
| Chunk file | **1টা**, sequential offset 0 → final আকার, write median প্রায় 15 KiB |
| Assembly | ❌ দরকার হয়নি, সরাসরি rename (1টা rename) |
| মোট WriteFile | 209,983,312 byte — final-এর প্রায় **1.00002 গুণ** (chunk logসহ) |
| Chunk log write | 80 |
| RegSetValue | 112 |
| Scheduler file | `q_*.dt`/`s_*.dt` ধরনের file-এ 2টা ছোট write (মোট 7 byte), শুরু ও শেষে |

## 🔍 Findings

| বিষয় | কাজ |
|---|---|
| ✅ প্রায় 200 MiB-তেও split নেই | একটাই chunk, offset একটানা 0 → 209,979,281 byte; 32-connection setting সত্ত্বেও বাড়তি segment connection খোলেনি |
| ✅ অতিরিক্ত probe connection-ও নেই | মোট TCP Connect ঠিক 1টা, TCP Send মাত্র 4টা (request ধরনের 🔍); receive প্রায় 210.4 MB (file + প্রায় 433 KB header/অন্যান্য 🔍) |
| ✅ Scheduler state ছোঁয়া হয়েছে | Download শুরুর মুহূর্তে ও rename-এর সময় scheduler file-এ ছোট write — queue state update-এর ছাপ 🔍; queue দিয়ে চলেছে কিনা এক log দিয়ে নিশ্চিত নয় |
| ⚠️ Range-সমর্থক server-এর সঙ্গে সবচেয়ে বড় বৈপরীত্য | BDIX-এর মতো Range-সমর্থক server-এ 50 MiB-তে 81 connection / 89 chunk split হয়েছিল (study-21); এখানে তার প্রায় চার গুণ আকারেও **1 connection / 1 chunk** — 32-connection setting দুটোতেই এক |
| 🔍 Inference | Split-এর প্রধান শর্ত file আকার নয় — server-এর Range/resume সমর্থন বা server-ভিত্তিক connection সীমা। এই server সম্ভবত Range দেয়নি বা single-connection সীমা দিয়েছে। Study-18/40-এর 100 MiB single-connection ছবিরই বড় আকারে পুনরাবৃত্তি |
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
| প্রায় 99.8–100 MiB (Range ছাড়া 🔍) | 1 করে | 1 করে | 18, 40 |
| **প্রায় 200.3 MiB (এই log, Range ছাড়া 🔍)** | **1** | **1** | **41** |

## ❓ অজানা

| বিষয় | কাজ |
|---|---|
| এই server Range দিয়েছিল কিনা | Log থেকে সরাসরি নিশ্চিত নয় — header দেখা যায় না; BDIX-এর split আচরণের সঙ্গে বৈপরীত্যই Range-অনুপস্থিতি বা server সীমার পরোক্ষ ছাপ 🔍 |
| Scheduler/queue দিয়ে চলেছে কিনা | Scheduler file ছোঁয়া হয়েছে, কিন্তু হাতে শুরু করলেও একই ছাপ পড়ত — নিশ্চিত নয় 🔍 |
| Per-download setting আলাদা ছিল কিনা | User-এর 32-connection setting ধরে নেওয়া হয়েছে; download-ভিত্তিক সীমা থাকলে একই ছবি হতো |
