# ⚡ Study 10/10 — JDM Engine Logic Synthesis

> 🦀 Rust engine | 💾 Sparse-file direct write | 🗄️ SQLite resume state | ⚡ HTTP/3 → HTTP/2 → HTTP/1.1 | 📡 FTP/FTPS
>
> **Clean-room:** IDM-এর code/decompiled logic copy নয়। Existing docs-এর observed evidence + publicly জানা আচরণ থেকে শিক্ষা, বাকি সব সংখ্যা ও algorithm JDM-এর নিজের design।

## 🏷️ Legend

| Mark | অর্থ |
|---|---|
| ✅ **Observed** | Existing docs-এ file inventory / PE metadata / AppData নাম-আকার থেকে দেখা |
| 🔍 **Inference** | Observed গঠন ও publicly জানা download-manager আচরণ থেকে যুক্তিসংগত অনুমান |
| 🦀 **Our design** | JDM-এর নিজের সিদ্ধান্ত ও design number — IDM-এর ভেতরের সংখ্যা বলে দাবি নয় |

---

## 1️⃣ Evidence থেকে Engine-এর শিক্ষা

| শিক্ষা | ভিত্তি |
|---|---|
| মূল app UI-কেন্দ্রিক, network আলাদা module/runtime-loaded হতে পারে | ✅ মূল exe-তে USER32/GDI32/COMCTL32 import, সরাসরি network DLL নেই; 🔍 network আলাদা স্তর |
| Video parsing UI/network থেকে আলাদা খাঁটি logic | ✅ video parser/stream DLL-তে শুধু KERNEL32 + CRT |
| Browser handler browser-এর ভেতরে request ধরে | ✅ WININET + OLE/COM import; 🔍 capture browser context থেকে |
| State ছড়ানো binary file-এ থাকলে recovery/debug কঠিন | ✅ Scheduler `.dt`, category/exclusion `.dat`, `DwnlData` temp জায়গা; 🦀 JDM-এ SQLite |
| Temp chunk stitch-এর বদলে direct offset write ভালো | 🔍 `DwnlData` temp chunk-এর ইঙ্গিত; 🦀 sparse file, 99% freeze নেই |
| Dynamic segmentation + ধীর অংশ অন্য connection-এর নেওয়া মূল শক্তি | 🔍 publicly জানা IDM আচরণ; 🦀 নিচের threshold আমাদের |
| Connection reuse TLS handshake বাঁচায় | 🔍 পরিচিত আচরণ; 🦀 pool design আমাদের |

**সিদ্ধান্ত 🦀:** Engine UI থেকে সম্পূর্ণ আলাদা Rust module/crate হবে। UI শুধু command পাঠাবে (`Add`, `Pause`, `Resume`, `Stop`, `Delete`, `SetLimit`) আর event নেবে (`Progress`, `Speed`, `StateChanged`, `Error`)। Engine crash/error UI-কে আটকে রাখবে না; প্রতিটা download আলাদা task/state machine।

```text
🦀 JDM.exe UI
   │ command / event
   ▼
⚡ jdm-engine
   ├── 🔎 Probe
   ├── 🧩 Segment planner + splitter
   ├── 🌐 Connection pool (HTTP/3, HTTP/2, HTTP/1.1, FTP)
   ├── 🚦 Token-bucket limiter
   ├── 💾 Sparse-file writer
   ├── 🗄️ SQLite state store
   └── ⏰ Queue + scheduler
```

---

## 2️⃣ Design Numbers — এক নজরে 🦀

> সব সংখ্যা **Our design**। User setting দিয়ে বদলানো যাবে যেখানে ⭐ আছে।

