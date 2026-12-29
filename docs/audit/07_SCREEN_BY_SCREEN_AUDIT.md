# 07 — Screen-by-screen Audit

প্রতিটি screen: বর্তমান layout → ভালো দিক → সমস্যা → প্রস্তাব। Score: 10 category-র ওজন অনুযায়ী (Layout 15, Typography 10, Colour 10, Components 10, Hierarchy 10, Usability 15, Interaction 10, Accessibility 10, Responsive 5, Content 5)। UNVERIFIED category-কে পূর্ণ নম্বর দেওয়া হয়নি — সেগুলো 0 ধরা এবং আলাদা করে লেখা। Runtime screenshot নেই, তাই সব score **source-based**।

## SCR-001 Main window — 62/100
- Layout: measured to the reference (22px menu strip, 70px toolbar, 143px categories pane, 17px rows, 8 columns, file-type icons).
- Strengths: faithful structure; own icons; dark title bar; tray + balloon; context menu.
- Problems: BUG-FN-02, 03, 09, 14, 16, 23, 24, 25, PERF-01, UI-05, UI-09, UI-22.
- Proposal: diff-based refresh with selection/scroll keep (R1); id-in-lParam selection (R1); `WM_GETMINMAXINFO` + column auto-hide (R4); shortcut handling in the table/tree subclasses + `WS_TABSTOP` (R5); "Last Try" as local date-time; tray `TaskbarCreated`; feedback via tray balloon/tooltips instead of `set_status`.

## SCR-002 Extension popup — 58/100
- Layout: 360px card, two toggles, URL form; status line; badge.
- Problems: BUG-FN-01 (capture broken), UI-12 (label, dark mode, English only, hidden settings), version 0.5.1.
- Proposal: spool consumer in the app (R0/P0); overlay label per owner ("Download this video" wording is the owner's expectation — our own words: "Download video with JDM"); dark-mode variables; expose `excludedHosts`/`minSizeBytes` in the popup; sync manifest version with the workspace.

## DLG-001 Download File Info — 55/100
- Layout: 570×235, URL, Category + "+", Save As + "…", size, "Remember this path", Description, three buttons — measured from the recording.
- Problems: BUG-FN-19 (light background in dark theme), FN-21 (brush leak), UI-02 (centred labels), probe result posted to a possibly recycled HWND (POTENTIAL), browse start path ignored.
- Proposal: paint the surface in `WM_ERASEBKGND` from the palette; cache the brush; fix `SS_RIGHT = 2`; generation counter for the probe thread.

## DLG-005 Download status — 60/100
- Layout: tabs, info box, bar, segment bar, connections list — measured.
- Problems: BUG-FN-10 (dead tab 3, limiter uncheck), FN-17 (stale after removal), UI-02, list rebuilt every 500 ms.
- Proposal: wire tab 3 to `show_complete_dialog`/open-folder settings; close or disable the dialog when the download disappears; reuse the diff-based list update.

## DLG-006 Configuration — 72/100
- Layout: two-row tabs, white page, bold right-aligned title, OK + Help — measured from the recording.
- Strengths: consistent font and spacing; Help button; Tab/Enter navigation via `IsDialogMessageW`.
- Problems: X discards silently (no Cancel — as the reference), some labels may clip (BUG-UI-21), "Apply" absent.
- Proposal: keep; add width checks at 125 % DPI after R3.

## DLG-007 Scheduler — 64/100
- Problems: BUG-FN-10 (Delete disabled), FN-22 (two sources of truth), UI-11 (silent fallbacks), UI-21.
- Proposal: single `QueueSchedule` model shared with Queue Properties; validate inline.

## DLG-008 Registration / DLG-009 About / DLG-010 Quick Update — 60/100
- Problems: BUG-FN-12 (format only), FN-13 (web page), UI-07, "licensed to" not refreshed after registering.
- Proposal: call `jdm_license::verify_serial` (secret from the app build); refresh About after registration; wire `jdm-update` manifest check.

## DLG-011 Queue Properties / DLG-012 Category Properties / DLG-013 Site Grabber — 55/100
- Layout: older style (Tahoma 8, theme-following, light background in dark theme), 540–720px windows.
- Problems: BUG-FN-19, FN-22, FN-26 (no stop), custom categories not editable, no browse button for the program path.
- Proposal: Stop button + cancel flag for the grabber; shared schedule model; dark surface paint.

## Generic dialogs (37) — 48/100
- Layout: fixed 520px, label 110px + edit, 30px buttons, modal.
- Problems: every list/choice typed as free text (yes/no, column lists, track format), long messages estimated at 68 chars/line, info icon for errors, English only, placeholder-like texts (BUG-UI-10).
- Proposal: typed controls (check list, combo) for the 12 choice-type dialogs; error icon; error text with details.

## Installer / Uninstaller — NOT RUN
- Script reviewed: own words, admin once, uninstall keeps user data unless chosen. Problems: BUG-FN-27, UI-23, UI-24.
