# ✅ JDM Clean-Room Study — Completeness Audit (Final Update)

> Deep audit: `clean-room-engine-spec.md`, `ghidra-study-findings.md`, study-01 থেকে study-41, `clean-room-study-plan.md` checkbox যাচাই করে। Clean-room: code copy নয়, logic/design শিক্ষা।
>
> **Final update (2026-12-29):** study-33–41 যোগ হয়েছে। User context — IDM default 8 connection, user সব download-এ 32 set করেছেন। **চূড়ান্ত সিদ্ধান্ত: split-এর মূল শর্ত file আকার নয়, server-এর Range/resume সমর্থন** — BDIX Range দেয় বলে split হয়; Range না থাকলে 200 MB-ও 1 connection।

## 📊 এক নজরে

| অংশ | অবস্থা | প্রমাণ |
|---|---|---|
| Static study | ✅ সম্পূর্ণ | study-01–04, Ghidra 7 binary |
| Tools coverage | ✅ সম্পূর্ণ | study-11–14, সব tool যাচাই |
| Network design | ✅ সম্পূর্ণ | study-05, 10 |
| State/data design | ✅ সম্পূর্ণ | study-06, SQLite schema |
| Browser capture design | ✅ সম্পূর্ণ | study-07, MV3 + native messaging |
| Driver/WinDivert design | ✅ সম্পূর্ণ | study-08 |
| UI flow spec | ✅ সম্পূর্ণ | study-09, 572 line |
| Engine logic spec | ✅ সম্পূর্ণ | study-10, spec §3 |
| Runtime observation | ✅ সম্পূর্ণ | study-15–41, 27টা ProcMon log |
| Video capture মুহূর্ত | ✅ ধরা পড়েছে | study-31 (browserসহ), study-32 (YouTube handoff) |

## 🎛️ User Context — Connection Setting (সব সংখ্যার চাবিকাঠি)

| তথ্য | কাজ |
|---|---|
| IDM default 8 connection | User নিজে জানিয়েছেন |
| User সব download-এ 32 connection set করেছেন | Study 15–41-এর সব connection সংখ্যা এই setting-এর ফল, IDM default নয় |
| Study-31-এ overlap সর্বোচ্চ ঠিক 32 | User-এর set করা cap-এর সরাসরি ছাপ ✅ |
| Study-30 HLS-এও overlap প্রায় 32 | 32-cap HLS-এও ধারাবাহিক 🔍 |
| JDM সিদ্ধান্ত | Default সংযত (8-এর মতো), user সর্বোচ্চ 32 পর্যন্ত বাড়াতে পারবে 🦀 |

## ✅ Fully Covered

| বিষয় | কাজ |
|---|---|
| Modular গঠন, 42 PE, hub design | Component map |
| Raw Winsock HTTP, timer-tick state machine | Engine ছন্দ |
| Extension capture, MsgHost পাতলা সেতু | MV3 design |
| SQLite + libxml2/MPD parser ভেতরে | SQLite + manifest parser |
| Range থাকলে split, না থাকলে 1 connection | Probe logic |
| 1 KB–4 MB single পর্যবেক্ষণ (study-22–25, 33–35) | ছোট file-এ সংযত single connection |
| একই 5 MB: BDIX/Range-এ 20 connection, Range ছাড়া 1 connection (study-19 বনাম 36/37) | **Range-ই মূল শর্ত, আকার নয়** ✅ |
| 50 MB: BDIX-এ 81 connection, Range ছাড়া 1 (study-21 বনাম 39); 100/200 MB Range ছাড়া 1 (study-40/41) | Probe-এ Range যাচাই segmentation-এর প্রধান শর্ত |
| BDIX server Range দেয় (user নিশ্চিত করেছেন) | BDIX split-এর কারণ ব্যাখ্যা হলো |
| Temp chunk + assembly, write 1.8–2.7 গুণ | Sparse file সিদ্ধান্ত |
| HLS segment download — Vimeoসহ, 222–1,236 segment, median 47.7 KiB–2.49 MiB | Segment queue, দুই প্রান্তে মানানো |
| HLS assembly `.tmp` বা সরাসরি final `.ts` append, write প্রায় 2.0 গুণ (study-29/30) | Ordered direct write সিদ্ধান্ত |
| এক file split বড় আকারে — 906 MB-তে 115 connect, 1,125 MiB-তে 83 connect/86 chunk (study-26/31) | Dynamic split শেষ মুহূর্ত পর্যন্ত |
| YouTube capture handoff — chrome সক্রিয়, IDMan প্রায় 3.5s পরে, প্রথম connection প্রায় 0.2s-এ (study-32) | Extension → app তাৎক্ষণিক probe/segment |
| Browserসহ filter-ছাড়া log — 41 process, chrome পুরো সময় (study-31) | Capture পরিবেশ প্রমাণিত |
| Registry settings, chunk log ছোট write | SQLite batch flush |
| UI toolbar/category/table/progress/scheduler/grabber/options | UI spec |