| Constant | মান | কারণ |
|---|---:|---|
| `MAX_CONNECTIONS_PER_DOWNLOAD` ⭐ | **32** | IDM-feel সর্বোচ্চ সীমা; এর বেশি server-এর উপর চাপ |
| `DEFAULT_CONNECTIONS` ⭐ | **16** | বড় file-এ দ্রুত শুরু, server বান্ধব |
| `MIN_SEGMENT_BYTES` | **512 KiB** | এর ছোট split-এ overhead লাভের চেয়ে বেশি |
| `INITIAL_SEGMENT_TARGET` | **4 MiB** | শুরুর segment মোটামুটি এই আকারের কাছাকাছি |
| `SPLIT_MIN_REMAINING` | **1 MiB** | বাকি এর কম হলে split নয় |
| `SPLIT_FRACTION` | **50%** | চলমান segment-এর বাকির অর্ধেক নতুন connection নেয় |
| `SLOW_RATIO` | **25% of median** | Median-এর চেয়ে অনেক ধীর হলে সন্দেহ |
| `SLOW_WINDOW` | **10 s** | ক্ষণিকের dip-এ connection বদলি নয় |
| `STALL_TIMEOUT` | **30 s** | কোনো byte না এলে connection মৃত ধরা |
| `CONNECT_TIMEOUT` | **15 s** | DNS+TCP+TLS মিলিয়ে |
| `READ_BUFFER` | **256 KiB / connection** | Memory কম, write syscall কম |
| `WRITE_BATCH` | **1 MiB বা 250 ms** | Disk write জমিয়ে করা |
| `STATE_FLUSH_BYTES` | **1 MiB** | Crash-এ সর্বোচ্চ ~1 MiB/segment পুনরায় নামতে পারে |
| `STATE_FLUSH_INTERVAL` | **1 s** | ধীর download-এও state তাজা |
| `SPEED_EMA_ALPHA` | **0.2** | Speed/ETA মসৃণ, কিন্তু প্রতিক্রিয়া ধীর নয় |
| `SPEED_SAMPLE_INTERVAL` | **500 ms** | UI graph ও limiter হিসাব |
| `LIMITER_BURST` | **1 s worth** | Token bucket burst = limit × 1 s, সর্বোচ্চ 4 MiB |
| `RETRY_BACKOFF` | **5 s → 15 s → 60 s → 300 s** | Network/server সাময়িক সমস্যায় |
| `MAX_AUTO_RETRIES` ⭐ | **10** | তারপর user সিদ্ধান্ত চাওয়া |
| `HOST_LIMIT_MEMORY` | **7 days** | Host connection সীমা শেখা মনে রাখা |
| `REDIRECT_MAX` | **10** | Redirect loop আটকানো |
| `QUEUE_DEFAULT_PARALLEL` ⭐ | **3 downloads** | একসঙ্গে অনেক download-এ disk/network চাপ কম |
| `GLOBAL_CONNECTION_CAP` ⭐ | **64** | সব download মিলিয়ে সর্বোচ্চ connection |

---

## 3️⃣ Probe Logic 🦀

Download শুরুর আগে একবার probe; ফল SQLite-তে cache।

1. Extension/manual URL থেকে cookie, referer, user-agent প্রসঙ্গ থাকলে সঙ্গে রাখা। 🔍 Browser capture-এর মূল সুবিধা এটাই।
2. প্রথমে ছোট `Range: bytes=0-0` GET (HEAD অনেক server-এ ভুল size দেয়)।
3. সংগ্রহ: status, final URL (redirect ≤10), `Content-Range` থেকে মোট size, `Accept-Ranges`, ETag, Last-Modified, `Content-Disposition` filename, MIME।
4. সিদ্ধান্ত:
   - Range + size জানা → segmented + resumable।
   - Range নেই → **1 connection**, resume বন্ধ, UI-তে স্পষ্ট badge: `Resume not supported`।
   - Size অজানা (chunked/stream) → 1 connection, progress শতাংশের বদলে downloaded bytes + speed।
   - 401/403 → auth/refresh-link পথ, অন্ধ retry নয়।
5. Filename নিরাপদ করা: path separator, reserved Windows নাম (`CON`, `PRN`…), trailing dot/space বাদ; একই নাম থাকলে `name (1).ext`।

---

## 4️⃣ Dynamic Segmentation 🦀

### 4.1 শুরুর connection সংখ্যা

| File size | Connection |
|---|---:|
| < 1 MiB | 1 |
| 1–10 MiB | 4 |
| 10–100 MiB | 8 |
| 100 MiB–1 GiB | 16 |
| > 1 GiB | 16, split দিয়ে সর্বোচ্চ 32 পর্যন্ত বাড়তে পারে |

আসল সংখ্যা = `min(size-based, user max, host limit, global cap-এর বাকি)`।

শুরুর segment: file-কে connection সংখ্যায় মোটামুটি সমান ভাগ, কিন্তু কোনো segment `MIN_SEGMENT_BYTES`-এর ছোট নয়; ছোট হলে connection কমানো।

