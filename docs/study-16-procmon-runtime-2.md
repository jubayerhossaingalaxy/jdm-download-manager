# 🪟 Study 16 — Process Monitor Runtime Observation 2

> Clean-room: শুধু আচরণ/design-level তথ্য। কোনো personal value, URL, cookie, password, license/serial, IP, আসল filename বা user path এখানে রাখা হয়নি। Path generalized। আগের পর্যবেক্ষণ: [study-15-procmon-runtime.md](study-15-procmon-runtime.md)

## 📋 Log সারাংশ

| বিষয় | পর্যবেক্ষণ |
|---|---|
| Source | `Logfile-212ad6b1.CSV` |
| Event | 56,378 |
| সময়কাল | প্রায় 113 সেকেন্ড |
| Process | শুধু `IDMan.exe` (filter অনুযায়ী) |
| Thread | 7 create / 7 exit |
| Result | 55,508 SUCCESS; বাকি বেশিরভাগ NAME NOT FOUND (654, optional setting খোঁজা) |
| শেষ অবস্থা | Log শেষেও TCP Receive/Disconnect চলছিল — এই capture-এ download শেষ/assembly দেখা যায়নি 🔍 |

## 🔢 Operation হিসাব

| Tool | কাজ | Free |
|---|---|---|
| TCP Receive | 32,634 বার, মোট প্রায় 103.6 MB, median 1,440 byte | ✅ |
| WriteFile | 15,328 বার, মোট প্রায় 104.7 MB | ✅ |
| RegQueryValue / RegSetValue | 1,443 / 282 বার | ✅ |
| TCP TCPCopy | 1,171 বার | ✅ |
| CreateFile / CloseFile | 999 / 994 বার | ✅ |
| TCP Send | 414 বার, মোট প্রায় 0.41 MB | ✅ |
| ReadFile | 207 বার, মোট প্রায় 6.0 MB | ✅ |
| TCP Connect / Disconnect | 132 / 132 বার | ✅ |
| TCP Retransmit | 17 বার | ✅ |
| SetDispositionInformationEx | 5 বার | ✅ |
| SetRenameInformationFile | 2 বার (দুটোই temp folder-এর ভেতরে) | ✅ |

## 🌐 Network আচরণ ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| Connection ঢেউ | শুরুতে 32টা connect, তারপর প্রায় 30s, 50s ও 60s-এ আবার 32টা করে connect-এর ঢেউ; মাঝে অল্প কয়েকটা |
| মোট connect | 132টা, প্রতিটা আলাদা local endpoint; গন্তব্য endpoint মাত্র 2টা (নাম/IP বাদ) |
| Send/Receive অনুপাত | Send 414 বনাম Receive 32,634 — request ছোট, data বড় |
| Inference 🔍 | একসঙ্গে সর্বোচ্চ 32 connection-এর ছাপ; segment শেষ/refresh হলে নতুন connection-এর ঢেউ ওঠে, connection reuse সীমিত |

**শিক্ষা 🦀:** JDM-এ connection pool + keep-alive reuse রাখলে এই পুনঃconnect-এর খরচ (TLS handshakeসহ) কমবে; সর্বোচ্চ 32 connection cap spec-এর সঙ্গে মেলে।

## 🧩 Temp chunk আচরণ ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| জায়গা | `%USERPROFILE%\AppData\Roaming\IDM\DwnlData\<user>\<job>\` |
| Chunk file | Write পাওয়া 37টা segment file |
| প্রথম ঢেউ | প্রথম প্রায় 11 সেকেন্ডে 32টা chunk file-এ লেখা শুরু |
| পরের split | প্রায় 41–45 সেকেন্ডে আরও 5টা chunk file — মাঝপথে dynamic split-এর ছাপ 🔍 |
| Segment আকার (এই capture-এ লেখা) | বেশিরভাগ প্রায় 2.4–4.4 MB, সবচেয়ে বড় প্রায় 8.0 MB, নতুন splitগুলো ছোট |
| Log file | একটা `log_<n>.log`-এ 6,862 বার ছোট write (median 32 byte, মোট প্রায় 346 KB) |
| Assembly | এই capture-এ `.cnv.tmp` assembly/final rename দেখা যায়নি; ReadFile মাত্র প্রায় 6 MB |
| মোট WriteFile byte | প্রায় 104.7 MB — received data-র প্রায় সমান, কারণ assembly পুনর্লিখন এই log-এ নেই |

