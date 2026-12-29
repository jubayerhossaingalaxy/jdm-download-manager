# JDM Window Inventory — সব Window/Dialog তালিকা

> নিয়ম: IDM-feel layout আচরণ থেকে শেখা, নিজের code/icon/asset দিয়ে clean-room বানানো।
> MDM (Mister Download Manager) code copy করা হয়নি, হবে না — MDM GPL-3.0, copy করলে JDM-ও GPL বাধ্যবাধকতায় পড়বে এবং stack-ও মেলে না (MDM egui/yt-dlp/ffmpeg, JDM Win32/Direct2D)। MDM থেকে শুধু AI-file পদ্ধতি শেখা হয়েছে।

## Phase 1 — Core (v0.1)

| Window | কাজ | আকার |
|---|---|---|
| Main Window | category tree, download table, toolbar, status bar | বড় |
| Add Download | URL, category, save folder, file name, Start Later/Download Now | মাঝারি |
| Download Progress | progress bar, speed, segment map, pause/resume/cancel | মাঝারি |
| Download Complete | file তথ্য, Open/Open Folder/Close | ছোট |
| Error Dialog | server error, retry, details | ছোট |
| Tray Menu | show, add, queue start/stop, options, exit | ছোট menu |
| About | version, credit, license তথ্য | ছোট |

## Phase 2 — Options ও Queue

| Window | কাজ | আকার |
|---|---|---|
| Options — General | startup, tray, sounds, confirmations | বড় tab |
| Options — File Types | কোন extension ধরবে, exclusion | বড় tab |
| Options — Save To | category অনুযায়ী folder | বড় tab |
| Options — Downloads | connection সংখ্যা, speed limit, retry | বড় tab |
| Options — Connection | proxy, speed type, user-agent | বড় tab |
| Options — Browser Integration | browser বাছাই, capture on/off | বড় tab |
| Options — Site Logins | site username/password | বড় tab |
| Options — Dial-up/VPN | সংযোগ সেটিং (আধুনিক রূপ) | বড় tab |
| Scheduler | queue, start/stop সময়, দিন, shutdown | বড় |
| Queue Properties | parallel সীমা, সময়, শেষে কাজ | মাঝারি |
| Category Properties | folder, extension, icon | ছোট |
| Download Properties | URL, folder, referer, comment, segment | মাঝারি |
| Speed Limiter | limit চালু/বন্ধ, KB/s | ছোট |

## Phase 3 — Capture ও Grabber

| Window | কাজ | আকার |
|---|---|---|
| Video Download Panel | browser-এ ভিডিওর উপর ছোট button/panel | ছোট overlay |
| Video Quality Picker | resolution/format বাছাই | ছোট |
| Site Grabber | URL, depth, filter, explore | বড় |
| Grabber Results | পাওয়া link তালিকা, বাছাই, download | বড় |
| Batch Download | একসাথে অনেক URL, pattern (*) | মাঝারি |
| Import/Export | download তালিকা আনা/পাঠানো | ছোট |
| Clipboard Prompt | clipboard link ধরলে ছোট নোটিশ | ছোট toast |

## Phase 4 — License ও Installer

| Window | কাজ | আকার |
|---|---|---|
| Registration | First name, Last name, Email, Serial (নিজের algorithm) | মাঝারি |
| Trial Expired | trial শেষ নোটিশ, register বোতাম | ছোট |
| Update Available | নতুন version, changelog, update/later | ছোট |
| Installer — Language | ভাষা বাছাই | wizard |
| Installer — Welcome | স্বাগত, version | wizard |
| Installer — License | নিজের license চুক্তি | wizard |
| Installer — Folder | install folder বাছাই | wizard |
| Installer — Components | driver, browser integration, shell menu | wizard |
| Installer — Installing | progress animation, log | wizard |
| Installer — Complete | শেষ, launch বাছাই | wizard |
| Uninstaller | settings রাখা/মোছা বাছাই, progress | wizard |

## Phase 5 — ছোট সাহায্যকারী

| Window | কাজ | আকার |
|---|---|---|
| Confirm Delete | file সহ মোছা কিনা | ছোট |
| File Exists | overwrite/rename/resume বাছাই | ছোট |
| Authentication | username/password চাওয়া | ছোট |
| Proxy Authentication | proxy login | ছোট |
| Shutdown Warning | বন্ধের আগে countdown, cancel | ছোট |
| Toast Notification | download শেষ/ব্যর্থ নোটিশ | ছোট |
| Help Window | HTML help (jdm.html) | বড় |
| Tips Window | tips.txt দেখানো | ছোট |

