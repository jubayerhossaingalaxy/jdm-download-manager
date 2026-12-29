# 🪟 Study 15 — Process Monitor Runtime Observation

> Clean-room: শুধু আচরণ/design-level তথ্য। কোনো personal value, URL, cookie, password, license/serial, computer name, IP বা আসল filename এখানে রাখা হয়নি। Path generalized।

## 📋 Log সারাংশ

| বিষয় | পর্যবেক্ষণ |
|---|---|
| Source | `Logfile.CSV` (PML binary; CSV-ই যথেষ্ট, PML parse করা হয়নি) |
| Event | 36,117 |
| সময়কাল | প্রায় 51 সেকেন্ড |
| Process | শুধু `IDMan.exe` (filter অনুযায়ী) |
| Thread | 14 create / 13 exit |
| Result | 35,550 SUCCESS; বাকি বেশিরভাগ NAME NOT FOUND (optional setting খোঁজা) |

## 🔢 Operation হিসাব

| Tool | কাজ | Free |
|---|---|---|
| TCP Receive | 22,934 বার | ✅ |
| WriteFile | 8,529 বার, median 16 KiB | ✅ |
| CreateFile / CloseFile | 621 / 577 বার | ✅ |
| RegQueryValue / RegSetValue | 485 / 292 বার | ✅ |
| ReadFile | 344 বার | ✅ |
| TCP Send | 130 বার | ✅ |
| TCP Connect / Disconnect | 39 / 41 বার | ✅ |
| SetDispositionInformationEx | 57 বার (delete-এর প্রস্তুতি) | ✅ |
| SetRenameInformationFile | 1 বার (final rename) | ✅ |

## 🌐 Network আচরণ ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| Connection | 39টা TCP connect, 35টা endpoint থেকে receive |
| Send/Receive অনুপাত | Send মাত্র 130, Receive 22,934 — request ছোট, data বড় |
| গন্তব্য | একটাই HTTPS media-cache ধরনের host (নাম বাদ দেওয়া হয়েছে) |
| Inference 🔍 | অনেক parallel segment connection, প্রতিটা আলাদা Range request |

## 🧩 Temp chunk আচরণ ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| জায়গা | `%USERPROFILE%\AppData\Roaming\IDM\DwnlData\<user>\<job>\` |
| Chunk file | 19টা segment file (`<base>`, `<base>1`, `<base>2`, … ধরনের নাম) |
| Segment আকার | কয়েকটা প্রায় 10 MiB পর্যন্ত, পরেরগুলো ক্রমশ ছোট — dynamic split-এর ছাপ 🔍 |
| Log file | `log_<n>.log` ধরনের file-এ ঘন ঘন ছোট write (2,060 বার) |
| State file | `<timestamp>f<n>` ধরনের ছোট file-এ 219 বার write |
| Assembly | Chunk পড়ে `<base>.cnv.tmp`-এ পুরো file আবার লেখা (প্রায় 100 MB), তারপর rename |
| Cleanup | Assembly শেষে chunk/log delete (57টা disposition) |
| মোট WriteFile byte | প্রায় 292 MB — final file-এর প্রায় 3 গুণ, কারণ chunk + log + assembly পুনর্লিখন |

**শিক্ষা 🦀:** JDM-এ sparse-file direct write হলে assembly পুনর্লিখনই থাকবে না — disk write প্রায় 3 গুণ কম, 99% freeze নেই।

## 🗄️ Settings/state storage ✅ Observed

| বিষয় | পর্যবেক্ষণ |
|---|---|
| মূল জায়গা | `HKCU\SOFTWARE\DownloadManager` |
| Per-download state | সংখ্যা-নামের subkey (এই log-এ 2টা) — প্রতিটা download-এর আলাদা entry |
| সংরক্ষিত তথ্যের ধরন | Status, downloaded পরিমাণ, speed, file size, local path/name, category, URL, header/referer/user-agent, cookie ও auth-সংক্রান্ত field (value বাদ) |
| Global setting | TempPath, proxy mode, queue, maxID ধরনের value |
| Optional setting | অনেক NAME NOT FOUND — না থাকলে default ধরে নেওয়া হয় |
| অন্য registry | File association (`.mp4` ধরনের) ও font/UI সংক্রান্ত Windows key |

**শিক্ষা 🦀:** Registry-তে per-download state ছড়ানো ও ঘন ঘন update (292 RegSetValue এই ছোট log-এই)। JDM-এ এক SQLite DB (WAL + transaction), cookie/auth DPAPI দিয়ে সুরক্ষিত, settings কখনো Registry-তে নয়।

## 🏁 Completion আচরণ ✅ Observed

| ধাপ | কাজ |
|---|---|
| ১ | সব chunk পড়া |
| ২ | `.cnv.tmp`-এ assembly লেখা |
| ৩ | Rename করে final file |
| ৪ | Chunk/log/state file delete |
| ৫ | File association যাচাই (কোন player-এ খুলবে) |

## ❓ এখনো অজানা

| বিষয় | কারণ |
|---|---|
| আসল split threshold | একটা download-এর log দিয়ে নিয়ম নিশ্চিত হয় না |
| Connection বাড়ানো/কমানোর সঠিক নিয়ম | আরও কয়েকটা ভিন্ন আকারের download লাগবে |
| Site অনুযায়ী video capture | এই log-এ browser process ছিল না |
