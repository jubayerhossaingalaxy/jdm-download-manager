# Study 31 — ProcMon Runtime 17 (filter ছাড়া, browserসহ)

> Clean-room: design-level পর্যবেক্ষণ, path generalized, personal/license/URL/cookie/IP/filename value রাখা হয়নি।
> User context: IDM default 8 connection, user সব download-এ **32 connection** set করে করেছেন।

## Inventory

| বিষয় | মান |
|---|---|
| Zip | প্রায় 15 MB |
| ভেতরে CSV | 1টা, প্রায় 298 MB |
| Event | 1,724,723 |
| সময়কাল | প্রায় 234.9s |
| Process | 41টা — filter কেটে দেওয়া হয়েছে ✅ |
| IDMan.exe event | 1,402,437 |
| chrome.exe event | 22,958 ✅ browser উপস্থিত |
| Final file | `.mp4`, প্রায় 1,125 MiB |
| TCP Connect / Disconnect | 83 / 83 |
| একসঙ্গে সর্বোচ্চ overlap | **ঠিক 32** 🔍 user-এর set করা cap-এর সরাসরি ছাপ |
| Chunk file (write হয়েছে) | 86টা, মোট প্রায় 1,125.9 MiB |
| Segment আকার | সর্বোচ্চ 46.84 MiB, median প্রায় 5.66 MiB, সর্বনিম্ন 221 byte |
| Assembly write | final `.mp4`-এ 242 write, প্রায় 1,125.4 MiB |
| মোট WriteFile | final-এর প্রায় 2.0 গুণ |
| TCP Receive | 723,646 বার, প্রায় 1,129.6 MiB |
| RegSetValue (IDMan) | 698 |

## Findings

| তথ্য | কাজ |
|---|---|
| Filter ছাড়া log-এ chrome.exe পুরো সময় উপস্থিত (2.5–233.9s) | Video capture পরিবেশ এবার ধরা পড়েছে |
| IDMan প্রথম TCP Connect log শুরুর প্রায় 23.8s পরে, ধাপে ধাপে 125.3s পর্যন্ত নতুন connection | Dynamic split চলমান |
| Overlap সর্বোচ্চ ঠিক 32 | User-এর 32-connection setting-ই cap; default 8 হলে overlap 8-এর কাছাকাছি থাকত 🔍 |
| আগের সব log-এর 32-cap ছাপ এখন ব্যাখ্যা হলো | Study 15–30-এর connection সংখ্যা 32 setting-এর ফল, IDM default নয় |
| Chunk 86টা, segment ক্রমশ ছোট (46.84 MiB → 221 byte) | Dynamic split শেষ মুহূর্ত পর্যন্ত |
| Assembly final-এ append, মোট write প্রায় 2.0 গুণ | Sparse-file direct write এই খরচ বাদ দেবে 🦀 |
| Native messaging host process আলাদা করে দেখা যায়নি | Capture handoff সম্ভবত log শুরুর আগে, অথবা extension সরাসরি IDMan-কে দিয়েছে 🔍 |

## তুলনা

| বিষয় | Study 28 | Study 29 | Study 30 | Study 31 |
|---|---|---|---|---|
| ধরন | HLS segment | HLS segment | HLS segment | এক file split, `.mp4` |
| Final আকার | অসম্পূর্ণ | প্রায় 635.5 MiB | প্রায় 559.7 MiB | প্রায় 1,125 MiB |
| Browser process | ❌ | ❌ | ❌ | ✅ chrome.exe |
| TCP Connect | 610 | 831 | 222 | 83 |
| Overlap সর্বোচ্চ | — | প্রায় 32 | প্রায় 32 | ঠিক 32 |
| মোট write | — | প্রায় 2.0 গুণ | প্রায় 2.0 গুণ | প্রায় 2.0 গুণ |

## JDM শিক্ষা

| সিদ্ধান্ত | কারণ |
|---|---|
| Connection cap user-setting, default সংযত (8-এর মতো), সর্বোচ্চ 32 | IDM default 8, user 32 করেছেন — দুটোই কাজ করে |
| Sparse-file direct write | Assembly দ্বিগুণ write বাদ |
| Extension capture + native messaging | Browser উপস্থিত থাকলেও host process ক্ষণস্থায়ী হতে পারে |
| Segment ownership | Overlap/retry write বাদ |

## অজানা

| বিষয় | কাজ |
|---|---|
| Capture handoff-এর ঠিক মুহূর্ত | Download বোতাম চাপার আগ থেকে log শুরু করলে ধরা পড়বে |
| Default 8 connection-এ একই file-এর আচরণ | তুলনার জন্য ঐচ্ছিক test |