## যাচাই নিয়ম

| বিষয় | নিয়ম |
|---|---|
| Screenshot | প্রতি window CI visual regression, side-by-side % diff |
| Reference | owner-এর দেওয়া screenshot মেপে layout |
| Pixel দাবি | ১০০% guarantee নেই, প্রমাণসহ % report |
| Control | সঠিক control type, সব সত্যিই কাজ করবে |
| Icon | owner-এর নিজের icon, IDM/MDM asset নয় |

## সৎ সংখ্যা — 46 বনাম 106

| হিসাব | সংখ্যা | মানে |
|---|---:|---|
| বড় user-visible window/dialog | 46 | উপরের তালিকা, phase অনুযায়ী |
| IDMan.exe resource dialog template | 106 | study-01/study-03 প্রমাণ |
| Grabber dialog template | 4 | study-03 প্রমাণ |
| মোট template | 110 | sub-dialog, tab page, variant, ছোট confirm/error রূপসহ |
| Menu/toast/overlay/state রূপ | ~20-40 | template নয়, অবস্থা অনুযায়ী বদল |
| বাস্তব মোট UI রূপ | ~120-150 | 1000 নয় |

ভাষা 110টা হলেও window বাড়ে না — একই window-তে শুধু লেখা বদলায়। JDM-এ 46টা বড় window-র ভিতরে sub-dialog/tab/variant ধরে ~110 template-এর সমতুল্য UI বানাতে হবে, একটাও বাদ নয়।

## Appendix — 110 Sub-dialog পূর্ণ তালিকা

> সৎ প্রমাণ: study evidence-এ শুধু template **সংখ্যা** আছে — মূল app 106 + grabber 4 = 110 (`study-01-ghidra.md`, `study-03-pe-structure.md`)। আসল resource নাম, লেখা বা layout extract/copy করা হয়নি। নিচের নাম ও কাজ JDM-এর নিজের ভাষায় functional equivalent তালিকা, যাতে কোনো sub-dialog বাদ না থাকে; প্রতিটি হুবহু একটি করে মূল template-এর প্রমাণিত নাম নয়। Installer, uninstaller, tray menu, toast ও state variant এই 110 template হিসাবের বাইরে।

