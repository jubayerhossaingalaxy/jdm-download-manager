# 🟩 Study 07 — Browser Integration Design

> 🦀 Jubayer Download Manager | MV3 Chrome/Edge + Firefox | 🟪 Native Messaging | 🎬 Video Capture
>
> **Clean-room নিয়ম:** কোনো IDM exe/dll চালানো হয়নি, extension-এর JS code পড়ে copy করা হয়নি। শুধু package inventory (file নাম/আকার/ধরন), manifest-এর key/type/count, native-messaging JSON-এর key/type, আর PE import metadata দেখা হয়েছে। বাকিটা JDM-এর নিজের design।

## 🏷️ Legend

| Mark | অর্থ |
|---|---|
| ✅ **Observed** | Package/manifest/PE metadata থেকে সরাসরি দেখা |
| 🔍 **Inference** | File নাম, আকার, গঠন দেখে অনুমান — runtime যাচাই বাকি |
| 🦀 **Our design** | JDM-এর নিজের সিদ্ধান্ত |

---

## 1️⃣ Observed Package Inventory ✅

### Chromium — দুটো আলাদা CRX, প্রায় একই গঠন

| Package | আকার | Format | Entries | Manifest |
|---|---:|---|---:|---|
| Chrome CRX | 108,148 B | CRX3 | 56 (20টি directory entryসহ) | **MV3** |
| Edge CRX | 103,918 B | CRX3 | 36 | **MV3** |

দুটোতেই একই ধরনের অংশ ✅:

```text
Extension/
|-- 🟩 background script        <- MV3 service worker, ~52-57 KB, সবচেয়ে বড় অংশ
|-- 🟩 content script           <- ~29 KB, ১টি script
|-- 🟩 document script          <- ~5 KB
|-- 📄 welcome page + script    <- প্রথমবারের নির্দেশনা 🔍
|-- 📄 captured page + script   <- ধরা পড়া download-এর পৃষ্ঠা 🔍
|-- 🐛 debug script             <- ছোট, <1 KB
|-- 🎨 icons                    <- 16 / 48 / 128 + অতিরিক্ত variant
|-- 🌍 _locales/                <- ১৭টি ভাষার message file
|-- 📦 _metadata/               <- verified-contents metadata
```

Manifest গঠন (key/type/count মাত্র) ✅:

- `manifest_version: 3`, background = **service worker** (persistent page নয়)
- ১টি content script: `document_start`-এ, **সব frame-এ** (`all_frames`), ১টি match pattern
- `permissions` ১৪টি, `host_permissions` ১টি, `optional_permissions` ২টি
- `action` (শুধু icon), `externally_connectable`, `web_accessible_resources`, `update_url`, `default_locale`
- Chrome package-এ অতিরিক্ত `minimum_chrome_version`

**শিক্ষা 🦀:** আধুনিক Chromium integration = MV3 service worker + আগেভাগে (`document_start`) সব frame-এ বসা content script + native messaging। বড় background script (~55 KB) বোঝায় মূল সিদ্ধান্তের logic extension-এর ভেতরেই থাকে 🔍 — JDM-এ আমরা উল্টোটা করব: extension পাতলা, সিদ্ধান্ত Rust app-এ (নিচে §4)।

### Firefox — তিন প্রজন্মের package পাশাপাশি

| Package | আকার | ধরন | Entries |
|---|---:|---|---:|
| পুরনো XPI #1 | 430,046 B | ❌ Legacy XPCOM: JAR + XPT + ভেতরে ৭টি DLL | 21 |
| পুরনো XPI #2 | 30,386 B | ❌ Legacy XPCOM: JAR + XPT, DLL ছাড়া | 20 |
| নতুন XPI | 110,094 B | 🦊 WebExtension, **MV2** | 39 |

নতুন Firefox package-এর গঠন Chromium-এর মতোই (background/content/document/welcome/captured/icons/১৭ locale) ✅, পার্থক্য:

- `manifest_version: 2`, background = scripts (service worker নয়), `browser_action`
- `permissions` ১২টি, host permission আলাদা key-তে নয় (MV2 ধরন)
- content script: `document_start`, সব frame, **৪টি match pattern** (Chromium-এর ১টির বদলে)
- `applications.gecko` — Firefox extension ID-এর জায়গা
- `content_security_policy` key আছে
- AMO signing metadata (`META-INF/` COSE signature) ✅

