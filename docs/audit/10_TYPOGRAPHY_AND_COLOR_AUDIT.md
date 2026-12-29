# 10 — Typography and Colour Audit

## Typography
| Item | Finding | Status |
|---|---|---|
| Font family | Segoe UI 9 (system menu font) on main window + new dialogs; Tahoma 8 (`DEFAULT_GUI_FONT`) on older dialogs and flow dialogs | FAILED (two families) |
| Hierarchy | main window: menu 9pt, toolbar labels 9pt ellipsised, table 9pt; light dialogs: bold right-aligned 12px titles, bold 15pt About title | VERIFIED (source) |
| Bangla / mixed script | UI is English; one menu label in Bangla (`view.rs` Language ▸ বাংলা); rendering uses GDI `DrawTextW` (no DirectWrite) — conjunct shaping correctness UNVERIFIED on Windows; language files (140 keys) unused (BUG-FN-11) | UNVERIFIED / FAILED |
| Numeric typography | sizes `format_size` (KB/MB), speed, percent with 1–2 decimals; "Last Try" raw seconds (BUG-FN-24); times `HH:MM` | PARTIAL |
| Truncation | toolbar labels ellipsised to 60px (matches reference); complete dialog panics on long multi-byte names (BUG-FN-20) | PARTIAL |
| Wrapping | static labels do not wrap (single-line `STATIC`); long notes in 20px-high labels may clip (BUG-UI-21) | UNVERIFIED |

## Colour
| Theme | Background | Surface | Text | Muted | Grid | Contrast (text) | Contrast (muted) |
|---|---|---|---|---|---|---|---|
| Dark Classic | `#202020` | `#393939` | `#FFFFFF` | `#A0A0A0` | `#555555` | 9.5:1 ✅ | 4.4:1 (AA large only) |
| Light Classic | `#F0F0F0` | `#F0F0F0` | `#000000` | `#A0A0A0` | `#F0F0F0` | 19:1 ✅ | 2.3:1 ❌ (BUG-UI-16) |
| Dark Blue / Light Green / Dark Purple | defined in `settings.rs` | | | | | not measured | |

Semantic colours: success (green progress `#06B025`), error (balloon icon only), warning (none), focus (none on owner-drawn), selection (system highlight). Status is always also textual ✅. Progress bar fill vs track contrast ≈ 1.6:1 (graphical object; WCAG 1.4.11 wants 3:1) — P4.
