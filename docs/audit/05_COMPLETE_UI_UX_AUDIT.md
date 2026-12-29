# 05 — Complete UI/UX Audit (source-level, Stage A)

পদ্ধতি: প্রতিটি screen-এর কোড (window style, control তৈরির কোঅর্ডিনেট, font, colour, message handler) পড়ে checklist A–Z বসানো হয়েছে। Windows screenshot নেই, তাই "দেখতে কেমন" প্রশ্নগুলো UNVERIFIED; "কোডে আছে কি না" প্রশ্নগুলো VERIFIED/FAILED। Bug নম্বর `20_FUNCTIONAL_BUG_REPORT.md`-এর।

| Category | Findings (bug ids) | Status |
|---|---|---|
| A. Spacing / padding / geometry | মূল উইন্ডো মাপা রেফারেন্স অনুযায়ী (22px menu, 70px toolbar, 17px rows, কলাম 152/20/75/65/75/95/65/200 — `docs/jdm-ui-measurements-v0.6.6.md`)। ডায়ালগে মিশ্র metrics: edit 16/22/24px, button 21/22/30px, label 16/18/20px (BUG-UI-17)। কিছু label সম্ভবত ক্লিপ করবে (BUG-UI-21)। | VERIFIED (constants) / UNVERIFIED (rendering) |
| B. Layout & composition | Main: master-detail (categories ▸ table), toolbar, menu strip — রেফারেন্সের সাথে মিল। Minimum size নেই (BUG-FN-23); ছোট উইন্ডোতে toolbar 758px চাইয় কিন্তু কলাম লুকায় না। | FAILED |
| C. Visual design / Gestalt | Hierarchy ঠিক (menu ▸ toolbar ▸ content)। Dark theme-এ dialog background হালকা থাকে (BUG-FN-19); owner-drawn button-এ hover/focus নেই (BUG-UI-22)। | PARTIAL |
| D. Typography | দুইটি font মিশ্রিত (Tahoma 8 পুরনো ডায়ালগ, Segoe UI 9 নতুন) — BUG-UI-17। "Last Try"-এ raw সংখ্যা (BUG-FN-24)। Bangla টেক্সট শুধু একটি মেনু আইটেমে; GDI `DrawTextW`-এ Bangla shaping (যুক্তাক্ষর) সঠিক কি না — UNVERIFIED (DirectWrite ব্যবহার হয় না)। | PARTIAL / UNVERIFIED |
| E. Colour | Palette 5 theme; hardcoded colour বাইরে (BUG-UI-14); accent অসঙগত (BUG-UI-15); light muted contrast 2.3:1 (BUG-UI-16)। Status শুধু রঙে নয়, শব্দেও (ভালো)। | PARTIAL |
| F. Iconography | নিজের SVG → BGRA পাইপলাইন, 36px toolbar + 16px tree সেট; disabled রানটাইমে ধূসর। File-type icon shell থেকে। Unused asset (BUG-UI-13)। | VERIFIED |
| G. Border / radius / shadow | Native control border; custom pane frame `#DCDCDC`; dark title bar শুধু মূল উইন্ডোতে। | PARTIAL |
| H. Components | Dead controls (BUG-FN-10), state-based enabling (BUG-FN-16, UI-09), message box icon (BUG-FN-15)। | PARTIAL |
| I. Interaction | Selection হারায় (BUG-FN-02), ভুল item-এ action (BUG-FN-03), silent no-op (BUG-FN-16), destructive without confirm (BUG-FN-07), feedback হারায় (BUG-FN-14)। | FAILED |
| J. Motion | Animation নেই (native Win32 app-এ গ্রহণযোগ্য); progress bar Direct2D। Reduced-motion N/A (কোনো animation নেই)। | N/A |
| K. Information architecture | 6 menu রেফারেন্স অনুযায়ী; JDM-specific 15টি আইটেম Downloads menu-র শেষে লম্বা লিস্ট (IA ঝুঁকি: discoverability কম)। Help page ভুল menu নাম (BUG-UI-03)। | PARTIAL |
| L. Usability (Nielsen) | #1 visibility of status: FAILED (BUG-FN-14, FN-15) · #3 user control: FAILED (BUG-FN-07) · #4 consistency: PARTIAL (UI-17) · #5 error prevention: PARTIAL (silent fallbacks BUG-UI-11) · #9 error recovery: FAILED (no retry) · #10 help: PARTIAL (4 pages, ভুল নির্দেশ)। | FAILED |
| M. Cognitive / behavioural | Fitts: 17px rows ছোট target (রেফারেন্সের মতোই)। Hick: Downloads menu 24 আইটেম। | P3 |
| N. Forms | Validation message box-এ (inline নয়); numeric fallback silent (BUG-UI-11); Registration format-only (BUG-FN-12)। | PARTIAL |
| O. Tables / lists | Rebuild প্রতি 500ms (BUG-FN-02); sort header click নেই (Arrange menu দিয়ে); column chooser আছে; Last Try raw (BUG-FN-24); Q কলাম ফাঁকা (BUG-UI-18)। | PARTIAL |
| P. Search / filter | Search/Status filter generic dialog দিয়ে; Find Next = reopen (BUG-UI-04)। | PARTIAL |
| Q. Empty / loading / error / success states | Empty table: কোনো empty-state text নেই (রেফারেন্সেও নেই)। Loading: probe চলাকালীন File Info-তে size "…"। Error: message box, icon ভুল (BUG-FN-15)। Success: complete dialog + balloon। | PARTIAL |
| R. Accessibility | UIA নেই, accessible name নেই, keyboard path অসম্পূর্ণ (BUG-FN-09), DPI নেই (BUG-UI-01)। | FAILED |
| S. Responsive / platform | Min size নেই (BUG-FN-23), DPI নেই (BUG-UI-01), tray-এ hidden অবস্থায়ও refresh (BUG-PERF-01)। | FAILED |
| T. Content / UX writing | নিজের ভাষায় (clean-room ✅)। Help ভুল (BUG-UI-03), "Added 0 download(s)" (BUG-UI-06), placeholder-like catalog text (BUG-UI-10)। | PARTIAL |
| U. Onboarding / help | Tip of the Day আছে; first-run wizard নেই (N/A — রেফারেন্সেও নেই); help 4 page। | PARTIAL |
| V. Data visualisation | Progress bar + segment grid; রঙের উপর নির্ভর (নীল/সাদা) — numeric fallback আছে (percent)। | VERIFIED (code) |
| W. Design system | Token আংশিক (palette constants), spacing/font token নেই (BUG-UI-17)। | PARTIAL |
| X. Trust / privacy | Destructive confirm: Redownload-এ নেই (BUG-FN-07)। URL/cookie log হয় না (VERIFIED)। | PARTIAL |
| Y. Anti-patterns | Dead buttons (BUG-FN-10), misleading labels (Hide categories, BUG-UI-05), hidden loading (grabber stop নেই, BUG-FN-26), silent errors (BUG-FN-04, FN-14)। | PRESENT |
| Z. UX research | কোনো user testing হয়নি — NOT RUN; SUS/NPS তৈরি করা হয়নি। | NOT RUN |