**শিক্ষা 🦀:** Legacy XPCOM/JAR যুগ শেষ — JDM শুধু **একটাই** আধুনিক Firefox WebExtension রাখবে। তিন প্রজন্ম বয়ে বেড়ানো IDM-এর বোঝা, আমাদের নয়।

### Native অংশ ✅

| Component | আকার | Import metadata | ভূমিকা 🔍 |
|---|---:|---|---|
| Native messaging host exe | 39,168 B | KERNEL32, ADVAPI32, OLE32, OLEAUT32, CRT | Extension ↔ app সেতু; ছোট, network/UI নেই |
| Integrator exe (64-bit) | 27,864 B | KERNEL32, USER32, ADVAPI32, SHELL32, CRT | Browser-এ registration বসানো |
| Video button DLL (64-bit) | 244,080 B | GDI32, MSIMG32, USER32, OLE/COM | নিজে আঁকা overlay বোতাম |
| Content handler DLL (64-bit) | 461,848 B | WININET, SHELL32, OLE/COM | Browser-এর ভেতরে request ধরা |
| Get-all-links DLL (64-bit) | 95,800 B | WININET, OLE/COM | Page-এর সব link সংগ্রহ |
| Download-menu DLL (64-bit) | 159,288 B | WININET, GDI32, OLE/COM | Context menu থেকে পাঠানো |

Native-messaging manifest JSON দুটো (Chromium + Mozilla) ✅ — key/type মাত্র:

```text
name: string            <- host-এর পরিচয়
description: string
type: string            <- stdio ধরন
path: string            <- host exe-র পথ
allowed_origins: list[2]      <- Chromium: কোন extension ডাকতে পারবে
allowed_extensions: list[1]   <- Mozilla: কোন extension ID ডাকতে পারবে
```

**শিক্ষা 🦀:** সেতুটা ইচ্ছে করেই ছোট (~39 KB) আর আলাদা process — extension crash করলে app পড়ে না, app বন্ধ থাকলেও host জেগে উঠতে পারে। JDM-ও `JDMMsgHost.exe` আলাদা রাখবে, Rust-এ।

---

## 2️⃣ JDM Browser Subtree 🦀

```text
JubayerDownloadManager/
|-- 🦀 JDM.exe                  <- Rust Win32/Direct2D main app
|-- 🟪 JDMMsgHost.exe           <- Rust native messaging host (stdio)
|-- 🟪 JDMMsgHost.json          <- Chromium host manifest
|-- 🟪 JDMMsgHostMoz.json       <- Firefox host manifest
|-- 🦀 JDMIntegrator64.exe      <- registry registration + first-run guide
|-- 🟩 JDMChromeExt.crx         <- MV3, store/self-hosted update
|-- 🟩 JDMEdgeExt.crx           <- MV3, একই source, আলাদা package
|-- 🦊 jdmfirefox.xpi           <- WebExtension, AMO-signed
|-- 🎬 jdmbrbtn64.dll           <- প্রয়োজনে native overlay সহায়ক
|-- 🔗 JDMGetAll64.dll          <- link grabber সহায়ক
|-- 🌍 Languages/               <- নিজের লেখা .lng
|-- 🎨 Toolbar/                 <- নিজে আঁকা HiDPI bitmap
|-- 🗑️ Uninstall.exe            <- NSIS, registration পরিষ্কার করে
```

একটাই extension source tree, build-time-এ তিন package (Chrome/Edge/Firefox) — IDM-এর মতো হাতে-আলাদা করা নয়। 🦀

---

## 3️⃣ Extension Design 🦀

### নীতি: পাতলা extension, ভারী Rust

- Extension শুধু **দেখে আর পাঠায়**: URL, referrer, page তথ্য, media variant।
- Category, queue, segmentation, resume — সব সিদ্ধান্ত `JDM.exe`-তে। Extension update ছাড়াই app-এর logic বদলানো যায়।
- Service worker ঘুমিয়ে পড়তে পারে (MV3) — তাই কোনো স্থায়ী state extension-এ নয়; pending capture `storage.session`-এ, আসল state app/SQLite-তে।

### Capture পথ (অগ্রাধিকার অনুযায়ী)

| # | পথ | কীভাবে | User action |
|---|---|---|---|
| 1 | 🎬 Video বোতাম | Content script media element-এর উপর overlay; click-এ variant তালিকা | স্পষ্ট click |
| 2 | 🖱️ Context menu | Link/page/media right-click → “Download with JDM” | স্পষ্ট click |
| 3 | 🔗 Link grabber | Page-এর সব link সংগ্রহ করে app-এ পাঠানো | Toolbar click |
| 4 | ⬇️ Download intercept | Browser download শুরু হলে (শর্ত মিললে) থামিয়ে app-কে দেওয়া | Setting চালু থাকলে |
| 5 | 🌐 Media request পর্যবেক্ষণ | Network-এ দেখা media URL variant হিসেবে জমা | Video বোতামে কাজে লাগে |

