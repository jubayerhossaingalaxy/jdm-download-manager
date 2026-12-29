# 🌐 JDM Clean-Room Study 05 — Network Behavior Design

> Slice 5/10 · Wireshark/Fiddler দৃষ্টিভঙ্গি · Range request, connection reuse, segmentation traffic, video capture
>
> **সৎ সীমা:** এই slice-এ **কোনো live IDM traffic ধরা হয়নি**। IDM চালানো হয়নি, packet capture নেই, Fiddler session নেই। নিচের IDM-সম্পর্কিত আচরণ **publicly জানা download-manager আচরণ + আগের clean-room spec** থেকে inference। JDM-এর সংখ্যা/নিয়ম আমাদের নিজের design।

## 🏷️ Legend

| Mark | অর্থ |
|---|---|
| ✅ **Observed** | আগের inventory/spec-এ সরাসরি দেখা তথ্য |
| 🔍 **Inference** | Public আচরণ/HTTP নিয়ম থেকে অনুমান — live traffic দিয়ে যাচাই বাকি |
| 🦀 **Our design** | JDM-এর নিজের সিদ্ধান্ত |
| ❓ **Unknown** | User-এর Windows runtime observation ছাড়া জানা যাবে না |

---

## 1️⃣ Wireshark/Fiddler-এ যা দেখা যেত — প্রত্যাশিত ছবি 🔍

Live capture থাকলে দুই স্তরে দেখা যেত:

| Tool | যা দেখায় | যা দেখায় না |
|---|---|---|
| 🦈 **Wireshark** | TCP/UDP flow, TLS ClientHello/SNI, packet size/timing, retransmission, QUIC হলে UDP flow | HTTPS-এর ভেতরের URL, header, Range মান (encrypted) |
| 🎻 **Fiddler / local proxy** | HTTP method, URL, header, Range, status, redirect — শুধু proxy দিয়ে যাওয়া traffic-এ | Proxy এড়ানো app, certificate pinning করা traffic, QUIC/UDP সাধারণত |

**শিক্ষা 🦀:** JDM যাচাইয়ের সেরা পথ নিজের engine-এর log + local test server। অন্য app-এর HTTPS ভেতর দেখার উপর design নির্ভর করবে না।

---

## 2️⃣ Probe Traffic — download শুরুর আগে

### 🔍 Inference — IDM-ধাঁচের আচরণ
- প্রথমে ছোট request দিয়ে size, resume support, filename, redirect-এর শেষ ঠিকানা জানা।
- Browser থেকে ধরা download-এ cookie/referer/user-agent সঙ্গে আসতে পারে, নইলে অনেক server 403 দেয়।

### 🦀 Our design — JDM probe
1. Extension/manual URL থেকে পাওয়া header (cookie, referer, user-agent) সংরক্ষণ, শুধু ওই download-এর জন্য।
2. `HEAD` চেষ্টা; server ভুল/অসম্পূর্ণ উত্তর দিলে `GET` + `Range: bytes=0-0` fallback।
3. সংগ্রহ: final URL (redirect-এর পর), `Content-Length`, `Accept-Ranges`, `ETag`, `Last-Modified`, `Content-Disposition` filename, `Content-Type`।
4. Redirect সর্বোচ্চ 10; প্রতিটা hop-এ cookie update, cross-host redirect-এ সংবেদনশীল header ফেলে দেওয়া।
5. Probe ফল SQLite-তে cache — restart/resume-এ অকারণে আবার probe নয়, তবে resume-এর আগে validator যাচাই।

| Server উত্তর | অর্থ | JDM আচরণ 🦀 |
|---|---|---|
| `206 Partial Content` + `Content-Range` | Range চলে | Segmented download |
| `200 OK` (Range উপেক্ষা) | Range চলে না | Single connection, resume বন্ধ বলে জানানো |
| `416 Range Not Satisfiable` | চাওয়া অংশ file-এর বাইরে | Size আবার যাচাই, state মেরামত/নতুন শুরু |
| `403/410` | Link মেয়াদ শেষ/নিষেধ | State রেখে refresh link চাওয়া |
| `429` + `Retry-After` | Rate limit | Backoff, host connection কমানো |

---

## 3️⃣ Range Request Pattern

### 🔍 Inference
- Segmented download মানেই সমান্তরাল `Range: bytes=start-end` request, প্রতিটার উত্তর `206`।
- শেষের দিকে ধীর segment-এর বাকি অংশ নতুন connection নিলে, নতুন Range আগের segment-এর মাঝখান থেকে শুরু হয় — traffic-এ overlapping নয়, **ভাগ করা** range দেখা যেত।
- Resume-এ আগের downloaded অংশ বাদ দিয়ে বাকি range-গুলো আবার চাওয়া হয়।

