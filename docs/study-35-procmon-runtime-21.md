# Study 35 — ProcMon Runtime 21 (4 MiB, split threshold যাচাই)

> Clean-room: design-level পর্যবেক্ষণ মাত্র। Path generalized, personal/license/URL/cookie/IP/filename value রাখা হয়নি।
> প্রেক্ষাপট: user IDM-এ connection setting **32** করে রেখেছেন (default 8); আগের সব log-ও এই setting-এর।

## 📊 এক নজরে

| বিষয় | মান |
|---|---|
| Event / সময়কাল | 10,719 / প্রায় 96.6s |
| Process | শুধু `IDMan.exe` |
| সম্পূর্ণ download | **3টা, প্রতিটা ঠিক 4.0 MiB** (4,194,304 byte) |
| TCP Connect | 18 (কার্যকর data connection download প্রতি **1টা**) |
| Chunk file | download প্রতি **1টা**, sequential offset |
| Assembly | ❌ দরকার হয়নি, সরাসরি rename (3টা rename) |
| মোট WriteFile | 12,618,477 byte — তিন final-এর প্রায় **1.003 গুণ** (chunk logসহ) |
| Chunk log write | 728 (4টা log file-এ) |
| RegSetValue | 512 |

## 🔍 Findings

| বিষয় | কাজ |
|---|---|
| ✅ 4 MiB-তেও split নেই | তিনটা download-ই 1 chunk, offset একটানা 0 → 4.0 MiB, median/max write 16 KiB |
| ✅ কার্যকর connection 1টা করে | প্রতি download-এ এক connection-এই প্রায় 4.013 MiB receive (file + header); বাকি 15টা connection-এ মাত্র প্রায় 4–47 KB করে |
| 🔍 ছোট connection গুলো | সম্ভবত probe/metadata/redirect যাচাই — segment data নয়, নিশ্চিত নয় |
| ✅ Threshold আরও সংকীর্ণ হলো | Split সীমা এখন **4 MiB-এর উপরে ও 5 MiB-এর নিচে** (study-19-এ 5 MiB-তে 20 connection, 32 setting-এ) |
| 🦀 JDM শিক্ষা | 4 MiB পর্যন্ত single connection যথেষ্ট; Range যাচাই করে তবেই segmentation, ছোট file-এ handshake খরচ বাঁচে |

## 📈 তুলনা (32-connection setting)

| File আকার | Connection | Chunk | Study |
|---|---|---|---|
| 1 KB–3 MiB | 1 | 1 | 22–25, 33, 34 |
| **4 MiB** | **1** | **1** | **35** |
| 5 MiB | 20 | 19 | 19 |
| 20 MiB | 56 | 59 | 20 |
| 50 MiB | 81 | 89 | 21 |

## ❓ অজানা

| বিষয় | কাজ |
|---|---|
| Split threshold ঠিক 4–5 MiB-এর কোথায় | Design-এর জন্য বর্তমান সীমাই যথেষ্ট; নিখুঁত করতে 4–5 MiB-এর মাঝের আকারের log লাগবে |
| Server Range দিয়েছিল কিনা | এই log থেকে সরাসরি নিশ্চিত নয় — Range না থাকলেও একই ছবি হতো, তবে একই test ধারায় 5 MiB split হয়েছে (study-19) |
| ছোট connection গুলোর ভূমিকা | Probe/metadata অনুমান, নিশ্চিত নয় |