## ❓ Remaining Unknown (কোনোটাই build-এর বাধা নয়)

| বিষয় | কাজ |
|---|---|
| Connection বাড়ানোর সঠিক নিয়ম (32-cap-এর ভেতরে) | নিজের সংখ্যা test-এ টিউন |
| Native messaging host process কেন log-এ দেখা যায়নি (study-31/32) | আগে থেকে চলমান কিনা নিশ্চিত নয় — design বদলায় না, host পাতলা সেতুই থাকবে |
| Scheduler/queue edge case | বানানোর পর test |
| HLS audio/video আলাদা track কিনা | JDM manifest parser বানানোর সময় site test-এ যাচাই |
| WinDivert বাস্তব নির্ভরযোগ্যতা | JDM বানানোর পর user test |

## ⚪ Optional (না করলেও চলে)

| বিষয় | কাজ |
|---|---|
| আরও site-এর video log | Capture edge case |
| Paid tools IDA/Binary Ninja | Ghidra cover করেছে |
| Windows dynamic tools x64dbg/Frida | দরকার নেই |

## ⚠️ Note — এই update-এ যা ঠিক হলো

| বিষয় | কাজ |
|---|---|
| Study plan checkbox | Runtime/network/video তিনটাই এখন ✅, plan আপডেট হয়েছে |
| Spec-এর unknown তালিকা | Split/Range/video প্রশ্নের উত্তর study-15–41 থেকে বসানো হয়েছে; আকারভিত্তিক threshold ধারণা বাতিল, Range-ই মূল শর্ত |
| Connection সংখ্যার ব্যাখ্যা | Default 8, user-এর 32 setting — আগের "32-cap IDM-এর নিয়ম" ধারণা সংশোধিত |

## 📈 Reverse Engineering সম্পূর্ণতার শতাংশ (আনুমানিক, build-এর জন্য)

| অংশ | ওজন | পাওয়া | কারণ |
|---|---:|---:|---|
| Static PE/Ghidra/tools coverage | 20% | 20% | 42 PE, Ghidra 7 binary, সব tool যাচাই |
| Engine segmentation/Range/resume | 25% | 24% | Range মূল শর্ত চূড়ান্ত; connection বাড়ানোর exact ramp অজানা |
| Assembly/HLS runtime | 15% | 13.5% | Write খরচ ও segment queue প্রমাণিত; audio/video track অজানা |
| Browser capture/video | 15% | 13% | YouTube handoff ধরা; host process ও site variance অজানা |
| UI flow spec | 10% | 9.5% | Toolbar/category/table/progress/scheduler/grabber spec তৈরি |
| State/scheduler/queue | 10% | 7.5% | Registry/SQLite জানা; scheduler edge case বাকি |
| Driver/WinDivert বাইরের capture | 5% | 3% | Design তৈরি, বাস্তব নির্ভরযোগ্যতা build-এর পর test |
| **মোট** | **100%** | **প্রায় 91%** | বাকি 9% build-পরবর্তী test/tuning, build শুরুর বাধা নয় |

## 🚀 Verdict

| প্রশ্ন | উত্তর |
|---|---|
| JDM v0.1 বানানো শুরু করা যায়? | ✅ হ্যাঁ, যথেষ্ট তথ্য আছে |
| বাকি unknown বাধা? | ❌ না, test দিয়ে টিউন হবে |
| কিছু বাকি আছে? | শুধু ঐচ্ছিক নিখুঁতকরণ — আবশ্যিক কিছু বাকি নেই |
| পরের ধাপ | User go-ahead → build |

## 🔬 Deepest Audit Calculation (2026-12-29, study-01–41 cross-check)

> তিন slice-এ প্রতিটা study doc claim cross-check করা হয়েছে: A = study-01–14 + Ghidra + spec, B = study-15–32 runtime/HLS/video, C = study-33–41 threshold contrast. আগের "প্রায় 91%" ছিল design-spec-কে সম্পূর্ণ ধরে build-readiness হিসাব; নিচের হিসাব প্রমাণ-ভিত্তিক (observed > inference > design) — দুটোই সত্য, মাপকাঠি আলাদা।

### 📦 Evidence count

| প্রমাণ | সংখ্যা |
|---|---:|
| Study doc | 41টা (study-01–41) + spec + Ghidra findings + audit |
| ProcMon runtime log | 27টা (study-15–41) |
| Static PE | 42টা (27 x86 / 14 x64 / 1 ARM64), signed 40/42 |
| Ghidra binary | 7টা function/API পরিসংখ্যানসহ |
| Same-size contrast জোড়া | 5 MiB (20 বনাম 1 connection), ~50 MiB (81 বনাম 1) |
| Single-path সম্পূর্ণ download (study-33–41) | 22টা, সব 1 chunk, write 1.00002–1.003 গুণ |
| HLS capture | 3টা (222 / 831 / 1,236 segment) |
| Browserসহ capture log | 2টা (study-31/32, YouTube handoff) |