- **Paste-link extraction নয়:** browser যা ইতিমধ্যে এনেছে, সেটাই ধরা — yt-dlp/ffmpeg ছাড়া video capture-এর এটাই সৎ পথ।
- Intercept সবসময় **বন্ধ করা যায়**, ছোট file / নির্দিষ্ট site বাদ দেওয়ার exclusion তালিকা app-এ থাকে।
- Incognito/private window-এ capture default **বন্ধ**; চালু করলেও history-তে লেখা হবে না।

### Permission — যত কম, তত ভালো

- মূল: `nativeMessaging`, `contextMenus`, `storage`, `activeTab`, `scripting`
- Download intercept-এর জন্য: `downloads` (+ প্রয়োজনে `webRequest` পর্যবেক্ষণ)
- Host access: install-এর সময় সব site না চেয়ে, video/intercept feature চালু করলে **optional host permission** চাওয়া — user বুঝে অনুমতি দেবে।
- `cookies` permission default নয়; কোনো download-এ login cookie সত্যিই লাগলে, সেই একবারের জন্য user-কে জিজ্ঞেস করে শুধু ওই URL-এর cookie পাঠানো, সংরক্ষণ নয়।

### Content script

- `document_start` + সব frame — media element তৈরি হওয়ার আগেই প্রস্তুত থাকা (Observed গঠন থেকে শেখা ✅, code নিজের 🦀)।
- Shadow DOM-এ overlay, যাতে page-এর CSS বোতাম ভাঙতে না পারে; page-এর text-এর উপর overlap নয়, media-র কোণে ছোট বোতাম।
- MutationObserver দিয়ে দেরিতে আসা video ধরা; অপ্রয়োজনীয় frame-এ (ছোট iframe, বিজ্ঞাপন) বোতাম নয়।

---

## 4️⃣ Native Messaging Protocol 🦀

### পরিবহন

- Browser ↔ `JDMMsgHost.exe`: stdio, প্রতিটা message = **4-byte little-endian length + UTF-8 JSON** (browser-এর নির্ধারিত native-messaging framing)।
- Host ↔ `JDM.exe`: Windows **named pipe**, DACL শুধু বর্তমান user; app যাচাই করে client process-এর image path install folder-এর `JDMMsgHost.exe` কিনা।
- App বন্ধ থাকলে host তাকে minimized/tray-তে চালু করে; চালু না হলে capture host-এর কাছে queue-তে থাকে না — extension-কে স্পষ্ট error ফেরত যায়, যাতে user browser download-এ ফিরে যেতে পারে। **নীরব ব্যর্থতা নয়।**
- Persistent port (`connectNative`) মূল পথ; একবারের message-এর জন্য one-shot-ও সমর্থিত।
- Message আকারের সীমা: আমাদের নিজের cap **256 KiB**; বড় link তালিকা chunk করে পাঠানো (`chunk_index/chunk_total`)।

### Message খাম (envelope)

```json
{
  "v": 1,
  "id": "uuid",
  "type": "capture_download",
  "ts": 0,
  "browser": "chrome",
  "payload": {}
}
```

- `v` — protocol version; অমিল হলে host `error: version_mismatch` + দুই পাশের version ফেরত দেয়, app update-এর নির্দেশ দেখায়।
- `id` — প্রতিটা request-এর UUID; response-এ একই `id`, যাতে service worker ঘুম থেকে উঠেও মেলাতে পারে।
- অজানা `type` বা অজানা field: উপেক্ষা, crash নয় (forward compatibility)।

### Message ধরন

| Type | দিক | কাজ |
|---|---|---|
| `hello` | Ext → Host | Version, browser, extension version জানানো; host সক্ষমতা ফেরত দেয় |
| `ping` / `pong` | দুই দিক | সংযোগ বেঁচে আছে কিনা |
| `capture_download` | Ext → App | একটা download হাতে দেওয়া |
| `capture_media` | Ext → App | Video/audio variantসহ capture |
| `capture_links` | Ext → App | Link grabber-এর তালিকা (chunk হতে পারে) |
| `open_app` | Ext → App | মূল window সামনে আনা |
| `query_status` | Ext → App | App চলছে কিনা, queue-র সারসংক্ষেপ |
| `ack` | App → Ext | গ্রহণ করা হয়েছে, download IDসহ |
| `error` | App → Ext | Code + user-কে দেখানোর মতো কারণ |
| `event` | App → Ext | Download শুরু/শেষ/ব্যর্থ — toolbar badge-এর জন্য |

