# Study 37 — ProcMon Runtime 23 (5–6 MiB, Range/split পুনর্যাচাই)

> Clean-room: design-level পর্যবেক্ষণ মাত্র। Path generalized, personal/license/URL/cookie/IP/filename value রাখা হয়নি।
> প্রেক্ষাপট: user IDM-এ connection setting **32** করে রেখেছেন (default 8); আগের সব log-ও এই setting-এর।

## 📊 এক নজরে

| বিষয় | মান |
|---|---|
| Event / সময়কাল | 15,820 / প্রায় 108.0s |
| Process | শুধু `IDMan.exe` |
| সম্পূর্ণ download | **4টা — 5.0 MiB × 2, 6.0 MiB × 2** |
| TCP Connect | 15 (কার্যকর data connection download প্রতি **1টা**) |
| Chunk file | download প্রতি **1টা**, sequential offset |
| Assembly | ❌ দরকার হয়নি, সরাসরি rename (4টা rename) |
| মোট WriteFile | 23,098,516 byte — চার final-এর প্রায় **1.001 গুণ** (chunk logসহ) |
| Chunk log write | 630 (4টা log file-এ) |
| RegSetValue | 446 |

## 🔍 Findings

| বিষয় | কাজ |
|---|---|
| ✅ 5 MiB ও 6 MiB — দুটোতেই split নেই | চারটা download-ই 1 chunk, offset একটানা 0 → final আকার, median/max write 16 KiB |
| ✅ কার্যকর connection 1টা করে | বড় receive 4টা (প্রায় 5.26 MB × 2, 6.31 MB × 2 — file + header); বাকি 11টা connection-এ মাত্র প্রায় 4–47 KB করে |
| 🔍 ছোট connection গুলো | সম্ভবত probe/metadata/redirect যাচাই — segment data নয়, নিশ্চিত নয় |
| ⚠️ Study-19-এর সঙ্গে আবার বৈপরীত্য | ঠিক একই 5.0 MiB আকারে study-19-এ 20 connection / 19 chunk-এ split হয়েছিল; study-36 ও এই log-এ 5–6 MiB-তেও 1 connection / 1 chunk |
| 🔍 Inference | Split-এর প্রধান শর্ত file আকার নয় — server-এর Range/resume সমর্থন। এই server সম্ভবত Range দেয়নি বা single-connection সীমা দিয়েছে; আকারভিত্তিক threshold (study-34/35-এর 4–5 MiB) সর্বজনীন নিয়ম নয় |
| 🦀 JDM শিক্ষা | Probe-এ Range যাচাই-ই segmentation-এর প্রধান শর্ত; Range থাকলে তবেই dynamic split, না থাকলে single sequential download। আকার শুধু connection সংখ্যার উপরের সীমা ঠিক করবে |

## 📈 তুলনা (32-connection setting)

| File আকার | Connection | Chunk | Study |
|---|---|---|---|
| 1 KB–4 MiB | 1 | 1 | 22–25, 33–35 |
| 5 MiB (Range-সমর্থক server 🔍) | 20 | 19 | 19 |
| 5 MiB (Range ছাড়া 🔍) | 1 | 1 | 36, 37 |
| **6 MiB (এই log)** | **1** | **1** | **37** |
| 20 MiB | 56 | 59 | 20 |
| 50 MiB | 81 | 89 | 21 |
| 100 MiB (Range ছাড়া 🔍) | 1 | 1 | 18 |

## ❓ অজানা

| বিষয় | কাজ |
|---|---|
| এই server Range দিয়েছিল কিনা | Log থেকে সরাসরি নিশ্চিত নয় — header দেখা যায় না; study-19-এর বৈপরীত্যই Range-অনুপস্থিতির পরোক্ষ ছাপ 🔍 |
| Per-download setting আলাদা ছিল কিনা | User-এর 32-connection setting ধরে নেওয়া হয়েছে; download-ভিত্তিক সীমা থাকলে একই ছবি হতো |
| ছোট connection গুলোর ভূমিকা | Probe/metadata অনুমান, নিশ্চিত নয় |