### ⚖️ Weighted calculation — প্রমাণ-ভিত্তিক

| অংশ | ওজন | পাওয়া | % | কারণ |
|---|---:|---:|---:|---|
| Static PE/Ghidra/tools | 20% | 17.5% | 88% | PE/module শক্তিশালী (90–92%); tool সংখ্যা বেশি কিন্তু গভীরতা সীমিত, Ghidra অর্থ inference |
| Engine segmentation/Range/resume | 25% | 21.5% | 86% | Range মূল শর্ত same-size contrast-এ প্রমাণিত; ramp/threshold/min-segment/probe অজানা |
| Assembly/HLS runtime | 15% | 11.5% | 77% | Assembly/write গুণক প্রমাণিত; HLS encryption/live/fMP4/audio-track অজানা, study-28 অমিল |
| Browser capture/video | 15% | 9% | 60% | Extension inventory শক্ত; capture mechanism/quality/track/site-matrix প্রায় অজানা |
| UI flow spec | 10% | 6.5% | 65% | Feature তালিকা শক্ত; exact layout/feel measured নয়, বেশিরভাগ নিজের design |
| State/scheduler/queue | 10% | 7% | 70% | Registry/SQLite ছবি জানা; scheduler edge/simultaneous cap অজানা |
| Driver/WinDivert | 5% | 3% | 60% | Driver অস্তিত্ব/ভূমিকা জানা; WinDivert বাস্তবতা untested |
| **মোট** | **100%** | **76%** | **76%** | প্রমাণ-ভিত্তিক RE জ্ঞান |

### 📈 Sensitivity range — মাপকাঠি বদলালে সংখ্যা বদলায়

| মাপকাঠি | % | অর্থ |
|---|---:|---|
| Build-readiness (design spec সম্পূর্ণ ধরে) | 88–91% | বানানো শুরু করা যায়, বাকি tuning |
| প্রমাণ-ভিত্তিক RE জ্ঞান (উপরের weighted) | 72–79%, কেন্দ্র 76% | Observed প্রমাণ কতটা |
| IDM exact আচরণ replicate | 50–60% | Split সূত্র/capture mechanism/site আচরণ অজানা |

### 🔀 Contradictions resolved

| আগের ধারণা | সংশোধন | প্রমাণ |
|---|---|---|
| 32 connection = IDM cap | User-এর setting, default 8 | User context + study-31 overlap ঠিক 32 |
| Split threshold আকারভিত্তিক 2–5 MiB | Range-ই মূল শর্ত, আকার নয় | একই 5/50 MiB contrast, study-36–41 |
| মূল exe-তে network DLL নেই | Delay-imported WS2_32/WININET আছে | study-02/04, Ghidra |
| Database নেই | idmindex.dll = SQLite embedded | 200 sqlite3 export |
| Ghidra available নয় (study-01) | পরে Ghidra 11.3.2 চলেছে, 7 binary | ghidra-study-findings |
| Video capture অজানা (study-15–30) | Filter-এর কারণে browser ছিল না; পরে handoff ধরা | study-31/32 |
| Assembly সবসময় পুরো পুনর্লিখন | Mode বদলায়: .cnv.tmp / rename+append / সরাসরি final append | study-15/19/29/30 |
| Cumulative connect = একসঙ্গে connection | Cumulative বনাম overlap আলাদা; cap প্রমাণ শুধু overlap | study-19–21 বনাম 31 |

### ❓ Unknowns ranked — weightসহ

| Rank | অজানা | ওজন-প্রভাব | কখন মিটবে |
|---:|---|---:|---|
| 1 | Video capture mechanism/quality/track mux/site matrix | প্রায় 6% | Build-পর site test |
| 2 | Split ramp/threshold/min-segment/probe নিয়ম | প্রায় 3.5% | BDIX ছোট-size সিরিজ log বা build-পর tune |
| 3 | HLS encryption/live/fMP4/audio-track | প্রায় 3.5% | Manifest parser + site test |
| 4 | UI exact feel/layout measurement | প্রায় 3.5% | Windows screenshot test |
| 5 | Scheduler/queue edge, simultaneous cap | প্রায় 3% | Build-পর functional test |
| 6 | WinDivert attribution/performance/AV | প্রায় 2% | User Windows test |
| 7 | Static/tool গভীরতা, signing/store | প্রায় 2.5% | Build/release পর্যায় |

### 🚀 Deepest verdict

| প্রশ্ন | উত্তর |
|---|---|
| সৎ একক সংখ্যা? | প্রমাণ-ভিত্তিক **প্রায় 76%** (range 72–79%) |
| 91% ভুল? | Build-readiness হিসেবে ঠিক, RE জ্ঞান হিসেবে বেশি |
| Build আটকে আছে? | ❌ না — বাকি সব tuning/test, architecture সিদ্ধান্ত যথেষ্ট |
| পরের ধাপ | User go-ahead → JDM v0.1 build, সংখ্যা test-এ tune |