### Capture payload (নিজের design)

```json
{
  "url": "https://example.com/file.zip",
  "source": "context_menu | video_button | intercept | link_grabber",
  "page_url": "https://example.com/page",
  "page_title": "…",
  "referrer": "https://example.com/",
  "filename_hint": "file.zip",
  "mime_hint": "application/zip",
  "size_hint": 0,
  "incognito": false,
  "headers": { "user_agent": "…", "accept_language": "…" },
  "cookies": null,
  "media_variants": [
    { "url": "…", "kind": "video", "height": 720, "container": "mp4", "bitrate_hint": 0 },
    { "url": "…", "kind": "audio", "container": "m4a", "bitrate_hint": 0 }
  ]
}
```

### যাচাই ও নিরাপত্তা

- Scheme শুধু `http`, `https`, `ftp`; `file:`, `javascript:`, `data:` বাতিল।
- URL, title, filename-এ দৈর্ঘ্যের cap; filename থেকে path separator ও control character সরানো (directory traversal ঠেকাতে)।
- Header allowlist মাত্র — extension যা পাঠাবে তাই বিশ্বাস নয়; `Host`, `Content-Length` জাতীয় header app নিজে বানায়।
- URL-এ token থাকতে পারে — **log-এ পুরো URL নয়**, শুধু host + hash। Cookie এলে memory-তে, SQLite-তে নয়, download শেষে মুছে ফেলা।
- Duplicate capture: URL + page hash দিয়ে dedupe, দুইবার click-এ দুটো download নয়।
- `allowed_origins` / `allowed_extensions`-এ শুধু আমাদের নিজের extension ID — অন্য extension host ডাকতে পারবে না। ✅ (Observed manifest গঠনও এটাই করে)

### Registration (Integrator-এর কাজ) 🦀

1. Install-এর সময় host manifest JSON দুটো install folder-এ লেখা, `path` = `JDMMsgHost.exe`-র absolute পথ।
2. Registry-তে browser অনুযায়ী native-messaging host key বসানো (Chrome, Edge, Firefox আলাদা জায়গা), HKCU-তে — admin ছাড়াই হয়।
3. Extension নিজে installer নীরবে বসাতে পারে না (আধুনিক browser-এর নিয়ম) — first-run welcome page থেকে store listing / signed package-এর দিকে user-কে নেওয়া, এক click-এ।
4. Uninstall-এ registry key ও manifest পরিষ্কার; extension থেকে গেলেও host না পেয়ে ভদ্র error দেখাবে।

---

## 5️⃣ সৎ সীমা ⚠️

- HTTPS-এর ভেতরের URL WinDivert দেখতে পারে না — browser capture-এর মূল ভরসা extension-ই; WinDivert browser-এর বাইরের app-এর জন্য।
- MV3-তে blocking webRequest নেই — intercept হয় download শুরু হওয়ার মুহূর্তে, request আটকে নয়; ছোট file browser-এ শেষ হয়ে যেতে পারে, তখন app-কে দেওয়া হয় না।
- Video variant আলাদা audio/video track হলে জোড়া দেওয়ার কাজ app-এর; ffmpeg ছাড়া সব container জোড়া দেওয়া যায় না — যেখানে যায় না, দুটো file আলাদা করে সৎভাবে বলা হবে।
- Store review-এ host permission নিয়ে প্রশ্ন উঠতে পারে — optional permission design সেই ঝুঁকি কমায়।
- Runtime আচরণ (কোন site-এ বোতাম কোথায় বসে, intercept কতটা নির্ভরযোগ্য) user-এর Windows test ছাড়া প্রমাণিত নয়।

## 6️⃣ পরের ধাপ

1. Extension source tree (এক source → Chrome/Edge/Firefox package) + manifest দুই ধরনের (MV3 Chromium, Firefox WebExtension)।
2. `JDMMsgHost.exe` Rust-এ: stdio framing, named-pipe client, app auto-launch।
3. Protocol-এর Rust type + JSON schema test (ভুল message-এ crash নয়, error)।
4. Integrator: registry registration + welcome flow।
5. User Windows test: video বোতাম, context menu, intercept, app বন্ধ অবস্থায় capture।
