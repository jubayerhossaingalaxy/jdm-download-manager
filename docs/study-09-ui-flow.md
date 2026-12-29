# 🖥️ Study 09 — UI Flow: IDM Feel, JDM-এর নিজের Design

> **Project:** Jubayer Download Manager (JDM)  
> **Stack:** 🦀 Rust + Win32 + Direct2D + DirectWrite  
> **নিয়ম:** IDM-এর code, icon, bitmap, language text, logo বা trademark copy নয়। Publicly জানা আচরণ, folder structure আর download-manager UX pattern থেকে শেখা; সব asset, লেখা, layout implementation JDM-এর নিজের।  
> **Scope:** Toolbar, Categories, Download List, Add/Progress Dialog, Scheduler, Site Grabber, Options, Tray, Notification, responsive/DPI/accessibility behaviour।

## 🏷️ Evidence Legend

| Mark | অর্থ |
|---|---|
| ✅ **Observed** | User-এর দেওয়া IDM folder tree / আগের clean-room inventory থেকে দেখা |
| 🔍 **Public behaviour / inference** | Download manager-এর publicly পরিচিত workflow থেকে বোঝা; exact internal logic নয় |
| 🦀 **JDM design** | আমাদের নিজের সিদ্ধান্ত, measurement, state আর implementation plan |
| ❓ **Verify on Windows** | Jubayer-এর real Windows test ছাড়া নিশ্চিত বলা যাবে না |

---

## 1️⃣ UI-এর মূল Feel

IDM feel মানে শুধু পুরনো Windows look নয়; মূল অনুভূতি হলো **কম click-এ download নিয়ন্ত্রণ, সব অবস্থা এক নজরে, আর progress-এর উপর পূর্ণ আস্থা**। 🔍

### JDM-এর UI নীতি 🦀

1. **এক window-তেই প্রধান কাজ:** Add, Resume, Stop, Delete, Queue, Scheduler, Grabber, Options—সব toolbar/menu থেকে পৌঁছানো যাবে।
2. **তথ্য ঘন কিন্তু পরিষ্কার:** Category tree + table list; অপ্রয়োজনীয় card/hero/website-style layout নয়।
3. **Live অবস্থা সবসময় দৃশ্যমান:** Status, speed, ETA, queue, connection/segment, error—লুকানো থাকবে না।
4. **কোনো dead control নয়:** প্রতিটা button/menu item হয় কাজ করবে, নয়তো context অনুযায়ী disabled থাকবে এবং কারণ বোঝা যাবে।
5. **No overlap, no clipping, no tofu:** DirectWrite text measurement, DPI scaling, minimum size আর scroll দিয়ে সব monitor-এ fit।
6. **নিজের পরিচয়:** JDM নাম, নিজে আঁকা icon/toolbar glyph, নিজের রঙ; IDM-এর bitmap বা logo ব্যবহার নয়।
7. **Terminal নয়:** Windows GUI subsystem; app খুললে পাশে console আসবে না।

---

