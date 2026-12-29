# 06 — UI/UX Checklist (item status)

প্রতিটি applicable item-এর status। N/A-এর কারণ শেষ কলামে। Item গুলো PART 5-এর A–Z তালিকা থেকে সংক্ষিপ্ত করা।

| # | Item | Status | Evidence / reason |
|---|---|---|---|
| 1 | Outer/inner padding consistent per dialog | FAILED | BUG-UI-17 (16/22/24px edits) |
| 2 | Icon-to-text gap consistent | VERIFIED | toolbar label 60px area, tree 17px rows measured |
| 3 | Label-to-input gap consistent | FAILED | 86/110/190px label columns across dialogs |
| 4 | Button-to-button gap consistent | FAILED | 8px (generic) vs 9–10px (Registration) vs 20px (Category) |
| 5 | Window/page padding consistent | PARTIAL | light dialogs 13–20px; theme dialogs 16–18px |
| 6 | Fixed dimensions appropriate | PARTIAL | BUG-FN-23 no min size |
| 7 | Click target size | VERIFIED | toolbar 66×70, buttons ≥21px high |
| 8 | Alignment (labels right/left) | FAILED | BUG-UI-02 SS_RIGHT misdefined |
| 9 | Layout overflow / clipping | UNVERIFIED | BUG-UI-21 needs Windows measurement |
| 10 | Visual hierarchy | VERIFIED (source) | menu ▸ toolbar ▸ content |
| 11 | Font family consistent | FAILED | Tahoma 8 vs Segoe UI 9 |
| 12 | Text truncation sensible | PARTIAL | toolbar ellipsis ✅; complete dialog panic BUG-FN-20 |
| 13 | Bengali rendering | UNVERIFIED | no Windows run; GDI only |
| 14 | Colour tokens defined | PARTIAL | palette ✅, hardcoded BUG-UI-14 |
| 15 | Contrast AA | PARTIAL | BUG-UI-16 light muted 2.3:1 |
| 16 | Status not by colour alone | VERIFIED | words + percent |
| 17 | Dark theme complete | FAILED | BUG-FN-19 |
| 18 | Icon set consistent | VERIFIED | own SVG pipeline |
| 19 | Icon states (hover/active/disabled) | PARTIAL | disabled ✅, hover/focus ✗ BUG-UI-22 |
| 20 | Border/radius consistency | VERIFIED | native controls |
| 21 | Component states (default/hover/focus/disabled) | PARTIAL | native ✅, owner-drawn ✗ |
| 22 | Dead buttons / false affordance | FAILED | BUG-FN-10 |
| 23 | Feedback on every action | FAILED | BUG-FN-14, FN-16 |
| 24 | Error prevention (confirm destructive) | FAILED | BUG-FN-07 |
| 25 | Error recovery (retry/details) | FAILED | BUG-FN-15 |
| 26 | Keyboard navigation + shortcuts | FAILED | BUG-FN-09 |
| 27 | Menu labels match help | FAILED | BUG-UI-03 |
| 28 | Navigation depth / dead links | PARTIAL | unreachable IDs 130/138 |
| 29 | Empty / loading / error / success states | PARTIAL | no empty-state text; errors info-icon |
| 30 | Screen-reader support (UIA) | FAILED | none |
| 31 | Focus visible | PARTIAL | native controls yes; owner-drawn no |
| 32 | DPI scaling | FAILED | BUG-UI-01 |
| 33 | Window resizing | FAILED | BUG-FN-23 |
| 34 | Motion / reduced motion | N/A | no animations in the app |
| 35 | Touch targets | N/A | mouse/keyboard desktop app |
| 36 | Onboarding | N/A | reference app has none; Tip of the Day exists |
| 37 | Charts | N/A | no charts; progress bar only |
| 38 | Localization applied | FAILED | BUG-FN-11 |
| 39 | Help documentation accuracy | FAILED | BUG-UI-03 |
| 40 | User testing (SUS/NPS) | NOT RUN | no users available |

Totals: VERIFIED 7 · PARTIAL 11 · FAILED 15 · UNVERIFIED 2 · N/A 4 · NOT RUN 1 = 40 items.