| # | Sub-dialog | কাজ |
|---:|---|---|
| 1 | Main Window (Main app) | category, download table, toolbar ও status একসাথে |
| 2 | Column Chooser (Main app) | download table-এ কোন column দেখাবে বাছাই |
| 3 | Search Downloads (Main app) | নাম/URL দিয়ে download খোঁজা |
| 4 | Status Filter (Main app) | চলমান, শেষ, ব্যর্থ ইত্যাদি অবস্থা ছাঁকা |
| 5 | Sort Options (Main app) | নাম, আকার, তারিখ বা অবস্থা অনুযায়ী সাজানো |
| 6 | Category Properties (Main app) | category-র folder ও file-type নিয়ম |
| 7 | New Category (Main app) | নতুন category তৈরি |
| 8 | Rename Category (Main app) | category-র নাম বদল |
| 9 | Delete Category Confirm (Main app) | category মোছার আগে নিশ্চিত করা |
| 10 | Queue Properties (Main app) | queue-র সীমা ও আচরণ |
| 11 | New Queue (Main app) | নতুন download queue তৈরি |
| 12 | Rename Queue (Main app) | queue-র নাম বদল |
| 13 | Delete Queue Confirm (Main app) | queue মোছার আগে নিশ্চিত করা |
| 14 | Download Properties (Main app) | একটি download-এর মূল তথ্য |
| 15 | Download Advanced Properties (Main app) | referer, comment ও অতিরিক্ত তথ্য |
| 16 | Move Download (Main app) | download অন্য category/queue-তে নেওয়া |
| 17 | Delete Download Choice (Main app) | শুধু তালিকা নাকি file-সহ মোছা বাছাই |
| 18 | Clear Completed Confirm (Main app) | শেষ হওয়া download তালিকা পরিষ্কার নিশ্চিত করা |
| 19 | Add Download (Main app) | একটি URL যোগ করা |
| 20 | Add Download Advanced (Main app) | যোগ করার সময় বাড়তি পছন্দ |
| 21 | Batch Download Pattern (Main app) | pattern দিয়ে অনেক URL তৈরি |
| 22 | Batch Preview (Main app) | তৈরি URL তালিকা যাচাই |
| 23 | Import URL List (Main app) | file থেকে URL আনা |
| 24 | Import/Export Selection (Main app) | কী আনা/পাঠানো হবে বাছাই |
| 25 | Clipboard Detected (Main app) | clipboard link ধরলে জানানো |
| 26 | Drag-Drop Confirm (Main app) | টেনে আনা link নিশ্চিত করা |
| 27 | Save Path Picker (Main app) | সংরক্ষণের folder বাছাই |
| 28 | Filename Conflict (Main app) | একই নামের file থাকলে সিদ্ধান্ত |
| 29 | Duplicate URL (Main app) | একই download আগে থাকলে সিদ্ধান্ত |
| 30 | Category Picker (Main app) | download কোন category-তে যাবে বাছাই |
| 31 | Start Later Queue Picker (Main app) | পরে চালুর queue বাছাই |
| 32 | Download Authentication (Main app) | site login তথ্য চাওয়া |
| 33 | Proxy Authentication (Main app) | proxy login তথ্য চাওয়া |
| 34 | Session Refresh (Main app) | মেয়াদ শেষ link/session নতুন করা |
| 35 | Download Progress (Main app) | গতি, শতাংশ ও বাকি সময় |
| 36 | Segment Progress Detail (Main app) | প্রতি অংশের অগ্রগতি বিস্তারিত |
| 37 | Progress Speed Limit (Main app) | চলমান download-এর গতি সীমা |
| 38 | Resume Choice (Main app) | থামানো download আবার চালুর পছন্দ |
| 39 | Cancel Confirm (Main app) | download বাতিল নিশ্চিত করা |
| 40 | Download Complete (Main app) | শেষ হওয়ার তথ্য ও পরের কাজ |
| 41 | Complete Actions (Main app) | file/folder খোলার বাড়তি পছন্দ |
| 42 | Generic Error (Main app) | সাধারণ ব্যর্থতার কারণ ও retry |
| 43 | Network Error (Main app) | সংযোগ ব্যর্থ হলে পুনরায় চেষ্টা |
| 44 | HTTP Error (Main app) | server status অনুযায়ী ব্যর্থতা জানানো |
| 45 | Disk Full Error (Main app) | জায়গা শেষ হলে সিদ্ধান্ত |
| 46 | File Locked Error (Main app) | file ব্যবহারে থাকলে সিদ্ধান্ত |
| 47 | Resume Unsupported (Main app) | server resume না দিলে সিদ্ধান্ত |
| 48 | Expired Link Refresh (Main app) | পুরনো link নতুন করে আনা |
| 49 | Checksum Mismatch (Main app) | file যাচাই মিল না হলে সিদ্ধান্ত |
| 50 | Post-Process Result (Main app) | scan/পরবর্তী কাজের ফল |
| 51 | Shutdown Countdown (Main app) | PC বন্ধের আগে সতর্কতা ও বাতিল |
| 52 | Post-Download Action (Main app) | শেষে কী হবে বাছাই |
| 53 | Options Shell (Main app) | সব settings বিভাগের মূল কাঠামো |
| 54 | Options General (Main app) | সাধারণ আচরণ |
| 55 | Options File Types (Main app) | কোন file type ধরা হবে |
| 56 | File Type Edit (Main app) | একটি file-type নিয়ম বদল |
| 57 | Capture Exclusions (Main app) | কোন site/file ধরা হবে না |
| 58 | Options Save To (Main app) | category অনুযায়ী folder |
| 59 | Category Folder Edit (Main app) | একটি category folder বদল |
| 60 | Connection Count Settings (Main app) | connection সংখ্যার সীমা |
| 61 | Speed Limiter Settings (Main app) | সার্বিক গতি সীমা |
| 62 | Retry and Timeout Settings (Main app) | আবার চেষ্টা ও অপেক্ষার নিয়ম |
| 63 | Connection and Proxy Settings (Main app) | proxy ও সংযোগ পছন্দ |
| 64 | Proxy Edit (Main app) | একটি proxy তথ্য বদল |
| 65 | User-Agent Edit (Main app) | browser পরিচয় লেখা বদল |
| 66 | Browser Integration Settings (Main app) | কোন browser-এ capture চলবে |
| 67 | Custom Browser Add (Main app) | নিজে browser যোগ করা |
| 68 | Site Logins List (Main app) | সংরক্ষিত site login তালিকা |
| 69 | Site Login Edit (Main app) | একটি site login বদল |
| 70 | Dial-up/VPN Settings (Main app) | বিশেষ সংযোগের পছন্দ |
| 71 | Sounds and Events (Main app) | ঘটনা অনুযায়ী শব্দ |
| 72 | Notification Settings (Main app) | toast/নোটিশ আচরণ |
| 73 | Appearance Settings (Main app) | theme ও দেখার পছন্দ |
| 74 | Language Selection (Main app) | UI ভাষা বাছাই |
| 75 | Hotkey Settings (Main app) | keyboard shortcut বাছাই |
| 76 | Clipboard Monitoring Settings (Main app) | clipboard নজরদারির নিয়ম |
| 77 | Video Capture Settings (Main app) | video ধরার নিয়ম |
| 78 | Advanced Settings (Main app) | কম ব্যবহৃত বাড়তি পছন্দ |
| 79 | Scheduler Main (Main app) | queue ও সময়ের মূল পর্দা |
| 80 | Schedule Time Edit (Main app) | শুরু/থামার সময় বদল |
| 81 | Schedule Repeat Days (Main app) | কোন দিন চলবে বাছাই |
| 82 | Queue Start/Stop Rules (Main app) | queue চালু/থামার শর্ত |
| 83 | Parallel Limit Settings (Main app) | একসাথে কয়টি চলবে |
| 84 | Queue Completion Action (Main app) | queue শেষে কী হবে |
| 85 | Shutdown Options (Main app) | বন্ধ/ঘুমের পছন্দ |
| 86 | Run Program Action (Main app) | শেষে program চালুর পছন্দ |
| 87 | Queue Order (Main app) | download ক্রম বদল |
| 88 | Schedule Conflict (Main app) | সময় মিলে গেলে সতর্কতা |
| 89 | Timed Speed Limit (Main app) | সময় অনুযায়ী গতি সীমা |
| 90 | Queue Summary (Main app) | queue অবস্থার সারসংক্ষেপ |
| 91 | Video Download Panel (Main app) | video-র কাছে ছোট capture panel |
| 92 | Video Quality Picker (Main app) | মান/format বাছাই |
| 93 | Audio/Video Track Picker (Main app) | আলাদা track বাছাই |
| 94 | Subtitle Picker (Main app) | subtitle বাছাই |
| 95 | Capture Exclusion Prompt (Main app) | এই site আর ধরবে কিনা সিদ্ধান্ত |
| 96 | Extension Repair (Main app) | browser extension সমস্যা ঠিকের নির্দেশ |
| 97 | Native Host Error (Main app) | extension-app সংযোগ ব্যর্থতা |
| 98 | Download All Links (Main app) | page-এর link বেছে download |
| 99 | Registration (Main app) | নিজের license তথ্য দেওয়া |
| 100 | Trial Reminder (Main app) | trial বাকি দিন জানানো |
| 101 | Trial Expired (Main app) | trial শেষের নোটিশ |
| 102 | Update Available (Main app) | নতুন version জানানো |
| 103 | Update Result (Main app) | update সফল/ব্যর্থ ফল |
| 104 | About (Main app) | version ও credit |
| 105 | Tips (Main app) | ব্যবহারের পরামর্শ |
| 106 | Help and Diagnostics (Main app) | সাহায্য ও সমস্যা তথ্য |
| 107 | Grabber Setup (Grabber) | site, depth ও শুরুর পছন্দ |
| 108 | Grabber Filters (Grabber) | কোন link নেওয়া হবে ছাঁকা |
| 109 | Grabber Progress and Results (Grabber) | খোঁজার অগ্রগতি ও পাওয়া link |
| 110 | Grabber Download Selection (Grabber) | পাওয়া link থেকে download বাছাই |

### Count proof

| অংশ | সংখ্যা |
|---|---:|
| Main app sub-dialog 1–106 | 106 |
| Grabber sub-dialog 107–110 | 4 |
| **মোট** | **110** |
