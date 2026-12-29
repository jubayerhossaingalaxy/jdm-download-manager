# Study 34 — ProcMon Runtime 20 (3 MiB, split threshold যাচাই)

> Clean-room: design-level পর্যবেক্ষণ মাত্র। Path generalized, personal/license/URL/cookie/IP/filename value রাখা হয়নি।
> প্রেক্ষাপট: user IDM-এ connection setting **32** করে রেখেছেন (default 8); আগের সব log-ও এই setting-এর।

## 📊 এক নজরে

| বিষয় | মান |
|---|---|
| Event / সময়কাল | 5,078 / প্রায় 41.9s |
| Process | শুধু `IDMan.exe` |
| সম্পূর্ণ download | **2টা, প্রতিটা ঠিক 3.0 MiB** (3,145,728 byte) |
| TCP Connect | 7 (কার্যকর data connection download প্রতি **1টা**) |
| Chunk file | download প্রতি **1টা**, sequential offset |
| Assembly | ❌ দরকার হয়নি, সরাসরি rename |
| মোট WriteFile | 6,304,377 byte — দুই final-এর প্রায় **1.002 গুণ** (chunk logসহ) |
| Chunk log write | 286 |
| RegSetValue | 225 |

## 🔍 Findings

| বিষয় | কাজ |
|---|---|
| ✅ 3 MiB-তেও split নেই | দুটো download-ই 1 chunk, offset একটানা 0 → 3.0 MiB, median write 16 KiB |
| ✅ কার্যকর connection 1টা করে | প্রতি download-এ এক connection-এই প্রায় 3.16 MB receive (file + header); বাকি connection গুলোতে মাত্র প্রায় 4–37 KB |
| 🔍 ছোট connection গুলো | সম্ভবত probe/metadata/redirect যাচাই — segment data নয়, নিশ্চিত নয় |
| ✅ Threshold সংকীর্ণ হলো | Split সীমা এখন **3 MiB-এর উপরে ও 5 MiB-এর নিচে** (study-19-এ 5 MiB-তে 20 connection, 32 setting-এ) |
| 🦀 JDM শিক্ষা | 3 MiB পর্যন্ত single connection যথেষ্ট; Range যাচাই করে তবেই segmentation, ছোট file-এ handshake খরচ বাঁচে |

## 📈 তুলনা (32-connection setting)

| File আকার | Connection | Chunk | Study |
|---|---|---|---|
| 1 KB–2 MiB | 1 | 1 | 22–25, 33 |
| **3 MiB** | **1** | **1** | **34** |
| 5 MiB | 20 | 19 | 19 |
| 20 MiB | 56 | 59 | 20 |
| 50 MiB | 81 | 89 | 21 |

## ❓ অজানা

| বিষয় | কাজ |
|---|---|
| Split threshold ঠিক 3–5 MiB-এর কোথায় | Range-সমর্থক একই server থেকে **4 MiB**-এর log লাগবে |
| Server Range দিয়েছিল কিনা | এই log থেকে সরাসরি নিশ্চিত নয় — Range না থাকলেও একই ছবি হতো |
| ছোট connection গুলোর ভূমিকা | Probe/metadata অনুমান, নিশ্চিত নয় |
