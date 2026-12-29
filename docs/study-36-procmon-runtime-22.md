# Study 36 — ProcMon Runtime 22 (5 MiB, split threshold পুনর্যাচাই)

> Clean-room: design-level পর্যবেক্ষণ মাত্র। Path generalized, personal/license/URL/cookie/IP/filename value রাখা হয়নি।
> প্রেক্ষাপট: user IDM-এ connection setting **32** করে রেখেছেন (default 8); আগের সব log-ও এই setting-এর।

## 📊 এক নজরে

| বিষয় | মান |
|---|---|
| Event / সময়কাল | 7,547 / প্রায় 34.9s |
| Process | শুধু `IDMan.exe` |
| সম্পূর্ণ download | **2টা, প্রতিটা ঠিক 5.0 MiB** (5,242,880 byte, `.bin` ধরনের) |
| TCP Connect | 8 (কার্যকর data connection download প্রতি **1টা**) |
| Chunk file | download প্রতি **1টা**, sequential offset |
| Assembly | ❌ দরকার হয়নি, সরাসরি rename (2টা rename) |
| মোট WriteFile | 10,500,832 byte — দুই final-এর প্রায় **1.001 গুণ** (chunk logসহ) |
| Chunk log write | 325 (2টা log file-এ) |
| RegSetValue | 223 |

## 🔍 Findings

| বিষয় | কাজ |
|---|---|
| ✅ 5 MiB-তেও এবার split নেই | দুটো download-ই 1 chunk, offset একটানা 0 → 5.0 MiB, median/max write 16 KiB |
| ✅ কার্যকর connection 1টা করে | প্রতি download-এ এক connection-এই প্রায় 5.258 MB receive (file + header); বাকি 6টা connection-এ মাত্র প্রায় 4–34 KB করে |
| 🔍 ছোট connection গুলো | সম্ভবত probe/metadata/অন্য যাচাই — segment data নয়, নিশ্চিত নয় |
| ⚠️ Study-19-এর সঙ্গে সরাসরি বৈপরীত্য | ঠিক একই 5.0 MiB আকারে study-19-এ 20 connection / 19 chunk-এ split হয়েছিল, এখানে 1 connection / 1 chunk |
| 🔍 Inference | Split threshold শুধু আকারভিত্তিক নয় — 4–5 MiB সীমা (study-34/35) সর্বজনীন নিয়ম নয়; server-এর Range/resume সমর্থনই প্রধান শর্ত, এই server সম্ভবত Range দেয়নি বা single-connection সীমা দিয়েছে |
| 🦀 JDM শিক্ষা | Probe-এ Range যাচাই-ই segmentation-এর প্রধান শর্ত; আকার শুধু connection সংখ্যার উপরের সীমা ঠিক করবে, split হবে কিনা তা নয় |

## 📈 তুলনা (32-connection setting)

| File আকার | Connection | Chunk | Study |
|---|---|---|---|
| 1 KB–4 MiB | 1 | 1 | 22–25, 33–35 |
| 5 MiB (Range-সমর্থক server 🔍) | 20 | 19 | 19 |
| **5 MiB (এই log)** | **1** | **1** | **36** |
| 20 MiB | 56 | 59 | 20 |
| 50 MiB | 81 | 89 | 21 |
| 100 MiB (Range ছাড়া 🔍) | 1 | 1 | 18 |

## ❓ অজানা

| বিষয় | কাজ |
|---|---|
| এই server Range দিয়েছিল কিনা | Log থেকে সরাসরি নিশ্চিত নয় — header দেখা যায় না; study-19-এর বৈপরীত্যই Range-অনুপস্থিতির পরোক্ষ ছাপ 🔍 |
| Per-download setting আলাদা ছিল কিনা | User-এর 32-connection setting ধরে নেওয়া হয়েছে; download-ভিত্তিক সীমা থাকলে একই ছবি হতো |
| ছোট connection গুলোর ভূমিকা | Probe/metadata অনুমান, নিশ্চিত নয় |