### 🦀 Our design — JDM range নিয়ম
- প্রতিটা segment: `start`, `end`, `downloaded` — request হবে `bytes=(start+downloaded)-end`।
- Resume/probe-এ `If-Range: <ETag বা Last-Modified>` — file বদলে গেলে server `200` পুরো file পাঠাবে, তখন পুরনো partial-এর সঙ্গে মেশানো **নিষেধ**; user সিদ্ধান্ত নেবে।
- Server `Content-Range` মিলিয়ে না দিলে সেই connection বাতিল, segment অন্য connection-এ।
- ছোট বাকি অংশ (<512 KB) আর split নয় — overhead লাভের চেয়ে বেশি।
- Sparse file-এ সরাসরি offset write; range শেষ মানেই ওই অংশ সম্পূর্ণ, stitch ধাপ নেই। 💾

```text
সময় →
Conn A  [0 ──────────────── 40MB]
Conn B  [40MB ─────── 70MB][85MB ── 100MB]   <- শেষে ধীর D-এর বাকি অর্ধেক নিল
Conn C  [70MB ─────────────── 85MB]
Conn D  [85MB ─── ধীর ───✂]                  <- বাকি ছেড়ে দিল
```

> উপরের ছবি JDM design-এর উদাহরণ 🦀, IDM traffic-এর screenshot নয়।

---

## 4️⃣ Connection Reuse ও Protocol স্তর

### 🔍 Inference
- IDM-এর পরিচিত শক্তি connection reuse: segment শেষে একই host-এ connection রেখে পরের segment — TLS handshake ও slow-start আবার নয়।
- HTTP/1.1-এ প্রতি connection-এ একসঙ্গে একটাই request, তাই segmentation মানেই অনেক TCP connection।
- HTTP/2-তে এক connection-এ অনেক stream সম্ভব, তবে অনেক server প্রতি-stream/connection গতি সীমা দেয় বলে download manager-রা একাধিক connection-ই পছন্দ করে।

### 🦀 Our design
| স্তর | JDM আচরণ |
|---|---|
| ⚡ HTTP/3 QUIC | চেষ্টা প্রথমে; stream দিয়ে segment, ব্যর্থ হলে নিচে নামা |
| HTTP/2 | একাধিক connection, প্রতি connection-এ সীমিত stream |
| HTTP/1.1 | Keep-alive pool, segment শেষে connection reuse |
| 🔒 TLS | rustls TLS 1.3, session resumption, ALPN দিয়ে protocol বাছাই |
| DNS | Cache + Happy Eyeballs (IPv6/IPv4 race), ব্যর্থ IP মনে রাখা |
| Pool সীমা | Host অনুযায়ী; 403/429/reset পেলে কমিয়ে SQLite `host_limits`-এ শেখা |

- Idle connection বেশিক্ষণ ধরে রাখা নয়; server বন্ধ করলে নীরবে নতুন connection, segment state অক্ষত।
- Proxy (HTTP/SOCKS5/PAC) থাকলে pool proxy অনুযায়ী আলাদা; proxy বদলালে পুরনো pool ফেলে দেওয়া। 🌐

---

## 5️⃣ Segmentation Traffic Pattern

### 🔍 Inference — বাইরে থেকে যেমন দেখাত
- শুরুতে connection সংখ্যা ধাপে ধাপে বাড়ে (সব একসঙ্গে নয়), প্রতিটা আলাদা Range নিয়ে।
- মাঝখানে মোট গতি স্থির; একটা connection ধীর হলে তার বাকি অংশ ভাগ হয়ে নতুন flow জন্ম নেয়।
- শেষে flow একে একে বন্ধ হয়; সবশেষে একটা ছোট tail থাকলে সেটাই মোট সময় ঠিক করে — dynamic split এই tail-ই ছোট করে।

### 🦀 Our design — সংখ্যা (আগের spec-এর সঙ্গে মিলিয়ে)
- Size অনুযায়ী শুরু: <1 MB: 1, <10 MB: 4, <100 MB: 8, বড়: 16, সর্বোচ্চ 32 (user setting)।
- Connection শেষ হলে সবচেয়ে বেশি বাকি segment-এর বাকি অর্ধেক split, বাকি >512 KB হলে।
- Median গতির 25%-এর নিচে 10 সেকেন্ড থাকলে ধীর segment বদলি।
- নতুন connection খোলার হার সীমিত (ঝাঁকে ঝাঁকে নয়) — server-কে flood না করা, antivirus/firewall-এর সন্দেহ কমানো।
- Speed limiter token-bucket; limit থাকলে connection বাড়িয়ে লাভ নেই বলে split সংযত।

### ❓ Unknown
- IDM ঠিক কোন threshold-এ connection বাড়ায়/কমায়, split-এর আসল আকার — live observation ছাড়া জানা নেই, আর আমাদের সংখ্যা নিজের design বলেই যথেষ্ট।

---