### 4.2 Split নিয়ম (মূল logic)

```text
যখন একটা connection তার segment শেষ করে:
  চলমান segment-গুলোর মধ্যে সবচেয়ে বেশি বাকি (remaining) যেটার, সেটা বাছো
  যদি remaining >= SPLIT_MIN_REMAINING (1 MiB)
     এবং মোট connection < max:
       বাকি অংশের শেষ অর্ধেক নতুন segment হিসেবে কেটে নাও
       পুরনো connection তার নতুন (ছোট) end পর্যন্তই নামাবে
       নতুন connection কাটা অংশ থেকে শুরু করবে
  নাহলে connection pool-এ ফেরত যাবে / download শেষের অপেক্ষা
```

- Split সবসময় **বাকি অংশের মাঝখান** থেকে; ইতিমধ্যে নামা byte কখনো আবার নামানো নয়।
- Segment state বদল SQLite transaction-এ, যাতে split-এর মাঝখানে crash হলেও দুই connection একই byte না লেখে।
- শেষ দিকে এতে একটা ধীর connection পুরো download আটকে রাখে না — 🔍 IDM-feel-এর প্রাণ এটাই, সংখ্যা আমাদের।

### 4.3 ধীর / আটকে যাওয়া connection

| অবস্থা | সিদ্ধান্ত 🦀 |
|---|---|
| Speed < median-এর 25%, টানা 10 s | Segment ছেড়ে নতুন connection-এ দেওয়া; পুরনো connection বন্ধ |
| 30 s কোনো byte নেই | Stall — connection বন্ধ, segment-এর বাকি অংশ requeue |
| Connection reset / TLS error | Backoff দিয়ে retry; একই segment, নামা অংশ থেকে resume |
| 429 / 503 + `Retry-After` | Header মানা; host limit কমানো |
| 403 segment request-এ | Connection কমিয়ে 1 বার চেষ্টা; আবার হলে refresh-link চাওয়া |
| Server Range উপেক্ষা করে 200 + পুরো file পাঠায় | Segmented বন্ধ, single-connection মোডে নামা, user-কে জানানো |

### 4.4 Host limit শেখা

- Host 403/429/reset দিয়ে connection প্রত্যাখ্যান করলে সেই host-এর কার্যকর সীমা অর্ধেক করে SQLite `host_limits`-এ 7 দিন মনে রাখা।
- সফল download শেষ হলে সীমা ধীরে বাড়ানো (+2, সর্বোচ্চ user max)।
- একই host-এ একাধিক download চললে global cap ভাগ করে দেওয়া; নতুন download পুরনোর connection কেড়ে নেবে না, queue-তে অপেক্ষা করবে।

### 4.5 Connection reuse ও protocol

- একই host-এর keep-alive pool; segment শেষে connection reuse — TLS handshake বাঁচে। 🔍
- Protocol ক্রম: **HTTP/3 QUIC → HTTP/2 → HTTP/1.1** fallback; কোনটা কাজ করল host অনুযায়ী মনে রাখা। 🦀
- HTTP/2/3-তে এক connection-এ একাধিক stream হলেও segment হিসাব একই; stream সংখ্যা connection cap-এর মধ্যে গোনা।
- DNS cache (TTL মানা), Happy Eyeballs IPv6/IPv4 race, connect timeout 15 s। 🦀
- FTP: `SIZE` + `REST` দিয়ে resume/segment; REST না থাকলে single connection। 📡🦀

---

## 5️⃣ File Writing — Sparse Direct 🦀

- Download শুরুতেই final file তৈরি, size জানা থাকলে sparse preallocation (Windows `FSCTL_SET_SPARSE` + set length)।
- প্রতিটা segment নিজের offset-এ `write_at`; temp chunk নেই, শেষে stitch নেই, **99% freeze নেই**।
- Write batch: 1 MiB জমলে বা 250 ms গেলে flush; `fsync` প্রতি batch-এ নয় (ধীর), state flush-এর সঙ্গে মিলিয়ে।
- শেষে যাচাই: মোট byte = প্রত্যাশিত size; checksum user দিলে SHA-256 মিলিয়ে দেখা; মিললে `.part` ধাঁচের অস্থায়ী নাম থেকে final নামে rename। 🦀
- Disk full: সঙ্গে সঙ্গে সব connection pause, state অক্ষত, user জায়গা খালি করে Resume চাপলেই চলবে।

