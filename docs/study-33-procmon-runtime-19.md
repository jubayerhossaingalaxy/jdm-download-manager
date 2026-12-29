# Study 33 — ProcMon Runtime 19 (ছোট file, split threshold যাচাই)

> Clean-room: design-level পর্যবেক্ষণ মাত্র। Path generalized, personal/license/URL/cookie/IP/filename value রাখা হয়নি।
> প্রেক্ষাপট: user IDM-এ connection setting **32** করে রেখেছেন (default 8); আগের সব log-ও এই setting-এর।

## 📊 এক নজরে

| বিষয় | মান |
|---|---|
| Event / সময়কাল | 7,878 / প্রায় 39.7s |
| Process | শুধু `IDMan.exe` |
| সম্পূর্ণ download | **2টা, প্রতিটা ঠিক 2.0 MiB** (`.zip` ধরনের) |
| TCP Connect | 11 (কার্যকর segment connection download প্রতি 1টা) |
| Chunk file | download প্রতি **1টা**, sequential offset |
| Assembly | ❌ দরকার হয়নি, সরাসরি rename |
| মোট WriteFile | final-এর প্রায় 1.0 গুণ (chunk log বাদে) |
| Chunk log write | 524 (3টা job folder-এ) |
| RegSetValue | 394 |

## 🔍 Findings

| বিষয় | কাজ |
|---|---|
| ✅ প্রত্যাশিত 3/4 MiB নয় | এই log-এ দুটো সম্পূর্ণ download-ই ঠিক 2.0 MiB — study-24-এর 2 MiB আচরণের পুনরাবৃত্তি |
| ✅ Single segment | প্রতিবার 1 chunk, offset একটানা বাড়ে (0 → 2 MiB), split/assembly নেই |
| 🔍 মাঝের একটি job | শুধু chunk log write ও প্রায় 0.12 MiB receive, কোনো chunk data/rename নেই — সম্ভবত probe/বাতিল/ব্যর্থ চেষ্টা, নিশ্চিত নয় |
| ✅ Threshold অপরিবর্তিত | Split সীমা এখনো **2 MiB-এর উপরে ও 5 MiB-এর নিচে** (study-19-এ 5 MiB-তে 20 connection, 32 setting-এ) |
| 🦀 JDM শিক্ষা | 2 MiB পর্যন্ত single connection যথেষ্ট; Range যাচাই করে তবেই segmentation |

## 📈 তুলনা (32-connection setting)

| File আকার | Connection | Chunk | Study |
|---|---|---|---|
| 1 KB–2 MiB | 1 | 1 | 22–25, **33** |
| 5 MiB | 20 | 19 | 19 |
| 20 MiB | 56 | 59 | 20 |
| 50 MiB | 81 | 89 | 21 |

## ❓ অজানা

| বিষয় | কাজ |
|---|---|
| Split threshold ঠিক 2–5 MiB-এর কোথায় | Range-সমর্থক একই server থেকে **3 MiB ও 4 MiB**-এর আলাদা log লাগবে — এই log তা সংকীর্ণ করে না |
| মাঝের job-এর প্রকৃতি | Probe/বাতিল কিনা নিশ্চিত নয় |
