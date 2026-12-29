# 08 — Design System Audit

| Token group | Today | Verdict |
|---|---|---|
| Colour | `Palette::for_theme` (5 themes): dark classic `#202020/#393939/#555555/#636363`, light `#F0F0F0`, text `#FFFFFF/#000000`, muted `#A0A0A0`; `accent`, `danger` defined but unused by the main window | PARTIAL — semantic names exist (surface, text, muted, grid, header_sep, edit_bg) but ~15 hardcoded colours bypass them (BUG-UI-14); success/warning/error/focus/selection tokens missing |
| Typography | two fonts (Tahoma 8 = `DEFAULT_GUI_FONT` on older dialogs; Segoe UI 9 = system menu font on the main window and new dialogs); bold variants created per dialog | FAILED — one family, two sizes by accident of history; no type scale |
| Spacing | raw pixel literals per control | FAILED — no spacing tokens; row heights 16/17/18/20/22/24/30 |
| Radius / shadow / elevation | native controls; no custom radius | N/A (native look intended) |
| Iconography | own SVG → 36px toolbar + 16px tree BGRA sets; disabled = flat grey at runtime; shell file-type icons in the list | VERIFIED |
| Components | helpers `ctrl/label/check/edit/button/combo` (Tahoma), `page_*` (Segoe UI 9, light), flow `ctl/lbl/chk/edt/obtn` (owner-drawn buttons) — **three** button styles | FAILED — button heights 21/22/30, owner-drawn only in flow dialogs |
| States | native hover/focus on standard controls; none on owner-drawn toolbar/menu buttons | PARTIAL |
| Theming | `apply_theme()` recolours main window + children; light dialogs ignore theme by design (reference behaviour); theme-following dialogs keep a light surface (BUG-FN-19) | PARTIAL |
| Documentation | `DESIGN.md` tokens (accent deep green, radius 4–6, DirectWrite) do not match the code | FAILED (DOC-01) |

Proposal (`design tokens` module in Stage B, R11/R3): `ui::tokens::{space_4/8/12, row_h, edit_h(23), btn_h(22), label_w, font_ui(), font_ui_bold()}` + semantic palette additions (`success`, `warning`, `error`, `focus`, `selection`); all new/edited dialogs use them; the reference-measured main-window constants stay as they are (they *are* the design).