> File নাম: চলমান অবস্থায় `filename.jdm-part` — Explorer-এ অসম্পূর্ণ file ভুল করে খোলা আটকায়; শেষে rename। 🦀

---

## 6️⃣ Resume State 🦀

### SQLite schema (engine অংশ)

```sql
downloads(id, url, final_url, filename, save_dir, category_id,
          total_bytes, etag, last_modified, status, queue_id,
          speed_limit, created_at, finished_at, error)
segments(id, download_id, start_byte, end_byte, downloaded_bytes, state)
host_limits(host, max_connections, protocol, updated_at)
queues(id, name, parallel_limit, schedule)
```

### নিয়ম

- State flush: প্রতি **1 MiB** বা **1 s**, যেটা আগে; SQLite transaction (WAL mode)।
- Pause: connection বন্ধ, state থাকে, file থাকে।
- Stop: queue থেকে সরে, state থাকে — পরে Resume সম্ভব।
- Delete: জিজ্ঞেস করে state + partial file মোছা।
- App crash/power cut: restart-এ `downloading` অবস্থার download `paused (interrupted)` হয়ে ফিরবে; auto-resume setting থাকলে নিজে চলবে।
- Resume-এর আগে যাচাই: size + ETag/Last-Modified মিললে নামা অংশ থেকে; বদলে গেলে **নিজে সিদ্ধান্ত নয়** — user-কে জিজ্ঞেস: নতুন করে শুরু / বাতিল।
- Segment-এর `downloaded_bytes` কখনো পেছনে যাবে না; split-এ শুধু `end_byte` ছোট হয়, নতুন segment তৈরি হয়।

---

## 7️⃣ Queue ও Scheduler 🦀

| বিষয় | Design |
|---|---|
| Default queue | `Main`, একসঙ্গে **3** download |
| User queue | যত খুশি; প্রতি queue-তে parallel limit ⭐, speed limit ⭐ |
| অগ্রাধিকার | Queue-র ভেতরে drag করে সাজানো; উপরেরটা আগে |
| Scheduler | নির্দিষ্ট সময়ে queue শুরু/বন্ধ; দিন অনুযায়ী পুনরাবৃত্তি |
| শেষ হলে | কিছু নয় / app বন্ধ / sleep / shutdown — shutdown-এ 60 s countdown + বাতিল বোতাম |
| ব্যর্থ download | Queue আটকে রাখে না; পরেরটা শুরু, ব্যর্থটা retry তালিকায় |
| Global cap | সব queue মিলিয়ে 64 connection; cap পূর্ণ হলে নতুন download অপেক্ষা |

✅ Observed: IDM-এর Scheduler state আলাদা binary file-এ ছিল। 🦀 JDM-এ queue/schedule SQLite-তেই, যাতে এক transaction-এ download state-এর সঙ্গে মেলে।

---

## 8️⃣ Speed Limiter ও Speed হিসাব 🦀

- **Token bucket:** global limit + প্রতি-queue limit + প্রতি-download limit; সবচেয়ে কড়াটা কার্যকর।
- Bucket ভরে প্রতি 100 ms-এ; burst সর্বোচ্চ 1 সেকেন্ডের limit (cap 4 MiB) — শুরুতে হঠাৎ ঝাঁপ নয়।
- Limiter read পাশে বসে: token না থাকলে connection থেকে পড়া থামিয়ে রাখা (TCP window নিজে গতি কমায়), byte ফেলে দেওয়া নয়।
- Speed দেখানো: 500 ms sample, EMA `alpha=0.2`; graph-এ শেষ 60 সেকেন্ড।
- ETA = বাকি byte ÷ EMA speed; speed শূন্যের কাছে হলে ETA-র বদলে `—`।
- Segment grid: প্রতিটা segment-এর অগ্রগতি রঙে; split হলে grid নিজে ভাগ হয়ে যায়। 🎨

---

## 9️⃣ Error Handling — পূর্ণ তালিকা 🦀

