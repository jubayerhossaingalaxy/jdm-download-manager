# 00 — Executive Summary (Stage A audit, 2026-12-29)

**কী করা হলো:** পুরো repository (9 crate, 32,074 লাইন) পড়ে 55টি screen/dialog-এর তালিকা, UI/UX audit (40-item checklist), Rust code / architecture / performance / security / installer audit করা হয়েছে। Stage A-তে কোনো source code বদলানো হয়নি। এই audit চলে Linux sandbox-এ — **Windows-এ app চালানো যায়নি**, তাই "দেখতে বা চালাতে কেমন" সবকিছু UNVERIFIED।

**Verified (Linux-এ প্রমাণিত):** `cargo fmt` clean · clippy 0 warning (Linux + Windows target) · 181 unit test pass · Windows cross-build সফল · নিচের তালিকার প্রতিটি defect কোড পড়ে CONFIRMED (দুটি Linux-এ reproduce করা হয়েছে)।

**Not verified:** কোনো screen-এর আসল রেন্ডারিং, পিক্সেল মিল, text clipping, বাংলা shaping, DPI, keyboard walkthrough, screen reader, installer, WinDivert driver, আসল browser-এ extension, performance, `cargo audit`।

**সবচেয়ে গুরুত্বপূর্ণ ফলাফল (82টি finding-এর মধ্যে)**

| # | ফলাফল | Severity | ID |
|---|---|---|---|
| 1 | ব্রাউজার extension দিয়ে ধরা download কখনো শুরু হয় না — host শুধু `%LOCALAPPDATA%\JDM\spool`-এ ফাইল লেখে, browser-এর download বাতিল হয়ে যায়, app সেই ফোল্ডার পড়েই না | **P0** | BUG-FN-01 |
| 2 | Download তালিকা প্রতি 500 ms-এ পুরো মুছে আবার তৈরি হয় — selection হারায়, scroll লাফায়, flicker হয় | P1 | BUG-FN-02 |
| 3 | "Arrange files" বদলালে Resume / Stop / Delete **ভুল download-এ** কাজ করে (v0.6.7-এ আসা regression) | P1 | BUG-FN-03 |
| 4 | Startup-এ ত্রুটি হলে ব্যবহারকারী কিছুই দেখে না; দ্বিতীয়বার চালালে দ্বিতীয় process শুরু হয় | P1 | BUG-FN-04, FN-05 |
| 5 | DPI awareness নেই — 125–200% scaling-এ পুরো UI blur/বিকৃত | P1 | BUG-UI-01 |
| 6 | URL-এ `%`-এর পরে বাংলা/অন্য multibyte অক্ষর থাকলে app crash (`percent_decode` panic; release build-এ app বন্ধ হয়ে যায়) | P1 | BUG-CORE-01 |
| 7 | License, update, WinDivert crate আছে কিন্তু app-এ যুক্ত নয় — registration শুধু serial-এর সাঁতি দেখে, update শুধু webpage খোলে, driver capture নেই | P1/P2 | BUG-FN-12, FN-13, SEC-07 |
| 8 | Engine: resume-এ ফাইল বদলে গেছে কিনা যাচাই নেই (নীরবে corrupt ফাইল হতে পারে), request-line-এ CR/LF আটকানো হয় না, response head-এর size limit নেই | P2 | SEC-01, 02, 03 |
| 9 | Dark theme dialog/menu-তে অসম্পূর্ণ, 5টি dead control, language file পড়া হয় না, list-এ focus থাকলে keyboard shortcut কাজ করে না, UI Automation নেই | P2 | BUG-FN-09, 10, 11, 19 |

**সংখ্যা:** 55 screen পাওয়া গেছে (সব কোডে আছে, 0টি Windows-এ চালানো হয়েছে) · 82 finding: P0 1 · P1 6 · P2 32 · P3 24 · P4 19 (74 CONFIRMED, 8 POTENTIAL) · 0 fixed · 38 requirement-এর মধ্যে 18 মেটেছে (code পর্যায়ে), 7 আংশিক, 7 FAILED, 6 যাচাই করা যায়নি।

**Stage B প্রস্তাব (অনুমোদনের অপেক্ষায়):** R0 browser capture ঠিক (P0) → R1 তালিকা refresh + selection → R2 startup / single instance / error দেখানো → R3 DPI → R4 window size / tray → R5 keyboard / focus → R6 dialog সংশোধন → R7 dead control + license / update → R8 scheduler / grabber → R9 engine hardening → R10 packaging / docs → R11 help / language → R12 (ঐচ্ছিক) extension → R13 code health। বিস্তারিত `30_IMPLEMENTATION_ROADMAP.md`, প্রতিটি finding-এর তালিকা `33_FINAL_AUDIT_REPORT.md`-এর appendix-এ।

**মালিকের সিদ্ধান্ত দরকার:** **D1** update — signed manifest দিয়ে `jdm-update` যুক্ত করা, নাকি webpage link রাখা · **D2** WinDivert capture — elevated helper দিয়ে চালু, নাকি এই দাবি বাদ · **D3** বাংলা language file UI-তে চালু করা, নাকি শুধু ইংরেজি · **D4** dialog-গুলো dark theme অনুসরণ করবে, নাকি রেফারেন্স ভিডিওর মতো হালকা থাকবে।

**Stage B (v0.6.8, 2026-12-29):** মালিকের অনুমোদনে R0–R9 + R10/R11-এর অংশ বাস্তবায়ন হয়েছে — P0 (browser capture) সহ ~40টি finding কোডে ঠিক; 203 unit test পাস, clippy clean (Linux + Windows target), release cross-build সফল। Evidence: `31_FIX_CHANGELOG.md`। **Windows-এ চালিয়ে যাচাই এখনো হয়নি** — installer, browser, DPI, driver: সব এখনো Not verified।