## 2️⃣ Main Window Layout 🦀

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ Jubayer Download Manager                                      _  □  ×       │
├──────────────────────────────────────────────────────────────────────────────┤
│ Tasks  File  Downloads  View  Help                                           │
├──────────────────────────────────────────────────────────────────────────────┤
│ [＋ Add URL] [▶ Resume] [■ Stop] [■ Stop All] [🗑 Delete]                  │
│ [⏰ Scheduler] [🔗 Grabber] [⚙ Options]                         [Search...] │
├──────────────────┬───────────────────────────────────────────────────────────┤
│ 📥 All Downloads │ File Name │ Q │ Size │ Status │ Time Left │ Rate │ ...  │
│ ├─ 🗜 Compressed │ ───────────────────────────────────────────────────────── │
│ ├─ 📄 Documents  │ file.zip  │ 1 │ ...  │ 64%    │ 00:02:10  │ ...  │     │
│ ├─ 🎵 Music      │ video.mp4 │   │ ...  │ Queued │ --:--:--  │ 0    │     │
│ ├─ 💿 Programs   │ setup.exe │   │ ...  │ Paused │ --:--:--  │ 0    │     │
│ ├─ 🎬 Video      │                                                           │
│ ├─ ⏳ Unfinished │                                                           │
│ ├─ ✅ Finished   │                                                           │
│ └─ 🗂 Queues     │                                                           │
│    ├─ Main Queue │                                                           │
│    └─ Night Queue│                                                           │
├──────────────────┴───────────────────────────────────────────────────────────┤
│ 3 downloads • 1 active • Total 8.4 MB/s • Queue: Main • WinDivert: On       │
└──────────────────────────────────────────────────────────────────────────────┘
```

### Window behaviour 🦀

| বিষয় | Spec |
|---|---|
| Default size | প্রায় `1180 × 720` logical px; ছোট monitor হলে work-area অনুযায়ী shrink |
| Minimum size | প্রায় `900 × 560`; এর নিচে table horizontal scroll, toolbar overflow menu |
| Maximize | Main window-তে maximize থাকবে; download manager table বড় screen-এ কাজে লাগে |
| Restore | আগের size/position/category/column width মনে থাকবে |
| Multi-monitor | যে monitor-এ বন্ধ হয়েছিল সেখানে খুলবে; monitor না থাকলে primary work-area centre |
| DPI | Per-monitor DPI aware; 100%, 125%, 150%, 200%-এ text/icon crisp, overlap নয় |
| Theme | Light/Dark/System; Windows accent সীমিতভাবে ব্যবহার, নিজের JDM palette |
| Close | Default close-to-tray setting অনুযায়ী; active download থাকলে অজান্তে quit নয় |
| Minimize | Tray-তে যাবে; download চলতে থাকবে |

> ❓ Real Windows-এ taskbar, tray overflow, mixed-DPI monitor আর Direct2D rendering Jubayer-এর test-এ যাচাই করতে হবে।

---

## 3️⃣ Menu Bar 🦀

Menu label English থাকবে; ভেতরের ভাষা পরে `.lng` দিয়ে বদলানো যাবে। সব shortcut Options/Help-এ দেখানো হবে।

| Menu | Items |
|---|---|
| **Tasks** | Add New Download `Ctrl+N`, Add Batch Downloads, Import Links, Export List, Exit |
| **File** | Open File, Open Folder, Rename, Properties, Delete |
| **Downloads** | Resume, Stop, Stop All, Move to Queue, Set Speed Limit, Refresh Link |
| **View** | Toolbar, Categories, Status Bar, Compact/Comfortable rows, Dark/Light/System |
| **Help** | Help, Keyboard Shortcuts, Check for Updates, About JDM |

### Menu rules 🦀

- এক click-এ menu খুলবে; hover-এ submenu বদলাবে।
- Selection না থাকলে selection-dependent item disabled।
- Destructive item-এ confirmation; `Delete` file মুছবে কি শুধু list থেকে সরাবে—আলাদা করে জিজ্ঞেস করবে।
- Menu click-এ কোনো অপ্রত্যাশিত sound/download শুরু হবে না।

---

## 4️⃣ Toolbar 🦀

Toolbar IDM-feel-এর সবচেয়ে চেনা অংশ: বড়, স্পষ্ট, এক click action। 🔍 Icon সব JDM-এর নিজে আঁকা vector/Direct2D glyph; কোনো IDM bitmap নয়।

| Order | Button | কাজ | Enabled when |
|---:|---|---|---|
| 1 | **Add URL** | Add Download dialog; clipboard-এ URL থাকলে prefill | সবসময় |
| 2 | **Resume** | Selected paused/queued download শুরু | Resumable selection আছে |
| 3 | **Stop** | Selected active download pause/stop, state রেখে | Active selection আছে |
| 4 | **Stop All** | সব active download থামানো | অন্তত একটি active |
| 5 | **Delete** | List/file delete choice | Selection আছে |
| 6 | **Scheduler** | Queue schedule window | সবসময় |
| 7 | **Grabber** | Site Grabber project window | সবসময় |
| 8 | **Options** | Settings window | সবসময় |

### Toolbar design details 🦀

- Button height প্রায় `52–60px`, icon `24px`, label নিচে বা পাশে—DPI অনুযায়ী scale।
- Hover, pressed, focused, disabled—চার state আলাদা করে বোঝা যাবে।
- Keyboard focus ring স্পষ্ট; `Tab` order বাম থেকে ডানে।
- ছোট width-এ কম গুরুত্বপূর্ণ button `»` overflow menu-তে যাবে; Add/Resume/Stop কখনো হারাবে না।
- Tooltip-এ কাজ + shortcut; শুধু icon-এর নাম নয়।
- Search box toolbar-এর ডানে; typing-এর সঙ্গে list filter, `Esc` clear।

---

## 5️⃣ Categories Tree 🦀

বাম panel category অনুযায়ী download ছাঁকবে। Folder tree-তে category/data file থাকা থেকে বোঝা যায় category system IDM architecture-এর আলাদা অংশ। ✅🔍

```text
📥 All Downloads
├─ 🗜 Compressed
├─ 📄 Documents
├─ 🎵 Music
├─ 💿 Programs
├─ 🎬 Video
├─ 🖼 Images
├─ ⏳ Unfinished
├─ ✅ Finished
└─ 🗂 Queues
   ├─ Main Queue
   ├─ Night Queue
   └─ + New Queue
