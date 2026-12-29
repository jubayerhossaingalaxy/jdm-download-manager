# 🔬 JDM Clean-Room Study Plan

> IDM-এর code নেওয়া নয় — আচরণ দেখে design শেখা, নিজের Rust code লেখা।

## 1️⃣ Observation (আচরণ দেখা)
- Download শুরু: dialog, category, queue
- Segmentation: কয়টা connection, কখন বাড়ে/কমে
- Pause/Resume: state কীভাবে থাকে
- Speed: হিসাব, graph, ETA
- Error: server বন্ধ, link মেয়াদ শেষ, disk full

## 2️⃣ Network (traffic দেখা)
- Range request pattern
- Connection reuse
- Redirect, cookie, referer handling
- Video capture: কোন request ধরে

## 3️⃣ UI Flow
- Toolbar, category tree, list column
- Progress dialog segment grid
- Scheduler, grabber, options
- Tray, notification

## 4️⃣ Folder Structure
- Full colorful tree: `JDM-FULL-TREE-COLOR.txt`
- প্রতিটা file-এর কাজ বোঝা, নিজের সমতুল্য বানানো

## 5️⃣ নিজের Design
- Engine: dynamic segmentation, sparse file
- UI: Rust + Win32/Direct2D
- Capture: Extension + WinDivert mandatory + Clipboard
- Data: SQLite

## 🚫 যা করব না
- Decompile করে code copy
- Icon/bitmap/language file নেওয়া
- License bypass / crack

---

## ✅ Study Progress (2026-12-29)

- [x] Folder structure inventory — 189 entries, ধরন অনুযায়ী গোনা
- [x] PE metadata — arch, subsystem, section, imported DLL নাম (disassembly নয়)
- [x] AppData গঠন — file নাম/আকার মাত্র, content নয়
- [x] Component map + engine logic spec লেখা: `clean-room-engine-spec.md`
- [x] Modern tech mapping + phased build plan
- [x] Windows runtime observation — user-এর PC থেকে 18টা ProcMon log, study-15–32 (1 KB–1,125 MiB, BDIX FTP serverসহ)
- [x] Network traffic pattern যাচাই — Range থাকলে split, না থাকলে 1 connection; 2 MB পর্যন্ত single (study-17–25)
- [x] Video capture site অনুযায়ী আচরণ — Vimeo HLS segment (study-28–30), browserসহ log (study-31), YouTube capture handoff (study-32)
- [x] Connection setting প্রেক্ষাপট — IDM default 8, user সব download-এ 32 set করেছেন; সব connection সংখ্যা এই setting-এর ফল
- [x] Final completeness audit — `study-completeness-audit.md`, আবশ্যিক কিছু বাকি নেই

**নিয়ম মেনে:** কোনো IDM exe/dll/sys এই workspace-এ চালানো হয়নি, decompile/code copy হয়নি, license bypass দেখা হয়নি। Runtime তথ্য user-এর নিজের PC-র ProcMon log থেকে, design-level মাত্র।