## 6️⃣ Video Capture Requests

### 🔍 Inference — মূল কৌশল
- Video download বোতাম paste-link থেকে site বিশ্লেষণ করে না; **browser ইতিমধ্যে যে media request করেছে**, extension সেটাই ধরে app-কে দেয়। তাই yt-dlp/ffmpeg লাগে না।
- ধরা request সাধারণত: সরাসরি media file (`.mp4/.webm`), অথবা streaming manifest (`.m3u8` HLS / `.mpd` DASH) + তার segment file-গুলো।
- অনেক media URL স্বাক্ষরিত ও মেয়াদি (signed URL); cookie/referer ছাড়া app থেকে আবার চাইলে 403 আসতে পারে — তাই capture-এর সময় header সঙ্গে পাঠানো জরুরি।

### 🦀 Our design
| ধরা জিনিস | JDM আচরণ |
|---|---|
| 🎬 সরাসরি media file | সাধারণ segmented download, category Video |
| 📺 HLS `.m3u8` | Manifest পড়ে segment তালিকা, ক্রমানুসারে নামিয়ে এক file-এ জোড়া (নিজের muxing সীমা সৎভাবে জানানো) |
| 📺 DASH `.mpd` | Audio/video আলাদা track হলে user-কে বাছাই, জোড়া দেওয়ার সীমা জানানো |
| 🔐 Signed/মেয়াদি URL | দ্রুত শুরু, 403 হলে page আবার খুলে refresh চাওয়া |
| 🚫 DRM-protected stream | Download চেষ্টা নয়, স্পষ্ট message |

- Extension শুধু media-ধাঁচের request দেখবে (content-type/extension/manifest), সব page traffic নয় — privacy ও performance দুটোই।
- একই video-র অনেক quality/track এলে তালিকা দেখিয়ে user বাছবে; নিজে থেকে সব নামানো নয়।
- WinDivert দিয়ে HTTPS-এর ভেতরের media URL দেখা যায় না ✅ (আগের spec) — video capture-এর মূল পথ extension-ই, WinDivert browser-বাইরের flow-এর সংকেত মাত্র। 🟦

### ❓ Unknown
- কোন site-এ IDM কোন request-কে video বলে ধরে, quality বাছাইয়ের নিয়ম — site অনুযায়ী runtime observation বাকি।

---

## 7️⃣ Error ও Retry Traffic 🦀

| অবস্থা | Network আচরণ |
|---|---|
| Connection reset/timeout | Segment state রেখে backoff retry (5s→15s→60s), অন্য segment চলতে থাকে |
| `429`/`503` + `Retry-After` | ওই host-এ অপেক্ষা, connection কমানো |
| Redirect loop | 10 hop-এ থামা, স্পষ্ট error |
| TLS ব্যর্থ | Protocol নিচে নামিয়ে চেষ্টা (H3→H2→H1.1), certificate error কখনো চুপচাপ উপেক্ষা নয় 🔒 |
| মাঝপথে size বদল | Download pause, validator যাচাই, user সিদ্ধান্ত |
| Disk full | Network বন্ধ, state অক্ষত, জায়গা হলে resume |

---

## 8️⃣ যাচাই পরিকল্পনা — user-এর Windows-এ পরে 🦀

Live IDM traffic আমাদের কাছে নেই বলে JDM বানানোর পর এভাবে যাচাই হবে:

1. **Local test server** — Range/206/416/redirect/ETag বদল নিজেরা সাজিয়ে engine test, বাইরের site নির্ভরতা ছাড়া।
2. **JDM নিজের log** — প্রতি segment-এর Range, status, reuse, split সিদ্ধান্ত; Wireshark-এ flow সংখ্যা মিলিয়ে দেখা।
3. **আসল download test (user)** — বড় file, pause/resume, video page-এ বোতাম, browser-বাইরের app-এ WinDivert সংকেত।
4. তুলনা হবে **আচরণের**: গতি, resume নির্ভরযোগ্যতা, tail সময় — code বা packet হুবহু মেলানো লক্ষ্য নয়।

---

## 📌 সারকথা

- ✅ নিশ্চিত: HTTPS ভেতর WinDivert/Wireshark দেখে না; extension-ই video capture-এর মূল পথ; আগের spec-এর component গঠন।
- 🔍 Inference: IDM-ধাঁচের probe, Range segmentation, connection reuse, browser-ধরা media request — সবই public আচরণ থেকে, live capture নয়।
- 🦀 আমাদের design: `If-Range` validator, sparse direct write, host-limit শেখা, H3→H2→H1.1 fallback, signed URL-এ header সঙ্গে রাখা, DRM-এ সৎ message।
- ❓ বাকি: IDM-এর আসল threshold ও site অনুযায়ী video আচরণ — user-এর Windows observation ছাড়া নয়, আর JDM-এর জন্য তা জরুরিও নয়।