| অবস্থা | Engine আচরণ | User দেখবে |
|---|---|---|
| DNS ব্যর্থ / network নেই | Backoff retry 5→15→60→300 s, সর্বোচ্চ 10 বার | `Waiting for network…` + retry countdown |
| Connect timeout 15 s | অন্য IP/protocol fallback, তারপর backoff | কারণসহ status |
| 401 Unauthorized | থামা, credential চাওয়া | Login dialog |
| 403 / 410 link মেয়াদ শেষ | State রেখে থামা | `Refresh link` বোতাম |
| 404 | থামা, auto-retry নয় | `File not found` |
| 416 Range Not Satisfiable | Size আবার probe; মিললে শেষ ধরা, না মিললে user সিদ্ধান্ত | ব্যাখ্যাসহ dialog |
| 429 / 503 | `Retry-After` মানা, host limit কমানো | অপেক্ষার সময় |
| Range উপেক্ষা (200 পুরো file) | Single-connection মোডে নামা | Badge: `Single connection` |
| ETag/size বদলেছে | Resume বন্ধ | নতুন করে শুরুর প্রশ্ন |
| Disk full | সব pause, state অক্ষত | জায়গা খালি করার বার্তা |
| File locked (antivirus/অন্য app) | 2 s পরপর 5 বার retry | কোন file আটকে আছে |
| TLS certificate error | থামা, নিজে এগোনো নয় | সতর্কবার্তা, user সিদ্ধান্ত |
| Redirect loop (>10) | থামা | `Too many redirects` |
| Checksum mismatch | File রেখে সতর্ক করা, নিজে মোছা নয় | আবার নামানোর বিকল্প |
| FTP REST নেই | Single connection | Badge: `Resume not supported` |

**নীতি 🦀:** সাময়িক সমস্যায় নিজে retry; স্থায়ী/নিরাপত্তা সমস্যায় থেমে user-কে স্পষ্ট কারণ + পরের পদক্ষেপ। কোনো অবস্থাতেই নামা byte চুপচাপ ফেলে দেওয়া নয়।

---

## 🔟 State Machine 🦀

```text
Queued ──► Probing ──► Downloading ──► Verifying ──► Completed
  ▲            │             │  ▲
  │            ▼             ▼  │
  └──────── Paused ◄─── (pause/stall/disk full)
               │
               ▼
            Stopped ──► Queued (resume)
  যেকোনো অবস্থা ──► Failed (কারণসহ) ──► Queued (retry)
```

- প্রতিটা বদল SQLite-তে লেখা; UI event পেয়ে list/dialog হালনাগাদ করে।
- `Completed` শুধু size (+checksum থাকলে তা) মিললেই।

---

## 1️⃣1️⃣ Test Plan — সংখ্যাগুলো প্রমাণ করা 🦀

| Test | প্রমাণ |
|---|---|
| Local test server, Rangeসহ 100 MiB | 8–16 connection, split ঘটে, file byte-identical |
| এক connection ইচ্ছে করে ধীর করা | 10 s পর segment বদলি, মোট সময় আটকে থাকে না |
| মাঝপথে process kill | Restart-এ resume, নামা অংশ আবার নামে না |
| Range-বিহীন server | Single connection + badge |
| ETag বদলে দেওয়া | Resume বন্ধ, user প্রশ্ন |
| Disk full অনুকরণ | Pause, state অক্ষত, জায়গা দিলে resume |
| Speed limit 1 MiB/s | মাপা গতি ±10%-এর মধ্যে |
| 429 + Retry-After | অপেক্ষা মানে, host limit কমে |
| Queue parallel=2, 5 download | একসঙ্গে ঠিক 2টা চলে |

---

## ❓ অজানা / যাচাই বাকি

- IDM-এর আসল split threshold ও connection বাড়ানো-কমানোর নিয়ম — 🔍 runtime observation ছাড়া জানা যাবে না; আমাদের সংখ্যা নিজের design, test দিয়ে টিউন হবে।
- কোন host কত connection সহ্য করে — host-limit শেখা দিয়ে বাস্তবে মিলবে।
- HTTP/3 QUIC-এ segmented download-এর লাভ server ভেদে আলাদা — fallback সবসময় তৈরি।
- WinDivert capture থেকে পাওয়া download engine-এ ঢোকার পথ — capture slice-এর spec-এর সঙ্গে মেলাতে হবে।

> সারকথা: probe → segment → split → sparse write → SQLite resume — এই পাঁচ ধাপেই JDM engine-এর প্রাণ। সংখ্যাগুলো আমাদের, test দিয়ে প্রমাণ হবে। 🦀⚡
