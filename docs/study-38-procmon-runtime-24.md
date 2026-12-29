# Study 38 — ProcMon Runtime 24 (প্রায় 10.1 MiB × 3, Range/split পুনর্যাচাই)

> Clean-room: design-level পর্যবেক্ষণ মাত্র। Path generalized, personal/license/URL/cookie/IP/filename value রাখা হয়নি।
> প্রেক্ষাপট: user IDM-এ connection setting **32** করে রেখেছেন (default 8); আগের সব log-ও এই setting-এর।

## 📊 এক নজরে

| বিষয় | মান |
|---|---|
| Event / সময়কাল | 18,342 / প্রায় 31.3s |
| Process | শুধু `IDMan.exe` |
| সম্পূর্ণ download | **3টা, প্রতিটা 10,589,104 byte (প্রায় 10.1 MiB, `.zip` ধরনের)** |
| TCP Connect | **3টা মোট — download প্রতি কার্যকর data connection 1টা** |
| Chunk file | download প্রতি **1টা**, sequential offset 0 → final আকার |
| Assembly | ❌ দরকার হয়নি, সরাসরি rename (3টা rename) |
| মোট WriteFile | 31,778,044 byte — তিন final-এর প্রায় **1.0003 গুণ** (chunk logসহ) |
| Chunk log write | 216 (3টা log file-এ) |
| RegSetValue | 288 |

## 🔍 Findings

| বিষয় | কাজ |
|---|---|
| ✅ প্রায় 10.1 MiB-তেও split নেই | তিনটা download-ই 1 chunk, offset একটানা 0 → 10,589,104 byte, write median প্রায় 15.4 KiB, max 16 KiB |
| ✅ অতিরিক্ত probe connection-ও নেই | মোট TCP Connect ঠিক 3টা; প্রতি connection-এ প্রায় 10.62 MB receive (file + header), study-36/37-এর ছোট probe connection গুলো এখানে অনুপস্থিত |
| ✅ Download গুলো পরপর, সমান্তরাল নয় | Connect প্রায় 0.1s, 6.3s, 26.8s-এ; প্রতিটা chunk write span প্রায় 2.2–2.3s, শেষের সঙ্গে সঙ্গে rename |
| ⚠️ Study-19-এর সঙ্গে আবার বৈপরীত্য | 5 MiB-তে study-19-এ 20 connection / 19 chunk split হয়েছিল; এখানে দ্বিগুণ আকারের file-এও (প্রায় 10.1 MiB) 1 connection / 1 chunk, 32-connection setting সত্ত্বেও |
| 🔍 Inference | Split-এর প্রধান শর্ত file আকার নয় — server-এর Range/resume সমর্থন বা server-ভিত্তিক connection সীমা। এই server সম্ভবত Range দেয়নি বা single-connection সীমা দিয়েছে; study-17-এর প্রায় 10 MiB single-connection ছবির পুনরাবৃত্তি |
| 🦀 JDM শিক্ষা | Probe-এ Range যাচাই-ই segmentation-এর প্রধান শর্ত; Range থাকলে তবেই dynamic split, না থাকলে single sequential download। আকার শুধু connection সংখ্যার উপরের সীমা ঠিক করবে, split হবে কিনা তা নয় |

## 📈 তুলনা (32-connection setting)

| File আকার | Connection | Chunk | Study |
|---|---|---|---|
| 1 KB–4 MiB | 1 | 1 | 22–25, 33–35 |
| 5 MiB (Range-সমর্থক server 🔍) | 20 | 19 | 19 |
| 5–6 MiB (Range ছাড়া 🔍) | 1 | 1 | 36, 37 |
| **প্রায় 10.1 MiB × 3 (এই log)** | **1 করে** | **1 করে** | **38** |
| 20 MiB | 56 | 59 | 20 |
| 50 MiB | 81 | 89 | 21 |
| 100 MiB (Range ছাড়া 🔍) | 1 | 1 | 18 |

## ❓ অজানা

| বিষয় | কাজ |
|---|---|
| এই server Range দিয়েছিল কিনা | Log থেকে সরাসরি নিশ্চিত নয় — header দেখা যায় না; study-19-এর বৈপরীত্যই Range-অনুপস্থিতি বা server সীমার পরোক্ষ ছাপ 🔍 |
| Per-download setting আলাদা ছিল কিনা | User-এর 32-connection setting ধরে নেওয়া হয়েছে; download-ভিত্তিক সীমা থাকলে একই ছবি হতো |
| দ্রুত শেষ হওয়া split না-হওয়ার কারণ কিনা | প্রতি download প্রায় 2.2s-এ শেষ; split সিদ্ধান্তের আগেই শেষ হওয়ার সম্ভাবনা এক log দিয়ে বাদ দেওয়া যায় না 🔍 |