**শিক্ষা 🦀:** Chunk log-এ ঘন ঘন ছোট write (6,862 বার) disk-এ বাড়তি চাপ। JDM-এ segment progress SQLite-তে batch flush (1s/1MB) হলে এই চাপ অনেক কমবে; sparse-file direct write-এ assembly-ও থাকবে না।

## 🗄️ Settings/state storage ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| মূল জায়গা | `HKCU\SOFTWARE\DownloadManager` |
| Per-download state | সংখ্যা-নামের subkey এই log-এ 1টা (সক্রিয় download) |
| সংরক্ষিত তথ্যের ধরন | Downloaded পরিমাণ, speed, URL/header/cookie/auth-সংক্রান্ত field, local filename, segment-সংখ্যা ধরনের field (value বাদ) |
| Update ঘনত্ব | 282 RegSetValue, 1,443 RegQueryValue এই এক capture-এই |
| Final file ধরন | `.iso` extension-এর path check 67 বার — final file সম্ভবত ISO ধরনের 🔍 (নাম বাদ) |

**শিক্ষা 🦀:** আগের log-এর মতোই Registry-তে per-download state ও ঘন ঘন update। JDM-এ এক SQLite DB (WAL + transaction), cookie/auth DPAPI, settings Registry-তে নয় — সিদ্ধান্ত অপরিবর্তিত।

## ⚖️ Study 15-এর সঙ্গে তুলনা

| বিষয় | Study 15 | Study 16 (এই log) |
|---|---|---|
| Event / সময়কাল | 36,117 / প্রায় 51s | 56,378 / প্রায় 113s |
| TCP Connect | 39 | 132 (32 করে ঢেউ) |
| Chunk file | 19 | 37 (32 + পরে 5 split) |
| Received data | — (assemblyসহ প্রায় 100 MB final) | প্রায় 103.6 MB, তখনো চলছিল |
| মোট WriteFile | প্রায় 292 MB (final-এর প্রায় 3 গুণ) | প্রায় 104.7 MB (assembly এই log-এ নেই) |
| Assembly `.cnv.tmp` | ✅ দেখা গেছে, পুরো file পুনর্লিখন | ❌ এই capture-এ নেই |
| Chunk log write | 2,060 বার | 6,862 বার |
| RegSetValue | 292 | 282 |
| Per-download subkey | 2টা | 1টা |
| Thread create | 14 | 7 |

**নতুন শিক্ষা 🔍:** (১) 32-connection cap-এর শক্ত ছাপ — connect ঢেউ ঠিক 32 করে; (২) মাঝপথে নতুন chunk file = dynamic split বাস্তবে ঘটে; (৩) connection reuse কম, segment শেষে নতুন connect; (৪) assembly না থাকলে write প্রায় 1 গুণই থাকে — 3 গুণ write-এর মূল কারণ assembly পুনর্লিখন, যা sparse-file design বাদ দেবে।

## ❓ এখনো অজানা

| বিষয় | কারণ |
|---|---|
| আসল split threshold | Split ঘটতে দেখা গেছে, কিন্তু কোন শর্তে তা এই log থেকে নিশ্চিত নয় |
| Connection ঢেউয়ের সঠিক কারণ | Segment শেষ, timeout, না server-এর সীমা — আলাদা করা যায়নি |
| Site অনুযায়ী video capture | এই log-এও browser process ছিল না |
