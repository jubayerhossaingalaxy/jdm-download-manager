# Study 32 — ProcMon Runtime 18: YouTube Capture Moment

> Clean-room: design-level observation only। কোনো personal/license/URL/cookie/IP/filename value রাখা হয়নি, path generalized। User context: YouTube video, log Download বোতাম চাপার আগ থেকে শুরু, filter সরানো, IDM connection setting 32 (default 8 নয়)।

## 📊 এক নজরে

| বিষয় | মান |
|---|---|
| Zip / CSV | 4.1 MB zip, ভেতরে 1টা CSV প্রায় 69.9 MB |
| Event | 407,924 |
| Process | filter ছাড়া — chrome.exe 91,377 event, IDMan.exe 38,782 event |
| Browser উপস্থিতি | ✅ chrome.exe পুরো capture জুড়ে |
| Native messaging host | ❌ আলাদা process দেখা যায়নি |
| IDMan প্রথম event | log শুরুর প্রায় 3.5s পরে 🔍 |
| প্রথম TCP Connect | IDMan প্রথম event-এর প্রায় 0.2s পরে |
| TCP Connect মোট | 79 |
| Chunk file | 99টা নাম, মোট write প্রায় 141.7 MiB |
| Assembly | capture-এ দেখা যায়নি — download চলমান অবস্থায় log শেষ 🔍 |
| RegSetValue | 320 |

## 🔍 Capture Handoff

| পর্যবেক্ষণ | কাজ |
|---|---|
| chrome.exe আগে থেকে সক্রিয়, IDMan পরে সক্রিয় | Extension → app handoff-এর পরিবেশ ধরা পড়েছে ✅ |
| IDMMsgHost / integrator process নেই | Host হয় আগে থেকে চলছিল, নয়তো handoff সরাসরি চলমান IDMan-এ গেছে 🔍 |
| IDMan সক্রিয় হওয়ার প্রায় 0.2s-এ প্রথম connection | Capture-এর পর download শুরু প্রায় তাৎক্ষণিক |
| Connection ধাপে ধাপে 79 পর্যন্ত | Dynamic split চলমান, 32-setting-এর সঙ্গে মেলে |

## 🦀 JDM শিক্ষা

| সিদ্ধান্ত | কাজ |
|---|---|
| Extension capture → native messaging → app | একই handoff ছন্দ, নিজের protocol-এ |
| Capture থেকে download শুরু দ্রুত | Probe + প্রথম segment দেরি ছাড়া |
| Host process হালকা/অদৃশ্য | MsgHost পাতলা সেতু, study-07-এর design |

## তুলনা

| বিষয় | Study 31 | Study 32 (নতুন) |
|---|---|---|
| Browser process | ✅ chrome.exe | ✅ chrome.exe |
| Capture মুহূর্ত | handoff log শুরুর আগে 🔍 | handoff পরিবেশ ধরা পড়েছে ✅ |
| Native host | দেখা যায়নি | দেখা যায়নি |
| ধরন | এক file split, সম্পূর্ণ | এক file split, চলমান |
| Connection | 83, overlap ঠিক 32 | 79 |

## ❓ অজানা

| বিষয় | কাজ |
|---|---|
| Host process কেন দেখা যায়নি | আগে থেকে চলমান কিনা নিশ্চিত নয় |
| Final file আকার / assembly | সম্পূর্ণ download-এর log লাগবে |