```

### Category behaviour 🦀

| বিষয় | Spec |
|---|---|
| Count badge | প্রতিটা category-তে download সংখ্যা; active থাকলে ছোট progress dot |
| Auto-category | Extension/MIME দেখে প্রস্তাব; user বদলালে সেটাই final |
| Save folder | প্রতিটা category-র default folder; Add dialog-এ override করা যাবে |
| Custom category | Add/Rename/Delete; extension list ও folder নিজে ঠিক করা যাবে |
| Drag & drop | Download list থেকে category/queue-তে drag; drop target highlight |
| Context menu | Open Folder, Edit Category, Set as Default, Delete Category |
| Empty state | “No downloads in Video yet” + Add URL button; ফাঁকা সাদা জায়গা নয় |
| Width | Default প্রায় `220px`, resize handle; খুব ছোট হলে icon-only collapse |

### Default extension mapping 🦀

| Category | উদাহরণ extension |
|---|---|
| Compressed | zip, rar, 7z, tar, gz, xz |
| Documents | pdf, doc, docx, xls, xlsx, ppt, pptx, txt, epub |
| Music | mp3, flac, wav, ogg, m4a |
| Programs | exe, msi, apk, iso, dmg |
| Video | mp4, mkv, webm, mov, avi |
| Images | jpg, png, webp, gif, svg |

> Extension শুধু প্রাথমিক অনুমান; server MIME ও filename দুটোই দেখা হবে। ভুল category হলে user একবার বদলালে JDM সেই extension-এর পছন্দ মনে রাখতে পারবে।

---

## 6️⃣ Download List / Table 🦀

List-ই app-এর কেন্দ্র। IDM-feel মানে table-এ অনেক তথ্য, কিন্তু row পড়তে কষ্ট হবে না।

### Columns

| Column | Content | Notes |
|---|---|---|
| **File Name** | Icon + filename; নিচে ছোট URL/host (comfortable mode) | লম্বা নাম ellipsis, tooltip-এ full name |
| **Q** | Queue number/order | Queue-তে না থাকলে ফাঁকা |
| **Size** | Total size; unknown হলে `—` | Downloaded/total tooltip |
| **Status** | Percent + state word + mini progress bar | শুধু রঙ দিয়ে অর্থ নয়, textও থাকবে |
| **Time Left** | ETA `HH:MM:SS` | Paused/queued হলে `—` |
| **Transfer Rate** | Live speed | EMA smoothing, লাফালাফি নয় |
| **Last Try Date** | শেষ চেষ্টার তারিখ/সময় | Sort করা যাবে |
| **Description** | User note / category / error summary | Inline edit সম্ভব |

### Row states 🦀

| State | Visual |
|---|---|
| Queued | ধূসর clock icon, `Queued` |
| Connecting/Probing | Spinner, `Connecting…` |
| Downloading | নীল/সবুজ progress, live speed + ETA |
| Paused | Amber pause icon, downloaded size স্পষ্ট |
| Finished | সবুজ check, `Finished`, Open action |
| Error | লাল warning, ছোট কারণ + Retry |
| Link expired | আলাদা warning, `Refresh Link` action |
| Verifying | Hash/checksum চললে `Verifying…` |

### Table interaction 🦀

- Single click select; `Ctrl+Click` multi-select; `Shift+Click` range select।
- Double click: finished হলে file open; unfinished হলে progress dialog।
- Right click context menu: Resume, Stop, Open, Open Folder, Copy URL, Move to Queue, Speed Limit, Properties, Delete।
- Column header click sort; আবার click reverse; sort arrow স্পষ্ট।
- Column resize/reorder; layout SQLite/settings-এ save।
- Row height: Compact প্রায় `30px`, Comfortable প্রায় `44px`।
- Virtualized rendering: হাজার download থাকলেও scroll smooth; প্রতিটা row-এর জন্য ভারী Win32 control নয়।
- Live update-এ selection/scroll position হারাবে না।
- Progress bar-এর ভেতরে percent text centre-aligned, contrast যথেষ্ট।

### Status bar 🦀

```text
12 downloads • 2 active • 1 queued • Total 8.4 MB/s • Limit: Off • Main Queue • WinDivert: On
```

- বামে count/state, মাঝে total speed, ডানে queue/capture অবস্থা।
- Error থাকলে status bar-এ ছোট warning; click করলে error list/filter।
- WinDivert mandatory সিদ্ধান্ত অনুযায়ী অবস্থা দেখানো হবে, কিন্তু ভয় দেখানো banner নয়; সমস্যা হলে Options-এ যাওয়ার পথ থাকবে।

---

## 7️⃣ Add Download Dialog 🦀

Browser capture, clipboard, drag-drop, manual Add—সব পথ শেষে একই dialog-এ আসবে, যাতে user সবসময় বুঝতে পারে কী download হচ্ছে।

```text
┌─ Add New Download ───────────────────────────────────────────────┐
│ URL:        [ https://example.com/file.zip                 ]   │
│ File name:  [ file.zip                                     ]   │
│ Category:   [ Compressed ▾ ]   Size: 128.4 MB • Resume: Yes   │
│ Save to:    [ C:\Users\...\Downloads\Compressed ] [Browse]    │
│ Queue:      [ Main Queue ▾ ]   Connections: [ 8 ▾ ]           │
│ Description:[                                             ]   │
│ ☑ Start immediately     ☐ Remember this folder                 │
│                                                                  │
│ [Download Later]                         [Cancel] [Start]        │
└──────────────────────────────────────────────────────────────────┘
```

### Flow 🦀

1. URL paste/capture হলে probe শুরু; dialog আটকে থাকবে না।
2. Filename, size, resume support, category প্রস্তাব আসবে।
3. একই URL/file আগে থাকলে warning: Resume existing / Download again / Cancel।
4. Disk space কম হলে Start-এর আগেই সতর্কবার্তা।
5. **Start** চাপলে progress dialog বা main list—user setting অনুযায়ী।
6. **Download Later** queue-তে রাখবে, scheduler থাকলে সেই অনুযায়ী চলবে।
7. Invalid URL হলে field-এর নিচে কারণ; শুধু লাল border নয়।

### Batch add 🦀

- একাধিক URL paste, text file import, page থেকে get-all-links।
- Table-এ filename/size/category checkbox; duplicate আগেই চিহ্নিত।
- সব একসঙ্গে queue-তে যোগ; একটা ব্যর্থ হলে বাকিগুলো আটকাবে না।

---

## 8️⃣ Download Progress Dialog 🦀

এটাই IDM-feel-এর প্রাণ: segment grid দেখে user বোঝে parallel connection সত্যিই কাজ করছে। 🔍

```text
┌─ Downloading: file.zip ──────────────────────────────────────────┐
│ URL: https://example.com/file.zip                                │
│ Save to: ...\Downloads\Compressed\file.zip                        │
│                                                                   │
│ 64%  ████████████████████████░░░░░░░░░░░░  82.1 / 128.4 MB       │
│ Speed: 8.4 MB/s    Time left: 00:00:06    Connections: 8         │
│                                                                   │
│ Segments                                                          │
│ [██████][████░░][██████][███░░░][██████][█████░][██░░░░][██████] │
│                                                                   │
│ Speed limit: [ Off ▾ ]        [Pause] [Cancel] [Hide]            │
└──────────────────────────────────────────────────────────────────┘
```

### Segment grid rules 🦀

- প্রতিটা segment একটা block; ভরা অংশ downloaded, ফাঁকা অংশ বাকি।
- Segment split হলে grid মসৃণভাবে বদলাবে; পুরো dialog flicker করবে না।
- ধীর segment আলাদা shade/tooltip: `Connection 3 • 120 KB/s • 4.2 MB left`।
- Connection সংখ্যা বদলালে কারণ বোঝা যাবে—server limit, user limit, বা segment শেষ।
- Percent, downloaded/total, speed, ETA—চারটাই একসঙ্গে; কোনোটা লুকানো নয়।
- ETA smoothing; speed হঠাৎ বদলালে ETA প্রতি মুহূর্তে লাফাবে না।

### Buttons 🦀

| Button | Behaviour |
|---|---|
| **Pause / Resume** | একই জায়গায় toggle; state সঙ্গে সঙ্গে বদলাবে |
| **Cancel** | Confirmation: keep partial for resume / delete partial |
| **Hide** | Dialog বন্ধ, download main list/tray-তে চলবে |
| **Open Folder** | Finished হলে সক্রিয় |
| **Speed Limit** | এই download-এর জন্য আলাদা limit |

### Completion dialog 🦀

```text
✅ Download complete
file.zip • 128.4 MB • Average 7.9 MB/s • Time 00:00:17
[Open] [Open Folder] [Close]
```

- Auto-close setting থাকতে পারে, কিন্তু default-এ user দেখে বন্ধ করবে।
- Virus scan / checksum verify চালু থাকলে completion-এর আগে সেই state দেখাবে।
- Error হলে একই dialog error state-এ যাবে: কারণ, Retry, Refresh Link, Copy Details।

---

## 9️⃣ Scheduler / Queue Window 🦀

Folder structure-এ আলাদা Scheduler state থাকা থেকে বোঝা যায় queue/schedule IDM-এর স্বতন্ত্র feature। ✅🔍 JDM-এ data SQLite-তে থাকবে, UI আলাদা window/dialog হবে।

```text
┌─ Scheduler ──────────────────────────────────────────────────────┐
│ Queues: [Main Queue] [Night Queue] [+ New]                       │
│                                                                  │
│ ☑ Start queue at   [02:00]   Days: [M][T][W][T][F][S][S]       │
│ ☑ Stop queue at    [06:00]                                       │
│ Simultaneous downloads: [2 ▾]   Connections per file: [8 ▾]     │
│ When finished: [Do nothing ▾]  (Sleep / Shutdown / Quit JDM)    │
│                                                                  │
│ Queue order:                                                     │
│ 1. big-file.iso        4.2 GB   Queued                           │
│ 2. video.mp4           800 MB   Queued                           │
│ [Move Up] [Move Down] [Remove]              [Cancel] [Save]      │
└──────────────────────────────────────────────────────────────────┘
```

### Scheduler rules 🦀

- একাধিক queue; প্রতিটার নিজের সময়, দিন, simultaneous download, speed limit।
- Drag করে queue order বদলানো; keyboard-এ `Alt+↑/↓`।
- Start time পেরিয়ে গেলে কী হবে—`Start now` / `Wait for next day` setting।
- Shutdown/sleep বেছে নিলে স্পষ্ট warning + শেষ মুহূর্তে cancel করার countdown।
- Queue চলাকালীন নতুন download যোগ করা যাবে; order নষ্ট হবে না।
- Scheduler state app restart-এর পরও থাকবে; missed schedule সম্পর্কে status bar/notification-এ জানানো হবে।

---

## 🔟 Site Grabber Window 🦀

Grabber helper আলাদা process/file হিসেবে থাকা observed structure থেকে বোঝা যায়। ✅ JDM-এও crawl কাজ UI thread আটকে রাখবে না; helper/background task ফল পাঠাবে।

```text
┌─ Site Grabber ───────────────────────────────────────────────────┐
│ Start URL: [ https://example.com/files/                    ]   │
│ Project:   [ My Project ]   Depth: [2 ▾]   Same site only ☑     │
│ File types: ☑ zip ☑ pdf ☑ mp4 ☐ jpg ☐ html   Min size [0 KB]  │
│ Save to:   [ ...\Downloads\Grabber\My Project ] [Browse]        │
│ [Start Scan] [Stop]        Found: 128 files • Selected: 42      │
│ ┌──────────────────────────────────────────────────────────────┐ │
│ │ ☑ report.pdf       2.4 MB   /files/report.pdf               │ │
│ │ ☑ video.mp4      800 MB   /media/video.mp4                  │ │
│ │ ☐ logo.png         40 KB   /img/logo.png                    │ │
│ └──────────────────────────────────────────────────────────────┘ │
│ [Select All] [Select None]        [Add Selected to Queue]       │
└──────────────────────────────────────────────────────────────────┘
```

### Grabber flow 🦀

1. URL + depth + file-type filter দিয়ে scan শুরু।
2. Scan চলাকালীন ফল ধীরে ধীরে table-এ আসবে; Stop চাপলে পাওয়া ফল থাকবে।
3. Duplicate, login-required, robots/permission সমস্যা আলাদা state-এ দেখাবে।
4. Size জানা না থাকলে `—`; ভুয়া size বানানো হবে না।
5. Selected file category অনুযায়ী queue-তে যাবে; project পরে আবার খোলা যাবে।
6. একই site সীমা default on; বাইরের link নিলে user-কে স্পষ্ট করে বলতে হবে।

> Grabber মানে site-এর অনুমতি ছাড়া সব টেনে নেওয়া নয়; login/cookie user নিজে দিলে তবেই, আর rate limit মেনে crawl হবে। 🦀

---

## 1️⃣1️⃣ Options / Settings Window 🦀

Options হবে বামে section list, ডানে form—website settings page-এর মতো নয়, native desktop dialog-এর মতো। প্রতিটা control সঠিক ধরনের হবে: সবকিছু toggle নয়।

```text
┌─ Options ────────────────────────────────────────────────────────┐
│ General        │ Start with Windows              [On]            │
│ Downloads      │ Default folder                  [Browse]        │
│ Connection     │ Max connections per file        [8 ▾]           │
│ Browser        │ Capture downloads               [On]            │
│ Categories     │ Video download button           [On]            │
│ Scheduler      │ Clipboard monitor               [On]            │
│ Proxy          │ ...                                             │
│ Notifications  │                                                 │
│ Appearance     │              [Cancel] [Apply] [OK]              │
└────────────────┴─────────────────────────────────────────────────┘
```

### Sections ও control type 🦀

| Section | প্রধান setting | Control |
|---|---|---|
| **General** | Start with Windows, close-to-tray, confirm delete, language | Toggle, dropdown |
| **Downloads** | Default folder, simultaneous downloads, retry count, resume behaviour | Browse, number, dropdown |
| **Connection** | Connections per file, global/per-file speed limit, timeout | Slider + number, dropdown |
| **Browser** | Chrome/Edge/Firefox capture, video button, exclusion list | Toggle, list editor |
| **Categories** | Category folder, extension mapping | Table + edit dialog |
| **Scheduler** | Default queue, after-finish action | Dropdown, time picker |
| **Proxy** | No proxy / system / manual SOCKS5/HTTP, PAC | Radio, text fields, Test button |
| **Notifications** | Toast on finish/error, sound, tray tooltip | Toggle, dropdown |
| **Appearance** | Light/Dark/System, row density, toolbar labels, language | Segmented, dropdown |
| **Advanced** | WinDivert status, log folder, reset settings, export/import | Button, status text |

### Options rules 🦀

- **Apply** চাপলে সঙ্গে সঙ্গে কার্যকর; **Cancel** আগের অবস্থায় ফেরত।
- ভুল মান (যেমন connection 0 বা 100) field-এর পাশে কারণসহ আটকাবে; silent clamp নয়।
- Proxy password plain text-এ দেখানো হবে না; Windows credential storage ব্যবহারের পরিকল্পনা।
- Browser integration status সত্যি করে দেখাবে: extension installed / not detected / native host error।
- WinDivert mandatory হলেও status, driver version, admin প্রয়োজন—Advanced-এ পরিষ্কার থাকবে।
- Reset-এর আগে confirmation + export-এর সুযোগ।

---

## 1️⃣2️⃣ Browser Capture UI Moments 🦀

| Moment | User যা দেখবে |
|---|---|
| Download link click | JDM Add dialog, filename/size/category প্রস্তাবসহ |
| Video চলছে | Video-র কাছে ছোট **Download** overlay button, নিজের design |
| Right-click link | `Download with JDM`, `Download all links with JDM` |
| Capture ব্যর্থ | Browser-এর normal download আটকে না রেখে ছোট notification + কারণ |
| একই file আবার | Existing download resume/again choice |

- Overlay button video controls ঢাকবে না, text-এর উপর বসবে না; hover-এ বড় হবে, না হলে ছোট থাকবে।
- Paste-link video extraction দাবি করা হবে না; browser যে media request ইতিমধ্যে এনেছে সেটাই capture। 🔍
- Exclusion list-এ থাকা site-এ overlay/capture আসবে না।

---

## 1️⃣3️⃣ Tray, Notification, Clipboard 🦀

### Tray menu

```text
Open Jubayer Download Manager
Add New Download
Resume All / Stop All
Scheduler
Options
Exit
```

- Tray tooltip: active সংখ্যা + total speed + সবচেয়ে কাছের ETA।
- Double click tray icon: main window restore, আগের monitor/position-এ।
- Exit active download থাকলে confirmation; “minimize to tray” আর “exit” গুলিয়ে ফেলা হবে না।

### Toast notification

- Finished: filename, size, Open / Open Folder action।
- Error: filename, ছোট কারণ, Retry action।
- Scheduler start/stop: queue নাম + সময়।
- একসঙ্গে অনেক finish হলে grouped notification; screen ভরে যাবে না।

### Clipboard monitor

- URL copy করলে ছোট prompt: `Download this link? [Add] [Ignore]`।
- একই URL বারবার prompt নয়; ignore করলে কিছুক্ষণ চুপ।
- Password/private text clipboard-এ থাকলে UI-তে দেখানো হবে না; শুধু URL pattern মিললেই prompt।

---

## 1️⃣4️⃣ Keyboard & Accessibility 🦀

| Shortcut | কাজ |
|---|---|
| `Ctrl+N` | Add download |
| `Ctrl+F` | Search list |
| `Space` | Selected pause/resume (context অনুযায়ী) |
| `Delete` | Delete choice dialog |
| `Ctrl+A` | Visible list select all |
| `Enter` | Open/progress dialog |
| `Esc` | Dialog/menu বন্ধ, search clear |
| `Alt+↑/↓` | Queue order বদল |

- সব interactive element keyboard দিয়ে পৌঁছানো যাবে; focus ring কখনো অদৃশ্য নয়।
- Screen reader-এর জন্য UI Automation name/role/value: button, tree item, table row, progress percent।
- Status শুধু রঙে নয়—icon + text দুটোই।
- Contrast WCAG AA লক্ষ্য; disabled textও পড়া যাবে।
- Animation কমানোর Windows setting মানা হবে; progress animation বন্ধ হলেও তথ্য থাকবে।
- Bangla/English mixed text DirectWrite shaping-এ ঠিক থাকবে; tofu box হলে সেটা bug। ❓

---

## 1️⃣5️⃣ Direct2D Rendering Architecture 🦀

Win32 window shell + Direct2D drawing + DirectWrite text—Slint/egui/webview নয়।

| অংশ | পদ্ধতি |
|---|---|
| Main list/tree/toolbar | Custom Direct2D control, virtualized list |
| Dialog form | Native Win32 control যেখানে সুবিধা, নয়তো একই custom control set |
| Text | DirectWrite, system font fallback, Bangla shaping |
| Icon | নিজে আঁকা vector path, DPI অনুযায়ী scale; bitmap toolbar শুধু export/compat-এর জন্য |
| Redraw | Dirty-region redraw; progress update-এ পুরো window repaint নয় |
| Update rate | Speed/ETA প্রায় 2–4 বার/সেকেন্ড UI update; engine ভেতরে আরও ঘন হিসাব রাখতে পারে |
| Theme | Token-based palette: background, surface, text, muted, accent, success, warning, error, border |
| State | UI শুধু engine state দেখায়; download logic UI thread-এ নয় |

### Performance rules 🦀

- Download চলাকালীন UI freeze হবে না; network/disk/SQLite কাজ background thread-এ।
- List-এ 10,000 history থাকলেও virtualization + search index দিয়ে smooth scroll।
- Progress dialog খোলা থাকলেও main window ব্যবহার করা যাবে, যদি modal হওয়ার সত্যিকারের কারণ না থাকে।
- App start দ্রুত: tray থেকে restore সঙ্গে সঙ্গে; ভারী scan পরে।

---

## 1️⃣6️⃣ Empty, Error ও Edge States 🦀

| অবস্থা | UI |
|---|---|
| কোনো download নেই | বড় ফাঁকা জায়গা নয়—Add URL, Paste Link, Browser Capture বোঝানো ছোট empty state |
| Search-এ কিছু নেই | `No matches for “...”` + Clear Search |
| Offline | Status bar + queued download-এ `Waiting for network` |
| Disk full | Pause + কোন drive-এ জায়গা কম + Open Folder |
| Link expired | Refresh Link পথ, partial state রেখে |
| File already exists | Resume / Replace / Rename / Cancel |
| Antivirus আটকেছে | Retry + file path + সম্ভাব্য কারণ, ভুয়া নিশ্চয়তা নয় |
| WinDivert সমস্যা | Advanced status + repair/reinstall পথ; browser extension capture চলতে থাকবে |
| Extension নেই | Options/Browser-এ install নির্দেশ; main download তবু কাজ করবে |

---

## 1️⃣7️⃣ Build Order (UI) 🦀

| Phase | UI deliverable | Done বলার শর্ত |
|---|---|---|
| **UI-1** | Main window shell, menu, toolbar, category tree, empty list, status bar | Screenshot-এ overlap/clipping নেই; সব button-এর state ঠিক |
| **UI-2** | Download list live state, sort/search/context menu | Fake/engine state দিয়ে সব row state দেখানো যায় |
| **UI-3** | Add dialog + progress dialog segment grid | Probe, pause/resume, cancel, finish/error flow কাজ করে |
| **UI-4** | Scheduler + queue order | Restart-এর পর schedule/order থাকে |
| **UI-5** | Site Grabber | Scan progress, filter, select, add-to-queue কাজ করে |
| **UI-6** | Options সব section | Apply/Cancel/validation সত্যি কাজ করে, dead toggle নেই |
| **UI-7** | Tray, toast, clipboard prompt, browser overlay | Windows-এ Jubayer-এর test |
| **UI-8** | DPI/theme/accessibility polish | 100–200% DPI, light/dark, keyboard-only flow যাচাই |

---

## 1️⃣8️⃣ Verification Checklist ❓

- [ ] 1366×768, 1920×1080, ultrawide—কোনো monitor-এ right/bottom clipping নেই
- [ ] 100%, 125%, 150%, 200% DPI-তে text/icon overlap নেই
- [ ] Toolbar overflow-এ Add/Resume/Stop পাওয়া যায়
- [ ] Category count, list status, status bar—তিন জায়গায় সংখ্যা মেলে
- [ ] Progress percent, segment grid, downloaded/total—হিসাব মেলে
- [ ] Pause চাপলে speed 0, Resume চাপলে একই জায়গা থেকে শুরু
- [ ] Scheduler shutdown warning cancel করা যায়
- [ ] Grabber Stop চাপলে পাওয়া ফল হারায় না
- [ ] Options-এর প্রতিটা control সত্যি setting বদলায়
- [ ] Tray restore আগের position/size-এ ফেরে
- [ ] Keyboard-only দিয়ে Add → Start → Pause → Resume → Delete সম্ভব
- [ ] Bangla filename/category/description-এ tofu বা ভাঙা conjunct নেই
- [ ] কোনো terminal window আসে না

---

## 1️⃣9️⃣ সারকথা

JDM-এর UI হবে **IDM-feel-এর পরিচিত workflow**—toolbar, category tree, ঘন download table, segment-grid progress dialog, scheduler, grabber, options—কিন্তু **নিজের আঁকা asset, নিজের লেখা, Rust + Win32/Direct2D implementation**। 🦀

আধুনিক উন্নতি যেখানে সত্যি কাজে লাগে: dark/system theme, per-monitor DPI, virtualized list, SQLite-backed state, toast action, keyboard/accessibility, sparse-file progress-এর সৎ হিসাব। পুরনো look নকল করা লক্ষ্য নয়; লক্ষ্য হলো সেই দ্রুত, আত্মবিশ্বাসী download নিয়ন্ত্রণের অনুভূতি—আরও পরিষ্কারভাবে।
